# M00-US-006 獨立 Review — Gate 4（品質審核）＋ Gate 4.5（需求對帳）

| 項目 | 內容 |
| --- | --- |
| 審核者 | 獨立 Reviewer（非原作者），orca_session_id:a4aeaf36-c313-4252-95db-cf71db976f5f |
| 被審對象 | M00-US-006「M03-catalog 標準 CSV／JSON 主數據與期初庫存匯入匯出」（5 SP） |
| 審核工作目錄 | `/Users/apple/orca/workspaces/open-lemontree/review-us-006`（dev worktree `us-006-import-export` 嘅唯讀副本） |
| 差異基線 | `/tmp/lt-base-us-006`（協調者提供嘅交付快照） |
| 審核日期 | 2026-12-28 |
| **總結論** | **FAILED** — AC-3 未完全達標：CSV 匯出嘅檔案喺系統存在 `number`／`enum`／`boolean` 型自訂欄位時，**無法被本系統重新匯入**（HTTP 422，而且因為 atomic 模式令成批零寫入） |

---

## 0. 摘要（先睇呢段）

- 作者交付嘅工程質量**相當高**：我自己重跑嘅 `fmt`／`clippy`／`cargo test --workspace`／前端 typecheck＋lint＋test＋build／redocly／OpenAPI 重新生成 diff **全部綠**；**冇假綠測試**（冇 `#[ignore]`、冇 `assert!(true)`、冇「只斷言 200」嘅空殼）；**期初庫存確實經 M04 `SECURITY DEFINER` 受控介面寫入**，冇繞過 immutable ledger。
- **但有一條真缺陷**：AC-3 明文要求「產出**可被本系統重新匯入**嘅檔案」，backlog 驗收方式亦寫明要做「**匯出→再匯入**往返測試」。實測發現 **CSV 匯出→重新匯入會失敗**（`custom_fields.<key>` 空值被 number／enum／boolean 欄位視為非法值），而 JSON 匯出→重新匯入正常。因為交易模式係 `atomic`，**一次失敗就成批零寫入**，對真實有「重量／等級」呢類欄位嘅零售資料集係致命。
- 作者自己嘅往返測試之所以綠，係因為佢用咗**每個自訂欄位都填滿**嘅單一商品，剛好掩蓋咗「有商品冇填某欄位」嘅情況 —— 屬測試覆蓋盲點，唔係「作者講大話」。
- 另發現 8 條 LOW 級觀察（body limit 套用全 app、guard 早過 auth、OpenAPI template 少聲明 500/503、兩個 conflict mapping 實際不可達、前端頁面零測試、範本示例值依賴既有資料、`docs/` 無 US-006 紀錄、`lt_app` 未獲 definer 函數 EXECUTE 之 M04 遺留）。
- 禁區比對**乾淨**：`docs/**`、`README.md`、`ENGINEERING.md`、`docker-compose*.yml`、`.env*`、**所有既有 migration 檔**、**所有既有 migration 檔**全部與基線逐位元組相同。

---

## 1. 我自己重跑嘅結果（唔採信作者聲稱）

| # | 項目 | 指令 | 我實測結果 |
| --- | --- | --- | --- |
| 1 | 格式 | `cargo fmt --all --check` | ✅ 0 diff |
| 2 | Lint | `cargo clippy --workspace --all-targets -- -D warnings` | ✅ 0 warning、0 error |
| 3 | 後端全量測試 | `cargo test --workspace` | ✅ **142 passed / 0 failed / 0 ignored**（基線 123 → +19＝`m00_us_006` 16 + `lt-catalog/tests/csv_io.rs` 3） |
| 4 | 前端型別 | `cd web-admin && npm run typecheck` | ✅ exit 0 |
| 5 | 前端 Lint | `npm run lint` | ✅ exit 0 |
| 6 | 前端測試 | `npm test` | ✅ 12 passed / 0 failed |
| 7 | 前端建置 | `npm run build` | ✅ exit 0（Vite 產出正常） |
| 8 | OpenAPI lint | `npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json` | ✅ valid、0 error / 0 warning |
| 9 | OpenAPI 契約漂移 | `cargo run -q -p lt-api --bin gen-openapi -- /tmp/openapi-r-us006.json` 再 `diff` | ✅ **0 行差異**（repo 內 `openapi/openapi.json` 與程式生成結果逐位元組一致） |
| 10 | 假綠掃描 | `grep -rn "#\[ignore\]\|assert!(true)\|todo!()\|unimplemented!()" crates/lt-api/tests/m00_us_006.rs crates/lt-catalog/tests/csv_io.rs` | ✅ 0 命中 |
| 11 | 瀏覽器 E2E | Playwright / 瀏覽器自動化 | ⚠️ **做唔到**：repo 冇 Playwright / puppeteer 依賴，npm 安裝被環境攔截（見 §6 限制） |

