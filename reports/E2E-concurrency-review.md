# E2E 並發（C1–C4）— 獨立驗證 review

> **Reviewer**：獨立 reviewer（未參與實作）
> **受審物**：`e2e/concurrency.mjs`（SHA-256 `1525bd0c896e256a5875fa071ee82f754ba44db832555e78e8be8e675afd9e9f`）
> **工作區**：`/Users/apple/orca/workspaces/open-lemontree/review-conc`（worktree `review-conc`）
> **裁定**：**E2E 並發 建議收貨（PASS）** — 詳見 §7

---

## 0. 執行環境與前置

| 項目 | 值 |
| --- | --- |
| PostgreSQL | 既有容器 `open-lemontree-postgres-1`（16.16），host 埠 5433 |
| 業務流量 | **零業務流量打去 live `lemon`**：runner 每次自建 `lemon_e2e_<pid>_<rand>`，結尾 `DROP DATABASE ... WITH (FORCE)` 並驗證 |
| Server | 自建 `target/debug/lt-server`（`cargo build -p lt-api --features ee --bin lt-server`），真 EE license（script 內自簽 ed25519） |
| API 埠 | `18330`（`E2E_API_PORT` 預設），每次 run 前後掃描殘留 |
| 憑證 | 由容器自身 env 於執行期衍生，**無明文密碼出現在 argv／transcript** |
| 禁區操作 | 未執行根 `docker compose`；未 kill 任何非本次 run 的 process；**0 殘留**（見 §5.4） |

---

## 1. 🔴 掃描器真偽（逐條讀碼）

### 1.1 真並發？—— 是

| 場景 | 碼位 | 事實 |
| --- | --- | --- |
| C1 | `concurrency.mjs:363-364` | `await Promise.all(Array.from({length:6}, (_,i) => api("POST","/api/v1/pos/checkout", {...})))` |
| C2 | 同上（同一迴圈，`scenario.initial/successes` 換數） | 同上，6 併發 |
| C3 | `concurrency.mjs:392-393` | `await Promise.all(Array.from({length:6}, () => api("POST", `/api/v1/pos/orders/${pending.id}/checkout`, {token, idempotencyKey: c3Key})))` |
| C4 | `concurrency.mjs:406-412` | 13 個 `api(...)` 在**陣列字面量建構時即同步發起**（`api` 是 `async fn`，函式體跑到第一個 `await`（即 `fetch(...)` 呼叫）前是同步的），再 `Promise.all(c4Calls.map(...))` |

**同時請求數核對（我數的 = 程式碼的）**

- C1：**6**（`Array.from({length:6})`），key 各自唯一 `e2e-C1-<runId>-<index>`（`:364`）→ 6 條不同金流路徑。
- C2：**6**。
- C3：**6**。
- C4：**12 讀 ＋ 1 寫 = 13**（`4×day-close` + `4×day-close/entries` + `4×trial-balance` + `1×checkout`，`:407-410`）。

**不是逐個 await**：C1/C2/C3 的 6 個 `fetch` 在**同一個 tick** 內被 `Array.from` 逐個發起（`api()` 內 `await fetch(...)` 前的程式碼同步執行），之後才 `Promise.all` 等待 → 6 條 TCP 連線同時在飛。C4 更早，13 條在陣列建構時就全部發出。

**無 retry／無 mock／無 browser**：`concurrency.mjs:2` 註釋與實作一致；`api()` 直接 `fetch(apiOrigin)` 打到真 `lt-server`；`preflight()`（`:177-188`）硬性檢查 `target/debug/lt-server` 存在、PostgreSQL 容器 running，否則 `fail()`。

### 1.2 斷言真唔真？—— 真

