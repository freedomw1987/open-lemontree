# M00-US-006 Review 修復報告（MEDIUM-1/2＋LOW-1/2/3/4/6/7）

## 總結

八個指定項目全部完成；AC-3 的 CSV 空值往返阻擋項已消除。最後一次**真全量** `cargo test --workspace`：**145 passed／0 failed／0 ignored**，前端 typecheck／oxlint／12 tests／build 全綠，OpenAPI Redocly 與重新生成 diff 全綠。

## 逐項修復與實測

### MEDIUM-1／MEDIUM-2 — CSV 空儲存格雙向語意

- 修改 `crates/lt-api/src/routes/import_export.rs::custom_values`：找到已註冊 Custom Field 後，若 `raw.is_empty()` 就 `continue`，**不插入 key**。
- number／boolean 不再嘗試解析空字串；enum 不再把空字串當非法選項；string 不再憑空寫 `""`。
- required Schema 仍由 `normalize_custom_fields` 把缺值視為必填錯，沒有繞過必填規則。
- 匯出本來就以空儲存格表示未填值，因此現在與匯入／JSON `{}` 的「未提供」語意一致，無需哨兵值或改變 CSV 格式。

新測試（先紅後綠）：

```
m06_review_medium_1_2_csv_round_trip_preserves_missing_custom_fields
```

覆蓋四種 optional 欄位：string／number／enum／boolean；A 商品全部填值、B 商品全部未填。先以 JSON 建立來源資料，再 **CSV export → 另一全新組織原樣 commit**，最後逐 SKU 比較完整 `custom_fields` JSON，而非只比行數。

紅（修前）：

```
HTTP 422；errors = custom_fields.active_flag「只允許 true 或 false」＋custom_fields.weight「必須是合法數值」
importable_rows=1／total_rows=2，atomic 整批零寫入
MEDIUM_RED_EXIT=101
```

綠（修後）：

```
HTTP 200；imported_rows=2
FULL 往返 custom_fields 完全相同
EMPTY 往返 custom_fields 完全相同且等於 {}
test result: ok. 1 passed; 0 failed; 0 ignored
MEDIUM_GREEN_EXIT=0
```

### LOW-1 — 10 MiB body limit 只屬匯入路由

- 移除 `app.rs` 全域 `DefaultBodyLimit`。
- 在 `routes/mod.rs` 對四個 import-export `MethodRouter` 分別 `.layer(DefaultBodyLimit::max(MAX_IMPORT_BYTES))`；沒有再對整個 `OpenApiRouter` 使用 `route_layer`，避免影響其他路由。
- `m06_review_low_1_2_body_limit_is_route_local_and_auth_precedes_body_guards` 對 `/api/v1/auth/login` 送 3 MiB 合法 JSON：撞原本 2 MiB 限制，回 **422 VALIDATION_ERROR／length limit**，證明沒有放寬到 10 MiB；既有匯入測試仍證明 10 MiB＋1 → 413。

### LOW-2 — 認證先於 body 檢查

- 調整 layer 次序為 `request_id → rbac_scope → import_body_size_guard → route`。
- 同一測試以**無 token＋application/xml**打 Dry-Run：由修前 **400** 變成修後 **401 application/json**，不再由 body guard 先洩漏格式規則。

測試輸出：`LOW12_GREEN_EXIT=0`，1 passed。

### LOW-3 — OpenAPI 可達回應補齊

- Dry-Run 補 `422 application/json`。
- Template 補 `500 application/json`＋`503 application/json`。
- `m06_openapi_import_export_contract_is_reachable_and_bounded` 由修前「dry-run 缺 422」變成 `OPENAPI_GREEN_EXIT=0`。
- 最終 Redocly：`openapi/openapi.json: validated in 47ms … valid`，`REDOCLY_EXIT=0`；再生成 `/tmp/M00-US-006-review-openapi.json` 做 diff，`DIFF_EXIT=0`。

### LOW-4 — 清理不可達的專屬 conflict mapping

選擇**清理死碼**：`database()` 的 23505 不再映射 CRUD 專用的 `CATALOG_SKU_CONFLICT`／`CATALOG_BARCODE_CONFLICT`，匯入唯一鍵競態一律回通用 `CONFLICT`＋「唯一鍵衝突，整批已回滾」。既有 atomic 回滾測試與全量回歸保持全綠。