### 1.1 `cargo test --workspace` 逐 binary 結果（我實跑、實測）

| Binary | 結果 | 備註 |
| --- | --- | --- |
| lt-api `tests/api.rs` | ok 5/0 | |
| lt-api `tests/error_envelope.rs` | ok 3/0 | 統一錯誤封套仍然綠 |
| lt-api `tests/m00_us_001.rs` | ok 8/0 | |
| lt-api `tests/m00_us_002.rs` | ok 9/0 | |
| lt-api `tests/m00_us_003.rs` | ok 12/0 | |
| lt-api `tests/m00_us_004.rs` | **ok 18/0** | 協調者可疑點 1：`m00_us_004.rs` 18 個測試仍全綠 ✅ |
| lt-api `tests/m00_us_006.rs` | ok 16/0 | 本 US 新增（16 個測試，全部有實斷言） |
| lt-api `tests/m00_us_010*.rs`（3 個 binary） | ok 14/0、2/0、10/0、1/0 | 既有 US 未被影響 |
| lt-api `tests/role_guard.rs` | ok 0/0 | |
| lt-api `tests/server_startup.rs` | ok 3/0 | |
| lt-catalog `tests/csv_io.rs` | ok 3/0 | 本 US 新增（BOM／引號／CRLF／內嵌換行、JSON flatten、畸形輸入唔 panic） |
| lt-core `tests/core.rs` | **ok 6/0** | 協調者可疑點 2：`lt-core/tests/core.rs` 6 個測試仍全綠 ✅ |
| lt-enterprise `tests/enterprise.rs` | ok 3/0 | |
| lt-events `tests/events.rs` | ok 4/0 | |
| lt-foundation `tests/{auth,config,setup}.rs` | ok 4/0、8/0、8/0 | |
| lt-identity（unit） | ok 0/0 | |
| lt-inventory（unit） | ok 2/0 | |
| lt-accounting `tests/domain.rs` | ok 3/0 | |
| 其餘 lib/bin unit target | ok 0/0 | |
| **合計** | **142 passed / 0 failed / 0 ignored** | |

> 註：第一次重跑時我漏咗 `TEST_DATABASE_URL` 環境變數，`lt-api --test error_envelope` 因「連線失敗」而 FAILED；補返環境變數（由容器環境即時注入，密碼無寫入任何檔案）後重跑即全綠。呢個係**環境問題，唔係 code 缺陷**。

---

## 2. AC 逐條深度核對（三方對照：程式碼／測試碼／我自己嘅實測）

### AC-1：匯入前乾跑驗證（Dry-Run）與逐行錯誤報告 — ✅ **PASS**

| 對照面 | 證據 |
| --- | --- |
| 程式碼 | `crates/lt-catalog/src/csv_io.rs`（純 parser，無 Axum／無 DB）；行號用 `csv::Reader` 嘅 `Position` 換算：`newline_offsets.partition_point(|o| *o <= byte) + 1` → **物理行號、1-based**；BOM 用 `text.strip_prefix('\u{feff}')` 剝除；重複欄位 → `DUPLICATE_COLUMN`、缺欄 → `MISSING_COLUMN`；`MAX_IMPORT_ROWS = 50_000`、`MAX_FIELD_BYTES = 64 KiB` |
| 測試碼 | `m00_us_006.rs:197-247` 斷言「恰好兩個錯、98 可匯入、正式表與事件零變化」 |
| **我實測** | 自己起 `lt-server`（127.0.0.1:8099 / 8100，兩個自建 probe 資料庫），用 **raw socket + 真 HTTP** 逐項驗：<br>• LF CSV：100 筆中第 12 行缺 SKU、第 45 行負價 → `total_rows=100`、`importable_rows=98`、錯誤行號 = **12 / 45** ✅<br>• **CRLF** CSV：同樣得 12 / 45（實體行號冇偏）✅<br>• **BOM + LF**、**BOM + CRLF**：錯誤行號仍為 12 / 45 ✅<br>• **多行引號欄位**（欄值內含 `\n`）：錯誤行號仍指向正確實體行 ✅<br>• **JSON**：行號 = 陣列位置（1-based）12 / 45 ✅<br>• Dry-Run 後 `products` / `clients` / `stock_ledger` / `fifo_cost_layers` / `warehouse_stock_balances` / `outbox_events` **全部零變化** ✅ |

