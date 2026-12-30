# M00-US-002 獨立 Review 報告（Gate 4 品質審核 ＋ Gate 4.5 需求對帳）

> 審核者：獨立 reviewer（未參與實作）｜審核日期：2026-12-28
> 審核對象：`M00-US-002`（Module M02 identity）｜工作目錄：`/Users/apple/orca/workspaces/open-lemontree/review-us-002`
> 基準快照：`/tmp/lt-base-us-002`（未動工前原狀，只讀）

---

## 0. 結論摘要

| 項目 | 判定 |
|---|---|
| AC-1 帳密登入與工作階段驗證 | **PASS** |
| AC-2 角色動作權限控管（403＋零變更） | **PASS**（有 1 個 LOW 附註，見 F-3） |
| AC-3 門店／倉庫 Scope 隔離 | **PASS（有條件）**（查詢側過濾只存在於測試 probe，見 F-2） |
| AC-4 外部 AuthProvider 掛載點 | **PASS** |
| AC-5 四大主檔 CRUD／篩選分頁／即時生效 | **PASS**（篩選斷言偏弱，見 F-4） |
| DoD-1 Argon2id | **PASS** |
| DoD-2 四大 CRUD API ＋ 前端分頁篩選介面 | **PASS**（無 `/w/identity` URL，見 F-6） |
| DoD-3 所有受保護 API 經統一 RBAC＋Scope 中介層 | **未完全達標**（`/api/v1/meta` 見 F-1） |
| DoD-4 AuthProvider Trait 抽象／EE SSO 擴展點 | **PASS** |
| DoD-5 角色權限變更即時生效＋整合測試 | **PASS** |
| DoD-6 OpenAPI 標註所有端點所需認證與權限碼 | **未完全達標**（`/api/v1/meta` 見 F-1） |
| 禁區（`docs/**`、`prototype/**`、`spikes/**`、`README.md`、`ENGINEERING.md`、`docker-compose.yml`、`.env*`、M01 migration） | **未被改動 ✅** |
| 測試假綠（`#[ignore]`／`assert!(true)`／跳過 DB／`#[allow]` 遮 warning） | **無 ✅** |

**總判定：FAIL**（依 Gate 4 `fail_action`：不可進入反省段）。
原因：DoD-3 與 DoD-6 各有 1 條端點未達標，全部集中在同一個端點 `/api/v1/meta`（F-1）。
5 條 AC 本身全部通過，功能實作品質良好；失敗點係合約與實作嘅漂移，修復成本極低（約 3 行）。

依 `dav-reviewer/gates.md` Gate 4 規範，Gate 4 需要 checker 回傳「沒找到更多問題」——
**本次回傳相反結論：共 8 條發現（1 條 BLOCKER：F-1；2 條 MEDIUM：F-2／F-4；4 條 LOW：F-3／F-5／F-6／F-7；1 條 INFO：F-8），故 Gate 4 不可視為通過。**

---

## 1. 必須獨立重跑嘅驗證（全部由 reviewer 自己跑，唔係作者報告）

環境：`TEST_DATABASE_URL=postgres://lemon:***@127.0.0.1:5433/lemon`（用已運行嘅
`open-lemontree-postgres-1` 容器，冇跑 `docker compose`、worktree 內冇 `.env`）。

### 1.1 `cargo fmt --all --check`

```
$ cargo fmt --all --check > /tmp/rev_fmt.txt 2>&1; echo "FMT_EXIT=$?"; wc -c /tmp/rev_fmt.txt
FMT_EXIT=0
0 /tmp/rev_fmt.txt
```
→ **exit 0，零輸出 ✅**

### 1.2 `cargo clippy --workspace --all-targets -- -D warnings`

```
$ cargo clippy --workspace --all-targets -- -D warnings > /tmp/rev_clippy.txt 2>&1; echo "CLIPPY_EXIT=$?"
CLIPPY_EXIT=0
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.56s
```
grep `^(error|warning)` → 無任何命中。→ **0 error／0 warning ✅**
（註：第一次跑嗰次用咗 pipe，`$?` 係 `tail` 嘅 exit code；已重跑並直接 capture clippy 自身 exit code。）

### 1.3 `cargo test --workspace`（跑 2 次，第 2 次完整 capture 每個 binary 結果）

```
$ TEST_DATABASE_URL=... cargo test --workspace > /tmp/rev-us002-test-full.txt 2>&1; echo "EXIT=$?"
EXIT=0
```

每個 test binary 嘅 `test result` 原文：

| Binary | 原文 |
|---|---|
| lt-api lib | `test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out` |
| gen_openapi | `test result: ok. 0 passed; 0 failed; 0 ignored; ...` |
| lt_server | `test result: ok. 0 passed; 0 failed; 0 ignored; ...` |
| tests/api.rs | `test result: ok. 5 passed; 0 failed; 0 ignored; ...` |
| tests/m00_us_001.rs | `test result: ok. 8 passed; 0 failed; 0 ignored; ...` |
| tests/m00_us_002.rs | `test result: ok. 6 passed; 0 failed; 0 ignored; ...` |
| tests/server_startup.rs | `test result: ok. 3 passed; 0 failed; 0 ignored; ...` |
| lt-core lib / tests/core.rs | `0 passed` / `test result: ok. 6 passed; 0 failed; 0 ignored; ...` |
| lt-enterprise lib / tests/enterprise.rs | `0 passed` / `3 passed; 0 failed; 0 ignored` |
| lt-events lib / tests/events.rs | `0 passed` / `4 passed; 0 failed; 0 ignored` |
| lt-foundation lib | `0 passed; 0 failed` |
| lt-foundation tests/auth.rs | `4 passed; 0 failed; 0 ignored` |
| lt-foundation tests/config.rs | `8 passed; 0 failed; 0 ignored` |
| lt-foundation tests/setup.rs | `8 passed; 0 failed; 0 ignored` |
| lt-identity lib | `0 passed; 0 failed`（行為由 lt-api 真 DB 整合測試覆蓋） |
| Doc-tests × 6 crates | 各 `0 passed; 0 failed` |

→ **全部綠、每個 binary 都係 `N passed; 0 failed; 0 ignored` ✅**
→ **關鍵：`0 ignored` — 冇任何 `#[ignore]` 掩蓋 ✅**
→ **數字與作者報告完全一致（M00-US-001 仍 8 passed、M00-US-002 6 passed）✅**

