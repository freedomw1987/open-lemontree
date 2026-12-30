# E2E 覆蓋擴充 — 錢路、權限、rollback、跨日退貨

日期：2026-12-30（HKT）  
範圍：`e2e/run.mjs`、`e2e/README.md`；產品／前端行為零改動。  
執行環境：真 Chrome、真 EE `lt-server`、真 PostgreSQL；每次使用獨立 `lemon_e2e_*` DB。

## 0. 結論

原八階段全部保留，新增 S1–S7 全部實作並有 HTTP＋DB／UI 真斷言。最終連跑兩次全綠：

```text
FINAL_RUN_1B_EXIT=0
E2E_PASS duration_ms=12118 evidence=/tmp/e2e-coverage/final-run-1b/evidence-89651-db07911e23f9.json
FINAL_RUN_2B_EXIT=0
E2E_PASS duration_ms=9123 evidence=/tmp/e2e-coverage/final-run-2b/evidence-90093-c2a849177b67.json
```

修改前八階段 baseline 為 `10734ms`。最終兩輪為 `12118ms`／`9123ms`：一輪慢 1.384s、一輪快 1.611s，未見固定或持續增長；差異屬本機 Chrome／server 啟動波動。兩輪的 S6 order UUID 與 return UUID 均各自不同，沒有跨執行共用變數或 DB fixture。

## 1. 各情境斷言與實跑證據

### S1 — 部分退貨（FIFO＋錢路）

原銷售 3 件：`2@10 + 1@20`，總額 75、原 COGS 40；退 1 件必須使用原第一層，而不是現時任意庫存層。

```text
HTTP POST /api/v1/pos/orders/{id}/returns = 201
response refund_amount=25.0000 cogs_amount=10.0000
fifo_allocations = [{ original_first_layer_id, quantity=1, unit_cost=10, cost=10 }]
status=partially_refunded refunded_total=25.0000 balance=4.0000
stock_ledger: movement_type=pos_return quantity=1 unit_cost=10 total_cost=10 reference_id=<return UUID>
restored original layer: remaining_qty=1 unit_cost=10
journal: 1001 Cr25 / 4002 Dr25 / 1201 Dr10 / 5101 Cr10；debit 35 = credit 35
audit: pos.return.completed，entity_id=<同一 return UUID>
S1_PASS http=201 refund=25 unit_cost=10 stock=4 journal=balanced
```

同時斷言 journal 只有 `1001/1201/4002/5101` 四個預期科目，避免額外錯科目被借貸總和掩蓋。

### S2 — 取消 pending 單

```text
POST /pos/orders = 201（pending）
POST /pos/orders/{id}/cancel = 200（cancelled）
POST /pos/orders/{id}/checkout（原 idempotency key）= 409
DB status=cancelled journal_entry_id=null journal_count=0 ledger_count=0 balance=4.0000（與 S1 後相同）
audit_actions=[pos.order.created,pos.order.cancelled]
success_checkout_audit_count=0
```

因此「取消後再 checkout 唔准成功」不是只看 body；HTTP、庫存、分錄、審計均有守門。

### S3 — 多門店 Scope 隔離

真建店 B、倉 B、店 B pending 單，以及只綁店 A／倉 A 的收銀員：

```text
跨店 B 開單 = 403 AUTH_SCOPE_DENIED
指定店 B 列表 = 403；指定不存在越界店 UUID 同樣 = 403
兩者 message 相同、details 相同（request_id 不作業務比較）
不指定店的列表 = 200 total=4 = DB store A order count=4
DB store B order count=1（被拒寫入沒有新增）
list／error 不含店 B UUID、店名、倉 B UUID、店 B 單 UUID／單號
cashier_audit_actions=[auth.login] cashier_success_business_audits=0
```

### S4 — 401／403 零變更

無 token 開單回 401；只有 `pos:read` 的員工 token 開單回 403。兩次請求前後關鍵表計數完全一致：

```text
products        1 -> 1
sales_orders    5 -> 5
sales_order_lines 5 -> 5
sales_payments  5 -> 5
stock_ledger    8 -> 8
journal_entries 4 -> 4
journal_lines  16 -> 16
audit_logs     27 -> 27
unauthenticated_success=0 reader_business_success=0
S4_PASS no_token=401 read_only_token=403 db_before_equals_after=true
```

