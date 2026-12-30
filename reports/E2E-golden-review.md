# E2E 金路 — 獨立驗證 review

日期：2026-12-29
Reviewer：獨立 reviewer（未參與 `e2e/run.mjs` 實作）
審查對象：`e2e/run.mjs`（620 行）、`e2e/README.md`（47 行）、`reports/E2E-golden.md`
工作區：`/Users/apple/orca/workspaces/open-lemontree/review-e2e`（獨立 worktree，冇改任何產品檔）
時間盒：50 分鐘內交付（本報告在時限內完成全部必查項，回歸亦已跑完）

---

## 0. 最終裁定

> **「E2E 金路 建議收貨（PASS）」**

八個階段嘅斷言係**真斷言**（HTTP 狀態／DB 數值／PDF MediaBox／獨立 HMAC 重算），
**冇 silent skip 路徑**，**簽名係真驗**（我自己改一個 byte 即紅），
**我自己做嘅 2 個 mutation 都準確變紅並 byte-for-byte 還原**，
**硬失敗成立**（3 個注入全部非零 exit + 具名訊息），
**回歸全綠**（fmt／clippy／CE 256／EE 244／OpenAPI diff 0）。
唯一需要產品知悉嘅新發現係 **F-01（LOW）**：`CHROME_PATH` 指去唔存在嘅 binary 會被**靜默忽略**，
改用系統 Chrome，run 照樣 PASS。呢個唔係 silent skip（真 Chrome 仍然用緊，個 E2E 唔會變空跑），
但同 README 寫嘅「缺任何一個都硬失敗」語氣有落差，建議日後修。

---

## 1. 連跑兩次（+還原後再跑一次）

三輪全部用同一條指令（secret 喺執行時由 `docker exec ... printenv POSTGRES_PASSWORD` 取出，冇寫入任何檔案或 transcript）：

```sh
TEST_DATABASE_URL="postgres://lemon:$(docker exec open-lemontree-postgres-1 printenv POSTGRES_PASSWORD)@127.0.0.1:5433/lemon" \
  E2E_ARTIFACT_DIR=/tmp/review-e2e/run-N E2E_LOG_FILE=/tmp/review-e2e/run-N.log node e2e/run.mjs
```

### Run 1（`duration_ms=8271`，exit 0）

```text
2026-12-29T15:25:45.428Z PREFLIGHT_PASS chrome=/Applications/Google Chrome.app/Contents/MacOS/Google Chrome postgres_container=open-lemontree-postgres-1 api_port=18130 web_port=18131
2026-12-29T15:25:45.581Z DB_CREATE name=lemon_e2e_61105_7173e69554da live_db_used=false
2026-12-29T15:25:47.069Z PROCESS_READY lt-server url=http://127.0.0.1:18130/health
2026-12-29T15:25:47.124Z DB_ASSERT migrations {"foundation":1,"identity":1,"catalog":1,"inventory":6,"accounting":7,"pos":8,"purchasing":2,"plugins":1,"enterprise":5}
2026-12-29T15:25:48.509Z STEP1_PASS login user=e2e-admin@lemon.test role=Super Admin
2026-12-29T15:25:48.600Z STEP2_PASS product_id=dc6030de-19c1-4e71-9676-72a4d67d61ae audit=catalog.product.created
2026-12-29T15:25:48.681Z STEP3_PASS balance=6.0000 fifo_layers=2 audit_count=2
2026-12-29T15:25:51.540Z STEP4_PASS order=SO-F35D29F199BB total=75 COGS=40 stock=3 journal=balanced audit=pos.checkout.completed
2026-12-29T15:25:52.218Z STEP5_PASS timezone=Asia/Hong_Kong from=2026-12-28T16:00:00.000Z to=2026-12-29T15:59:59.999Z totals_equal_details=true
2026-12-29T15:25:52.435Z PDF_ASSERT {"pages":1,"bytes":117518,"width_pt":227.03999,"expected_width_pt":226.7716535433071,"contains_order":true,"media_boxes":[{"width":227.03999,"height":906.95996}]}
2026-12-29T15:25:52.435Z STEP6_PASS receipt_pages=1 paper=80mm width_pt=227.03999
2026-12-29T15:25:52.493Z STEP7_PASS dispatcher_delivered=true signature_verified=true attempt_count=1 http=200
2026-12-29T15:25:52.534Z STEP8_PASS audit_actions=["accounting.journal.posted","auth.login","catalog.product.created","inventory.receipt.created","plugins.plugin.registered","pos.checkout.completed","setup.initialized"] sensitive_hits=0
2026-12-29T15:25:53.629Z DB_DROP name=lemon_e2e_61105_7173e69554da verified=true
2026-12-29T15:25:53.674Z CLEANUP_ASSERT residual_processes=0 idle_in_transaction=0 database_dropped=true
2026-12-29T15:25:53.674Z E2E_PASS duration_ms=8271 evidence=/tmp/review-e2e/run-1/evidence-61105-7173e69554da.json
```

