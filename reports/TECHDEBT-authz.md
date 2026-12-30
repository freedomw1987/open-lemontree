# TECHDEBT-authz — M02 授權硬化、守衛命名與 M04 契約對齊

日期：2026-12-29  
範圍：N-1／N-2／N-3／R-01；LOW-2／LOW-R6 只實測報告，**沒有修改其行為**。  
測試環境：`TEST_DATABASE_URL=postgres://lemon:***@127.0.0.1:5433/lemon`；沒有跑根 `docker compose`，沒有 `git add/commit/push/stash`，沒有刪除 repo 檔案。

## 1. 改動與規則

### N-1 — 目標員工 Scope 由「交集」收緊為「子集」

**改動**

- `crates/lt-identity/src/repository.rs:546-576`：`ensure_employee_in_scope` 改為目標員工的 `store_ids` **全部**屬於 caller 的門店白名單，且 `warehouse_ids` **全部**屬於 caller 的倉庫白名單。
- 兩類 Scope 分別判斷，不以「同店倉庫」推敲或跨越類別；Super Admin 維持豁免。
- **空 Scope 規則**：目標員工兩類 Scope 皆空，代表組織層級帳號，只有 Super Admin 可操作；不把數學上的「空集是任何集合的子集」誤用為授權規則。只有一類為空、另一類非空時，仍按非空類別做子集判斷。

**新測試**

- `crates/lt-api/tests/techdebt_authz.rs:144` `m02_n1_employee_scope_requires_subset_and_preserves_denied_target`
  - caller Scope 是 target Scope 的真子集 → 403，姓名、門店 Scope、倉庫 Scope 全部零變更；
  - target 是 caller 的嚴格子集 → 200；
  - 兩者相等 → 200；
  - 空 Scope 組織帳號被受限 caller 修改 → 403 零變更；
  - Super Admin 修改跨門店及空 Scope 組織帳號 → 200。

**實際輸出（`cargo test -p lt-api --test techdebt_authz --no-fail-fast -- --nocapture`）**

```text
N1_CROSS_DENIAL status=403 Forbidden body={"code":"AUTH_SCOPE_DENIED","details":[],"message":"系統保護資料不可修改或刪除","request_id":"6d79657d-f63c-4b48-901f-807236086b2d"} before={"is_active":true,"name":"n1-cross@lemon.test","store_ids":["63e9eff1-bd3c-4c7f-bd99-0f7ca8247c2f","930ee8ae-1580-46c5-b418-73485efa80af"],"warehouse_ids":["3acc6d37-9831-4f97-9534-631f740af9a9","b43e7be6-7dcd-4f62-869e-96055e5d363f"]} after={"is_active":true,"name":"n1-cross@lemon.test","store_ids":["63e9eff1-bd3c-4c7f-bd99-0f7ca8247c2f","930ee8ae-1580-46c5-b418-73485efa80af"],"warehouse_ids":["3acc6d37-9831-4f97-9534-631f740af9a9","b43e7be6-7dcd-4f62-869e-96055e5d363f"]}
N1_STRICT_SUBSET status=200 OK body={...,"name":"STRICT_SUBSET 成功",...}
N1_EQUAL status=200 OK body={...,"name":"EQUAL 成功",...}
N1_EMPTY_SCOPE_DENIAL status=403 Forbidden body={"code":"AUTH_SCOPE_DENIED",...} zero_change=true
N1_SUPER_CROSS status=200 OK body={...,"name":"SUPER_CROSS 成功",...}
N1_SUPER_ORG status=200 OK body={...,"name":"SUPER_ORG 成功","store_ids":[],"warehouse_ids":[]}
```

TDD 紅時同一越權請求是 `200 OK`，且 `before` 的兩店兩倉在 `after` 被削成一店一倉；修正後變成上述 403 且 `before == after`。

### N-2 — 建立／更新角色不得授出 caller 未持有權限

**改動**

