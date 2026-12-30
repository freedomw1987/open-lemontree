# E2E 並發錢路（C1–C4）— 實跑驗收報告

日期：2026-12-30（HKT；log 為 UTC）  
範圍：新增 `e2e/concurrency.mjs`、補 `e2e/README.md`；原 `e2e/run.mjs` 未改。  
結論：**PASS**。正常產品碼下 C1–C4 連跑兩次全綠，無 500／deadlock／flaky retry；原 8 階段＋S1–S7＋W1–W4 再跑全綠；mutation 分別令 C1、C2 真紅，還原後 Rust 檔 SHA-256 完全一致。

## 1. 設計與驗收邊界

- 選獨立 `e2e/concurrency.mjs`，唔加 `--concurrency` 入原 runner：並發測試有獨立 fixture、port 同較短回饋圈，原金路不須承受額外複雜度；兩者共用同一種一次性 DB、真 EE `lt-server`、`docker exec psql` 斷言及清理方式。
- C1–C4 以 `Promise.all` 同時發**真 HTTP API** 請求到真 server／真 PostgreSQL；無 mock、無 retry。呢個係多個並發 API client，**唔假稱係多個真 Chrome POS 終端**。此 runner 不啟動 Chrome；原金路另以真 Chrome 驗證冇受破壞。
- 每個商品都經真 M09 採購收貨建庫存，令 FIFO 入帳與 `Dr 1201` 同源；唔用無會計分錄嘅簡易 inventory receipt 湊數。
- 每個情境硬斷言：成功數、失敗 HTTP／業務碼、庫存不為負、FIFO remaining／shape／deficit、成功 order↔stock ledger↔journal UUID 一一對應、POS 四科目及借貸平衡、全庫 **FIFO 總值 == 1201 餘額**。
- 完整逐請求 metadata、實際 state SQL 與 DB JSON 已保存：`reports/E2E-concurrency-artifacts/run1-evidence.json` 的 `.steps.C1–C4`；run2 同類證據在 `run2-evidence.json`。

## 2. 兩次正式 run

```sh
TEST_DATABASE_URL='postgres://lemon:<redacted>@127.0.0.1:5433/lemon' node e2e/concurrency.mjs
```

| Run | 結果 | C1 | C2 | C3 | C4 | 清理 |
|---|---|---|---|---|---|---|
| 1 | `E2E_CONCURRENCY_PASS duration_ms=3158` | `1×201 + 5×409` | `3×201 + 3×409` | `6×201`，同一 order/journal | `12×200 + 1×201` | process/port/idle/role/own DB/orphan 全 0；global E2E DB 0 |
| 2 | `E2E_CONCURRENCY_PASS duration_ms=2088` | `1×201 + 5×409` | `3×201 + 3×409` | `6×201`，同一 order/journal | `12×200 + 1×201` | 同上 |

兩次都係完整新 DB、新 server，冇用 retry 掩蓋失敗。以下貼 **run1** 逐個回應及最終斷言值；run2 raw log／evidence 已一併保存。

---

## 3. C1 — 賣最後一件（庫存 1，6 個並發 checkout）

Product：`ebce4254-05ab-4e9a-bdf7-8fafe507de3a`。

### 3.1 六個真 HTTP 回應

| Request | HTTP | 業務錯誤碼 | 結果 |
|---:|---:|---|---|
| 1 | 409 | `INV_INSUFFICIENT_STOCK` | 優雅拒絕 |
| 2 | 409 | `INV_INSUFFICIENT_STOCK` | 優雅拒絕 |
| 3 | 201 | — | 唯一成功 |
| 4 | 409 | `INV_INSUFFICIENT_STOCK` | 優雅拒絕 |
| 5 | 409 | `INV_INSUFFICIENT_STOCK` | 優雅拒絕 |
| 6 | 409 | `INV_INSUFFICIENT_STOCK` | 優雅拒絕 |

### 3.2 最終 DB 與斷言值

- `warehouse_stock_balances.quantity = 0.0000`；`sum(normal remaining_qty) = 0.0000`；`deficit_layers = 0`；FIFO shape violations = 0。
- 唯一 FIFO 層 `9d39eb4a-a5a4-4262-9f03-94c63796ea93`：`original=1 / remaining=0 / remaining_value=0 / unit_cost=10`。
- 唯一 completed order：`e8822033-1714-48ba-bdb6-8bd3500cf6bd`，journal `da4a4b01-52ac-4578-a787-29107f33d19d`，total `25.0000`。
- `stock_ledger` 恰好兩行：`purchase_receipt +1 / cost 10` 及 `pos_sale -1 / cost 10 / reference_id=e8822033-…`；失敗五單零殘留。
- POS journal 恰好一份，debit=credit=`35.0000`，lines 恰好：`1001 Dr25 / 4001 Cr25 / 5101 Dr10 / 1201 Cr10`。
- `FIFO total=0.0000`、`1201 balance=0.0000`、`difference=0.0000`。