- 用 `node:assert/strict`（`:3`），**冇一個斷言係「印一行就算」**。每個 `assert.*` 失敗都會 throw。
- **失敗 → 非零 exit**：`:499-503` catch → `process.exitCode = 1` + `log("E2E_CONCURRENCY_FAIL ...")`；`finally` 仍做 cleanup。**全檔冇 `process.exit(0)`**。
- **關鍵斷言逐條列**：
  - `:368` `successful.length === scenario.successes`（C1 = 1、C2 = 3）
  - `:369` `rejected.length === 6 - successes`（5 / 3）
  - `:371-372` 每個被拒者 **HTTP 409 ＋ business code `INV_INSUFFICIENT_STOCK`**（兩個都斷）
  - `:232-234` `assertNoServerFailure`：**`status > 0`**（擋 transport error）、**`status < 500`**（擋 5xx）、回應 body 冇 `deadlock detected`／`40P01`
  - `:239` **server log** 掃 `deadlock detected|SQLSTATE 40P01` → deadlock 會令測試紅
  - `:242-278` `assertScenarioState`：stock 餘額 == `initial - successes`、**餘額 ≥ 0**、落單數 == 成功數、每單 `completed` 且有 journal、order id 唯一、journal id 唯一、FIFO `remaining_qty` 合計、**FIFO shape violation == 0**、**deficit layer == 0**、FIFO `remaining_value` == 餘額 × 10、stock ledger 淨額、**每個 journal `debit == credit`**、journal 只准出現 `1001/1201/4001/5101`、**FIFO total value == 帳 1201 餘額**、difference == 0
  - `:280-283` C3 專屬：`requests.length === 6`、**全部 HTTP 201**、**同一個 order id**、**同一個 journal id**
  - `:416-417` C4 併發期：讀全部 200、寫 201、**trial-balance `total_debit == total_credit`**
  - `:419-429` C4 靜止後：summary 六個欄位 == 明細合計、`sale_count === 6`、`gross_sales === 150`、`cogs_total === 60`、TB 再斷借貸平
  - `:433-434` TB 1201 `closing_balance` == FIFO total value
- **冇 silent skip**：
  - `api()` 的 `catch`（`:84-86`）**唔係吞錯**，而係把 fetch 失敗轉成 `{status:0, transport_error}`，隨即被 `:232` `assert.ok(response.status > 0, ...)` 攔 → 斷言失敗。實測傳輸失敗會令測試紅。
  - 唯一 `catch {}`（`:137`）只係 `stopChild` 對「已經退出嘅 process」嘅 SIGTERM 保護，與斷言無關。
  - 場景迴圈（`:356-383`）**冇條件式 return**：C1、C2 一定行；C3（`:386`）、C4（`:405`）一定行。`main()` 任何 throw 都會跳去 `:499` 令 exit code = 1。

### 1.3 C3 係唔係真同一個 idempotency key？—— 是（讀碼 ＋ 睇 request 內容）

- 碼：`:387` `const c3Key = \`e2e-C3-pending-${runId}\`` → `:388-390` 用 **同一個 `c3Key`** 建立 pending 單（`POST /api/v1/pos/orders`）→ `:393` 6 個 `POST /api/v1/pos/orders/<id>/checkout` **全部帶同一個 `idempotencyKey: c3Key`**。冇任何 index 差異化。
- 實測回應（run 1，`C3_RESPONSES`）：6 個 response 全部 `status:201`、`order_id` 全等 `c7e244e4-5385-4e1f-8d82-b1ccea222010`、`journal_entry_id` 全等 `ccab3df8-b42c-48cf-abdf-80e1b392e894`。
- 帳面：DB 只有 **1 張單、1 張 journal、1 條 `pos_sale` ledger**（`:246`、`:249`、`:258` 斷言）。
- 服務端對應機制：`lt-pos/src/repository.rs:648-651` `pg_advisory_xact_lock(hashtext('pos:checkout:<org>:<key>'))` → 同 key 併發會喺交易級 advisory lock 排隊；之後 `idempotent_existing`（`:653`）命中 replay。

---

## 2. 🔴 我自己做的 mutation（唔係只信作者）

### 2.1 mutation 內容

**繞過並發關鍵路徑上嘅行鎖**（移除三處 `FOR UPDATE`）：

| # | 檔案:行 | 原本 | mutation 後 |
| --- | --- | --- | --- |
| 1 | `crates/lt-inventory/src/repository.rs:98` | `... from warehouses where ... order by id for update` | 去掉 ` for update` |
| 2 | `crates/lt-inventory/src/repository.rs:121` | `... from warehouse_stock_balances where ... order by warehouse_id, product_id for update` | 去掉 ` for update` |
| 3 | `crates/lt-pos/src/repository.rs:448` | `select id from accounts where id=any($1) order by id for update` | 去掉 ` for update` |

三處必須一齊移除先有效：#1/#2 係庫存鎖（`lock_pairs`），#3 係科目鎖（`lock_accounts`）。我先做咗**只改庫存鎖**嘅分析：保留 #3 會令 6 條 checkout 在 `lock_accounts` 排隊，之後 `pos_movement_in_tx` 內第二次庫存讀取已係新值 → 只會得返優雅 409，**測試唔會紅**。即係「單一鎖唔夠，三個都要」——呢個係我實測前嘅推論，實測結果同推論一致。

### 2.2 mutation 結果：**RED** ✅

