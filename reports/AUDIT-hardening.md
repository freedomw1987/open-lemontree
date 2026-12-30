# TD-A1／TD-A2 — identity 審計完整性硬化

日期：2026-12-29  
工作目錄：`/Users/apple/orca/workspaces/open-lemontree/audit-hardening`  
測試資料庫：既有 PostgreSQL container 上的獨立 `lt_test_<uuid>` schema；沒有跑根 `docker compose`、沒有改 live 帳號。

## 0. 結果

- **TD-A1 完成**：`identity.rs` 全部 **12 個寫入端點**（role／employee／store／warehouse 各 create／update／delete）均用既有 `crate::audit::event` + `record_in_transaction`，業務與審計共用同一 transaction；審計失敗會整體 rollback。
- **TD-A2 完成**：update／delete 的 before snapshot 均在 transaction 內先以 `SELECT … FOR UPDATE` 鎖定目標列，再在同一 `PgConnection` 讀取、寫入及審計。
- 新增 **14 個探針**：12 個端點各自驗證審計行、before／after、secret 掃描；1 個覆蓋全部 12 路 rollback；1 個真實 PostgreSQL 交錯更新證明 before 是實際被覆寫版本。
- TDD：**2 passed／12 failed（紅）→ 14 passed／0 failed（綠）**。TD-A2 mutation：**紅 → 還原 SHA-256 完全一致 → 綠**。
- 回歸：CE **252/0**（baseline 251，無倒退）、EE **225/0**（baseline 211，無倒退）；fmt、CE／EE clippy、OpenAPI diff 0、Redocly、前端 typecheck／lint／**25/25** 全過。

## 1. TD-A1 全端點對帳

「修前」是本任務開始時狀態；「修後」每一行都有真實 EE DB 測試。行號為最終 `crates/lt-api/src/routes/identity.rs` 的 event／action 位置。

| Method／端點 | 檔案行 | 修前審計 | 修後 event | 修後 |
|---|---:|---|---|---|
| POST `/api/v1/identity/employees` | `:440` | 無 | `identity.employee.created` | 有，同 tx |
| POST `/api/v1/identity/roles` | `:451` | 無 | `identity.role.created` | 有，同 tx |
| POST `/api/v1/identity/stores` | `:462` | 無 | `identity.store.created` | 有，同 tx |
| POST `/api/v1/identity/warehouses` | `:473` | 無 | `identity.warehouse.created` | 有，同 tx |
| PUT `/api/v1/identity/employees/{id}` | `:569` | **有** | `identity.employee.updated` | 保留；before 改為 tx 內 row-lock 讀 |
| PUT `/api/v1/identity/roles/{id}` | `:639` | **有** | `identity.role.updated` | 保留；before 改為 tx 內 row-lock 讀 |
| PUT `/api/v1/identity/stores/{id}` | `:669` | 無 | `identity.store.updated` | 有，同 tx |
| PUT `/api/v1/identity/warehouses/{id}` | `:681` | 無 | `identity.warehouse.updated` | 有，同 tx |
| DELETE `/api/v1/identity/employees/{id}` | `:727` | 無 | `identity.employee.deleted` | 有，同 tx；保留停用前完整 snapshot |
| DELETE `/api/v1/identity/roles/{id}` | `:737` | 無 | `identity.role.deleted` | 有，同 tx；保留硬刪前完整 snapshot |
| DELETE `/api/v1/identity/stores/{id}` | `:747` | 無 | `identity.store.deleted` | 有，同 tx；保留停用前完整 snapshot |
| DELETE `/api/v1/identity/warehouses/{id}` | `:757` | 無 | `identity.warehouse.deleted` | 有，同 tx；保留停用前完整 snapshot |

相關 repository 沒有其他未被 route 覆蓋的 identity 寫入入口：role `:187/:209/:256`、employee `:450/:483`、store `:852`、warehouse `:991` 及對應 update／deactivate 均由上述 12 條 route 呼叫，且不再自行 commit。employee 的角色指派、store／warehouse scope 變更本就走 `PUT /employees/{id}`，由 `identity.employee.updated` 的完整 before／after（含 `role_id`、`store_ids`、`warehouse_ids`）覆蓋。

### Snapshot 規則