### Run 2（`duration_ms=4934`，exit 0）

```text
2026-12-29T15:26:21.285Z HTTP_ASSERT browser POST /api/v1/pos/checkout status=201 order_id=2aa44e78-41de-43a8-a697-fbb1a2ec2e04 order_no=SO-2AA44E7841DE
2026-12-29T15:26:21.333Z DB_ASSERT pos_sale {"status":"completed","balance":"3.0000","sale_ledger":{"quantity":"-3.0000","unit_cost":"13.3333"},"remaining_layers":[{"remaining_qty":"0.0000","unit_cost":"10.0000"},{"remaining_qty":"3.0000","unit_cost":"20.0000"}],"journal":[{"code":"1001","debit":"75.0000"},{"code":"1201","credit":"40.0000"},{"code":"4001","credit":"75.0000"},{"code":"5101","debit":"40.0000"}],"audit":{"action":"pos.checkout.completed"}}
2026-12-29T15:26:21.333Z STEP4_PASS order=SO-2AA44E7841DE total=75 COGS=40 stock=3 journal=balanced audit=pos.checkout.completed
2026-12-29T15:26:21.334Z WEBHOOK_RECEIVED {"event_type":"order.completed","schema_version":"v1","order_id":"2aa44e78-41de-43a8-a697-fbb1a2ec2e04","timestamp":"1798557981","signature":"sha256=d7f12ab4ec38b362e5db7df6dde5106501c9aac5c93857391ed111f05c71de3a","signature_verified":true,"timestamp_verified":true}
2026-12-29T15:26:22.037Z STEP5_PASS timezone=Asia/Hong_Kong from=2026-12-28T16:00:00.000Z to=2026-12-29T15:59:59.999Z totals_equal_details=true
2026-12-29T15:26:22.205Z PDF_ASSERT {"pages":1,"bytes":117434,"width_pt":227.03999,"expected_width_pt":226.7716535433071,"contains_order":true,"media_boxes":[{"width":227.03999,"height":906.95996}]}
2026-12-29T15:26:22.205Z STEP6_PASS receipt_pages=1 paper=80mm width_pt=227.03999
2026-12-29T15:26:22.266Z STEP7_PASS dispatcher_delivered=true signature_verified=true attempt_count=1 http=200
2026-12-29T15:26:22.304Z STEP8_PASS audit_actions=[... 7 類 ...] sensitive_hits=0
2026-12-29T15:26:22.487Z DB_DROP name=lemon_e2e_61416_e71519063889 verified=true
2026-12-29T15:26:22.521Z CLEANUP_ASSERT residual_processes=0 idle_in_transaction=0 database_dropped=true
2026-12-29T15:26:22.521Z E2E_PASS duration_ms=4934 evidence=/tmp/review-e2e/run-2/evidence-61416-e71519063889.json
```

### Run 3（還原兩個 mutation、重 build 後再跑；`duration_ms=5721`，exit 0）

```text
STEP1_PASS … STEP8_PASS …（八階段全綠）
CLEANUP_ASSERT residual_processes=0 idle_in_transaction=0 database_dropped=true
E2E_PASS duration_ms=5721 evidence=/tmp/review-e2e/run-3/evidence-66486-78993c1f6095.json
```

**結論：3/3 綠，冇「一次綠一次紅」。耗時 8.271s / 4.934s / 5.721s（作者聲稱 6.688s / 4.537s / 7.271s，同一量級）。**

### 清理：runner 自報以外，我外部再查（唔只信 runner）

```text
== e2e DBs ==      0        # pg_database where datname like 'lemon_e2e%' → 0
== idle in transaction == 0 # pg_stat_activity 全域 → 0
== 殘留 process ==  0        # ps：冇本次 run 嘅 lt-server / vite / Chrome 副程序殘留
== live lemon ==   products=0|sales_orders=0|audit_logs=0|webhook_deliveries=0|stock_ledger=0
```

live `lemon` 商業表仍然係 0 row（E2E 業務流量一次都冇入去）。

---

## 2. 逐階段斷言判斷（讀 `e2e/run.mjs` 全文 620 行）

