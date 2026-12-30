# TECHDEBT-authz-fix3 — N-5 Super Admin 接管封堵＋員工更新審計

日期：2026-12-29  
範圍：N-5 A/B/C defence-in-depth、MEDIUM-1 防止非 Super Admin 取得系統 Super Admin 角色、LOW-1 `identity.employee.updated` 審計。  
基線：CE 242／EE 199；最終 **CE 244／EE 202，0 failed**（CE 新增 2 個測試，EE 新增 3 個）。  
真攻擊驗證使用一次性 `lemon_techdebt_authz_n5_probe`＋真 `lt-server`；完成後 server 已停、DB 已 drop，沒有改 live 帳號。

## 1. 實作：A／B／C 三層一齊做

### A — 系統角色不能靠空權限碼集通過

- `crates/lt-identity/src/repository.rs:270-286`：`role_assignment_metadata` 同時讀 `roles.is_system` 與權限碼，不再只看權限碼。
- `crates/lt-api/src/routes/identity.rs:130-147`：
  - 任何 `is_system=true` 角色，非 Super Admin 指派一律 `SystemRoleAssignment` → 403，與權限碼是否為空、是否恰好是 caller 子集無關；
  - 非系統角色仍要求權限碼 ⊆ caller；
  - **非系統零權限角色**採明示「零權限／降權角色可授」規則：它不帶來任何新權限，所以可授；不再是無註解的空集短路。未知 role 仍落入既有 422 驗證，錯誤語意沒改。
- `crates/lt-identity/src/error.rs:11-12` 與 `routes/identity.rs:52-55`：明確 403 `AUTH_SCOPE_DENIED`／「系統角色只能由 Super Admin 指派」。
- 建立員工與更新員工分別在 `routes/identity.rs:149-155`、`:158-166` 使用同一守衛。

### B — 受保護帳號在 repository 再驗 caller

- `crates/lt-identity/src/repository.rs:446-466`：`update_employee` 新增 `caller_is_super_admin` 參數，先讀目標 `is_super_admin`；非 Super Admin 對受保護帳號任何更新直接 403，在驗證／寫入之前。
- 這是獨立防線，不再依賴 input `role_id` 是否指向 Super Admin；真正 Super Admin 更新時仍保留「受保護帳號必須維持 Super Admin role 且 active」的既有規則。

### C — Scope 重疊不能把受保護帳號當普通員工

- `crates/lt-identity/src/repository.rs:569-584`：非 Super Admin caller 先查目標 `is_super_admin`；受保護帳號直接 403，然後才進入一般 Scope 子集邏輯。
- 因此 Super Admin 即使合法擁有 S01／WH01 Scope，受限 manager 與它同店也不能改其名稱、Email、密碼、角色、Scope 或停用狀態。

### LOW-1 — 成功員工更新寫 before／after 審計

- `crates/lt-api/src/routes/identity.rs:387-443`：員工 PUT 改用明確 handler，與 `update_role` 一樣組裝 `identity.employee.updated`、`entity_type=employee`、before／after snapshot；只有 repository 成功後才 `audit::record`，失敗嘗試不會寫成功行。
- `crates/lt-identity/src/repository.rs:532`：`get_employee` 供 before snapshot 使用；snapshot 不含 `password_hash`。
- 新增 `crates/lt-enterprise/migrations/0003_employee_update_audit.sql`：讓受控 append-only 函式接受 `identity.employee.updated`，並驗證 employee 屬於 event organization；舊 0001／0002 沒有修改。
- `crates/lt-enterprise/src/lib.rs:46-51`：註冊 migration 3；兩個 diagnostics 測試的預期版本由 2 對齊為 3。

## 2. 新測試

1. `crates/lt-api/tests/techdebt_authz.rs:1119`  
   `m02_n5_super_admin_takeover_chain_is_blocked_without_self_lockout`
   - A 自我指派系統 Super Admin → 403 三表不變；manager 的 `identity:manage` 仍 200，無自我鎖死。
   - E 真正 Super Admin 給自己加同店 Scope → 200。
   - F 同 Scope 下接管受保護帳號＋改密碼／多欄 → 403 三表不變。
   - G 攻擊者新密碼 401、舊密碼 200。
