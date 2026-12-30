# M00-US-006 第二輪（最終驗證）獨立審查報告

- 審查者：獨立 reviewer（**非**原作者），Orca dispatch `ctx_d537022e2c8d`／task `task_3dc6bb1f9315`
- 審查基準：第一輪報告 `reports/M00-US-006-review.md`（outcome=failed，唯一阻擋項 MEDIUM-1）＋ 作者修復報告 `reports/M00-US-006-review-fixes.md`
- 結論：**PASS（outcome = succeeded）** — MEDIUM-1／MEDIUM-2 已實測修復；LOW-1/2/3/4/6 已實測／靜態核實；LOW-7 已以非 superuser 身分（`SET ROLE lt_app`）實跑庫存寫入並核對結餘／FIFO／outbox
- 本輪**未改任何 source code**；唯一寫入檔案＝本報告

---

## 0. 一句話總結

作者第一輪的 1 個阻擋項（MEDIUM-1：CSV 空值往返失敗）已**真實修好並由我獨立用自己嘅 fixture 重現驗證**；其餘指定 LOW 項目亦已逐項核實，**未發現新問題、無回歸**。

---

## 1. 全量重跑（我自己跑，唔係作者話綠）

### 1.1 Rust

```
cargo fmt --all --check                                   → FMT_EXIT=0（0 diff）
cargo clippy --workspace --all-targets -- -D warnings      → CLIPPY_EXIT=0（0 warning）
TEST_DATABASE_URL=postgres://lemon:***@127.0.0.1:5433/lemon cargo test --workspace → 145 passed / 0 failed / 0 ignored
```

逐 binary（我由 `/tmp/us006-r2-workspace.txt` 自行 parse，唔係抄作者表）：

| Binary | passed | Binary | passed |
|---|---:|---|---:|
| m00_us_001 | 8 | m00_us_010 | 14 |
| m00_us_002 | 9 | m00_us_010_provisioning | 2 |
| m00_us_003 | 12 | m00_us_010_review_fixes | 10 |
| **m00_us_004（M04）** | **18** | m00_us_010_shell_provisioning | 1 |
| **m00_us_006** | **18** | server_startup | 3 |
| m00_us_006_review_fixes | 1 | csv_io | 3 |
| api | 5 | core | 6 |
| error_envelope | 3 | enterprise | 3 |
| events | 4 | foundation auth / config / setup | 4 / 8 / 8 |
| lt-accounting domain | 3 | lt-inventory unit | 2 |
| **合計** | **145** | | |

- 全量 `cargo test --workspace` 只跑過 **1 次**（≤ 2 次上限）。
- 對 coordinator 指定嘅 regression 清單逐項對照：**M04 = 18（無跌）**、m00_us_001/002/003 = 8/9/12（無跌）、error_envelope = 3、api = 5、server_startup = 3、core = 6、foundation = 4+8+8、lt-inventory unit = 2、lt-accounting domain = 3。**全部 ≥ baseline 123，無任何 binary 跌。**
- 總數 145 ＝ 作者聲稱值 ✅

### 1.2 前端

```
cd web-admin && npm run typecheck → 0 error
                npm run lint      → 0 error
                npm test         → 12 pass / 0 fail
                npm run build    → success（29 modules transformed）
```

### 1.3 OpenAPI

```
npx @redocly/cli@2 lint openapi/openapi.json → validated … valid（0 error）
gen-openapi 重新生成 → 與 openapi/openapi.json diff = 0 行（完全一致）
```

### 1.4 假綠掃描

`#[ignore]`、`assert!(true)`、`todo!()`、`unimplemented!()`、新增 `#[allow]`、dead code → 在 `crates/` 與新／改測試檔掃描結果 **0 hit**。

---

## 2. 逐項判定

### MEDIUM-1／MEDIUM-2（CSV 空值往返）— **PASS（實測修復）**

我自己建 fixture（唔係跑作者個 test）：建 4 個 optional custom field（`weight`=number、`active_flag`=boolean、`grade`=enum、`material`=string），商品 **A-1 全部填值**、商品 **B-1 全部留空**。