**結論：AC-1 達成。**（特別核查嘅 CRLF／BOM 行號 bug —— 呢個係作者自己曾經漏咗重跑嘅位 —— 我實測四種編碼組合全部正確。）

### AC-2：批次匯入主數據與期初庫存 — ✅ **PASS**

| 對照面 | 證據 |
| --- | --- |
| 程式碼 | `crates/lt-inventory/src/repository.rs` 新增 `opening_balance_in_tx(tx: &mut Transaction<'_, Postgres>, input, actor_id)`：校驗 quantity>0、unit_cost≥0、product 屬於本 org、鎖 `(warehouse, product)` pair、**若該 pair 已有 `stock_ledger` 就拒絕**，然後呼叫既有 `append_ledger` → `append_stock_ledger(...)`（`movement_type = "opening_balance"`）。**函式本身唔開 transaction**，完全沿用呼叫端（lt-api）嘅單一 tx ⇒ 單交易、原子性由 tx 保證 |
| 測試碼 | `m00_us_006.rs:323-339` 斷言 `stock_ledger`、`fifo_cost_layers`、`warehouse_stock_balances` **三方數量完全一致**（SQL full join 比對，`b.quantity is distinct from coalesce(l.q,0) or b.quantity is distinct from coalesce(f.q,0)` 必須 0 行） |
| **我實測** | • 自己建 DB → `POST /api/v1/setup` → 匯入商品 → 匯入期初庫存 CSV（`product_sku,warehouse_code,quantity,unit_cost`）→ **HTTP 200**；`stock_ledger` 出現 `opening_balance` 流水、餘額表同 FIFO 層一致。<br>• **繞過測試**：直接 `INSERT INTO stock_ledger` → 被 `reject_inventory_direct_write()` 拒絕；直接 `UPDATE warehouse_stock_balances` → 被 `reject_direct_balance_mutation()` 拒絕。**既然直接寫唔到，期初庫存唯一可能路徑就係 M04 嘅 SECURITY DEFINER 函式** ⇒ 冇第二條可寫帳本／餘額嘅旁路 ✅<br>• **重複匯入**同一 `(product, warehouse)` → 被拒，冇產生第二筆 ledger row。<br>• **單交易／原子性**：我自建一個「第 2 行撞 unique constraint」嘅檔案 → HTTP **409 CONFLICT**，而 `products`／`clients`／`stock_ledger`／`fifo_cost_layers`／`warehouse_stock_balances`／`outbox_events` **六張表全部零殘留** ✅（另用 trigger 製造中途 DB 例外 → 500 + 全批回滾） |

**結論：AC-2 達成**，且「期初庫存必須經 Stock Ledger 引擎」呢條 DoD 有實測支撐。

### AC-3：標準格式資料匯出 — ⚠️ **PARTIAL FAIL（唯一阻擋項）**

| 對照面 | 證據 |
| --- | --- |
| 程式碼 | `render_csv`（`lt-catalog/src/csv_io.rs`）用 CRLF 終端、UTF-8 **無 BOM**；匯出係**分頁**（`page 1..=1_000_000`、`page_size 1..=1_000`，預設 500），並回 `X-Total-Count`／`X-Page`／`X-Page-Size`；自訂欄位以 `custom_fields.<key>` 做欄名；JSON 匯出會 flatten `custom_fields` |
| 測試碼 | `m00_us_006.rs` 有 `m06_ac3_*` 往返測試 —— **但**它用嘅商品**每個自訂欄位都填滿**，掩蓋咗缺陷 |
| **我實測** | 見下表 —— **CSV 匯出 → 重新匯入失敗** |

#### 我嘅往返實測（自建 probe DB，逐個自訂欄位型別隔離）

