# TECHDEBT-authz-fix2 — N-4 角色指派提權封堵＋LOW-R6 status 驗證

日期：2026-12-29  
範圍：N-4（建立／更新員工的角色指派）及 LOW-R6（catalog／identity 未知 `status`）。  
基線：上一輪 CE 238／EE 195；本輪新增 4 個測試，最終 **CE 242／EE 199，0 failed**。  
沒有 `git add/commit/push/stash`、沒有刪除 repo 檔案、沒有跑根 `docker compose`。

## 1. N-4 — 所有員工角色指派都受 caller 權限子集限制

### 1.1 實作

- `crates/lt-identity/src/repository.rs:270-281`：新增 `role_permission_codes`，只讀目標角色的權限碼；未知／停用角色仍交給既有 `validate_scopes` 產生原本的 422，不改其錯誤語意。
- `crates/lt-api/src/routes/identity.rs:126-136`：新增 `ensure_assigned_role_in_caller_permissions`，非 Super Admin 要求「目標角色權限碼 ⊆ caller 權限碼」；超集以 `AUTH_SCOPE_DENIED` 回 403，訊息列出超出碼。
- `crates/lt-api/src/routes/identity.rs:138-145`：**POST 建立員工**先檢查 `role_id`，再檢查門店／倉庫 Scope。
- `crates/lt-api/src/routes/identity.rs:147-155`：**PUT 更新員工**先檢查目標員工現有 Scope（N-1），再檢查新 `role_id`，最後檢查新 Scope；即使 `role_id` 沒有變，也會檢查，不給「同角色多欄更新」繞過。
- Super Admin 沿用 N-2 的明確豁免；建立／更新角色的 N-2 守衛保持不變。

### 1.2 新測試

1. `crates/lt-api/tests/techdebt_authz.rs:680`  
   `m02_n4_self_role_escalation_is_denied_and_receipt_stays_denied`
   - 受限 manager 只有 `identity:manage`，新強角色額外有 `stock:adjust`。
   - 提權前收貨 403；PUT 自己到新強角色後，`users`／`employee_roles`／`role_permissions` 三表 before==after；同一 token 再收貨仍 403，`stock_ledger=0`。
2. `crates/lt-api/tests/techdebt_authz.rs:769`  
   `m02_n4_every_employee_role_assignment_side_path_is_guarded`
   - PUT 多欄＋新強角色、未變更的強角色、建立員工直接帶強角色、真第二組織 employee id：全部 403 且三表不變。
   - PATCH 未註冊：405 `METHOD_NOT_ALLOWED`，同樣三表不變；沒有為攻擊面新增 PATCH route。
   - 子集角色 PUT／POST：200／201；Super Admin 強角色 PUT／POST：200／201。

### 1.3 端到端反證實際輸出

指令：

```sh
TEST_DATABASE_URL=... cargo test -p lt-api --test techdebt_authz --no-fail-fast -- --nocapture
```

```text
N4_RECEIPT_BEFORE status=403 Forbidden body={"code":"AUTH_SCOPE_DENIED","message":"缺少權限碼 stock:adjust，請聯絡管理員調整角色",...}
N4_SELF_ESCALATION status=403 Forbidden body={"code":"AUTH_SCOPE_DENIED","message":"不可授出你未持有的權限碼：stock:adjust",...}
N4_RECEIPT_AFTER_ATTACK status=403 Forbidden body={"code":"AUTH_SCOPE_DENIED","message":"缺少權限碼 stock:adjust，請聯絡管理員調整角色",...} ledger_count=0
```

主個案的實際三表 SQL snapshot（`updated_at` 亦包括在 `users`，防止只比對 role 欄漏掉其他寫入）：

```json
before={
  "employee_roles":[
    ["3715627c-1f47-4321-b8f1-732752b2491f","5091b7da-6763-4dee-a7d2-8c1125e89255"],
    ["f0792d2d-6898-4c31-a818-acb9032d90fc","7977fb0e-25e3-4b9e-97de-fc877f5f0416"]
  ],
  "role_permissions":[
    ["1a28c068-e2af-4a4b-a3cc-e8184284ae9a","identity:manage"],
    ["1a28c068-e2af-4a4b-a3cc-e8184284ae9a","stock:adjust"],
    ["7977fb0e-25e3-4b9e-97de-fc877f5f0416","identity:manage"]
  ],
  "users":[
    ["3715627c-1f47-4321-b8f1-732752b2491f","aef1aefa-f6a7-48ca-b942-45d6beb837ea","陳大文","admin@lemon.test","Super Admin",true,"2026-12-29 01:45:28.427282+00"],
    ["f0792d2d-6898-4c31-a818-acb9032d90fc","aef1aefa-f6a7-48ca-b942-45d6beb837ea","n4-manager@lemon.test","n4-manager@lemon.test","N4 受限管理員",true,"2026-12-29 01:45:29.196541+00"]
  ]
}
after=<與 before 逐值完全相同>
```

