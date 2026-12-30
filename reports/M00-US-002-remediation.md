# M00-US-002 Review 修正報告（F-1～F-6）

## 總結

已按 `reports/M00-US-002-review.md` §5 修正全部指定項目。最終 `cargo test --workspace` 全綠，M02 測試由 6 增至 **9 passed / 0 failed / 0 ignored**；M01 `api.rs` 5 passed、`m00_us_001.rs` 8 passed，原有測試語意沒有改寫。

## 逐項修正與證據

### F-1：真正保護 `/api/v1/meta`，受保護路由單一真相

- `crates/lt-api/src/middleware.rs` 新增中央 `PROTECTED_ROUTES`，逐項登錄 method、path template、權限碼：`/api/v1/auth/me`、`/api/v1/meta` 及全部 17 個 identity operation。
- 中介層只查中央登錄或明確 `RequiredPermission` extension；已移除 `starts_with("/api/v1/identity/")` 前綴判斷。
- `crates/lt-api/src/routes/meta.rs` 加 `security(("bearerAuth" = []))`，描述明示需要 Bearer。
- 新探針 `m02_f1_meta_requires_bearer`：無 Bearer **401**；有效 Bearer **200**，body name = `open-lemontree`。
- `m02_openapi_marks_identity_permissions_and_refresh` 新增 meta security 斷言；生成檔有 `bearerAuth`。
- M01 `api.rs` **5 passed**、`m00_us_001.rs` **8 passed**，不需要修改原測試；它們只檢查 meta path 存在，沒有斷言 meta 公開。

### F-2：產品碼 Scope helper、list 過濾、無標頭越界仍 403

- `crates/lt-identity/src/auth.rs` 新增可重用 helper：
  - `allowed_store_ids()`／`allowed_warehouse_ids()`：`None` 代表 Super Admin 全部，`Some` 為查詢白名單。
  - `ensure_store_in_scope()`／`ensure_warehouse_in_scope()`：目標越界回 `IdentityError::Forbidden`。
- `crates/lt-identity/src/repository.rs`：
  - stores／warehouses list SQL 以 caller 白名單過濾。
  - employees list 只回與 caller 門店或倉庫 Scope 有交集的員工。
  - 新增 `ensure_employee_in_scope()`，以目標員工在 DB 的實際 Scope 指派判斷。
- `crates/lt-api/src/routes/identity.rs` 在 repository 寫入前，按 path ID、body ID 或 DB 目標員工檢查 Scope；包含 store／warehouse 的 create、update、delete，以及 employee 的新 Scope 與目標員工，無需 client 標頭。
- 新探針 `m02_f2_identity_scope_enforced_without_client_headers`：
  - stores／warehouses／employees 三個列表都**只有 1 個授權項**，明確不含 store2／warehouse2／employee B。
  - 對越界 store 做 PUT、越界 warehouse 做 DELETE、越界 employee 做 DELETE，全部**不帶 scope 標頭**且都回 **403**。
  - 三项目標的 `is_active` 結果仍為 `(true, true, true)`，證明零資料變更。

### F-3：重複 `ensure_baseline` 不再製造 UPDATE

- `ensure_baseline` 先查 Super Admin role 是否存在，缺失才 INSERT；只有異常舊資料 `is_system=false` 才修正。
- `employee_roles` 改用 `ON CONFLICT DO NOTHING`，不再每請求 `DO UPDATE`。
- 門店預設倉庫只在 `default_pos_warehouse_id IS NULL` 時補值；收斂後 UPDATE 影響 0 row。
- 加 advisory transaction lock 避免並發 baseline 初始化競態。
- 新探針 `m02_f3_repeated_denied_requests_have_zero_baseline_writes`：第二次相同 403 請求前後，`roles`／`employee_roles`／`stores` 的 `(table, count, xmax)` 整份 snapshot **完全相同**；row count 分別維持 2／2／1。
- 註：PostgreSQL foreign-key `KEY SHARE` 可令歷史 `xmax` 非零，因此探針按任務允許的「row 數不變」及完整 snapshot 不變判準，不錯誤要求所有歷史 `xmax=0`。

