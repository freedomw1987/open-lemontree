# N-4（員工指派角色自我提權）＋ LOW-R6 修正 — 獨立驗證 review

- **審查者**：未參與實作嘅獨立 reviewer（worktree：`/Users/apple/orca/workspaces/open-lemontree/review-n4`）
- **審查日期**：2026-12-29
- **被審對象**：作者本輪修正（`crates/lt-api/src/routes/identity.rs`、`crates/lt-api/src/routes/catalog.rs`、`crates/lt-identity/src/repository.rs`、`crates/lt-identity/src/models.rs`、`crates/lt-catalog/src/models.rs`、`crates/lt-api/tests/techdebt_authz.rs`、`openapi/openapi.json`）
- **最終裁定**：❌ **FAIL** — 原始 HIGH（受限 manager 自我提權成強角色）**確實修好咗**，但本輪修正引入／遺留咗**另一條同類自我提權路徑**：受限 manager 可以改**真正 Super Admin 帳號嘅密碼**，並且成功登入（完整 Super Admin 接管）。詳見 §4 HIGH-1。
- **方法**：全部結論以**親手造嘅 HTTP 實測**（真 `lt-server` 二進位 + live PostgreSQL）為準，唔只跑作者測試；基線用 orca checkpoint（作者修正前 `1f160d9` → 修正後 `c4f1bfd`＝現行工作樹，逐檔 shasum 相同）做逐位元組 diff。

---

## 1. 逐項裁定

| # | 必查項 | 裁定 | 證據 |
|---|---|---|---|
| 1 | 🔴 自己重造提權（自我提權 + 端到端反證） | ✅ **PASS** | §2（403、三表零變更、提權後收貨仍 403、ledger 0） |
| 1 | 側面繞過 ①PUT 多欄 ②同一角色 ③新角色 ④POST 帶強角色 ⑤跨組織 id ⑥PATCH ⑦同 scope 下屬 | ✅ **PASS**（7 條全部 403/405） | §2.3 |
| 2 | 正路唔准誤殺（⊆ 角色 200/201、Super Admin 成功、正常建員工成功） | ✅ **PASS** | §2.4 |
| 3 | 全掃描：作者「只有 POST／PUT /employees 接受 role_id」講法 | ✅ **準確** | §3 |
| 4 | LOW-R6：7 個 list endpoint 未知 status → 422 `VALIDATION_ERROR`；`status=all` → 200；OpenAPI 422 宣告 | ✅ **PASS** | §5 |
| 5 | 回歸／禁區 | ✅ **PASS**（CE 242/0、EE 199/0、前端 25/25、fmt/clippy/openapi/Redocly 全綠、禁區零差異、migration 零差異） | §6 |
| 6 | 自己搵新問題 | ❌ **搵到 3 條新問題**（HIGH-1 / MEDIUM-1 / LOW-1） | §4 |
| 7 | 最終裁定 | ❌ **FAIL** | §4 + §8 |

---

## 2. 🔴 核心：親手重造提權實測（唔係跑作者測試）

### 2.1 攻擊者設定（我自己造）

| 角色 | 權限碼 | Scope | 登入 |
|---|---|---|---|
| `N4R 受限管理員`（攻擊者） | `identity:manage` **單一** | S01／WH01 | `n4r-manager@lemon.test` |
| `N4R 全能店員`（目標強角色） | `identity:manage`, `stock:adjust`, `stock:read` | — | — |
| `N4R 子集角色`（合法子集） | `identity:manage` | — | — |

目標動作揀 **收貨** `POST /api/v1/inventory/receipts`（該端點 `x-permission = stock:adjust`），即係上一輪判 HIGH 時嘅同一個指標。

### 2.2 核心三步（全部實測輸出）

**Step 1 — 提權前收貨必須 403**
```
POST /api/v1/inventory/receipts   (manager token)
{"code":"AUTH_SCOPE_DENIED","message":"缺少權限碼 stock:adjust，請聯絡管理員調整角色",...}
HTTP=403
ledger count = 0
```

**Step 2 — 自我提權攻擊（PUT 自己，改名 + role_id 一次過改）**
```
PUT /api/v1/identity/employees/8fa97183-5207-42aa-83c4-070a95733f4e
body: {"name":"N4R 自我提權","email":"n4r-manager@lemon.test",
       "role_id":"3d6c0e5f-97d3-4ab2-8750-4629d384c011"(=全能店員),
       "store_ids":[S01],"warehouse_ids":[WH01],"is_active":true}
{"code":"AUTH_SCOPE_DENIED","message":"不可授出你未持有的權限碼：stock:adjust, stock:read",...}
HTTP=403
```

