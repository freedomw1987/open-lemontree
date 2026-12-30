# M00-US-003 獨立 Review（Gate 4 品質審核 ＋ Gate 4.5 需求對帳）

> Reviewer：獨立 reviewer subagent（未參與實作；只讀 repo ＋ 自跑驗證 ＋ 唯讀 probe）
> 被審對象：M00-US-003（Module M03 catalog，8 SP）｜作者工作樹：`us-003-catalog`
> Review 工作目錄：`/Users/apple/orca/workspaces/open-lemontree/review-us-003`（dev worktree 唯讀複本）
> 基線快照：`/tmp/lt-base-us-003`（未動工前原狀）
> 日期：2026-12-28

---

## 0. 結論摘要

| 項目 | 判定 |
| --- | --- |
| AC-1 商品／SKU／定價／條碼查詢 | **PASS**（附 MEDIUM-1、MEDIUM-2、LOW-1） |
| AC-2 動態自定義欄位 Schema | **PASS** |
| AC-3 非法值 422 欄位級攔截 | **PASS** |
| AC-4 客戶軟刪除與歷史追溯 | **PASS**（附 LOW-5） |
| DoD-1 CRUD＋前端＋分頁＋關鍵字／條碼搜尋 | **PASS**（前端「全部狀態」篩選失效 → MEDIUM-2） |
| DoD-2 Schema CRUD＋五型別＋`label: value` | **PASS** |
| DoD-3 資料庫層 Unique Index | **PASS** |
| DoD-4 軟刪除＋歷史關聯自動化整合測試 | **PASS**（附 LOW-5） |
| DoD-5 主數據異動發布標準領域事件 | **PASS** |
| 禁區（docs／prototype／spikes／README／ENGINEERING／docker-compose／.env／既有 migration） | **未被改動** ✅ |
| 假綠掃描（`#[ignore]`／`assert!(true)`／新增 `#[allow(`／靜默略過 DB） | **未發現** ✅ |
| 契約漂移（security／x-permission／PROTECTED_ROUTES） | **未發現** ✅（35/35 對齊） |

**總判定：PASS（有 2 項 MEDIUM、5 項 LOW 需修正；無 BLOCKER）**

本次未發現假綠測試、未發現禁區改動、未發現契約漂移、未發現 M03 越界寫庫存。兩項 MEDIUM 都係「公開契約／UI 講咗一件唔真嘅事」，功能本身跑得通，但會误导下游（M07 插件作者、web-admin 使用者），建議喺本 US 收尾前修。

---

## 1. 我自己重跑嘅驗證（第 5 節要求）

### 1.1 `cargo fmt --all --check`（取 cargo 自己嘅 exit code）

```
$ cargo fmt --all --check; echo "FMT_EXIT=$?"
FMT_EXIT=0
```

### 1.2 `cargo clippy --workspace --all-targets -- -D warnings`

```
$ cargo clippy --workspace --all-targets -- -D warnings; echo "CLIPPY_EXIT=$?"
   Checking lt-catalog v0.1.0 (.../crates/lt-catalog)
   Checking lt-api v0.1.0 (.../crates/lt-api)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 19.62s
CLIPPY_EXIT=0
```
0 error / 0 warning。

### 1.3 `TEST_DATABASE_URL=... cargo test --workspace`（逐 binary）

```
TEST_DATABASE_URL=postgres://lemon:<redacted>@127.0.0.1:5433/lemon cargo test --workspace
```

| Test binary | 我的結果 |
| --- | --- |
| `lt-api tests/api.rs` | `5 passed; 0 failed; 0 ignored` |
| `lt-api tests/m00_us_001.rs` | `8 passed; 0 failed; 0 ignored` |
| `lt-api tests/m00_us_002.rs`（M02 回歸） | `9 passed; 0 failed; 0 ignored` |
| `lt-api tests/m00_us_003.rs`（本 US） | `11 passed; 0 failed; 0 ignored` |
| `lt-api tests/server_startup.rs` | `3 passed; 0 failed; 0 ignored` |
| `lt-core tests/core.rs` | `6 passed; 0 failed; 0 ignored` |
| `lt-enterprise tests/enterprise.rs` | `3 passed; 0 failed; 0 ignored` |
| `lt-events tests/events.rs` | `4 passed; 0 failed; 0 ignored` |
| `lt-foundation tests/auth.rs` | `4 passed; 0 failed; 0 ignored` |
| `lt-foundation tests/config.rs` | `8 passed; 0 failed; 0 ignored` |
| `lt-foundation tests/setup.rs` | `8 passed; 0 failed; 0 ignored` |
| 各 crate unit test | `0 passed; 0 failed; 0 ignored`（無單元測試） |
| **總 exit code** | **0** |

**與作者 log 對照**：`reports/m03-workspace-test.log` 逐 binary 通過數與我獨立跑嘅結果**完全一致**（5/8/9/11/3/6/3/4/4/8/8），無矛盾。

### 1.4 前端

```
$ cd web-admin && npm ci && npm run typecheck && npm run lint && npm run build
TYPECHECK_EXIT=0
LINT_EXIT=0
BUILD_EXIT=0
```
（oxlint 0 error／0 warning；vite build 成功）

### 1.5 Redocly

```
$ npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json
validating openapi/openapi.json...
openapi/openapi.json: validated in 25ms
Woohoo! Your API description is valid. 🎉
REDOCLY_EXIT=0
```

### 1.6 `gen-openapi` 重生成 diff（冇覆蓋 repo 檔）

```
$ cargo run -q -p lt-api --bin gen-openapi -- /tmp/openapi-r-us003.json
wrote /tmp/openapi-r-us003.json
$ diff /tmp/openapi-r-us003.json openapi/openapi.json
DIFF_EXIT=0        # 0 bytes 差異
```
repo 內 `openapi/openapi.json` **冇漂移**。

### 1.7 假綠掃描

```
$ grep -rn 'allow(|ignore]|assert!(true' crates/ web-admin/src
crates/lt-foundation/tests/common/mod.rs:73:    #[allow(dead_code)]      ← 既有（M01 時代）
crates/lt-api/tests/common/mod.rs:151:#[allow(dead_code)]                  ← 既有（基線同位置，diff 未改）
```
- `#[ignore]`：**0**
- `assert!(true)`：**0**
- 本 US **新增** `#[allow(`：**0**（兩處皆為基線既有，`/tmp/lt-base-us-003/crates/lt-api/tests/common/mod.rs:148` 已有同一行）
- 靜默略過 DB：**未發現**（`crates/lt-api/tests/common/mod.rs:23-30` 缺 `TEST_DATABASE_URL` 會 `panic!`，唔會靜默跳過）

### 1.8 真 HTTP 實測（自起 server ＋ 自開 probe 資料庫）

環境：自建資料庫 `lemon_probe_us003`；自起真 server
`DATABASE_URL=postgres://lemon:***@127.0.0.1:5433/lemon_probe_us003 LT_JWT_SECRET=<32字元> LT_BIND_ADDR=127.0.0.1:8099 cargo run -q -p lt-api --bin lt-server`
（server 已於實測後停止、probe 資料庫已 `drop database`，8099 port 已釋放）

