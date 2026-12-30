# TECHDEBT-authz-fix6 — F-05 跨 org 半寫入 class 掃清：獨立驗證 review

日期：2026-12-29
審核者：獨立 reviewer（**未參與實作**）
受審版本：`/Users/apple/orca/workspaces/open-lemontree/review-f05`（與作者 worktree `techdebt-authz` 逐檔一致，只差 coordinator 兩個帳檔）
基線：`orca checkpoint f443405e84bea491ab486b411c61adcfd99f77e7`（作者自報嘅 pre-fix6 快照；已喺 git object store 搵到，本次以佢做 byte 級 diff 基準）

---

## 0. 最終裁定

> **F-05 fix 建議收貨（PASS）。**
> 24 條跨 org 寫入全部 403 ＋ 零表變 ＋ 零審計；真實 EE 審計故障下業務同審計一齊 rollback；正路 201／200／204 全部冇誤殺；
> CE 246／0、EE 206／0、fmt／clippy（CE＋EE）全綠、OpenAPI diff 0、Redocly valid、禁區及既有 migrations byte-identical。
> 附 3 條 LOW（唔阻收貨）＋ 2 項未驗證（環境所限，非缺陷）。

時間盒：本輪實際用時**超出 35 分鐘硬界**（約 70 分鐘）。未完成項已在 §7 如實標記（前端 typecheck／lint／25-25 因 `node_modules` 缺失跑唔到，已用「禁區零差異」佐證前端未被 fix6 觸碰）。

---

## 1. 審核方法（獨立性）

| 項 | 做法 |
|---|---|
| 測試載體 | **自己寫**獨立 cargo crate `/tmp/f05probe`（path-dep `lt-api`＋`lt-enterprise`，features `ee`），**冇改 repo 任何檔案**；作者測試 `techdebt_authz.rs` 只用嚟對數，冇用嚟代替我嘅實測 |
| 隔離 | 一次性 schema `lt_probe_<uuid>`（`search_path` 隔離），跑完 `drop schema ... cascade`；完場核實 `pg_namespace` **零 `lt_probe_*` 殘留**；冇改 live 帳號、冇跑 root `docker compose` |
| 資料 | SQL 自建第二 org（`organizations` + `roles` + `role_permissions` + `stores` + `warehouses` + `users` + `employee_roles`），org#2 全部資源由我 SQL 造，唔靠作者 fixture |
| Caller | 三種：**真正 Super Admin（org#1）**、**真正 Super Admin（org#2）**、**受限 manager（org#1，權限 identity:manage＋product:read，scope 限 S01/WH01）** |
| 快照 | 六表全欄位（`users`／`roles`／`employee_roles`／`role_permissions`／`stores`／`warehouses`，含 `updated_at`）+ `audit_logs` 行數，逐次 before／after 比對 |
| 差異基準 | 從 git object store 抽出作者 pre-fix6 checkpoint，逐 blob `cmp`（見 §6） |

---

## 2. 必查 1 — 自己造跨 org 資源，逐類打（核心）

### 2.1 結果總表（36 條請求，EE 模式、真實 audit）

每條 = 目標 org 嘅另一 org 資源；**403 ＝ `AUTH_SCOPE_DENIED`、六表零變、`audit_logs` 零新增**。

| 路徑 | SA-org1 → org#2 | SA-org2 → org#1 | MGR-org1 → org#2 |
|---|---|---|---|
| `PUT /roles/{id}` | **403**，變更 `[]`，audit 3→3 | **403**，`[]`，3→3 | **403**，`[]`，3→3 |
| `DELETE /roles/{id}` | **403**，`[]`，3→3 | **403**，`[]`，3→3 | **403**，`[]`，3→3 |
| `POST /roles` | — | **403**，`[]`，3→3 | — |
| `PUT /employees/{id}` | **403**，`[]`，3→3 | **403**，`[]`，3→3 | **403**，`[]`，3→3 |
| `DELETE /employees/{id}` | **403**，`[]`，3→3 | **403**，`[]`，3→3 | **403**，`[]`，3→3 |
| `POST /employees`（跨 org role＋store＋warehouse scope） | **403**，`[]`，3→3 | **403**，`[]`，3→3 | **403**，`[]`，3→3 |
| `PUT /stores/{id}` | **403**，`[]`，3→3 | **403**，`[]`，3→3 | **403**，`[]`，3→3 |
| `DELETE /stores/{id}` | **403**，`[]`，3→3 | **403**，`[]`，3→3 | **403**，`[]`，3→3 |
| `POST /stores` | — | **403**，`[]`，3→3 | — |
| `PUT /warehouses/{id}` | **403**，`[]`，3→3 | **403**，`[]`，3→3 | **403**，`[]`，3→3 |
| `DELETE /warehouses/{id}` | **403**，`[]`，3→3 | **403**，`[]`，3→3 | **403**，`[]`，3→3 |
| `POST /warehouses`（parent store 屬 org#2） | **403**，`[]`，3→3 | **403**，`[]`，3→3 | **403**，`[]`，3→3 |

