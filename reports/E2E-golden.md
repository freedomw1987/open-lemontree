# E2E 金路交付報告（真瀏覽器＋真 server＋真 DB）

日期：2026-12-29  
任務：E2E-1／`task_e8ab53396cf0`  
結果：**PASS**。正式連跑兩次全綠；最終 source 再跑一次亦全綠。兩個 mutation 分別準確變紅，還原 SHA-256 完全一致；錯 DB 硬失敗；清理、全量回歸及禁區檢查通過。

## 1. 交付與基建設計

新增：

- `e2e/run.mjs`：唯一執行入口，包含 preflight、一次性 DB、server／Vite／mock webhook 生命週期、真 Chrome、八步斷言及 `finally` 清理。
- `e2e/README.md`：執行方法、前置條件、覆蓋及清理契約。
- `reports/e2e-golden/`：正式 console log、去敏 evidence JSON、真 PDF、mutation 紅燈及 hard-fail log。
- 本報告。

### 點解揀 `run.mjs` 而唔係 `run.sh`

Node 可以在同一個 `try/finally` 管理五種外部資源，直接做 HMAC、JSON、decimal assertion 及 PDF MediaBox 檢查；毋須在 shell 拼 SQL／JSON，亦毋須新增 `pg` dependency 或改前端 package。失敗訊息及 cleanup error 都可以統一非零退出。

### 點解揀 `pos-terminal`

POS 就是產品主生意流程，而且 `pos-terminal/scripts/print-smoke.mjs` 已有真 `puppeteer-core` Chrome 選擇及 PDF.js MediaBox 驗證可重用。Catalog／inventory 用真 API 準備；掃碼、checkout、日結及收據列印走真 POS UI，沒有 request interception 或 API mock。

### DB／server／EE audit 路徑

- `TEST_DATABASE_URL` 只提供 owner 連線模板；preflight 強制其 database 名為 `lemon`，以防誤配。
- 每輪生成 `lemon_e2e_<pid>_<random>`，真 `lt-server` 啟動時按 `crates/*/migrations` 自動 migration，全部商業流量只去該一次性 DB。
- API `18130`、Vite `18131`、本地簽名接收端 `18132`，均可由 env 改。
- server 以 `--features ee` build；runner 用一次性 Ed25519 key 離線簽發 24 小時測試 License，啟用真 `EeAuditHook`。這是必要條件：開發首輪證明只用 EE binary 而無 `audit_log` License 時，audit hook 合法 no-op，會令 catalog audit 斷言變紅。
- Chrome 選擇順序與 print smoke 相同；缺 Chrome、DB、binary、npm dependencies 或 container 都 hard fail，沒有 silent skip。

## 2. 每步斷言與實跑證據

以下為正式 run 2 的代表性值；run 1／run 2／final 的完整 console 分別在：

- `reports/e2e-golden/run-1.log`
- `reports/e2e-golden/run-2.log`
- `reports/e2e-golden/final-state.log`
- 去敏 JSON：`reports/e2e-golden/run-1-evidence.json`、`run-2-evidence.json`
- 真 PDF：`reports/e2e-golden/run-1-receipt.pdf`、`run-2-receipt.pdf`

| 步驟 | HTTP／UI 斷言 | DB／其他強斷言 | 實跑結果 |
|---|---|---|---|
| 1 登入 | setup 201、login 200、`/auth/me` 200；token 注入真 UI | `/auth/me` user ID 等於 setup admin ID | `e2e-admin@lemon.test`、`Super Admin` |
| 2 商品 | catalog POST 201 | `products` row 的 SKU／barcode／price 精確；`catalog.product.created` 對同一 product UUID | price `25.0000`，audit 存在 |
| 3 入庫 | 兩次 receipts 均 201（2@10、4@20） | balance `6.0000`；兩條 receipt ledger；兩層 FIFO；兩行 `inventory.receipt.created` | layers `2/2@10`、`4/4@20` |
| 4 POS 銷售 | 真 Chrome 掃同一 barcode 三次；checkout 201；成功收據 dialog | order `completed`、total `75`、COGS `40`、兩個 FIFO allocation；stock `3`；`pos_sale=-3`；journal 借貸平衡；POS audit | `1001 Dr75 / 4001 Cr75 / 5101 Dr40 / 1201 Cr40`；舊層餘 0、新層餘 3 |
| 5 日結 | 真 Summary UI `/day-close` 200、`/entries` 200 | `gross_sales/discount/refund/net_income/sale_count/return_count` 每項總數等於明細之和；COGS 40、毛利 35；cash 75 | HKT 日窗 `2026-12-28T16:00:00.000Z` 至 `2026-12-29T15:59:59.999Z`，全部相等 |
| 6 列印 | 原成功收據 dialog 由真 Chrome print-to-PDF | PDF 1 頁、含單號、80mm MediaBox 容差 1pt | `227.03999pt`，預期 `226.77165pt`，1 頁 |
| 7 插件派送 | mock HTTP receiver 真收到 `order.completed` | 獨立 HMAC-SHA256＋timestamp 驗證；delivery `delivered / attempt_count=1 / last_status_code=200`；插件註冊 audit | `signature_verified=true`、`timestamp_verified=true` |
| 8 審計 | — | 必需 action 全齊；`password_hash`／`token` 掃描 0 | 8 行 audit、7 類 distinct action、sensitive hits 0 |