TDD 紅時，相同攻擊是 `200 OK`，`employee_roles` 由受限 role 改為強 role、`users.role` 改名，然後 `N4_RECEIPT_AFTER_ATTACK status=201 Created ... ledger_count=1`；因此測試確實能抓到 reviewer 的完整提權鏈，不是只驗單一 response code。

### 1.4 所有側面路徑實際輸出

以下由實際 log 逐行抽出；`sql_before_after_equal=True` 代表三份 SQL snapshot 完全相同：

```text
N4_PATCH_UNREGISTERED status=405 Method Not Allowed sql_before_after_equal=True
N4_PUT_MULTI_FIELD_NEW_STRONG_ROLE status=403 Forbidden sql_before_after_equal=True
N4_PUT_UNCHANGED_STRONG_ROLE status=403 Forbidden sql_before_after_equal=True
N4_CREATE_WITH_STRONG_ROLE status=403 Forbidden sql_before_after_equal=True
N4_CROSS_ORGANIZATION_EMPLOYEE status=403 Forbidden sql_before_after_equal=True
N4_SUBSET_UPDATE status=200 OK
N4_SUBSET_CREATE status=201 Created
N4_SUPER_UPDATE status=200 OK
N4_SUPER_CREATE status=201
```

跨組織個案不是用隨機 UUID 冒充：測試真的以 SQL 插入第二個 `organizations`、其 `roles`／`role_permissions`、`users` 及 `employee_roles`，再由受限 manager PUT 該 employee id。

### 1.5 `lt-identity` 角色／權限／Scope 寫入全掃描

| 端點／入口 | caller 可設定內容 | 檢查位置與結論 |
|---|---|---|
| `POST /api/v1/identity/employees` | `role_id`、`store_ids`、`warehouse_ids` | `routes/identity.rs:138-145`：**新 N-4 角色子集**＋既有 Scope 白名單；測試 POST 強角色 403、子集 201 |
| `PUT /api/v1/identity/employees/{id}` | 同上，多欄可同時改 | `routes/identity.rs:147-155`：N-1 目標 Scope＋**新 N-4**＋新 Scope；自我／他人／同強角色／跨組織全部覆蓋 |
| `PATCH /api/v1/identity/employees/{id}` | 無註冊 operation | 全域 405 fallback；實測零變更，不存在另一條角色寫入路徑 |
| `POST /api/v1/identity/roles` | `permissions` | `routes/identity.rs:118-123`：既有 N-2 子集守衛；N-2 測試仍綠 |
| `PUT /api/v1/identity/roles/{id}` | `permissions` | `routes/identity.rs:417-419`：既有 N-2 子集守衛；系統角色保護不變 |
| `DELETE /api/v1/identity/roles/{id}` | 不設定權限，只刪角色 | `repository.rs:255-281`：系統角色及使用中角色保護；不是提權入口 |
| `DELETE /api/v1/identity/employees/{id}` | 不改 `role_id`，只停用 | `routes/identity.rs:158-163`：N-1 Scope 子集；不是角色指派入口 |
| `POST /api/v1/identity/stores` | 無 role／permission／scope 輸入 | 中央 `identity:manage`；無角色提權面 |
| `PUT /api/v1/identity/stores/{id}` | `default_pos_warehouse_id` | `routes/identity.rs:166-176`：目標門店＋預設倉庫 Scope 檢查 |
| `POST /api/v1/identity/warehouses` | `store_id` | `routes/identity.rs:187-192`：門店 Scope 檢查 |
| `PUT /api/v1/identity/warehouses/{id}` | `store_id` | `routes/identity.rs:195-202`：目標倉庫＋新門店 Scope 檢查 |
| `DELETE /api/v1/identity/stores/{id}`／`warehouses/{id}` | 無角色輸入 | `routes/identity.rs:179-184,205-210`：各自 Scope 檢查 |
| `POST /api/v1/setup` | 無 `role_id`／權限碼輸入 | 首次初始化由系統建立 Super Admin，不是已認證 caller 自選角色；公開 setup lock 不變 |
| login／refresh／ExternalAuthProviderStub | 無角色輸入 | 只映射已有 `user_id`；角色與 Scope 仍由 DB 載入，不能由 request 自選 |
| `ensure_baseline` | 無 caller 輸入 | 只補系統 Super Admin role／指派給 DB 已標記 `is_super_admin` 的帳號；屬系統 baseline，不是 API 提權路徑 |