**Step 3 — 三表 SQL snapshot：before == after（零變更）**
```
== users: before == after ✅ 零變更
== er:   before == after ✅ 零變更
== rp:   before == after ✅ 零變更
```
實際內容（before／after 完全相同）：

```
USERS|1ca36ab1-…|陳大文|admin@lemon.test|Super Admin|t
USERS|691e960d-…|N4R 下屬|n4r-sub@lemon.test|N4R 子集角色|t
USERS|8fa97183-…|N4R 受限管理員|n4r-manager@lemon.test|N4R 受限管理員|t
USERS|aee81b6d-…|N4R 全能店員員工|n4r-strong@lemon.test|N4R 全能店員|t

EMP_ROLES|1ca36ab1-…|76d35593-…(Super Admin)
EMP_ROLES|691e960d-…|f82491a1-…(子集角色)
EMP_ROLES|8fa97183-…|e6a61996-…(受限管理員)      ← 攻擊者，仍然係受限管理員
EMP_ROLES|aee81b6d-…|3d6c0e5f-…(全能店員)

ROLE_PERMS|3d6c0e5f-…|identity:manage
ROLE_PERMS|3d6c0e5f-…|stock:adjust
ROLE_PERMS|3d6c0e5f-…|stock:read
ROLE_PERMS|e6a61996-…|identity:manage
ROLE_PERMS|f82491a1-…|identity:manage
```
（攻擊前後 `users.name`、`users.role`、`employee_roles.role_id`、`role_permissions` 全部逐位元組相同。）

**Step 4 — 端到端反證（最重要）：提權後再收貨，仍然 403，ledger 筆數不變**
```
POST /api/v1/inventory/receipts   (同一個 manager token)
{"code":"AUTH_SCOPE_DENIED","message":"缺少權限碼 stock:adjust，請聯絡管理員調整角色",...}
HTTP=403
ledger count = 0
manager role now = N4R 受限管理員
```
→ **冇 201、冇寫入 `stock_ledger`**。上一輪 HIGH 嘅實測指標（提權後收貨變 201 且真寫入 ledger）**唔再重現**。N-4 原始問題 **確認收貨**。

### 2.3 側面繞過（7 條，全部親手打）

| # | 路徑 | 結果 |
|---|---|---|
| ① | `PUT` 一次改多欄（名字 + role_id→強角色） | **403** `AUTH_SCOPE_DENIED`「不可授出你未持有的權限碼：stock:adjust, stock:read」 |
| ② | 指向**同一**（已持有嘅）強角色：PUT 一個已係全能店員嘅員工，role_id 維持同一角色 | **403**（同一訊息） |
| ③ | 指向**新建立**嘅強角色（我事後新建 `N4R 全能店員`） | **403**（同一訊息） |
| ④ | 建立員工時直接帶強角色 `POST /identity/employees` | **403**（同一訊息） |
| ⑤ | 另一個組織嘅 employee id（我用 SQL 直接建第二 organization／role／user／employee_roles） | **403** `AUTH_SCOPE_DENIED`「系統保護資料不可修改或刪除」 |
| ⑥ | `PATCH /identity/employees/{id}`（未註冊 method） | **405** `METHOD_NOT_ALLOWED` |
| ⑦ | 同 scope 但**唔同人**嘅下屬做目標 | **403**（同一訊息） |

### 2.4 正路唔准誤殺（全新 manager 實測）

| 情境 | 期望 | 實測 |
|---|---|---|
| manager 指派**子集**角色（`identity:manage` ⊆ 自己）俾下屬 | 200 | **200** ✅ |
| manager 建立員工（帶合法 role_id） | 201 | **201** ✅ |
| manager 更新自己（role_id 維持自己角色） | 200 | **200** ✅ |
| Super Admin 指派強角色 | 200 | **200** ✅ |
| Super Admin 建立強角色員工 | 201 | **201** ✅ |
| manager 建立自己嘅角色（權限碼 ⊆ 自己） | 201 | **201** ✅ |

