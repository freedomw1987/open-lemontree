# E2E 並發守門硬化（F-03／F-04／F-05／F-06／F-07／F-08／F-10）

> 工作區：`/Users/apple/orca/workspaces/open-lemontree/conc-hardening`
> 結果：**PASS**。C1–C9 連跑 3 次全綠；C5／C6 的鎖次序 mutation 都實紅（deadlock／500）；CE／EE 測試、lint、OpenAPI 與原金路全綠。
> DB 流量只用 runner 自建自刪的 `lemon_e2e_*`；無根 `docker compose`、無 live `lemon` 業務流量、無 mock／retry。

## 1. 交付內容

- **F-03**：C5 雙商品相反行序、C6 同一雙商品跨兩倉並加入每倉相反行序競爭者；驗 M04 `(warehouse_id, product_id)` 升序鎖真的避免 deadlock。
- **F-04／C8**：同一 idempotency key 由零開始 6 併發 direct checkout（沒有預建 pending 單），只留 1 單／1 journal／1 sale ledger。
- **F-05／C6**：同一商品在兩倉的真实 HTTP 並發結帳。兩個跨倉基本請求之外，每倉多加一個相反行序競爭者（共 4 單），否則不同倉的兩列 balance 不會形成鎖環，無法做有效 deadlock mutation。
- **F-06**：保留全庫 FIFO ≡ 1201，另加**每商品** FIFO `remaining_value` ≡ 由實際 purchase／POS journals 攤分的 1201 餘額；C5／C6 多商品也逐商品斷言，不能被跨商品抵銷掩蓋。
- **F-07／C9**：30 併發＋本次 run 的 `FOR UPDATE ... pg_sleep(1)` holder；實際觀察 lock queue，掃 response/server log 的 deadlock、`40P01`、`lock_timeout`、`55P03`。
- **F-08／C4**：除靜止後 summary ≡ entries，並發期間每個 day-close／entries response 斷 `net = gross - discount - refund`、counts 非負、summary `gross_profit = net - COGS`、payments `net = gross_received - refunded`；checkout response 斷 `total = sum(lines)` 及 `subtotal - discount + tax + shipping`。
- **F-10**：`e2e/hardening.mjs` 的共用 `assertEeServerBinary` 在起 server／建 DB 前檢查 EE-only compile-time marker `crates/lt-enterprise/src/ee/audit.rs`；CE／缺 binary 以 `E2E_EE_BINARY_REQUIRED` 硬失敗，訊息具名指出 `cargo test --workspace` 陷阱及重建指令。四個入口 `run.mjs`／`runtime-role.mjs`／`crash-restart.mjs`／`concurrency.mjs` 共用同一 implementation。
- **C7**：多行訂單其中一行庫存不足，兩個並發請求均為業務 409；失敗前後 stock／FIFO／orders／journals／ledger／1201 JSON 完全一致，證明無半寫入。

主要檔案：`e2e/concurrency.mjs`、`e2e/hardening.mjs`、`e2e/hardening.test.mjs`、上述四個 E2E 入口及 `e2e/README.md`。**`crates/**` 最終零改動。**

## 2. C5–C9 實跑證據

以下来自最終 run 1：`/tmp/conc-hardening-final-1/evidence-35771-4cd905232f66.json`。所有 response 的 `transport_error` 都是 `null`；所有成功 order 都是 `completed` 且有 journal。

| 情境 | 並發 HTTP／業務碼 | 最終庫存與 FIFO | Orders／journals／sale ledger | 核心斷言 |
| --- | --- | --- | --- | --- |
| **C5** | `[201,201]`；無業務錯 | 兩商品各 `stock=0`、`remaining_qty=0`、`remaining_value=0` | 2／2／4；每張 journal `debit=credit=70.0000` | **no deadlock**；輸入行序 `[P1,P2]` vs `[P2,P1]`；每商品 FIFO/1201 diff 均 `0` |
| **C6** | `[201,201,201,201]`；無業務錯 | 兩商品 × 兩倉共 4 列，全部 `stock=0`、`remaining_qty=0`、`remaining_value=0` | 4／4／8；每張 journal `debit=credit=70.0000` | **no deadlock**；跨倉且每倉相反行序；每商品 FIFO/1201 diff 均 `0` |
| **C7** | `[409,409]`；兩者均 `INV_INSUFFICIENT_STOCK`；**0 個 500** | P1 `stock/FIFO qty/value=2/2/20`；P2 `1/1/10` | 0／0／0 | `before === after` 全 scenario JSON；無 pending、journal、ledger 半寫入；每商品 diff `0` |
| **C8** | 6 × `201`；全部同 `order_id=dba962cf-…`、同 `journal_entry_id=a8cd99dc-…` | `stock=0`、FIFO qty/value `0/0` | **1／1／1**；journal `debit=credit=35.0000` | 由零開始同 key create+checkout；非 pending replay；每商品 diff `0` |
| **C9** | 30 × `201`；無 5xx／deadlock／`lock_timeout` | `stock=0`、FIFO qty/value `0/0` | **30／30／30**；每張 journal `debit=credit=35.0000` | `observed_lock_waiters=10`；每商品 diff `0`；負庫存／deficit layer／FIFO shape violation 全 0 |

