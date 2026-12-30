# M00-US-002 worker 驗證報告

## 實作摘要

- 新增 `crates/lt-identity`：Argon2id 本機認證、AuthProvider Trait／OIDC Stub、Access／Refresh Token 輪換、即時 RBAC 權限、門店／倉庫 Scope、四大主檔 repository 與獨立 migration。
- `lt-api` 新增統一 `rbac_scope` 中介層、員工／角色／門店／倉庫 CRUD、權限碼 metadata、refresh endpoint；所有 identity 受保護 operation 在 OpenAPI 標註 Bearer 與 `x-permission: identity:manage`。
- `web-admin` 新增四大 CRUD 分頁、關鍵字／狀態篩選、頁碼與每頁筆數、六組權限矩陣、POS 預設倉庫、按倉負庫存、員工 Scope 勾選；保存 Refresh Token 並在 401 時 single-flight 自動刷新。
- 門店與倉庫使用共享 PostgreSQL 主檔，更新後 POS／倉存／採購查詢同一資料表即可即時見到變更；本 story 未建立這些下游業務表。

## Gate 1：TDD 紅 → 綠

指令：`TEST_DATABASE_URL=postgres://lemon:***@127.0.0.1:5433/lemon cargo test -p lt-api --test m00_us_002`

- 實作前紅燈：7 個編譯錯誤，明確缺少 `RequiredPermission`、`rbac_scope`、`AuthContext`、`ExternalAuthProviderStub`、`TestDb::app_state`，exit 101。
- 實作後綠燈：`running 6 tests`；`test result: ok. 6 passed; 0 failed; 0 ignored`，finished in 1.65s（最終全量輸出）。

## Gate 2：格式與 lint

- `cargo fmt --all --check`：無輸出，exit 0。
- `cargo clippy --workspace --all-targets -- -D warnings`：`Finished dev profile [unoptimized + debuginfo] target(s) in 0.68s`，0 error／0 warning。
- `cd web-admin && npm ci`：added 45 packages、0 vulnerabilities（本回合只執行一次）。
- `npm run typecheck`：`tsc --noEmit`，0 error。
- `npm run lint`：`oxlint`，無輸出，0 warning。
- `npm run build`：22 modules transformed；`dist/assets/index-BMFU5ewW.js 257.09 kB (gzip 77.22 kB)`；built in 137ms。

## Gate 3：baseline、全量回歸與 Diff

- 修改前 `cargo test -p lt-api --test m00_us_001`：**8 passed / 0 failed**。
- 修改後全量 `TEST_DATABASE_URL=... cargo test --workspace`：M00-US-001 仍 **8 passed / 0 failed**，新增 M02 **6 passed / 0 failed**。
- Diff：既有 M01 結果完全一致（8 → 8）；新增 6 個 M02 AC／OpenAPI 探針，無既有測試退化。

最終全量每個 test binary 的通過數：

| Binary | 結果 |
| --- | --- |
| lt-api lib / gen-openapi / lt-server | 0 / 0 / 0 passed（無單元測試） |
| lt-api tests/api.rs | 5 passed |
| lt-api tests/m00_us_001.rs | 8 passed |
| lt-api tests/m00_us_002.rs | 6 passed |
| lt-api tests/server_startup.rs | 3 passed |
| lt-core lib / tests/core.rs | 0 / 6 passed |
| lt-enterprise lib / tests/enterprise.rs | 0 / 3 passed |
| lt-events lib / tests/events.rs | 0 / 4 passed |
| lt-foundation lib | 0 passed |
| lt-foundation tests/auth.rs | 4 passed |
| lt-foundation tests/config.rs | 8 passed |
| lt-foundation tests/setup.rs | 8 passed |
| lt-identity lib | 0 passed（行為由 lt-api 真 DB 整合測試覆蓋） |
| 全部 doc-tests（6 crates） | 各 0 passed |

所有 binary 均 0 failed。

## OpenAPI

指令：`cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json`

輸出：`wrote openapi/openapi.json`。

指令：`npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json`

輸出：`openapi/openapi.json: validated in 21ms`；`Woohoo! Your API description is valid.`

## AC 對照表

| AC | 測試名 | 檔案 |
| --- | --- | --- |
| AC-1 帳密登入與工作階段驗證 | `m02_ac1_login_and_session_validation` | `crates/lt-api/tests/m00_us_002.rs` |
| AC-2 角色動作權限控管（403＋零變更） | `m02_ac2_rbac_denies_stock_adjust_without_data_change` | 同上 |
| AC-3 門店與倉庫資料範圍隔離（查詢過濾、跨店／跨倉 403） | `m02_ac3_store_and_warehouse_scope_isolation` | 同上 |
| AC-4 外部 Auth Provider Stub 映射本機角色 | `m02_ac4_external_auth_provider_stub_maps_local_role` | 同上 |
| AC-5 四大主檔 CRUD、篩選分頁、刪除防護、即時權限 | `m02_ac5_master_crud_filters_and_immediate_role_changes` | 同上 |

## DoD 對照表

| DoD | 證據 |
| --- | --- |
| Argon2id，禁止明文／弱雜湊 | `m02_ac1_login_and_session_validation` 直接斷言 DB hash 以 `$argon2id$` 開頭；`crates/lt-identity/src/auth.rs`、沿用 `lt-foundation::auth::hash_password` |
| 四大主檔 CRUD API＋前端分頁篩選＋刪除防護 | `m02_ac5_master_crud_filters_and_immediate_role_changes`；`crates/lt-api/src/routes/identity.rs`；`web-admin/src/pages/IdentityPage.tsx` |
| 統一 RBAC＋Scope 中介層＋越權負面測試 | `crates/lt-api/src/middleware.rs`；`m02_ac2_…` 與 `m02_ac3_…` 均核對 403 前後 DB count 不變 |
| AuthProvider Trait／EE OIDC／LDAP 擴展點 | `crates/lt-identity/src/auth.rs`；`m02_ac4_external_auth_provider_stub_maps_local_role` |
| 角色權限變更即時生效 | `m02_ac5_…` 同一 Access Token 先 403，角色加 `identity:manage` 後立即 200 |
| OpenAPI 認證與權限碼 | `m02_openapi_marks_identity_permissions_and_refresh`；Redocly 0 error；`openapi/openapi.json` |

## 未完成／限制

- 無未完成的本 story 驗證項；未跑 Docker Compose（依派工指示 worktree 無 `.env`，且明令禁止）。
- AC-2／AC-3 的庫存路由是測試 fixture，使用正式 `rbac_scope` 中介層與真 PostgreSQL probe table；M04 實際庫存 endpoint 屬後續 story，本 story 交付可重用的權限與 Scope 邊界。
- 未做前端 e2e（派工只要求 typecheck／lint／build）；三項均已實跑通過。