| 實測項 | 結果 |
| --- | --- |
| 重複 SKU | **HTTP 409**，`code=CATALOG_SKU_CONFLICT`，`details[0].field="sku"` |
| 重複條碼 | **HTTP 409**，`code=CATALOG_BARCODE_CONFLICT`，`details[0].field="barcode"` |
| 缺必填自定義欄位 | **HTTP 422**，`details[0].field="custom_fields.gia_cert_no"`，`message` 含「必填」 |
| 型別不符（number） | **HTTP 422**，`details[0].field="custom_fields.weight"`，「必須是數值，不可送字串」 |
| 型別不符（boolean） | **HTTP 422**，`custom_fields.is_gift`，「必須是布林值 true／false」 |
| 型別不符（date） | **HTTP 422**，`custom_fields.certified_on`，「必須是有效日期，格式 YYYY-MM-DD」（送 `2026-02-30` 被拒） |
| 型別不符（enum） | **HTTP 422**，`custom_fields.grade`，「必須是 enum_options 內的枚舉選項」（送 `C` 被拒，選項為 A/B） |
| 未知 `custom_fields` key | **HTTP 422**，`custom_fields.unregistered`，「欄位 unregistered 未註冊或已停用」→ **一致設計：拒絕** |
| 無對應權限（角色只有 `product:read`） | **HTTP 403**，`code=AUTH_SCOPE_DENIED`；DB 計數 **完全零變更**（products `10002→10002`、outbox `9→9`、clients `1→1`） |
| 未登入讀取 | **HTTP 401** `UNAUTHORIZED` |
| `GET` 條碼精準查詢 | **HTTP 200**，回傳商品 id 同建立時一致（`e524922a-…`），實測 **5.0–5.4ms** |
| 越權讀其他模組 | viewer 對 `/catalog/clients`、`/catalog/custom-fields` → **403**（權限碼隔離正確） |
| 軟刪除客戶 | DELETE → **204**；預設列表 `total=0`；`status=inactive` → `total=1` 且 `is_active=false` |
| 軟刪除商品 | DELETE → **204**；預設列表 `total=0`；`status=inactive` → `total=1`；`GET /products/{id}` 仍 **200** 且 `is_active=false`、`deactivated_at` 有值 |
| 分頁／關鍵字／條碼搜尋 | `?q=SKU-001` → total 1；`?q=鑽石`（繁中，正確 URL 編碼）→ total 1；`?barcode=4890000000017` → total 1；`?filter_key=gia_cert_no&filter_value=GIA-24891022` → total 1 |
| `label: value` | API `custom_field_displays[].text = "GIA 證書編號: GIA-24891022"`；`pos_custom_field_displays` 只含 `showInPos=true` 嘅欄位（1 條）；前端 `CatalogPage.tsx:131` 直接 render `display.text` → **真係喺前端呈現，唔係只喺 API** |

---

## 2. 逐條 AC 深度核對

### AC-1：建立商品、SKU、定價與條碼查詢 → **PASS**

**實作**：`crates/lt-catalog/src/models.rs:82-127`（Product／CreateProduct／UpdateProduct）、`crates/lt-catalog/src/repository.rs:182-437`、`crates/lt-api/src/routes/catalog.rs`（products 6 個 operation）。
**測試**：`crates/lt-api/tests/m00_us_003.rs::m03_ac1_create_product_barcode_lookup_and_unique_conflicts`、`m03_ac1_barcode_lookup_is_under_200ms_with_10000_products`、`m03_dod_database_unique_indexes_reject_concurrent_duplicates`。

**逐子項**：
- SKU／售價／貨幣／單位／唯一條碼齊備 → PASS。實測回傳 `sku / price="128.5000"（十進位字串）/ currency="HKD" / unit="件" / barcode`。
- 條碼精準查詢 200ms 內 → PASS。**效能斷言係真斷言**：`m00_us_003.rs:241-245` 係 `assert!(elapsed.as_millis() < 200, "條碼查詢實測 {:?}，必須 < 200ms", elapsed)`；**測試資料量 = 10,000**（`:210-219` `generate_series(1, 10000)`）；我重跑 3 次得 **14ms / 15ms / 18ms**（作者 log 為 38ms，屬機器負載差異，兩者都遠低於 200ms）。斷言係真嘅，唔係「寫落報告就算」。
- 重複 SKU／條碼 → 409 → PASS。**唔係 application 先查後寫**：`crates/lt-catalog/migrations/0001_catalog_init.sql:19-20` 有 `create unique index products_organization_sku_key on products (organization_id, sku)` 同 `products_organization_barcode_key on products (organization_id, barcode)`；衝突由 `repository.rs:97-122` 將 SQLSTATE `23505` + constraint 名映射成 409。
  - **繞過 application 直接 INSERT 實測**（`psql` 直插，唔經 API）：
    ```
    insert into products (..., sku, barcode, ...) values (..., 'PERF-000001', 'BYPASS-BAR-1', ...);
    ERROR:  duplicate key value violates unique constraint "products_organization_sku_key"
    DETAIL:  Key (organization_id, sku)=(..., PERF-000001) already exists.
    insert into products (..., sku, barcode, ...) values (..., 'BYPASS-SKU-1', '4890000100001', ...);
    ERROR:  duplicate key value violates unique constraint "products_organization_barcode_key"
    ```
    → **DB 層真擋，唔係得靠應用層檢查** ✅
- **但**：條碼查詢**冇行 index**，而且公開契約講咗假話 → **MEDIUM-1**（見 §4）。
- **EXPLAIN (ANALYZE) 實測**（10,001 筆商品）：
  ```
  -- 實際執行嘅語句（repository.rs:196-198）
  explain (analyze, buffers) select id, sku from products where barcode = '4890000109999';
   Seq Scan on products  (cost=0.00..308.01 rows=1 width=27) (actual time=0.580..0.581 rows=1 loops=1)
     Filter: (barcode = '4890000109999'::text)
     Rows Removed by Filter: 10000
   Execution Time: 0.604 ms

  -- 加埋 organization_id 之後
  explain (analyze) select id from products where organization_id = '...' and barcode = '4890000109999';
   Index Scan using products_organization_barcode_key on products  (actual time=0.014..0.015 rows=1 loops=1)
   Execution Time: 0.030 ms
  ```
  → 單欄等值查詢**無法**用 `(organization_id, barcode)` 複合 unique index 嘅前導欄 → **Seq Scan**。

**判定：PASS**（AC 字面要求「200ms 內回傳對應商品」以 5ms 達成），但附 MEDIUM-1。

### AC-2：動態自定義欄位 Schema → **PASS**