### 1.4 前端：`npm ci && npm run typecheck && npm run lint && npm run build`

```
$ npm ci          → found 0 vulnerabilities
$ npm run typecheck → tsc --noEmit（零輸出）✅
$ npm run lint      → oxlint（零輸出、0 warning）✅
$ npm run build     → ✓ 22 modules transformed.
                       dist/assets/index-BMFU5ewW.js 257.09 kB (gzip 77.22 kB)
                       ✓ built in 75ms
```
→ **三項全綠 ✅**，build 產物 hash／大小與作者報告一致。

### 1.5 OpenAPI lint

```
$ npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json
validating openapi/openapi.json...
openapi/openapi.json: validated in 20ms
Woohoo! Your API description is valid. 🎉
```
→ **0 error ✅**

### 1.6 OpenAPI 可重現性（唔覆蓋 repo 檔案）

```
$ cargo run -q -p lt-api --bin gen-openapi -- /tmp/openapi-regenerated.json
wrote /tmp/openapi-regenerated.json
$ diff /tmp/openapi-regenerated.json openapi/openapi.json && echo IDENTICAL
OPENAPI_IDENTICAL
```
→ **零差異 ✅**（repo 內 `openapi/openapi.json` 確實係由程式碼生成、可重現。）

### 1.7 向後兼容（M00-US-001 契約）

- `crates/lt-api/tests/m00_us_001.rs` → 8 passed / 0 failed ✅（`/health`、`/api/v1/setup`、`/api/v1/setup/status`、`/api/v1/auth/login`、`/api/v1/auth/me` 全部原測試斷言未改、未失效）
- `crates/lt-api/tests/server_startup.rs` → 3 passed ✅
- `crates/lt-foundation/tests/*`（auth 4 / config 8 / setup 8）→ 全綠 ✅
- `crates/lt-foundation/src/**`、`crates/lt-foundation/migrations/0001_foundation_init.sql` → **零改動**（diff 驗證）✅
- 路徑與語意變化（見 F-5）：`/auth/login` 錯誤信封失去欄位級 `details`；`/auth/me` 由「純 JWT」改為「DB 即時身份」（原 M00-US-001 測試斷言嘅 email／name／role 全部仍然成立）。

### 1.8 實證補充：AC-2「零變更」嘅字面驗證（reviewer 自建 probe schema）

見 F-3。

---

## 2. 變更範圍核對（禁區）

```
$ diff -rq --exclude=.git --exclude=target --exclude=node_modules --exclude=dist \
    --exclude='*.tsbuildinfo' /tmp/lt-base-us-002 .
```
變更全集（唯一允許嘅改動範圍內）：

```
Cargo.lock                                    (新增 async-trait)
Cargo.toml                                    (+ crates/lt-identity, + async-trait)
crates/lt-api/Cargo.toml                      (+ lt-identity dep)
crates/lt-api/src/app.rs                      (+ rbac_scope layer)
crates/lt-api/src/bin/server.rs               (+ lt_identity::migrate)
crates/lt-api/src/lib.rs                      (+ re-export AuthContext/AuthProvider/ExternalAuthProviderStub)
crates/lt-api/src/middleware.rs                (+ RequiredPermission, rbac_scope, check_scope_header)
crates/lt-api/src/openapi.rs                  (+ 14 個 identity schema)
crates/lt-api/src/routes/auth.rs              (登入改走 AuthProvider + 新增 refresh + /me 改用 AuthContext)
crates/lt-api/src/routes/identity.rs          (新增，296 行，17 個端點)
crates/lt-api/src/routes/mod.rs               (+ identity 路由註冊 + manage() 權限 Extension)
crates/lt-api/src/state.rs                    (+ auth_provider: Arc<dyn AuthProvider> + with_auth_provider)
crates/lt-api/tests/common/mod.rs             (+ lt_identity::migrate + app_state() + #[allow(dead_code)])
crates/lt-api/tests/m00_us_002.rs             (新增，635 行)
crates/lt-identity/**                         (新增 crate，1360 行 Rust + 1 個 migration)
openapi/openapi.json                          (重新生成，已驗證可重現)
web-admin/src/api.ts                          (+ identityApi + refresh token 流程)
web-admin/src/components.tsx                  (+ Button variant/className)
web-admin/src/pages/Dashboard.tsx             (+ 導航至 IdentityPage)
web-admin/src/pages/IdentityPage.tsx          (新增，297 行，4 分頁 CRUD)
web-admin/src/pages/LoginPage.tsx             (+ saveRefreshToken)
web-admin/src/pages/SetupWizard.tsx           (+ saveRefreshToken)
reports/M00-US-002-worker-report.md           (新增)
```

**禁區逐一核對（全部零 diff）**：

| 禁區 | 結果 |
|---|---|
| `docs/**` | 零改動 ✅ |
| `prototype/**` | 零改動 ✅ |
| `spikes/**` | 零改動 ✅ |
| `README.md` | 零改動 ✅ |
| `ENGINEERING.md` | 零改動 ✅ |
| `docker-compose.yml` | 零改動 ✅ |
| `.env.example` / `.env` | 零改動 ✅（`.env` 喺 base 唔存在，worktree 亦冇新增） |
| `docker/**` | 零改動 ✅ |
| `crates/lt-foundation/migrations/0001_foundation_init.sql` | `diff -q` → SAME ✅ |
| `crates/lt-foundation/src/**` | 零改動 ✅ |
| `.github/workflows/ci.yml` | 零改動 ✅（CI 用 `cargo --workspace`，新 crate 自動納入） |
| `openapi/redocly.yaml` | 零改動 ✅ |

**共用檔案改動最小性**（要求 §7.4）：
- `middleware.rs`：**純新增**（base 完全冇 `rbac_scope`／`RequiredPermission`，diff 只加咗 122 行，冇刪改原有 request-id 中介層）✅
- `state.rs`：純新增一個欄位 + 一個 builder method ✅
- `app.rs`：純新增一個 layer ✅
- `openapi.rs`：純新增 schema 註冊 ✅
- `routes/mod.rs`：純新增 identity 路由 ✅
- `routes/auth.rs`：**有重寫**（見 F-5，唯一有語意回歸嘅共用檔案）⚠️
- `web-admin/src/components.tsx`：`Button` 加 `variant` / `className` 兩個 optional prop，原有呼叫點全部相容 ✅
- `web-admin/src/pages/LoginPage.tsx` / `SetupWizard.tsx`：各加 1 行 `saveRefreshToken(...)` ✅

