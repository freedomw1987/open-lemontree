# TECHDEBT-authz-fix6 — Identity 跨組織寫入與 Audit 原子性

日期：2026-12-29  
範圍：`role`／`employee`／`store`／`warehouse` 全部 caller-addressable POST／PUT／DELETE、employee role assignment／store／warehouse scope；包括 Super Admin。  
最終：**CE 246／EE 206，全部 0 failed**；OpenAPI diff 0、Redocly valid、前端 25/25、禁區及既有 migrations 零差異。

## 1. TDD 紅燈：role PUT 的 500＋已提交＋零 Audit

新增測試：

- `crates/lt-api/tests/techdebt_authz.rs`  
  `m08_identity_all_cross_org_resource_writes_are_403_and_same_org_paths_work`
- `m02_audit_failure_rolls_back_employee_and_role_updates`

改實作前執行：

```text
TEST_DATABASE_URL=... cargo test -p lt-api --features ee --test techdebt_authz \
  m08_identity_all_cross_org_resource_writes_are_403_and_same_org_paths_work \
  --no-fail-fast -- --nocapture
```

實際紅燈（完整證據：`/tmp/techdebt-authz-fix6-evidence/tdd-red-class.log`）：

```text
CLASS_ROLE_PUT status=500 Internal Server Error
body={"code":"INTERNAL_ERROR","message":"Audit Log 寫入失敗；請檢查受控寫入通道",...}

before.roles:  "Org Guard Target" / permissions=["identity:manage"]
after.roles:   "Cross Org Role"   / permissions=["product:read"]
after.users:   員工顯示角色亦已變成 "Cross Org Role"
audit_before=2 audit_after=2

left: 500
right: 403
test result: FAILED. 0 passed; 1 failed
FIX6_TDD_RED_CLASS_EXIT=101
```

這證明不是單純錯誤碼問題：業務更新已經 commit，之後 audit 因 actor／entity org 不一致失敗，形成半寫入。

## 2. 全量 write-path 掃描與雙層防線

以下每條路徑都同時有 route 及 repository 防線；org 不符一律 `IdentityError::Forbidden` → 403，並且發生在任何業務寫入之前。Super Admin 沒有豁免。

| 資源／路徑 | Route 層 | Repository 層 | 跨 org 結果 |
|---|---|---|---|
| Role POST | `role_create_grant_guard` → `ensure_caller_primary_organization` | `create_role` → `ensure_primary_organization`；不再靜默落入 org#1 | 403、零新 role／permission |
| Role PUT | `ensure_role_organization`，在 update／audit 前檢查 target role org | `update_role_in_transaction` 先讀 target org，不符即返回 | 403、role／permissions／users 零變更 |
| Role DELETE | `role_delete_scope` → `ensure_role_organization` | `delete_role` 同時檢查 org、system role、使用中角色 | 403，不再 204 |
| Employee POST | `employee_create_scope` 檢查 primary org、role org、store／warehouse scope org | `create_employee` 檢查 primary org，再以 caller org `validate_scopes` | 403、零 user／assignment／scope |
| Employee PUT | `employee_update_scope` 檢查 target employee、assigned role、scopes | `update_employee_in_transaction` 再查 target org，並以該 org 驗證 assignment | 403、零業務寫入／audit |
| Employee DELETE | `employee_delete_scope` → `ensure_employee_in_scope`；org 檢查在 Super Admin 豁免前 | `deactivate_employee` 先比對 target org | 403，不再跨 org 停用 |
| Store POST | `no_scope_restriction`（無額外 store scope，但有 primary-org 守衛） | `create_store` → `ensure_primary_organization` | 403，不再落入 org#1 |
| Store PUT | `store_update_scope` 檢查 target store；default POS warehouse 亦走 DB org＋scope 守衛 | `update_store` → `ensure_store_organization` | 403、store 零變更 |
| Store DELETE | `store_delete_scope` → `ensure_store_route_scope` | `deactivate_store` → `ensure_store_organization` | 403，不再 204 |
| Warehouse POST | `warehouse_create_scope` 檢查 primary org 及 parent store org | `create_warehouse` 檢查 primary org；`validate_store_exists` 分辨不存在與跨 org | 403、零 warehouse |
| Warehouse PUT | `warehouse_update_scope` 檢查 target warehouse 及 destination store | `update_warehouse` 先檢查 target org，再檢查 destination store org | 403、warehouse 零變更 |
| Warehouse DELETE | `warehouse_delete_scope` → `ensure_warehouse_route_scope` | `deactivate_warehouse` → `ensure_warehouse_organization` | 403，不再 204 |