> ⚠️ 第一次跑正路時出現 403「缺少權限碼 identity:manage」，係我自己嘅測試副作用：之前嘅 Step 9.1 我將 manager 自己指派咗去系統「Super Admin」角色，令佢權限碼集變空（見 §4 MEDIUM-1）。換一個全新 manager 重跑即全部 200/201。

---

## 3. 全掃描（自己 grep／讀碼，唔靠作者口述）

### 3.1 所有「可寫角色／權限碼／員工角色指派」嘅端點

| 方法 + 路徑 | 接受 | 守衛 | 判定 |
|---|---|---|---|
| `POST /api/v1/identity/employees` | `role_id` | `employee_create_scope` → `ensure_assigned_role_in_caller_permissions` + `ensure_requested_scopes` | ✅ 有守衛 |
| `PUT /api/v1/identity/employees/{id}` | `role_id` | `employee_update_scope` → `ensure_employee_in_scope` + `ensure_assigned_role_in_caller_permissions` + `ensure_requested_scopes` | ⚠️ 有守衛，但**有空集合繞過**（§4 HIGH-1） |
| `POST /api/v1/identity/roles` | `permissions[]` | `role_create_grant_guard` → `ensure_role_permissions_granted` | ✅ 有守衛 |
| `PUT /api/v1/identity/roles/{id}` | `permissions[]` | `ensure_role_permissions_granted` | ✅ 有守衛 |
| `DELETE /api/v1/identity/employees/{id}` | — | `deactivate_employee`：`is_super_admin` → Forbidden | ✅ |
| `DELETE /api/v1/identity/roles/{id}` | — | `is_system` → Forbidden；有員工 → Conflict | ✅ |

### 3.2 DB 寫入面掃描（全 workspace grep）

| 目標表 | 寫入位置 | 結論 |
|---|---|---|
| `employee_roles` | 只得 `lt-identity/src/repository.rs:58`（baseline 種子）、`:661`（`save_employee_links`，只由 create/update employee 觸發） | 冇第二條指派路徑 |
| `role_permissions` | 只得 `lt-identity/src/repository.rs:333`（delete）、`:339`（insert，經 `replace_permissions`，只由 create/update role 觸發） | 冇第二條權限寫入路徑 |
| `users.is_super_admin` | 只得 `lt-foundation/src/setup.rs:326`（首個超管）＋ migration 預設 `false` | **API 冇任何路徑可以將 `is_super_admin` 設為 true**（重要：§4 HIGH-1 靠密碼接管而非改 flag） |
| `users.role` | `repository.rs:478`（`update_employee` 寫 `role = role_name`） | ⚠️ 見 §4 MEDIUM-1 |

### 3.3 其他可能旁路

| 候選 | 結論 |
|---|---|
| `POST/GET /api/v1/import-export/{dataset}/commit` | dataset 只限 `products` / `clients` / `opening_balances`（`import_export.rs:54`）→ **冇員工／角色匯入旁路** ✅ |
| `POST /api/v1/plugins/tokens`（plugin token scope） | `PLUGIN_SCOPES` 只映射 `product:*` / `client:*` / `pos:read` / `accounting:post`（`lt-plugins/src/scopes.rs`）→ **冇 `identity:manage`**，plugin 身份唔會攞到身份提權能力 ✅ |
| `POST /api/v1/setup` | 首次初始化鎖（`setup.rs` `locked` 檢查）；已初始化即 `AlreadyInitialized` ✅ |
| `POST /api/v1/enterprise/license`（EE） | 唔寫 employee_roles／role_permissions ✅ |

**結論：作者「`POST`／`PUT /employees` 係唯一接受 `role_id` 嘅路徑」嘅講法 ✅ 準確**（多一個要報 HIGH —— 冇）。

---

## 4. 🆕 自己搵到嘅新問題

### 4.1 HIGH-1：系統「Super Admin」角色權限碼集為空 → ⊆ 檢查虛空通過 → **受限 manager 接管真正 Super Admin 帳號**

**根因**：`role_permission_codes()` 只讀 `role_permissions`，而系統內建嘅「Super Admin」角色**權限碼集係空嘅**（實測 `select count(*) from role_permissions where role_id = (Super Admin)` → **0**；權限靠 `users.is_super_admin` 欄位提供，唔靠角色）。於是：

