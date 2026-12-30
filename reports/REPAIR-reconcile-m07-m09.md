# REPAIR — M08 合入後重新對齊 M07／M09 wiring

## 1. 初診：實跑完整失敗清單

先由 `docker exec open-lemontree-postgres-1 printenv POSTGRES_PASSWORD` 取得實際密碼，再以該密碼組成 `TEST_DATABASE_URL`，執行：

```text
cargo test --workspace --no-fail-fast
```

初次全量共 **35 failed**；`m00_us_007` 並非 17 條全敗，而是 **1 passed / 16 failed**（`m07_fix_new2_fresh_database_and_other_schema_extension_are_supported` 通過）。完整清單如下。

### m00_us_003 — 1 failed

- `m03_dod_catalog_route_permissions_are_central_m03_subset`
  - catalog 中央 registry 只有 16 條，預期既有 16 條加 M07 兩條 merge-patch，共 18 條。

### m00_us_004 — 1 failed

- `m04_low_r8_r9_every_protected_operation_matches_registry_openapi_and_permissions`
  - 中央 registry、OpenAPI 與權限碼對帳時找不到 operation。

### m00_us_007 — 16 failed

- `m07_ac1_registration_hash_version_signature_and_only_subscribed_delivery`
- `m07_ac2_exponential_retry_dead_letter_and_manual_resend_preserves_event`
- `m07_ac2_pos_checkout_latency_is_unchanged_by_unresponsive_endpoint`
- `m07_ac2_resend_failure_reenters_dead_letter_and_batch_endpoint_is_bounded`
- `m07_ac3_expired_and_cross_organization_tokens_cannot_validate`
- `m07_ac3_scoped_custom_fields_orders_accounting_revocation_and_cross_plugin`
- `m07_concurrent_twenty_deliveries_have_no_locks_losses_or_duplicates`
- `m07_contract_event_catalog_permissions_filters_and_pagination`
- `m07_db_guards_block_direct_writes_payload_tamper_and_revocation_bypass`
- `m07_fix_high1_runtime_cannot_forge_delivery_completion_without_http`
- `m07_fix_high2_org2_event_only_reaches_org2_plugin_with_truthful_envelope`
- `m07_fix_high3_runtime_cannot_write_plugins_or_read_signing_secrets`
- `m07_fix_low1_low2_unsupported_event_is_audited_and_definers_pin_search_path`
- `m07_fix_med1_med2_db_verifies_hmac_and_attempt_matches_wire`
- `m07_fix_new4_schedule_retry_is_not_runtime_callable`
- `m07_permission_plugin_read_is_read_only_and_manage_can_write`

主要錯誤是受保護 handler 收不到 `AuthContext`，以及 `plugins` relation 不存在；接入後另發現 `ltp_` Scoped Token 沒有經 `lt_plugins::auth::authenticate` 驗證。

### m00_us_008_ce — 1 failed

- `m08_ce_core_routes_stay_available_ee_is_402_and_audit_is_zero`
  - `/api/v1/enterprise/features` 回 404；M08 enterprise routes 沒有掛載。

### m00_us_008_hardening — 4 failed

- `m08_1_runtime_cannot_record_cash_sale_as_ar_and_three_methods_still_pass`
- `m08_2_provisioning_matches_every_migration_grant_and_runtime_stays_restricted`
- `m08_review_high2_documented_journal_forgery_is_rejected_with_zero_residue`
- `m08_review_medium3_bad_fifo_shape_is_rejected_and_list_stays_available`

初診見 `post_pos_sale_journal` 不存在及資金／FIFO 護欄未生效；追查發現同步結果缺少 `crates/lt-pos/migrations/0004_pos_funds_binding.sql`。補回 M08 原檔並強制重編相關 crate 後，再處理 M08 fixture 與 M09 commit-time dual-write guard 的兼容。

### m00_us_011 — 8 failed