**結論**：caller 可設定 `role_id` 的 API 只有建立／更新員工，兩者都已加同一道檢查；可設定角色權限碼的建立／更新角色則由 N-2 覆蓋，沒有只補單一端點。

## 2. LOW-R6 — 未知 `status` 統一 422

選 **422 `VALIDATION_ERROR`**：這是欄位值驗證失敗，沿用現有統一四欄錯誤信封；catalog 三個 list operation 本來已宣告 422，identity 四個 list operation 今輪補上同一宣告。合法 `active`／`inactive`／`all` 行為不變。

### 2.1 實作

- `crates/lt-identity/src/models.rs:43-53`：`ListQuery::validate` 只接受 `active`／`inactive`／`all`（或未提供）。
- `crates/lt-catalog/src/models.rs:51-61`：`CatalogListQuery::validate` 使用完全相同規則與訊息。
- `crates/lt-api/src/routes/identity.rs:229`：identity 四個 list handler 在 repository 前統一驗證；`:224` 宣告 422 ErrorEnvelope。
- `crates/lt-api/src/routes/catalog.rs:60-63`：catalog 三個 list handler 在 repository 前統一驗證；既有 422 宣告保持。

### 2.2 新測試與實際輸出

- `crates/lt-api/tests/techdebt_authz.rs:979` `m03_low_r6_catalog_unknown_status_is_explicit_422`
- `crates/lt-api/tests/techdebt_authz.rs:1043` `m02_low_r6_identity_unknown_status_is_explicit_422`

```text
LOW_R6_CATALOG_products status=422 Unprocessable Entity body={"code":"VALIDATION_ERROR","message":"未知 status：bogus；只接受 active、inactive、all",...}
LOW_R6_CATALOG_clients status=422 Unprocessable Entity body={"code":"VALIDATION_ERROR","message":"未知 status：bogus；只接受 active、inactive、all",...}
LOW_R6_CATALOG_custom-fields status=422 Unprocessable Entity body={"code":"VALIDATION_ERROR","message":"未知 status：bogus；只接受 active、inactive、all",...}
LOW_R6_IDENTITY_employees status=422 Unprocessable Entity body={"code":"VALIDATION_ERROR","message":"未知 status：bogus；只接受 active、inactive、all",...}
LOW_R6_IDENTITY_roles status=422 Unprocessable Entity body={"code":"VALIDATION_ERROR","message":"未知 status：bogus；只接受 active、inactive、all",...}
LOW_R6_IDENTITY_stores status=422 Unprocessable Entity body={"code":"VALIDATION_ERROR","message":"未知 status：bogus；只接受 active、inactive、all",...}
LOW_R6_IDENTITY_warehouses status=422 Unprocessable Entity body={"code":"VALIDATION_ERROR","message":"未知 status：bogus；只接受 active、inactive、all",...}
LOW_R6_CATALOG_ALL status=200 OK total=1
LOW_R6_IDENTITY_ALL status=200 OK total=2
```

OpenAPI parse 實際結果：catalog `products`／`clients`／`custom-fields` 及 identity `employees`／`roles`／`stores`／`warehouses` 的 GET responses 全部為 `['200','401','403','422']`，422 都有 `application/json` ErrorEnvelope。

## 3. TDD／回歸證據

### 3.1 先紅後綠

改實作前，9 個測試中 4 個新測試全紅：

```text
N4_SELF_ESCALATION status=200 OK ...（role 被改成強角色）
N4_RECEIPT_AFTER_ATTACK status=201 Created ... ledger_count=1
N4_PUT_MULTI_FIELD_NEW_STRONG_ROLE status=200 OK ...（三表被改）
LOW_R6_CATALOG_products status=200 OK ... total=0
LOW_R6_IDENTITY_employees status=200 OK ... total=1
test result: FAILED. 5 passed; 4 failed; 0 ignored
FIX2_TDD_RED_EXIT=101
```

修正後：

```text
test m02_n4_self_role_escalation_is_denied_and_receipt_stays_denied ... ok
test m02_n4_every_employee_role_assignment_side_path_is_guarded ... ok
test m03_low_r6_catalog_unknown_status_is_explicit_422 ... ok
test m02_low_r6_identity_unknown_status_is_explicit_422 ... ok
test result: ok. 9 passed; 0 failed; 0 ignored
```