**實作**：`crates/lt-catalog/src/validation.rs`（validate_definition / normalize_custom_fields / invalid_value_reason）、`repository.rs:598-712`、`migrations/0001_catalog_init.sql:41-58`。
**測試**：`m00_us_003.rs::m03_ac2_dynamic_fields_labels_pos_display_and_exact_filtering`、`m03_ac3_rejects_wrong_number_boolean_date_enum_and_unknown_keys`、`m03_dod_custom_field_schema_crud_indexes_and_outbox_events`。

| 子項 | 判定 | 證據 |
| --- | --- | --- |
| `entity`（product/client） | ✅ | `validation.rs:30-32`；DB `check (entity in ('product','client'))` |
| 5 種型別全部有驗證 | ✅ | `validation.rs:170-191` 五個分支；**五種型別全部**喺 HTTP probe 逐一被拒（number／boolean／date／enum／string） |
| 枚舉檢查 `enum_options` 成員 | ✅ | `validation.rs:181-188`；實測送 `grade="C"`（選項 A/B）→ 422 |
| 必填 | ✅ | `validation.rs:140-150`（含空字串亦拒） |
| 預設值真套用 | ✅ | `validation.rs:136-138` `.or(definition.default_value.as_ref())`；實測建立商品省略 `metal` → `custom_fields.metal == "18K"`；DoD 測試 `weighted["custom_fields"]["weight"] == 2`（預設值 1.5 → 更新後 2） |
| `filterable` 可檢索 | ✅ | `repository.rs:214-291`；實測 `filter_key=gia_cert_no` 命中 1 筆且反向斷言唔命中另一筆 |
| `showInPos` 供 POS 取用 | ✅ | `models.rs:94-95` 提供 `pos_custom_field_displays`（`show_in_pos=true` 子集），實測只 1 條；**屬資料層交付，冇越界做 POS Terminal surface（M06）**，且有測試覆蓋 |
| 中文 `label` | ✅ | `validation.rs:42-44`（label 不可空）；實測 `"GIA 證書編號"` |
| 寫入驗證 | ✅ | `validation.rs:112-168` |
| 存 PostgreSQL **JSONB** | ✅ | `migrations/...:13` `custom_fields jsonb not null default '{}'::jsonb`；`\d products` 實測欄位型別 = jsonb |
| 列表以 `label: value` 呈現（唔裸露英文 key） | ✅ | `validation.rs:193-222` `displays()` 產生 `text = "{label}: {value}"`；**前端 `web-admin/src/pages/CatalogPage.tsx:131` `<p>{display.text}</p>`** → 真係喺前端呈現 |
| 未知 key 行為一致 | ✅ | **一致設計＝拒絕**：`validation.rs:124-134` 逐個 key 檢查，未註冊／已停用 → 422 `custom_fields.<key>`；實測 422；有測試覆蓋（`m00_us_003.rs:434`） |

**判定：PASS**。

### AC-3：非法值 422 ＋ 指出違規欄位名與原因 → **PASS**

**實作**：`crates/lt-catalog/src/validation.rs:13-26`（`validation_error` → `ErrorCode::ValidationError`，逐個 `ErrorDetail::new(field, message)`）。
**測試**：`m00_us_003.rs::m03_ac3_missing_required_field_returns_422_with_named_detail`、`m03_ac3_rejects_wrong_number_boolean_date_enum_and_unknown_keys`。

- HTTP status 對應：`crates/lt-core/src/error.rs` — `ValidationError → 422`、`CatalogSkuConflict / CatalogBarcodeConflict → 409`、既有 `Conflict → 409`。**冇混用**。
- `details` 係**欄位級**：實測每個違規欄位一項，`field` 值為 `custom_fields.<key>`（如 `custom_fields.gia_cert_no`、`custom_fields.weight`），`message` 帶原因。可見 `validation.rs:129-160` 每個 key 獨立 push 一個 detail。
- 零資料寫入：`m00_us_003.rs:401-405` 斷言 `select count(*) from products == 0`；我實測同樣（失敗建立後 products 計數不變）。
- 對比：DB 唯一衝突 → 409（`CATALOG_SKU_CONFLICT`／`CATALOG_BARCODE_CONFLICT`，`details[0].field` = `sku`／`barcode`），schema 驗證 → 422。兩者唔會混淆。

**判定：PASS**。

### AC-4：客戶軟刪除與歷史追溯 → **PASS**（附 LOW-5）

**實作**：`crates/lt-catalog/src/repository.rs:579-596` `deactivate_client`（只 `is_active=false` ＋ `deactivated_at=coalesce(deactivated_at, now())`）；`routes/catalog.rs:315-322` DELETE 端點只呼叫 `deactivate_client`。**API 完全冇物理刪除路徑**（全 crate 冇 `delete from` 語句）。
**測試**：`m00_us_003.rs::m03_ac4_client_soft_delete_preserves_historical_order_trace`、`m03_dod_product_soft_delete_list_filter_and_event`。

- 軟刪除而非物理刪除 → PASS（`is_active=false` + `deactivated_at`；DB row 仍在，實測 `GET /catalog/clients/{id}` 仍 200 且 `is_active=false`）。
- 預設列表唔再出現 → PASS（實測 `total=0`）。
- 可按參數取回 → PASS（`status=inactive` → `total=1`）。
- 客戶名稱與聯絡資料保留 → PASS（`name`／`contact_name`／`phone`／`email`／`address` 欄位原地保留，唔 scrub）。
- 商品軟刪除同樣處理 → PASS（backlog 業務規則要求「商品與客戶」都要；`repository.rs:420-437` `deactivate_product` 同款，實測預設列表隱藏、`status=inactive` 可取回）。
- 「歷史關聯仍可追溯」→ PASS 但證據有限 → 見 **LOW-5**。

**判定：PASS**。

---

## 3. DoD 逐條核對

### DoD-1：商品／條碼／客戶主數據 CRUD API ＋ 前端管理頁面，分頁 ＋ 關鍵字／條碼搜尋 → **PASS**

- API：商品 6 個 operation、客戶 5 個、Custom Fields 5 個 = **16 個**，全部喺 `crates/lt-api/src/routes/mod.rs:27-48` 註冊（我逐個對過，冇漏）。
- 前端：`web-admin/src/pages/CatalogPage.tsx`（商品／客戶／Custom Fields 三分頁）、分頁元件 `Pagination`（第 114-116 行，含每頁筆數／上一頁／下一頁）、關鍵字搜尋 input（`aria-label="關鍵字篩選"`）、**條碼搜尋 input（`aria-label="條碼搜尋"`，`CatalogPage.tsx:107`，`barcode` 參數有送）**。
- 路由：`App.tsx:151` `catalog={hash === "#/w/catalog"}` → `Dashboard.tsx:35` render `<CatalogPage>`、`Dashboard.tsx:53` 有「商品與客戶」入口按鈕。`#/w/setup`／`#/w/identity` 唔受影響（`App.tsx` 只新增一行；`Dashboard.tsx:28` 由 `if (identity)` 改為 `if (identity || catalog)`，identity 分支內容不變）。
- **MEDIUM-2**：前端「全部狀態」篩選失效（見 §4）。