| 階段 | 斷言真唔真 | 證據（讀碼） | 判斷 |
|---|---|---|---|
| Preflight | 真 | `fail()` 喺缺 `TEST_DATABASE_URL`／binary／`node_modules`／container／Chrome 全部即 exit；`chromePath()` 冇 `if(!chrome) return ok` 分支 | ✅ |
| 1 登入 | 真 | `POST /setup` 期望 201、`/auth/login` 200、`/auth/me` 200，`assert.equal(me.body.id, setupResult.admin.id)`——比對兩個唔同來源嘅 UUID | ✅ |
| 2 商品 | 真 | API 201 之後再 `select … from products where id=…` 攞 DB row，比 `id/barcode/price`；再查 `audit_logs` 有 `catalog.product.created` 且 `entity_id` 等於同一 product UUID | ✅ |
| 3 入庫 | 真 | 兩次 receipts 201；DB `balance=6.0000`、ledger 2 條、fifo_cost_layers 2 層、`audit_count=2`（唔係「印一行就算」） | ✅ |
| 4 POS | 真 | 真 Chrome `page.keyboard.type(barcode)` 掃三次（**冇 request interception**），攞 `checkout` HTTP **201**，再對 `total=75`、`cogs_total=40`、`fifo_allocations.length=2`；DB 對 `pos_sale=-3`、兩層餘 `0/3`、journal `1001 Dr75 / 4001 Cr75 / 5101 Dr40 / 1201 Cr40`、借貸總額相等 | ✅ |
| 5 日結 | 真 | **真對兩個數字**：summary 嘅 `gross_sales/discount_total/refund_total/net_income/sale_count/return_count` 每項逐個 `assertDecimal(summary[key], sums[key])`，`sums` 係 `entries.items` 逐行加出嚟；同時對 `requestUrl` 嘅 `occurred_from/to` 同 runner 自己計嘅本地日窗逐字比 | ✅ |
| 6 列印 | 真 | 用 PDF.js 逐頁攞 **MediaBox**（`pdfPage.view[2]-view[0]`），同 80mm→pt 常數（226.77）比，容差 1pt；再斷 `numpages===1` 同 PDF 文字含單號。**唔係硬編碼期望值再自己比自己**（真係量渲染出嚟嘅 PDF） | ✅ |
| 7 插件派送 | 真 | 見 §3：mock 端真係用 `createHmac` 重算 + `timingSafeEqual` 比對；DB 側再對 `delivered / attempt_count=1 / last_status_code=200` | ✅ |
| 8 審計 | 真 | `json_agg(distinct action)` 要包含 6 個指定 action；`sensitive_hits`（`ilike '%password_hash%' or ilike '%token%'`）必須 0 | ✅（但見 F-06 覆蓋度） |

### 有冇 silent skip？

**冇。** 逐個可能位都查過：

- 冇 `try{}catch{}` 吞斷言：`main()` 外層 `catch` 只做 `process.exitCode = 1` + `E2E_FAIL` log；`cleanup()` 內每個 `catch` 都 `problems.push(...)`，最後 `fail()` → exit 1。
- 冇 `if(!chrome) return ok`：`chromePath()` 冇 Chrome 就 `fail()`。
- 冇 `process.exit(0)` 喺失敗分支：全檔只有 `process.exitCode = 1`（兩處）同正常流程自然 exit 0。
- 冇 `catch` 之後 `return` 當成功：`waitFor()` 內部 catch 只係輪詢期間吞掉「未 ready」嘅例外，逾時一定 `fail()`。
- `api()` 狀態不符 → `assert.ok(expected.includes(response.status))` 拋出 → 非零 exit。
- 唯一「寬容」位：`waitHttp()` 內 `child.spawnError` / 早退會 `fail()`，但係喺 `waitFor` 嘅 try 入面 → 被吞住重試到 60s timeout → **最終仍然 fail**（只係延後失敗，唔會變綠）。

**結論：冇 silent skip，唔需要報 HIGH。**

### DB 名保護（會唔會誤連 live `lemon`？）

讀碼 + 實測三重保險：

1. `preflight()` 強制 `TEST_DATABASE_URL` 嘅 pathname 必須係 `lemon`（只當**憑證模板**），否則 hard fail。
2. `databaseUrl.pathname = /${dbName}`，`dbName = lemon_e2e_<pid>_<random>`；`LT_MIGRATE_DATABASE_URL` 同 `DATABASE_URL` 都指去呢個一次性 DB。商業流量（setup／catalog／receipt／POS／plugin）**只**經 `api()` 打 `apiOrigin`（= 呢個 server 嘅 DB）。
3. `psql()` 只會連 `postgres`（維護庫，做 create/drop）或者 `dbName`，**從來唔會連 `lemon`**。
4. 實測：3 輪跑完 `pg_database` 裡面 `lemon_e2e%` = 0；live `lemon` 嘅 `products/sales_orders/audit_logs/webhook_deliveries/stock_ledger` 全部仍然係 0。

**結論：唔會誤連 live `lemon`。**（唯一理論風險：runner 被 `SIGKILL` 會遺留一次性 DB——見 §7 殘留風險。）