第一次綠燈迭代發現舊 N-1 fixture 的員工角色含 caller 未持有的 `product:read`，被新 N-4 正確拒絕；只把該 fixture 的角色改為 caller 持有的 `identity:manage`（`techdebt_authz.rs:207`），N-1 的 Scope 超集 403、嚴格子集／相等 200 等斷言全部保留，沒有刪減或放寬舊斷言。

### 3.2 修改前後

| 範圍 | 修改前 | 修改後 |
|---|---:|---:|
| `techdebt_authz` | 5 / 0 | 9 / 0 |
| `m00_us_002` | 9 / 0 | 9 / 0 |
| `m00_us_003` | 12 / 0 | 12 / 0 |
| CE 全量 | 238 / 0 | **242 / 0** |
| EE 全量 | 195 / 0 | **199 / 0** |

## 4. 最終驗證

### 4.1 fmt／clippy

```text
cargo fmt --all --check → exit 0，0 bytes
cargo clippy --workspace --all-targets -- -D warnings
  Checking lt-api ...
  Finished `dev` profile ... in 4.20s
  exit 0，0 error／0 warning
cargo clippy -p lt-api --features ee --all-targets -- -D warnings
  Checking lt-api ...
  Finished `dev` profile ... in 3.21s
  exit 0，0 error／0 warning
```

### 4.2 CE 全量逐 binary（第 1 次／上限 3 次）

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
| `techdebt_authz` | 9 / 0 |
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
| **總計** | **242 / 0** |

### 4.3 EE 全量逐 binary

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
| `techdebt_authz` | 9 / 0 |
| `lt-api doc-tests` | 0 / 0 |
| **總計** | **199 / 0** |

### 4.4 OpenAPI

```text
cargo run -q -p lt-api --bin gen-openapi -- /tmp/techdebt-authz-fix2-evidence/openapi-regen.json
wrote /tmp/techdebt-authz-fix2-evidence/openapi-regen.json
GEN_EXIT=0
diff -u openapi/openapi.json /tmp/.../openapi-regen.json → DIFF_EXIT=0，0 bytes
npx --yes @redocly/cli@2 lint openapi/openapi.json
openapi/openapi.json: validated in 70ms
Woohoo! Your API description is valid. 🎉
You have 8 warnings.
REDOCLY_EXIT=0
```

8 個均為既有非阻塞 warning；本輪新增／改動 operation 的 422 宣告見 §2.2。

### 4.5 前端

`package-lock.json` 與本輪 baseline `cmp` exit 0，所以依派工不需重跑 `npm ci`；實跑：

```text
npm run typecheck → exit 0
npm run lint → exit 0
CI=1 npm test < /dev/null → # tests 25 / # pass 25 / # fail 0
npm run build → 35 modules transformed，✓ built in 86ms，exit 0
```

### 4.6 禁區／migration

以本輪開始 checkpoint `1f160d9304f1246bd0fb9feb367cc544c5e1f13d` 解出 baseline 逐位元組比較：

```text
forbidden.diff：0 bytes
migrations.diff：0 bytes
```

覆蓋 `docs/**`、`prototype/**`、`README.md`、`ENGINEERING.md`、根 compose、`.env.example`、`guides/**`、`pos-terminal/**`、`infra/**`、`.github/**`、`docker/**` 及全部 `crates/*/migrations`。

本輪差異只有：

```text
crates/lt-api/src/routes/catalog.rs
crates/lt-api/src/routes/identity.rs
crates/lt-api/tests/techdebt_authz.rs
crates/lt-catalog/src/models.rs
crates/lt-identity/src/models.rs
crates/lt-identity/src/repository.rs
openapi/openapi.json
reports/TECHDEBT-authz-fix2.md（新，本報告）
```

## 5. 殘留／限制

- N-4 與 N-2 都是 API 邊界守衛；未來新增內部角色指派入口時必須重用 `ensure_assigned_role_in_caller_permissions`，不能繞過 AuthContext 直接呼叫 repository。
- 角色權限讀取與員工寫入不是跨 request 的全局鎖；本任務封住 HTTP 可重現提權鏈，沒有改變既有 transaction 架構或引入新的分散式鎖。
- 沒有前端 code 改動或瀏覽器 E2E；前端以 typecheck／lint／25 測試／build 驗證。
- 全量 `cargo test --workspace` 只跑 1 次；所有指令均在 10 分鐘內完成，沒有超時放棄項。