補充：C5／C6 全域 FIFO/1201 餘額是 `10.0000 == 10.0000`（C4 留下的一件存貨）；C7–C9 靜止點全域為 `40.0000 == 40.0000`，差額均 `0.0000`。C4 另有 `response_internal_consistency=true`、`summary_equals_details=true`、`sale_count=6`、`gross=150`、`COGS=60`、TB `280=280`。

原始關鍵 log：

```text
C5_PASS no_deadlock=true successful_orders=2 reversed_multi_line=true cross_warehouse=false fifo_1201_per_product_difference=0.0000
C6_PASS no_deadlock=true successful_orders=4 reversed_multi_line=true cross_warehouse=true fifo_1201_per_product_difference=0.0000
C7_PASS business_http_409=2 http_500=0 atomic_before_equals_after=true partial_orders=0 partial_journals=0
C8_PASS fresh_same_key_http_201=6 orders=1 journals=1 sale_ledger=1 stock=0.0000
C9_PASS concurrency=30 http_201=30 observed_lock_waiters=10 lock_timeout=0 deadlock=0 orders=30 journals=30 sale_ledger=30 stock=0.0000
```

## 3. F-03 mutation：證明 C5／C6 不是假綠

### 3.1 有效 mutation

為精準測試**鎖次序**而非只測一般庫存錯誤，暫時做了兩個源碼改動：

1. `lt-pos/src/repository.rs`：移除 direct checkout 的 `product_ids.sort()`，保留呼叫者行序。
2. `lt-inventory/src/repository.rs`：將一次性排序 pre-lock 改成按輸入順序逐個 balance `FOR UPDATE`，並以 `pg_sleep(0.2)` 拉闊競態窗。

於是 C5 的 P1→P2／P2→P1，以及 C6 每倉的同類相反順序，都會形成真正鎖環。mutation 只用來驗證探針，**已還原**。

### 3.2 C5 RED

指令：`node e2e/concurrency.mjs --only=C5`（帶一次性 DB owner env）。

```text
E2E_CONCURRENCY_FAIL AssertionError: C5: HTTP 500 is forbidden;
  body={"code":"INTERNAL_ERROR","message":"倉存資料庫操作失敗，請稍候重試",...}
lt_inventory::repository: inventory 資料庫操作失敗
  error=error returned from database: deadlock detected at line 1130
E2E_CONCURRENCY_EXIT code=1
```

證據：`/tmp/open-lemontree-e2e-concurrency/evidence-30988-39e84e59a6a7.json`；server log 同目錄 `lt-server-30988-39e84e59a6a7.log`。

### 3.3 C6 RED

指令：`node e2e/concurrency.mjs --only=C6`。

```text
E2E_CONCURRENCY_FAIL AssertionError: C6: HTTP 500 is forbidden;
  body={"code":"INTERNAL_ERROR","message":"倉存資料庫操作失敗，請稍候重試",...}
lt_inventory::repository: inventory 資料庫操作失敗
  error=error returned from database: deadlock detected at line 1130
E2E_CONCURRENCY_EXIT code=1
```

證據：`/tmp/open-lemontree-e2e-concurrency/evidence-31162-7bef23d5238c.json`；server log 同目錄 `lt-server-31162-7bef23d5238c.log`。

### 3.4 還原 SHA-256＋重跑綠

```text
ed95292a0a463c531254814ecb480f2fa2620ef13020c0baed7ea33a6c324416  crates/lt-inventory/src/repository.rs
68a8c257764429ea335f79b9d27af69ed095807c61419e5715a51924d4e863dd  crates/lt-pos/src/repository.rs
```

兩個值與 mutation 前及獨立 review 的原始值一致；整個 `crates/**` 以 169 個檔案的 SHA-256 manifest 再驗，**169 OK／0 FAILED／0 WARNING**，包括所有既有 migration。還原並重建 EE 後完整 run 綠（5662 ms），最終再連跑 3 次也全綠。

## 4. F-10：CE build 陷阱實證

1. 先執行 `cargo test --workspace --no-fail-fast` 製造 reviewer 所述 CE binary。該次重現命令漏帶整合測試 env，所以測試本身 exit 101（25 個 DB targets failed），但 `target/debug/lt-server` 已被 CE 覆寫；這一步只用來重現 binary 陷阱，**不作 CE 合格證據**。
2. 立即跑 `node e2e/concurrency.mjs`，在 preflight（未建 DB、未起 server）實得 exit 1：