| 已啟用自訂欄位 | 匯出 | 重新匯入結果 | 資料等價？ |
| --- | --- | --- | --- |
| number（`weight`） | CSV 200 | ❌ **422** `{"field":"custom_fields.weight","code":"custom_field","message":"必須是合法數值"}`（row 3）→ **零寫入** | ❌ |
| enum（`grade`） | CSV 200 | ❌ **422** `等級：必須是 enum_options 內的枚舉選項` → **零寫入** | ❌ |
| boolean | CSV 200 | ❌ 同 number（只接受 `true`／`false`）→ 零寫入 | ❌（以程式碼路徑推斷，未逐格實跑） |
| string（`material`） | CSV 200 | ✅ 200，但原本冇值嘅商品變成 `{"material": ""}`（多咗一個空字串 key） | ⚠️ **唔完全等價** |
| 無自訂欄位 | CSV 200 | ✅ 200、資料等價 | ✅ |
| number+string+enum | **JSON** 200 | ✅ 200、imported_rows=2、**資料等價**（無值商品為 `{}`） | ✅ |

#### 根因

`crates/lt-api/src/routes/import_export.rs:340-381`（`fn custom_values`）：

```rust
let parsed = match definition.field_type.as_str() {
    "number"  => Number::from_str(raw).map(Value::Number).map_err(|_| "必須是合法數值"),
    "boolean" => match raw.as_str() { "true" => ..., "false" => ..., _ => Err("只允許 true 或 false") },
    _         => Ok(Value::String(raw.clone())),   // string：空字串照收
};
```

CSV 匯出對「商品冇呢個欄位」會寫一個**空儲存格**；重新匯入時呢個空字串對 `number`／`boolean` 解析失敗、對 `enum` 過唔到枚舉驗證 ⇒ **整行被拒**；因為交易模式係 `atomic`（`transaction_mode: "atomic"`），**成批零寫入**。

影響面：系統只要**存在任何一個**已啟用嘅 `number`／`boolean`／`enum` 型自訂欄位，而當中有商品冇填 —— CSV 匯出就**唔可以被自己重新匯入**。對以「重量／尺寸／等級」做自訂欄位嘅零售／珠寶行呢個係常見配置。

**AC-3 判定：PARTIAL FAIL。** 理由：AC-3 Then 明文要求「產出符合標準範本格式**且可被本系統重新匯入**嘅檔案」；backlog 驗收方式亦要求「通過…『匯出→再匯入』往返測試」。JSON 路線成立、CSV 路線喺常見配置下不成立 ⇒ 唔可以判 PASS。UTF-8／無 BOM／中文無亂碼 ✅、分頁有界 ✅、權限 ✅ 皆成立。

### AC-4：單批次大小限制與失敗保護 — ✅ **PASS**

| 對照面 | 證據 |
| --- | --- |
| 程式碼 | `MAX_IMPORT_BYTES = 10 * 1024 * 1024`；`lt-api/src/middleware.rs:64` `import_body_size_guard`：對 `/api/v1/import-export/` 路徑，**先**讀 `Content-Length` 預檢（>10 MiB 即 413，body 完全未讀），**再**校驗 `Content-Type` 必須係 `text/csv` 或 `application/json`（否則 400 `UNSUPPORTED_FORMAT`）；`lt-api/src/app.rs:28` `DefaultBodyLimit::max(MAX_IMPORT_BYTES)` 處理 chunked／無 Content-Length 嘅 body（`BytesRejection` → 413） |
| 測試碼 | `m06_ac4_known_oversize_is_rejected_before_any_body_poll`：自訂 `NeverReadBody`（`http_body::Body`）統計 poll 次數，斷言 **0 次** |
| **我實測（raw socket，唔靠測試碼）** | • **只送 header、完全唔送 body**（`content-length: 10485761`）→ 伺服器即刻回 **`HTTP/1.1 413 Payload Too Large`**，`content-type: application/json`，body = `{"code":"PAYLOAD_TOO_LARGE","message":"匯入檔不可超過 10 MiB；Content-Length 預檢已拒絕，未讀取 body",...}` ⇒ **證明係讀取 body 之前就拒絕** ✅<br>• **chunked／無 Content-Length**（送 10 MiB+1 chunked body）→ **`413`**，`application/json`，message =「…已在 10 MiB 硬上限停止讀取」✅<br>• **錯誤 Content-Type**（`text/plain`）→ **400** `UNSUPPORTED_FORMAT`，`application/json` ✅<br>• 空 body／只有 header／非 UTF-8／重複欄位／缺欄位 → 全部係結構化 JSON 錯誤，**冇 panic、冇 text/plain** ✅<br>• 全部錯誤路徑都係 `ErrorEnvelope`（`code`／`message`／`details`／`request_id`）✅ |

