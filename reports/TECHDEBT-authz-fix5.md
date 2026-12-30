# TECHDEBT-authz-fix5 — 跨組織員工寫入原子拒絕

日期：2026-12-29  
範圍：F-04 採用 **(c)**：README 措辭修正＋所有 caller（包括 Super Admin）一律同 org 的寫入守衛。  
最終：**CE 245／EE 204，0 failed**；CE 無新增測試，EE 新增 F-04 一個測試。  
一次性 `lemon_techdebt_authz_fix5_probe` 已 drop，沒有改 live 帳號。

## 1. 問題重現：舊行為確係 500＋已寫入＋零審計

新增測試 `crates/lt-api/tests/techdebt_authz.rs:1655`  
`m08_f04_cross_org_employee_write_is_403_without_partial_commit_or_audit`

測試用 SQL 在第二個 org 建立 role／employee／store／warehouse，繞過 `single_organization()`，再以 org#1 的 Super Admin PUT org#2 員工。

**改實作前的真實輸出**：

```text
F04_SUPER_CROSS_ORG status=500 Internal Server Error
body={"code":"INTERNAL_ERROR","message":"Audit Log 寫入失敗；請檢查受控寫入通道",...}

before.users 包含：
  ["625d259d-...","11145d37-...","F04 Other User","f04-other@lemon.test",...]
after.users 包含：
  ["625d259d-...","11145d37-...","F04 Cross Org Commit","f04-other@lemon.test",...]
audit_before=0 audit_after=0
```

即資料名稱已改、HTTP 500、成功審計零行，證明「允許跨 org」的舊 README 陳述不準確，而且存在半寫入。

## 2. 修法：寫入前一律同 org，Super Admin 不例外

選擇理由：現行產品是單組織獨立實例，不存在合法的跨 org 員工寫入；一律同 org 比為 Super Admin 留特例更簡單，亦直接消除 actor org 與 audit entity org 不一致。

### Route 層

- `crates/lt-api/src/routes/identity.rs:153-172`：建立員工要求 `single_organization() == caller.organization_id`，並檢查新 role／store／warehouse org。
- `crates/lt-api/src/routes/identity.rs:176-190`：更新員工在 N-1、角色權限檢查之外，再呼叫 assignment org 守衛。
- `crates/lt-identity/src/repository.rs:572-592`：`ensure_employee_in_scope` 在 Super Admin 豁免之前先比對目標員工 org；因此更新／刪除都不會因 Super Admin 或 Scope 重疊而跨 org。

### Repository／transaction 前防線

- `crates/lt-identity/src/repository.rs:449-466`：`update_employee` 新增 `caller_organization_id`，目標 org 不同即 403，發生在任何驗證、password hash、transaction begin 或 SQL UPDATE 之前。
- `crates/lt-identity/src/repository.rs:641-672`：`ensure_employee_assignment_organization` 檢查 role org、store org、warehouse 所屬 store org；未知 ID 仍交由既有 422 驗證，不改 F-03 語意。
- Route 呼叫 repository 時傳入 `auth.user.organization_id`。

因此 403 在**任何業務寫入之前**發生，不需要依賴 rollback，也不可能再進入「commit 後 audit trigger 才失敗」的路徑。

## 3. 修正後 runtime 實測

一次性隔離庫中同一個第二 org fixture：

```text
F04_SUPER_CROSS_ORG status=403 Forbidden body={"code":"AUTH_SCOPE_DENIED",...}
before.users 包含 "F04 Other User"
after.users  包含 "F04 Other User"（逐值相同）
audit_before=0 audit_after=0

F04_MANAGER_CROSS_ORG status=403 Forbidden ... before=<三表> after=<逐值相同>
F04_CROSS_ORG_POST status=403 Forbidden ... before=<三表> after=<逐值相同>
```

三個請求都驗證：

1. HTTP 是 403，**不是 500**；
2. `users`／`employee_roles`／`role_permissions` before==after；
3. `identity.employee.updated` 沒有新增行；
4. 因守衛在 transaction／審計之前，沒有「資料已改但審計失敗」的中間狀態。

既有 F-03 未知 role=422、合法不可授=403 測試仍全綠。

## 4. README 前後措辭

**改前（過盡）**：

> Super Admin 是實例全域角色，可以管理實例內任何 `organization_id` 的員工；因此 Super Admin 跨 `organization_id` 更新員工是現行設計允許，並非權限繞過。

**改後（準確）**：

> Super Admin 是實例的最高權限角色，但員工建立／更新／刪除仍要求**目標員工、角色、門店及倉庫全部屬於 caller 的 `organization_id`**；Super Admin 亦不例外。跨 `organization_id` 寫入會在資料變更前以 403 拒絕，不會先 commit 再因審計 entity 不同 org 而變成 500 半寫入。

並保留：現時單組織部署不會出現合法跨 org 寫入；未來如支援多組織共庫，必須先加明確 tenant 邊界。

## 5. 最終驗證

### 5.1 fmt／clippy

```text
cargo fmt --all --check → exit 0，0 bytes
cargo clippy --workspace --all-targets -- -D warnings
  Finished `dev` profile ... in 3.50s；exit 0；0 error／0 warning
cargo clippy -p lt-api --features ee --all-targets -- -D warnings
  Finished `dev` profile ... in 2.47s；exit 0；0 error／0 warning
```

### 5.2 CE 全量逐 binary（逐條前台，第 1 次／上限 3 次）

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

### 5.3 EE 全量逐 binary（另一條獨立前台命令）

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
| `techdebt_authz` | 14 / 0 |
| `lt-api doc-tests` | 0 / 0 |
| **總計** | **204 / 0** |

### 5.4 OpenAPI

```text
cargo run -q -p lt-api --bin gen-openapi -- /tmp/techdebt-authz-fix5-evidence/openapi-regen.json
GEN_EXIT=0
diff → DIFF_EXIT=0，0 bytes
Redocly：validated in 69ms；Woohoo! Your API description is valid.；8 個既有 warnings；exit 0
```

### 5.5 禁區／migration

以 checkpoint `e771b7d722314d3be82d95e941940e42bf709e67` 逐位元組比較：

```text
forbidden.diff：0 bytes
migrations.diff：0 bytes
```

`docs/**`、`prototype/**`、根 `README.md`／`ENGINEERING.md`、根 compose、`.env.example`、`guides/**`、`pos-terminal/**`、`infra/**`、`.github/**`、`docker/**` 全零差異；0001／0002／0003 migration byte-identical。

本輪差異只有：

```text
crates/lt-api/src/routes/identity.rs
crates/lt-api/tests/techdebt_authz.rs
crates/lt-identity/README.md
crates/lt-identity/src/repository.rs
reports/TECHDEBT-authz-fix5.md（新，本報告）
```

## 6. 未做／殘留風險

- 沒有為 Super Admin 開跨 org 特例；這是刻意的單組織安全邊界，不是未完成。
- 建立員工 repository 仍以 `single_organization()` 為目標 org，route 會先確保它等於 caller org；更新 repository 另有 caller org 防線。未來若改為真正多 tenant，需要一併重設 create API 的 org 選擇，而不是只移除守衛。
- 全量 cargo test 逐條前台各跑 1 次；所有指令均少於 10 分鐘；probe DB 已 drop。