- create：before=`{}`，after=新建 model 完整 snapshot。
- update：before=tx 內鎖定後的完整 model，after=更新後 model；employee 保留既有 `password_changed` boolean flag。
- delete：before=刪除／停用前完整 model，after=`{}`。
- 所有 snapshot 來自對外 model，沒有 serialize `CreateEmployee`／`UpdateEmployee`，因此明文 password 無路進入；亦無 `password_hash`、refresh token、token hash、secret 或 Argon2 字串。

## 2. 實作位置

- `crates/lt-api/src/routes/identity.rs`
  - `commit_audited`：同一 tx 先 `record_in_transaction`，成功才 commit；失敗直接 return，tx drop rollback。
  - create／update／delete macro 全部接入 event；update／delete 使用 `get_*_for_update`。
  - `update_employee`、`update_role` 的 before 讀取由 pool／tx 外移到 tx 內。
- `crates/lt-identity/src/repository.rs`
  - CRUD 改為接收呼叫方 transaction，不再自行 commit。
  - 新增 `get_role_for_update`、`get_employee_for_update`、`get_store_for_update`、`get_warehouse_for_update`。
  - 後續讀取使用同一 `PgConnection`；repository 寫入亦加 row-lock 防線。
- `crates/lt-enterprise/migrations/0004_identity_write_audit.sql`（**新檔**）
  - `append_audit_log` allowlist 加入 10 個新 action，保留原 `identity.*.updated`。
  - 加入 store／warehouse entity-org 驗證及 definer SELECT grant。
  - role 硬刪後無法再查 roles row，因此 `identity.role.deleted` 以 `before_snapshot.id == entity_id` 驗證被刪實體；其他 delete 為 soft delete，仍執行實體-org 檢查。
- `crates/lt-enterprise/src/lib.rs`：註冊 migration version 4。
- `crates/lt-enterprise/README.md`：更新已接事件表。
- 兩個 diagnostics 測試的 enterprise migration version 預期由 3 改為 4。

## 3. TDD 紅 → 綠

### 3.1 修改實作前（紅）

指令：

```sh
export TEST_DATABASE_URL=postgres://lemon:***@127.0.0.1:5433/lemon
cargo test -p lt-api --features ee --test audit_hardening --no-fail-fast -- --test-threads=1
```

結果：**2 passed／12 failed**。

```text
ROLE_CREATE status=201 Created ... business_changed=true audit_before=0 audit_after=0
expected 500, actual 201

identity.employee.created 必須恰好一行審計：[]  left: 0, right: 1
identity.employee.deleted ... []
identity.role.created ... []
identity.role.deleted ... []
identity.store.created|updated|deleted ... []
identity.warehouse.created|updated|deleted ... []

TD_A2_CONCURRENCY before_name=TD-A2 initial
expected_before=TD-A2 actual overwritten
left: String("TD-A2 initial"), right: "TD-A2 actual overwritten"
test result: FAILED. 2 passed; 12 failed
```

### 3.2 修改後（綠）

同一 binary、同一組探針：

```text
running 14 tests
td_a1_audit_failure_rolls_back_every_identity_write ... ok
td_a1_employee_create_writes_safe_before_after_audit ... ok
td_a1_employee_delete_writes_safe_before_after_audit ... ok
td_a1_employee_update_writes_safe_before_after_audit ... ok
td_a1_role_create_writes_safe_before_after_audit ... ok
td_a1_role_delete_writes_safe_before_after_audit ... ok
td_a1_role_update_writes_safe_before_after_audit ... ok
td_a1_store_create_writes_safe_before_after_audit ... ok
td_a1_store_delete_writes_safe_before_after_audit ... ok
td_a1_store_update_writes_safe_before_after_audit ... ok
td_a1_warehouse_create_writes_safe_before_after_audit ... ok
td_a1_warehouse_delete_writes_safe_before_after_audit ... ok
td_a1_warehouse_update_writes_safe_before_after_audit ... ok
td_a2_role_before_snapshot_is_the_row_version_actually_overwritten ... ok
test result: ok. 14 passed; 0 failed
```

## 4. 實際 SQL 輸出（12 端點）

測試真正執行：

```sql
select before_snapshot,after_snapshot
from audit_logs
where action=$1 and entity_id=$2;
```