### F-4：AC-5 篩選加明確反向斷言

`m02_ac5_master_crud_filters_and_immediate_role_changes` 現對四個列表逐一驗證：

- 已知 keyword 命中：`total == 1`、items 長度 1、ID 精確等於預期角色／門店／倉庫／員工。
- `q=絕不存在`：四個列表全部 `total == 0` 且 items 空，不可能混入非命中項。
- `page=99&page_size=1`：page 回 99、items 空。

### F-5：恢復登入欄位級 `details`

- `crates/lt-api/src/routes/auth.rs` 恢復 M01 的 `登入請求驗證失敗` 與逐項 `ErrorDetail`。
- `m02_ac1_login_and_session_validation` 新增空 email／password 請求：HTTP **422**，`details[].field` 精確為 `["email", "password"]`。

### F-6：`#/w/identity` 與 `#/w/setup` Hash Route

- `web-admin/src/App.tsx` 監聽 `hashchange` 並把 hash 傳入 Dashboard；導航透過 `window.location.hash`，瀏覽器上一頁／下一頁可用。
- `#/w/identity` 顯示 IdentityPage；`#/w/setup` 顯示初始化精靈（未初始化）或 M01 健康總覽（已登入）。
- 空 hash 保留原 bootstrap fallback：未初始化 → setup、未登入 → login、已登入 → 總覽。
- Dashboard 的內部分頁 state 已移除，按鈕改成 hash 導航，避免 URL 與畫面兩份真相。
- `npm run typecheck`：0 error；`npm run lint`：0 warning；`npm run build`：22 modules，`index-BT-tszn1.js 257.36 kB (gzip 77.33 kB)`，built in 94ms。

## 最終驗證輸出

- `cargo fmt --all --check`：0 輸出，通過。
- `cargo clippy --workspace --all-targets -- -D warnings`：`Finished dev ... in 5.43s`，0 error／0 warning。
- `TEST_DATABASE_URL=... cargo test --workspace`：全部 0 failed、0 ignored。

| Binary | 通過數 |
| --- | --- |
| lt-api lib / gen-openapi / lt-server | 0 / 0 / 0（無單元測試） |
| tests/api.rs | 5 passed |
| tests/m00_us_001.rs | 8 passed |
| tests/m00_us_002.rs | **9 passed** |
| tests/server_startup.rs | 3 passed |
| lt-core lib / tests/core.rs | 0 / 6 passed |
| lt-enterprise lib / tests/enterprise.rs | 0 / 3 passed |
| lt-events lib / tests/events.rs | 0 / 4 passed |
| lt-foundation lib / auth / config / setup | 0 / 4 / 8 / 8 passed |
| lt-identity lib | 0（由真 DB API 整合測試覆蓋） |
| 六個 crate doc-tests | 各 0 passed |

- `cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json`：成功更新。
- Redocly：`openapi/openapi.json: validated in 21ms`；`Woohoo! Your API description is valid.`
- 再生成 `/tmp/openapi-us002-fix.json` 並 `diff`：`OPENAPI_IDENTICAL`。

## TDD 紅綠證據

- 先寫修正測試後跑 `cargo test -p lt-api --test m00_us_002`：9 個測試中 **5 failed**，分別為 meta 無 Bearer 回 200、meta OpenAPI 無 security、登入 details 空、scope list 混入第二門店、baseline 探針失敗。
- 實作後同一指令：**9 passed / 0 failed**，finished in 2.15s（最終全量輸出）。

## Out of scope／未驗證項

- F-7 Playwright E2E：依 coordinator 指示，本 US 不要求；本輪只做 typecheck／lint／build，沒有聲稱跑過瀏覽器 E2E。
- F-8 M01 既有測試 schema 洩漏：依指示不處理；沒有改 M01 migration 或既有測試語意。
- 沒有跑 Docker Compose（worktree 無 `.env` 且派工禁止）；全部 DB 測試使用指定 127.0.0.1:5433 真 PostgreSQL。
- 沒有修改 `docs/**`、`prototype/**`、`spikes/**` 或其他禁區；沒有執行 `git add/commit/push/stash`。