```text
C1_PASS success=1 rejected=5 stock=0.0000 fifo_remaining=0.0000 journals=1 sale_ledger=1 fifo_1201_difference=0.0000
```

### 3.3 本情境 FIFO／1201 SQL（實跑）

```sql
select json_build_object(
  'fifo_total_value',(select coalesce(sum(remaining_value),0)::text from fifo_cost_layers),
  'account_1201_balance',(select coalesce(sum(case when l.side='debit' then l.amount else -l.amount end),0)::text
    from journal_lines l join accounts a on a.id=l.account_id where a.code='1201'),
  'difference',((select coalesce(sum(remaining_value),0) from fifo_cost_layers)-
    (select coalesce(sum(case when l.side='debit' then l.amount else -l.amount end),0)
      from journal_lines l join accounts a on a.id=l.account_id where a.code='1201'))::text
);
-- {"fifo_total_value":"0.0000","account_1201_balance":"0.0000","difference":"0.0000"}
```

---

## 4. C2 — 部分庫存競爭（庫存 3，6 個各買 1 件）

Product：`578d2944-1e2c-4720-9402-9e726fd46ab4`。

### 4.1 六個真 HTTP 回應

| Request | HTTP | 業務錯誤碼 | 結果 |
|---:|---:|---|---|
| 1 | 201 | — | 成功 1 |
| 2 | 409 | `INV_INSUFFICIENT_STOCK` | 優雅拒絕 |
| 3 | 201 | — | 成功 2 |
| 4 | 409 | `INV_INSUFFICIENT_STOCK` | 優雅拒絕 |
| 5 | 409 | `INV_INSUFFICIENT_STOCK` | 優雅拒絕 |
| 6 | 201 | — | 成功 3 |

### 4.2 最終 DB 與斷言值

- 庫存 `0.0000`；FIFO remaining `0.0000`；deficit／shape violations 全 0；唯一層 `0b9c199b-1c60-4d8f-87dc-d5e85b720b20`：`original=3 / remaining=0 / value=0`。
- 三張 completed orders／journal UUID：

| Order | Journal |
|---|---|
| `3e238c1a-6bc5-47c0-9890-e8c5b18d55d2` | `087c16fb-7847-4ce1-942c-493eb69374a7` |
| `4ed463d8-61ec-4fce-a9b0-bde30cad72ea` | `ae8e24e4-7ab2-46b2-81b7-c1097de931c6` |
| `ee9697ce-c51c-404d-9024-a23ff7465665` | `23b881fb-2afd-4cb9-89d1-9941ead3a221` |

- `stock_ledger`：`purchase_receipt +3 / cost 30`＋恰好三條 `pos_sale -1 / cost 10`，三個 reference ID 嚴格等於上面三張成功單；淨數量 0，sale COGS 30。
- 三份 POS journals 均 debit=credit=`35.0000`，每份只有 `1001/1201/4001/5101` 四條預期科目；三個 source ID 與成功單完全一致，失敗三單零分錄。
- `FIFO total=0.0000`、`1201 balance=0.0000`、`difference=0.0000`。

```text
C2_PASS success=3 rejected=3 stock=0.0000 fifo_remaining=0.0000 journals=3 sale_ledger=3 fifo_1201_difference=0.0000
```

### 4.3 本情境 FIFO／1201 SQL（實跑）

```sql
select json_build_object(
  'fifo_total_value',(select coalesce(sum(remaining_value),0)::text from fifo_cost_layers),
  'account_1201_balance',(select coalesce(sum(case when l.side='debit' then l.amount else -l.amount end),0)::text
    from journal_lines l join accounts a on a.id=l.account_id where a.code='1201'),
  'difference',((select coalesce(sum(remaining_value),0) from fifo_cost_layers)-
    (select coalesce(sum(case when l.side='debit' then l.amount else -l.amount end),0)
      from journal_lines l join accounts a on a.id=l.account_id where a.code='1201'))::text
);
-- {"fifo_total_value":"0.0000","account_1201_balance":"0.0000","difference":"0.0000"}
```

---

## 5. C3 — 同一 pending 單＋同一 key 並發結帳