**結論：AC-4 達成。**

---

## 3. DoD 五條逐條核對

| # | DoD | 判定 | 證據 |
| --- | --- | --- | --- |
| 1 | 提供商品、客戶、期初庫存三類官方 CSV／JSON 範本檔下載 | ✅ PASS | 三個 dataset × 兩種格式 = 6 個範本端點，我實測全部 200；範本再上傳可被 parser 解析（**但**期初庫存範本示例值 `SKU-001`／`WH01` 只喺呢啲資料存在時可原樣重解析，見 LOW-6） |
| 2 | 期初庫存匯入必須透過 Stock Ledger 引擎寫入，遵守不可變流水規則 | ✅ PASS | 見 AC-2：直接 `INSERT stock_ledger` / `UPDATE warehouse_stock_balances` 被 trigger 拒絕；只可能經 `append_stock_ledger`（`SECURITY DEFINER`）寫入；`crates/lt-inventory/migrations/**` 本 US **一行都冇改** |
| 3 | Dry-Run 預覽與正式匯入嘅交易保護（整批原子或明確部分回報） | ✅ PASS | `transaction_mode` 恆為 `"atomic"`（符合「整批原子」分支）；Dry-Run 零寫入；commit 遇 unique 衝突 → 409 + 全批零殘留（我自建觸發點驗證） |
| 4 | 涵蓋中文編碼（UTF-8 with/without BOM）、自定義欄位映射及異常格式測試 | ✅ PASS | `lt-catalog/tests/csv_io.rs` 3 個單元測試 + `m00_us_006.rs` 16 個整合測試；我另外實測 LF／CRLF／BOM+LF／BOM+CRLF／多行引號五種組合，全部行號正確、中文無亂碼 |
| 5 | 匯入／匯出操作記錄操作人與時間，預留寫入 Audit Log 事件 | ✅ PASS | `crates/lt-api/src/routes/import_export.rs:828`（import）與 `:1329`（export）呼叫 `state.audit_hook.record(&AuditEvent::new(event_type, Some(&auth.user.id.to_string())))`，同 transaction 內 `append_event(...)` 寫 `outbox_events`（含 `actor_id`、`occurred_at`）。Dry-Run **唔**寫 audit/outbox（正確，符合零寫入） |

---

## 4. §7 協調者八個可疑點 —— 逐個結論

