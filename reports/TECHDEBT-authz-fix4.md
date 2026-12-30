# TECHDEBT-authz-fix4 — 密碼審計旗標、未知角色 422、組織邊界說明

日期：2026-12-29  
範圍：F-01 密碼變更可分辨審計、F-03 未知 role 422、F-02 Super Admin 組織邊界判斷。  
最終：**CE 245／EE 203，0 failed**；相對基線 244／202 只新增 F-03 一個測試，F-01 為原 EE 審計測試的改名與擴充。  
一次性 `lemon_techdebt_authz_fix4_probe` 已 drop；沒有改 live 帳號。

## 1. F-01 — `password_changed` 明確旗標

### 改動

`crates/lt-api/src/routes/identity.rs:431-434`：員工更新成功後，在 audit 的 `after_snapshot` 加：

```json
"password_changed": true | false
```

- `input.password.is_some()` → true；沒有提供密碼 → false。
- 只改名字固定回 false（選擇「總是帶旗標」，唔採用省略），令查詢語意一致。
- 密碼＋其他欄位同時改 → true。
- 不記錄明文、`password_hash` 或任何憑證材料；失敗嘗試在 repository／守衛階段已返回，不會產生成功審計行。

### 測試

`crates/lt-api/tests/techdebt_authz.rs:1402`  
`m08_f01_employee_update_password_flag_and_denied_attempt`

依次做三次成功更新：只改名字、只改密碼、密碼＋角色／名稱；再做一次非 Super Admin 接管失敗嘗試。

### 一次性隔離庫實際 SQL 結果

```text
F01_AUDIT_ROWS count=3 rows=[
  ("identity.employee.updated",
    before={name:"N5 Audit Target",role:"N5 Audit Staff",...},
    after={name:"N5 Audit Name Only",password_changed:Bool(false),role:"N5 Audit Staff",...}),
  ("identity.employee.updated",
    before={name:"N5 Audit Name Only",role:"N5 Audit Staff",...},
    after={name:"N5 Audit Name Only",password_changed:Bool(true),role:"N5 Audit Staff",...}),
  ("identity.employee.updated",
    before={name:"N5 Audit Name Only",role:"N5 Audit Staff",...},
    after={name:"N5 Audit Role And Password",password_changed:Bool(true),role:"N5 Audit Stock",...})
]
N5_AUDIT_DENIED status=403 Forbidden body={"code":"AUTH_SCOPE_DENIED",...}
```

斷言：`rows.len()==3`、旗標順序 `[false,true,true]`、before／after 非 null、沒有 `password_hash`；被拒攻擊後仍只有原本三行，沒有第四行成功審計。

TDD 紅時第一行 `password_changed` 為 `Null`，而測試要求 `false`，證明舊實際 payload 無法分辨；修正後三種情況均可分辨。

## 2. F-03 — 未知 role_id 明確 422

### 改動

- `crates/lt-identity/src/repository.rs:270-288`：`role_assignment_metadata` 改回傳 `Option<(is_system, permission_codes)>`，只有角色真正存在才回 `Some`。
- `crates/lt-api/src/routes/identity.rs:137-143`：非 Super Admin 守衛遇到 `None` 直接 `IdentityError::Validation("角色不存在或已停用")` → **422 `VALIDATION_ERROR`**，不再依賴空權限碼集分支或後續寫入階段。
- 合法存在但 caller 不可授的角色仍走 N-2／N-4 權限子集檢查 → **403 `AUTH_SCOPE_DENIED`**，兩者明確分開。
- Super Admin 的未知 role 仍由 repository 的 `validate_scopes` 回同一 422，沒有第二套語意。

### 測試與實際輸出

`crates/lt-api/tests/techdebt_authz.rs:1583`  
`m02_f03_unknown_role_id_is_422_and_unassignable_role_is_403`

```text
F03_UNKNOWN_ROLE_PUT status=422 Unprocessable Entity body={"code":"VALIDATION_ERROR","message":"角色不存在或已停用",...} before=<三表> after=<逐值相同>
F03_UNKNOWN_ROLE_POST status=422 Unprocessable Entity body={"code":"VALIDATION_ERROR","message":"角色不存在或已停用",...} before=<三表> after=<逐值相同>
F03_LEGAL_UNASSIGNABLE_ROLE status=403 Forbidden body={"code":"AUTH_SCOPE_DENIED","message":"不可授出你未持有的權限碼：stock:adjust",...} before=<三表> after=<逐值相同>
```