2. `crates/lt-api/tests/techdebt_authz.rs:1240`  
   `m02_n5_system_empty_scope_and_protected_account_side_paths`
   - 其他 `is_system=true` 角色（權限碼甚至是 caller 子集）→ 403；POST 系統角色 → 403；PATCH → 405；只改受保護帳號名稱 → 403。
   - 非系統零權限角色按明示規則 → 200；Super Admin 指派系統角色／改受保護帳號 → 200。
3. `crates/lt-api/tests/techdebt_authz.rs:1402`（EE）  
   `m08_low1_employee_update_audit_success_and_denied_attempt`
   - 改角色＋改密碼各一次 → 兩行 `identity.employee.updated`，before／after 齊全且不含 `password_hash`。
   - 非 Super Admin 失敗接管 → 403，audit 行數仍為 2，沒有新增成功行。

既有 N-4 測試繼續覆蓋跨組織 employee id、同 Scope 下屬、多欄與 PATCH；本輪全部保持通過。

## 3. 真 `lt-server` 攻擊鏈逐步 SQL 對照

指令：獨立 DB 啟動 `target/debug/lt-server`（127.0.0.1:18100），Python 以 HTTP 呼叫；SQL snapshot 對 `users`（包括 password hash 在 hash 輸入內）、`employee_roles`、`role_permissions` 全表排序後取 MD5，避免把 hash 或密碼內容貼出。

### A — manager 自我指派系統 Super Admin

```text
N5_LIVE_A_SELF_SYSTEM status=403 body={"code":"AUTH_SCOPE_DENIED","message":"系統角色只能由 Super Admin 指派",...}
N5_LIVE_A_SQL
  before={"users":"934af1c095fb4cdefa7ca1e7d956737e","employee_roles":"3030086f1a3d6d4027a602c351b28402","role_permissions":"63423ce79578e0e9a2b5c2aea85e94ba"}
  after ={"users":"934af1c095fb4cdefa7ca1e7d956737e","employee_roles":"3030086f1a3d6d4027a602c351b28402","role_permissions":"63423ce79578e0e9a2b5c2aea85e94ba"}
  equal=True
N5_LIVE_A_MANAGER_STILL_VALID status=200 body={"total":2}
```

這同時證明 MEDIUM-1：非 Super Admin 的 `users.role` 沒有變成 Super Admin，且原有 `identity:manage` 仍有效。

### E — 真正 Super Admin 合法加同店 Scope

```text
N5_LIVE_E_SUPER_ADMIN_ADD_SCOPE status=200 body={"id":"02cd9500-8434-43e6-9d93-9b734f62e4d2","name":"N5 E scoped admin","role":"Super Admin","store_ids":["da1152e7-debe-4226-9c84-d3b7b5b1dffb"],"warehouse_ids":["97afb808-a0d0-4044-b563-2aff0c667d4e"],...}
```

E 是合法正路，所以是 200，不是把正路誤擋成 403。

### F — 同 Scope 下接管受保護帳號

```text
N5_LIVE_F_TAKEOVER status=403 body={"code":"AUTH_SCOPE_DENIED","message":"系統保護資料不可修改或刪除",...}
N5_LIVE_F_SQL
  before={"users":"fdc647ede3c4348b974e9734397b9877","employee_roles":"3030086f1a3d6d4027a602c351b28402","role_permissions":"63423ce79578e0e9a2b5c2aea85e94ba"}
  after ={"users":"fdc647ede3c4348b974e9734397b9877","employee_roles":"3030086f1a3d6d4027a602c351b28402","role_permissions":"63423ce79578e0e9a2b5c2aea85e94ba"}
  equal=True
```

### G — 新密碼不得接管，舊密碼仍有效

```text
N5_LIVE_G_ATTACKER_PASSWORD status=401 body={"code":"UNAUTHORIZED","message":"帳號或密碼不正確，或帳號已停用",...}
N5_LIVE_G_OLD_PASSWORD status=200 body={"token_present":true}
N5_LIVE_ATTACK_CHAIN_RESULT A=403_ZERO E=200 F=403_ZERO G_NEW=401 G_OLD=200
```