- `crates/lt-api/src/routes/identity.rs:48-51`：403 回應使用既有穩定碼 `AUTH_SCOPE_DENIED`，訊息明列未持有權限碼。
- `crates/lt-api/src/routes/identity.rs:97-124`：新增 `ensure_role_permissions_granted` 與 `role_create_grant_guard`；非 Super Admin 的請求權限碼必須是 `auth.permissions` 子集，未知或未持有碼逐個排序、去重後列入錯誤訊息。
- `crates/lt-api/src/routes/identity.rs:310`：POST 建立角色接入守衛。
- `crates/lt-api/src/routes/identity.rs:401-403`：PUT 更新角色在讀取及寫入前接入同一守衛。
- `crates/lt-identity/src/error.rs:9-10`：新增領域錯誤 `PermissionEscalation`。
- Super Admin 依既有 `AuthContext.is_super_admin` 豁免；原有系統角色不可更新規則不變。

**新測試**

- `crates/lt-api/tests/techdebt_authz.rs:315` `m02_n2_role_grants_are_limited_to_caller_permissions_create_and_update`
  - 非 Super Admin POST 自己沒有的 `product:read` → 403，`roles`／`role_permissions` 筆數零變更；
  - POST 自己持有的 `identity:manage` → 201；
  - PUT 加入未持有碼 → 403，角色名、描述及權限碼不變；
  - PUT 自己持有碼 → 200；
  - Super Admin POST／PUT 任意已知權限碼 → 201／200。

**實際輸出**

```text
N2_CREATE_DENIAL status=403 Forbidden body={"code":"AUTH_SCOPE_DENIED","details":[],"message":"不可授出你未持有的權限碼：product:read","request_id":"1b744fc9-75ee-4c0d-bb5a-a13151862daa"} before=(2, 1) after=(2, 1)
N2_CREATE_OWNED status=201 Created body={...,"name":"N2 自有權限角色","permissions":["identity:manage"]}
N2_UPDATE_DENIAL status=403 Forbidden body={"code":"AUTH_SCOPE_DENIED","details":[],"message":"不可授出你未持有的權限碼：product:read",...} role=(N2 自有權限角色,owned) permissions=["identity:manage"]
N2_UPDATE_OWNED status=200 OK body={...,"name":"N2 自有權限角色（更新）","permissions":["identity:manage"]}
N2_SUPER_CREATE status=201 Created body={...,"permissions":["product:read","stock:adjust"]}
N2_SUPER_UPDATE status=200 OK body={...,"permissions":["pos:create","product:read"]}
```

TDD 紅時 POST 提權角色實際回 `201 Created`，`(roles, role_permissions)` 由 `(2,1)` 變 `(3,3)`；修正後為 403 且 `(2,1) == (2,1)`。

### N-3 — 恆真 helper 明確命名，不改行為

**改動**

- `crates/lt-api/src/routes/identity.rs:76-94`：`allow_create`／`allow_delete` 改為 `no_scope_restriction`／`no_scope_restriction_for_id`，註解明寫中央 registry 已檢查權限、這裡沒有額外資料 Scope 限制。
- 呼叫點同步：建立門店 `:319`、刪除角色 `:488`；建立角色則使用 N-2 的真守衛。

**新測試與輸出**

- `crates/lt-api/tests/techdebt_authz.rs:445` `m02_n3_unrestricted_helper_name_does_not_impersonate_a_guard`
- 靜態探針防止舊名復活；既有建立門店／刪除角色測試持續全綠，證明沒有行為改動。

```text
test m02_n3_unrestricted_helper_name_does_not_impersonate_a_guard ... ok
```

### R-01 — 入庫／出庫拆開輸入 schema（採方案①）

**選擇理由**：保留目前正路行為，入庫本來就必須有成本；拆型別可令 OpenAPI 精確表達「入庫必填、出庫不要求」，比把 server 放寬成猜成本更安全，也不會改變合法入庫的 FIFO 估值。

**改動**

- `crates/lt-inventory/src/models.rs:240-259`：新增 `StockReceiptInput { unit_cost: Decimal }`（必填）與 `StockIssueInput { unit_cost: Option<Decimal> }`（兼容舊 client，server 忽略並按 FIFO）；移除共用 `StockMovementInput`。
- `crates/lt-inventory/src/repository.rs:326`、`:603`：receipt／issue 分別使用新輸入型別；出庫成本邏輯不變。
- `crates/lt-api/src/routes/inventory.rs:131-170`：路由 macro 接收各自 input 型別。
- `crates/lt-api/src/openapi.rs:43-45,139-140`：註冊兩個 schema；`openapi/openapi.json` 由 `gen-openapi` 重生，沒有手改。
- `web-admin/src/api.ts:483-498,553-554`：TS 型別同步，receipt 的 `unit_cost` 為必填，issue 為 optional。
- 既有型別引用調整：`crates/lt-api/tests/m00_us_004.rs:1119`、`crates/lt-api/tests/m00_us_006_review_fixes.rs:125-131`。