```
EXIT=1
C1_PASS success=1 rejected=5 stock=0.0000 ...              ← C1 竟然仲綠（見 §8 F-01）
E2E_CONCURRENCY_FAIL AssertionError [ERR_ASSERTION]: C2: HTTP 500 is forbidden;
  body={"code":"INTERNAL_ERROR","message":"POS 資料庫操作失敗，請稍候重試",
        "details":[],"request_id":"5e739ad9-cea3-466b-9495-f511cfe5a2b7"}
E2E_CONCURRENCY_EXIT code=1 duration_ms=2704
```

Server log（`lt-server-*.log`）：

```
ERROR lt_pos::repository: POS 資料庫操作失敗 error=error returned from database:
  fifo_allocations requires layer_id, quantity, unit_cost, cost and received_at at line 3913
ERROR tower_http::trace::on_failure: response failed classification=Status code: 500 Internal Server Error
```

**測試確實捉到鎖失效**（`assertNoServerFailure` 先觸發，fail message 精確指出 C2 + 500）。

### 2.3 點解係 500 而唔係「庫存 −1」？（重要：唔係測試 weakness，係 schema 防線）

我讀咗 live schema：

```
fifo_cost_layers_shape_check | CHECK ( ((layer_type='normal' AND original_qty>0 AND remaining_qty>=0 AND remaining_qty<=original_qty)
                                    OR (layer_type='deficit' AND original_qty=0 AND remaining_qty<=0)) )
warehouse_stock_balances     | （只有 FK/PK，quantity **冇** CHECK）
```

- `append_stock_ledger`（`crates/lt-inventory/migrations/0005_pos_fifo.sql:48`）自己讀 `v_balance` 並在 `v_balance+p_quantity<0` 時 `raise exception 'insufficient stock'` → 變 500。
- 出庫路徑若搶唔到正常 FIFO 層，會走 **deficit 層**（`layer_id=null`）→ 但 `fifo_allocations` shape 觸發器唔准 `layer_id` 為空 → **500**。
- 即係：**負庫存喺呢個 schema 係結構性唔可能靜靜哋發生**（層 CHECK 先擋），所有鎖失效都會以 **500 INTERNAL_ERROR** 現形。

**呢個係一個真 finding（見 §8 F-02）**：萬一將來真係有路徑走甩，後果係 500（唔係優雅 409）。而 E2E 嘅 `status < 500` 斷言就係唯一會即刻響嘅網。

### 2.4 還原 + SHA-256 逐位元組一致 ✅

```
還原前（記錄）：
  ed95292a0a463c531254814ecb480f2fa2620ef13020c0baed7ea33a6c324416  crates/lt-inventory/src/repository.rs
  68a8c257764429ea335f79b9d27af69ed095807c61419e5715a51924d4e863dd  crates/lt-pos/src/repository.rs
  1525bd0c896e256a5875fa071ee82f754ba44db832555e78e8be8e675afd9e9f  e2e/concurrency.mjs   （全程冇改過）

還原後（實測）：
  ed95292a0a463c531254814ecb480f2fa2620ef13020c0baed7ea33a6c324416  crates/lt-inventory/src/repository.rs   ✅ 一致
  68a8c257764429ea335f79b9d27af69ed095807c61419e5715a51924d4e863dd  crates/lt-pos/src/repository.rs        ✅ 一致
  1525bd0c896e256a5875fa071ee82f754ba44db832555e78e8be8e675afd9e9f  e2e/concurrency.mjs                    ✅ 一致

cmp（byte level）：inv: BYTE-IDENTICAL ／ pos: BYTE-IDENTICAL
```

**還原後重跑 → 綠**：

```
EXIT=0
C1_PASS success=1 rejected=5 stock=0.0000 fifo_remaining=0.0000 journals=1 sale_ledger=1 fifo_1201_difference=0.0000
C2_PASS success=3 rejected=3 stock=0.0000 fifo_remaining=0.0000 journals=3 sale_ledger=3 fifo_1201_difference=0.0000
C3_PASS http_201=6 unique_order=1 unique_journal=1 sale_ledger=1 stock=0.0000 fifo_1201_difference=0.0000
C4_PASS concurrent_reads=12 concurrent_writes=1 unexpected_5xx=0 deadlock=0 summary_equals_details=true fifo_1201_difference=0.0000
CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 residual_roles=0 database_dropped=true external_lemon_e2e_databases_observed=0
E2E_CONCURRENCY_PASS duration_ms=3302
```

---

## 3. 數字自己核（唔係抄 log 標題）

我由 `C*_DB_ASSERT` 嘅**原始 DB 快照**逐項覆算，唔係睇 `C*_PASS` 標題。

### 3.1 C1（庫存 1 件、6 併發）