---

## 3. 網頁簽名係唔係真驗（我自己驗，唔只信 `signature_verified:true`）

### 3.1 讀碼：Rust 端簽名公式

`crates/lt-events/src/signature.rs`：

```rust
mac.update(timestamp.as_bytes());
mac.update(b".");
mac.update(raw_body.as_bytes());
hex::encode(mac.finalize().into_bytes())   // HMAC-SHA256
```

`crates/lt-plugins/src/signature.rs` → `signature_header()` → `format!("sha256={}", …)`；
dispatcher 真係用 `task.raw_body`（實際送出嘅 body）計，`x-lt-timestamp` / `x-lt-signature` 兩個 header 送出去。

### 3.2 讀碼：mock 端驗證

`e2e/run.mjs` mock server：`expected = "sha256=" + createHmac("sha256", hmacSecret).update(`${timestamp}.${raw}`).digest("hex")`，
再 `signature.length === expected.length && timingSafeEqual(...)` → `signature_verified`。**唔係只睇 header 存在。**

### 3.3 我自己用 `openssl` 獨立重算（唔經過 node crypto）

我 copy 咗 `run.mjs` 去 `/tmp/review-e2e/instr/run.mjs`（只加咗 patch，**冇改 repo 任何檔**），
喺 mock server 入面多行：用 `openssl dgst -sha256 -hmac <secret>`（stdin = `${timestamp}.${raw_body}`）重算，
同收到嘅 `x-lt-signature` 逐字比。**secret 冇落過磁碟、冇入過 transcript**（只經 argv 傳俾 openssl 子程序）。

```text
OPENSSL_RECOMPUTE hex=845e18f6cf9289f764eef690b8f34449f1af943f081a88d1abdeb611aeb0f313 matches_presented=true
WEBHOOK_RECEIVED {"event_type":"order.completed","openssl_hex":"845e18f6cf9289f764eef690b8f34449f1af943f081a88d1abdeb611aeb0f313",
                  "signature":"sha256=845e18f6cf9289f764eef690b8f34449f1af943f081a88d1abdeb611aeb0f313",
                  "signature_verified":true,"timestamp_verified":true}
STEP7_PASS dispatcher_delivered=true signature_verified=true attempt_count=1 http=200
```

即係話：**openssl（獨立實作）用同一個 secret 對同一個 raw body 重算，同 wire 上收到嘅簽名 byte-for-byte 一致**。
capture 到嘅 raw body（已去除秘密）：

```json
{"raw_body":"{\"actor_id\":\"…\",\"id\":\"dca13a13-…\",\"occurred_at\":\"2026-12-29T15:29:12.831Z\",\"organization_id\":\"…\",\"payload\":{\"journal_entry_id\":\"…\",\"order_id\":\"033e2648-…\",\"order_no\":\"SO-033E2648CA46\",\"total\":\"75.0000\"},\"store_id\":\"…\",\"type\":\"order.completed\",\"version\":\"v1\"}",
 "timestamp":"1798558152",
 "presented_signature":"sha256=845e18f6cf9289f764eef690b8f34449f1af943f081a88d1abdeb611aeb0f313"}
```

### 3.4 我自己改一個 byte → **驗證失敗，E2E 紅**

同一個 instrumented copy 加 `E2E_CORRUPT_SIGNATURE=1`：收到 request 後將簽名**最後一個 hex byte 改掉**（`…b197` → `…b190`）先做驗證。

```text
MOCK_SIGNATURE_CORRUPTED presented=sha256=aab47dfc…1da0b197 tested=sha256=aab47dfc…1da0b190
OPENSSL_RECOMPUTE hex=aab47dfc…1da0b197 matches_presented=true
WEBHOOK_RECEIVED {…"signature":"sha256=aab47dfc…1da0b190","signature_verified":false,"timestamp_verified":true}
STEP6_PASS receipt_pages=1 paper=80mm width_pt=227.03999
E2E_FAIL AssertionError [ERR_ASSERTION]: receiver must independently verify HMAC-SHA256 signature
DB_DROP name=lemon_e2e_64891_26713cba095c verified=true
CLEANUP_ASSERT residual_processes=0 idle_in_transaction=0 database_dropped=true
E2E_EXIT code=1 duration_ms=6546
```

**結論：Step 7 嘅 `signature_verified` 斷言係真探針——改 1 byte 即紅（exit 1），唔係恆真。**

---

## 4. 我自己嘅 mutation（唔係只信作者）

### Mutation A — 日結改 UTC 切日（`pos-terminal/src/localDayRange.ts`）

改 `setHours/setFullYear/getFullYear…` → `setUTCHours/getUTCFullYear…`（前端，Vite 即時生效，唔使 rebuild）。