**新測試**

- `crates/lt-api/tests/techdebt_authz.rs:456` `m04_r01_receipt_and_issue_have_distinct_exact_openapi_contracts`：兩個 operation 的 schema、required、security、`x-permission`、全部回應碼與 ErrorEnvelope 逐個核對。
- `crates/lt-api/tests/techdebt_authz.rs:514` `m04_r01_runtime_matches_receipt_and_issue_contracts`：入庫缺成本 422 零流水；合法入庫 201；出庫帶／不帶成本都 201 且同用 FIFO；庫存不足 409；未認證 401；倉庫越界 403 零流水。

**實際輸出**

```text
R01_RECEIPT_MISSING_COST status=422 Unprocessable Entity body={"code":"VALIDATION_ERROR","details":[],"message":"請求內容無法解析：Failed to deserialize the JSON body into the target type: missing field `unit_cost` at line 1 column 123","request_id":"0fe84d72-de5a-4787-8d61-5dc27c02b90c"} ledger_count=0
R01_RECEIPT_VALID status=201 Created body={...,"quantity":"10.0000","total_cost":"125.0000","unit_cost":"12.5000",...}
R01_ISSUE supplied_cost=None status=201 Created body={...,"quantity":"-1.0000","total_cost":"12.5000","unit_cost":"12.5000",...}
R01_ISSUE supplied_cost=Some("999") status=201 Created body={...,"quantity":"-1.0000","total_cost":"12.5000","unit_cost":"12.5000",...}
R01_ISSUE_INSUFFICIENT status=409 Conflict body={"code":"INV_INSUFFICIENT_STOCK",...}
R01_RECEIPT_UNAUTHENTICATED status=401 Unauthorized body={"code":"UNAUTHORIZED",...}
R01_RECEIPT_SCOPE_DENIED status=403 Forbidden body={"code":"AUTH_SCOPE_DENIED","details":[],"message":"目標倉庫不在你的授權 Scope，未產生資料變更",...} before=3 after=3
```

**OpenAPI ↔ 實際回應碼**

```text
/api/v1/inventory/receipts POST security=[{'bearerAuth': []}] x-permission=stock:adjust schema=StockReceiptInput required=['warehouse_id', 'product_id', 'quantity', 'unit_cost'] responses=['201', '401', '403', '409', '422']
/api/v1/inventory/issues POST security=[{'bearerAuth': []}] x-permission=stock:adjust schema=StockIssueInput required=['warehouse_id', 'product_id', 'quantity'] responses=['201', '401', '403', '409', '422']
```

上面五個碼分別由正常 201、未認證 401、越界 403、庫存不足 409、缺成本／格式錯 422 的實際請求覆蓋；兩個 operation 都宣告同組碼，沒有未宣告的實測結果。

## 2. TDD 與範圍回歸證據

### Gate 1 — 先紅後綠

指令：

```sh
TEST_DATABASE_URL=... cargo test -p lt-api --test techdebt_authz --no-fail-fast -- --nocapture
```

改實作前：

```text
running 5 tests
N1_CROSS_DENIAL status=200 OK ... before=<兩店兩倉> after=<一店一倉>
N2_CREATE_DENIAL status=201 Created ... before=(2, 1) after=(3, 3)
left: String("#/components/schemas/StockMovementInput")
right: "#/components/schemas/StockReceiptInput"
恆真 helper 必須明確命名
test result: FAILED. 0 passed; 5 failed; 0 ignored
TDD_RED_EXIT=101
```

改實作後：

```text
running 5 tests
test m02_n1_employee_scope_requires_subset_and_preserves_denied_target ... ok
test m02_n2_role_grants_are_limited_to_caller_permissions_create_and_update ... ok
test m02_n3_unrestricted_helper_name_does_not_impersonate_a_guard ... ok
test m04_r01_receipt_and_issue_have_distinct_exact_openapi_contracts ... ok
test m04_r01_runtime_matches_receipt_and_issue_contracts ... ok
test result: ok. 5 passed; 0 failed; 0 ignored
TDD_GREEN_EXIT=0
```