---

## 3. 逐條 AC 深度核對（Gate 4 ①）

### AC-1 帳密登入與工作階段驗證 → **PASS**

| AC 要求 | 實作 | 測試斷言 | 判定 |
|---|---|---|---|
| 正確憑證 → 200 | `lt-identity/src/auth.rs:54-76` `LocalAuthProvider::authenticate` 查 `users where lower(email)=$1 and is_active` + `verify_password` | `m02_ac1_login_and_session_validation` 用 `login()` helper（內含 `assert_eq!(status, OK)`） | ✅ 真斷言 |
| 錯密碼 → 401 | 同上，hash 唔中 → `IdentityError::Unauthorized` → `ErrorCode::Unauthorized` | 顯式 `assert_eq!(status, UNAUTHORIZED)` ✅ | ✅ |
| 停用帳號 → 401 | `is_active` 喺 SQL WHERE 條件；停用經 `DELETE /identity/employees/{id}` → `deactivate_employee`（`repository.rs:432`）set `is_active=false` + 撤銷 refresh token | 先 DELETE 得 204，再 login → `assert_eq!(status, UNAUTHORIZED)` ✅ | ✅ |
| Access Token 含過期時間 | `lt-foundation/src/auth.rs:82-104` `issue_token` 寫入 `iat` + `exp = issued_at + ttl_seconds`；`TokenPair.expires_in` | `assert!(session["expires_in"].as_i64().unwrap() > 0)`（斷言咗回應層；JWT `exp` claim 由 code 閱讀確認） | ✅ |
| 有刷新機制 | `lt-identity/src/auth.rs:146-179` `refresh()`：交易內 `update refresh_tokens set revoked_at=now() where token_hash=$1 and revoked_at is null and expires_at>now() returning id,user_id` → 舊 token 即時撤銷 + 發新 token | 200 + `assert_ne!(refreshed["refresh_token"], session["refresh_token"])` + 重放舊 token → `assert_eq!(status, UNAUTHORIZED)` ✅ | ✅ |

**額外（DoD-1）**：測試直接查 DB `select password_hash from users where email='clerk@lemon.test'` 並斷言 `hash.starts_with("$argon2id$")` —— 係真 DB 真斷言，唔係淨係睇 code ✅

**小結**：AC-1 五個子句全部有對應真斷言，冇「回 200 就算」嘅鬆斷言。

---

### AC-2 角色動作權限控管（中介層直接 403 ＋ 零變更）→ **PASS**（附註 F-3）

- **中介層位置**：`crates/lt-api/src/middleware.rs:77-147` `rbac_scope`；權限判定喺 `next.run(request)` **之前**（`:127-134`），所以 handler 根本冇機會執行 → 「中介層直接攔截」成立 ✅
- **測試點樣證明「零變更」**：`m02_ac2_rbac_denies_stock_adjust_without_data_change`
  1. 建真表 `stock_adjustment_probe`（真 PostgreSQL，唔係 mock）並塞 1 筆；
  2. `before = select count(*) from stock_adjustment_probe`；
  3. 用**真** `lt_api::middleware::rbac_scope`（`probe_router`：`from_fn_with_state(state, rbac_scope)` + `Extension(RequiredPermission::new("stock:adjust"))`）發 POST；
  4. `assert_eq!(status, FORBIDDEN)` **且** `assert_eq!(body["code"], "AUTH_SCOPE_DENIED")`（確認係中介層出嘅、唔係 handler 出嘅）；
  5. `after = select count(*)` → `assert_eq!(before, after, "403 請求不得進入 handler 寫資料")`。
  → **係真連 Postgres、真讀真表、真比對前後 ✅**（handler `adjust_stock` 若被執行一定會 INSERT，故 count 唔變係有力證據）

**點解測試用 probe router 而唔係正式 M04 端點**：M04（`lt-inventory`）根本未落地（backlog M00-US-004 = PENDING），倉存盤點調整端點唔存在。被測嘅係**中介層本身**（`rbac_scope` + `RequiredPermission` + `AuthContext.can`），呢個係 M02 嘅交付物；用真 DB fixture 驗「中介層喺 handler 之前攔截」係合理做法。**AC-2 判定 PASS ✅**

⚠️ 但有兩點要講清楚（見 F-3、F-4）：
- 「零變更」喺**業務表**層面成立；喺**整個 DB** 層面唔成立（`ensure_baseline` 每個已認證請求都會寫 `roles` / `employee_roles`）。
- probe 端點係測試內建，`stock_adjustment_probe` 係測試自建表，唔係產品 schema —— 呢個係 M04 未落地嘅必然結果，唔算缺陷，但要喺 M04 接手時補返產品端點嘅同類負面測試。

---

### AC-3 門店／倉庫 Scope 隔離 → **PASS（有條件）**

**實作**：
- `AuthContext`（`lt-identity/src/auth.rs:203-224`）每個請求由 DB 重讀 `store_ids` / `warehouse_ids`（`repository.rs:93-102`），即時生效；
- `middleware.rs:135-144` `check_scope_header` 比對 `x-store-id` / `x-warehouse-id`，唔在白名單 → 403 `AUTH_SCOPE_DENIED`；
- 查詢側：`AuthContext.warehouse_ids` 由 handler 用嚟過濾（見下）。

**測試**（`m02_ac3_store_and_warehouse_scope_isolation`）：
- 建門店 2／倉庫 2（真 API 呼叫 POST identity/stores、POST identity/warehouses）；
- 員工 A 只掛 store1/warehouse1（真 API POST identity/employees）；
- `GET` probe → `assert_eq!(rows.len(), 1)` **且** `assert_eq!(rows[0]["warehouse_id"], warehouse1.to_string())` → 真係只回授權範圍 ✅
- 跨倉寫入（帶 `x-warehouse-id: warehouse2`）→ `assert_eq!(status, FORBIDDEN)` + `before == after` ✅
- 跨店寫入（帶 `x-store-id: store2`）→ `assert_eq!(status, FORBIDDEN)` + `final_count == before` ✅

**我自己嘅判斷（回答 coordinator 嘅問題：「真 DB fixture 夠唔夠證明 AC-3」）**：

**足夠證明「中介層攔截 ＋ 零資料變更」，不足夠證明「查詢結果自動過濾」係產品保證。**