Run 2 的實際關鍵輸出：

```text
HTTP_ASSERT browser POST /api/v1/pos/checkout status=201 order_id=62b14857-29f6-4275-8026-6ca1f6634caa order_no=SO-62B1485729F6
DB_ASSERT pos_sale {"status":"completed","balance":"3.0000","sale_ledger":{"quantity":"-3.0000","unit_cost":"13.3333","reference_id":"62b14857-29f6-4275-8026-6ca1f6634caa"},"remaining_layers":[{"remaining_qty":"0.0000","unit_cost":"10.0000"},{"remaining_qty":"3.0000","unit_cost":"20.0000"}],"journal":[{"code":"1001","debit":"75.0000","credit":"0"},{"code":"1201","debit":"0","credit":"40.0000"},{"code":"4001","debit":"0","credit":"75.0000"},{"code":"5101","debit":"40.0000","credit":"0"}],"audit":{"action":"pos.checkout.completed","entity_id":"62b14857-29f6-4275-8026-6ca1f6634caa"}}
WEBHOOK_RECEIVED {"event_id":"388dab76-3b25-4c0d-855f-46d42672ff11","event_type":"order.completed","schema_version":"v1","order_id":"62b14857-29f6-4275-8026-6ca1f6634caa","timestamp":"1798556955","signature":"sha256=5bd68b66ffb4630958e65bd4623558e6af9e1cc99a9f16fe753ff19a243c8a10","signature_verified":true,"timestamp_verified":true}
STEP5_PASS timezone=Asia/Hong_Kong from=2026-12-28T16:00:00.000Z to=2026-12-29T15:59:59.999Z totals_equal_details=true
PDF_ASSERT {"file":"/tmp/open-lemontree-e2e-golden/run-2/receipt-52506-8c66eb1e6966.pdf","pages":1,"bytes":117485,"width_pt":227.03999,"expected_width_pt":226.7716535433071,"contains_order":true,"media_boxes":[{"width":227.03999,"height":906.95996}]}
DB_ASSERT webhook_delivery {"event_id":"388dab76-3b25-4c0d-855f-46d42672ff11","event_type":"order.completed","status":"delivered","attempt_count":1,"last_status_code":200,"plugin_audit":"plugins.plugin.registered"}
DB_ASSERT audit_final {"actions":["accounting.journal.posted","auth.login","catalog.product.created","inventory.receipt.created","plugins.plugin.registered","pos.checkout.completed","setup.initialized"],"row_count":8,"sensitive_hits":0}
E2E_PASS duration_ms=4537 evidence=/tmp/open-lemontree-e2e-golden/run-2/evidence-52506-8c66eb1e6966.json
```

## 3. 連跑兩次全綠＋最終 source 驗證

指令均為：

```sh
TEST_DATABASE_URL='postgres://lemon:<password>@127.0.0.1:5433/lemon' \
  E2E_ARTIFACT_DIR=/tmp/open-lemontree-e2e-golden/run-N \
  E2E_LOG_FILE=reports/e2e-golden/run-N.log node e2e/run.mjs
```