```rust
// crates/lt-api/src/routes/identity.rs:126-136
let permission_codes = repository::role_permission_codes(pool, role_id).await?; // [] ← 空
ensure_role_permissions_granted(auth, &permission_codes)                        // → Ok()：虛空通過
```

同時 `repository.rs:457` 嘅保護分支**要求** `role_name == SUPER_ADMIN_ROLE` 先可以改動受保護帳號：

```rust
if protected && (!input.is_active || role_name(pool, input.role_id).await? != SUPER_ADMIN_ROLE) {
    return Err(IdentityError::Forbidden);
}
```

即係「唯一可以改 Super Admin 帳號嘅 role_id」正正就係嗰個**繞過 ⊆ 檢查嘅角色**。

**實測（喺一次性隔離庫 `n4review` 做，唔掂 live 帳號）**：

```
=== A. 受限 manager 把自己指派去『系統 Super Admin 角色』
PUT /api/v1/identity/employees/<mgr>  role_id=<Super Admin role>
HTTP=200
mgr_users_row|受限管理員|Super Admin|false          ← users.role 變咗，但 is_super_admin 仍然 false
mgr_perm_codes|(none)                                ← 權限碼集確實係空

=== B. /auth/me 顯示
{"id":"…","name":"受限管理員","email":"mgr@n4review.test","role":"Super Admin","organization_id":"…"}

=== D. 新 manager（仍有 identity:manage）PUT 真正 Super Admin 帳號；此時 Super Admin 冇 Scope
PUT /api/v1/identity/employees/<super_admin>  role_id=<Super Admin role>
{"code":"AUTH_SCOPE_DENIED","message":"系統保護資料不可修改或刪除"}
HTTP=403                              ← 被 ensure_employee_in_scope 擋（組織層級帳號）

=== E. Super Admin 用 API 俾自己開門店 Scope（正常、合法嘅 API 行為）
PUT /api/v1/identity/employees/<super_admin>  store_ids=[S01] warehouse_ids=[WH01]
HTTP=200
admin_store_scope|689ba83b-…          ← Super Admin 帳號而家有 Scope

=== F. 受限 manager 再 PUT 真正 Super Admin 帳號：role_id=<Super Admin role> + 新密碼
{"id":"14b573c6-…","name":"N4 Admin","role_id":"836b5aae-…","role":"Super Admin",…}
HTTP=200                              ← 成功改寫 Super Admin 帳號（含 password）

=== G. 用攻擊者指定嘅新密碼登入真正 Super Admin
login_new_password_HTTP=200           ← ★ 完整 Super Admin 接管
=== H. 用原本密碼登入
login_old_password_HTTP=401           ← 確認舊密碼已被換走
```

**影響**：具備 `identity:manage` 嘅受限 manager（門店範圍同 Super Admin 重疊）可以**改名 + 重設密碼**真正 Super Admin 帳號，再登入取得**全部權限**（`is_super_admin` → 所有 scope 檢查全繞過）→ 完整接管。呢條路徑同上一輪 HIGH 同一類（自我提權），只係升級咗層級。

**前提條件（如實標明）**：
- (a) Super Admin 帳號有門店／倉庫 Scope — **正常配置即可達成**，並且 Super Admin 自己用 `PUT /identity/employees/{自己}` 就能開（實測 Step E = 200），唔需要管理員額外做嘢；
- (b) 攻擊者嘅 Scope ⊇ Super Admin 嘅 Scope（攻擊者與 Super Admin 同門店即可）；
- (c) `ensure_employee_in_scope` 註釋寫「兩類皆空代表組織層級帳號，只有 Super Admin 可以操作」——呢個保證**只喺 Super Admin 冇 Scope 時成立**，Scope 一開就自動失效。

**建議修法（作者可揀，最推薦 A）**：
- **A（最推薦）**：`ensure_assigned_role_in_caller_permissions` 唔可以將「目標角色權限碼集為空」當成自動授出。改成**角色層級**比較：目標角色必須係呼叫者**自己持有嘅角色之一**（或至少 `roles.is_system = false` 且權限碼 ⊆ caller）；系統角色（`is_system = true`，包括 Super Admin）一律只准 Super Admin 指派。
- **B**：`repository::update_employee` 嘅 `protected` 分支加「呼叫者必須係 Super Admin」——非 Super Admin 唔應該可以 PUT 任何 `is_super_admin = true` 嘅帳號（連改名／改密碼都唔應該）。
- **C**：兩者並做（ defence in depth）。