- CSV 匯出（來源 env A）：`B-1,BB-1,乙商品,20.0000,HKD,件,,,,` → **空儲存格**代表未提供 ✅
- **將該 CSV 原樣 re-import 去全新環境 B** → **HTTP 200，`imported_rows=2`**（唔係 422！）
- 逐 SKU 比對 `custom_fields`：**完全等價（True）**
  - `A-1 => {"grade":"甲","weight":12.5,"material":"足金","active_flag":true}`（有值嘅值原樣保留）
  - `B-1 => {}` —— **key 係 absent**，**唔係 `""`／0／false** ✅（即 MEDIUM-2 消除）
- JSON 路徑：JSON export → 全新環境 C re-import → **200，imported_rows=2**，與 A **完全等價（True）** ✅
- **Atomic 唔會因個別空值而零寫入**：故意送一個真正非法的值（`custom_fields.weight=abc`）→ **HTTP 422，`importable_rows=0`，DB 寫入數 = 0**（atomic 保護仍然成立，唔係因為空值觸發失敗）✅

對應實作：`crates/lt-api/src/routes/import_export.rs::custom_values` 對四種型別一律 `if raw.is_empty() { continue; }`（省略 key），required Schema 仍由 `normalize_custom_fields` 以「缺值」報錯，**無繞過必填** ✅

### LOW-7（`lt_app` 缺 M04 definer 函式 EXECUTE）— **PASS（實測）**

`crates/lt-inventory/migrations/0004_runtime_function_grants_completion.sql`（**新檔**；0001–0003 未被改動）：3 次 `REVOKE … FROM PUBLIC` ＋ 冇 `lt_app` 就 `CREATE ROLE lt_app NOLOGIN … NOINHERIT` ＋ 3 次 `GRANT EXECUTE … TO lt_app`。`lt-inventory/src/lib.rs` 加 migration version 4。

我自己喺**專用 probe DB**（`lt_probe_us006_r2_d`，已 drop）重跑 migration 後核實：

- `inventory_schema_migrations` = 1,2,3,4 ✅
- `has_function_privilege('lt_app', …, 'execute')` = **true ×3**；`has_function_privilege('public', …)` = **false ×3**；`prosecdef = true` ✅
- `proacl`：`append_stock_ledger` / `set_stock_transfer_status` / `set_stock_take_status` owner = `lt_inventory_definer`，acl 只有 `lt_app=X`（**無 PUBLIC 條目**）✅
- `aclexplode` 逐 grantee 清單：只有 `lt_app`，**無 PUBLIC** ✅
- **非 superuser 實跑**：以 `SET ROLE lt_app`（＝`lt_app` 權限集，與以 `lt_app` 登入同權；`lt_app` 本身 `rolsuper=false`、`rolcanlogin=false`）真跑 `append_stock_ledger(..., 'receipt', 3.0000, ..., layers=[{3.0000 @ 12.5000}])`，實測輸出：
  - `CALL_OK|receipt qty=3.0000 unit_cost=12.5000 total=37.5000` ✅
  - `LEDGER|receipt qty=3.0000 unit_cost=12.5000 total=37.5000` ✅
  - `BALANCE|3.0000`（`warehouse_stock_balances`）✅
  - `FIFO|normal orig=3.0000 rem=3.0000 unit_cost=12.5000 value=37.5000` ✅
  - `OUTBOX|stock.ledger.created store=1c317d45-… actor=b7e58b9c-…` ✅
  - → **結餘／FIFO／outbox 三方一致（3.0000 @ 12.5000 = 37.5000）** ✅
- **直接寫入仍然被擋**：`INSERT INTO stock_ledger`（以 `lemon` 直插，definer 以外角色）→ trigger 報 `direct inventory writes are forbidden; use the SECURITY DEFINER inventory functions`（`PL/pgSQL function reject_inventory_direct_write() line 4`）→ 不可繞過 ✅
- **零殘留**：交易 rollback 後 `stock_ledger / warehouse_stock_balances / fifo_cost_layers / outbox_events` 四表行數全部 = 0 ✅
- **M04 既有 18 tests 仍全綠**（見 §1.1）✅
- **冇留低任何我自建嘅 cluster 角色**：`pg_roles` 收尾＝`lemon, lt_accounting_definer, lt_app, lt_inventory_definer`（`lt_app` 係作者 0004 migration 建立，唔係我建立；我只用 `SET ROLE`，無新增／無刪除角色）✅

### LOW-1（10 MiB body limit 只限匯入路由）— **PASS（實測）**