```text
STEP1_PASS … STEP4_PASS order=SO-CD4EF8C7A787 total=75 COGS=40 stock=3 journal=balanced audit=pos.checkout.completed
E2E_FAIL AssertionError [ERR_ASSERTION]: browser must send local midnight converted to UTC
DB_DROP name=lemon_e2e_65608_c53642b833ff verified=true
CLEANUP_ASSERT residual_processes=0 idle_in_transaction=0 database_dropped=true
E2E_EXIT code=1 duration_ms=6732
```

**紅喺預期階段（Step 5），Step 1–4 照綠 → 定位準確。**
還原 SHA-256（還原前記錄嘅原檔 hash 同作者報告一致）：

```text
74412ee861e8b8ed514b8bd89afa3a2eeca3e25b970bb63b8f6603891f6e1b33  pos-terminal/src/localDayRange.ts
74412ee861e8b8ed514b8bd89afa3a2eeca3e25b970bb63b8f6603891f6e1b33  /tmp/review-e2e/localDayRange.ts.orig
```

### Mutation B — 拆掉真 binary 嘅 dispatcher wiring（`crates/lt-api/src/bin/server.rs`）

```diff
-    let dispatcher_worker = lt_api::dispatcher::start_dispatcher_from_env(migration_pool);
+    let dispatcher_worker = if std::env::var_os("E2E_MUTATION_DISABLE_DISPATCHER").is_some() {
+        None
+    } else {
+        lt_api::dispatcher::start_dispatcher_from_env(migration_pool)
+    };
```

rebuild（`cargo build -p lt-api --bin lt-server --features ee`，3.55s）後跑：

```text
STEP1_PASS … STEP6_PASS receipt_pages=1 paper=80mm width_pt=227.03999
E2E_FAIL Error: E2E_FATAL: signed order.completed webhook timed out after 20000ms
DB_DROP name=lemon_e2e_66096_5422337ffc8e verified=true
CLEANUP_ASSERT residual_processes=0 idle_in_transaction=0 database_dropped=true
E2E_EXIT code=1 duration_ms=26377
```

**紅喺預期階段（Step 7），Step 1–6 照綠 → 證明「真 server 真啟動 dispatcher」呢條 shipping wiring 係有探針守住，
唔係「整合測試綠但 binary 冇起 worker」嗰種盲點。**
還原 SHA-256：

```text
97377634783ec6f3da3ff3b1f3f5f7c04999a271ec481e3ba56bccfaf46ffa07  crates/lt-api/src/bin/server.rs
97377634783ec6f3da3ff3b1f3f5f7c04999a271ec481e3ba56bccfaf46ffa07  /tmp/review-e2e/server.rs.orig
```

**兩個被改過嘅檔案，SHA-256 同作者報告自報嘅 hash 完全一致**，而且兩個 hash 同我未改之前自己記低嘅
（`74412ee8…` / `97377634…`）一致 → 確認還原 byte-for-byte 乾淨。

### 還原後再跑：綠（Run 3，`duration_ms=5721`，exit 0）
見 §1。

---

## 5. 硬失敗（我自己製造）

| # | 注入 | 結果 |
|---|---|---|
| A | `TEST_DATABASE_URL` pathname 改成 `/lemon_wrong` | `E2E_FATAL: TEST_DATABASE_URL must name lemon as the credential template, got /lemon_wrong; wrong DB is a hard failure` → `E2E_EXIT code=1`（exit=1），`CLEANUP_ASSERT … database_dropped=true` |
| B | `E2E_DOCKER_POSTGRES=no-such-container` | `E2E_FATAL: PostgreSQL container no-such-container is not running; E2E never silently skips DB checks` → exit=1 |
| C | 完全唔設 `TEST_DATABASE_URL` | `E2E_FATAL: TEST_DATABASE_URL is missing; E2E refuses to guess a database` → exit=1 |
| D | `CHROME_PATH=/nonexistent` | **exit=0、PASS**（`PREFLIGHT_PASS chrome=/Applications/Google Chrome.app/…`）→ **見 F-01** |

即係除咗 D 之外，全部係**非零 exit + 具名訊息**，冇靜默跳過。

---

## 6. 覆蓋率誠實性（作者聲稱 vs 實際）