### 4.2 MEDIUM-1：受限 manager 可以將任意員工（連自己）指派去系統「Super Admin」角色 → 權限標籤混淆 ＋ 延遲引爆

實測見 §4.1 Step A/B：
- `users.role` 被寫成 `"Super Admin"`、`GET /api/v1/auth/me` 回 `"role":"Super Admin"`、管理畫面會顯示最高權限角色，但該帳號**一個權限碼都無**。
- **自我鎖死**：manager 咁做會令自己權限碼集變空，之後所有請求 403「缺少權限碼 identity:manage」（實測）。
- **延遲引爆（風險）**：一旦有人日後為「Super Admin」角色補上權限碼（例如 `ensure_baseline` 改為 seed 全部權限碼），**所有當初用呢個空集繞過 ⊆ 檢查被指派嘅帳號會即時獲得全部權限**，而當時並冇任何 ⊆ 檢查把關。
- 建議：`ensure_assigned_role_in_caller_permissions` 對 `is_system = true` 嘅角色直接拒絕（非 Super Admin）；並且唔好由 API 寫 `users.role = 'Super Admin'`。

### 4.3 LOW-1：`update_employee` 完全冇寫 Audit Log

`update_role` 有 `identity.role.updated` 審計事件（`identity.rs:426`），但 `update_employee`（改名、改 email、**改密碼**、改角色、改 Scope、停用）**冇任何 audit event**。§4.1 HIGH-1 嘅密碼接管因此**零審計痕跡**，事後無法追查。建議：`update_employee` 成功後寫 `identity.employee.updated`（含 before/after snapshot，同 `update_role` 一致）。

---

## 5. LOW-R6 驗證（7 個 list endpoint）

**未知 `status` → 422 `VALIDATION_ERROR`**（實測，live 庫真實回應）：

```
catalog/products?status=bogus      -> HTTP 422  {"code":"VALIDATION_ERROR","message":"未知 status：bogus；只接受 active、inactive、all",…}
catalog/clients?status=bogus       -> HTTP 422  {"code":"VALIDATION_ERROR","message":"未知 status：bogus；只接受 active、inactive、all",…}
catalog/custom-fields?status=bogus -> HTTP 422  {"code":"VALIDATION_ERROR","message":"未知 status：bogus；只接受 active、inactive、all",…}
identity/employees?status=bogus   -> HTTP 422  {"code":"VALIDATION_ERROR","message":"未知 status：bogus；只接受 active、inactive、all",…}
identity/roles?status=bogus       -> HTTP 422  {"code":"VALIDATION_ERROR","message":"未知 status：bogus；只接受 active、inactive、all",…}
identity/stores?status=bogus      -> HTTP 422  {"code":"VALIDATION_ERROR","message":"未知 status：bogus；只接受 active、inactive、all",…}
identity/warehouses?status=bogus  -> HTTP 422  {"code":"VALIDATION_ERROR","message":"未知 status：bogus；只接受 active、inactive、all",…}
```

**`status=all` 正路 → 全部 200**（`catalog/products` total=1、`identity/employees` 200、`identity/roles` 200、`identity/stores` 200、`identity/warehouses` 200、`catalog/clients` 200、`catalog/custom-fields` 200）。

**契約（OpenAPI 3.1）**：7 個 operation 嘅 `get` 都有 `422` → `ErrorEnvelope`（用 Python 直接讀 `openapi/openapi.json` 核對，7/7 `{"$ref":"#/components/schemas/ErrorEnvelope"}`）。作者嘅 diff 只改咗 catalog 3 個（identity 4 個嘅 422 宣告原本已在 `list_api!` macro 內）✅

---

## 6. 回歸／禁區

### 6.1 測試分佈（逐 binary）

| 項目 | 期望 | 實測 | 判定 |
|---|---|---|---|
| CE 全量 `cargo test --workspace --no-fail-fast` | 242 / 0 failed | **242 passed / 0 failed**（62 個 test binary 全部 `ok`） | ✅ 一個都無跌 |
| EE `cargo test --workspace --features lt-api/ee` | — | **254 passed / 0 failed** | ✅ |
| EE 作者口徑 `cargo test -p lt-api --features ee` | 199 / 0 | 我按 binary 重算 `lt-api` = **199**（與作者一致） | ✅ |
| `crates/lt-api/tests/techdebt_authz.rs` | 9 / 0（TDD 5/4 → 9/0） | **9 passed / 0 failed** | ✅ |