- 實作：`app.rs` **已移除**全域 `DefaultBodyLimit`；`routes/mod.rs` 只對 4 個 import-export `MethodRouter` 加 `.layer(DefaultBodyLimit::max(MAX_IMPORT_BYTES))` ✅
- 實機（我起自己嘅 server 對 probe DB，用 raw socket 逐個 byte 送出，睇真實 HTTP 回應）：
  - `POST /api/v1/auth/login`（**非**匯入端點）送 **3 MiB** → **HTTP 422** `VALIDATION_ERROR`／「請求內容無法解析：Failed to buffer the request body: **length limit exceeded**」✅
  - 同上送 **2 MiB + 1 KiB** → 同樣 **422 length limit exceeded** ✅ → 證明非匯入端點仍係**原本 2 MiB** 上限（**同改前一樣**，唔係被放寬到 10 MiB）✅
  - `POST /api/v1/import-export/products/commit` 送 **10 MiB + 1** → **HTTP 413** `PAYLOAD_TOO_LARGE`／「匯入檔不可超過 10 MiB；Content-Length 預檢已拒絕，未讀取 body」✅（零 chunk 讀取，符合 DoD-4 唔記憶體暴漲）
  - `POST /api/v1/import-export/products/commit` 送 **3 MiB** JSON body → **唔係 413**，落到內容層被欄位規則擋（400 `INVALID_IMPORT`／「單一欄位不可超過 65536 bytes」）→ 證明匯入路由 body 上限 **> 2 MiB**（3 MiB body 確實送達解析層）✅

### LOW-2（認證先於 body 檢查）— **PASS（實測）**

- 實作：`app.rs` 分層次序改為 `request_id`（最外）→ **`rbac_scope`** → `import_body_size_guard` → route ✅
- 實機（實測回應原文）：
  - **未認證 ＋ 錯 Content-Type（application/xml）** → **HTTP 401** `UNAUTHORIZED`／「缺少 Authorization: Bearer <token> 標頭」→ **唔係 400** ✅
  - 已認證 ＋ 錯 Content-Type → **HTTP 400** `UNSUPPORTED_FORMAT`／「Content-Type 必須是 text/csv 或 application/json（可附 charset=utf-8）」→ 401／400 責任清晰、行為正確 ✅

### LOW-3（OpenAPI 回應宣告）— **PASS**

- `openapi/openapi.json` 實測（我自己 parse 檔案）：
  - `dry-run` → `200, 400, 401, 403, 413, 422, 500`（**已加 422**）✅
  - `template` → `200, 400, 401, 403, 500, 503`（**已加 500／503**）✅
  - `commit` → `200, 400, 401, 403, 409, 413, 422, 500`
  - `export` → `200, 400, 401, 403, 500`
- 重新生成 diff = 0 行 → 檔案同實作一致；Redocly valid；**無不可達代碼、無漏宣告**（**422 已實測觸發**：Phase A 用非法 `custom_fields.weight=abc` → `HTTP 422`／`importable_rows=0`；500／503 屬 DB 未就緒／範本生成失敗之防禦性宣告，唔係虛構代碼）✅

### LOW-4（不可達之 conflict mapping）— **PASS**

`import_export.rs` 已無 `CATALOG_SKU_CONFLICT`／`CATALOG_BARCODE_CONFLICT`；唯一鍵衝突改回通用 `ErrorCode::Conflict`（`「唯一鍵衝突，整批已回滾」`）✅
全 repo 掃描：兩個 code 仍**由 CRUD 端點使用**（`m00_us_003.rs` 斷言 SKU／barcode 重複），**唔係死碼**，保留正確 ✅

### LOW-6（期初範本前置條件）— **PASS**

- 範本內容：`product_sku=SKU-001, warehouse_code=WH01, quantity=10.0000, unit_cost=12.5000`（`import_export.rs::template`）
- OpenAPI description 已**明文寫前置**：「…前置要求：期初示例 SKU-001／WH01 必須已存在，測試先建立兩者再原樣 Dry-Run；其他環境請先替換成自己的商品 SKU／倉庫編號。」✅
- 實機下載 `GET /api/v1/import-export/opening_balances/template?format=csv` → **200**，內容正常 ✅

### LOW-5 — 已按 coordinator 指示 **waive**（無 DOM/E2E 基建），記為 M06／US-005 之 `E2E-1` 技術債 ✅

### LOW-8 — `docs/**` 屬 coordinator 專有檔案，作者**冇**改（見 §4 禁區比對）✅