以下為 `--nocapture` 原始輸出；每個 action 恰好一行。四類敏感命中均為 **0**：`password_hash`、token、Argon2、測試明文密碼。

```text
AUDIT_SQL action=identity.employee.created entity_id=f6ee7885-5318-4b2a-b7b1-d0a9d7568434 before={} after={"email":"td-a1-employee-create@lemon.test","id":"f6ee7885-5318-4b2a-b7b1-d0a9d7568434","is_active":true,"name":"TD-A1 employee","role":"TD-A1 employee create role","role_id":"e2207713-0073-4553-8a8e-a0950c00d806","store_ids":[],"warehouse_ids":[]} password_hash_hits=0 token_hits=0 argon2_hits=0 plaintext_hits=0
AUDIT_SQL action=identity.employee.deleted entity_id=b1831a97-2970-49cc-b69c-adca3cd9ad81 before={"email":"td-a1-employee-delete@lemon.test","id":"b1831a97-2970-49cc-b69c-adca3cd9ad81","is_active":true,"name":"TD-A1 employee","role":"TD-A1 employee delete role","role_id":"258396f1-a20c-416a-922a-11dd638f2491","store_ids":[],"warehouse_ids":[]} after={} password_hash_hits=0 token_hits=0 argon2_hits=0 plaintext_hits=0
AUDIT_SQL action=identity.employee.updated entity_id=54e9e900-2331-46d5-8798-2659fdedf142 before={"email":"td-a1-employee-update@lemon.test","id":"54e9e900-2331-46d5-8798-2659fdedf142","is_active":true,"name":"TD-A1 employee","role":"TD-A1 employee update role","role_id":"15c3848e-2ff2-464a-b56b-d63140d71746","store_ids":[],"warehouse_ids":[]} after={"email":"td-a1-employee-update@lemon.test","id":"54e9e900-2331-46d5-8798-2659fdedf142","is_active":true,"name":"TD-A1 employee after","password_changed":false,"role":"TD-A1 employee update role","role_id":"15c3848e-2ff2-464a-b56b-d63140d71746","store_ids":[],"warehouse_ids":[]} password_hash_hits=0 token_hits=0 argon2_hits=0 plaintext_hits=0
AUDIT_SQL action=identity.role.created entity_id=1e01f9b3-6ae6-433f-afde-62a04c50130c before={} after={"description":"TD-A1 role","employee_count":0,"id":"1e01f9b3-6ae6-433f-afde-62a04c50130c","is_active":true,"is_system":false,"name":"TD-A1 role create","permissions":["product:read"]} password_hash_hits=0 token_hits=0 argon2_hits=0 plaintext_hits=0
AUDIT_SQL action=identity.role.deleted entity_id=56e12d0e-428d-4818-b1d9-55bc29eafc25 before={"description":"TD-A1 role","employee_count":0,"id":"56e12d0e-428d-4818-b1d9-55bc29eafc25","is_active":true,"is_system":false,"name":"TD-A1 role delete","permissions":["product:read"]} after={} password_hash_hits=0 token_hits=0 argon2_hits=0 plaintext_hits=0
AUDIT_SQL action=identity.role.updated entity_id=3d1c52ed-38ab-413f-8ee8-2dd441258c1f before={"description":"TD-A1 role","employee_count":0,"id":"3d1c52ed-38ab-413f-8ee8-2dd441258c1f","is_active":true,"is_system":false,"name":"TD-A1 role before","permissions":["product:read"]} after={"description":"changed","employee_count":0,"id":"3d1c52ed-38ab-413f-8ee8-2dd441258c1f","is_active":true,"is_system":false,"name":"TD-A1 role after","permissions":["product:read","product:write"]} password_hash_hits=0 token_hits=0 argon2_hits=0 plaintext_hits=0
AUDIT_SQL action=identity.store.created entity_id=a6520328-b417-441d-adcf-df0780a386bc before={} after={"code":"TDC","default_pos_warehouse_id":null,"id":"a6520328-b417-441d-adcf-df0780a386bc","is_active":true,"name":"TD-A1 store"} password_hash_hits=0 token_hits=0 argon2_hits=0 plaintext_hits=0
AUDIT_SQL action=identity.store.deleted entity_id=7aa97e21-abe4-47a8-bad8-de6709d8bbdf before={"code":"TDD","default_pos_warehouse_id":null,"id":"7aa97e21-abe4-47a8-bad8-de6709d8bbdf","is_active":true,"name":"TD-A1 store"} after={} password_hash_hits=0 token_hits=0 argon2_hits=0 plaintext_hits=0
AUDIT_SQL action=identity.store.updated entity_id=8ec5a686-6281-4089-8216-b57560ffceab before={"code":"TDU","default_pos_warehouse_id":null,"id":"8ec5a686-6281-4089-8216-b57560ffceab","is_active":true,"name":"TD-A1 store"} after={"code":"TDU","default_pos_warehouse_id":null,"id":"8ec5a686-6281-4089-8216-b57560ffceab","is_active":true,"name":"TD-A1 store after"} password_hash_hits=0 token_hits=0 argon2_hits=0 plaintext_hits=0
AUDIT_SQL action=identity.warehouse.created entity_id=4d0857e9-aab5-4796-bc33-1274e721a671 before={} after={"allow_negative_stock":false,"code":"WHC","id":"4d0857e9-aab5-4796-bc33-1274e721a671","is_active":true,"is_default":false,"name":"TD-A1 warehouse","store_id":"0fb46f85-8517-4da8-80a3-11504570203f"} password_hash_hits=0 token_hits=0 argon2_hits=0 plaintext_hits=0
AUDIT_SQL action=identity.warehouse.deleted entity_id=707c859a-d83d-4755-8ce9-bb1665dc830a before={"allow_negative_stock":false,"code":"WHD","id":"707c859a-d83d-4755-8ce9-bb1665dc830a","is_active":true,"is_default":false,"name":"TD-A1 warehouse","store_id":"6081d73a-0534-4eb9-800f-3d8c188fe42e"} after={} password_hash_hits=0 token_hits=0 argon2_hits=0 plaintext_hits=0
AUDIT_SQL action=identity.warehouse.updated entity_id=c3832d0e-6faa-461d-9347-df60a880bd68 before={"allow_negative_stock":false,"code":"WHU","id":"c3832d0e-6faa-461d-9347-df60a880bd68","is_active":true,"is_default":false,"name":"TD-A1 warehouse","store_id":"72d22c72-ba77-4645-852b-dee90322fb96"} after={"allow_negative_stock":true,"code":"WHU","id":"c3832d0e-6faa-461d-9347-df60a880bd68","is_active":true,"is_default":true,"name":"TD-A1 warehouse after","store_id":"72d22c72-ba77-4645-852b-dee90322fb96"} password_hash_hits=0 token_hits=0 argon2_hits=0 plaintext_hits=0
```