### S5 — 審計失敗令業務 rollback

在一次性 DB 真建 `BEFORE INSERT` trigger，對 `audit_logs` 每次插入拋出 `e2e forced audit insert failure`，再透過真 HTTP 更新商品名：

```text
PUT /catalog/products/{id}（audit trigger 存在）= 500
完整 products row JSON before == after（包括 name、updated_at 等）
audit_logs count 33 -> 33
移除臨時 trigger／function
PUT /catalog/products/{id} = 200，新名成功落 DB
recovery_audit_count=1 failure_trigger_count=0
S5_PASS forced_audit_insert_failure_http=500 product_before_equals_after=true audit_rows_added=0 recovery_http=200
```

額外有 `Number.isInteger` 斷言確保 audit count 來自真 DB 數字；兩次最終 evidence 均為 `33/33`，不是 `null` 或 NaN。

### S6 — 跨日全退＋兩日日結不變式

前一日開 1 件 40 元（成本 12），今日全退 40。每次 run 各自由該次 HTTP response 取 `crossDayOrder`／`crossDayReturn`；調整歷史時間後，`sales_orders_update_guard` 與 `sales_returns_update_guard` 均驗證恢復為 `O`（enabled）。

兩日各執行三方對帳：

1. `/pos/day-close` summary；
2. `/pos/day-close/entries` 逐列加總；
3. 獨立 SQL 直接查 sales orders／returns／return lines／stock ledger／payments。

六個 entries 共有欄位 `gross_sales/discount_total/refund_total/net_income/sale_count/return_count` 全部 `summary == sum(entries) == independent SQL`；另對 COGS、gross profit、cash gross／refund／net 與獨立 SQL 對帳。

| 本地日 | gross | discount | refund | net | COGS | gross profit | sale | return | cash net |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 2026-12-29（原單日） | 40 | 0 | 0 | 40 | 12 | 28 | 1 | 0 | 40 |
| 2026-12-30（退貨日，含金路其他交易） | 225 | 0 | 65 | 160 | 138 | 22 | 3 | 2 | 160 |

原單日 entries 含跨日銷售 UUID、不含今日 return UUID；退貨日含 return UUID、不重複原銷售 UUID。兩次最終 run 均輸出同樣數字，且 order／return UUID 各自獨立。

### S7 — 快掃連打（真 Chrome keyboard wedge 模擬）

只手動聚焦條碼框一次；三次 `keyboard.type(barcode, {delay:0}) + Enter`，每次等待該次掃描完成後立即下一次，不再手動聚焦：

```text
scan 1/2/3：active_aria=條碼掃描 active_value="" cart_line_inputs=1
final_quantity=3 cart_lines=1 refocused_manually_between_scans=false
S7_PASS rapid_barcode_enter_scans=3 focus_after_each=條碼掃描 input_cleared=true
```

這證明瀏覽器 keyboard-wedge 路徑與 focus guard，不是實體掃描器 hardware 認證。

## 2. Mutation 證明（故意改壞 → 紅 → SHA-256 還原）

### S1：反轉退貨 FIFO 層

暫時將 `refund_allocations` 的原層迭代由正序改為 `.iter().rev()`，重 build 真 server：

```text
S1_MUTATION_EXIT=1
E2E_FAIL AssertionError: S1 original-layer FIFO COGS: actual=20.0000 expected=10
CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
E2E_EXIT code=1 duration_ms=7873
```

還原前後 SHA-256：

```text
68a8c257764429ea335f79b9d27af69ed095807c61419e5715a51924d4e863dd  crates/lt-pos/src/repository.rs
S1_RESTORE_SHA256_OK
```

### S2：故意讓 cancelled 單 checkout 回成功

暫時在 `complete_order_tx` 對 `cancelled` 直接回 order model，令真 API 回 201：

```text
S2_MUTATION_EXIT=1
E2E_FAIL AssertionError: POST /api/v1/pos/orders/{id}/checkout: HTTP 201, expected 409/422
CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
E2E_EXIT code=1 duration_ms=7799
```