| 聲稱 | 判定 | 備註 |
|---|---|---|
| 「日結總數≡明細」 | **真** | 逐 key 對 `summary[k]` vs `sum(entries.items[k])`，六個 key 都對；唔係只對一個總數 |
| 「真列印 PDF 紙寬」 | **真** | 量 PDF MediaBox 對 80mm→pt；期望值係由物理單位換算（`80*72/25.4`），唔係抄返自己個值。但**只量寬唔量高**（見 F-03） |
| 「真 UI 經瀏覽器結帳」 | **真** | 真 keyboard 掃碼、真 `page.waitForResponse` 攞 201；冇 interception／API mock |
| 「插件派送真收到 HMAC 簽名請求」 | **真** | §3 已獨立重算 + 改 byte 驗證失敗 |
| 「真 Postgres／真 migration」 | **真** | `migrations` 斷言 9 個 schema 各有 >0 條 migration（係真 server 啟動時行出嚟） |
| 「真 EE license + audit hook」 | **真** | Step 2/3/4/8 都要求 `audit_logs` 有指定 action，缺 license 會紅（作者報告亦記錄咗首輪 `catalog_audit null` 紅燈） |
| 「零秘密」 | **部分** | `audit_logs` 掃 `password_hash`/`token` = 0；但證據/console/log 亦冇出現 JWT／HMAC secret／license private key（我確認 evidence JSON 同 log 都冇）。覆蓋本身只查兩個 keyword（F-06） |

---

## 7. 禁區／行為零改 + 既有 migration

用獨立 worktree 同主工作區 `/Users/apple/Sites/localhost/open-lemontree` 逐檔 `diff -rq` / `cmp`：

| 禁區 | 結果 |
|---|---|
| `web-admin/**`（排除 node_modules/dist） | **零差異** |
| `pos-terminal/**`（排除 node_modules/dist） | **零差異** |
| `docs/**` | 只有 `docs/orca-run.md`、`docs/trust-log.md` 有差異 → **正正係 coordinator 兩個帳檔（允許例外）**；其餘 docs 零差異 |
| `prototype/**` | 零差異 |
| 根 `README.md`／`ENGINEERING.md` | SAME |
| `docker-compose.yml`／`docker-compose.runtime-role.yml` | SAME |
| `.env.example`／`.dockerignore`／`.gitignore` | SAME |
| `guides/**`／`infra/**`／`.github/**`／`docker/**` | 零差異（`infra/aws-cdk/cdk.context.json`、`cdk.out` 只存在於主工作區，係另一個 worker 生成嘅 CDK 產物，唔係 E2E 造成） |
| `crates/*/migrations`（9 個 crate） | **全部逐位元組相同** |
| `e2e/**` | 新檔（允許），且同主工作區內容一致 |

補充：`crates/` 內有 10 個檔案同主工作區唔同（`lt-enterprise/src/audit.rs`、`lt-api/tests/audit_rollout.rs`、`m00_us_006.rs`、`m00_us_008.rs`、`import_export.rs`、`state.rs` 等）——經核對**全部係 audit-hardening / audit-rollout 嗰條線喺主工作區之後加嘅改動**，唔係 E2E 交付造成；
而 E2E 唯一需要動過嘅兩個 crate 檔（`lt-api/src/bin/server.rs`）同主工作區 **逐位元組相同**（即係已還原乾淨）。

**結論：禁區零位元組差異（只 coordinator 兩帳檔例外），既有 migration 逐位元組相同。**

---

## 8. 回歸（我自己跑）

| 指令 | 結果 |
|---|---|
| `cargo fmt --all --check` | exit 0，無輸出 |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0，0 warning |
| `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | exit 0，0 warning |
| `cargo test --workspace --no-fail-fast` | **CE_PASSED=256 CE_FAILED=0 CE_IGNORED=0**（同 baseline 256 完全一致，exit 0） |
| `cargo test -p lt-api --features ee --no-fail-fast` | **EE_PASSED=244 EE_FAILED=0 EE_IGNORED=0**（同 baseline 244 完全一致，exit 0） |
| `cargo run -p lt-api --bin gen-openapi -- /tmp/…json` ＋ `diff -u openapi/openapi.json` | **OPENAPI_DIFF_LINES=0** |
| `node --check e2e/run.mjs` | exit 0 |

**一個必須如實記低嘅插曲**：我第一次跑 `cargo test --workspace` 時**冇設 `TEST_DATABASE_URL`**，
25 個 integration test target 全部 panic（測試用 `std::env::var("TEST_DATABASE_URL").unwrap()`）→
`error: 25 targets failed`。即係 **Rust 整合測試必須靠 `TEST_DATABASE_URL` 先跑得到**，
跑法係 repo 慣例（`postgres://lemon:<pw>@127.0.0.1:5433/lemon`）。設好之後 CE 256／EE 244 全綠。
呢個係**測試環境前置條件**，唔係 E2E 缺陷；但值得留意：**E2E 本身唔需要 `TEST_DATABASE_URL` 指去 live `lemon`**——
佢只需要同一個 owner 憑證做模板，商業流量全部去一次性 `lemon_e2e_*`。