- 6 個回應：**1 個 201**（`order_id=c3f464e8-…`, `order_status=completed`, `journal_entry_id=acd0f0ae-…`）＋ **5 個 409**，`business_code` 全部係 `INV_INSUFFICIENT_STOCK`（逐個睇過 5 個 request_id 各唔同 → 真係 5 條獨立失敗路徑，唔係重播）。
- DB：`balance = "0.0000"`（我覆算 `initial(1) − successes(1) = 0` ✅）
- `orders` = 1 張，`status=completed`、`journal_entry_id` 存在；`journals` = 1 張
- FIFO：`normal` 層 `original_qty=1.0000, remaining_qty=0.0000, remaining_value=0.0000, unit_cost=10.0000`
- `stock_ledger`：`purchase_receipt +1.0000 (cost 10.0000)` ＋ `pos_sale −1.0000 (cost 10.0000)` → 淨額 `1 − 1 = 0` ✅
- `fifo_1201`：`fifo_total_value = 0.0000` == `account_1201_balance = 0.0000`，`difference = 0.0000` ✅

### 3.2 C2（庫存 3 件、6 併發）

- 6 個回應：**3 個 201** ＋ **3 個 409 `INV_INSUFFICIENT_STOCK`**
- DB：`balance = "0.0000"`（`3 − 3 = 0` ✅）
- FIFO 層：`original_qty=3.0000, remaining_qty=0.0000, remaining_value=0.0000` → 覆算 `0 == 0 × 10` ✅
- `stock_ledger`：`purchase_receipt +3.0000 (total_cost 30.0000)` ＋ 3 條 `pos_sale −1.0000`（各 `total_cost 10.0000`）→ 淨額 `3 − 3 = 0` ✅；COGS 覆算 `10+10+10 = 30 == 3 × 10` ✅
- **3 張 journal 逐張覆算借貸**：每張 `debit = 35.0000`，`credit = 35.0000` ✅；行項全部係 `1001 D 25.0000 / 1201 C 10.0000 / 4001 C 25.0000 / 5101 D 10.0000` → `25+10 = 35 == 25+10` ✅
- `fifo_1201.difference = 0.0000` ✅

### 3.3 C3（同單同 key 6 併發）

- 6 個回應**全部 201**，`order_id` 全等 `c7e244e4-5385-4e1f-8d82-b1ccea222010`，`journal_entry_id` 全等 `ccab3df8-b42c-48cf-abdf-80e1b392e894`（我逐個 response 對過，6 個值完全一樣，唔係「睇第一個」）。
- DB：`orders` = 1、`journals` = 1、`stock_ledger` = `purchase_receipt +1` ＋ **只有 1 條** `pos_sale −1`（`reference_id` == 該 order id）→ **1 單 1 分錄** ✅
- `balance = 0.0000`，`fifo_1201.difference = 0.0000` ✅

### 3.4 C4（12 讀 ＋ 1 寫）

- 13 個回應：**12 × 200**（4 day-close + 4 day-close/entries + 4 trial-balance）＋ **1 × 201**（寫入）→ 0 個 5xx、0 個 transport error ✅
- **試算表借貸平（我自己計出嚟）**：`trial_debit = 280.0000`、`trial_credit = 280.0000` → **相等** ✅（並發期每個 trial-balance response 亦都逐個斷 `total_debit == total_credit`，`:417`）
- **總數 ≡ 明細（我自己加）**：`stableSummary` 六個欄位 vs `dayCloseSums(stableEntries)` 逐欄比對 → 相等 ✅；實測 `sale_count=6`、`gross_sales=150.0000`、`cogs_total=60.0000`
  - 覆算 `gross`：C1(1) + C2(3) + C3(1) + C4(1) = **6 單 × 25.0000 = 150.0000** ✅
  - 覆算 `cogs`：6 單 × 10.0000 = **60.0000** ✅
- TB `1201` `closing_balance` == C4 商品 FIFO `remaining_value` = **10.0000** ✅

---

## 4. Flaky 檢查（連跑 3 次，唔止 2 次）

| # | 時間 | Exit | C1 | C2 | C3 | C4 | duration |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 21:29:27 | 0 | success=1 rejected=5 stock=0.0000 fifo_1201_diff=0.0000 | success=3 rejected=3 stock=0.0000 | http_201=6 unique_order=1 unique_journal=1 | reads=12 writes=1 unexpected_5xx=0 deadlock=0 | 3309 ms |
| 2 | 21:31:12 | 0 | 同上 | 同上 | 同上 | 同上 | 2573 ms |
| 3 | 21:31:19 | 0 | 同上 | 同上 | 同上 | 同上 | 2365 ms |
| 4（還原後） | 21:36:19 | 0 | 同上 | 同上 | 同上 | 同上 | 3302 ms |