### DoD-2：Custom Fields Schema 完整 CRUD ＋ 驗證引擎（字串／數值／布林／日期／枚舉），前端列表與 POS 統一以中文名稱呈現 → **PASS**

- Schema CRUD：Create／List／Get／Update／Delete 5 個 operation 齊；Delete = 停用（`enabled=false`）保留歷史 label。
- 驗證引擎：5 型別全有（AC-2 表）。
- `label: value`：**API**（`custom_field_displays[].text`）＋**前端**（`CatalogPage.tsx:131` render `display.text`）雙端一致。
- POS：POS Terminal surface 屬 M06，本 US 只做資料層（`pos_custom_field_displays` 子集），已交付且有測試。→ PASS（依協調者界定）。

### DoD-3：SKU 與條碼唯一性於資料庫層加設 Unique Index → **PASS**

- `migrations/0001_catalog_init.sql:19-20` 兩條 `create unique index`。
- `psql \d products` 實測：`products_organization_sku_key UNIQUE, btree (organization_id, sku)`、`products_organization_barcode_key UNIQUE, btree (organization_id, barcode)` ✅
- 繞過 application 直接 INSERT 被 DB 擋（§1.8 實測）✅
- 併發：作者測試 `m03_dod_database_unique_indexes_reject_concurrent_duplicates` 用 `tokio::join!` 兩交易同 insert，斷言 23505——**係真斷言**（`assert_ne!(first.is_ok(), second.is_ok())` ＋ `assert_eq!(code, Some("23505"))`）。

### DoD-4：軟刪除與歷史關聯保留具備自動化整合測試 → **PASS**（LOW-5）

- `m03_ac4_client_soft_delete_preserves_historical_order_trace`（真斷言：預設列表 total=0、inactive total=1、join 追溯 name/phone、`is_active=false`）＋ `m03_dod_product_soft_delete_list_filter_and_event`（真斷言：`select is_active, deactivated_at is not null` == `(false, true)`）。
- LOW-5 見 §4。

### DoD-5：所有主數據異動發布標準內部領域事件 → **PASS**

- **同一交易內寫入 outbox（唔係 commit 之後）** ✅
  - `crates/lt-catalog/src/repository.rs:153-180` `append_event(&mut Transaction<'_, Postgres>, ...)` 用 `.execute(&mut **tx)` 寫入**同一個 tx**。
  - 所有呼叫點（`:381, :409, :428, :540, :569, :586, :668, :688, :700`）**全部在 `tx.commit()` 之前**。
  - **實證**：重複 SKU／條碼嘅 409 建立（DB 錯誤 → tx 回滾）之後，outbox 事件數**完全冇增加**（probe DB 內 `product.created` 恰好 1 筆對 1 個商品；`client.created` 1、`client.deactivated` 1、`custom_field.defined` 5 對 5 個 Schema）。
- **`event_type` 命名對齊 `docs/system-design.md` §5／§4.1** ✅
  - 實作：`product.created` / `product.updated` / `product.deactivated` / `client.created` / `client.updated` / `client.deactivated` / `custom_field.defined`。
  - §4.1 明文列舉 `product.updated` → **直接對齊**；`entity.action` 慣例一致（`custom_field.defined` 見 LOW-4）。
- **`schema_version` = `"1.0"`** ✅
  - `crates/lt-events/src/envelope.rs:9` `pub const SCHEMA_VERSION: &str = "1.0";`，`EventEnvelope::new` 固定填入。
  - DB 實測：全部 outbox 事件 `schema_version = 1.0`（`group by event_type, schema_version` → 5 組全部 1.0）。
- **測試真斷言事件寫入** ✅：`m00_us_003.rs:187-200`（斷言 `product.created` + `product.updated` 兩筆、順序同 payload name）、`:581-599`（斷言 `client.deactivated` 且 `schema_version == "1.0"`、同 created/updated/deactivated 三筆齊）、`:699-711`（斷言 `custom_field.defined` 3 筆、全部 `1.0`、action = created/updated/disabled）、`:746-751`（`product.deactivated` 計數 == 1）。
- **事件信封欄位**：`event_id`／`event_type`／`schema_version`／`occurred_at`／`store_id`／`actor_id`／`payload` 全部齊（`repository.rs:167-176`）。`store_id` 為 NULL（M03 係組織層資料，唔假裝有門店 scope；`repository.rs:159` 有註釋），非空欄位 0 筆 ✅。

---

## 4. 問題清單（分級）

### 🔴 MEDIUM-1：條碼精準查詢實際走 **Seq Scan**，但公開 OpenAPI 契約寫明「使用 unique index」

- **位置**：`crates/lt-api/src/routes/catalog.rs:149`（description）、`crates/lt-catalog/src/repository.rs:195-206`（實作）
- **契約原文**：`crates/lt-api/src/routes/catalog.rs:149`
  > `description = "使用 products_organization_barcode_key unique index；需要 product:read。"`
- **實情**：`repository.rs:196-198` 查 `select ... from products where barcode = $1`（**冇 organization_id**）。unique index 係複合欄位 `(organization_id, barcode)`，單欄等值無法用前導欄 → PostgreSQL 行 **Seq Scan**。
- **證據**（§1.8 EXPLAIN ANALYZE，10,001 筆）：`Seq Scan on products ... Rows Removed by Filter: 10000`；加 `organization_id` 之後先變 `Index Scan using products_organization_barcode_key`（Execution Time 0.030ms vs 0.604ms）。
- **影響**：
  1. **公開契約講咗一件假事** —— `openapi/openapi.json` 係畀 M07 插件作者同 SI 開發者睇嘅，佢哋會假設條碼查詢係 O(log n) index scan；實際係 O(n)。商品量上 10 萬後成本線性增長。
  2. 與 AC-1「條碼精準查詢」嘅「精準」語意（精確比對，非模糊）無關，AC 字面要求仍達標（5ms）。
- **可執行修正**：
  - 修 A（建議，最小）：`product_by_barcode` 改為同時帶 `organization_id` 條件（`repository.rs` 已有 `organization_id(pool)` helper 可重用）→ index scan 生效，契約變真，順帶關掉 LOW-1。
  - 修 B：若要保留跨 org 全域條碼查找（單一 org 實例下不需要），則改用**獨立**嘅 `create unique index products_barcode_global_key on products (barcode)`，並同步改 description。
  - 修 C（最低成本、只修契約）：把 description 改成如實描述（`以 barcode 精確比對查詢；資料量增長時成本線性上升`），並喺 `m00_us_003.rs` 加一條 EXPLAIN 斷言鎖住計劃。

### 🔴 MEDIUM-2：web-admin「全部狀態」篩選**實際無效**（前端唔送 `status`，後端預設只返 active）

- **位置**：`web-admin/src/api.ts:267`（products/clients list）、`web-admin/src/api.ts:400`（custom-fields list）；後端預設：`crates/lt-catalog/src/models.rs:54-58`
- **前端程式碼**：
  ```ts
  if (params.status && params.status !== "all") query.set("status", params.status);
  ```
  → 使用者揀「全部狀態」(`status="all"`) 時，**`status` 參數完全唔會送出**。