Product：`45ce09ef-1881-4ea7-8354-76fc1feff848`；pending order：`9351131b-7f74-4b90-9e87-7dd952b05bbd`。

### 5.1 六個真 HTTP 回應

| Request | HTTP | 業務錯誤碼 | Order／journal |
|---:|---:|---|---|
| 1 | 201 | — | `9351131b-…`／`dab25e63-…` |
| 2 | 201 | — | 同上 |
| 3 | 201 | — | 同上 |
| 4 | 201 | — | 同上 |
| 5 | 201 | — | 同上 |
| 6 | 201 | — | 同上 |

呢個語意係「一次真完成＋其餘同 key replay 原結果」，唔係六張成功單。

### 5.2 最終 DB 與斷言值

- 庫存／FIFO remaining 均 `0.0000`；deficit／shape violations 全 0；FIFO 層 `b77af4a0-ef10-4f3a-b55e-7e234a72d0ff`：`original=1 / remaining=0 / value=0`。
- DB 只有一張 completed order `9351131b-7f74-4b90-9e87-7dd952b05bbd`，只有一份 journal `dab25e63-1d5a-4231-acdb-5634c533cfa6`；六個回應的兩個 UUID 分別只有一個 distinct value。
- `stock_ledger` 只有一條 `pos_sale -1 / cost 10`（另有一條正常 `purchase_receipt +1`）；沒有重複扣庫存。
- POS journal debit=credit=`35.0000`，`1001 Dr25 / 4001 Cr25 / 5101 Dr10 / 1201 Cr10`；`FIFO=1201=0.0000`，差額 0。

```text
C3_PASS http_201=6 unique_order=1 unique_journal=1 sale_ledger=1 stock=0.0000 fifo_1201_difference=0.0000
```

### 5.3 本情境 FIFO／1201 SQL（實跑）

```sql
select json_build_object(
  'fifo_total_value',(select coalesce(sum(remaining_value),0)::text from fifo_cost_layers),
  'account_1201_balance',(select coalesce(sum(case when l.side='debit' then l.amount else -l.amount end),0)::text
    from journal_lines l join accounts a on a.id=l.account_id where a.code='1201'),
  'difference',((select coalesce(sum(remaining_value),0) from fifo_cost_layers)-
    (select coalesce(sum(case when l.side='debit' then l.amount else -l.amount end),0)
      from journal_lines l join accounts a on a.id=l.account_id where a.code='1201'))::text
);
-- {"fifo_total_value":"0.0000","account_1201_balance":"0.0000","difference":"0.0000"}
```

---

## 6. C4 — 並發日結／試算表唯讀＋一次寫入

Product：`d832ea92-a9b2-4817-8cd1-dfefd9f14684`。

### 6.1 十三個同時請求逐個回應

| Request | 類別 | HTTP | 業務錯誤碼 |
|---:|---|---:|---|
| 1–4 | `/pos/day-close` | 200, 200, 200, 200 | 全部 — |
| 5–8 | `/pos/day-close/entries` | 200, 200, 200, 200 | 全部 — |
| 9–12 | `/accounting/trial-balance` | 200, 200, 200, 200 | 全部 —；每個 response debit=credit |
| 13 | concurrent checkout write | 201 | — |

### 6.2 最終 DB、靜止後總數≡明細

- C4 商品庫存由 2→`1.0000`；FIFO 層 `2aed4aed-12b5-4691-b63f-003a1d18f7af`：`original=2 / remaining=1 / remaining_value=10`；deficit／shape violations 全 0。
- 唯一 C4 order `d7f6e88b-78c4-4f77-bca7-9fc5a385030a`／journal `c611da3b-1556-4b4a-9a57-e12e60f11d4c`；`purchase_receipt +2 / cost20`＋唯一 `pos_sale -1 / cost10`。
- 全情境靜止後 summary／entries：`gross=150`、`discount=0`、`refund=0`、`net=150`、`sale_count=6`、`return_count=0`，六項逐個 `summary == sum(entries)`；COGS=`60`、gross profit=`90`。
- 靜止後 trial balance：`total_debit=280.0000 == total_credit=280.0000`；1201 period debit 70／credit 60／closing 10。
- `FIFO total=10.0000 == 1201 balance=10.0000`，差額 0；1201 closing 亦等於 FIFO total。

```text
C4_STABLE_ASSERT sale_count=6 gross=150.0000 cogs=60.0000 summary_equals_details=true trial_debit=280.0000 trial_credit=280.0000
C4_PASS concurrent_reads=12 concurrent_writes=1 unexpected_5xx=0 deadlock=0 summary_equals_details=true fifo_1201_difference=0.0000
```