- 足夠嘅部分：跨範圍 403 + 零變更，係**真產品碼**（`middleware.rs`）喺**真 DB** 上跑出嚟，證據力強 ✅
- 不足夠嘅部分：**查詢側過濾嘅邏輯寫喺測試檔嘅 `list_stock` handler 入面**（`m00_us_002.rs:123-141`，`where warehouse_id = any($1)`），**唔喺產品碼**。即係話：「查詢要按 scope 過濾」呢個責任，喺 M02 交付咗**契約同資料來源**（`AuthContext.warehouse_ids`），但**冇交付一個產品碼嘅查詢過濾器**。M04 落地時如果照抄 probe 嘅做法就會 OK；如果唔抄，就冇任何機制保證佢會過濾。
- 另外一個更實際嘅風險：scope 檢查係 **client 宣告式**（`x-store-id` / `x-warehouse-id` 標頭）。惡意 client **唔送**呢個標頭，中介層就唔會檢查，即係「跨範圍寫入必回 403」喺架構上**唔係硬保證**。目前無產品端點可以被利用（M04 未落地），但 M04 一落地就係實際風險面。

**判定 PASS（有條件）**，並把上述兩點升級為 M04 嘅強制前置條件 + 跟進項（F-2）。

---

### AC-4 EE SSO 認證介面掛載點預留 → **PASS**

**Trait 抽象位置**：`crates/lt-identity/src/auth.rs:34-42`
```rust
#[async_trait]
pub trait AuthProvider: Send + Sync {
    fn name(&self) -> &str;
    async fn authenticate(&self, pool: &PgPool, credentials: &AuthCredentials)
        -> Result<AuthenticatedIdentity, IdentityError>;
}
```
- 實作 1：`LocalAuthProvider`（`auth.rs:45-77`，CE 本機帳密）
- 實作 2：`ExternalAuthProviderStub`（`auth.rs:80-107`，模擬 OIDC 已驗證 assertion）

**Stub 掛載方式（runtime 注入，唔係 hard-code 判別）**：
- `state.rs:20`：`pub auth_provider: Arc<dyn AuthProvider>`；`AppState::new` 預設 `Arc::new(LocalAuthProvider)`；
- `state.rs:46-49`：`pub fn with_auth_provider(mut self, provider: Arc<dyn AuthProvider>) -> Self` —— **builder 式 runtime 換掛**；
- 核心路由 `routes/auth.rs`：`lt_identity::auth::login(pool, state.auth_provider.as_ref(), ...)` —— **冇任何 `if provider is X` 嘅型別判別** ✅
- 測試 `m00_us_002.rs:429-431`：`db.app_state().with_auth_provider(Arc::new(ExternalAuthProviderStub::new(admin_id)))` → `lt_api::build_router_with(state)`。

**「唔需要改核心路由／RBAC 邏輯」點樣被證明**：
- 測試用**同一份 `routes/auth.rs` ＋ 同一份 `middleware.rs`**（完全冇改過）就完成外部 Provider 登入 → `assert_eq!(session["user"]["role"], "Super Admin")`、`assert_eq!(session["user"]["id"], admin_id.to_string())` → **本機角色映射成功** ✅
- 再用該 token 打 `/api/v1/identity/roles` → `assert_eq!(status, OK)` → **RBAC 邏輯完全冇因為換 Provider 而改變** ✅
- 全檔案 grep `todo!()` / `unimplemented!()` / `TODO` → **零命中** ✅（`#[allow]` 亦只有 `tests/common/mod.rs:148` 一個 `dead_code`，無關痛癢）

**小備註**：`ExternalAuthProviderStub::authenticate` 完全忽略 `credentials`，無條件回傳指定 `user_id`（`auth.rs:97-106`）。作為 stub 合理，但佢唔會驗證 email 同本機用戶嘅對應關係；EE 真實 Provider 要補返「subject → 本機 user」嘅映射規則（目前係由 Provider 回傳 `AuthenticatedIdentity` 承載 ✅ 抽象層已就位）。

**判定 PASS ✅**

---

### AC-5 角色 RBAC 權限矩陣與門店／倉庫主檔完整 CRUD → **PASS**（篩選斷言偏弱，見 F-4）

| AC 子句 | 實作 | 測試斷言 | 判定 |
|---|---|---|---|
| 6 大模組權限碼矩陣 | `lt-identity/src/permissions.rs:25-68` `PERMISSION_GROUPS`（M03 商品與客戶 2 碼／M04 倉存與調貨 3 碼／M09 供應商與採購 1 碼／M05 會計複式帳本 3 碼／M06 門店 POS 3 碼／M02-M07-M08 系統插件與運維 3 碼 = 6 組 15 碼） | `assert_eq!(metadata.as_array().unwrap().len(), 6, "必須提供六大模組權限矩陣")` | ✅（**但只斷言組數，冇斷言權限碼內容**；我另行逐碼對過 `prototype/open-lemontree/src/features/identity/IdentityPage.tsx:44-49`，**完全一致** ✅） |
| 角色 CRUD | `create_role` / `update_role` / `delete_role`（`repository.rs:157-291`） | 建立 → 201；更新 → 200 + `assert_eq!(body["permissions"]...)` 走 `update_role` 回讀；刪除空角色 → 204 ✅ |
| `Super Admin` 不可刪 | `delete_role`：`is_system` → `IdentityError::Forbidden`（`repository.rs:222`）；另 `validate_role` 保留名稱（`:261`） | `DELETE /roles/{super_id}` → `assert_eq!(status, FORBIDDEN)` ✅；另外建同名角色會 409 |
| 使用中角色不可刪 | `delete_role`：`employee_count > 0` → `Conflict`（`repository.rs:225`） | `DELETE /roles/{role_id}`（有員工掛住）→ `assert_eq!(status, CONFLICT)` ✅ |
| 門店 CRUD（含綁定 POS 預設出貨倉庫） | `create_store` / `update_store`（`repository.rs:600-646`）；`update_store` 會驗 `default_pos_warehouse_id` 必須屬於該門店 | 建立 → 201；更新 → 200 + `assert_eq!(body["default_pos_warehouse_id"], warehouse2["id"])` ✅ |
| 倉庫 CRUD（含按倉負庫存開關） | `create_warehouse` / `update_warehouse`（`repository.rs:711-740`） | 建立（`allow_negative_stock: true`）→ 201；更新為 `false` → 200 + `assert_eq!(body["allow_negative_stock"], false)` ✅ |
| 員工帳號可勾選授權門店／倉庫 Scope | `create_employee` / `update_employee` + `save_employee_links`（`repository.rs:536-575`）；`validate_scopes` 驗 ID 屬本組織 | 更新後 `assert_eq!(body["store_ids"].as_array().unwrap().len(), 2)` ✅ |
| 角色權限修改**即時生效** | `auth_context` 每請求重讀 `role_permissions`（`repository.rs:85-92`），Token **唔快取權限** | 同一 Access Token：改角色前 `GET /identity/employees` → **403**；`PUT /roles/{id}` 加 `identity:manage` 後 → **200** + `assert_eq!(page["total"], 1)` + `assert_eq!(page["items"][0]["email"], "instant@lemon.test")` ✅ **真係即時** |
| 4 大分頁列表支援關鍵字／狀態篩選 ＋ 分頁 | `list_employees/roles/stores/warehouses`（`repository.rs`）＋ `ListQuery::normalized()`（`models.rs:42-57`，`page.clamp(1,100)`） | 四條路徑各斷言 200 + `page == 1` + `page_size == 1` + `total >= 1` ⚠️ **只斷言 `total >= 1`，冇反向斷言（見 F-4）** |