- `m09_openapi_permissions_are_live_not_dead_codes`
- `m09_ac1_supplier_crud_unique_soft_delete_and_history`
- `m09_ac2_atomic_rollback_input_guards_and_concurrent_replay`
- `m09_dod_reconciliation_db_guards_acl_and_controlled_overreturn`
- `m09_ac4_filters_pagination_trace_links_and_bad_queries`
- `m09_ac2_multi_item_receipt_fifo_journal_party_outbox_and_idempotency`
- `m09_ac3_original_po_fifo_return_status_reversal_and_overreturn_guards`
- `m09_permissions_scope_and_concurrent_zero_overreturn`

### m00_us_011_review_fixes — 4 failed

- `m09_f_high2_runtime_cannot_self_issue_movement_credentials`
- `m09_dod3_fractional_valuation_and_midpoint_ties_stay_exact`
- `m09_f_med1_completed_allocations_and_cross_org_updates_are_rejected`
- `m09_f_high1_runtime_fake_references_and_commit_bypass_leave_zero_residue`

M09 的主要錯誤同樣是缺 `AuthContext`，另有 `register_inventory_movement(jsonb)` 不存在及 purchasing 中央 registry 缺項。

## 2. 逐個接入點與實際修復

| 檔案 | 原本缺咩／核實結果 | 本次處理 |
|---|---|---|
| `crates/lt-identity/src/permissions.rs` | 只有 `plugin:manage`、`purchasing:manage`；route 實際使用的 `plugin:read`、`purchasing:read/receive/return` 是 dead code | 逐個對照 `routes/plugins.rs`、`routes/purchasing.rs` 後補回 4 個缺失權限碼，保留既有碼 |
| `crates/lt-api/src/middleware.rs` | 中央 registry 缺 M07 14 條及 M09 9 條；`ltp_` token 只走 JWT，驗證失敗便 401，沒有 plugin principal／scope 接入 | 補齊 23 條 method/path/permission；加回 `lt_plugins::auth::authenticate`、`route_allowed_for_plugin`、`PluginPrincipal` extension 與既有 RBAC／store／warehouse scope 共用檢查。無效／撤銷 plugin token 回 403，普通 JWT 行為不變 |
| `crates/lt-api/tests/common/mod.rs` | 測試 schema 沒有 M07／M09 migration | 在 POS migration 後、enterprise migration 前加入 `lt_purchasing::migrate` 及 `lt_plugins::migrate` |
| `crates/lt-api/src/bin/server.rs` | 啟動流程沒有 M07／M09 migration | 同測試 harness 的順序加入兩個 fail-fast migration 呼叫 |
| `crates/lt-api/src/routes/mod.rs` | M07／M09 route 掛載其實仍在；反而 M08 `pub mod enterprise` 與 7 個 enterprise endpoint 掛載被回退 | 保留 M07／M09 既有掛載，恢復 M08 enterprise module 與 7 個 endpoint；沒有改 `routes/enterprise.rs` |
| `crates/lt-api/src/openapi.rs` | M07／M09 model import 與 schema 註冊仍在；M08 enterprise schema import／註冊被回退 | 恢復 M08 enterprise schema；保留 M07／M09 全部 schema，OpenAPI paths 繼續由 route annotations 產生 |
| `crates/lt-pos/migrations/0004_pos_funds_binding.sql` | 檔案在同步結果中不存在，令 M08 POS migration 鏈不完整 | 由 M08 原 worktree **byte-for-byte** 恢復原檔；沒有改寫任何既有 migration |
| `web-admin/src/api.ts` | `PluginsPage`／`PurchasingPage` 仍在，但 `pluginApi`、`purchasingApi` 及所有相關型別消失，前端不能 typecheck | 補回 M07／M09 API client、request／response 型別、bounded query helper 接入及收貨／退貨 `Idempotency-Key` header |
| `web-admin/src/App.tsx` | 沒有 `#/w/plugins`、`#/w/purchasing` route flag | 加回兩個 hash route 並傳入 Dashboard |
| `web-admin/src/pages/Dashboard.tsx` | 兩個倖存頁面沒有 import、導航或 render 分支 | 加回頁面分支及「插件與 Webhook」、「供應商與採購」導航 |
| `openapi/openapi.json` | 與重新接線後的 route／schema 不一致 | 只用 `gen-openapi` 重新生成，沒有手改 |
| `crates/lt-api/tests/m00_us_008_hardening.rs` | M08 raw-SQL fixture 在 autocommit 中故意留下 pending POS 文件，會先撞上倖存 M09 migration 的 commit-time guard；runtime receipt fixture 亦不再符合 M09 controlled document contract | 只調整 fixture 的 transaction 邊界與合法 receipt reference：故意偽造的 journal 在 transaction 內產生原斷言錯誤後 rollback；receipt 使用 nil reference id 由受控函式簽發文件。**所有斷言及其語意不變** |
| `crates/lt-api/tests/m00_us_007.rs` | M08 `append_journal` 要求 plugin journal 有非空 `source_id`；M07 allowed fixture 仍用 null | denied fixture 保持原樣並繼續先被 RBAC 403；allowed fixture 補上實際 plugin id。**201／403 等所有斷言不變** |