## 4. 側面與正路實際輸出

```text
N5_OTHER_SYSTEM_ROLE status=403 Forbidden ... before=<三表> after=<逐值相同>
N5_POST_SYSTEM_ROLE status=403 Forbidden ... before=<三表> after=<逐值相同>
N5_PATCH_SYSTEM_ROLE status=405 Method Not Allowed ... before=<三表> after=<逐值相同>
N5_B_PROTECTED_NAME_ONLY status=403 Forbidden ... before=<三表> after=<逐值相同>
N5_NON_SYSTEM_EMPTY_ROLE status=200 OK ... rule=explicit_zero_permission_role_allowed
N5_SUPER_ASSIGN_SYSTEM status=200 OK ... role="N5 Other System"
N5_SUPER_UPDATE_PROTECTED status=200 OK ... role="Super Admin"
N4_CROSS_ORGANIZATION_EMPLOYEE status=403 Forbidden ... before=<三表> after=<逐值相同>
```

其他系統角色 fixture 使用 `identity:manage`，與 caller 權限完全相同；舊碼仍實測 200，所以新 403 確實來自 `is_system` 防線，不是碰巧被子集規則拒絕。

## 5. 審計實際輸出

```text
N5_AUDIT_PASSWORD_UPDATE status=200 OK ... name="N5 Audit Password Changed"
N5_AUDIT_DENIED status=403 Forbidden ... code="AUTH_SCOPE_DENIED"
N5_AUDIT_ROWS count=2 rows=[
  ("identity.employee.updated",
    before={role:"N5 Audit Staff",...},
    after ={role:"N5 Audit Stock",...}),
  ("identity.employee.updated",
    before={name:"N5 Audit Role Changed",role:"N5 Audit Stock",...},
    after ={name:"N5 Audit Password Changed",role:"N5 Audit Stock",...})
]
```

兩次成功更新有兩行；失敗攻擊後仍只有這兩行。所有 snapshot 都沒有 `password_hash`。

## 6. TDD 紅綠與回歸

### 6.1 紅

```text
N5_A_SELF_SYSTEM_ROLE status=200 OK ... users.role="Super Admin"（三表被改）
N5_OTHER_SYSTEM_ROLE status=200 OK ... role="N5 Other System"（即使 caller 已有相同權限碼）
N5_AUDIT_ROWS count=0 rows=[]
CE test result: FAILED. 9 passed; 2 failed
EE audit test result: FAILED. 0 passed; 1 failed
```

### 6.2 綠

```text
CE techdebt_authz: 11 passed; 0 failed
EE techdebt_authz（含 audit）: 12 passed; 0 failed
N5_AUDIT_ROWS count=2
```

| 範圍 | 修改前 | 修改後 |
|---|---:|---:|
| `techdebt_authz` CE | 9 / 0 | 11 / 0 |
| `techdebt_authz` EE | 9 / 0 | 12 / 0 |
| CE 全量 | 242 / 0 | **244 / 0** |
| EE 全量 | 199 / 0 | **202 / 0** |

## 7. 最終驗證

### 7.1 fmt／clippy

```text
cargo fmt --all --check → exit 0，0 bytes
cargo clippy --workspace --all-targets -- -D warnings
  Finished `dev` profile ... in 3.39s
  exit 0，0 error／0 warning
cargo clippy -p lt-api --features ee --all-targets -- -D warnings
  Finished `dev` profile ... in 2.49s
  exit 0，0 error／0 warning
```

### 7.2 CE 全量逐 binary（第 1 次／上限 3 次）

`TEST_DATABASE_URL=... cargo test --workspace --no-fail-fast` → exit 0。