### Gate 3 — 修改前後對比

| 範圍 | 修改前 baseline | 修改後 |
|---|---:|---:|
| `m00_us_002` | 9 passed / 0 failed | 9 passed / 0 failed |
| `m00_us_004` | 18 passed / 0 failed | 18 passed / 0 failed |
| `m00_us_006_review_fixes`（型別引用） | 未另跑單獨 baseline；全量基線為綠 | 1 passed / 0 failed |
| 新 `techdebt_authz` 探針 | 0 passed / 5 failed（預期紅） | 5 passed / 0 failed |
| CE 全量 | 233 passed / 0 failed（派工基線） | **238 passed / 0 failed** |
| EE 全量 | 190 passed / 0 failed（派工基線） | **195 passed / 0 failed** |

既有測試數沒有下跌；總數增加正好是新探針 5 條。

## 3. 最終驗證輸出

### 3.1 fmt／clippy（Gate 2）

```text
$ cargo fmt --all --check
FMT_EXIT=0（輸出 0 bytes）

$ cargo clippy --workspace --all-targets -- -D warnings
    Checking lt-api v0.1.0 (.../crates/lt-api)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.19s
CLIPPY_CE_EXIT=0（0 error / 0 warning）

$ cargo clippy -p lt-api --features ee --all-targets -- -D warnings
    Checking lt-enterprise v0.1.0 (.../crates/lt-enterprise)
    Checking lt-api v0.1.0 (.../crates/lt-api)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 4.66s
CLIPPY_EE_EXIT=0（0 error / 0 warning）
```

### 3.2 CE 全量逐 binary（第 1 次／上限 3 次）

指令：`TEST_DATABASE_URL=... cargo test --workspace --no-fail-fast`，`WORKSPACE_CE_1_EXIT=0`。

| Binary | passed / failed |
|---|---:|
| `lt_accounting lib` | 0 / 0 |
| `lt-accounting domain` | 3 / 0 |
| `lt-api lib / gen-openapi / lt-server` | 0 / 0（三個各自） |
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
| `techdebt_authz` | 5 / 0 |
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
| 12 個 doc-test target | 全部 0 / 0 |
| **總計** | **238 / 0** |

### 3.3 EE 全量逐 binary

指令：`TEST_DATABASE_URL=... cargo test -p lt-api --features ee --no-fail-fast`，`WORKSPACE_EE_1_EXIT=0`。

| Binary | passed / failed |
|---|---:|
| `lt-api lib / gen-openapi / lt-server` | 0 / 0（三個各自） |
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
| `techdebt_authz` | 5 / 0 |
| `lt-api doc-tests` | 0 / 0 |
| **總計** | **195 / 0** |

### 3.4 OpenAPI 生成與 Redocly

```text
$ cargo run -q -p lt-api --bin gen-openapi -- /tmp/techdebt-authz-evidence/openapi-regen.json
wrote /tmp/techdebt-authz-evidence/openapi-regen.json
GEN_EXIT=0
$ diff -u openapi/openapi.json /tmp/techdebt-authz-evidence/openapi-regen.json
DIFF_EXIT=0（diff 0 bytes）

$ npx --yes @redocly/cli@2 lint openapi/openapi.json
openapi/openapi.json: validated in 70ms
Woohoo! Your API description is valid. 🎉
You have 8 warnings.
REDOCLY_EXIT=0
```

8 個為既有非阻塞 warning（localhost server、公開 operation 無 4XX、未引用 components）；沒有 schema error。新／改動的 receipts／issues operation 都有 `security` 與 `x-permission`，見 §1 R-01 的實際 parse 輸出。

### 3.5 前端

先跑 `npm ci`：48 packages、0 vulnerabilities。其後：

```text
$ npm run typecheck
> tsc --noEmit
TYPECHECK_EXIT=0

$ npm run lint
> oxlint
LINT_EXIT=0

$ CI=1 npm test < /dev/null
# tests 25
# pass 25
# fail 0
NPM_TEST_EXIT=0

$ npm run build
✓ 35 modules transformed.
dist/assets/index-gQrycHjU.js 374.02 kB │ gzip: 101.02 kB
✓ built in 84ms
BUILD_EXIT=0
```

### 3.6 禁區與 migration 逐位元組比較