### 已核實、不需改動的接入點

- 根 `Cargo.toml`、`crates/lt-api/Cargo.toml`、`Cargo.lock`：`lt-plugins`、`lt-purchasing` members／dependencies 與 `lt-api` 的 `ee = ["lt-enterprise/ee"]` 同時存在；default 與 `ee` clippy 均實跑通過。
- `crates/lt-api/src/routes/{plugins,purchasing}.rs`、`crates/lt-plugins/**`、`crates/lt-purchasing/**`：實作完整，沒有重寫。
- `crates/lt-api/src/{app.rs,state.rs,audit.rs}`：既有 router layering、`audit_hook`、enterprise services 足夠承載 M07／M09，沒有改動。
- M09 route 沒有獨立 body-limit 需求；M07 亦沒有相關測試契約，因此沒有在全域 body guard 加無依據的新限制。
- `web-admin/src/components.tsx` 的 `ConfirmDialog` 仍在，沒有重複新增。

## 3. 驗收實際輸出

### 3.1 最終 `cargo test --workspace --no-fail-fast`

全量指令嚴格共用 **3 次**：初診、接線後回歸、最終回歸。最終 **exit 0，230 passed / 0 failed**，高於修復前基線 223。

```text
lt_accounting lib: 0 passed
lt_accounting domain: 3 passed
lt_api lib: 0 passed
lt_api gen_openapi bin: 0 passed
lt_api lt_server bin: 0 passed
lt_api api: 5 passed
lt_api error_envelope: 3 passed
lt_api m00_us_001: 8 passed
lt_api m00_us_002: 9 passed
lt_api m00_us_003: 12 passed
lt_api m00_us_004: 18 passed
lt_api m00_us_005a: 20 passed
lt_api m00_us_005a_review: 18 passed
lt_api m00_us_006: 18 passed
lt_api m00_us_006_review_fixes: 1 passed
lt_api m00_us_007: 17 passed
lt_api m00_us_008: 0 passed（CE build 下 EE-only tests 不執行）
lt_api m00_us_008_ce: 1 passed
lt_api m00_us_008_hardening: 6 passed
lt_api m00_us_010: 14 passed
lt_api m00_us_010_provisioning: 2 passed
lt_api m00_us_010_review_fixes: 10 passed
lt_api m00_us_010_shell_provisioning: 1 passed
lt_api m00_us_011: 8 passed
lt_api m00_us_011_review_fixes: 4 passed
lt_api role_guard: 0 passed
lt_api server_startup: 3 passed
lt_catalog lib: 0 passed
lt_catalog csv_io: 3 passed
lt_core lib: 0 passed
lt_core core: 6 passed
lt_enterprise lib: 0 passed
lt_enterprise enterprise: 3 passed
lt_enterprise license_ee: 0 passed（default feature）
lt_events lib: 0 passed
lt_events events: 4 passed
lt_foundation lib: 2 passed
lt_foundation auth: 4 passed
lt_foundation config: 8 passed
lt_foundation setup: 8 passed
lt_identity lib: 0 passed
lt_inventory lib: 2 passed
lt_plugins lib: 0 passed
lt_plugins m07_unit: 4 passed
lt_pos lib: 3 passed
lt_purchasing lib: 2 passed
Doc-tests（12 crates）: 各 0 passed
TOTAL: 230 passed; 0 failed
```