### 6.3 本情境 FIFO／1201 SQL（實跑）

```sql
select json_build_object(
  'fifo_total_value',(select coalesce(sum(remaining_value),0)::text from fifo_cost_layers),
  'account_1201_balance',(select coalesce(sum(case when l.side='debit' then l.amount else -l.amount end),0)::text
    from journal_lines l join accounts a on a.id=l.account_id where a.code='1201'),
  'difference',((select coalesce(sum(remaining_value),0) from fifo_cost_layers)-
    (select coalesce(sum(case when l.side='debit' then l.amount else -l.amount end),0)
      from journal_lines l join accounts a on a.id=l.account_id where a.code='1201'))::text
);
-- {"fifo_total_value":"10.0000","account_1201_balance":"10.0000","difference":"0.0000"}
```

**讀寫並發的一致性口徑**：各 summary 與 entries 係獨立 HTTP snapshot，寫入可合法落喺兩次讀取中間，所以唔會假裝每對跨請求必然同 snapshot；硬斷言係所有並發回應無 5xx／deadlock＋每個 TB 當刻借貸平，再喺全部請求完成後以同一個靜止狀態驗 summary 六欄逐項等於明細。

---

## 7. 正常碼無 500／deadlock（唔當 flaky）

兩次正式 run 所有回應如上；`assertNoServerFailure` 對 transport error、任何 HTTP≥500、response deadlock 及 server log deadlock 都即時 fail。另對兩份正常 server log 外掃：

```text
NORMAL_SERVER_500_OR_DEADLOCK_MATCHES=0
```

所以正常產品碼**沒有 HIGH 要報**。下面 mutation 的 500 係刻意移鎖後預期紅，唔係被當成 flaky 掩蓋；若同樣 500 出現喺正常 run，runner 會即時非零退出。

## 8. Mutation 自證（C1／C2 真紅＋還原 SHA-256）

### 8.1 點解最初只刪 M04 鎖仍然綠

首次只移除 M04 warehouse／balance `FOR UPDATE`，測試仍綠；追查發現 M06 direct checkout 仲會鎖共用 accounts，而 `ensure_pos_coa ... ON CONFLICT` 亦有串行化效果。呢個結果冇被冒充 mutation 成功，報告保留呢段真實調查。

### 8.2 有效 mutation

暫時移除：

1. `crates/lt-inventory/src/repository.rs`：`lock_pairs` 的 warehouse＋balance `FOR UPDATE`；
2. `crates/lt-pos/src/repository.rs`：`lock_accounts` 的 `FOR UPDATE`；
3. mutation 專用 stale-read 延遲，令多個請求可見同一舊庫存；C1 run 再跳過 `ensure_pos_coa` 的 ON CONFLICT 串行化。

結果：

```text
C1: HTTP 500 is forbidden; body={"code":"INTERNAL_ERROR", ...}
server: error returned from database: fifo_allocations requires layer_id, quantity, unit_cost, cost and received_at
tower_http: Status code: 500 Internal Server Error

C2: HTTP 500 is forbidden; body={"code":"INTERNAL_ERROR", ...}
server: error returned from database: fifo_allocations requires layer_id, quantity, unit_cost, cost and received_at
tower_http: Status code: 500 Internal Server Error
```

即係移鎖後多單越過庫存 check/act 競態，唔再係優雅 `409 INV_INSUFFICIENT_STOCK`，C1／C2 都即紅；DB 其餘 FIFO shape 防線令該等 mutation 交易 rollback，所以冇將負庫存殘留當成唯一有效紅法。原始證據：`mutation-c1-console.log`／`mutation-c1-server.log`、`mutation-c2-console.log`／`mutation-c2-server.log`。

### 8.3 還原證明＋正常碼再綠

```text
ed95292a0a463c531254814ecb480f2fa2620ef13020c0baed7ea33a6c324416  crates/lt-inventory/src/repository.rs
68a8c257764429ea335f79b9d27af69ed095807c61419e5715a51924d4e863dd  crates/lt-pos/src/repository.rs
BYTE_RESTORE_ASSERT inventory=true pos=true
```

兩個 hash 與 mutation 前逐字相同，另 `cmp` byte-for-byte 通過；重新 build 正常 EE server 後，§2 兩次正式 run 全綠。最終 `crates/**` 與 baseline 零差異。