## 5. 審計故障反證：12 路全部零半寫入

探針：`td_a1_audit_failure_rolls_back_every_identity_write`。注入 `AsyncAuditHook::record_in_transaction` 必定失敗；每路均比對 users／employee_roles／role_permissions／roles／stores／warehouses 全表（含 `updated_at`）及 `audit_logs` 行數。

```text
TD_A1_ROLLBACK ROLE_CREATE       status=500 business_changed=false audit_before=0 audit_after=0
TD_A1_ROLLBACK ROLE_UPDATE       status=500 business_changed=false audit_before=0 audit_after=0
TD_A1_ROLLBACK ROLE_DELETE       status=500 business_changed=false audit_before=0 audit_after=0
TD_A1_ROLLBACK EMPLOYEE_CREATE   status=500 business_changed=false audit_before=0 audit_after=0
TD_A1_ROLLBACK EMPLOYEE_UPDATE   status=500 business_changed=false audit_before=0 audit_after=0
TD_A1_ROLLBACK EMPLOYEE_DELETE   status=500 business_changed=false audit_before=0 audit_after=0
TD_A1_ROLLBACK STORE_CREATE      status=500 business_changed=false audit_before=0 audit_after=0
TD_A1_ROLLBACK STORE_UPDATE      status=500 business_changed=false audit_before=0 audit_after=0
TD_A1_ROLLBACK STORE_DELETE      status=500 business_changed=false audit_before=0 audit_after=0
TD_A1_ROLLBACK WAREHOUSE_CREATE  status=500 business_changed=false audit_before=0 audit_after=0
TD_A1_ROLLBACK WAREHOUSE_UPDATE  status=500 business_changed=false audit_before=0 audit_after=0
TD_A1_ROLLBACK WAREHOUSE_DELETE  status=500 business_changed=false audit_before=0 audit_after=0
test result: ok
```