指定核對：`m00_us_010` 系列 **27**、M07 integration **17**＋unit **4**、M09 **8＋4**、foundation **22**、enterprise **3**，全部符合硬性數字。

### 3.2 Format／Clippy

```text
cargo fmt --all --check
FMT_FINAL_EXIT=0

cargo clippy --workspace --all-targets -- -D warnings
Finished `dev` profile [unoptimized + debuginfo] target(s) in 5.18s
EXIT=0（0 warning）

cargo clippy --workspace --all-targets --features ee -- -D warnings
Finished `dev` profile [unoptimized + debuginfo] target(s) in 4.29s
EXIT=0（0 warning）
```

### 3.3 OpenAPI 重生、Redocly 與 M07／M09 security 對帳

執行：

```text
cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json
cargo run -q -p lt-api --bin gen-openapi -- /tmp/repair-m09-openapi-regen.json
diff -u openapi/openapi.json /tmp/repair-m09-openapi-regen.json
```

實際結果：

```text
OPENAPI_DIFF_EXIT=0
DIFF_BYTES=0
OPERATION_CONTRACT_OK M07=14 M09=9
CONTRACT_EXIT=0
```

對帳程式逐個檢查 M07 14 個 operations（含兩條 catalog merge-patch）及 M09 9 個 operations；每一個都有 `security: [{"bearerAuth":[]}]` 與非空 `x-permission`。M07 使用 `plugin:read/manage` 及既有 `product:write/client:write`；M09 使用 `purchasing:read/manage/receive/return`，與中央 registry 一致。

```text
npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json
openapi/openapi.json: validated in 66ms
Woohoo! Your API description is valid. 🎉
EXIT=0
```

### 3.4 前端四關

```text
cd web-admin
npm run typecheck   # tsc --noEmit，exit 0
npm run lint        # oxlint，exit 0，0 warning
npm test            # exit 0
```

測試總數由要求下限 22 增至 **25**：

```text
1..25
# tests 25
# pass 25
# fail 0
```

其中：

- `pluginsPage.test.ts`：**2 passed**（真 component render、一次性 secret、未確認零 mutation、確認後重送）。
- `plugins.test.ts`：**4 passed**。
- `purchasing.test.ts`：**4 passed**。

Production build：

```text
npm run build
tsc --noEmit && vite build
✓ 35 modules transformed.
dist/index.html                   0.42 kB │ gzip:   0.31 kB
dist/assets/index-DpAvO1Ka.css   21.67 kB │ gzip:   4.98 kB
dist/assets/index-Cs9AcBlR.js   374.01 kB │ gzip: 101.01 kB
✓ built in 88ms
EXIT=0
```

## 4. 殘留風險／未做項

- 未跑 GitHub Actions、真瀏覽器點擊 E2E 或額外 EE runtime test suite；硬性要求中的 default workspace tests、default／EE clippy、OpenAPI 與前端四關均已完成。
- 前端仍有既有的 `react-test-renderer` deprecation／`act(...)` 非失敗提示；25 個測試全綠，今次沒有擴大改測試架構。
- `routes/enterprise.rs` 既有 Official Plugins feature note 仍寫「M07 框架尚未接入」。由於任務明確禁止改 M08 新行為，本次保留原碼；這是後續可另案更新的文案／feature metadata，並不影響 M07 API 或本次驗收。
- 沒有 `git add/commit/push/stash`，沒有刪檔，沒有跑 `docker compose`，沒有改 `docs/**`、`prototype/**`、`pos-terminal/**`、`infra/**`、`guides/**` 或任何既有 migration；所有指令均在 10 分鐘內完成。