### LOW-6 — 期初範本前置條件明確化

保留示例 `SKU-001`／`WH01`，並在 template OpenAPI description 明確標示：**前置要求係兩者已存在，其他環境要換成自己的 SKU／倉庫編號**。既有六範本測試實際先建立 SKU-001 與 WH01，再把下載的期初範本原樣 Dry-Run，1 行 0 錯；OpenAPI 測試新增斷言 description 同時包含 `SKU-001`、`WH01`、`前置`。

### LOW-7 — runtime EXECUTE grant＋真 least-privilege 寫入

- 新增 `crates/lt-inventory/migrations/0004_runtime_function_grants_completion.sql`；**沒有修改 0001／0002／0003**。
- 三個 M04 definer 函式再次 `REVOKE ... FROM PUBLIC`，若 `lt_app` 不存在則以 NOLOGIN／NOINHERIT 建立（後續權威 provisioning 可安全改 LOGIN），再無條件 `GRANT EXECUTE ... TO lt_app`。
- `lt-inventory/src/lib.rs` 加 migration version 4，保留版本 1–3 的升級路徑。
- 新測試：`m06_review_low_7_lt_app_execute_grants_and_least_privilege_inventory_write`（新 binary `m00_us_006_review_fixes.rs`）。
  - 三個函式逐一以 `has_function_privilege('lt_app', …, 'execute') = true` 斷言；PUBLIC 全部 false。
  - 建立臨時 **LOGIN／NOSUPERUSER／NOCREATEDB／NOCREATEROLE／NOINHERIT** 角色，真 TCP 連線，只授 schema DML＋三個函式 EXECUTE。
  - 以該角色呼叫正式 `lt_inventory::repository::receipt` → 3.0000@12.5000，balance=3.0000、total_cost=37.5000。
  - 測試後 drop 臨時角色，並有 `TestRoleGuard` 防 panic 殘留。

實際輸出：

```
M06_LOW7 lt_app_execute=3/3 public_execute=0/3
least_priv_user=lt_m06_least_… receipt=3.0000 balance=3.0000 total_cost=37.5000
LOW7_GREEN_EXIT=0
```

## 全量驗證（最後一次實跑）

```
TEST_DATABASE_URL=... cargo test --workspace
WORKSPACE_EXIT=0
```

| Binary | 結果 |
|---|---:|
| M00-US-006 | 18 passed |
| M00-US-006 review fixes | 1 passed |
| lt-catalog csv_io | 3 passed |
| M04 | 18 passed |
| M05 14＋2＋10＋1 | 全綠 |
| api／error_envelope | 5＋3 |
| M01／M02／M03 | 8＋9＋12 |
| server／core／enterprise／events | 3＋6＋3＋4 |
| foundation auth/config/setup | 4＋8＋8 |
| inventory unit／accounting domain | 2＋3 |
| **合計** | **145 passed／0 failed／0 ignored** |

```
cargo fmt --all --check → FMT_EXIT=0
cargo clippy --workspace --all-targets -- -D warnings → CLIPPY_EXIT=0
cd web-admin && npm run typecheck && npm run lint && npm test && npm run build
→ 12 pass／0 fail；29 modules transformed；FRONTEND_EXIT=0
```

證據檔：`review-fixes-red.txt`、`review-fixes-green.txt`、`review-fixes-low127.txt`、`review-scoped.txt`、`review-workspace.txt`、`review-fmt.txt`、`review-clippy.txt`、`review-frontend.txt`、`review-openapi.txt`。

## 本輪修改檔案

- `crates/lt-api/src/app.rs`
- `crates/lt-api/src/routes/mod.rs`
- `crates/lt-api/src/routes/import_export.rs`
- `crates/lt-api/tests/m00_us_006.rs`
- `crates/lt-api/tests/m00_us_006_review_fixes.rs`（新）
- `crates/lt-inventory/src/lib.rs`
- `crates/lt-inventory/migrations/0004_runtime_function_grants_completion.sql`（新）
- `openapi/openapi.json`
- `reports/M00-US-006-review-fixes.md` 與上述實跑證據

## 限制

LOW-5（瀏覽器 DOM/E2E）按 coordinator 指示 waive，未重做；`docs/**` 完全未改。除此之外，本輪指定修復項沒有未驗證項。