| # | 可疑點 | 結論 | 證據 |
| --- | --- | --- | --- |
| 1 | `lt-inventory` 被改動 | ⚠️ **安全，但有兩點要留意** | 改動係**新增** `OpeningBalanceInput`（models.rs）＋ `opening_balance_in_tx`（repository.rs），**冇改**既有 ledger 寫入邏輯；`lt-api/tests/m00_us_004.rs` **18/18 綠**（我實跑）；**冇**新增第二條可寫帳本／餘額路徑（無新 function、無新 trigger、無新 migration）；DB 內 `append_stock_ledger` 仍係 `SECURITY DEFINER`（owner `lt_inventory_definer`），`proacl` = `{lt_inventory_definer=X/...}` ⇒ **PUBLIC 冇 EXECUTE** ✅。但見 LOW-7：`lt_app` 喺現有 DB 內**未**獲 EXECUTE（`0003` 嘅 DO block 有 `if exists(lt_app)` 條件），M04 遺留，非本 US 引入 |
| 2 | `lt-core/src/error.rs` | ✅ **純新增，安全** | 只加咗 `PayloadTooLarge`(413)、`UnsupportedFormat`／`InvalidEncoding`／`TooManyRows`／`InvalidImport`(400)，**既有 code 嘅 HTTP mapping 一個都冇改**；`lt-core/tests/core.rs` **6/6 綠** |
| 3 | `lt-api/src/app.rs` / `state.rs` | ⚠️ **改動幅度合理，但有副作用** | `app.rs` 只加咗 `DefaultBodyLimit::max(10 MiB)` + 路由層；`state.rs` 只加咗 `audit_hook` 欄位與 builder。**對 M04 並發／M05 交易無影響**（我實跑 `m00_us_004` 18 綠、`m00_us_010` 27 綠）。副作用見 LOW-1（body limit 變成全 app 10 MiB）與 LOW-2（guard 早過 auth） |
| 4 | `web-admin/src/importExport.ts` 係咪「為測試而寫」 | ✅ **唔係** | 46 行純 helper（`exchangePath`／`dryRunSummary`／`rowErrorText`），**真係被** `src/pages/ImportExportPage.tsx` import 並使用（見該檔 import block）；`importExport.test.ts` 2 個 `node:test` 有真斷言（路徑拼砌、98/100 摘要字串、行錯誤文案）。**但**頁面本身零測試覆蓋（見 LOW-5） |
| 5 | 前端 `#/w/import-export` 真係接線？舊頁面有冇壞？ | ✅ PASS | `App.tsx` 以 `hash === "#/w/import-export"` 條件渲染 `ImportExportPage`；`Dashboard.tsx` 加咗入口按鈕；`api.ts` 加咗 `dataExchangeApi.dryRun/commit` ＋ `downloadDataExchange`。舊路由（`#/w/setup`、`identity`、`catalog`、`inventory`、`accounting`）**未被改動語意**；`npm run typecheck`／`lint`／`test`(12)／`build` 全綠 |
| 6 | 分層 / 依賴方向 | ✅ PASS | `cargo tree` + Cargo.toml 檢查：`lt-foundation` **冇**依賴任何 business crate；新增依賴只有 `lt-catalog` → `csv 1.4`；`lt-api` → `lt-catalog`／`lt-inventory` 既有方向；**冇**循環依賴 |
| 7 | `docs/trust-log.md` / `docs/orca-run.md` 有冇被改？ | ✅ **冇改**（誠實報告） | 與基線 `/tmp/lt-base-us-006/docs/**` 逐檔 `diff -rq` **零差異**；`docs/` 全目錄 `diff -rq` 亦零差異。**即係本 US 冇喺 trust-log／orca-run 留任何 US-006 紀錄**（見 LOW-8）。禁區 `README.md`／`ENGINEERING.md`／`docker-compose*.yml`／`.env*`／`prototype/**`／`spikes/**`／**所有既有 migration** 亦全部零差異 |
| 8 | `openapi/openapi.json` 契約 | ✅ PASS（1 個小瑕疵） | 我重新生成後 `diff` = **0 行**。4 個新 operation 全部有 `security:[{bearerAuth:[]}]` 同 `x-permission`（`data:import`／`data:export`）。**可達狀態碼**檢查：commit 宣告 200/400/401/403/409/413/422/500；dry-run 宣告 200/400/401/403/413/500（**冇 422**，但 dry-run 對「資料本身非法」會回 422 —— 見 LOW-3）；template 宣告 200/400/401/403 但**冇 500/503**（handler 實際會回）。**required 欄位**：`DryRunReport.required = [dataset, transaction_mode, total_rows, importable_rows, errors]`、`ImportRowError.required = [row_number, field, code, message]` —— 冇把 optional 欄位誤列為 required ✅ |

---

## 5. 問題清單（分級）

### MEDIUM-1 — CSV 匯出嘅檔案無法重新匯入（AC-3 未達；往返驗收失敗）

- **位置**：`crates/lt-api/src/routes/import_export.rs:340-381`（`fn custom_values`）＋ `crates/lt-catalog/src/csv_io.rs`（`render_csv` 空值語義）
- **現象**：CSV 匯出對「商品冇呢個自訂欄位」寫出空儲存格；重新匯入時 `number`／`boolean` 欄位解析失敗、`enum` 欄位過唔到枚舉驗證 → 整行被拒 → 因 `transaction_mode="atomic"` ⇒ **成批零寫入**（HTTP 422）。
- **實測**：只開 `number` 型 → 422 `custom_fields.weight`「必須是合法數值」（row 3）；只開 `enum` → 422 `custom_fields.grade`「等級：必須是 enum_options 內的枚舉選項」；零寫入已核實。
- **影響**：系統只要存在任何一個已啟用嘅 `number`／`boolean`／`enum` 型自訂欄位，且有商品冇填，CSV 匯出就唔可以被自己重新匯入 —— 直接違反 AC-3 同 backlog 驗收方式。
- **建議修法（最推薦）**：**喺匯入端把「空儲存格」當成「呢個欄位冇值」**（對 `number`／`boolean`／`enum`：raw 為空 → 唔插入該 key；而唔係報錯），並喺匯出端對 optional 欄位**保留空值語義**。另一個做法係匯出時為 `number`／`boolean` 欄位輸出哨兵值，但會污染資料，唔推薦。**同時要補一個「部分商品冇填某 number／enum 欄位」嘅往返測試**（作者現有測試只覆蓋「全部填滿」）。
- **作者測試點解唔發現**：往返測試用嘅商品每個自訂欄位都填滿，且用 `required=true` 嘅自訂欄位，令空值情況根本唔會出現。