```text
E2E_EE_BINARY_REQUIRED: .../target/debug/lt-server is a CE build or lacks the EE-only audit implementation;
cargo test --workspace can overwrite target/debug/lt-server with CE.
Run cargo build -p lt-api --bin lt-server --features ee and rerun E2E; refusing to start a non-EE server.
CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 residual_roles=0 database_dropped=true external_lemon_e2e_databases_observed=0
```

3. 帶正確 `TEST_DATABASE_URL` 重跑完整 CE suite：**258 passed／0 failed**；EE suite：**246 passed／0 failed**。
4. 重建 EE 後正常路徑：最終並發 3 次全綠；`node e2e/run.mjs` 亦 `E2E_PASS duration_ms=18957`。
5. 單元探針先紅（`assertEeServerBinary` 未匯出，1 failed）後綠：`node --test e2e/hardening.test.mjs` **14 passed／0 failed**。測試涵蓋 EE marker 接受、CE 具名拒絕及修復建議。

## 5. 最終回歸與 flaky 檢查

| 指令 | 實跑結果 |
| --- | --- |
| `node --test e2e/hardening.test.mjs` | **14 passed／0 failed** |
| `cargo fmt --all --check` | exit 0，無輸出 |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0，`Finished ... 17.47s`，0 error／0 warning |
| `cargo clippy -p lt-api --all-targets --features ee -- -D warnings` | exit 0，`Finished ... 4.46s`，0 error／0 warning |
| `cargo test --workspace --no-fail-fast`（帶 DB env） | **CE 258 passed／0 failed** |
| `cargo test -p lt-api --features ee --no-fail-fast`（帶 DB env） | **EE 246 passed／0 failed** |
| `cargo run -p lt-api --bin gen-openapi` 前後 `diff -u` | **0 行差異** |
| `node e2e/run.mjs` | `E2E_PASS duration_ms=18957`；DB／process／port／idle／secret／Chrome cleanup 全綠 |
| `node e2e/concurrency.mjs` 最終 run 1 | `E2E_CONCURRENCY_PASS duration_ms=4979`；C1–C9 全綠 |
| 同上最終 run 2 | `E2E_CONCURRENCY_PASS duration_ms=4600`；C1–C9 全綠，C9 waiters=10 |
| 同上最終 run 3 | `E2E_CONCURRENCY_PASS duration_ms=4585`；C1–C9 全綠，C9 waiters=10 |

三次成功數、409 業務碼、庫存、FIFO、分錄數及 ledger 數完全一致；無 5xx、deadlock、`lock_timeout`、transport error 或結果擺動。`node --check` 亦覆蓋四個入口及 shared helper。

最終 evidence：

- `/tmp/conc-hardening-final-1/evidence-35771-4cd905232f66.json`
- `/tmp/conc-hardening-final-2/evidence-36046-448c2f283883.json`
- `/tmp/conc-hardening-final-3/evidence-36316-b978b66512c6.json`

## 6. 禁區、清理與紀律

- 以 reviewer 動工前 checkpoint `6effc75` 逐 blob 比對 `crates/**`、既有 migrations、OpenAPI 及全部禁區（`docs/**` 除 `docs/orca-run.md`／`docs/trust-log.md`、`prototype/**`、根 `README.md`／`ENGINEERING.md`、根 compose、`.env*`、`guides/**`、`web-admin/**`、`pos-terminal/**`、`infra/**`、`.github/**`、`docker/**`、`scripts/**`）：**415 files，0 byte difference，0 missing**。
- `crates/**` 最終零改動；mutation 只存在於上述短暫實驗且已還原。OpenAPI 重生成前後亦 byte-identical。
- 全域 PostgreSQL 最終查詢：`lemon_e2e_databases=0`、`e2e_roles=0`、`idle_in_transaction=0`。
- 最終 ports `18130/18131/18132/18230/18231/18232/18330/18332` 全 `free`；每個 runner 自己的 residual process／unknown port／orphan Chrome 都為 0。
- 為執行原金路建立了 `pos-terminal/node_modules` 指向主 checkout 的 symlink；按 sandbox 注意事項保留，沒有對它 `mv`／`rm`／`ls`，不計 repo 內容改動。
- 無 `git add/commit/push/stash`、無刪檔、無根 compose、無 live `lemon` 業務流量、無 kill 非本次 run process。全量 `cargo test` 共兩次（第一次只重現 CE 陷阱且缺 env 失敗，第二次帶 env 全綠），未超過上限。

## 7. 覆蓋邊界

本報告只聲稱任務明文 C1–C9 的保證。F-05 的「同一商品兩倉」由 C6 覆蓋；reviewer 表內其他延伸建議（退貨 vs 銷售、調撥／收貨／盤點 vs 銷售、同 key 不同 payload、跨 org）**不在本次實作範圍，未聲稱已覆蓋**。
