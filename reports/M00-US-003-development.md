# M00-US-003 開發交付報告（M03-catalog）

日期：2026-12-28  
Worktree：`/Users/apple/orca/workspaces/open-lemontree/us-003-catalog`

## 完成範圍

- 新增 `lt-catalog` domain crate 與獨立 migration：`products`、`clients`、`custom_field_definitions`、`outbox_events`。
- 商品／客戶完整 CRUD、分頁、關鍵字／條碼搜尋、軟刪除與停用查詢。
- SKU、barcode 資料庫 unique index；JSONB GIN index；`number`／`date` filterable Schema 自動建立 btree 運算式索引。
- 五型別 Custom Fields Schema CRUD、預設值、必填、`filterable`、`showInPos`、中文 `label`、欄位級 422 details。
- 商品／客戶回應提供 `custom_field_displays` 及 `pos_custom_field_displays`，統一 `label: value`；web-admin 列表顯示中文名稱並預覽 POS 同步內容。
- 主數據與 Schema 異動在同一 PostgreSQL transaction 寫標準 `EventEnvelope`（`schema_version=1.0`）到 `outbox_events`。
- 新增 `#/w/catalog` 商品／客戶／Custom Fields 三分頁，保留 `#/w/setup`、`#/w/identity`。
- M03 為組織層資料，不適用 store／warehouse scope；事件 `store_id=null`，沒有恆真 scope 守衛。
- 沒有建立或直接寫入任何庫存數量／餘額。

## Gate 1：TDD 先紅後綠

依 Gate 規範，Gate 1 (TDD) 需要：測試先紅後綠，並在對話貼出「測試執行指令 + 失敗輸出 + 通過輸出」。

- 紅燈指令：`cargo test -p lt-api --test m00_us_003 m03_ac1_create_product_barcode_lookup_and_unique_conflicts -- --exact --nocapture`
- 紅燈實際結果：`create product` 回 `404 NOT_FOUND`，預期 `201`；`0 passed; 1 failed`。
- 綠燈指令：`cargo test -p lt-api --test m00_us_003 -- --nocapture`
- 最終綠燈：`11 passed; 0 failed; 0 ignored`。
- 沒有 `#[ignore]`、假斷言、靜默略過 DB 或以 lint allow 掩蓋警告。

## Gate 2：fmt／lint／syntax

依 Gate 規範，Gate 2 (lint / syntax) 需要：對應語言的 linter 0 error / 0 warning，並在對話貼出 linter 完整 output。

- 初跑 clippy 發現 `Option::is_none_or` 需要 Rust 1.82，超過專案 MSRV 1.80；已改用相容 `match`，沒有新增 allow。
- 最終 `cargo fmt --all`：成功。
- 最終 `cargo fmt --all --check`：成功，無 diff。
- 最終 `cargo clippy --workspace --all-targets -- -D warnings`：`Finished dev profile`，0 error／0 warning。
- 前端 `npm run typecheck`：0 error。
- 前端 `npm run lint`（oxlint）：0 error／0 warning。
- 完整輸出：`reports/m03-final-rust-check.log`、`reports/m03-frontend-check.log`。

## Gate 3：baseline、修改後與 Diff

依 Gate 規範，Gate 3 (regression) 需要：探針埋好 + 改動範圍內測試套件跑過，並在對話貼出「修改前 baseline + 修改後 output + Diff 對比」。

- 修改前 M02 baseline：`cargo test -p lt-api --test m00_us_002` → **9 passed / 0 failed / 0 ignored**。
- 修改後 M02：**9 passed / 0 failed / 0 ignored**。
- Diff：既有 M02 通過數不變；新增 M03 **11 passed**；core **6 passed**；沒有既有行為回歸。
- 全 workspace 第一次發現 M01 OpenAPI contract 要求每個 operation 有 description；補上後，最終全 workspace 全綠。

最終 `TEST_DATABASE_URL=... cargo test --workspace -- --nocapture`：

| Test binary | 結果 |
| --- | --- |
| `lt-api tests/api.rs` | 5 passed |
| `lt-api tests/m00_us_001.rs` | 8 passed |
| `lt-api tests/m00_us_002.rs` | 9 passed |
| `lt-api tests/m00_us_003.rs` | 11 passed |
| `lt-api tests/server_startup.rs` | 3 passed |
| `lt-core tests/core.rs` | 6 passed |
| `lt-enterprise tests/enterprise.rs` | 3 passed |
| `lt-events tests/events.rs` | 4 passed |
| `lt-foundation tests/auth.rs` | 4 passed |
| `lt-foundation tests/config.rs` | 8 passed |
| `lt-foundation tests/setup.rs` | 8 passed |
| crate unit／doc tests | 全部 0 failed（無單元測試者為 0 passed） |

完整輸出：`reports/m03-workspace-test.log`。

## 前端驗證