三種請求都以 `users`／`employee_roles`／`role_permissions` snapshot 驗證零變更。此 codebase 在加測試前的實際輸出已為 422；今次改動把保證前移到守衛並明確區分「不存在」與「非系統零權限角色」，避免日後空集分支再把 unknown 錯標為授權問題。

## 3. F-02 — 明確判定：現行設計允許，不是漏洞

`docs/system-design.md:12` 定義「**單組織多門店自託管優先，每間企業獨立實例部署**」，不是多租戶共庫。由此判定：

- **Super Admin 是實例全域角色**，可以管理實例內任何 `organization_id` 的員工；因此 Super Admin 跨 `organization_id` 更新員工是設計允許。
- 測試或人手在同一 DB 加第二個 `organizations` row，不代表產品支援多租戶；目前沒有 tenant isolation 契約可被這行為違反。
- 非 Super Admin 仍受權限碼、受保護帳號及 Scope 限制。
- 若將來正式支援多組織共庫，必須先加入 tenant 邊界及 `organization_id` 檢查。

已新增 `crates/lt-identity/README.md` 寫明上述邊界；F-02 不改行為，也不需要新增授權測試。

## 4. 回歸與最終驗證

### 4.1 fmt／clippy

```text
cargo fmt --all --check → exit 0，0 bytes
cargo clippy --workspace --all-targets -- -D warnings
  Finished `dev` profile ... in 3.52s
  exit 0，0 error／0 warning
cargo clippy -p lt-api --features ee --all-targets -- -D warnings
  Finished `dev` profile ... in 2.34s
  exit 0，0 error／0 warning
```

### 4.2 CE 全量逐 binary（逐條前台，第 1 次／上限 3 次）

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
| `techdebt_authz` | 12 / 0 |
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
| **總計** | **245 / 0** |

### 4.3 EE 全量逐 binary（另一條獨立前台命令）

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
| `techdebt_authz` | 13 / 0 |
| `lt-api doc-tests` | 0 / 0 |
| **總計** | **203 / 0** |

### 4.4 OpenAPI／前端

```text
cargo run -q -p lt-api --bin gen-openapi -- /tmp/techdebt-authz-fix4-evidence/openapi-regen.json
GEN_EXIT=0
diff → DIFF_EXIT=0，0 bytes
Redocly：validated in 82ms；Woohoo! Your API description is valid.；8 個既有 warnings；exit 0
```

`package-lock.json` 與 baseline `cmp` exit 0，免 `npm ci`：

```text
npm run typecheck → exit 0
npm run lint → exit 0
CI=1 npm test < /dev/null → # tests 25 / # pass 25 / # fail 0
npm run build → 35 modules transformed，✓ built in 83ms，exit 0
```

### 4.5 禁區／migration

以 checkpoint `700519485627ebc95bf9d1a49d11ee8381bc313b` 逐位元組比較：

```text
forbidden.diff：0 bytes
migrations.diff：0 bytes
```

`docs/**`、`prototype/**`、根 `README.md`／`ENGINEERING.md`、根 compose、`.env.example`、`guides/**`、`pos-terminal/**`、`infra/**`、`.github/**`、`docker/**` 全零差異；既有 0001／0002／0003 migration byte-identical，沒有需要 0004。

本輪差異只有：

```text
crates/lt-api/src/routes/identity.rs
crates/lt-api/tests/techdebt_authz.rs
crates/lt-identity/README.md（新，F-02 說明）
crates/lt-identity/src/repository.rs
reports/TECHDEBT-authz-fix4.md（新，本報告）
```

## 5. 未做／殘留風險

- F-02 沒有把單實例全域 Super Admin 改成 tenant 限制；這是明確設計判斷而非遺漏。正式支援多組織共庫前必須另開設計與隔離工作。
- `password_changed=true` 表示請求帶了新密碼；即使 client 重送相同明文，Argon2 亦會重新產生 salt，因此仍視為一次憑證更新。旗標不透露密碼是否與舊值相同。
- F-03 在本輪測試前的實際行為已是 422；改動屬守衛位置與型別明確化，沒有假稱從 403 轉 422 的行為差異。
- 一次性 probe DB 已 drop；全量測試逐條前台各跑 1 次，所有指令均少於 10 分鐘。