| Run | Step 1–8 | Cleanup | Exit | 耗時 |
|---|---|---|---|---|
| 1 | 全部 PASS | DB dropped、0 idle、0 殘留 | 0 | **6.688s** |
| 2 | 全部 PASS | DB dropped、0 idle、0 殘留 | 0 | **4.537s** |
| 合計（指定兩次） | 兩次皆綠，無一紅一綠 | — | — | **11.225s** |
| final-state（最終 source 額外確認） | 全部 PASS | DB dropped、0 idle、0 殘留 | 0 | **7.271s** |

Run 1 結尾：

```text
STEP7_PASS dispatcher_delivered=true signature_verified=true attempt_count=1 http=200
STEP8_PASS audit_actions=["accounting.journal.posted","auth.login","catalog.product.created","inventory.receipt.created","plugins.plugin.registered","pos.checkout.completed","setup.initialized"] sensitive_hits=0
DB_DROP name=lemon_e2e_52127_b8e1a433267f verified=true
CLEANUP_ASSERT residual_processes=0 idle_in_transaction=0 database_dropped=true
E2E_PASS duration_ms=6688 evidence=/tmp/open-lemontree-e2e-golden/run-1/evidence-52127-b8e1a433267f.json
```

Run 2 結尾：

```text
STEP7_PASS dispatcher_delivered=true signature_verified=true attempt_count=1 http=200
STEP8_PASS audit_actions=["accounting.journal.posted","auth.login","catalog.product.created","inventory.receipt.created","plugins.plugin.registered","pos.checkout.completed","setup.initialized"] sensitive_hits=0
DB_DROP name=lemon_e2e_52506_8c66eb1e6966 verified=true
CLEANUP_ASSERT residual_processes=0 idle_in_transaction=0 database_dropped=true
E2E_PASS duration_ms=4537 evidence=/tmp/open-lemontree-e2e-golden/run-2/evidence-52506-8c66eb1e6966.json
```

## 4. Mutation 1：拆掉真 binary 的 dispatcher wiring

### 改動 diff（只作暫時 mutation）

```diff
--- a/crates/lt-api/src/bin/server.rs
+++ b/crates/lt-api/src/bin/server.rs
@@
-    let dispatcher_worker = lt_api::dispatcher::start_dispatcher_from_env(migration_pool);
+    let dispatcher_worker = if std::env::var_os("E2E_MUTATION_DISABLE_DISPATCHER").is_some() {
+        None
+    } else {
+        lt_api::dispatcher::start_dispatcher_from_env(migration_pool)
+    };
```

重新 build EE binary 後，以 `E2E_MUTATION_DISABLE_DISPATCHER=1` 跑。POS、DB、日結及 PDF 全部仍綠，但 Step 7 必紅：

```text
STEP4_PASS order=SO-42116DE3EC09 total=75 COGS=40 stock=3 journal=balanced audit=pos.checkout.completed
STEP5_PASS timezone=Asia/Hong_Kong from=2026-12-28T16:00:00.000Z to=2026-12-29T15:59:59.999Z totals_equal_details=true
STEP6_PASS receipt_pages=1 paper=80mm width_pt=227.03999
E2E_FAIL Error: E2E_FATAL: signed order.completed webhook timed out after 20000ms
DB_DROP name=lemon_e2e_51196_9d523e59823b verified=true
CLEANUP_ASSERT residual_processes=0 idle_in_transaction=0 database_dropped=true
E2E_EXIT code=1 duration_ms=25911
```

完整輸出：`reports/e2e-golden/mutation-1-dispatcher-red.log`。

還原後 SHA-256：

```text
97377634783ec6f3da3ff3b1f3f5f7c04999a271ec481e3ba56bccfaf46ffa07  crates/lt-api/src/bin/server.rs
97377634783ec6f3da3ff3b1f3f5f7c04999a271ec481e3ba56bccfaf46ffa07  /tmp/e2e-golden-server.rs.original
```

這正正覆蓋 TECH-402b 的歷史盲點：整合測試可以全綠，但真正 `lt-server` 沒有啟動 worker 時，金路會硬失敗。

## 5. Mutation 2：香港本地日改回 UTC 切日

### 改動 diff（只作暫時 mutation）

```diff
--- a/pos-terminal/src/localDayRange.ts
+++ b/pos-terminal/src/localDayRange.ts
@@
-  from.setHours(0, 0, 0, 0);
+  from.setUTCHours(0, 0, 0, 0);
   const to = new Date(from);
-  to.setHours(23, 59, 59, 999);
-  const isSelectedDay = (value: Date) => value.getFullYear() === year
-    && value.getMonth() === month - 1
-    && value.getDate() === day;
+  to.setUTCHours(23, 59, 59, 999);
+  const isSelectedDay = (value: Date) => value.getUTCFullYear() === year
+    && value.getUTCMonth() === month - 1
+    && value.getUTCDate() === day;
```

