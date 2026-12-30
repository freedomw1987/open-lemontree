# M00-US-003 Review 修正報告

日期：2026-12-28  
對應 review：`reports/M00-US-003-review.md`

## 結論

MEDIUM-1、MEDIUM-2、LOW-1、LOW-3、LOW-4 已全部修正。LOW-2 按 coordinator 判定保留為跨 Module 技術債；LOW-5 的真實訂單外鍵驗證需待 M05／M06。

## TDD 紅綠證據

- 先新增 EXPLAIN、status=all、中央權限子集及事件命名探針。
- 紅燈：`cargo test -p lt-api --test m00_us_003 --no-run`
  - `E0425: cannot find value PRODUCT_BY_BARCODE_SQL in module lt_catalog::repository`。
- 綠燈：`cargo test -p lt-api --test m00_us_003 -- --nocapture`
  - **12 passed; 0 failed; 0 ignored**。

## MEDIUM-1：條碼查詢 organization 條件與真實 query plan

### 修改

- `crates/lt-catalog/src/repository.rs`
  - 新增公開常數 `PRODUCT_BY_BARCODE_SQL`，產品查詢與測試共用同一 SQL 真相。
  - 實際 SQL 為 `where organization_id = $1 and barcode = $2`。
  - `product_by_barcode` 先取目前單組織 ID，再綁定 organization_id＋barcode。
- `crates/lt-api/src/routes/catalog.rs`
  - OpenAPI description 改為「以 organization_id + barcode 精準匹配 products_organization_barcode_key 複合 unique index」，與實作一致。
- `crates/lt-api/tests/m00_us_003.rs`
  - 對 `PRODUCT_BY_BARCODE_SQL` 直接執行真 PostgreSQL `EXPLAIN (ANALYZE, COSTS OFF)`。
  - 斷言計劃含 `Index Scan using products_organization_barcode_key`，且不含 `Seq Scan`。
  - API 回應斷言 `organization_id` 與目前組織一致。

### 最終全 workspace 實測輸出

```text
M03_AC1_BARCODE_PLAN=Index Scan using products_organization_barcode_key on products
(actual time=0.009..0.009 rows=1 loops=1)
Index Cond: ((organization_id = '27caa98e-55c1-486d-b01f-989e2e9f5bd5'::uuid)
             AND (barcode = '4890000009999'::text))
Planning Time: 0.109 ms
Execution Time: 0.016 ms
M03_AC1_BARCODE_LOOKUP_MS=23
```

結果：**Index Scan，不是 Seq Scan**；10,000 筆後 HTTP 條碼查詢 **23ms < 200ms**。

## LOW-1：其他 catalog 查詢補 organization_id

`repository.rs` 以下路徑全部加入目前單組織條件：

- `definitions_for`
- `get_product`／`list_products`／`update_product`／`deactivate_product`
- `get_client`／`list_clients`／`update_client`／`deactivate_client`
- `get_custom_field`／`list_custom_fields`／`update_custom_field`／`disable_custom_field`

目前組織與既有 `organization_id()` helper 使用同一規則：`organizations order by created_at limit 1`，符合 v1 單組織部署。

## MEDIUM-2：前端「全部狀態」真正送出

### 修改

- `web-admin/src/api.ts`
  - `listPath` 與 `catalogListPath` 均由過濾 `status !== "all"` 改為：有 status 就 `query.set("status", params.status)`。
  - `catalogListPath` export 供直接 URL 契約測試。
- 新增 `web-admin/src/api.test.ts` 與 `npm test` script；`tsconfig.json` 開啟 `allowImportingTsExtensions`（既有 `noEmit` 不變）。

### 直接測試輸出

```text
M03 catalog list URL sends status=all for products, clients and schemas ... ok
M03 catalog list URL keeps active-by-default when status is omitted ... ok
# tests 2
# pass 2
# fail 0
```

後端整合測試亦證明：

- 商品停用後：未指定 status → `total=0`；`status=all` → `total=1`。
- 客戶停用後：未指定 status → `total=0`；`status=inactive` → `total=1`；`status=all` → `total=1`。

因此「全部狀態」不再靜默漏掉已停用資料，而未指定 status 的 active-only 預設語意保持不變。

## LOW-3：路由權限碼 ⊆ 中央 M03 集合

新增測試：

`m03_dod_catalog_route_permissions_are_central_m03_subset`

- 從 `lt_identity::permissions::catalog()` 取 M03 群組。
- 從中央 `PROTECTED_ROUTES` 取全部 16 個 catalog routes。
- 每個 route 的 permission 必須存在於中央 M03 permission set。
- 結果：**16/16 通過**。

## LOW-4：Custom Field 事件按動作命名

`repository.rs` 改為：

- `custom_field.created`
- `custom_field.updated`
- `custom_field.disabled`

`m03_dod_custom_field_schema_crud_indexes_and_outbox_events` 逐一斷言三個 event_type 的順序、`schema_version=1.0` 及 payload action；結果通過。

## 最終回歸證據

### Rust

- `cargo fmt --all --check`：exit 0。
- `cargo clippy --workspace --all-targets -- -D warnings`：0 error／0 warning。
- `cargo test --workspace -- --nocapture`：全部 0 failed／0 ignored。

| Binary | 結果 |
| --- | --- |
| api | 5 passed |
| M01 | 8 passed |
| M02 baseline／修改後 | 9 passed → 9 passed |
| M03 | 12 passed |
| server startup | 3 passed |
| core | 6 passed |
| enterprise | 3 passed |
| events | 4 passed |
| foundation auth/config/setup | 4／8／8 passed |

Log：`reports/m03-remediation-workspace-test.log`、`reports/m03-remediation-rust-check.log`。

### 前端

- `npm test`：2 pass／0 fail。
- `npm run typecheck`：0 error。
- `npm run lint`：0 error／0 warning。
- `npm run build`：23 modules transformed，built in 80ms。

Log：`reports/m03-remediation-frontend.log`。

### OpenAPI

- `gen-openapi`：成功更新 `openapi/openapi.json`。
- Redocly：`validated in 29ms`、`Woohoo! Your API description is valid.`。
- `/tmp/m03-remediation-openapi.json` 與 repo 檔 `diff -u`：無輸出，exit 0。

Log：`reports/m03-remediation-openapi.log`。

## Out of scope／限制聲明

- **LOW-2**：壞 UUID 的 Path rejection 未統一為 ErrorEnvelope，屬 M02／M03 等跨 Module 共用問題；本 US 按 coordinator 判定不處理，應由獨立交叉 Module 項統一修正。
- **LOW-5**：AC-4 目前以測試合成 `historical_sales_orders` fixture 驗證軟刪除與追溯機制；repo 尚未有 M05／M06 真實訂單表。真實外鍵與歷史訂單追溯必須在 M05／M06 落地後重新驗證，本報告不宣稱該部分已有真實訂單證據。
- 本輪沒有修改 `docs/**`、既有 migration、prototype、spikes、README、ENGINEERING、docker-compose、`.env*` 或主工作區。