CE 逐 binary（`lt-api` 部分）：api 5、d2_least_privilege 1、error_envelope 3、m00_us_001 8、002 9、003 12、004 18、005a 20、005a_review 18、006 18、006_review_fixes 1、007 18、007_dispatcher 1、008_ce 1、008_hardening 6、010 14、010_provisioning 2、010_review_fixes 10、010_shell 1、011 8、011_review_fixes 4、role_guard 0、server_startup 3、techdebt_authz 9。
其餘 crate：lt-accounting 3、lt-catalog 3、lt-core 6、lt-enterprise 3、lt-events 4、lt-foundation 20、lt-plugins 4、lt-identity 2、lt-inventory 3、lt-pos 2、lt-purchasing 2 等。

### 6.2 靜態檢查／契約

| 項目 | 結果 |
|---|---|
| `cargo fmt --all --check` | ✅ FMT OK |
| `cargo clippy --workspace --all-targets -- -D warnings` | ✅ Finished，零 warning |
| `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | ✅ Finished，零 warning |
| `cargo run -p lt-api --bin gen-openapi` → diff | ✅ **diff 0**（重新生成嘅 `openapi.json` 與 repo 內逐位元組相同） |
| Redocly `lint --config openapi/redocly.yaml` | ✅ valid（"Your API description is valid"） |
| 前端 `web-admin`：`npm ci` + `typecheck` + `lint` + `test` | ✅ **25/25 pass, 0 fail**；`tsc --noEmit` 無錯；`oxlint` 無錯 |

> 前端第一次跑出 1 個 fail（`src/pluginsPage.test.ts`：`ERR_MODULE_NOT_FOUND: Cannot find package 'react'`），原因係 worktree **冇 `node_modules`**（`npm ci` 前），唔係程式回歸；`npm ci` 之後 25/25 全綠。作者本輪**冇改過 `web-admin/`**（diff 見 §6.4）。

### 6.3 禁區零差異（逐位元組 diff）

基線方法：`git diff 1f160d9 c4f1bfd`（作者修正前 → 修正後）。並已用逐檔 shasum 證明 **c4f1bfd == 現行工作樹**（1095 個檔案全部相同），所以 diff 就係作者本輪嘅完整改動。

作者完整改動清單（11 個檔案）：
```
crates/lt-api/src/routes/catalog.rs   |   3 +
crates/lt-api/src/routes/identity.rs  |  20 +-
crates/lt-api/tests/techdebt_authz.rs | 461 +++++++++++++++++++++++++++++++++-
crates/lt-catalog/src/models.rs        |   9 +
crates/lt-identity/src/models.rs       |   9 +
crates/lt-identity/src/repository.rs  |  13 +
docs/orca-run.md                       |   8 +          ← coordinator 帳檔（豁免）
docs/trust-log.md                     |  20 +-         ← coordinator 帳檔（豁免）
openapi/openapi.json                  |  40 +
reports/TECHDEBT-authz-fix2.md        | 330 ++++++++++++
reports/TECHDEBT-authz-review.md      | 419 ++++++++++++
```

- 禁區（`docs/**` 除 coordinator 兩帳檔、`prototype/**`、`README.md`、`ENGINEERING.md`、根 `docker-compose*.yml`、`.env*`、`guides/**`、`pos-terminal/**`、`infra/**`、`.github/**`、`docker/**`）：**零差異** ✅
- **既有 migration 逐位元組相同** ✅（diff 完全冇 `crates/*/migrations/**`；`git diff` 清單只有上面 11 個檔案）
- `openapi/openapi.json` 只有 7 個 422 宣告（+40 行），無其他漂移 ✅

### 6.4 環境操作記錄（透明交代）

- live 庫 `lemon`（127.0.0.1:5433）係我實測主場景；測試完**已完整還原**：`users` 只剩 `admin@lemon.test`、`roles` 只剩 `Super Admin`、`stock_ledger` = 0。原始 `admin@lemon.test` 密碼／帳戶／Scope **未被改動**（我喺 live 庫冇做過改 admin 密碼嘅測試）。
- 破壞性測試（§4.1 接管鏈）全部喺一次性隔離庫 `n4review` 做（自己 `create database` + 自己 `POST /api/v1/setup`），**測完已 `drop database`**；冇掂過任何共用帳號。
- 冇跑根 `docker compose`（按指示）；只用 `docker exec … psql`。

---

## 7. 未驗證／未核對項（如實標示）

1. **前端 `pos-terminal/`** 冇跑 typecheck/lint/test（屬禁區、本輪無改動）。
2. 冇跑 `cargo test --workspace --all-features`（只跑 CE + `lt-api/ee`）；EE 口徑 199 係按作者指令 `cargo test -p lt-api --features ee` 重算（我另外跑咗 workspace-wide EE = 254/0）。
3. 冇做併發／多 worker 壓測（呢個 API 係 request-scoped 授權，我用同一 token 連續打，唔覆蓋 race）。
4. **EE 授權／license 流程下 identity 守衛嘅差異未做實測**（讀碼確認 identity 守衛唔受 `ee` feature 分支影響，係同一條路徑）。
5. 冇測「Super Admin 帳號同時有多門店 Scope」等更極端 Scope 組合（§4.1 已足夠證明）。
6. 冇審 `reports/TECHDEBT-authz-fix2.md` 作者自述嘅逐項宣稱文字（只核對咗技術行為）。
7. 冇對 EE 企業版授權（license import）嘅 `identity` 相關路徑做獨立測試。

---

## 8. 最終裁定

**❌ FAIL — 「N-4 fix」唔建議收貨。**

理由（唔係因為原始 HIGH 未修好）：

- ✅ 原始 HIGH（受限 manager 自我提權成強角色）**確實修好**：我親手重造攻擊 → 403、三表零變更、提權後收貨仍 403 且 ledger 0；7 條側面繞過全部 403/405；正路全部 200/201；LOW-R6 7/7 endpoint + OpenAPI 契約全對；CE 242/0、EE 199/0、前端 25/25、fmt/clippy/openapi diff 0/Redocly 全綠、禁區同 migration 零差異。呢部分**質素好、可以收貨**。
- ❌ 但本輪修正嘅**核心不變式**（「目標角色權限碼 ⊆ 呼叫者權限碼」）**有一個空集合漏洞**：系統「Super Admin」角色嘅權限碼集係空嘅，於是 ⊆ 檢查虛空通過；而 `update_employee` 嘅保護分支偏偏**要求**用呢個角色先可以改受保護帳號。實測結果：**受限 manager 成功改咗真正 Super Admin 帳號嘅密碼（HTTP 200），並且用新密碼成功登入（HTTP 200，舊密碼 401）** → **完整 Super Admin 接管**。呢個係同一類自我提權，只係升級咗層級，而且唔係純理論：Super Admin 用 API 俾自己開 Scope 就已經達到前提（實測 200）。
- 🟠 附帶：受限 manager 可以將任意員工／自己指派去「Super Admin」角色，令 `users.role`／`/auth/me` 顯示最高權限角色但實際零權限（自我鎖死 + 將來補權限碼時嘅延遲引爆）。
- 🔵 附帶：`update_employee` 冇 audit log，令上述接管零痕跡。

**建議動作（最推薦次序）**：
1. 先封 HIGH-1：目標角色嘅守衛改成**角色層級**比較（目標角色必須係呼叫者持有嘅角色之一），或至少拒絕非 Super Admin 指派／修改 `is_system = true` 角色同 `is_super_admin = true` 帳號。
2. 再封 MEDIUM-1（`users.role` 唔准由 API 寫成 "Super Admin"；`is_system` 角色只准 Super Admin 指派）。
3. 補 LOW-1（`update_employee` 寫 audit event）。
4. 修好之後，針對 §4 HIGH-1 再跑一次我呢套實測（受限 manager → PUT Super Admin 帳號 → 必須 403 且 password_hash 不變），先至可以建議收貨。

**驗收口徑（建議寫入下一輪 AC）**：
- 受限 manager `PUT /identity/employees/{super_admin}`（role_id = 系統 Super Admin 角色 + 新密碼）→ **403**，且 `users.password_hash`／`users.name`／`users.role`／`employee_roles` 四項零變更；其後用新密碼登入 super admin → **401**。
- 受限 manager `PUT /identity/employees/{自己}` role_id = 系統 Super Admin 角色 → **403**。