**4/4 全綠，每一個數字完全一致（唔係「大致綠」）**。冇任何一次出現 success count 擺動、冇 5xx、冇 deadlock、冇 transport error。**判定：唔 flaky**（我連跑咗 4 次，超過要求嘅 3 次）。

---

## 5. 失敗路徑質素

### 5.1 被拒請求（正常路徑）

- 全部 **HTTP 409** ＋ business code **`INV_INSUFFICIENT_STOCK`** ＋ 有 `request_id`（每個唔同）。
- **0 個 500、0 個 deadlock、0 個 transport error**（`assertNoServerFailure` 於每個場景都行，server log 亦掃過）。
- 對應服務端：`lt-inventory/src/repository.rs:147` `ErrorCode::InvInsufficientStock` → `lt-core/src/error.rs:62` 映射 `"INV_INSUFFICIENT_STOCK"`。

### 5.2 冇 5xx

正常 run 全部 response body 冇出現 `deadlock detected` / `40P01`；server log 掃描亦同樣乾淨。

### 5.3 唯一出現 500 嘅場景係 mutation（§2.2），即係**測試捉到嘅失敗**，唔係靜靜哋 500。

### 5.4 清理零殘留（每個 run 都驗）

```
CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0
             residual_roles=0 database_dropped=true external_lemon_e2e_databases_observed=0
```

- 自建 DB `lemon_e2e_<pid>_<rand>` → `DROP DATABASE ... WITH (FORCE)` → 再查 `pg_database` 得 0 ✅
- `lt-server` 以 `detached` process group 起，cleanup 用 `kill(-pid)` 收 ✅
- API 埠 18330 掃描：occupied=0、unknown=0 ✅
- `pg_stat_activity` idle-in-transaction = 0 ✅
- `pg_roles` 冇殘留 `lt_e2e_*` / `e2e_*` role ✅
- **我做完亦自查過**：本次 review 產生嘅 `lemon_e2e_*` DB 數 = 0，無孤兒 process（見 §7 交付時點）。

---

## 6. 回歸／禁區

### 6.1 `cargo fmt --all --check`

```
FMT_CHECK_PASS
```

### 6.2 禁區零差異（用 object store 內嘅 checkpoint 做 baseline）

基準 = `refs/orca/checkpoints/47ad6eafc5f25eaf5bb2e753/turn-9ca9e4627821ba6bfa23`（`6effc75`，2026-12-30 05:01:39，**最新一個未包含 `e2e/concurrency.mjs` 嘅 checkpoint** = 作者動工前狀態）。
逐 blob 比對（`git ls-tree -r` vs `git hash-object`）：

```
checkpoint=6effc75… same=1200 diff=3 missing=0
DIFF docs/orca-run.md          ← 允許（兩帳檔之一）
DIFF docs/trust-log.md         ← 允許（兩帳檔之二）
DIFF e2e/README.md             ← 允許（e2e/ 目錄）
NEW_IN_WORKTREE e2e/concurrency.mjs
NEW_IN_WORKTREE e2e/crash-restart.mjs   ← 另一任務（crash-restart）交付，唔屬本次範圍
NEW_IN_WORKTREE reports/E2E-concurrency*.{md,artifacts/}   ← 交付物
```

- **`crates/**` 零差異** ✅（1200 個檔案全部 byte 相同 → **既有 migration 亦逐位元組相同** ✅）
- **禁區零差異** ✅：`prototype/**`、根 `README.md`、`ENGINEERING.md`、`docker-compose*.yml`、`.env*`、`guides/**`、`web-admin/**`、`pos-terminal/**`、`infra/**`、`.github/**`、`docker/**`、`scripts/**` 全部 **0 個 DIFF**
- `docs/**` 只有 `docs/orca-run.md` ＋ `docs/trust-log.md` 兩個帳檔改動 → 符合「除兩帳檔」✅

### 6.3 Cargo 測試／lint／openapi（我獨立重跑）

| 指令 | 期望 | 實測 | 結果 |
| --- | --- | --- | --- |
| `cargo fmt --all --check` | 綠 | `FMT_CHECK_PASS` | ✅ |
| `cargo clippy --workspace --all-targets -- -D warnings`（CE） | 綠 | exit **0**（零 warning） | ✅ |
| `cargo clippy -p lt-api --all-targets --features ee -- -D warnings`（EE） | 綠 | exit **0**（零 warning） | ✅ |
| `cargo test --workspace --no-fail-fast`（CE） | **258** | **258 passed / 0 failed**（39 個 test binary，`CE_EXIT=0`） | ✅ 同作者宣稱一致 |
| `cargo test -p lt-api --features ee --no-fail-fast`（EE） | **246** | **246 passed / 0 failed**（`EE_TEST_EXIT=0`） | ✅ 同作者宣稱一致 |
| `gen-openapi` diff | **0** | 生成到 `/tmp/gen-openapi.json` 再 `diff -u openapi/openapi.json /tmp/gen-openapi.json` → **0 行** | ✅ |