主要位置：

- `crates/lt-api/src/routes/identity.rs:84-320`：primary-org、role、store、warehouse route guards。
- `crates/lt-identity/src/repository.rs:187-280`：role 寫入。
- `crates/lt-identity/src/repository.rs:435-575`：employee 寫入。
- `crates/lt-identity/src/repository.rs:820-1000`：store／warehouse 寫入。
- `crates/lt-identity/src/repository.rs:1026-1082`：repository org helpers。

## 3. Employee／Role 業務更新＋Audit 同事務

舊流程是 repository 先 commit，再由 route 用另一條 pool connection 寫 audit。新流程：

1. Route 檢查 org 並讀 before snapshot。
2. Route `pool.begin()`。
3. `update_employee_in_transaction`／`update_role_in_transaction` 在同一 transaction 寫業務表。
4. `crate::audit::record_in_transaction` 把同一條 `PgConnection` 傳入 `AsyncAuditHook`。
5. EE `EeAuditHook::record_with_executor` 用該 connection 呼叫 `append_audit_log`；CE 仍是真正 no-op。
6. Audit 成功才 `tx.commit()`；Audit 失敗直接 return，transaction drop／rollback。

涉及文件：

- `crates/lt-api/src/audit.rs`
- `crates/lt-api/src/routes/identity.rs`
- `crates/lt-enterprise/src/audit.rs`
- `crates/lt-enterprise/src/ee/audit.rs`
- `crates/lt-identity/src/repository.rs`

直接砌 transaction 內 response 時亦保留舊 `get_*` 契約：role permissions 排序去重、employee_count 只計 active users、employee store／warehouse IDs 排序。

## 4. 修正後 runtime 證據

### 4.1 跨 org 12 條路徑＋同 org 正路

測試建立第二個 organization 及該 org 的 Super Admin，對 org#1 資源發出全部 POST／PUT／DELETE。每個請求都比較：

- `users`
- `roles`
- `employee_roles`
- `role_permissions`
- `stores`
- `warehouses`
- `audit_logs` count

實際綠燈（`/tmp/techdebt-authz-fix6-evidence/tdd-green-class-real-ee.log`）：

```text
CLASS_ROLE_PUT       status=403 ... before==after ... audit_before=2 audit_after=2
CLASS_ROLE_DELETE    status=403 ... before==after ... audit_before=2 audit_after=2
CLASS_ROLE_POST      status=403 ... before==after ... audit_before=2 audit_after=2
CLASS_EMPLOYEE_PUT   status=403 ... before==after ... audit_before=2 audit_after=2
CLASS_EMPLOYEE_DELETE status=403 ... before==after ... audit_before=2 audit_after=2
CLASS_EMPLOYEE_POST  status=403 ... before==after ... audit_before=2 audit_after=2
CLASS_STORE_PUT      status=403 ... before==after ... audit_before=2 audit_after=2
CLASS_STORE_DELETE   status=403 ... before==after ... audit_before=2 audit_after=2
CLASS_STORE_POST     status=403 ... before==after ... audit_before=2 audit_after=2
CLASS_WAREHOUSE_PUT  status=403 ... before==after ... audit_before=2 audit_after=2
CLASS_WAREHOUSE_DELETE status=403 ... before==after ... audit_before=2 audit_after=2
CLASS_WAREHOUSE_POST status=403 ... before==after ... audit_before=2 audit_after=2
CLASS_SAME_ORG_POSITIVE role=201/200/204 employee=201/200/204 store=201/200/204 warehouse=201/200/204
test result: ok. 1 passed; 0 failed
```

所有失敗跨 org 請求均為 4xx（全部 403），沒有 500、沒有 201／204 假成功、沒有表格變更、沒有新增 audit。