| Binary | passed / failed |
|---|---:|
| `lt_accounting lib / domain` | 0 / 0、3 / 0 |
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
| `techdebt_authz` | 11 / 0 |
| `lt-catalog lib / csv_io` | 0 / 0、3 / 0 |
| `lt-core lib / core` | 0 / 0、6 / 0 |
| `lt-enterprise lib / enterprise / license_ee` | 0 / 0、3 / 0、0 / 0 |
| `lt-events lib / events` | 0 / 0、4 / 0 |
| `lt-foundation lib / auth / config / setup` | 2 / 0、4 / 0、8 / 0、8 / 0 |
| `lt-identity lib` | 0 / 0 |
| `lt-inventory lib` | 2 / 0 |
| `lt-plugins lib / m07_unit` | 0 / 0、4 / 0 |
| `lt-pos lib` | 3 / 0 |
| `lt-purchasing lib` | 2 / 0 |
| 12 個 doc-test target | 各 0 / 0 |
| **總計** | **244 / 0** |

### 7.3 EE 全量逐 binary

`TEST_DATABASE_URL=... cargo test -p lt-api --features ee --no-fail-fast` → exit 0。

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
| `techdebt_authz` | 12 / 0 |
| `lt-api doc-tests` | 0 / 0 |
| **總計** | **202 / 0** |

### 7.4 OpenAPI

```text
cargo run -q -p lt-api --bin gen-openapi -- /tmp/techdebt-authz-fix3-evidence/openapi-regen.json
GEN_EXIT=0
diff -u openapi/openapi.json /tmp/.../openapi-regen.json → DIFF_EXIT=0，0 bytes
npx --yes @redocly/cli@2 lint openapi/openapi.json
openapi/openapi.json: validated in 67ms
Woohoo! Your API description is valid. 🎉
You have 8 warnings.
REDOCLY_EXIT=0
```

8 個為既有非阻塞 warning；沒有手改 `openapi.json`。

### 7.5 前端

`package-lock.json` 與 baseline `cmp` exit 0，依指示免 `npm ci`：

```text
npm run typecheck → exit 0
npm run lint → exit 0
CI=1 npm test < /dev/null → # tests 25 / # pass 25 / # fail 0
npm run build → 35 modules transformed，✓ built in 85ms，exit 0
```

### 7.6 禁區／migration

以本輪開始 checkpoint `4875924320b988448c4d35b3f61d0a9f7a9270c4` 逐位元組比較：

```text
forbidden.diff：0 bytes
migration diff：Only in crates/lt-enterprise/migrations: 0003_employee_update_audit.sql
```

`docs/**`、`prototype/**`、`README.md`、`ENGINEERING.md`、根 compose、`.env.example`、`guides/**`、`pos-terminal/**`、`infra/**`、`.github/**`、`docker/**` 全部零差異；所有既有 migration byte-identical，只新增獲准的 0003。

本輪差異檔案：

```text
crates/lt-api/src/routes/identity.rs
crates/lt-api/tests/m00_us_008.rs
crates/lt-api/tests/m00_us_008_review_fix3.rs
crates/lt-api/tests/techdebt_authz.rs
crates/lt-enterprise/migrations/0003_employee_update_audit.sql（新）
crates/lt-enterprise/src/lib.rs
crates/lt-identity/src/error.rs
crates/lt-identity/src/repository.rs
openapi/openapi.json
reports/TECHDEBT-authz-fix3.md（新，本報告）
```

## 8. 未做／殘留風險

- 非系統零權限角色是明示允許的降權角色；用戶把它指派給自己會失去權限，但不構成提權。Super Admin／任何 `is_system=true` 角色則一律不能由非 Super Admin 指派，沒有空集例外。
- 審計沿用現有 `update_role` 模式：業務更新成功後才寫 audit；snapshot 故意不含密碼 hash，密碼變更以 event 本身留痕。
- 真 server 攻擊驗證使用 CE hook，所以其 audit no-op；實際 append-only audit row 由 EE 整合測試獨立驗證。
- 沒有前端 code 改動或瀏覽器 E2E；全量 `cargo test --workspace` 只跑 1 次，所有指令均在 10 分鐘內完成。
- Probe 已清理：18100 無 server、`lemon_techdebt_authz_n5_probe` 數量 0。