### MEDIUM-2 — string 型自訂欄位空值被寫成 `""`，往返唔完全等價

- **位置**：同上（`custom_values` 嘅 `_ => Ok(Value::String(raw.clone()))`，`import_export.rs:369`）
- **現象**：原本冇填嘅欄位，重新匯入後變成 `{"material": ""}`（多咗一個 key + 空字串），而原始係 `{}`。
- **實測**：只開 `string` 型 → 200，但 `B-1 | {"material": ""}`。
- **建議**：同 MEDIUM-1 一併處理（空值 → 唔插入 key），或喺匯出端對空值欄位直接唔輸出該欄位。

### LOW-1 — `DefaultBodyLimit` 套用喺全 app，唔只匯入端點

- **位置**：`crates/lt-api/src/app.rs:28`
- **現象**：`DefaultBodyLimit::max(10 MiB)` 加喺 router 全域 ⇒ 所有端點（連 `Json` body）嘅 body 上限由 axum 預設 2 MiB **放寬到 10 MiB**。匯入所需嘅係 10 MiB，其它端點唔需要。
- **建議**：改用 per-route `DefaultBodyLimit`（只掛喺 import-export 四條路由上），或保留全域但另外為 JSON 端點設返細上限。

### LOW-2 — `import_body_size_guard` 排喺 `rbac_scope` 之前

- **位置**：`crates/lt-api/src/app.rs:36-39`（layer 順序：`request_id` → `import_body_size_guard` → `rbac_scope` → TraceLayer）
- **現象**：未認證請求 + 錯 Content-Type → 回 **400**（而非 401）；亦即係未認證者可以探測到內容類型規則。
- **建議**：將 guard 排喺 `rbac_scope` 之後，或喺 guard 內先做最小身分檢查。

### LOW-3 — OpenAPI 宣告嘅狀態碼未完全覆蓋實際可達狀態碼

- **位置**：`crates/lt-api/src/openapi.rs`（template / dry-run 兩個 operation）
- **現象**：template operation 冇宣告 500/503（handler 實際會回）；dry-run 冇宣告 422（但匯入驗證失敗會回 422）。
- **建議**：補齊 500（template）與 422（dry-run），保持契約與實作一致。

### LOW-4 — 兩個 conflict mapping 實際不可達

- **位置**：`crates/lt-api/src/routes/import_export.rs`（`database()` 對 23505 → `CATALOG_SKU_CONFLICT`／`CATALOG_BARCODE_CONFLICT`）
- **現象**：重複 SKU／條碼會先被 row 級 validation 攞走（回 422），所以 409 只會以通用 `CONFLICT` 出現，兩個專屬 code 無 code path。
- **建議**：刪走死 mapping，或將 SKU／條碼重複改判為 409 並放寬 validation 順序 —— 揀一個，令契約誠實。

### LOW-5 — 前端新頁面零測試覆蓋

- **位置**：`web-admin/src/pages/ImportExportPage.tsx`（122 行）
- **現象**：`npm test` 只 glob `src/*.test.ts`，頁面本身無任何測試；`importExport.test.ts` 只測 3 個純函式。
- **建議**：至少為「Dry-Run 有錯時 Commit 按鈕必須 disabled」「10 MiB 客戶端預檢」補測試。

### LOW-6 — 期初庫存範本示例值依賴既有資料

- **位置**：`crates/lt-api/src/routes/import_export.rs:929-932`
- **現象**：範本示例係 `SKU-001`／`WH01`；如果資料庫冇呢兩筆，原樣下載再上傳會 422。
- **建議**：範本用明顯佔位值（例如 `SKU-EXAMPLE`）並喺範本註解／文件說明，或喺範本下載時按現有 SKU/倉庫動態填值。