（原始輸出：CE `/tmp/review-e2e/ce.log`、EE `/tmp/review-e2e/ee.log`、總結 `/tmp/review-e2e/regression2.log`；
工作區 `target/` 只寫喺 review worktree，冇碰主工作區 `target/`。）

### 回歸之後嘅 DB 殘留（如實記低）

跑完 CE + EE 之後，live `lemon` 內有 **481 個 `lt_test_*` schema** 殘留。呢個係**已知嘅 repo 級測試衛生問題**
（測試自己起 schema 但唔 drop），**唔係 E2E 造成**：E2E 全程用獨立一次性 DB，跑完 3 輪都係 0 個殘留
（`pg_database` 內 `lemon_e2e%` = 0），亦冇喺 `lemon` 起過任何 schema。依家有咗既定指引「殘留唔好亂清」，
所以我**冇**動過佢，建議另開一張 cleanup 票（cleanup + CI 自動回收）。


---

## 9. 新 findings（E2E 本身嘅缺口 + 兩個實作細節）

### 實作細節（唔阻收貨，建議排期）

| ID | 級別 | 描述 | 影響 |
|---|---|---|---|
| **F-01** | LOW（建議 MEDIUM 如果 CI 靠 `CHROME_PATH`） | `chromePath()` 用 `candidates.find(c => existsSync(c))`：**`CHROME_PATH`／`PUPPETEER_EXECUTABLE_PATH` 指去唔存在嘅檔會被靜默忽略**，改用系統 Chrome，`node e2e/run.mjs` 照樣 exit 0 PASS（實測：`CHROME_PATH=/nonexistent` → `PREFLIGHT_PASS chrome=/Applications/Google Chrome.app/…`、`E2E_PASS duration_ms=4734`）。README 寫「缺任何一個都硬失敗」喺呢一點唔完全成立。 | CI 環境壞咗（custom Chrome 唔見咗）會**扮綠**，用咗另一個瀏覽器版本，行動端 80mm 列印差異就會漏網。建議：一旦用戶**明確**指定 `CHROME_PATH`／`PUPPETEER_EXECUTABLE_PATH`，就**只准**用嗰個，唔存在就 hard fail；fallback 只適用於冇指定嘅情況。 |
| **F-02** | LOW | `CLEANUP_ASSERT residual_processes=0 …` 個 `0` 係**寫死嘅字面值**，唔係計出嚟；實際殘留判定靠 `stopChild()` 等 exit 事件（可靠）＋我自己 `ps` 外查（0）。 | 證據字串比實際保證樂觀少少（實際保證仍然成立，但 log 唔應該扮成有做過檢查）。建議改成真係行一次 process／port 檢查。 |
| **F-03** | LOW | `E2E_FORCE_DB_NAME === "lemon"` 係**死碼**：`E2E_FORCE_DB_NAME` 全檔再冇被讀過，實際保護係 pathname 檢查 + 每次生成新 DB。 | 會令維護者以為有第二重防護。建議刪走或真係用佢。 |
| **F-04** | LOW | Step 6 只斷 MediaBox **寬**，唔斷高；亦只測 `80mm`（冇 58mm／A4），`paperSize` 由 E2E 自己注入 `localStorage` 設成 `80mm`。 | 紙高錯誤（例如出成 A4 高）會漏網；其它紙寬行為未驗。 |
| **F-05** | INFO | mock 嘅 timestamp 窗口係 **300 秒**，而產品 `verify_webhook` 允許 **3600 秒**（`crates/lt-plugins/src/signature.rs`）。 | E2E 只證明「窗口內」嘅路徑；產品實際 3600s 窗口同重放防護**冇被金路覆蓋**（由其它整合測試覆蓋）。 |
| **F-06** | INFO | Step 8 嘅秘密掃描係 `audit_logs::text ilike '%password_hash%' or ilike '%token%'`：只查兩個 keyword、只查 `audit_logs` 一張表（唔查其他表／console／evidence），而且 `token` 係子字串匹配（若將來 audit 有 `refresh_token` 欄位會**誤報**）。 | 「零秘密」保證嘅覆蓋面窄過字面意思；方向係**漏報**多過誤報。 |

### E2E 未覆蓋但**應該**覆蓋嘅（排優先次序；唔一定要今次修）