- **後端語意**：
  ```rust
  let status = match self.status.as_deref() {
      Some("all") => None,
      Some("inactive") => Some(false),
      _ => Some(true),          // ← 參數缺席 = 只返 active
  };
  ```
- **實測（10,002 筆）**：
  | 請求 | total |
  | --- | --- |
  | 冇 `status` 參數 | **10001**（只有 active） |
  | `status=active` | 10001 |
  | `status=inactive` | 1 |
  | `status=all` | **10002**（全部） |
  → 前端「全部狀態」送出嘅等同「冇 status」→ 只會顯示 10001，**永遠睇唔到已停用嗰 1 筆**。
- **影響**：UI 提供咗一個控制，但佢做唔到自己標示嘅事，而且係**靜默錯誤結果**（比報錯更易令人誤以為資料完整）。商品、客戶、Custom Fields 三個列表都中招。呢個係本 US 新交付嘅功能（`CatalogPage.tsx:108` 嘅 `<option value="all">全部狀態</option>`）。
- **可執行修正**：`web-admin/src/api.ts:267` 同 `:400` 改成
  ```ts
  if (params.status) query.set("status", params.status);   // all 由後端解析
  ```
  並加一條前端／API 測試覆蓋 `status=all` 語意。

### 🟡 LOW-1：`product_by_barcode` / `get_product` / `list_products` / `list_clients` 全部冇 `organization_id` 條件

- **位置**：`crates/lt-catalog/src/repository.rs:184`（`get_product`：`where id = $1`）、`:196`（`product_by_barcode`：`where barcode = $1`）、`:301`（products list base）、`:460`（clients list base）、`:441`（`get_client`）
- **證據**：unique index 係 **per-org** → 實測另一 org 可以插入**同一條碼**（`insert ... organization_id='11111111-…', barcode='4890000100001'` → `INSERT 0 1` 成功）。因此 `product_by_barcode` 嘅 `fetch_optional` 喺多 org 情況下會返到**唔確定邊個** org 嘅商品。
- **影響**：v1 係「單組織多門店自託管」實例（`docs/req/M00-US-003-requirement.md` R3 明講「v1 唔做複雜多租戶共享資料庫隔離」），實務上只有一個 org → **無實際安全影響**。但 schema 有 `organization_id` 而 query 層完全 org-blind，屬設計不一致；一旦日後支援多 org 實例即成跨 org 讀取漏洞。
- **可執行修正**：同 MEDIUM-1 修 A 一併處理（查詢帶 `organization_id`）；或喺 `docs/system-design.md` 明文記錄「M03 查詢層假設單 org」。

### 🟡 LOW-2：壞 UUID path param 回 `text/plain` 400，唔符合統一 ErrorEnvelope 契約

- **位置**：`crates/lt-api/src/routes/catalog.rs:108`（`Path(id): Path<Uuid>`）、`:160`（`Path(barcode): Path<String>` 為 String 無此問題）
- **實測**：`GET /api/v1/catalog/products/not-a-uuid` → `HTTP/1.1 400 Bad Request`、`content-type: text/plain`（**唔係** `docs/system-design.md` §5 定義嘅 `code`/`message`/`details`/`request_id` JSON 信封）。
- **對照證明係既有問題、唔係本 US 引入**：同一 server 上 `GET /api/v1/identity/employees/not-a-uuid` → `HTTP/1.1 500 Internal Server Error`、`text/plain`（**更差**）。即係 M02 已有同類問題，catalog 反而較好。
- **建議**：列為跨 Module 技術債（統一加 `Path` rejection handler），唔算本 US 缺陷。

### 🟡 LOW-3：route 層權限碼字面值冇自動化對帳中央清單

- **位置**：`crates/lt-api/src/routes/catalog.rs:17-22`（`const PRODUCT_READ: &str = "product:read";` 等 6 個）
- **事實**：**權限碼清單仍然只有一份**（`crates/lt-identity/src/permissions.rs:25-37` M03 群組，6 個碼），`/api/v1/identity/permissions` 亦由該處衍生（`routes/identity.rs:238` `permissions::catalog()`）。catalog **冇另開一份清單** ✅；route 常數只係**引用**（同一既有 pattern：`routes/identity.rs:18` `const MANAGE: &str = "identity:manage";`）。
- **殘留風險**：`crates/lt-identity/src/repository.rs:306-311` 用 `permissions::is_known(code)` 喺建角色時攔截未知碼 → 若 route 常數寫錯，**該權限碼永遠無法被指派**，端點會變成永久 403（fail-closed，唔係安全漏洞），但**冇任何測試會捉到呢個 drift**。
- **建議**：喺 `crates/lt-api/tests/m00_us_003.rs` 加一條斷言，比較 route 常數集合 ⊆ `lt_identity::permissions::catalog()` 嘅 code 集合。

### 🟡 LOW-4：`custom_field.defined` 一個 `event_type` 承載 created／updated／disabled

- **位置**：`crates/lt-catalog/src/repository.rs:668`（created）、`:688`（updated）、`:700`（disabled）——三者都係 `custom_field.defined`，靠 `payload->>'action'` 區分
- **對照**：`docs/system-design.md` §4.1 嘅慣例係 `entity.action`（`product.updated`、`order.completed`）；§5 只定信封格式、冇規定 custom field 事件名 → **唔算違約**，但命名唔一致。M07 插件按 `event_type` 訂閱時，一個 type 帶三種語意會難分流。
- **建議**：改用 `custom_field.created` / `custom_field.updated` / `custom_field.disabled`（需同步更新 `m00_us_003.rs:699-711` 嘅斷言）。

### 🟡 LOW-5：AC-4「歷史訂單仍可完整追溯」只可以靠**測試自建嘅合成表**證明

- **位置**：`crates/lt-api/tests/m00_us_003.rs:517-530`
  ```rust
  sqlx::query("create table historical_sales_orders (id uuid primary key, client_id uuid not null references clients(id) on delete restrict, client_name text not null, client_phone text not null)")
  ```
- **事實**：現實 repo **冇任何訂單表**（M05/M06 未建），所以 AC-4 嘅前提「客戶已有歷史銷售訂單關聯」喺呢個 US **唔可能真實滿足**。測試係自己建一張帶 `on delete restrict` FK + 名稱／電話快照欄位嘅表去模擬。
- **真正成立嘅部分**：API 完全冇物理刪除路徑、客戶 name／contact_name／phone／email／address 原地保留、`is_active=false` + `deactivated_at` → 日後 M05/M06 用真實 FK（`on delete restrict`）+ 快照欄位即可追溯。
- **建議**：AC-4 判定 PASS（軟刪除 + 保留聯絡資料呢部分實錘），但喺 backlog 或交付摘要標明「歷史訂單追溯」嘅真實驗證待 M05/M06 有訂單表後補；避免後續 US 以為已 100% 驗證。