**前端**（`web-admin/src/pages/IdentityPage.tsx`，297 行）：4 個 Tab（員工／角色／門店／倉庫）、每個都有 `Filters`（關鍵字 input + 狀態 select + 清除篩選）、`Pagination`（頁碼 / 每頁筆數 5·10·20 / 上下一頁）、CRUD Modal、確認 Dialog、角色權限碼勾選 fieldset（按 6 組 module 展開）、員工 Scope checkbox（門店／倉庫）、門店綁 POS 預設倉庫 select（只列該門店底下嘅倉庫）、倉庫負庫存開關 checkbox。
Design Token 全部來自 `docs/DESIGN.md` 已定義變數（`--color-brand-primary` / `--color-semantic-danger` / `--color-border-default` / `--color-text-secondary` / `--color-text-muted` / `--color-bg-subtle` / `--radius-sm`）✅；危險操作（停用／刪角色）有二次確認 Dialog + danger 樣式，符合 `docs/DESIGN.md:132` ✅

**判定 PASS ✅**（但篩選嘅「真斷言」有缺口，見 F-4）

---

## 4. 逐條 DoD 判定（Gate 4.5）

| # | DoD 條文 | 判定 | 證據 |
|---|---|---|---|
| 1 | 密碼採用現代雜湊演算法（Argon2id），嚴禁明文或弱雜湊 | **PASS** | `lt-foundation/src/auth.rs:63-69` `Argon2::default()`（= Argon2id）；測試直查 DB 斷言 `hash.starts_with("$argon2id$")`；`validate_employee` 強制密碼 ≥ 12 字元（`repository.rs:483`） |
| 2 | 員工／角色／門店／倉庫 4 大主檔完整 CRUD API 與**前端分頁篩選介面**（含系統角色與使用中角色刪除防護） | **PASS** | 17 個 identity 端點（`routes/identity.rs`）；前端 4 Tab CRUD＋篩選＋分頁；刪除防護見 AC-5；**但前端無 `/w/identity` URL（見 F-6，屬體驗細節而非 AC 文字要求）** |
| 3 | **所有受保護 API 皆經統一 RBAC＋門店／倉庫 Scope 中介層檢查**，並具備跨門店越權負面測試 | **未完全達標** | 17 個 identity 端點（`routes/mod.rs` `manage()` 掛 `Extension(RequiredPermission)`）＋ `/auth/me` 全部經 `rbac_scope` ✅；跨店／跨倉負面測試 ✅；**但 `/api/v1/meta` 喺自己嘅 OpenAPI 宣告「受 Bearer Token 保護」＋ 401，實際完全冇經過中介層 → 見 F-1** |
| 4 | 認證模組以 Trait／Interface 抽象，明確預留 EE SSO（OIDC／LDAP）擴展點 | **PASS** | `AuthProvider` trait（`auth.rs:34`）＋ `LocalAuthProvider` ＋ `ExternalAuthProviderStub` ＋ `AppState.auth_provider: Arc<dyn AuthProvider>` runtime 注入；`ExternalAuthProviderStub::name() == "oidc-stub"`；grep `todo!`/`unimplemented!` → 零 |
| 5 | 角色權限變更後於約定週期內生效，並具備整合測試驗證 | **PASS** | 權限每請求由 DB 重讀（`repository.rs:78-110`）→ 即時；整合測試用**同一 Token** 由 403 → 200（`m00_us_002.rs:497-518`） |
| 6 | **OpenAPI 契約標註所有端點所需之認證與權限碼** | **未完全達標** | 我逐條列出 `openapi/openapi.json` 全部 24 個 operation 嘅 `security` / `x-permission`（下表）；17 個 identity operation 全部有 `bearerAuth` ＋ `x-permission: identity:manage` ✅；`/auth/me` 有 `bearerAuth`（無權限碼，合理）；公開端點有 `security: []`；**但 `/api/v1/meta` 完全冇 `security` 欄位 → 見 F-1** |

### 完整 OpenAPI 端點 × 認證 × 權限碼 對照（由 reviewer 自行 dump `openapi/openapi.json`）

| Method + Path | `security` | `x-permission` | 備註 |
|---|---|---|---|
| POST /api/v1/auth/login | `[{}]`（公開） | — | 公開端點 ✅ |
| GET /api/v1/auth/me | `[{bearerAuth:[]}]` | — | 只需認證，合理 ✅ |
| POST /api/v1/auth/refresh | `[{}]`（公開） | — | 公開端點（用 refresh token 認證）✅ |
| GET /api/v1/identity/employees | `[{bearerAuth:[]}]` | `identity:manage` | ✅ |
| POST /api/v1/identity/employees | `[{bearerAuth:[]}]` | `identity:manage` | ✅ |
| PUT /api/v1/identity/employees/{id} | `[{bearerAuth:[]}]` | `identity:manage` | ✅ |
| DELETE /api/v1/identity/employees/{id} | `[{bearerAuth:[]}]` | `identity:manage` | ✅ |
| GET /api/v1/identity/permissions | `[{bearerAuth:[]}]` | `identity:manage` | ✅ |
| GET/POST/PUT/DELETE /api/v1/identity/roles[/{id}] | `[{bearerAuth:[]}]` | `identity:manage` | ✅ ×4 |
| GET/POST/PUT/DELETE /api/v1/identity/stores[/{id}] | `[{bearerAuth:[]}]` | `identity:manage` | ✅ ×4 |
| GET/POST/PUT/DELETE /api/v1/identity/warehouses[/{id}] | `[{bearerAuth:[]}]` | `identity:manage` | ✅ ×4 |
| **GET /api/v1/meta** | **（欄位缺失）** | **—** | ⚠️ **F-1**：實作冇保護，契約卻宣告 401 ＋「受 Bearer Token 保護」 |
| POST /api/v1/setup | `[{}]`（公開） | — | ✅ |
| GET /api/v1/setup/status | `[{}]`（公開） | — | ✅ |
| GET /health | `[{}]`（公開） | — | ✅ |