紅燈輸出（checkout、DB 及 webhook 已先成功）：

```text
STEP4_PASS order=SO-5C32CF364B5F total=75 COGS=40 stock=3 journal=balanced audit=pos.checkout.completed
WEBHOOK_RECEIVED {"event_id":"c3ffae2b-01dc-4556-ba15-eb5a1bcc9c34","event_type":"order.completed","schema_version":"v1","order_id":"5c32cf36-4b5f-4618-9cc3-76a9329c74a6","timestamp":"1798556924","signature":"sha256=4ad239192099ef683fa4728e1d311b7dc253e7efd53a90542c175b6314d3ada2","signature_verified":true,"timestamp_verified":true}
E2E_FAIL AssertionError [ERR_ASSERTION]: browser must send local midnight converted to UTC
+ actual - expected
+ '2026-12-29T00:00:00.000Z'
- '2026-12-28T16:00:00.000Z'
E2E_EXIT code=1 duration_ms=5956
```

完整輸出：`reports/e2e-golden/mutation-2-utc-day-red.log`。

還原後 SHA-256：

```text
74412ee861e8b8ed514b8bd89afa3a2eeca3e25b970bb63b8f6603891f6e1b33  pos-terminal/src/localDayRange.ts
74412ee861e8b8ed514b8bd89afa3a2eeca3e25b970bb63b8f6603891f6e1b33  /tmp/e2e-golden-localDayRange.ts.original
```

最終沒有任何前端行為改動；上述兩個 mutation 都已逐位元還原。

## 6. Hard-failure 證明（錯 DB）

指令把 template 改為 `lemon_wrong`；未建立任何 DB／server／browser 就具名失敗，exit 1：

```text
E2E_FAIL Error: E2E_FATAL: TEST_DATABASE_URL must name lemon as the credential template, got /lemon_wrong; wrong DB is a hard failure
    at fail (file:///Users/apple/orca/workspaces/open-lemontree/e2e-golden/e2e/run.mjs:51:32)
    at preflight (file:///Users/apple/orca/workspaces/open-lemontree/e2e-golden/e2e/run.mjs:265:5)
CLEANUP_ASSERT residual_processes=0 idle_in_transaction=0 database_dropped=true
E2E_EXIT code=1 duration_ms=325
```

完整輸出：`reports/e2e-golden/hard-fail-wrong-db.log`。Chrome／DB／binary／container preflight 同樣沒有 skip 分支。

## 7. TDD／lint／回歸證據

### Gate 1（先紅後綠）

- 實作前 `node e2e/run.mjs`：`MODULE_NOT_FOUND`，exit 1。
- 首輪真跑：`catalog_audit null`，exit 1；找出 EE License 未啟用 audit，而非降低斷言。
- 補一次性離線 License 與完成 harness 後：`development-green-6.log` 全綠，exit 0，5.395s。
- 兩個 mutation 再證明對應探針不是恆真。

### Gate 2（lint／syntax）