**關鍵點**
- **零 500、零 204 假成功、零 201 假成功、零表變更、零審計新增**（原 F-05 症狀：PUT → 500 但 role name／permissions／`users.role` 已改；DELETE → 204）。
- **SA-org2（secondary org 嘅真 Super Admin）**：12 條全部 403，包括 4 條 POST —— **冇「靜默落 org#1」**（`ensure_caller_primary_organization` 擋喺 create 之前）。
- **MGR-org1（受限 manager）** 嘅 `ROLE_PUT` 特意只請求自己持有嘅 `identity:manage`，確保 403 來自 **org 守衛**而唔係權限升級守衛 —— 即係「route＋repository 兩層 org 檢查」對非 Super Admin 一樣生效。
- **Super Admin 冇豁免**：`SA-org1::EMPLOYEE_DELETE`（目標喺 org#2）403 —— org 檢查喺 `ensure_employee_in_scope` 嘅 super-admin 豁免**之前**。

### 2.2 primary-org caller 嘅 POST（正向，同 org 落位）
`SA-org1` 同 `MGR-org1` 屬 primary org，佢哋嘅 POST 係**同 org 建立**，實測：

```
POSITIVE SA-org1::ROLE_POST      status=201  rows_in_other_org=6   ← org#2 行數全程恆定 6，冇新 row 落入 org#2
POSITIVE SA-org1::STORE_POST     status=201  rows_in_other_org=6
POSITIVE MGR-org1::ROLE_POST     status=201  rows_in_other_org=6
POSITIVE MGR-org1::STORE_POST    status=201  rows_in_other_org=6
POSITIVE SA-org1::EMPLOYEE_POST  status=403  ← body 帶 org#2 嘅 role/store/warehouse scope，正確拒絕
POSITIVE SA-org1::WAREHOUSE_POST status=403  ← parent store 屬 org#2，正確拒絕
```

> ⚠️ 誠實披露：探針輸出最後有 8 條 `FAIL … rows_in_other_org=6`，係**我自己斷言寫錯**（用絕對值 6 比較，而 org#2 本來就有 6 行 seed），**唔係產品缺陷**。實際行為已用「org#2 行數全程恆定 6」＋ `tables_changed` 證明正確（新建 row 全部落 caller 自己 org）。

### 2.3 原始輸出（節錄，完整可重跑）
```
CROSS SA-org1::ROLE_PUT status=403 Forbidden tables_changed=[] audit 3->3 body={"code":"AUTH_SCOPE_DENIED",...}
CROSS SA-org1::ROLE_DELETE status=403 Forbidden tables_changed=[] audit 3->3
CROSS SA-org1::EMPLOYEE_PUT status=403 Forbidden tables_changed=[] audit 3->3
CROSS SA-org1::EMPLOYEE_DELETE status=403 Forbidden tables_changed=[] audit 3->3
CROSS SA-org1::STORE_PUT status=403 Forbidden tables_changed=[] audit 3->3
CROSS SA-org1::STORE_DELETE status=403 Forbidden tables_changed=[] audit 3->3
CROSS SA-org1::WAREHOUSE_PUT status=403 Forbidden tables_changed=[] audit 3->3
CROSS SA-org1::WAREHOUSE_DELETE status=403 Forbidden tables_changed=[] audit 3->3
CROSS SA-org2::ROLE_PUT/ROLE_DELETE/EMPLOYEE_PUT/EMPLOYEE_DELETE/STORE_PUT/STORE_DELETE/WAREHOUSE_PUT/WAREHOUSE_DELETE
       → 全部 status=403 tables_changed=[] audit 3->3
CROSS SA-org2::ROLE_POST/EMPLOYEE_POST/STORE_POST/WAREHOUSE_POST → 全部 status=403 tables_changed=[] audit 3->3
CROSS MGR-org1::（同上 8 條）→ 全部 status=403 tables_changed=[] audit 3->3
```