### 4.2 強制 Audit 失敗 rollback

**兩層證明：**

1. `m02_audit_failure_rolls_back_employee_and_role_updates` 注入必定失敗的 `AsyncAuditHook`，employee 及 role PUT 都回 500，且完整六表 `before==after`：
   `/tmp/techdebt-authz-fix6-evidence/atomic-rollback.log`。
2. EE class test 在一次性 DB 真實 `drop function append_audit_log(jsonb)`，再 PUT 同 org role：
   - HTTP 500（預期的受控故障）
   - 六表 `before==after`
   - `audit_before=4 audit_after=4`
   - 見 `REAL_EE_AUDIT_FAILURE`；測試最後通過並 drop 整個一次性 DB。

這證明 EE hook 不是只在 route 外開一條無效 transaction，而是真的使用同一條 DB connection。

## 5. 最終驗證

### 5.1 fmt／clippy

```text
cargo fmt --all --check → exit 0，0 bytes
cargo clippy --workspace --all-targets -- -D warnings → exit 0
cargo clippy -p lt-api --features ee --all-targets -- -D warnings → exit 0
```

### 5.2 CE 全量逐 binary

獨立前台命令（第 3 次／上限 3 次）：

```text
TEST_DATABASE_URL=... cargo test --workspace --no-fail-fast
exit 0
```

| Binary | passed / failed |
|---|---:|
| `lt_accounting domain` | 3 / 0 |
| `lt-api lib / gen-openapi / lt-server` | 各 0 / 0 |
| `api` | 5 / 0 |
| `d2_least_privilege` | 1 / 0 |
| `error_envelope` | 3 / 0 |
| `m00_us_001` | 8 / 0 |
| `m00_us_002` | 9 / 0 |
| `m00_us_003` | 12 / 0 |
| `m00_us_004` | 18 / 0 |
| `m00_us_005a` | 20 / 0 |
| `m00_us_005a_review` | 18 / 0 |
| `m00_us_006` | 18 / 0 |
| `m00_us_006_review_fixes` | 1 / 0 |
| `m00_us_007` | 18 / 0 |
| `m00_us_007_dispatcher_startup` | 1 / 0 |
| `m00_us_008`（CE） | 0 / 0 |
| `m00_us_008_ce` | 1 / 0 |
| `m00_us_008_hardening` | 6 / 0 |
| `m00_us_008_review_fix3`（CE） | 0 / 0 |
| `m00_us_010` | 14 / 0 |
| `m00_us_010_provisioning` | 2 / 0 |
| `m00_us_010_review_fixes` | 10 / 0 |
| `m00_us_010_shell_provisioning` | 1 / 0 |
| `m00_us_011` | 8 / 0 |
| `m00_us_011_review_fixes` | 4 / 0 |
| `role_guard` | 0 / 0 |
| `server_startup` | 3 / 0 |
| `techdebt_authz` | **13 / 0** |
| `lt-catalog csv_io` | 3 / 0 |
| `lt-core core` | 6 / 0 |
| `lt-enterprise enterprise / license_ee` | 3 / 0、0 / 0 |
| `lt-events events` | 4 / 0 |
| `lt-foundation lib / auth / config / setup` | 2 / 0、4 / 0、8 / 0、8 / 0 |
| `lt-inventory lib` | 2 / 0 |
| `lt-plugins m07_unit` | 4 / 0 |
| `lt-pos lib` | 3 / 0 |
| `lt-purchasing lib` | 2 / 0 |
| 其他 lib／doc-test targets | 各 0 / 0 |
| **總計** | **246 / 0** |

原始輸入及逐 binary 解析：`workspace-ce-final-standalone.log`、`ce-binary-summary.txt`。

### 5.3 EE 全量逐 binary

另一條獨立前台命令（第 2 次／上限 3 次）：

```text
TEST_DATABASE_URL=... cargo test -p lt-api --features ee --no-fail-fast
exit 0
```