---

## 5. 問題清單（分級 ＋ 可執行修正要求）

### F-1 【BLOCKER／必須修正】`/api/v1/meta` 契約與實作漂移 → DoD-3、DoD-6 未達標

**證據**
- `crates/lt-api/src/routes/meta.rs:24`：`description = "回傳服務名稱與版本。受 Bearer Token 保護。"`
- `crates/lt-api/src/routes/meta.rs:26-28`：宣告 `responses(200, 401)`
- `crates/lt-api/src/routes/meta.rs:18`：**「註：認證／RBAC 中介層於 M02-identity 落地；本骨架先宣告契約（`bearerAuth`）」** ← M01 明文將此責任指派畀 M02（即本 US）
- `crates/lt-api/src/middleware.rs:83-96`：`rbac_scope` 只保護 (a) 帶 `RequiredPermission` extension 嘅路由、(b) 路徑以 `/api/v1/identity/` 開頭、(c) `/api/v1/auth/me`；**其餘路徑（含 `/api/v1/meta`）直接 `next.run(request)`** → `/api/v1/meta` 現時**完全公開、無需 Bearer**
- `openapi/openapi.json`：`GET /api/v1/meta` 嘅 operation **冇 `security` 欄位**（其他 23 個 operation 都有）→ 契約亦冇標明所需認證

**影響**：合約層面 —— 一個「自己宣告受保護」嘅端點實際冇保護，同時 OpenAPI 亦冇標註任何認證要求，直接抵觸 DoD-3 同 DoD-6。資料層面只洩漏 `name` + `version`（無敏感資料、無提權），故屬合約缺陷而非安全事故。

**修正要求（必須，二選一，推薦 A）**
- **A（最推薦）**：真正保護 `/api/v1/meta`。
  1. `crates/lt-api/src/middleware.rs`：將受保護路徑由「只有 `/api/v1/auth/me`」改為一個明確清單（例如 `const PROTECTED_PATHS: [&str; 2] = ["/api/v1/auth/me", "/api/v1/meta"];`），並喺 `identity` 前綴規則之外加入 `/api/v1/meta`。
  2. `crates/lt-api/src/routes/meta.rs`：`#[utoipa::path(...)]` 加 `security(("bearerAuth" = []))`。
  3. 重新生成 `openapi/openapi.json`：`cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json`，再 `npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json`。
  4. 補一個回歸測試：`GET /api/v1/meta` 無 Bearer → 401、有 Bearer → 200（放 `crates/lt-api/tests/m00_us_002.rs` 或 `api.rs`）。
  5. 確認 `crates/lt-api/tests/api.rs:87` 同 `m00_us_001.rs:227` 仍然通過（兩者只檢查路徑存在，應不受影響）。
- **B（次選）**：如果設計上 `/api/v1/meta` 係公開端點，就改契約：`description` 改成明示公開、移除 401 response、加 `security(())`（等同 `security: []`，同其他公開端點一致），並更新 `meta.rs:18` 註釋。**但咁樣會同 M01 寫低嘅「由 M02 落地中介層」決策矛盾，建議改用 A。**

### F-2 【MEDIUM】Scope 檢查係「client 宣告式」，且查詢側過濾只存在於測試 probe → AC-3 嘅結構性弱點

**證據**
- `crates/lt-api/src/middleware.rs:135-144` + `:149-169` `check_scope_header`：只有當 request **帶** `x-store-id` / `x-warehouse-id` 標頭時先檢查；唔帶就完全唔檢查。
- `crates/lt-api/tests/m00_us_002.rs:123-141` `list_stock`：查詢過濾 `where warehouse_id = any($1)` 寫喺**測試檔**內，唔係產品碼；產品碼冇任何「按 scope 過濾查詢結果」嘅共用 helper。
- `crates/lt-api/tests/m00_us_002.rs:143-148` `adjust_stock`：寫入目標唔係由 body 決定，而係 `select warehouse_id from stock_adjustment_probe limit 1` → probe 端點本身並冇「目標資源」概念，所以「跨範圍寫入」實際只驗到「帶咗越界 scope 標頭 → 403」。

**影響**：AC-3 嘅可觀察行為已達成並有真斷言（判定 PASS），但「跨範圍寫入**必**回 403」喺架構上唔係硬保證——M04 一旦落地，若 handler 唔主動宣告 scope，或者惡意 client 唔送標頭，隔離就會失效。

**修正要求（建議列入 M04 強制前置條件，非本 US 阻塞項）**
1. 提供產品碼層嘅共用查詢過濾 helper（例如 `lt_identity::auth::AuthContext::filter_warehouses()`），令 M04 唔可以「唔記得過濾」。
2. 令 scope 檢查變成**由 request body／path 推導**而唔係由 client 標頭宣告（例如 handler 先解析目標 `warehouse_id`，中介層再比對），或至少提供一個「宣告式 scope 檢查器」要求所有業務路由必須註冊。
3. 補一個負面測試：「目標資源越界但**冇**帶 scope 標頭」→ 仍然 403。

### F-3 【LOW】AC-2「驗證資料庫零變更」喺整個 DB 層面唔成立（每個已認證請求都會寫入）

**證據（reviewer 自建 probe schema 實證，唔係讀 code 推測）**

`crates/lt-identity/src/repository.rs:15-51` `ensure_baseline()` 會執行：
```sql
insert into roles (...) values (...) on conflict (organization_id, lower(name)) do update set is_system = true;
insert into employee_roles (...) select ... on conflict (user_id) do update set role_id = excluded.role_id;
update stores s set default_pos_warehouse_id = w.id from warehouses w where ... and s.default_pos_warehouse_id is null;
```
而 `ensure_baseline` 被 `auth_context()`（`repository.rs:79`）同 `login()`（`auth.rs:128`）**每次呼叫** → 即係**每個已認證請求（包括被 403 攔截嗰個）都會寫**。