> `gen-openapi` 我**冇**覆寫 repo 內嘅 `openapi/openapi.json`（只寫 `/tmp` 再 diff），以免越過「只准寫 report」嘅界線。

CE suite 內建嘅 OpenAPI 一致性測試亦直接綠：
`test m04_l01_checked_in_openapi_matches_generated ... ok`
（另有 `m01_openapi_31_spec_covers_routes_and_contract_schemas ... ok`、`m01_openapi_spec_round_trips_through_json ... ok`）

### 6.4 原 E2E `node e2e/run.mjs` 仍綠

```
RUN_MJS_EXIT=0
CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
E2E_PASS duration_ms=24311
```

**兩個環境前置（唔係作者嘅代碼問題，但值得記低）**：

1. `e2e/run.mjs` 要求 `pos-terminal/node_modules/vite`（`e2e/run.mjs:276-277` 會 `fail("pos-terminal dependencies missing; run npm ci --prefix pos-terminal")`）。本 worktree **冇** `node_modules`，離線安裝唔可行。為咗跑得起，我喺 `pos-terminal/node_modules` 掛咗一個指向主 checkout `node_modules` 嘅 **symlink**（僅為執行測試；**冇改任何 repo 檔案內容**；協調者已確認此 symlink 不計入 repo 改動）。
2. 第一次跑 `e2e/run.mjs` 失敗（`AssertionError: catalog audit missing; use an EE lt-server binary`）。**根因唔喺 run.mjs**：我先前 `cargo build --features ee` 出嘅 EE binary，被之後嘅 `cargo test --workspace`（無 ee feature）**覆寫**成 CE binary；cargo 對 ee fingerprint 判「fresh」而**冇重新 link**。`touch crates/lt-api/src/bin/server.rs`（只改 mtime，內容 SHA-256 保持 `97377634783ec6f3da3ff3b1f3f5f7c04999a271ec481e3ba56bccfaf46ffa07` 不變）後重建 EE binary → `run.mjs` 即刻綠。
   → **呢個係一個真陷阱，值得寫入 `docs/orca-run.md`**：`cargo test --workspace` 會令 `target/debug/lt-server` 變成 CE 版，任何之後用 `target/debug/lt-server` 嘅 E2E 都會**靜靜哋用錯 build**（`run.mjs` 有斷言捉到，`concurrency.mjs` 冇——但 concurrency.mjs 本身會自己簽 EE license，所以唔受影響）。

---

## 7. 最終裁定

**「E2E 並發 建議收貨（PASS）」**

五個必要條件逐項對上：

| 條件 | 結果 | 證據 |
| --- | --- | --- |
| 真並發 | ✅ | 6／6／13 個 `fetch` 同一 tick 發出（§1.1） |
| 斷言真 | ✅ | 30+ 條 `assert.*`，冇 silent skip，失敗 → exit 1（§1.2） |
| 我嘅 mutation 紅 | ✅ | 移除三處 `for update` → C2 HTTP 500 → **exit 1**（§2.2） |
| 3 次穩定 | ✅ | 連跑 4 次全綠、數字完全一致（§4） |
| 失敗優雅 | ✅ | 全部 409 + `INV_INSUFFICIENT_STOCK`，0 個 5xx／deadlock／transport error（§5） |