以派工開始時 Orca checkpoint `0ffe601e3e06b0001a464ae5cf920d288c2be2a8` 解出 baseline，使用 `diff -rq`／`cmp` 對工作樹逐位元組比較（不是依賴這個 worktree 不可靠的普通 `git status`）。

```text
forbidden-bytewise.diff：0 bytes
migrations-bytewise.diff：0 bytes
```

涵蓋 `docs/**`、`prototype/**`、`README.md`、`ENGINEERING.md`、根 `docker-compose*.yml`、`.env.example`、`guides/**`、`pos-terminal/**`、`infra/**`、`.github/**`、`docker/**`；全部 `crates/*/migrations` 亦零差異，沒有新增 migration。

本任務實際差異只有：

```text
crates/lt-api/src/openapi.rs
crates/lt-api/src/routes/identity.rs
crates/lt-api/src/routes/inventory.rs
crates/lt-api/tests/m00_us_004.rs
crates/lt-api/tests/m00_us_006_review_fixes.rs
crates/lt-api/tests/techdebt_authz.rs（新）
crates/lt-identity/src/error.rs
crates/lt-identity/src/repository.rs
crates/lt-inventory/src/models.rs
crates/lt-inventory/src/repository.rs
openapi/openapi.json
web-admin/src/api.ts
reports/TECHDEBT-authz.md（新，本報告）
```

## 4. §3 指定 LOW 只測不修

使用獨立 probe database `lemon_techdebt_authz_probe` 與真 `lt-server`（`127.0.0.1:18099`）實測；完成後 server 已停止、probe DB 已 drop（剩餘數 0），沒有改共享 `lemon` 主庫資料。

### LOW-2 — **今日不再重現**

```text
LOW2_BAD_UUID status=400 content_type=application/json body={"code":"VALIDATION_ERROR","message":"path 參數 id 必須是合法 UUID 格式","details":[{"field":"id","message":"path 參數 id 必須是合法 UUID 格式"}],"request_id":"5721bb6f-a093-4f04-ae9d-d6463af75fac"}
```

`GET /api/v1/catalog/products/not-a-uuid` 今日是 **400 `application/json` 四欄統一錯誤信封**，不是舊記錄的 `text/plain` 500，也不是 `text/plain` 400。此項只報告，沒有修改相關 code。

### LOW-R6 — **仍然重現，保持不修**

讀碼：

- `crates/lt-catalog/src/models.rs:52-56`：只有 `all` → 不過濾、`inactive` → false；其他值（包括未知字串）都落入 `_ => Some(true)`，即只回 active。
- `crates/lt-identity/src/models.rs:46-50`：`active`／`inactive` 明確映射；其他值（包括 `all` 與未知字串）落入 `_ => None`，即不過濾。

真 HTTP 實測（各先建立一個 inactive product／role）：

```text
LOW_R6_CATALOG_UNKNOWN status=200 content_type=application/json total=0 item_is_active=[]
LOW_R6_IDENTITY_UNKNOWN status=200 content_type=application/json total=2 item_is_active=[True, False]
LOW_R6_CATALOG_ALL status=200 content_type=application/json total=1 item_is_active=[False]
```

所以 `status=bogus` 在 catalog 只回 active（probe 中 inactive product 被排除，total=0），identity 則不回過濾（active Super Admin + inactive role 都回，total=2）；語意不一致仍存在。依派工要求沒有修。

## 5. 未做／殘留風險

- LOW-R6 按指示保留，需另案統一未知 `status` 的 API 語意。
- 入庫缺 `unit_cost` 現在由 JSON extractor 在進入 repository 前回 422；訊息明確包含 `missing field unit_cost`，但 `details` 是空陣列（舊實作會把欄位放在 details）。這只影響不合法請求的錯誤呈現，HTTP code、`VALIDATION_ERROR` 與零寫入不變。
- N-1／N-2 是 API 邊界授權防線；repository 函式本身仍不假設 caller，未來若新增其他呼叫入口必須重用同一守衛。
- 本任務沒有新增 UI 行為，沒有跑瀏覽器 E2E；前端以 typecheck／lint／25 單元測試／production build 驗證。
- 全量 `cargo test --workspace` 只跑 1 次（上限 3）；所有指令均在 10 分鐘內完成，沒有超時放棄項。