我用 `docker exec ... psql` 喺 `rev_us002_probe` schema 實跑同一組 SQL（`xmax <> 0` 判斷係咪行咗 UPDATE 分支）：

```
--- 第 1 次 ensure_baseline ---
 id | took_update_path
----+------------------
 3d91789c-... | f          ← INSERT 分支
INSERT 0 1
 user_id | took_update_path
---------+------------------
 22222.. | f              ← INSERT 分支
INSERT 0 1
UPDATE 1                  ← stores.default_pos_warehouse_id 由 NULL 改成倉庫 ID（真資料變更）

--- 第 2 次 ensure_baseline（情境已收斂，值無變化）---
 id | took_update_path
----+------------------
 3d91789c-... | t          ← UPDATE 分支（真係做咗 UPDATE）
INSERT 0 1
 user_id | took_update_path
---------+------------------
 22222.. | t              ← UPDATE 分支（真係做咗 UPDATE）
INSERT 0 1
UPDATE 0
```
（probe schema 已 `drop schema ... cascade` 清理。）

**影響**
- AC-2 嘅測試斷言係**業務表**零變更（`stock_adjustment_probe` count 前後相同）→ **AC 意圖達成 ✅**；
- 但「整個資料庫零變更」字面講**唔成立**：每個已認證請求都會對 `roles` / `employee_roles` 做 2 次 row-level UPDATE（即使值無變化）→ 造成 row bloat 同無謂寫入，亦令中介層唔係「純讀」。
- 屬 control-plane 冪等種子資料，**無安全影響**。

**修正要求（建議）**：將 `ensure_baseline` 由「每次 auth 路徑都跑」改為「只喺 migration / setup 完成時跑一次」（或加 `if not exists` 冪等守衛 + advisory lock，令第二次起唔再觸發 UPDATE），令 AC-2 嘅「零變更」由「業務表層面成立」升級為「全 DB 層面成立」。

### F-4 【MEDIUM】AC-5「關鍵字／狀態篩選」嘅測試斷言太弱（只斷言 `total >= 1`）

**證據**：`crates/lt-api/tests/m00_us_002.rs:567-585`
```rust
for path in ["roles?q=即時&status=active", "stores?q=第二&status=active",
             "warehouses?q=WH02&status=active", "employees?q=更新&status=active"] {
    ...
    assert_eq!(status, StatusCode::OK, "{path}: {page}");
    assert_eq!(page["page"], 1);
    assert_eq!(page["page_size"], 1);
    assert!(page["total"].as_i64().unwrap() >= 1, "{path}: {page}");
}
```
→ **冇任何反向斷言**：如果 `q`／`status` 篩選完全失效（WHERE 條件被忽略），`total` 依然 ≥ 1，測試**照樣綠**。

**我自己驗證過實作係啱嘅**（用 psql 跑 `list_roles` 同一條 count SQL）：
```
 q_即時_active | q_不存在_active | q_空_inactive | q_空_active
----------------+-----------------+----------------+---------------
              1 |               0 |             0 |             3
```
→ 篩選語意**正確**（q 有命中／唔命中、status active/inactive 都分得開），**問題只喺測試冇鎖住呢個行為**。

**修正要求**：喺 `m00_us_002.rs` 補反向斷言，例如
- `GET /api/v1/identity/roles?q=不存在的關鍵字` → `assert_eq!(page["total"], 0)`
- `GET /api/v1/identity/stores?status=inactive` → 只包含已停用門店（`assert!(items.iter().all(|s| s["is_active"] == false))`）
- 分頁越界：`page=99` → `items` 為空、`page` 仍回 99

### F-5 【LOW】`/api/v1/auth/login` 錯誤信封失去欄位級 `details`（M00-US-001 語意輕微回歸）

**證據**：`crates/lt-api/src/routes/auth.rs` 新版本
```rust
if request.email.trim().is_empty() || request.password.is_empty() {
    return crate::error::render(ApiError::new(ErrorCode::ValidationError, "Email 與密碼不可為空"));
}
```
base 版本係
```rust
let mut error = ApiError::new(ErrorCode::ValidationError, "登入請求驗證失敗");
... .with_detail(lt_core::ErrorDetail::new("email", "Email 不可為空")) / ("password", ...)
```
→ 新版本**冇 `details` 陣列**。`docs/system-design.md` §5 嘅統一錯誤信封契約包含「`details`（欄位級驗證錯誤清單）」，而 M00-US-001 其他端點（`/api/v1/setup`）仍然有。現有測試冇覆蓋登入呢個分支，所以**冇被測試捉到**。

**影響**：屬 M01 既有契約嘅輕微弱化，唔影響任何 AC（AC-1 只要求 200/401）。

**修正要求**：恢復 field-level `details`（email / password 兩項），並喺 `m00_us_002.rs` 或 `m00_us_001.rs` 補一條斷言（登入空 email → 422 且 `details[].field` 含 `email`）。

### F-6 【LOW】前端無 `/w/identity` URL 路徑（與 prototype 命名不一致）

**證據**
- `prototype/open-lemontree/src/App.tsx:40` + `demo/routes.ts:29` + `WebAdminShell.tsx:34`：prototype 有真路由 `/w/identity`（WebAdminShell 側欄亦有「用戶與 RBAC 權限」入口）。
- `web-admin/src/App.tsx`：**完全冇 import `IdentityPage`**（coordinator 嘅觀察 #1 屬實），但 **唔代表唔可达** —— `web-admin/src/pages/Dashboard.tsx:5,22-31,49` 有 `import { IdentityPage } from "./IdentityPage"` + `useState<"dashboard" | "identity">` + 「權限與門店管理」按鈕 → `Dashboard` → `IdentityPage` 嘅點擊路徑存在，而 `App.tsx` 會 render `Dashboard`。**→ coordinator 觀察 #1 判定：唔成立，前端係可达嘅 ✅**
- 但 R5／`docs/DESIGN.md:109` 講嘅 surface 路徑係 `/w/identity`，實作係 Dashboard 內部切換（無 URL 變化、無瀏覽器 history、不可深連結）。`web-admin` 目前成個 app 都係 `screen` state 冇 router（`App.tsx:8` `type Screen = ...`），所以呢個差異係「web-admin 仲未有 router 基建」嘅結果，唔係本 US 偷懶。