| Binary | passed / failed |
|---|---:|
| `lt-api lib / gen-openapi / lt-server` | 各 0 / 0 |
| `api` | 5 / 0 |
| `d2_least_privilege` | 1 / 0 |
| `error_envelope` | 3 / 0 |
| `m00_us_001` | 8 / 0 |
| `m00_us_002` | 9 / 0 |
| `m00_us_003` | 12 / 0 |
| `m00_us_004` | 18 / 0 |
| `m00_us_005a` | 20 / 0 |
| `m00_us_005a_review` | 18 / 0 |
| `m00_us_006` | 18 / 0 |
| `m00_us_006_review_fixes` | 1 / 0 |
| `m00_us_007` | 18 / 0 |
| `m00_us_007_dispatcher_startup` | 1 / 0 |
| `m00_us_008`（EE） | 7 / 0 |
| `m00_us_008_ce` | 1 / 0 |
| `m00_us_008_hardening` | 6 / 0 |
| `m00_us_008_review_fix3`（EE） | 2 / 0 |
| `m00_us_010` | 14 / 0 |
| `m00_us_010_provisioning` | 2 / 0 |
| `m00_us_010_review_fixes` | 10 / 0 |
| `m00_us_010_shell_provisioning` | 1 / 0 |
| `m00_us_011` | 8 / 0 |
| `m00_us_011_review_fixes` | 4 / 0 |
| `role_guard` | 0 / 0 |
| `server_startup` | 3 / 0 |
| `techdebt_authz` | **16 / 0** |
| `lt-api doc-tests` | 0 / 0 |
| **總計** | **206 / 0** |

原始輸入及逐 binary 解析：`api-ee-final.log`、`ee-binary-summary.txt`。基線 CE 245／EE 204 沒有回退；本輪新增 CE +1、EE +2。

### 5.4 OpenAPI／Redocly／前端

```text
cargo run -q -p lt-api --bin gen-openapi -- /tmp/techdebt-authz-fix6-evidence/openapi-regen.json
GEN_EXIT=0
diff openapi/openapi.json openapi-regen.json → DIFF_EXIT=0，0 bytes
Redocly：valid；8 個既有 non-blocking warnings；exit 0
npm test --prefix web-admin：25 tests／25 pass／0 fail；exit 0
```

`web-admin/package-lock.json` 與 checkpoint byte-identical，所以沒有重跑 `npm ci`。

### 5.5 禁區／migrations／一次性 DB

以 checkpoint `f443405e84bea491ab486b411c61adcfd99f77e7` archive 逐位元組比較：

```text
forbidden.diff：0 bytes
migrations.diff：0 bytes
```

`docs/**`、`prototype/**`、根 `README.md`／`ENGINEERING.md`、根 compose、`.env.example`、`guides/**`、`pos-terminal/**`、`infra/**`、`.github/**`、`docker/**` 全零差異；foundation／identity／enterprise 既有 migrations 全部 byte-identical，沒有新增 migration。

所有 runtime 測試使用 `TestDb` 一次性隔離庫並 teardown。最後查 `pg_database`：`lemon_test_%` 及 `%fix6%` 殘留為零；沒有改 live 帳號，沒有 root `docker compose`。

## 6. 本輪差異文件

- `crates/lt-api/src/audit.rs`
- `crates/lt-api/src/routes/identity.rs`
- `crates/lt-api/tests/techdebt_authz.rs`
- `crates/lt-enterprise/src/audit.rs`
- `crates/lt-enterprise/src/ee/audit.rs`
- `crates/lt-identity/src/repository.rs`
- `reports/TECHDEBT-authz-fix6.md`

沒有 `git add/commit/push/stash`，沒有刪除 repo 文件。

## 7. 殘留風險／邊界

- `single_organization()` 仍是現行單組織部署 invariant；本輪刻意拒絕 secondary-org caller 的 create，而非把 create 改成真正多 tenant。未來支援多組織共庫時要重新設計 org 選擇及 audit tenant boundary。
- 本輪原子化範圍是有即時 audit 的 employee／role **update**。其他模組的 audit hook 不因本輪自動獲得同事務語意。
- before snapshot 在 transaction 開始前讀取，與舊行為一致；若未來要解決並發更新下的審計快照競態，應另加列鎖／serializable 設計，不在本輪擴大範圍。