---

## 5. 範圍、禁區與可疑點逐項判斷

### 5.1 禁區檢查（`diff -rq` vs `/tmp/lt-base-us-003`）

```
$ diff -rq --exclude=.git --exclude=target --exclude=node_modules --exclude=dist \
      --exclude='*.tsbuildinfo' /tmp/lt-base-us-003 .
Files .../Cargo.lock 和 ./Cargo.lock differ
Files .../Cargo.toml 和 ./Cargo.toml differ
Files .../crates/lt-api/Cargo.toml 和 ./crates/lt-api/Cargo.toml differ
Files .../crates/lt-api/src/bin/server.rs 和 ... differ
Files .../crates/lt-api/src/middleware.rs 和 ... differ
Files .../crates/lt-api/src/openapi.rs 和 ... differ
Only in ./crates/lt-api/src/routes: catalog.rs
Files .../crates/lt-api/src/routes/mod.rs 和 ... differ
Files .../crates/lt-api/tests/common/mod.rs 和 ... differ
Only in ./crates/lt-api/tests: m00_us_003.rs
Only in ./crates: lt-catalog
Files .../crates/lt-core/src/error.rs 和 ... differ
Files .../crates/lt-core/tests/core.rs 和 ... differ
Files .../crates/lt-identity/src/permissions.rs 和 ... differ
Files .../openapi/openapi.json 和 ... differ
Only in ./reports: M00-US-003-development.md, m03-*.log
Files .../web-admin/src/App.tsx 和 ... differ
Files .../web-admin/src/api.ts 和 ... differ
Only in ./web-admin/src/pages: CatalogPage.tsx
Files .../web-admin/src/pages/Dashboard.tsx 和 ... differ
```

- `docs/**`、`prototype/**`、`spikes/**`、`README.md`、`ENGINEERING.md`、`docker-compose.yml`、`.env*`、**既有 migration 檔** → **diff 內完全冇出現** ✅
- `Cargo.toml`／`Cargo.lock` 改動**僅**為加入新 crate：根 `Cargo.toml` `+ "crates/lt-catalog"`；`crates/lt-api/Cargo.toml` `+ lt-catalog = { path = "../lt-catalog" }` → 新增 workspace 成員所必需，最小必要 ✅
- `openapi/openapi.json` 改動係自動生成契約（`gen-openapi` 重生成 diff 為空）✅
- `lt-core` 改動**純新增**：
  ```
  + CatalogSkuConflict / CatalogBarcodeConflict（兩個新 variant）
  + "CATALOG_SKU_CONFLICT" / "CATALOG_BARCODE_CONFLICT"（兩個新字串）
  + Self::CatalogSkuConflict | Self::CatalogBarcodeConflict => 409,（新分支）
  ```
  **冇改動任何既有錯誤碼嘅 HTTP 對映**；`lt-core/tests/core.rs` 既有 4 條斷言不變 + 新增 2 條 → `6 passed` ✅（既有語意完好）
- `lt-identity/src/permissions.rs` 改動**純擴充**：M03 群組由 `product:read/write` 擴到 6 個碼，**原有 `product:read`／`product:write` 語意與位置不變** ✅；M02 回歸 `m00_us_002` **9 passed** ✅

### 5.2 可疑點 1：契約與實作漂移 → **未發現（PASS）**

用 OpenAPI dump ＋ 中央登錄清單交叉核對（我自寫解析器）：

```
PROTECTED_ROUTES entries parsed: 35
x-permission vs PROTECTED_ROUTES 唔一致: 無 —— 全部對齊
PROTECTED_ROUTES 有、OpenAPI 冇: 無
OpenAPI 有、PROTECTED_ROUTES 冇（應為公開端點）:
  GET /api/v1/setup/status, GET /health, POST /api/v1/auth/login, POST /api/v1/auth/refresh, POST /api/v1/setup
```
- 16 個 M03 operation **全部**有 `security: [{"bearerAuth": []}]` ✅（無一缺）
- 16 個 M03 operation **全部**有 `x-permission` ✅
- 16 個 M03 operation **全部**登錄喺 `crates/lt-api/src/middleware.rs:126-145` 嘅**中央** `PROTECTED_ROUTES` ✅（冇散落式前綴判斷）
- 匹配規則 `middleware.rs:148-160` 係**逐段比對 + 段數相等 + `{param}` 萬用段**，唔係前綴比對 ✅
- `x-permission` 值 ↔ `PROTECTED_ROUTES` 權限碼值：**35/35 完全對齊** ✅
- `x-permission` 用到嘅 7 個碼（`product:read/write`、`client:read/write`、`custom_field:read/write`、`identity:manage`）**全部存在於** `lt-identity/src/permissions.rs` 中央清單（19 個碼），**冇孤兒碼** ✅
- **唯一「唔一致」係 description 內容**（MEDIUM-1），唔係 security／permission 層面。

### 5.3 可疑點 2：權限碼單一真相 → **PASS**

- catalog **冇另開一份權限碼清單** ✅（見 5.1／LOW-3）
- 擴充後 M02 既有測試 `m00_us_002` **9 passed** ✅（我獨立重跑）
- M02 既有語意（`product:read`）**冇被改壞** ✅（diff 顯示只係加碼）
- `lt-core/src/error.rs` 改動係**新增**錯誤碼，**冇改動既有錯誤碼嘅 HTTP 對映** ✅（diff 逐行核對過）

### 5.4 可疑點 3：`lt-core` 被改 → **PASS**

- 改動最小必要（兩個新 variant + 兩條新 HTTP 映射 + 兩條新測試斷言）。
- 作者報「TDD 紅燈 404→綠燈」——我實測**全部 16 個新端點都真係登錄咗**（真 HTTP 全部回 200/201/403/401/404，冇一條 404「未登錄」）；`routes/mod.rs:27-48` 16 條 `routes!` 註冊齊全 ✅

### 5.5 可疑點 4：M03 唔准寫庫存 → **PASS**

```
$ grep -rniE 'quantity|on_hand|stock_balance|opening_balance|庫存' crates/lt-catalog/
（只有 migration 註解：「本 story 不建立或更新任何庫存數量／餘額；期初庫存屬 M04／M00-US-006」）
$ grep -rniE 'scope|store_id|warehouse_id|stock' crates/lt-catalog/src/ crates/lt-catalog/migrations/
  migrations/0001_catalog_init.sql:67:    store_id uuid,        ← outbox 信封欄位（契約要求）
  repository.rs:159: // M03 是組織層主數據：store_id 必為 NULL，不假裝有門店／倉庫 scope。
  repository.rs:168: ... values (..., null, ...)                ← store_id 寫入 NULL
```
→ `crates/lt-catalog` **冇任何寫入庫存數量／餘額嘅 code**；DB schema（`\d products`）亦冇 qty／stock 欄位 ✅

### 5.6 可疑點 5：前端 hash 路由 → **PASS**