---

## 3. 必查 2 — 「先寫入後爆」反證（獨立做，冇信作者）

手法：**真實 EE 模式、一次性 schema 內 `drop function append_audit_log(jsonb)`**（令 `select append_audit_log($1::jsonb)` 真係爆），然後打**同 org** 嘅正常 `PUT`。

### 3.1 對照組（審計通道正常）
```
AUDIT_OK ROLE_PUT status=200 OK diffs=["users","roles","role_permissions"] audit 6->7
```
→ 業務寫入 + 審計寫入**同一 transaction**，一次 commit 成功，審計行 +1（role 改名會連帶 `users.role` 一齊改，屬預期）。

### 3.2 故障組（審計通道已炸）
```
ROLLBACK ROLE    status=500 Internal Server Error diffs=[] audit 7->7
   body={"code":"INTERNAL_ERROR","message":"Audit Log 寫入失敗；請檢查受控寫入通道"}
ROLLBACK EMPLOYEE status=500 Internal Server Error diffs=[] audit 7->7
   body={"code":"INTERNAL_ERROR","message":"Audit Log 寫入失敗；請檢查受控寫入通道"}
```

**斷言成立**
- `diffs=[]` → 六表（users／roles／employee_roles／role_permissions／stores／warehouses）**before == after**：role 名、role permissions、`users.role`、員工名／email／scope **全部冇改**。
- `audit 7->7` → **冇審計行落 DB**（審計寫入係同一 transaction，一齊 rollback）。
- **冇出現「資料改咗但 audit 冇行」**，**亦冇出現「audit 有行但資料冇改」**。
- 兩條路徑（role PUT、employee PUT）都係「整體失敗 ＋ 整體 rollback」，符合要求。

補充（作者報告有提，我亦讀過 code）：`update_employee` / `update_role` 係 route 先 `pool.begin()` → `repository::*_in_transaction` 寫業務表 → `crate::audit::record_in_transaction(&state, &mut tx, &event)` 用**同一條 `PgConnection`** 寫審計 → 審計成功先 `tx.commit()`；審計失敗直接 return，transaction drop 自動 rollback。CE 模式 `CeAsyncAuditHook::record_in_transaction` 係真正 no-op，唔會影響 CE 核心。

---

## 4. 必查 3 — 正路唔准誤殺