既有 fix6 真實 EE `drop function append_audit_log(jsonb)` 探針亦在 `techdebt_authz` EE **16/16** 中再次通過。

## 6. TD-A2 並發測試＋mutation

### 6.1 測試安排

探針：`td_a2_role_before_snapshot_is_the_row_version_actually_overwritten`。

1. 第二條 DB connection 對目標 role 執行 `SELECT … FOR UPDATE` 並持有 tx。
2. 啟動真實 Axum `PUT /roles/{id}`；輪詢 `pg_stat_activity`，確認 API connection 實際進入 PostgreSQL Lock queue，不靠固定 sleep 猜時序。
3. 第二條 connection 將 name 改為 `TD-A2 actual overwritten` 並 commit。
4. API 繼續更新為 `TD-A2 API after`。
5. 斷言審計 before 必須是步驟 3 的值，即**真正被 API 覆寫的版本**。

綠色實測：

```text
AUDIT_SQL action=identity.role.updated ... before={..."name":"TD-A2 actual overwritten"...} after={..."name":"TD-A2 API after"...}
TD_A2_CONCURRENCY before_name=TD-A2 actual overwritten after_name=TD-A2 API after expected_before=TD-A2 actual overwritten
test result: ok. 1 passed; 0 failed
```

### 6.2 Mutation：暫時改回 tx 外讀（必須紅）

只將 `update_role` 暫時改回 `repository::get_role(pool,id)` 在 `pool.begin()` 之前，其他代碼不變：

```text
TD_A2_CONCURRENCY before_name=TD-A2 initial after_name=TD-A2 API after expected_before=TD-A2 actual overwritten
left: String("TD-A2 initial"), right: "TD-A2 actual overwritten"
test result: FAILED. 0 passed; 1 failed; 13 filtered out
```

還原並驗證：

```text
GREEN_IDENTITY_SHA256=a8e12e9af7d1fe7f2737759c107c9ab1e66ed7757992196b137f22a8c1c44790
RESTORED_IDENTITY_SHA256=a8e12e9af7d1fe7f2737759c107c9ab1e66ed7757992196b137f22a8c1c44790
BYTE_IDENTICAL=True
```

還原後再跑同一並發探針：**1 passed／0 failed**。

## 7. Gate 2／Gate 3 與全量驗證

### 7.1 修改前 baseline

```text
cargo test -p lt-api --test techdebt_authz --no-fail-fast
→ 13 passed / 0 failed
cargo test -p lt-api --features ee --test techdebt_authz --no-fail-fast
→ 16 passed / 0 failed
```

### 7.2 修改後範圍回歸

```text
m00_us_002 CE                  9/9
techdebt_authz CE             13/13（與 baseline 相同）
techdebt_authz EE             16/16（與 baseline 相同）
audit_hardening CE             1/1（新增）
audit_hardening EE            14/14（新增）
m00_us_008 EE                  7/7
m00_us_008_review_fix3 EE      2/2
```

### 7.3 fmt／clippy

```text
cargo fmt --all --check
→ exit 0，零輸出
cargo clippy --workspace --all-targets -- -D warnings
→ Finished，0 error / 0 warning
cargo clippy -p lt-api --features ee --all-targets -- -D warnings
→ Finished，0 error / 0 warning
```

### 7.4 CE 全量（逐 binary）

指令：`cargo test --workspace --no-fail-fast`。全部 binary exit 0；合計 **252 passed／0 failed／0 ignored**（baseline 251 + 新 CE rollback 1）。