- `App.tsx:151` `catalog={hash === "#/w/catalog"}` ✅
- `Dashboard.tsx:28` `if (identity || catalog)` → `:35` render `<CatalogPage onUnauthorized={onLogout} />` ✅
- `Dashboard.tsx:53` 有「商品與客戶」按鈕 → `onNavigate("/w/catalog")` ✅
- `CatalogPage.tsx:217-220` `CatalogPage` 真係 render 三個分頁（商品／客戶／Custom Fields）✅
- `#/w/setup`／`#/w/identity` **冇被破壞**：`App.tsx` 只新增一行；`Dashboard.tsx` identity 分支內容原封不動 ✅

### 5.7 可疑點 6：作者自帶 log vs 我嘅實測 → **無矛盾**

| 作者宣稱 | 我嘅實測 | 判定 |
| --- | --- | --- |
| TDD 11 passed | `m00_us_003.rs` **11 passed; 0 failed; 0 ignored** | ✅ 一致 |
| 10,000 筆後條碼查詢 38ms | 我重跑同一測試 **14／15／18ms**；真 HTTP 實測 **5.0–5.4ms** | ✅ 同量級、均遠低於 200ms，非矛盾（機器負載差異） |
| 全 workspace 全綠 | 逐 binary 5/8/9/11/3/6/3/4/4/8/8，exit 0 | ✅ **完全一致** |
| 前端三項綠 | typecheck／lint／build 全部 exit 0 | ✅ 一致 |
| Redocly valid | `validated in 25ms`、`Woohoo! Your API description is valid.` exit 0 | ✅ 一致 |
| `gen-openapi` diff 空 | 重生成至 `/tmp/openapi-r-us003.json`，`diff` exit 0、0 bytes | ✅ 一致 |
| 16 個 M03 operation 全有 security + x-permission + 中央登錄 | 我逐條解析驗證：**16/16 全有、35/35 對齊** | ✅ 一致 |
| 403 後 products／outbox 都 0 筆 | 實測計數 **10002→10002、9→9、1→1** | ✅ 一致 |

**但作者報告有兩處未提／講得唔完整**（作者 log 唔係證據，我自跑先算）：
1. 作者報告第 97 行只寫「38ms < 200ms」，**冇驗證條碼查詢係咪行 index**；實情係 **Seq Scan**（MEDIUM-1）。
2. 作者報告第 99／121 行宣稱「未驗證：無」，但**前端「全部狀態」篩選實際失效**（MEDIUM-2），未經實測發現。

### 5.8 可疑點 7：M03 係組織層資料，有冇「睇落似 scope 守衛但恆真」嘅守衛 → **無**

- `crates/lt-catalog` 內**完全冇** store／warehouse scope 判斷（grep 已列，冇 scope 相關 code）。
- 唯一涉及 scope 嘅係 outbox 嘅 `store_id` 欄位（§5 契約要求嘅欄位），實作寫入 `NULL` 並有明確註解解釋原因，**冇假扮 scope 守衛**。
- `organization_id()`（`repository.rs:128-136`）取「第一個 org」—— 係**單 org 假設**（v1 單組織實例，符合 R3），唔係「恆真守衛」；錯誤時會回 422「系統尚未初始化」，**唔係靜默通過** ✅

---

## 6. Gate 4／Gate 4.5 對照表

### Gate 4（品質審核）— `mandatory_phrase` 引用

> 依 Gate 規範，Gate 4 (reviewer) 需要：checker 回傳「沒找到更多問題」，playwright-cli E2E 全綠（含截圖），並在對話貼出 checker subagent 原文回傳。

**本 review 實際判定：未達 Gate 4 pass_criteria（因搵到更多問題）** —— 特別查清單全部做完後仍有 2 項 MEDIUM + 5 項 LOW 未修正，故 Gate 4 **fail_action 生效：不可進入反省段**。

- **playwright-cli E2E**：**豁免並明示** —— 本 US 主要交付面係 **Rust API + JSONB + DB 約束 + 事件**（純後端／CLI 類），唯一前端交付係 `web-admin` 一個 hash 路由頁面；倉庫內**冇任何 E2E 測試基建**（無 playwright 依賴／無既有 E2E 目錄），作者亦明確未跑 E2E（作者報告第 123 行）。故以 **真 HTTP 實測（自起真 server ＋ 自建 probe 資料庫）+ 前端 typecheck／lint／build** 作為等價前端驗證，並在 §1.8 貼出全部實際輸出。**若協調者要求 UI E2E 證據，請回退要求作者補 playwright 基建**。
- **實作 code ＋ 測試 code 逐條讀**：§2／§3 已逐 AC／DoD 給出「實作位置 ＋ 測試斷言係咪真斷言 ＋ 判定」。

### Gate 4.5（需求對帳）— `mandatory_phrase` 引用

> 依 Gate 規範，Gate 4.5 (需求對帳) 需要：對帳表覆蓋全部 R-ID + 獨立 subagent 對帳原文 + 交付狀態與對帳結果一致，並在對話貼出對帳表與覆蓋率。

**對帳表（覆蓋率 100%：R1–R5 ＋ AC-1…AC-4 ＋ DoD-1…DoD-5）**