備註：mutation 調查期間，其他 Orca run 曾短暫令共用 container 的 global `lemon_e2e_*` count=1；本 runner 自己 DB 每個都 `DB_DROP verified=true`，該外部 DB 其後消失。正式 runner 只強制 own DB drop，global count 作觀察避免跨 run flaky；最終外部檢查全球 0，見 §11。

## 9. 原金路無削弱＋TDD／lint／regression

- TDD 紅：`node e2e/concurrency.mjs` 在 runner 未建立時 exit 1／`MODULE_NOT_FOUND`；實作後同一指令綠。首次 fixture 422（C1/C2 quantity 參數接錯）亦保留於 `/tmp/e2e-concurrency-worker/green-first-console.log`，修正後再跑通過。
- Gate 2：`node --check e2e/concurrency.mjs` exit 0，無 output／warning。
- 修改前 baseline：`node e2e/run.mjs` → `E2E_PASS duration_ms=17996`。
- 修改後原金路：`node e2e/run.mjs` → `E2E_PASS duration_ms=17269`；Step 1–8、S1–S7、W1–W4 全部 PASS，Chrome／PDF／webhook／secret scan 全綠。
- `e2e/run.mjs` 修改前後 SHA-256 均為 `c2143866bb91e7ab38da243b16fd79ec84be9bbc159e6228227de02fb0d3cd3e`，所以原斷言零改動；本次只新增 runner＋README 段。
- 原金路完整輸出：`reports/E2E-concurrency-artifacts/original-final-console.log`。

## 10. Rust／OpenAPI 回歸（逐條前台跑）

| 指令 | 結果／完整輸出位置 |
|---|---|
| `cargo fmt --all --check` | exit 0，無輸出；`cargo-fmt.log` |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0，`Finished dev profile`，0 warning；`clippy-ce.log` |
| `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | exit 0，`Finished dev profile`，0 warning；`clippy-ee.log` |
| `cargo test --workspace --no-fail-fast` | **65 suites，258 passed／0 failed／0 ignored**；`workspace-tests.log` |
| `cargo test -p lt-api --features ee --no-fail-fast` | **33 suites，246 passed／0 failed／0 ignored**；`ee-tests.log` |
| `cargo run -p lt-api --bin gen-openapi -- /tmp/.../openapi-generated.json`＋diff | **OPENAPI_DIFF_LINES=0**；`openapi.diff`（空檔） |

全量 `cargo test` 只跑上述 CE／EE 各一次，冇超過任務上限。

## 11. 禁區、migration、清理

### 11.1 位元組對帳

任務開始對 423 個相關檔記 SHA-256，完成後重算並掃新 source file：

```text
BASELINE_FILES=423 CHANGED=1 MISSING=0
CHANGED_PATHS=e2e/README.md
FORBIDDEN_DIFF_COUNT=0
NEW_FORBIDDEN_SOURCE_FILES=0
```

因此 `docs/**`（除 coordinator 自己帳檔唔屬本 worker 寫入）、`prototype/**`、根 `README.md`／`ENGINEERING.md`／compose／`.env*`、`guides/**`、`web-admin/**`、`pos-terminal/**` source、`infra/**`、`.github/**`、`docker/**`、`scripts/**`、`crates/**` 全零差異；**既有 migration 逐位元組相同**。`npm ci` 只產生 gitignored `pos-terminal/node_modules` 依賴 artifact，package/source 無改。

### 11.2 最終外部清理檢查（唔只信 runner 自報）

```text
E2E_DATABASES=0
RESIDUAL_E2E_ROLES=0
IDLE_IN_TRANSACTION=0
PORT_18130=free
PORT_18131=free
PORT_18132=free
PORT_18330=free
HEADLESS_CHROME_PROCESSES_BEGIN
HEADLESS_CHROME_PROCESSES_END
```

即係 0 `lemon_e2e_*`、0 E2E role、0 `idle in transaction`、0 orphan/headless Chrome、相關 port 全 free；無 live `lemon` 商業流量、無根 `docker compose`、無 kill 非本次 process。

## 12. 交付檔案

- `e2e/concurrency.mjs` — C1–C4 runner、DB／FIFO／journal／1201 探針、完整 lifecycle。
- `e2e/README.md` — 執行方法、覆蓋與 API-client／cleanup 邊界。
- `reports/E2E-concurrency.md` — 本報告。
- `reports/E2E-concurrency-artifacts/` — 兩次 evidence／console、原金路、mutation、server log scan、CE／EE tests、clippy、fmt、OpenAPI、scope、cleanup、SHA 證據。

未跑獨立 reviewer（Gate 4 屬人手觸發）；本報告係實作者 Gate 1–3 及實跑證據，唔冒充獨立審核。