| Binary | Passed |
|---|---:|
| lt-api api | 5 |
| lt-api audit_hardening | 1 |
| lt-api d2_least_privilege | 1 |
| lt-api error_envelope | 3 |
| lt-api m00_us_001 / 002 / 003 / 004 | 8 / 9 / 12 / 18 |
| lt-api m00_us_005a / 005a_review | 25 / 18 |
| lt-api m00_us_006 / 006_review_fixes | 18 / 1 |
| lt-api m00_us_007 / 007_dispatcher_startup | 18 / 1 |
| lt-api m00_us_008_ce / 008_hardening | 1 / 6 |
| lt-api m00_us_010 / provisioning / review_fixes / shell | 14 / 2 / 10 / 1 |
| lt-api m00_us_011 / 011_review_fixes | 8 / 4 |
| lt-api server_startup / techdebt_authz | 3 / 13 |
| lt-accounting | 3 |
| lt-catalog | 3 |
| lt-core | 6 |
| lt-enterprise | 3 |
| lt-events | 4 |
| lt-foundation（lib/auth/config/setup） | 2 / 4 / 8 / 8 |
| lt-inventory | 2 |
| lt-plugins | 4 |
| lt-pos | 3 |
| lt-purchasing | 2 |
| **總計** | **252** |

### 7.5 EE 全量（逐 binary）

指令：`cargo test -p lt-api --features ee --no-fail-fast`。全部 binary exit 0；合計 **225 passed／0 failed**（baseline 211 + 新 14）。

```text
api=5 audit_hardening=14 d2=1 error_envelope=3 m00_us_001=8 m00_us_002=9
m00_us_003=12 m00_us_004=18 m00_us_005a=25 m00_us_005a_review=18
m00_us_006=18 m00_us_006_review_fixes=1 m00_us_007=18 dispatcher=1
m00_us_008=7 m00_us_008_ce=1 m00_us_008_hardening=6 review_fix3=2
m00_us_010=14 provisioning=2 review_fixes=10 shell=1 m00_us_011=8
m00_us_011_review_fixes=4 role_guard=0 server_startup=3 techdebt_authz=16
TOTAL=225 FAILED=0
```

全量 `cargo test` 本任務共用 **2 次**（CE、EE 各一），低於上限 3；全部指令前台逐條執行，無 background、無超過 10 分鐘指令。

## 8. OpenAPI／前端

```text
cargo run -q -p lt-api --bin gen-openapi -- /tmp/audit-hardening-openapi.json
→ wrote /tmp/audit-hardening-openapi.json
cmp openapi/openapi.json /tmp/audit-hardening-openapi.json
→ OPENAPI_CMP_EXIT=0
npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json
→ Woohoo! Your API description is valid.
cd web-admin && npm ci
→ added 48 packages；0 vulnerabilities
npm run typecheck → exit 0
npm run lint      → exit 0
CI=1 npm run test → tests 25 / pass 25 / fail 0
```

## 9. 禁區、migration、改檔清單

以任務開始時 **1121 檔 SHA-256 manifest** 對比（排除 `.git`、build `target`、`node_modules`）：

```text
FORBIDDEN_HITS=[]
DELETED=(none)
EXISTING_MIGRATIONS=29 BYTE_DIFF=[]
NEW_MIGRATIONS=['crates/lt-enterprise/migrations/0004_identity_write_audit.sql']
```

禁區包括 `docs/**`（coordinator 兩帳檔亦沒有由本 worker 修改）、`prototype/**`、根 `README.md`／`ENGINEERING.md`／compose、`.env*`、`guides/**`、`pos-terminal/**`、`infra/**`、`.github/**`、`docker/**`，全部零差異。`web-admin` source 亦零差異。

修改：

- `crates/lt-api/src/routes/identity.rs`
- `crates/lt-api/tests/m00_us_008.rs`
- `crates/lt-api/tests/m00_us_008_review_fix3.rs`
- `crates/lt-enterprise/README.md`
- `crates/lt-enterprise/src/lib.rs`
- `crates/lt-identity/src/repository.rs`

新增：

- `crates/lt-api/tests/audit_hardening.rs`
- `crates/lt-enterprise/migrations/0004_identity_write_audit.sql`
- `reports/AUDIT-hardening.md`

沒有 `git add/commit/push/stash`、沒有刪檔、沒有改 live 帳號。

## 10. 備註

- CE 的 `CeAsyncAuditHook::record_in_transaction` 仍是既有 no-op；業務 transaction 行為保留，CE 全量無回歸。
- 非 EE／無有效 License 不會因新 action 而開始寫 audit；EE 有效 License 才由同一受控 `append_audit_log` 通道寫入。
- 本任務沒有改變 OpenAPI 宣告；生成檔 diff 0 是預期結果。