| 錨點 | 原文／要求 | 對帳結果 | 判定 | 證據 |
| --- | --- | --- | --- | --- |
| **R1** | 以動態自定義欄位（Custom Fields Schema + JSONB）承載行業差異化屬性，免改核心資料表 | Schema 5 型別＋枚舉＋預設值＋必填＋`filterable`＋`showInPos`＋中文 `label` 全部落地，存 `jsonb` 欄位，核心表結構不變 | ✅ 對上 | `migrations/0001_catalog_init.sql:41-58`；`validation.rs`；AC-2 表 |
| **R2** | 提供完整商品（SKU／售價／條碼）與客戶主數據 CRUD、唯一性約束、軟刪除保護 | 商品 6 op + 客戶 5 op + Schema 5 op；DB unique index（實測繞過 application 被擋）；只有軟刪除（API 零物理刪除路徑） | ✅ 對上 | §1.8 實測；`repository.rs:420-437, 579-596` |
| **R3** | 自定義欄位具嚴格型別與必填 Schema 驗證，可經 REST API 與現代 Web 前端管理／回傳／檢索 | 5 型別全部驗證；REST 16 op；前端 `CatalogPage.tsx` 動態表單＋列表檢索 | ✅ 對上 | AC-2／AC-3 實測；§1.4 前端三項綠 |
| **R4** | Schema 定義涵蓋 entity／5 型別＋枚舉選項／預設值／必填／`filterable`／`showInPos`，並於商品／客戶表單即時動態渲染 | 全部欄位落地並有驗證；前端 `DynamicFields`（`CatalogPage.tsx:74-94`）按 `field_type` 動態渲染 input／select／checkbox | ✅ 對上 | AC-2 表；`CatalogPage.tsx:74-94` |
| **R5** | 所有商品／客戶列表與 POS Terminal 呈現自定義欄位時一律以「名稱: 值」顯示，不裸露英文 key | API `custom_field_displays[].text = "{label}: {value}"`；**前端 `CatalogPage.tsx:131` render `display.text`**；POS 子集 `pos_custom_field_displays` 同格式 | ✅ 對上（POS Terminal 畫面屬 M06，本 US 交付資料層契約） | §1.8 實測 `label: value`；`validation.rs:193-222` |
| **AC-1** | 商品含 SKU／售價／貨幣／單位／唯一條碼；條碼查詢 200ms 內；重複 SKU／條碼 409 | 全部達成（5ms）；409 + 欄位 details；DB 層 unique index（繞過 application 實測被擋） | ✅ PASS | §1.8、§2 AC-1；**附 MEDIUM-1／MEDIUM-2／LOW-1** |
| **AC-2** | Custom Fields Schema CRUD（entity／5 型別／枚舉／必填／預設值／`filterable`／`showInPos`／中文 label）；寫入驗證；JSONB；列表 `label: value`；`filterable` 可檢索；`showInPos` 供 POS | 全部達成；5 型別逐一出測試；未知 key 一致拒絕（422） | ✅ PASS | §2 AC-2 |
| **AC-3** | 缺必填／型別不符 → 422 ＋ 指出違規欄位名與原因 | 422、欄位級 `details`、零寫入；422/409 無混用 | ✅ PASS | §1.8、§2 AC-3 |
| **AC-4** | 客戶有歷史訂單關聯 → 停用／刪除採軟刪除，非物理刪除，歷史仍可追溯名稱與聯絡資料 | 軟刪除 + 預設列表隱藏 + inactive 可取回 + 聯絡資料原地保留；商品同樣處理；「歷史訂單」部分待 M05/M06 | ✅ PASS（附 LOW-5） | §1.8、§2 AC-4 |
| **DoD-1** | 商品／條碼／客戶 CRUD API ＋ 前端頁面，具分頁與關鍵字／條碼搜尋 | API 16 op ＋ 前端三分頁 ＋ 分頁元件 ＋ 關鍵字／條碼搜尋 | ✅ PASS（前端「全部狀態」失效 → MEDIUM-2） | §3 DoD-1 |
| **DoD-2** | Schema CRUD ＋ 五型別驗證引擎；前端列表與 POS 統一 `label: value` | 達成（POS 畫面屬 M06） | ✅ PASS | §3 DoD-2 |
| **DoD-3** | SKU／條碼唯一性於資料庫層 Unique Index | `create unique index` 兩條；`\d products` 實測；繞過 application 直接 INSERT 被 DB 擋 | ✅ PASS | §1.8、§3 DoD-3 |
| **DoD-4** | 軟刪除與歷史關聯保留具備自動化整合測試 | 2 個整合測試，真斷言（total／is_active／deactivated_at／join 追溯） | ✅ PASS（附 LOW-5） | §3 DoD-4 |
| **DoD-5** | 所有主數據異動發布標準內部領域事件 | 同交易寫 outbox（實證失敗建立零事件）；`event_type` 對齊 §4.1／§5；`schema_version="1.0"`；測試真斷言 | ✅ PASS | §3 DoD-5 |

**覆蓋率：14/14 = 100%**（R1–R5 ＋ AC-1…AC-4 ＋ DoD-1…DoD-5 全部有獨立判定同證據）。
**交付狀態一致性**：AC／DoD 全部 PASS，但仍有 2 項 MEDIUM 未修正 → **交付狀態＝「功能達標，但有 2 項 MEDIUM 待修」**，與本報告結論一致（唔係「全綠可交付」）。

---

## 7. 限制與未做事項（誠實聲明）

1. **冇跑 playwright-cli E2E** —— 理由如 §6（倉庫無 E2E 基建、前端僅一頁）；已用真 HTTP 實測 + typecheck/lint/build 作等價證據。**若協調者要求 UI 截圖／E2E，需回退作者補建基建。**
2. **perf 斷言嘅 CI flaky 風險**：我重跑 3 次得 14/15/18ms（作者 38ms），200ms 預算有 ~10–14 倍餘裕 → **flaky 風險低**，但**測試並未斷言 query plan**（只斷言 unique index 存在），所以一個「改壞成 seq scan 但仲係夠快」嘅迴歸會**靜默通過** —— 呢個正正係 MEDIUM-1 漏網嘅原因。
3. **單 org 假設未壓測**：全部實測喺單 org 實例（v1 設計如此），多 org 情境下嘅 org 隔離行為**未驗證**（LOW-1）。
4. **AC-4「歷史訂單」部分未能真實驗證**：repo 內無訂單表（LOW-5）。
5. **Cargo.lock 有 diff**（新增 crate 連帶鎖檔更新）—— 屬新增 crate 嘅必然結果，非手改。
6. **我自己嘅 probe 環境已清理**：真 server 進程已停（8099 已釋放）、probe 資料庫 `lemon_probe_us003` 已 `drop database`。`lemon` 庫內 27 個 `lt_test_*` 遺留 schema **唔係今次造成**（實測：跑完 `m00_us_003` / `server_startup` / `api` 後 schema 計數 delta = **0**；且 27 個之中 14 個含 catalog 表 → 來自更早嘅中斷執行，唔係本 US 測試洩漏）。
7. **本人係 reviewer、冇參與實作** —— 符合 Gate 4 獨立性要求；冇改任何 code／migration／docs／前端／openapi（唯一寫入：`reports/M00-US-003-review.md`）。
8. **一次一個問題（V01）** —— §4 一次列出全部問題，但每項都附可執行修正方案（V02：MEDIUM-1 修 A 為最推薦）。

---

## 8. 建議修正次序（作者回修時按此序）

| # | 級別 | 位置 | 動作 |
| --- | --- | --- | --- |
| 1 | **MEDIUM-1** | `crates/lt-catalog/src/repository.rs:196`（+ `routes/catalog.rs:149` description） | **最推薦**：條碼查詢加 `organization_id` 條件 → index scan 生效、契約變真、順帶關 LOW-1；並喺 `m00_us_003.rs` 加 EXPLAIN 斷言鎖住 query plan |
| 2 | **MEDIUM-2** | `web-admin/src/api.ts:267`、`:400` | `if (params.status) query.set("status", params.status);`（唔好濾走 `"all"`） |
| 3 | LOW-1 | `repository.rs:184, 196, 301, 441, 460` | 隨 #1 一併帶 `organization_id` |
| 4 | LOW-3 | `crates/lt-api/tests/m00_us_003.rs` | 加一條斷言：route 權限碼集合 ⊆ `lt_identity::permissions::catalog()` |
| 5 | LOW-4 | `repository.rs:668, 688, 700` + `m00_us_003.rs:699-711` | 改成 `custom_field.created/updated/disabled` |
| 6 | LOW-5 | backlog／交付摘要 | 標明「歷史訂單追溯」真實驗證待 M05/M06 |
| 7 | LOW-2 | 跨 Module | 統一 `Path` rejection → ErrorEnvelope（M02 端點更差，應另開 TECH 項） |