**修正要求（建議，非阻塞）**：M00-US-002 範圍內可接受；但要喺 backlog / DESIGN.md 記錄「`/w/identity` URL 路由待 web-admin 引入 router 時補上」，避免日後對帳時當成缺陷。

### F-7 【LOW／作者報告誠信度】作者報告一項無法核實嘅聲稱 + 一項未有 Gate 4 證據

- `reports/M00-US-002-worker-report.md:14`「實作前紅燈：7 個編譯錯誤」—— 本 worktree 冇 TDD 紅燈嘅 git 歷史（分支只有 `Initial commit`），**無法獨立核實**。屬 Gate 1 過程性聲明，無法事後驗證，僅作記錄。
- 報告其餘所有數字（fmt / clippy / 各 binary passed 數 / build 產物 hash / redocly 輸出 / OpenAPI 可重現）我**全部獨立重跑並完全一致** ✅ —— 報告**冇誇大**。
- **Gate 4 缺口**：作者**冇跑 playwright-cli E2E**（報告 `:88` 已自認漏）。`dav-reviewer/gates.md` Gate 4 寫明「UI 任務必跑 playwright-cli E2E（連截圖證據）」，本 US **有 UI**（IdentityPage 297 行 + 4 分頁 CRUD）。豁免條款只畀「純後端／CLI／腳本」任務。→ 建議補做（見 §6 限制）。

### F-8 【INFO／既存 M01 問題，唔歸責於本 US】測試 schema 洩漏（`lt_test_*` 殘留）

**證據**：`lemon` 測試庫殘留 8 個 `lt_test_*` schema（每個 13–14 張表 = 已套用 identity migration）。
逐一查 `teardown()` 呼叫數 vs DB 測試數：
- `crates/lt-api/tests/m00_us_002.rs`：5 個 DB 測試、**5 個 `teardown()`** → 0 洩漏（實測：跑一次單檔前後 `lt_test_*` 計數 `BEFORE=8 → AFTER=8`，**零洩漏** ✅）
- `crates/lt-api/tests/m00_us_001.rs`：8 個 DB 測試、**5 個 `teardown()`** → 每輪洩漏 3 個（**既存 M01**）
- `crates/lt-api/tests/server_startup.rs`：3 個 DB 測試、**0 個 `teardown()`** → 每輪洩漏 3 個（**既存 M01**）
- `crates/lt-foundation/tests/setup.rs`：8 / 6；`tests/auth.rs`：4 / 2 → 每輪洩漏 4 個（**既存 M01**）

**影響**：屬 M01 測試衛生問題（每輪全量測試會在測試庫累積 schema），**唔係 M00-US-002 引入**，亦**唔影響**本 US 嘅判定。新增嘅 `m00_us_002.rs` 測試係乾淨嘅。

**修正要求（建議另開 tech debt）**：為 `m00_us_001.rs` / `server_startup.rs` / `lt-foundation/tests/{setup,auth}.rs` 補 `teardown()`，或喺 `TestDb` 加 Drop 兜底。

---

## 6. 限制與未核對項（如實聲明）

1. **冇跑瀏覽器 E2E（playwright-cli）**。本次審核用靜態 code 閱讀確認前端可達性（App → Dashboard → IdentityPage）＋ `typecheck`/`lint`/`build` 三項全綠；**冇實際點過瀏覽器入面嘅 CRUD 流程**。依 `dav-reviewer/gates.md` Gate 4 要求，UI 任務應補做 E2E（見 F-7）。
2. **冇跑 `docker compose`**（依派工指示；worktree 內冇 `.env`）。已用運行中嘅 `open-lemontree-postgres-1`（127.0.0.1:5433）做真 Postgres 驗證，測試用獨立 schema + `drop schema cascade` 隔離。
3. **冇起真實 API server 打 HTTP**。AC 判定基於「整合測試（真 DB＋真 router）＋ 實作 code 閱讀」。唯一一個「實作 vs 契約」嘅運行期問題（`/api/v1/meta`）係**由 code 閱讀 + OpenAPI dump 推斷**，未經 HTTP 實測 —— 但 `middleware.rs:83-96` 嘅保護路徑規則同 `meta.rs` 嘅 path 對照係決定性嘅，信心高。
4. **`/api/v1/meta` 嘅判定**：我按「合約與實作必須一致」判 F-1 阻塞。若協調者認為「受保護 API」只指「實際受保護嘅 API」（即 meta 唔算），則 F-1 可降級為 LOW，合約總判定可改為 pass —— **呢個係唯一一個會影響總判定的詮釋點，其餘所有結論不變**。
5. 全量 `cargo test --workspace` 跑咗 **2 次**（第 1 次確認綠、第 2 次 capture 完整 per-binary 輸出）；`npm ci` 跑咗 **1 次**。全部喺時限內完成。
6. **冇改任何代碼／migration／docs／前端／openapi 檔案**；唯一寫入係本報告 `reports/M00-US-002-review.md`。冇 `git add/commit/push/stash`。`git status --short` 與審核開始時一致。
7. 我喺 `lemon` 測試庫建立過一個 `rev_us002_probe` scratch schema 做 SQL 實證，已 `drop schema ... cascade` 清理；未觸碰 `public` schema 或 docker 容器內嘅資料。

---

## 7. 交付建議（Gate 4 remediation 由用戶／協調者決定）

**建議修正次序**
1. **必修（解除阻塞）**：F-1 —— 保護 `/api/v1/meta` ＋ 補 `security(("bearerAuth" = []))` ＋ 重新生成 `openapi/openapi.json` ＋ 重新 redocly lint ＋ 補 401/200 回歸測試。
2. **應修（提升可攜性）**：F-4 —— 補篩選反向斷言；F-3 —— 將 `ensure_baseline` 移出每次請求路徑。
3. **建議修（合規／體驗）**：F-5 —— 恢復登入 field-level `details`；F-2 —— 產品碼 scope 過濾 helper ＋ M04 前置條件；F-6 —— 記錄 `/w/identity` 路由待補；F-7 —— 補 playwright E2E。

**覆核門檻（建議）**：F-1 修正並重跑 `cargo fmt --all --check` / `cargo clippy --workspace --all-targets -- -D warnings` / `cargo test --workspace` / `gen-openapi` diff / `redocly lint` / `npm run typecheck && npm run lint && npm run build` 全部綠後，F-1 可關，F-2–F-7 轉為 follow-up。