還原前後同樣為 `68a8c257…4e863dd`，`S2_RESTORE_SHA256_OK`；還原後已重新 build，再跑出本報告兩次最終綠燈。兩個 mutation 都是暫時測試注入，最終產品碼無差異。

## 3. 硬失敗與 Node 探針

```text
node --check e2e/run.mjs = 0
node --test e2e/hardening.test.mjs：tests 8 / pass 8 / fail 0
CHROME_PATH=/nonexistent node e2e/run.mjs：
INVALID_CHROME_EXIT=1
E2E_FATAL: CHROME_PATH points to a missing Chrome/Chromium executable: /nonexistent; explicit overrides never fall back
CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
E2E_EXIT code=1 duration_ms=79
```

兩次最終 E2E 的 `CLEANUP_ASSERT` 都是由真 process／port／DB 檢查計算，全部 `residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true`；secret scan 亦為 keyword／exact value 0 命中。

## 4. Rust／OpenAPI 回歸（逐條前台執行）

| 指令 | 結果 |
|---|---|
| `cargo fmt --all --check` | exit 0，無輸出 |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0，Finished，0 warning |
| `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | exit 0，Finished，0 warning |
| `cargo test --workspace --no-fail-fast` | exit 0；**CE_PASSED=256 CE_FAILED=0 CE_IGNORED=0** |
| `cargo test -p lt-api --features ee --no-fail-fast` | exit 0；**EE_PASSED=244 EE_FAILED=0 EE_IGNORED=0** |
| `cargo run -p lt-api --bin gen-openapi -- /tmp/e2e-coverage/openapi.json`＋diff | **OPENAPI_DIFF_EXIT=0 OPENAPI_DIFF_LINES=0** |

全量 `cargo test` CE／EE 各只跑一次，沒有指令超過 10 分鐘。

## 5. 改動邊界、migration、外部清理

任務開始時對 408 個禁區／產品／前端／migration 相關檔記錄 SHA-256；完成後重新計算：

```text
FORBIDDEN_HASH_DIFF_EXIT=0 LINES=0 FILES=408
```

包含 `docs/**`、`prototype/**`、根 README／ENGINEERING、根 compose、`.env.example`、`guides/**`、`web-admin/**`、`pos-terminal/**`、`infra/**`、`.github/**`、`docker/**`、`crates/**`（含既有 migrations）全部無差異。最終只留下：

- `e2e/run.mjs`：新增 S1–S7 及 evidence；
- `e2e/README.md`：情境清單＋CI 前置條件／跑法（沒有修改 `.github/**`）；
- `reports/E2E-coverage.md`：本報告。

外部（不只信 runner 自報）最終檢查：

```text
e2e_databases=0
e2e_idle_in_transaction=0
global_idle_in_transaction=0
18130 free / 18131 free / 18132 free
residual_e2e_processes=0
live_products=0
live_sales_orders=0
live_audit_logs=0
live_webhook_deliveries=0
live_stock_ledger=0
```

E2E 業務流量只進一次性 `lemon_e2e_*`；沒有呼叫根 `docker compose`，沒有用 live `lemon` 做 E2E 業務寫入，沒有 `git add/commit/push/stash`，沒有刪檔。

## 6. 殘留風險（本次仍未覆蓋）

- **真熱感打印機**：仍以 Chrome print-to-PDF MediaBox／文字驗證，未驗實體 58／80mm 機型、驅動及切刀。
- **Safari／Firefox／其他瀏覽器**：只跑真 Chrome，未覆蓋 Safari 的列印、focus 與鍵盤差異。
- **真掃描器 hardware**：S7 是 keyboard wedge 模擬，未覆蓋實體掃描槍前綴／後綴、IME、USB 延遲、極端連打或硬件掉字。
- **多實例／並行 deployment**：單一 `lt-server`；未驗多 instance webhook claim 競爭、共享 DB 並發或 rolling deploy。
- **least-privilege runtime**：E2E server 沿用 owner URL；未以 `lt_app` 最小權限 runtime URL 跑完整金路。
- **Webhook 失敗路徑**：現有金路仍只驗成功 HMAC 派送，未擴展 401／timeout、retry、dead-letter。
- **其他時間環境**：S6 覆蓋 HKT 跨日，不覆蓋 DST 地區；production static serving、真負載效能亦不在本次範圍。