| 指令 | 結果 |
|---|---|
| `node --check e2e/run.mjs` | exit 0，無輸出 |
| `cargo fmt --all --check` | exit 0，無輸出 |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0，0 warning |
| `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | exit 0，0 warning |
| `npm run typecheck --prefix web-admin` | exit 0 |
| `npm run lint --prefix web-admin` | exit 0 |
| `npm run typecheck --prefix pos-terminal` | exit 0 |
| `npm run lint --prefix pos-terminal` | exit 0 |

### Gate 3（全量回歸）

| 指令 | 實跑結果 |
|---|---|
| `cargo test --workspace --no-fail-fast` | **256 passed / 0 failed**（39 個有測試 suite 的計數總和） |
| `cargo test -p lt-api --features ee --no-fail-fast` | **244 passed / 0 failed**（28 suite） |
| `cargo run -p lt-api --bin gen-openapi -- /tmp/e2e-golden-openapi.json`＋`diff -u openapi/openapi.json ...` | **diff 0** |
| `npm ci --prefix web-admin`＋typecheck／lint／test | clean install；**25/25 pass** |
| `npm ci --prefix pos-terminal`＋typecheck／lint／test／build | clean install；**68/68 pass**；Vite production build 成功 |
| `node e2e/run.mjs` 修改前 baseline | 不存在入口，`MODULE_NOT_FOUND`；現有產品測試 baseline 為 CE 256／EE 244 |
| 修改後 | CE 256／EE 244 不跌；新增金路八步全綠 |

全量 `cargo test` 只跑過上述 1 輪 CE＋1 輪 EE（上限 3）；沒有指令超過 10 分鐘。

## 8. 清理、live DB 與禁區

### DB／process

最終外部獨立查詢（不是只信 runner 自報）：

```json
{"e2e_databases" : 0, "e2e_sessions" : 0, "e2e_idle_in_transaction" : 0}
```

```text
E2E_GOLDEN_RESIDUAL_PROCESS_COUNT 0
```

每輪 log 亦有 `PROCESS_STOP pos-vite`、`PROCESS_STOP lt-server`、`MOCK_WEBHOOK_STOP ok`、`BROWSER_STOP ok` 及 `DB_DROP ... verified=true`。

### Live `lemon` 零改動

開始前與完成後均對 `public` 全部 **57 張 table** 逐張 `count(*)`：**57/57 完全一致**。包括：

```text
organizations=1, users=1, stores=1, warehouses=1, refresh_tokens=2
products=0, sales_orders=0, stock_ledger=0, journal_entries=0, journal_lines=0
plugins=0, webhook_deliveries=0, webhook_delivery_attempts=0, audit_logs=0
outbox_events=1, webhook_dispatch_skips=1
```

其餘 table count 亦全部一致；full-table integration tests 繼續使用自己的臨時 schema，E2E 商業流量從未進入 live `lemon`。

### 禁區／migration byte hash

工作開始時對禁區及全部既有 migration 建 SHA-256 manifest，完成後重算：

```text
FORBIDDEN_HASH_FILES_BEFORE 273
FORBIDDEN_HASH_FILES_AFTER 273
FORBIDDEN_HASH_DIFF 0
MIGRATION_BYTE_DIFF 0
```

覆蓋 `docs/**`、`prototype/**`、`guides/**`、`web-admin/**`、`infra/**`、`.github/**`、`docker/**`、`pos-terminal/**`（排除 generated `node_modules`／`dist`）、根 `README.md`、`ENGINEERING.md`、root compose、`.env*` 及 `crates/*/migrations`。最終產品源碼只有暫時 mutation 的兩個檔曾改動，均已用原檔 SHA 證明還原；永久新增只在 `e2e/` 及 `reports/`。

## 9. 殘留風險／未驗範圍

1. **未接真熱感打印機**：驗證的是 Chrome 真 print-to-PDF MediaBox／頁數／文字，不是實體 80mm 出紙、 cutter 或 printer driver。
2. **未驗 Safari／Firefox／流動裝置實機**：本輪只用本機 Chrome headless；POS unit tests 與 build 通過不等於跨瀏覽器列印一致。
3. **UI 由 Vite dev server 提供**：這是真 browser＋真 API，不是 Docker production static serving；另有 production build 通過，但未對 `dist` 再做一次金路。
4. **Webhook 只驗本輪關鍵成功路徑**：本地 plain HTTP mock、一次成功派送；外部 TLS／DNS／網絡故障、重試／dead-letter 由現有整合測試覆蓋，不在金路重複耗時。
5. **單 server 實例**：未做多 instance 競爭 claim／Kubernetes rolling deploy。
6. **runtime 用 owner URL**：本 runner 將 migration 與 HTTP runtime 都指向一次性 owner DB，沒有再驗 `lt_app` least-privilege provisioning；D-2 由現有專項整合測試覆蓋。
7. **時區只固定 `Asia/Hong_Kong`**：已證明 UTC+8 本地日與 UTC mutation 有別，未覆蓋 DST 地區的 skipped／repeated local time。

## 10. 結論

金路不是「再寫一個 router test」：它從真 `lt-server` binary 的 migration／dispatcher wiring 開始，經真 HTTP、真 Postgres、真 POS Chrome UI、真 PDF，到獨立 HMAC receiver 及 DB audit 對帳。兩個 mutation 分別證明最關鍵的 shipping wiring 與本地日窗斷言會變紅；失敗與成功都會清理，且 live DB、前端行為及既有 migration 最終零差異。