| 優先 | 缺口 | 理由 |
|---|---|---|
| **P1** | **退貨／退款單**（`return_count` 全部斷言係 0，從來冇跑過一單退貨） | 退貨係 POS 最易出錯嘅金流路徑（收入冲銷、庫存回沖、日結 `refund_total` 對帳）。Step 5 已經預留咗 `refund_total`／`return_count` 欄位但冇數據去對。 |
| **P1** | **未認證 401 / 角色越權（RBAC）** | 成條金路只用 `Super Admin` 一個角色、全部帶 token 呼叫。至少應該有一個「冇 token → 401」＋「非管理員 → 403」嘅斷言，因為 dispatch／audit／plugin 註冊全部係敏感 API。 |
| **P1** | **多門店 Scope 隔離** | setup 只開一間店（`E2E-S01`）。跨店睇唔到另一店嘅單／庫存係 E2E 層面嘅越權高風險位。 |
| **P2** | **審計失敗 rollback**（`E2E_AUDIT_HMAC_SECRET` 錯／audit hook 失敗時，交易應 rollback） | 作者用真 license + 真 secret 走成功路徑，但**冇驗過「audit 寫唔到就唔准落單」**呢條防護。呢條同 D-2／audit-rollout 嘅安全主張直接相關。 |
| **P2** | **Webhook 失敗路徑**（401／timeout → retry → dead-letter） | 金路只驗一次成功派送；重試上限、`attempt_count` 增長、skipped/dead-letter 冇入金路。 |
| **P2** | **真掃描器輸入**（POS 掃碼槍） | 現時係 `page.keyboard.type(barcode)` + Enter，等價模擬鍵盤輸入；真掃碼槍嘅 IME／前綴／debounce 行為未驗（`pos-terminal` 有 `barcodeFocus.ts`，值得行真路徑）。 |
| **P3** | **其它紙寬（58mm／A4）**、Safari／Firefox、production `dist` static 服務、多實例 claim 競爭、DST 地區、`lt_app` least-privilege runtime URL | 作者已列為殘留風險，我核實同樣成立（金路用 owner URL、單一 server、只有 `Asia/Hong_Kong`）。 |

---

## 10. 未驗證 / 未能喺時限內核實嘅項

1. **回歸數字已由我自己跑出嚟**（fmt／clippy／CE 256／EE 244／OpenAPI diff 0），但 `cargo test` 詳細 suite 名單我冇逐條抄落嚟（只核對總數同 0 failed），原始輸出留喺 `/tmp/review-e2e/ce.log`、`/tmp/review-e2e/ee.log`。
2. **`web-admin` 25/25、POS 68/68 前端測試**：作者聲稱，我**冇重跑**（時限內優先畀咗 E2E 探針同 mutation）；本 review 只覆蓋 Rust 側回歸同 E2E 本身。**未驗證項，如實標。**
3. **`reports/e2e-golden/` 入面嘅作者 log／evidence JSON**：我冇逐字核對作者自報嘅 6.688s／4.537s（我自己嗰兩輪係 8.271s／4.934s）；我核對咗**同一個 SHA-256 還原 hash**（`74412ee8…`、`97377634…`），兩邊一致。
4. **「禁區 hash 273 files before/after diff 0」** 呢個數字我冇重算（因為冇「開始前」快照），我改用**逐檔 diff 主工作區**嘅獨立方法得出結論；範圍上等同，但**唔係**同一個方法。
5. **live `lemon` 57 張 table 逐張 count 對帳**：我只查咗 5 張關鍵商業表（全部 0 row），冇做 57/57 全量逐張比對（時限）。
6. **Rust 整合測試對 live `lemon` 嘅 schema 殘留**：跑完 CE+EE 有 481 個 `lt_test_*` 殘留（已知 repo 問題，唔係 E2E 造成，我冇亂清）。
7. **CDK／production static／多實例**：本次唔在金路範圍。

---

## 11. 收貨建議

**收貨（PASS）。** 建議同時開兩張細票：

- **F-01**：`CHROME_PATH`／`PUPPETEER_EXECUTABLE_PATH` 一旦指定就唔准 fallback（否則 CI 壞咗會扮綠）。
- **F-02 / F-03**：`CLEANUP_ASSERT residual_processes` 改成真檢查；刪走死碼 `E2E_FORCE_DB_NAME`。

E2E 缺口（§9 P1：退貨、401/RBAC、多門店 Scope）建議排入下一輪「金路擴充」，
唔阻今次收貨——因為現有八步每一個都係**真探針**（我用 2 個 mutation + 1 個簽名 byte 篡改 + 4 個硬失敗證明咗佢哋會紅），
而唔係「印一行就當過」。

---

### 附錄：本 review 嘅操作邊界

- 冇改任何產品檔（唯一改動過嘅兩個源檔都係**臨時 mutation**，已 byte-for-byte 還原並附 SHA-256 對證）。
- 冇 `git add/commit/push/stash`；冇刪檔；冇跑根 `docker compose`；冇用 live `lemon` 做業務流量。
- 所有輔助檔（instrumented runner、log、evidence）只喺 `/tmp/review-e2e/`。
- 最終狀態：0 個 `lemon_e2e_*` DB、0 個 `idle in transaction`、0 個殘留 process、live `lemon` 商業表 0 row。