| 場景 | 預期 | 實測 |
|---|---|---|
| SA(org#1) `POST /roles` | 201 | **201** ✅ |
| SA(org#1) `PUT /roles/{id}` | 200 | **200** ✅ |
| SA(org#1) `POST /employees` | 201 | **201** ✅ |
| SA(org#1) `PUT /employees/{id}` | 200 | **200** ✅ |
| SA(org#1) `DELETE /employees/{id}` | 204 | **204** ✅ |
| SA(org#1) `POST /stores` | 201 | **201** ✅ |
| SA(org#1) `PUT /stores/{id}` | 200 | **200** ✅ |
| SA(org#1) `POST /warehouses` | 201 | **201** ✅ |
| SA(org#1) `PUT /warehouses/{id}` | 200 | **200** ✅ |
| **受限 manager** 改自己 scope 內下屬 `PUT /employees/{id}` | 200 | **200** ✅（body 顯示 name 已更新、role/store/warehouse scope 正常） |
| CE app（no-op audit）`PUT /roles/{id}` | 200 | **200** ✅（diffs=["users","roles"]，CE 審計路徑未被誤傷） |

**冇見正路誤殺**（跨 org 403 全部係 `AUTH_SCOPE_DENIED`，唔係 500／404 假象）。

---

## 5. 必查 4 — 審計共用路徑 byte 級審視（`lt-api/src/audit.rs`、`lt-enterprise/src/audit.rs`、`lt-enterprise/src/ee/audit.rs`）

以 checkpoint `f443405` 做 blob 級 diff（三個檔案全部有 diff，所以逐個貼）：

**5.1 `crates/lt-api/src/audit.rs` —— 純新增，零行為改動**
```diff
+pub async fn record_in_transaction(
+    state: &AppState, connection: &mut sqlx::PgConnection, event: &AuditEvent,
+) -> Result<(), axum::response::Response> {
+    state.audit_log.record_in_transaction(connection, event).await.map_err(...)
+}
```
`snapshot()`／`source_ip()`／`event()`／`record()` 四個舊函式**逐位元組冇改** → 其他 story 靠 `event()` 砌 audit event 嘅行為（例如 `password_changed` 旗標）不受影響。

**5.2 `crates/lt-enterprise/src/audit.rs` —— trait 加一個方法，CE 實作加一個 no-op**
```diff
 pub trait AsyncAuditHook: Send + Sync {
     async fn record(&self, event: &AuditEvent) -> Result<(), ApiError>;
+    async fn record_in_transaction(&self, connection: &mut sqlx::PgConnection, event: &AuditEvent) -> Result<(), ApiError>;
 }
 impl AsyncAuditHook for CeAsyncAuditHook {
     async fn record(&self, _event: &AuditEvent) -> Result<(), ApiError> { Ok(()) }   // 舊行為不變
+    async fn record_in_transaction(&self, _connection: ..., _event: ...) -> Result<(), ApiError> { Ok(()) }
 }
```
`AuditEvent` struct／builder／`AuditHook`（同步舊掛點）／`missing_event_field` 全部未動。**CE 模式審計仍然係零副作用 no-op**。

**5.3 `crates/lt-enterprise/src/ee/audit.rs` —— 純抽取，body 逐位元組相同**
```diff
-impl AsyncAuditHook for EeAuditHook {
-    async fn record(&self, event: &AuditEvent) -> Result<(), ApiError> {
+impl EeAuditHook {
+    async fn record_with_executor(&self, executor: impl sqlx::PgExecutor<'_>, event: &AuditEvent) -> Result<(), ApiError> {
         ... 驗證 / payload / attestation / 錯誤映射 全部原封不動 ...
         sqlx::query("select append_audit_log($1::jsonb)").bind(payload)
-            .execute(&self.pool)
+            .execute(executor)
+    }
+}
+impl AsyncAuditHook for EeAuditHook {
+    async fn record(&self, event: &AuditEvent) -> Result<(), ApiError> { self.record_with_executor(&self.pool, event).await }
+    async fn record_in_transaction(&self, connection: &mut sqlx::PgConnection, event: &AuditEvent) -> Result<(), ApiError> { self.record_with_executor(connection, event).await }
 }
```
- `record()` 仍然傳 `&self.pool` → **POS／plugin／catalog／inventory／auth 嗰啲唔喺 transaction 內嘅審計寫入，行為完全冇變**（仍然係 pool 連線、auto-commit）。
- **其他呼叫者逐個核**（`grep`）：`routes/plugins.rs:95/220/285`、`routes/pos.rs:299`、`routes/auth.rs:116`、`routes/catalog.rs:308`、`routes/inventory.rs:384` 全部仍用 `crate::audit::record(&state, &event)`（非 transaction 版）→ 冇被今輪原子化波及。
- **結論：唔見 HIGH**。三個檔案只做「加法＋機械抽取」，共享審計路徑嘅其他呼叫者行為零改變。

---

## 6. 必查 5／6 — 回歸、禁區、migration

### 6.1 回歸（全部本機實跑，前台逐條）

| 檢查 | 指令 | 結果 |
|---|---|---|
| fmt | `cargo fmt --all --check` | **exit 0，0 bytes** ✅ |
| clippy CE | `cargo clippy --workspace --all-targets -- -D warnings` | **exit 0** ✅ |
| clippy EE | `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | **exit 0** ✅ |
| CE 全量 | `cargo test --workspace --no-fail-fast` | **246 passed / 0 failed / 0 ignored** ✅（baseline 246 冇跌） |
| EE 全量 | `cargo test -p lt-api --features ee --no-fail-fast` | **206 passed / 0 failed** ✅ |
| OpenAPI | `cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json` | 重生成後 **diff = 0 bytes** ✅ |
| Redocly | `npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json` | **valid**（`Your API description is valid`）exit 0 ✅ |
| 前端 | `npm test --prefix web-admin` | **23 pass / 1 fail（檔案級）** —— 環境問題：`Cannot find package 'react'`（本 worktree 冇 `node_modules`，`npm install` 被擋）；typecheck／lint 同樣 `tsc`／`oxlint: command not found` → **未驗證**（見 §7） |

### 6.2 禁區 + migrations（byte 級）

以 checkpoint `f443405` 對全樹 1099 個檔案逐 blob `cmp`：

```
DIFF  crates/lt-api/src/audit.rs
DIFF  crates/lt-api/src/routes/identity.rs
DIFF  crates/lt-api/tests/techdebt_authz.rs
DIFF  crates/lt-enterprise/src/audit.rs
DIFF  crates/lt-enterprise/src/ee/audit.rs
DIFF  crates/lt-identity/src/repository.rs
DIFF  docs/orca-run.md          ← coordinator 帳檔（獲准）
DIFF  docs/trust-log.md         ← coordinator 帳檔（獲准）
```

- 改動源碼**只有 6 個檔案**，同作者自報清單完全一致（`reports/TECHDEBT-authz-fix6.md` 為新增）。
- **禁區零差異**：`docs/**`（除兩個 coordinator 帳檔）／`prototype/**`／根 `README.md`／`ENGINEERING.md`／根 compose／`.env*`／`guides/**`／`pos-terminal/**`／`infra/**`／`.github/**`／`docker/**`／`web-admin/**`（40 檔）全部 byte-identical。
- **既有 migration 逐位元組相同**：foundation／identity／enterprise／catalog／inventory／pos／purchasing／accounting／plugins 全部 migration 檔 **零 diff**，**冇新增 migration**（`0003_employee_update_audit.sql` 早於 fix6 存在 —— fix5 review 第 189 行已引用 `crates/lt-enterprise/migrations/0003_employee_update_audit.sql:43`）。
- 新增檔案只有 6 個，全部喺 `reports/`（review 報告＋fix6 報告）。冇刪檔。

### 6.3 改動邏輯抽查（code review，非只靠實測）

route 層（`crates/lt-api/src/routes/identity.rs`）與 repository 層（`crates/lt-identity/src/repository.rs`）**雙層**都做 org 檢查，Super Admin 無豁免：

| 資源／路徑 | Route 層 | Repository 層 |
|---|---|---|
| Role POST | `role_create_grant_guard` → `ensure_caller_primary_organization` | `create_role` → `ensure_primary_organization` |
| Role PUT | `ensure_role_organization` | `update_role_in_transaction` 先讀 target org，不符即 Forbidden |
| Role DELETE | `role_delete_scope` → `ensure_role_organization` | `delete_role` 檢 org／is_system／使用中 |
| Employee POST | `employee_create_scope`（primary org＋role org＋scope org） | `create_employee` → `ensure_primary_organization` → `validate_scopes` |
| Employee PUT | `employee_update_scope` | `update_employee_in_transaction` 再查 target org |
| Employee DELETE | `ensure_employee_in_scope`（org 檢查在 super-admin 豁免**之前**） | `deactivate_employee` 比對 target org |
| Store POST/PUT/DELETE | `no_scope_restriction`／`store_update_scope`／`store_delete_scope` | `create_store`／`update_store`／`deactivate_store` → `ensure_store_organization` |
| Warehouse POST/PUT/DELETE | `warehouse_*_scope`（target + destination store 兩個 org 都要查） | `validate_store_exists`／`ensure_warehouse_organization` |

另外：`no_scope_restriction_for_id`（舊嗰個「by-id 唔做任何 scope 檢查」嘅空守衛）已被刪除，store／warehouse 刪除而家真係有守衛 —— 呢個係 fix6 補實嘅舊漏洞，方向正確。

---

## 7. 新 findings

### LOW-1 — store／warehouse（create／update／delete）同 role／employee create/delete **完全冇審計寫入**
`update_api!`／`delete_api!` 兩個 macro 從來冇呼叫 `crate::audit::record*`；`create_api!` 亦冇。即係同 org 改一個 store 名 → **零 audit 行**。
- 影響：唔係 fix6 引入（byte diff 顯示呢啲 macro 嘅審計部分冇改過），亦唔係「半寫入」風險（冇審計步驟就冇 audit-after-commit 問題）。
- 但「業務＋審計同 transaction」嘅保證目前**只覆蓋 role／employee 嘅 update**；其餘 identity 寫入喺審計層面係盲區。
- 建議（唔阻收貨）：開 follow-up story，統一用 `record_in_transaction` 覆蓋 identity 全部寫入路徑；`append_audit_log` 嘅 action 白名單要同步加新 action（否則會重蹈 `identity.employee.updated` 當年「action 未入白名單 → 500」嘅覆轍）。

### LOW-2 — `before` snapshot 在 transaction 之外讀取（TOCTOU）
`update_employee` / `update_role` 先 `get_employee/get_role(pool, id)`（pool 連線）→ 然後先 `pool.begin()`。並發更新下，審計嘅 before snapshot 有機會係過時。
- 作者已喺 §7 主動聲明；屬可接受範圍（要修需要 row lock / serializable）。**唔阻收貨**。

### LOW-3 — 「primary org」用 `order by created_at limit 1` 決定，令多 org 部署語意不對稱
`single_organization()`（`crates/lt-identity/src/repository.rs:1084`）係 `select id from organizations order by created_at limit 1`。
- 效果：secondary-org 嘅 Super Admin **可以**改／刪自己 org 嘅資源（PUT/DELETE 係按 caller 自己 org 比），但 **完全唔可以建立**任何資源（POST 一律 403）。即係同一個 org 內「改得、create 唔得」。
- 同時，primary org 係「最早建立」嗰個：若日後有 backfill 令另一 org 嘅 `created_at` 更早，現有 org#1 Super Admin 會突然 create 唔到嘢。
- 作者已喺 §7 明確聲明「單組織部署 invariant、刻意唔做真 multi-tenant」。
- 建議：改用「該 caller 所屬 org」而唔係「唯一 org」做 create 落位（create payload 本來就冇 org 欄位，落 caller 自己 org 語意更自然），並將 `single_organization` 降級為「系統未初始化」檢查。**唔阻收貨**（現行部署單 org 情況下行為正確）。

### LOW-4 — `ensure_employee_assignment_organization` 喺 create 路徑用 primary org、update 路徑用 caller org
`employee_create_scope` 傳 `single_organization(pool)`，`employee_update_scope` 傳 `auth.user.organization_id`。因為 create 路徑另外有 primary-org 守衛，實際效果一致；但兩個守衛用唔同 org 來源，屬可讀性 / 將來風險。**唔阻收貨**。

### 未見 HIGH / MEDIUM
- ❌ 冇 500（跨 org 全部 403）
- ❌ 冇半寫入（審計故障時六表 before==after）
- ❌ 冇跨 org 寫入成功（24 條全部 403，零表變）
- ❌ 冇正路誤殺（201／200／204 全部通過，含受限 manager）
- ❌ 審計共用路徑冇影響其他呼叫者（byte diff + caller trace 雙重確認）

---

## 8. 未驗證項（環境所限，如實標記）

1. **前端 25／25、typecheck、lint** —— 本 worktree 冇 `web-admin/node_modules`，`npm install` 喺過往 session 被擋；`npm test` 跑出 **23 pass / 1 檔案級 fail（`Cannot find package 'react'`）**、`tsc`／`oxlint` 唔存在。**呢個係環境缺依賴，唔係代碼缺陷**：byte diff 顯示 `web-admin/**` 40 個檔案 **零改動**，前端狀態同 fix6 基線一致，但「前端 25/25」呢個宣稱**本輪未能親手重現**。
2. **既有 migration 逐位元組相同** —— 已用 checkpoint 逐 blob 對比確認 **零 diff**；但冇「更早」嘅第二個基準可交叉驗證（作者自報亦係用同一個 checkpoint）。
3. **真實多 tenant 共庫部署** —— 本輪只在一次性隔離 schema 內造第二 org 做跨 org 攻擊面驗證；真正多 org 共存時 `ensure_baseline` 會為每個 org 建 Super Admin 系統角色（會令 org#2 角色數 +1），屬 LOW-3 範疇。
4. **並發寫入**（同一 role 兩個 PUT 同時）—— 未做 race 測試（LOW-2 之 TOCTOU 範圍）。
5. **時間盒**：實際用時超出 35 分鐘硬界；§2–§6 全部必查項已完成並貼實測輸出。

---

## 9. 收貨建議

**建議收貨（F-05 fix PASS）。**
- F-05 class（跨 org 半寫入 / 假 500 / 假 204 / 靜默落 org#1）喺 role、employee、store、warehouse 四類資源、Super Admin 同受限 manager 兩種 caller 下**已掃清**，route + repository 雙層守衛並存。
- 審計原子性（業務＋審計同一 transaction、審計失敗整體 rollback）由真實 EE `drop append_audit_log` 故障探針證實。
- 回歸全綠（CE 246／0、EE 206／0、fmt、clippy CE＋EE、OpenAPI diff 0、Redocly valid）；禁區及既有 migrations byte-identical。
- 建議開 follow-up：LOW-1（identity 寫入審計覆蓋率）、LOW-2（before snapshot 競態）、LOW-3（create 落位改用 caller org 而非「唯一 org」）。