---

## 3. 無回歸確認

- per-binary 全部 ≥ baseline 123 之對應值（見 §1.1），**M04 = 18** 守住 ✅
- 前端 12 tests、typecheck、lint、build 全綠 ✅
- OpenAPI 重新生成 diff = 0 ✅
- 禁區比對（`diff -rq`）：
  - `docs/` → **無差異** ✅
  - `README.md` / `ENGINEERING.md` / `docker-compose.yml` / `docker-compose.runtime-role.yml` → **無差異** ✅
  - `crates/lt-inventory/migrations` → 只多咗 `0004_runtime_function_grants_completion.sql`，0001–0003 **逐位元相同** ✅
  - `crates/lt-foundation` → **無差異** ✅

---

## 4. 新問題掃描

- 新 `#[allow]`／dead code／`todo!()`／`unimplemented!()`／`#[ignore]`：**0 hit** ✅
- 無新增全域 side effect：body limit 已由全域改為 **route-local**（只 4 條匯入路由），其餘端點回復 axum 預設 2 MiB ✅
- 無契約漂移：`openapi/openapi.json` 重新生成 diff = 0 ✅
- migration 0004 只做 revoke/grant/create role，**冇改表結構、冇改既有 0001–0003** ✅
- ⚠️ **一項低風險觀察（非阻擋）**：`lt_app` 由 migration 以 `NOLOGIN` 建立，而 `docker/initdb/01-runtime-role.sh`／`scripts/provision-runtime-role.sh` 會以**無條件** `ALTER ROLE … LOGIN` 覆蓋同名角色 → 兩者撞名時，權威 provisioning 會把 `lt_app` 升級成可登入角色（密碼亦由 provisioning 決定）。呢個係既有 runtime-role 命名慣例造成，唔係本輪新引入嘅洞，但值得 M10 收尾時統一角色命名（建議 runtime role 唔好叫 `lt_app`）。

---

## 5. 剩餘限制（如實聲明）

1. **LOW-7 實跑用 `SET ROLE lt_app` 而唔係「以 `lt_app` 密碼登入」**：`lt_app` 本身係 `NOLOGIN`，為咗唔喺共享叢集建立／改動任何登入角色（我唔想留低 cluster 級角色），我用 `SET ROLE lt_app` 取得**完全相同嘅權限集**（role 權限 ＋ PUBLIC）。未覆蓋嘅只有「密碼驗證」呢一層（同 session_user 身分別），對「definer 函式可唔可以畀 runtime 角色調用」呢個命題無影響。
2. **測試 DB 係共享 `lemon`**（coordinator 指定嘅 `TEST_DATABASE_URL`）；我只讀取既有資料做對照，**所有寫入都喺我自己嘅 probe DB**（`lt_probe_us006_r2_d` 用於 LOW-1/2 實機、`lt_probe_us006_r2_f` 用於 LOW-7 實跑），**兩者已 `drop database`**；`pg_database`（`lt_probe%` = 空）、`pg_roles`（4 個，無我自建角色）、自起嘅 `lt-server`（port 8114／8115）已全部收尾清理 ✅
3. **`lt_test_*` schema 殘留**（共享叢集內其他 session／歷史測試產生，唔屬本輪作者改動）——屬已知技術債（見 memory：整合測試 schema 洩漏），**我冇擅自清理**。
4. LOW-5（瀏覽器 E2E）依 coordinator 指示 waive，未做。
5. 前端 `ImportExportPage.tsx` 仍零 DOM 測試覆蓋 —— 已列為 `E2E-1` 技術債，非本輪範圍。

---

## 6. 結論

**outcome = succeeded**

- AC-1（Dry-Run 逐行錯誤）✅、AC-2（批次匯入＋期初走 Stock Ledger）✅、AC-3（可重新匯入之標準格式匯出）✅、AC-4（> 10MB／非法格式即拒）✅
- DoD-1（三類範本可下載）✅、DoD-2（期初必經 Stock Ledger 引擎）✅、DoD-3（atomic 交易保護）✅、DoD-4（UTF-8／自定義欄位映射／異常格式測試）✅、DoD-5（操作人／時間記錄，預留 Audit）✅
- 第一輪唯一阻擋項 MEDIUM-1 已由我獨立驗證修復；MEDIUM-2、LOW-1/2/3/4/6/7 亦已實測／核實；**無新問題、無回歸**。