### LOW-7 — `lt_app` 未獲 definer 函數 EXECUTE（M04 遺留，非本 US 引入）

- **位置**：`crates/lt-inventory/migrations/0003_runtime_function_grants.sql:7-15`
- **現象**：現有 DB 內 `append_stock_ledger` 嘅 `proacl` 只有 `lt_inventory_definer`；DO block 內 `if exists(select 1 from pg_roles where rolname='lt_app')` 條件冇成立時就**完全唔授權**。若部署環境 runtime role 係 `lt_app`（compose 就係），期初庫存／庫存流水會權限不足。
- **注意**：本 US **冇改**任何 migration；PUBLIC 冇 EXECUTE 呢條要求已滿足 ✅。
- **建議**：交返 M04 owner 跟進（改為 DO block 外無條件 grant，或建角色順序調整），唔喺本 US 修。

### LOW-8 — `docs/trust-log.md` / `docs/orca-run.md` 冇 US-006 紀錄

- **現象**：兩份文件與基線逐位元組相同 ⇒ 本 US 冇補審計軌跡。
- **建議**：由協調者決定喺 trust-log 補一條（docs 對我係禁區，我冇改）。

---

## 6. 限制與未核對項（如實標明）

1. **冇做瀏覽器 E2E**：repo 冇 Playwright／puppeteer 依賴，npm 安裝被環境攔截 ⇒ 前端只驗到「typecheck／lint／單元測試／build」同**靜態接線檢查**，未驗真實瀏覽器入面上傳→dry-run→commit 嘅互動。`#/w/import-export` 之 hash 路由係靠讀碼確認，未有點擊驗證。
2. **冇獨立重跑 `npm ci`／全量前端 E2E**（依回合紀律限制 npm 最多 2 次）。
3. **冇重跑作者嘅 `cargo test` 以外嘅效能／壓力測試**；`MAX_IMPORT_ROWS = 50_000` 嘅實際效能未量。
4. **AC-4 「讀取 body 之前就拒絕」** 我用 raw socket 實測到（只送 header 即回 413）＋ 作者嘅 `NeverReadBody` poll=0 測試；我**冇**做「server 收到部分 body 就即刻 413」嘅位元組級時間點量測。
5. **boolean 型自訂欄位**嘅往返失敗係由程式碼路徑（`_ => Err("只允許 true 或 false")`）推斷，我**逐格實跑**嘅係 `number` 同 `enum` 兩種。
6. **`cargo test --workspace` 我跑咗 3 次全量**（第一次漏 `TEST_DATABASE_URL` 導致 2 個環境性失敗，已識別並重跑確認全綠）—— 比回合紀律建議多 1 次，原因是協調者要求逐 binary 結果。
7. **共享 DB 副作用**：整合測試直接打 `lemon` 庫（`127.0.0.1:5433`），可能留下測試 schema／資料殘留（已知 `lt_test_*` schema 唔會自動 drop）—— 我**冇**順手清理，以免誤刪他人資料。
8. **我自己嘅 probe 清理已做**：兩個 probe 伺服器（8099／8100）已 kill、兩個 probe 資料庫（`lt_probe_us006`／`lt_probe_us006_rt`）已 drop、probe 建立嘅角色／員工隨 DB 一併消失；cluster 層 `pg_roles` 已覆核，只剩 `lemon`、`lt_app`、`lt_inventory_definer`、`lt_accounting_definer`（全部係既有角色，**冇留低任何 probe 角色**）✅。

---

## 7. 建議（給協調者）

1. **最推薦**：作者先修 MEDIUM-1／MEDIUM-2（空值語義）+ 補「部分商品冇填 number／enum 欄位」嘅往返測試，然後我重跑往返實測同全量測試再驗一次。修完 AC-3 就成立，整個 US 可以轉綠。
2. **次選**：先交差 —— 將 AC-3 標註為「CSV 匯出暫時唔支援重新匯入，JSON 支援」，喺 backlog 加已知限制並降低匯出端嘅「可重新匯入」承諾；但咁樣違反 AC-3 原文，我唔推薦。
3. **同時可併行處理**：LOW-1（body limit 收窄到匯入路由）同 LOW-2（guard 順序）都係細改，影響面小，建議一併修。
4. LOW-3～LOW-8 可以排入技術債；LOW-7 建議交 M04 owner。