補：**mutation 還原後 SHA-256 逐位元組一致 + 重跑綠**（§2.4）、**crates/** 與**禁區**零差異（§6.2）、**回歸全綠**（fmt／clippy CE+EE／CE 258／EE 246／openapi diff 0／`e2e/run.mjs` PASS，§6.1–§6.4）。

**同時有 1 個 HIGH 級覆蓋缺口（F-03：死鎖避免邏輯未被測到）同 2 個 MEDIUM（F-01、F-02）**。呢三個係**覆蓋缺口／設計建議**，**唔係** `concurrency.mjs` 嘅斷言缺陷，亦**唔影響**今次收貨裁定——但如果之後擴大並發測試範圍，應優先補 F-03。

---

## 8. 新 findings（未覆蓋嘅並發情境／可改进点）

### F-01（MEDIUM）**C1 對「鎖失效」係弱探針；真正嘅探針係 C2**

我嘅 mutation 之下 **C1 仲係綠**（1 success + 5 × 優雅 409），只有 C2 紅。原因：C1 只有 1 件貨，輸家喺 `pos_movement_in_tx` 內**第二次**讀庫存時已經係新值（0），所以仍然得到優雅 409。
→ **含意**：如果將來有人只保留 C1、刪走 C2，個 E2E 就捉唔到鎖失效。建議（唔喺本次改動範圍）喺 C1 註明「C1 唔係鎖探針，C2 才是」，或者喺 mutation 說明／`docs/orca-run.md` 寫低。

### F-02（MEDIUM）**鎖失效嘅後果係 500 INTERNAL_ERROR，唔係優雅 409**

`append_stock_ledger`（`0005_pos_fifo.sql:48`）嘅 `v_balance` 檢查同 `fifo_allocations` shape 觸發器都係 **DB 層**，一旦 Rust 行鎖失效，結果係 `INTERNAL_ERROR`（500）。schema 令「靜靜哋負庫存」唔可能，但 500 對 POS 前端係壞 UX（客人見「請稍候重試」而唔係「庫存不足」）。
→ 建議（唔喺本次改動範圍）：將 `append_stock_ledger` 嘅 DB exception 映射去 `INV_INSUFFICIENT_STOCK`／409（而唔係一律 `INTERNAL_ERROR`）。

### F-03（HIGH，覆蓋缺口）**死鎖避免邏輯其實冇被呢個 E2E 測到**

`lock_pairs` 嘅設計註釋（`lt-inventory/src/repository.rs:477-478`）講明「按 warehouse_id, product_id 升序鎖定，避免並發單據互等死鎖」。但 **C1/C2/C3 嘅購物車都只有一條行**（`posInput()` `:189-196` 固定 1 條 line），所以：
- 所有 6 條併發請求嘅**鎖順序完全一樣** → 唔可能形成鎖環；
- `assertNoServerFailure` 掃 deadlock 嘅嗰段（`:234`、`:239`）因此**從來冇真正有機會觸發**。
→ **建議**：加一個場景 C5：兩張單，行項順序**相反**（單 A = [P1,P2]、單 B = [P2,P1]），同時結帳，斷 0 deadlock、0 5xx、庫存正確。呢個先真正測到「升序鎖定」嘅價值。

### F-04（MEDIUM）**同一 idempotency key 由零開始 6 併發 checkout 未測**

C3 係「先建 pending 單，再 6 併發 checkout 同一張單」。**未測**「唔先建單，6 併發 `POST /pos/checkout` 帶同一個 key」——即係直接考 `pg_advisory_xact_lock` ＋ `idempotent_existing` 由頭到尾嘅 replay 路徑（`lt-pos/src/repository.rs:648-656`）。
→ 建議 C6：6 併發同 key 全新 checkout → 斷 1 單 1 journal 1 ledger。

### F-05（MEDIUM）**未覆蓋嘅其它並發情境**

| 情境 | 涉及碼 | 為何要測 |
| --- | --- | --- |
| 退貨 vs 銷售（同一 FIFO 層） | `pos_return_in_tx`（層容量 CHECK `remaining_qty <= original_qty`） | 退貨還原層同銷售扣層撞埋，FIFO 成本／1201 會歪 |
| 調撥 vs 銷售（同一倉同一商品） | `complete_transfer_in_tx` | 調撥出倉扣層 vs 結帳扣層，行鎖次序唔同 |
| 收貨 vs 銷售 | `purchase_receipt_in_tx` | 建層 vs 扣層 |
| 同一商品、**兩個倉**併發 | `lock_pairs` 排序 key | 跨倉分配雖然理直氣壯，但冇測過 |
| 盤點 vs 銷售 | `approve_stock_take_in_tx` | 盤點調整 vs 結帳 |
| 同 key **唔同 payload** 併發 | `conflict("同一 Idempotency-Key 不可重用於不同結帳內容")` | 呢個 409 路徑喺併發下冇測 |
| 跨 org 併發 | 全部 | 成個 E2E 只有一個 org，org 隔離喺併發下冇測 |

### F-06（LOW）**`fifo_1201` 不變式係「全庫」層級，唔係「每商品」層級**

`stateSql`（`concurrency.mjs:223-227`）嘅 `fifo_total_value` 係 `sum(remaining_value) from fifo_cost_layers`（**冇 product filter**），`account_1201_balance` 亦係全帳。若果兩個商品嘅錯帳互相抵銷，呢條斷言仍然綠。現時有 `purchaseLayers` per-product 覆算（`:253-255`）做部分補償，但「每商品 FIFO 價值 == 該商品對應 1201」呢個更強嘅不變式未斷。
→ 建議（唔喺本次改動範圍）：`stateSql` 改成 per-product scope。

### F-07（LOW）**併發量偏細（6／13），未探 lock_timeout／高競爭**

6 條請求不足以令 PostgreSQL 排隊到 `lock_timeout`，亦測唔到「高競爭下 deadlock detector 有冇介入」。若要穩定性（唔係正確性）保證，可以加一個 30–50 並發嘅壓力檔案，但**唔建議**放入主 E2E（會令 CI 慢同易 flaky）。

### F-08（LOW）**C4 只驗「靜止後」嘅 summary ≡ 明細，冇驗「併發期間」每個回應內部一致**

`:415-418` 對併發期嘅 12 個讀只斷 HTTP status 同 TB 借貸平；summary ≡ 明細 係喺寫入結束、**靜止之後**（`:419-425`）比對。若果併發期間某一個 day-close 回應回傳咗「撕裂」嘅部分數（gross=0 但 sale_count=3），測試**唔會**捉到。
→ 建議：對每個併發期 day-close 回應都斷 `gross_sales >= 0`、`sale_count >= 0`，以及 `sale_count <= 6`。

### F-09（INFO）**`e2e/crash-restart.mjs` 同時 new 咗出嚟**

worktree 對 baseline 顯示 `e2e/crash-restart.mjs` 亦係新檔（屬 crash-restart 任務，唔屬本次範圍）。提請協調者注意：兩份交付物喺同一 worktree 同時落地，唔好當成單一交付物睇。

### F-10（MEDIUM）**`cargo test --workspace` 會令 `target/debug/lt-server` 變成 CE 版，之後嘅 E2E 會靜靜哋用錯 build**

實測：`cargo build --features ee --bin lt-server` → `cargo test --workspace` → `target/debug/lt-server` 被 CE 版覆寫；之後 `cargo build --features ee` 會因為 fingerprint 判「fresh」而**唔重新 link**，binary 依然係 CE 版。`e2e/run.mjs` 有斷言捉到（`catalog audit missing`），但**其他**靠 `target/debug/lt-server` 嘅 runner 未必捉到。
→ 建議（唔喺本次改動範圍）：（a）`e2e/README.md` / `docs/orca-run.md` 加一句「跑 E2E 前必須 `--features ee` 重新 build，並確認 fingerprint 令 binary 被重新 link」；或（b）各 runner 喺 preflight 斷言 server binary 真係 EE（例如讀 `/api/v1/...` 嘅 EE-only 行為／版本標記），而唔係淨係斷言檔案存在。

---

## 9. 交付與紀律

- **唯一寫入嘅檔案**：`reports/E2E-concurrency-review.md`（本檔）。輔助檔全部喺 `/tmp`（`/tmp/lt-e2e-env.sh`、`/tmp/mut-backup/`、`/tmp/conc-*.log`、`/tmp/tree-diff.sh`、`/tmp/treediff-*.txt`）。
- **冇** `git add` / `commit` / `push` / `stash`；**冇**刪檔；**冇**跑根 `docker compose`；**冇**用 live `lemon` 做業務流量；**冇**kill 非本次 run 嘅 process。
- mutation 期間改過嘅兩個 `crates/**` 檔案已用 `cp` 由 `/tmp/mut-backup/` 還原，`cmp` byte-identical、`sha256sum` 一致（§2.4）。
- **`crates/lt-api/src/bin/server.rs` 只係 `touch`（改 mtime）** 逼 cargo 重新 link EE binary，**內容 SHA-256 前后一致**（`97377634783ec6f3da3ff3b1f3f5f7c04999a271ec481e3ba56bccfaf46ffa07`）；tree diff 再驗 `crates/**` 依然 **0 差異**（§6.2）。
- `pos-terminal/node_modules` 係一個我為跑 `e2e/run.mjs` 而建立嘅 **symlink**（見 §6.4）；依協調者指示**保留不動**（不 mv／不 rm／不 ls），且**唔計入** repo 改動。

## 10. 最終殘留檢查（review 結束時）

| 項目 | 值 | 判定 |
| --- | --- | --- |
| `pg_database` where `lemon_e2e_%` | **0** | ✅ |
| `pg_roles` where `lt_e2e_%` / `e2e_%` | **0** | ✅ |
| `pg_stat_activity` idle-in-transaction | **0**（中途見到 2 個係 transient，重查已消失） | ✅ |
| 本次嘅 `lt-server` / `vite` process | **0** | ✅ |
| API 埠 18330 / 18130 / 18131 / 18132 | 全部 **free** | ✅ |
| `crates/**` vs baseline | **0 差異**（1200 blob 相同） | ✅ |
| 禁區 vs baseline | **0 差異**（只有 `docs/orca-run.md` + `docs/trust-log.md` 兩個允許帳檔） | ✅ |