指定完整指令 `cd web-admin && npm ci && npm run typecheck && npm run lint && npm run build`：

```text
added 45 packages, and audited 52 packages
found 0 vulnerabilities
> tsc --noEmit
> oxlint
vite v8.4.6 building client environment for production...
✓ 23 modules transformed.
dist/index.html                   0.42 kB │ gzip:  0.31 kB
dist/assets/index-DpGDF_hF.css   16.41 kB │ gzip:  4.14 kB
dist/assets/index-BYfBYRhb.js   285.36 kB │ gzip: 81.30 kB
✓ built in 67ms
```

## OpenAPI 驗證

- `cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json`：`wrote openapi/openapi.json`。
- `npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json`：`validated in 30ms`、`Woohoo! Your API description is valid.`。
- 16 個 M03 operations 全部實查：`security=bearerAuth`、`x-permission` 與中央路由一致、description 存在。
- 再生成至 `/tmp/m03-openapi-repro.json` 後 `diff -u openapi/openapi.json /tmp/m03-openapi-repro.json`：無輸出、exit 0，可重現。
- 完整輸出：`reports/m03-openapi-check.log`。

## AC 對照

| AC | 測試／實作證據 | 實測結果 |
| --- | --- | --- |
| AC-1 建立商品、SKU、定價與條碼查詢 | `crates/lt-api/tests/m00_us_003.rs::m03_ac1_create_product_barcode_lookup_and_unique_conflicts`；`m03_ac1_barcode_lookup_is_under_200ms_with_10000_products`；`m03_dod_database_unique_indexes_reject_concurrent_duplicates` | 建立／讀取／更新成功；重複 SKU→409 `CATALOG_SKU_CONFLICT`，重複 barcode→409 `CATALOG_BARCODE_CONFLICT`，均有欄位 details；10,000 筆後 barcode API **38ms < 200ms**；DB unique index 擋併發重複 |
| AC-2 動態自定義欄位 | `m03_ac2_dynamic_fields_labels_pos_display_and_exact_filtering`；`m03_dod_custom_field_schema_crud_indexes_and_outbox_events`；`web-admin/src/pages/CatalogPage.tsx` | 動態表單、JSONB、預設值、建立及更新、`label: value`、POS 子集、filterable 精準集合與反向斷言全通過 |
| AC-3 非法值 422 | `m03_ac3_missing_required_field_returns_422_with_named_detail`；`m03_ac3_rejects_wrong_number_boolean_date_enum_and_unknown_keys` | 缺必填、string→number、非法 boolean/date/enum、未知 key 均 422；details 包含 `custom_fields.<key>` 與原因；五型別有效值可保存 |
| AC-4 客戶軟刪除與歷史追溯 | `m03_ac4_client_soft_delete_preserves_historical_order_trace` | 預設列表隱藏、inactive 可取回；DB row 未物理刪除；歷史訂單 join 仍可追溯名稱／電話；created／updated／deactivated 事件齊全 |

## DoD 對照

| DoD | 證據 |
| --- | --- |
| CRUD API＋前端＋分頁＋搜尋 | `crates/lt-api/src/routes/catalog.rs`、`crates/lt-catalog/src/repository.rs`、`web-admin/src/pages/CatalogPage.tsx`；AC-1／AC-4 測試涵蓋 GET／POST／PUT／DELETE、q／barcode／page_size |
| Schema CRUD＋五型別引擎＋`label: value` | `m03_dod_custom_field_schema_crud_indexes_and_outbox_events`、AC-2／AC-3；前端 `DynamicFields` |
| DB unique index 防併發 | `products_organization_sku_key`、`products_organization_barcode_key`；`m03_dod_database_unique_indexes_reject_concurrent_duplicates` 斷明 23505 |
| 軟刪除與歷史關聯自動化測試 | AC-4 及 `m03_dod_product_soft_delete_list_filter_and_event` |
| 所有主數據異動發布標準事件 | `product.created/updated/deactivated`、`client.created/updated/deactivated`、`custom_field.defined`；同事務 `append_event`；測試斷言 type、schema_version、payload id/name/action |

## 權限與相容性

- `crates/lt-identity/src/permissions.rs` 的既有 M03 群組擴充：`client:read/write`、`custom_field:read/write`；原有 `product:read/write` 保留。
- 既有 permissions.rs 沒有斷言完整清單的單元測試，因此無需修改既有角色矩陣測試；M02 9 條全綠。
- 16 個 M03 method＋path template 全部登錄中央 `PROTECTED_ROUTES`，沒有散落前綴判斷。
- 無 `product:write` 的角色建立商品 → 403，products／outbox_events 都 0 筆。

## 完成／未完成／未驗證

- 已完成：本 story 指定的後端、DB、事件、OpenAPI、web-admin、自動化整合測試及所有指定驗證。
- 未完成：無。
- 未驗證：無；前端 E2E 依任務明確不要求，未額外執行。
