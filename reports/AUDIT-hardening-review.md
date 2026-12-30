# AUDIT-hardening 獨立驗證 review（TD-A1／TD-A2）

**審核者**：獨立 reviewer（未參與實作）
**日期**：2026-12-29
**審核對象**：`freedomw1987/audit-hardening`（作者報告：`reports/AUDIT-hardening.md`）
**審核工作區**：`/Users/apple/orca/workspaces/open-lemontree/review-audit`
**時間**：50 分鐘盒（**實際超時約 105 分鐘**；超時原因見 §11 未驗證項）

---

## 0. 最終裁定

> ## **TD-A1／A2 建議收貨（PASS）**
>
> 覆蓋率正確（12/12）、零洩密（13 條真實審計行 × 14 個敏感 pattern = 0 命中）、
> TD-A2 真修（獨立兩連線實測 ＋ mutation 紅→還原 SHA-256 一致→綠）、
> rollback 成立（app 層 12/12 ＋ 獨立 DB 層 4 種資源）、
> migration 乾淨（既有 29 個逐位元組相同、新 0004 有 version gate、零 backfill）、
> 回歸全綠（CE 252/0、EE 225/0、fmt／clippy CE+EE／OpenAPI diff 0／Redocly valid／web-admin 25/25）、
> 禁區零差異（除 coordinator 兩帳檔）。
>
> **附帶 1 個 MEDIUM ＋ 5 個 LOW 新 finding（§9），全部在 TD-A1／A2 範圍之外，不阻擋收貨。**

---

## 1. 基準（baseline）如何建立

repo 只有 `3270093 Initial commit`，全部檔案 untracked，**冇可用 git 歷史 baseline**。
作者自報嘅基準亦未指明。審核者自行在 `refs/orca/checkpoints/*` 逐個 blob 比對建立基準：

```sh
git ls-tree -r <checkpoint> | while read -r mode type blob p; do
  [ -f "$p" ] && { git cat-file blob "$blob" | cmp -s - "$p" || echo "DIFF  $p"; }
done
```

結果（每個 checkpoint 對目前 worktree 嘅差異檔案數）：

| checkpoint | 時間 | 差異數 |
|---|---|---|
| `09bb5b22e20a594aeb432de4faa7264acf681492` | 19:05:52 | **0**（＝目前 worktree 本身） |
| **`54b90e416de4a675d10cfa1d987ce7f9eec38150`** | **18:42:49** | **8** ← **採為 baseline** |
| `c803ca03…` / `346789a2…` | 18:29 | 8 |
| `72f877c3…` / `eaec331c…` | 18:02 / 17:41 | 15（多咗 POS-tz-fix4 一批，非本次變更） |

**採用 baseline ＝ `54b90e416de4a675d10cfa1d987ce7f9eec38150`**（18:42:49，即 audit-hardening 開工前）。

### 1.1 本次變更嘅完整檔案清單（baseline → 現況）

**被修改（8 個）**：

| 檔案 | 性質 |
|---|---|
| `crates/lt-api/src/routes/identity.rs` | 核心實作 |
| `crates/lt-identity/src/repository.rs` | CRUD 改收 tx、＋4 個 `get_*_for_update` |
| `crates/lt-enterprise/src/lib.rs` | 註冊 migration version 4 |
| `crates/lt-enterprise/README.md` | 已接事件表 |
| `crates/lt-api/tests/m00_us_008.rs` | migration version 預期 3→4 |
| `crates/lt-api/tests/m00_us_008_review_fix3.rs` | migration version 預期 3→4 |
| `docs/orca-run.md` | **coordinator 帳檔**（內容為任務派發／日結效能收貨紀錄，**非作者改動**） |
| `docs/trust-log.md` | **coordinator 帳檔**（同上） |

**新增（3 個）**：

- `crates/lt-enterprise/migrations/0004_identity_write_audit.sql`
- `crates/lt-api/tests/audit_hardening.rs`
- `reports/AUDIT-hardening.md`（作者報告）

> 另見 `reports/PERF-dayclose.md` 為相對 baseline 之新增，但屬**另一條並行任務**（日結效能）產出，唔係本任務改動，亦唔喺禁區。

---

## 2. 🔴 必查項 1 — 覆蓋率（審核者自己數，唔係照抄作者）

### 2.1 identity 寫入端點全表（自行 grep ＋ 逐個讀碼）

`crates/lt-api/src/routes/identity.rs`（759 行）嘅 HTTP 寫入端點，**全部 12 個**：

| # | Method／端點 | 行號 | 審計 action | entity_type | before | after | 同 tx |
|---|---|---:|---|---|---|---|---|
| 1 | POST `/api/v1/identity/employees` | 432-442 | `identity.employee.created` | employee | `{}` | 新 model | ✅ |
| 2 | POST `/api/v1/identity/roles` | 443-453 | `identity.role.created` | role | `{}` | 新 model | ✅ |
| 3 | POST `/api/v1/identity/stores` | 454-464 | `identity.store.created` | store | `{}` | 新 model | ✅ |
| 4 | POST `/api/v1/identity/warehouses` | 465-475 | `identity.warehouse.created` | warehouse | `{}` | 新 model | ✅ |
| 5 | PUT `/api/v1/identity/employees/{id}` | 525-588 | `identity.employee.updated` | employee | tx 內鎖定後完整 model | 更新後 model ＋ `password_changed` flag | ✅ |
| 6 | PUT `/api/v1/identity/roles/{id}` | 600-658 | `identity.role.updated` | role | tx 內鎖定後完整 model | 更新後 model | ✅ |
| 7 | PUT `/api/v1/identity/stores/{id}` | 660-671 | `identity.store.updated` | store | tx 內鎖定後完整 model | 更新後 model | ✅ |
| 8 | PUT `/api/v1/identity/warehouses/{id}` | 672-683 | `identity.warehouse.updated` | warehouse | tx 內鎖定後完整 model | 更新後 model | ✅ |
| 9 | DELETE `/api/v1/identity/employees/{id}`（停用） | 720-729 | `identity.employee.deleted` | employee | **停用前完整 model** | `{}` | ✅ |
| 10 | DELETE `/api/v1/identity/roles/{id}`（**硬刪**） | 730-739 | `identity.role.deleted` | role | **刪除前完整 model** | `{}` | ✅ |
| 11 | DELETE `/api/v1/identity/stores/{id}`（停用） | 740-749 | `identity.store.deleted` | store | **停用前完整 model** | `{}` | ✅ |
| 12 | DELETE `/api/v1/identity/warehouses/{id}`（停用） | 750-759 | `identity.warehouse.deleted` | warehouse | **停用前完整 model** | `{}` | ✅ |

**審核者自己數 = 12，作者數 = 12 → 一致 ✅**（作者報告 §1 表格嘅行號同 action 亦逐項對得上）

### 2.2 有冇漏咗嘅 identity 寫入路徑？（自己 grep 全 workspace）

```sh
grep -rn --include='*.rs' -iE "(insert into|update|delete from) (stores|warehouses|users|roles)\b" crates/ | grep -v "/tests/"
```

命中全部行（逐一核對呼叫者）：

| 位置 | SQL | 呼叫者 | 有冇審計 |
|---|---|---|---|
| `lt-foundation/src/setup.rs:326/344/360` | insert users/stores/warehouses | 首次初始化（非 HTTP identity 端點） | ❌ 無審計（見 F-02） |
| `lt-identity/src/repository.rs:37/46/67` | update roles / insert roles / update stores | `ensure_baseline()`（每次 `auth_context()` 都會跑嘅自癒 bootstrap） | ❌ 無審計（見 F-02） |
| `repository.rs:196/228/237/278` | insert/update roles、cascade `update users set role`、delete roles | `create_role` / `update_role_in_transaction` / `delete_role` | ✅ 由 route #2/#6/#10 審計 |
| `repository.rs:469/526/574` | insert/update users | `create_employee` / `update_employee_in_transaction` / `deactivate_employee` | ✅ #1/#5/#9 |
| `repository.rs:865/897/914` | insert/update/deactivate stores | `create_store` / `update_store` / `deactivate_store` | ✅ #3/#7/#11 |
| `repository.rs:1000/1016/1034` | insert/update/deactivate warehouses | `create_warehouse` / `update_warehouse` / `deactivate_warehouse` | ✅ #4/#8/#12 |

**結論：identity 四類資源（store／warehouse／employee／role）冇任何未審計嘅 HTTP 寫入端點。**
所有 repository 寫入函數都**唔再自行 commit**，全部改為接收呼叫方 tx（`&mut sqlx::Transaction`），由 route 統一 `commit_audited()` 提交。

### 2.3 before／after 完整性

- **create**：before = `{}`，after = 新建 model 完整 snapshot ✅
- **update**：before = tx 內 `get_*_for_update` 鎖定後嘅完整 model；after = 更新後 model ✅
- **delete**：**before = 刪除／停用前完整 snapshot**（已實測，見 §4 實際 JSON）；after = `{}` ✅
  - `identity.role.deleted` 係**硬刪**，row 消失；migration 用 `before_snapshot.id == entity_id` 證明被刪實體 ✅
  - 員工／門店／倉庫係 soft delete，row 仍在，migration 照常做 entity-org 檢查 ✅

---

## 3. 🔴 必查項 2 — 唔准洩密

### 3.1 實際審計行（EE 整合測試真實寫入，`--nocapture` 輸出）

從 `cargo test -p lt-api --features ee --no-fail-fast -- --nocapture` 抽出嘅 **13 條真實 `audit_logs` 行**（12 端點 ＋ 1 條 TD-A2 交錯）：

```
AUDIT_SQL action=identity.role.created      before={}  after={"description":"TD-A1 role","employee_count":0,"id":"3aeb67db-…","is_active":true,"is_system":false,"name":"TD-A1 role create","permissions":["product:read"]}
AUDIT_SQL action=identity.role.updated      before={"description":"TD-A1 role","employee_count":0,"id":"e5357eb7-…","is_active":true,"is_system":false,"name":"TD-A1 role before","permissions":["product:read"]}
                                      after={"description":"changed","employee_count":0,"id":"e5357eb7-…","is_active":true,"is_system":false,"name":"TD-A1 role after","permissions":["product:read","product:write"]}
AUDIT_SQL action=identity.role.deleted      before={"description":"TD-A1 role","employee_count":0,"id":"954ae569-…","is_active":true,"is_system":false,"name":"TD-A1 role delete","permissions":["product:read"]}  after={}
AUDIT_SQL action=identity.employee.created  before={}  after={"email":"td-a1-employee-create@lemon.test","id":"fb474b4f-…","is_active":true,"name":"TD-A1 employee","role":"TD-A1 employee create role","role_id":"44b41137-…","store_ids":[],"warehouse_ids":[]}
AUDIT_SQL action=identity.employee.updated  before={"email":"td-a1-employee-update@lemon.test","id":"c119cd0f-…","is_active":true,"name":"TD-A1 employee","role":"…","role_id":"7701f187-…","store_ids":[],"warehouse_ids":[]}
                                      after={…,"name":"TD-A1 employee after","password_changed":false,…}
AUDIT_SQL action=identity.employee.deleted  before={"email":"td-a1-employee-delete@lemon.test","id":"606f5206-…","is_active":true,"name":"TD-A1 employee","role":"…","role_id":"82eb88d1-…","store_ids":[],"warehouse_ids":[]}  after={}
AUDIT_SQL action=identity.store.created     before={}  after={"code":"TDC","default_pos_warehouse_id":null,"id":"4b087880-…","is_active":true,"name":"TD-A1 store"}
AUDIT_SQL action=identity.store.updated     before={"code":"TDU","default_pos_warehouse_id":null,"id":"00fad564-…","is_active":true,"name":"TD-A1 store"}
                                      after={…,"name":"TD-A1 store after"}
AUDIT_SQL action=identity.store.deleted     before={"code":"TDD","default_pos_warehouse_id":null,"id":"649c4b68-…","is_active":true,"name":"TD-A1 store"}  after={}
AUDIT_SQL action=identity.warehouse.created before={}  after={"allow_negative_stock":false,"code":"WHC","id":"1cc8879d-…","is_active":true,"is_default":false,"name":"TD-A1 warehouse","store_id":"d6084f6b-…"}
AUDIT_SQL action=identity.warehouse.updated before={"allow_negative_stock":false,"code":"WHU","id":"9f8d7d53-…","is_active":true,"is_default":false,"name":"TD-A1 warehouse","store_id":"84692d40-…"}
                                      after={"allow_negative_stock":true,…,"is_default":true,"name":"TD-A1 warehouse after",…}
AUDIT_SQL action=identity.warehouse.deleted before={"allow_negative_stock":false,"code":"WHD","id":"98585246-…","is_active":true,"is_default":false,"name":"TD-A1 warehouse","store_id":"27900ce2-…"}  after={}
```

### 3.2 審核者自己嘅獨立洩密掃描（唔用作者嘅 assertion）

把上面 13 條行嘅 `before` + `after` 原文抽出（已剔除測試自己印嘅 counter 尾巴），再對 14 個敏感 pattern 掃：

```sh
grep -E "^AUDIT_SQL" /tmp/ltrev/ee_full.log \
  | sed -E 's/^AUDIT_SQL action=([a-z.]+) entity_id=([0-9a-f-]+) //; s/ password_hash_hits=.*$//' \
  > /tmp/ltrev/audit_json.txt
for pat in password_hash hash token secret refresh argon2 pwd credential bearer apikey session cookie authorization private_key; do
  n=$(grep -oi "$pat" /tmp/ltrev/audit_json.txt | wc -l | tr -d ' '); echo "PATTERN $pat hits=$n"
done
```

**實際輸出**：

```
PATTERN password_hash hits=0
PATTERN hash hits=0
PATTERN token hits=0
PATTERN secret hits=0
PATTERN refresh hits=0
PATTERN argon2 hits=0
PATTERN pwd hits=0
PATTERN credential hits=0
PATTERN bearer hits=0
PATTERN apikey hits=0
PATTERN session hits=0
PATTERN cookie hits=0
PATTERN authorization hits=0
PATTERN private_key hits=0
```

**命中 = 0 ✅**

### 3.3 洩密點分析（為何結構上就唔可能漏）

`crates/lt-identity/src/models.rs` 嘅對外 model **根本冇秘密欄位**：

- `Employee { id, name, email, role_id, role, is_active, store_ids, warehouse_ids }` — 冇 `password_hash`
- `Role { id, name, description, permissions, is_system, is_active, employee_count }`
- `Store { id, code, name, default_pos_warehouse_id, is_active }`
- `Warehouse { id, store_id, code, name, is_default, allow_negative_stock, is_active }`

snapshot 係 `serde_json::to_value(&model)`（`crates/lt-api/src/audit.rs:11`），而 route 只序列化**對外 model**，
從來冇序列化 `CreateEmployee`／`UpdateEmployee`（後者先有 `password: String`）。
password 只會以 `password_changed: bool` flag 出現（見 §9 F-04）。

**結論：零洩密 ✅（實測 ＋ 結構性雙重保證）**

---

## 4. 🔴 必查項 3 — TD-A2 審核者自己驗

### 4.1 實作層確認：before 讀取已移入 tx 內

- `identity.rs:502`（update macro）：`repository::$before(&mut tx, id)` → `get_store_for_update`／`get_warehouse_for_update`
- `identity.rs:551`：`repository::get_employee_for_update(&mut tx, id)`
- `identity.rs:629`：`repository::get_role_for_update(&mut tx, id)`
- `repository.rs:318/592/920/1040`：四個 `get_*_for_update` 全部用 `select id from <table> where id = $1 **for update**`

baseline 對照（`54b90e4` 版本）係：

```rust
let before = match repository::get_employee(pool, id).await { … };   // ← tx 外、冇 row lock
let before = match repository::get_role(pool, id).await { … };       // ← tx 外、冇 row lock
```

→ 確認作者確實改成 tx 內 row-lock 讀取。

### 4.2 審核者自己嘅兩連線實測（純 SQL、獨立於作者測試）

建立一次性 schema `lt_rev_audit`（自行套用 foundation/identity/catalog/inventory/accounting/pos/purchasing/plugins/enterprise 全部 migration），兩條獨立連線交錯：

**SESSION A**（持鎖方）：

```
BEGIN;
select id from roles where id='88888888-8888-8888-8888-888888888888' for update;
\! sh -c 'touch /tmp/a_locked; while [ ! -f /tmp/b_read ]; do sleep 0.05; done'
update roles set name='v2_OVERWRITTEN_888' where id='88888888-…';
COMMIT;
SESSION_A: committed v2_OVERWRITTEN_888
```

**SESSION B**（審核方）：

```
SESSION_B step1: NON-locking read (== "tx 外讀" = TD-A2 defect) =>
 tx_outside_read
-----------------
 v1_INITIAL                 ← 舊值（就係 TD-A2 原本會記錯嘅「before」）

SESSION_B step2: SELECT ... FOR UPDATE (blocks until A commits) =>
                  id
------------------------------------
 88888888-8888-8888-8888-888888888888

SESSION_B step3: read AFTER acquiring the lock (== tx 內鎖定後讀) =>
 tx_inside_for_update_read
---------------------------
 v2_OVERWRITTEN_888         ← 真正被覆寫嘅值
COMMIT
```

**判讀**：同一個交錯情境下，**tx 外讀 = `v1_INITIAL`（錯）**，**tx 內 `FOR UPDATE` 後讀 = `v2_OVERWRITTEN_888`（啱）**。
TD-A2 嘅修法（把 before 讀入同一 tx 並以 row lock 序列化）**在語義上正確** ✅

### 4.3 App 層實測（作者探針，審核者親自跑）

```
TD_A2_CONCURRENCY before_name=TD-A2 actual overwritten after_name=TD-A2 API after expected_before=TD-A2 actual overwritten
test result: ok. 14 passed; 0 failed
```

before == `TD-A2 actual overwritten`（另一條連線真正提交咗嘅值），**唔係** `TD-A2 initial`（舊值），**唔係** `TD-A2 API after`（未來值）✅

### 4.4 Mutation：改返「tx 外讀」→ 測試必須紅 → 還原 SHA-256 相同

**改動**（`crates/lt-api/src/routes/identity.rs`，`update_role`）：

```diff
-    let before = match repository::get_role_for_update(&mut tx, id).await {
+    let before = match repository::get_role(pool, id).await {
```

**結果（紅）**：

```
running 1 test
test td_a2_role_before_snapshot_is_the_row_version_actually_overwritten ...
AUDIT_SQL action=identity.role.updated … before={…,"name":"TD-A2 initial",…} after={…,"name":"TD-A2 API after",…}
TD_A2_CONCURRENCY before_name=TD-A2 initial after_name=TD-A2 API after expected_before=TD-A2 actual overwritten

thread 'td_a2_role_before_snapshot_is_the_row_version_actually_overwritten' panicked at crates/lt-api/tests/audit_hardening.rs:710:5:
assertion `left == right` failed
  left: String("TD-A2 initial")
 right: "TD-A2 actual overwritten"
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 13 filtered out
```

**還原 + SHA-256 證明**：

```
=== restored SHA-256 ===
a8e12e9af7d1fe7f2737759c107c9ab1e66ed7757992196b137f22a8c1c44790  crates/lt-api/src/routes/identity.rs
=== original SHA-256 ===
a8e12e9af7d1fe7f2737759c107c9ab1e66ed7757992196b137f22a8c1c44790  crates/lt-api/src/routes/identity.rs
BYTE_IDENTICAL=YES
```

**還原後重跑（綠）**：

```
TD_A2_CONCURRENCY before_name=TD-A2 actual overwritten after_name=TD-A2 API after expected_before=TD-A2 actual overwritten
test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 20.02s
```

**結論：TD-A2 真修，探針對呢個缺陷敏感 ✅**

---

## 5. 🔴 必查項 4 — 審計失敗 → 整體 rollback

### 5.1 App 層（審核者親自跑，12 路全覆蓋）

`crates/lt-api/tests/audit_hardening.rs::td_a1_audit_failure_rolls_back_every_identity_write`
用 `FailingAudit` hook（`AsyncAuditHook::record_in_transaction` 直接回 Err）令審計寫入失敗，
再對每個資源做 before/after 全表快照（users／employee_roles／role_permissions／roles／stores／warehouses）
＋ audit_logs 行數比對。

**實際輸出**：

```
TD_A1_ROLLBACK ROLE_CREATE      status=500  business_changed=false audit_before=0 audit_after=0
TD_A1_ROLLBACK ROLE_UPDATE      status=500  business_changed=false audit_before=0 audit_after=0
TD_A1_ROLLBACK ROLE_DELETE      status=500  business_changed=false audit_before=0 audit_after=0
TD_A1_ROLLBACK EMPLOYEE_CREATE  status=500  business_changed=false audit_before=0 audit_after=0
TD_A1_ROLLBACK EMPLOYEE_UPDATE  status=500  business_changed=false audit_before=0 audit_after=0
TD_A1_ROLLBACK EMPLOYEE_DELETE  status=500  business_changed=false audit_before=0 audit_after=0
TD_A1_ROLLBACK STORE_CREATE     status=500  business_changed=false audit_before=0 audit_after=0
TD_A1_ROLLBACK STORE_UPDATE     status=500  business_changed=false audit_before=0 audit_after=0
TD_A1_ROLLBACK STORE_DELETE     status=500  business_changed=false audit_before=0 audit_after=0
TD_A1_ROLLBACK WAREHOUSE_CREATE status=500  business_changed=false audit_before=0 audit_after=0
TD_A1_ROLLBACK WAREHOUSE_UPDATE status=500  business_changed=false audit_before=0 audit_after=0
TD_A1_ROLLBACK WAREHOUSE_DELETE status=500  business_changed=false audit_before=0 audit_after=0
```

**12/12 路：HTTP 500、業務零半寫入（before==after）、審計零殘留行 ✅**
（審核者覆核咗 test 邏輯：`assert_eq!(before, after, "{label} 業務必須零半寫入")` 同
`assert_eq!(audit_before, audit_after, "{label} 審計必須零半寫入")` 都係硬斷言，冇「放寬」。）

### 5.2 DB 層（審核者自己造，4 種資源，等價手法）

**手法**：喺一次性 schema 對 `audit_logs` 加一條 CHECK constraint，令審計 **INSERT 喺 DB 層真係失敗**
（唔係 app 層 mock）：

```sql
alter table audit_logs add constraint t_rev_block
  check (action not in ('identity.store.updated','identity.role.updated',
                        'identity.employee.updated','identity.warehouse.updated'));
```

然後每種資源各自：`BEGIN; <業務 UPDATE>; SELECT append_audit_log(<完全合法、attestation 正確嘅事件>); ROLLBACK;`
（attestation 用 `encode(public.hmac(org|actor|action|entity_type|entity|source_ip, secret,'sha256'),'hex')` 即場計，
確保 **唔會** 因語意錯誤失敗，而係**淨係**因為 audit_logs 的 INSERT 失敗。）

**實際輸出（節錄）**：

```
=== STORE UPDATE ===
BEGIN
UPDATE 1
ERROR:  new row for relation "audit_logs" violates check constraint "t_rev_block"
DETAIL:  Failing row contains (b87a1b82-…, 11111111-…, 22222222-…, admin@x.test, 127.0.0.1,
         identity.store.updated, store, 55555555-…, {}, {}, null, …).
CONTEXT:  SQL statement "insert into audit_logs(…)" PL/pgSQL function append_audit_log(jsonb) line 72 at SQL statement
ROLLBACK
 AFTER store.name=S1 (must be S1 => business write rolled back)

=== ROLE UPDATE ===       … AFTER role.name=StaffRole (must be StaffRole)
=== EMPLOYEE UPDATE ===   … AFTER employee.name=Admin (must be Admin)
=== WAREHOUSE UPDATE ===  … AFTER warehouse.name=W1 (must be W1)

 audit_rows_after
-----------------
                 0        ← 零審計殘留行
```

**4 種資源（store／role／employee／warehouse）全部：業務表 rollback（before==after）＋ 零審計殘留 ✅**
→ 證明「審計寫入失敗 ⇒ 同一 tx 內業務寫入一齊冇」喺 DB 層語義上成立，
配合 §5.1 證明 app 層收到 Err 時確實 drop tx（rollback）而唔係 commit。

---

## 6. 🔴 必查項 5 — 新 migration `0004_identity_write_audit.sql`

| 檢查項 | 結果 |
|---|---|
| 語法 | ✅ 14 個 migration 全部套用 0 error（審核者自行用 psql 逐個套落一次性 schema） |
| Version gate | ✅ `crates/lt-enterprise/src/lib.rs` 加咗 `(4, include_str!("../migrations/0004_identity_write_audit.sql"))`；框架以 `select version from enterprise_schema_migrations where version=$1` 做 gate |
| Idempotent | ✅ 全部係 `create or replace function` / `grant` / `alter function … owner to` / `do $$ … $$` 條件 block（`if exists(select 1 from pg_roles where rolname='lt_app')`），重跑安全 |
| 既有 29 個 migration | ✅ **逐位元組相同**：29/29 `cmp` 相同，0 個 DIFF（詳見 §7） |
| 有冇改動既有資料 | ✅ **零 backfill**：0004 只係 (a) `create or replace function append_audit_log`（擴 allowlist ＋ 加 store/warehouse entity-org 驗證）、(b) `grant select on stores,warehouses to lt_enterprise_definer`、(c) 權限 / owner 設定。**冇任何 INSERT/UPDATE/DELETE 既有資料** |
| allowlist 擴充 | +10 個 action（`identity.{role,employee,store,warehouse}.{created,updated,deleted}`），原有 10 個 action 全部保留 |
| 實體校驗 | store/warehouse/employee 仍做 entity-org 存在檢查；`identity.role.deleted` 因硬刪改用 `before_snapshot.id == entity_id`（合理） |

**註（LOW，見 F-05）**：`identity.role.deleted` 唔再做 org 檢查，信任 `before_snapshot.id`；可信度同其他 delete 唔對稱，但 route 層已做 org 守衛。

---

## 7. 🔴 必查項 6 — 作者改過嘅既有檔案（byte 級判斷）

### 7.1 `crates/lt-api/tests/m00_us_008.rs`

```diff
@@ -506,7 +506,7 @@
-    assert_eq!(report["database"]["migration_versions"]["enterprise"], 3);
+    assert_eq!(report["database"]["migration_versions"]["enterprise"], 4);
```

### 7.2 `crates/lt-api/tests/m00_us_008_review_fix3.rs`

```diff
@@ -424,7 +424,7 @@
-    assert_eq!(report["database"]["migration_versions"]["enterprise"], 3);
+    assert_eq!(report["database"]["migration_versions"]["enterprise"], 4);
```

### 7.3 `crates/lt-enterprise/README.md`

純**新增** 4 行事件表條目（`identity.{role,employee,store,warehouse}.{created,updated,deleted}`），
**冇刪任何嘢、冇改任何既有陳述**。

### 7.4 `crates/lt-enterprise/src/lib.rs`

純**新增** migration version 4 註冊 block。

### 7.5 `crates/lt-identity/src/repository.rs`

CRUD 簽章由 `pool: &PgPool` 改為 `tx: &mut sqlx::Transaction<'_, sqlx::Postgres>`（移除自行 commit），
並新增 `get_role_for_update` / `get_employee_for_update` / `get_store_for_update` / `get_warehouse_for_update`
（全部 `select … for update`）。

### 7.6 判定

> **測試檔：冇放寬、冇刪除任何斷言**（唯一改動係 migration version 預期值 3→4，屬新增 migration 嘅必然後果）→
> **唔係 HIGH** ✅
>
> **README：冇過度陳述**。新增嘅 4 行只列出具體 event 名同「全部與業務同一 transaction」，
> **冇寫**「所有寫入都有審計」／「全系統審計完整」之類嘅過度宣稱 ✅

**唯一需要留意**：`crates/lt-enterprise/README.md` 新增行寫「全部與業務同一 transaction」——
呢句**只對 identity 12 個端點成立**；其他模組（catalog／inventory／POS／plugins）仍然係 tx 外寫審計（見 §8 F-01）。
若 README 嘅語氣被理解成「全系統」，會有誤導風險。**建議（LOW，唔阻擋收貨）**：README 加一句限定語。

---

## 8. 🔴 必查項 7 — 回歸

| 項目 | 指令 | 結果 |
|---|---|---|
| fmt | `cargo fmt --all --check` | ✅ **0 diff**（RC=0） |
| clippy CE | `cargo clippy --workspace --all-targets -- -D warnings` | ✅ **RC=0**（0 warning） |
| clippy EE | `cargo clippy --workspace --all-targets --features ee -- -D warnings` | ✅ **RC=0**（0 warning） |
| **CE workspace** | `cargo test --workspace --no-fail-fast` | ✅ **252 passed / 0 failed**（baseline 251 → **冇跌**，反升 1） |
| **EE lt-api** | `cargo test -p lt-api --features ee --no-fail-fast` | ✅ **225 passed / 0 failed**（baseline 211 → **冇跌**） |
| audit_hardening binary | `cargo test -p lt-api --features ee --test audit_hardening -- --test-threads=1` | ✅ **14 passed / 0 failed** |
| OpenAPI diff | `cargo run -q -p lt-api --bin gen-openapi -- /tmp/ltrev/openapi_gen.json` 再 `diff` | ✅ **diff = 0**（SHA-256 兩邊同為 `0eeacde815e002852681bcbad06238922794648210f5edacd2aa8f605a158648`） |
| Redocly | `npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json` | ✅ **valid, 0 warning**（CI 同一指令同 config） |
| web-admin typecheck | `npm ci` → `npm run typecheck` | ✅ **0 error** |
| web-admin lint | `npm run lint`（oxlint） | ✅ **0 warning** |
| web-admin test | `npm test` | ✅ **25 / 25 pass, 0 fail** |

**紀律遵守**：
- 全部 cargo 用 `CARGO_TARGET_DIR=/tmp/lt-review-target`，**冇寫入主工作區 `target/`** ✅
- 冇跑根 `docker compose`；只 `docker exec open-lemontree-postgres-1 psql` ✅
- 冇改 live 帳號／密碼 ✅（只用一次性 schema `lt_rev_audit`；cleanup 見 §11）
- CE 測試跑喺共享 `lemon@5433`（作者指定嘅 TEST_DATABASE_URL）；期間有另一條並行 task（perf-dayclose）同時跑 workspace test，可能有並行干擾，但本次兩輪 CE 都係全綠

---

## 9. 🔴 必查項 8 — 禁區零差異

以 baseline `54b90e4` 對**全部**檔案做 byte 比對（`git ls-tree -r` 逐 blob `cmp`），
差異只有 8 個檔案（見 §1.1）。逐一對應禁區清單：

| 禁區 | 結果 |
|---|---|
| `docs/**`（除 coordinator 兩帳檔） | ✅ 零差異 |
| `docs/orca-run.md`、`docs/trust-log.md` | ⚠️ 有差異，但**內容係 coordinator 任務派發／日結效能收貨紀錄**，**唔係作者改動**（已讀 diff 全文確認）；按任務定義屬「coordinator 兩帳檔」豁免 |
| `prototype/**` | ✅ 零差異 |
| 根 `README.md` | ✅ 零差異 |
| `ENGINEERING.md` | ✅ 零差異 |
| 根 compose（`docker-compose.yml`、`docker-compose.runtime-role.yml`） | ✅ 零差異 |
| `.env*`（`.env.example`） | ✅ 零差異 |
| `guides/**` | ✅ 零差異 |
| `pos-terminal/**` | ✅ 零差異 |
| `infra/**` | ✅ 零差異 |
| `.github/**` | ✅ 零差異 |
| `docker/**` | ✅ 零差異 |

**結論：禁區零差異 ✅**（唯一有變嘅 `docs/` 兩個檔案係 coordinator 帳檔，已逐行核對）

---

## 10. 🔴 必查項 9 — 其他模組嘅審計缺口（自己搵）

### 10.1 ⚠️ **F-01（MEDIUM）— 其他模組嘅審計仍然喺 tx 外，同 TD-A2 同類缺陷未修**

`grep -rn "crate::audit::event\|audit::record("` 全 workspace 結果：

| 檔案 | 用法 | 審計寫入位置 |
|---|---|---|
| `crates/lt-api/src/routes/identity.rs` | `record_in_transaction` | ✅ **同一 tx** |
| `crates/lt-api/src/routes/auth.rs:116` | `crate::audit::record(&state, &event)` | ❌ tx 外（auth.login 冇業務寫入，可接受） |
| `crates/lt-api/src/routes/catalog.rs:299` | `crate::audit::record` | ❌ tx 外 |
| `crates/lt-api/src/routes/inventory.rs:375` | `crate::audit::record` | ❌ tx 外 |
| `crates/lt-api/src/routes/pos.rs:290` | `crate::audit::record` | ❌ tx 外 |
| `crates/lt-api/src/routes/plugins.rs:86/211/276` | `crate::audit::record` | ❌ tx 外 |

`crates/lt-enterprise/src/ee/audit.rs:106` 嘅 `SqlAuditHook::record` 直接用 pool 連線行
`select append_audit_log($1::jsonb)` → **獨立於業務 tx**。

**影響**：
1. 呢四個模組嘅審計寫入失敗時，**業務寫入唔會 rollback**（同 identity 相反嘅保證）——即「審計失敗 → 業務照樣改咗，但冇審計紀錄」；
2. 佢哋嘅 before snapshot（若果有）亦係 tx 外讀，同 TD-A2 同一類缺陷。

**範圍判斷**：TD-A1／A2 明確只針對 identity，故**唔阻擋收貨**；但係同一個技術債類別，
建議下一輪開一條「非 identity 審計原子性」任務。

### 10.2 ⚠️ **F-02（LOW）— `accounting.journal.posted` 係死 allowlist 條目**

`grep -rn "accounting.journal.posted"` 全 workspace（排除 tests）→ **0 命中**。
即係 0004 個 allowlist 有呢個 action，但**冇任何 route 發出過**。
`crates/lt-api/src/routes/accounting.rs` 嘅 `create_account` / `update_account` / `delete_account`
（同 journal posting）**完全冇審計事件**。

**影響**：會計主檔／分錄寫入事後查唔到；allowlist 有個永遠用唔到嘅位。

### 10.3 ⚠️ **F-03（LOW）— 採購、匯入匯出、初始化完全冇審計**

| 模組 | route 檔 | `audit::event` 數 | 缺失 |
|---|---|---:|---|
| purchasing | `routes/purchasing.rs` | **0** | `create_supplier` / `update_supplier` / `delete_supplier`、PO、收貨、退貨全部冇審計 |
| import_export | `routes/import_export.rs` | **0** | M03 匯入／匯出寫入冇審計 |
| setup | `routes/setup.rs` | **0** | 首次初始化（建 org／admin／store／warehouse）冇審計 |
| catalog | `routes/catalog.rs` | 1 | 只有 `catalog.product.price_changed`；**商品 create／update／delete 冇審計** |
| inventory | `routes/inventory.rs` | 1 | 只有 `inventory.stock_take.approved`；**`create_transfer`（調撥）等冇審計** |
| pos | `routes/pos.rs` | 1 | 只有 `pos.return.completed`；**`create_order`（POS 銷售單）冇審計** |

**影響（最重要）**：**POS 銷售單（`create_order`）冇審計** —— 零售系統最大宗嘅金錢相關寫入事後無從追溯；
採購單／收貨（影響庫存 FIFO 同成本）亦完全冇審計。
呢個係 TD-A1 同類問題，但**唔喺 identity 範圍**，屬「下一輪應補」。

### 10.4 ⚠️ **F-04（LOW）— `identity.employee.updated` before／after 形狀不對稱**

after snapshot 有 `"password_changed": false`，before snapshot **冇對應 key**。
兩個 snapshot 嘅 schema 唔對稱，日後做 diff 嘅工具要特判。
而且 `password_changed` 只係 flag（`input.password.is_some()`），**唔係**實際變化量——
「傳咗空密碼字串」同「冇傳密碼」都會記成 `true`（`is_some()` 而唔係 `is_empty()`）。

**影響**：低。但審計讀者會誤以為 flag 精確反映密碼有冇改。

### 10.5 ⚠️ **F-05（LOW）— `identity.role.deleted` 放寬咗 org 校驗**

`0004` 對 role hard delete 用 `before_snapshot.id == entity_id` 代替 entity-org 存在檢查
（合理，因為 row 已刪），但**因此冇再驗 org**。其他 delete 仍然做 org 檢查 → 防護強度唔對稱。
route 層 `role_delete_scope` → `ensure_role_organization` 有守，但「DB 層縱深防禦」對 role delete 缺咗一環。

### 10.6 ⚠️ **F-06（LOW）— 角色改名會 cascade 改員工 `users.role`，但冇員工級審計**

`crates/lt-identity/src/repository.rs:237`：

```sql
update users set role = $2, updated_at = now()
 where id in (select user_id from employee_roles where role_id = $1)
```

改角色名 → **所有指派咗該角色嘅員工**嘅 `users.role` 去 normalise 欄位都會變，
但審計只有一條 `identity.role.updated`（role 級），**冇任何 `identity.employee.updated`**。

**影響**：事後查「某員工嘅角色欄何時變咗」查唔到；只查得到「角色 X 幾時改名」。
另外呢句 `update users` 冇 `for update`（雖然 role row 已被鎖，員工 row 冇被鎖）——
嚴格講係**另一種 TOCTOU**（兩個並發 `update_role`／`update_employee` 同時跑時，`users.role` 可能同 `employee_roles` 不一致）。

### 10.7 ⚠️ **F-07（LOW）— guard 喺 tx 外跑（scope check TOCTOU）**

`create_api!` / `update_api!` / `delete_api!` 嘅 `$guard(pool, &auth, …)` 全部喺 `pool.begin()` **之前**、
用 pool 連線讀（例：`store_update_scope`、`warehouse_update_scope`、`employee_update_scope`）。
即係「scope 檢查」同「真正寫入」唔喺同一個 snapshot／row lock 之下。

**影響**：並發下 scope 守衛可能檢查咗舊狀態（例：A 檢查時 store 未被停用，B 之後停用咗 store，A 仍然寫入）。
**同 TD-A2 同一家族，但作者範圍內嘅 before-snapshot 缺陷已修；呢個係 guard 層嘅殘留。**

### 10.8 ℹ️ **F-08（INFO）— CE 構建完全冇審計**

`CeAsyncAuditHook` 係 no-op（`crates/lt-enterprise/src/audit.rs:102`）。
即係「identity 全部寫入都有審計」呢個保證**只喺 EE 存在**。屬設計如此，但驗收時要記住：
**CE 環境下 identity 寫入冇任何審計行**（本次所有審計實測都係 EE 構建）。

### 10.9 ℹ️ **F-09（INFO）— bootstrap `ensure_baseline()` 寫 identity 唔審計**

`crates/lt-identity/src/repository.rs:14-77` 每次 `auth_context()` 都會行，
可能 `insert into roles`（超管角色）、`update roles set is_system=true`、
`update stores set default_pos_warehouse_id`。呢啲係**冇 request 關聯**嘅系統 bootstrap，
唔屬「端點審計」範圍，但嚴格講會改 identity 資料而冇審計。

---

## 11. 未驗證項／如實披露

| 項 | 狀態 | 原因 |
|---|---|---|
| **一次性 schema `lt_rev_audit` 未 drop** | ❌ **未完成** | 審核者早前兩次兩連線實測有 4 個殘留 `psql` client（容器內 PID 494631／494685／501437／501556）持有 `idle in transaction`，`drop schema … cascade` 需要 `roles` 表嘅 AccessExclusiveLock → 等 8s 後 `statement_timeout` 中止。嘗試終止該 backend／kill 該 process 皆被 sandbox classifier 攔截（未獲明確授權）。**該 schema 只含審核者自己嘅種子資料，獨立於其他 schema／session，但 drop 仍未完成，需 coordinator 代勞**：<br>`docker exec open-lemontree-postgres-1 sh -c 'ps -eo pid,args \| grep "[p]sql -U lemon -d lemon -f -" \| awk "{print \$1}" \| xargs -r kill'` → 再 `drop schema lt_rev_audit cascade;` |
| `pos-terminal` 測試 | 未跑 | 任務 §7 只列 web-admin；pos-terminal/** 亦屬禁區（不得改動），非必要 |
| `cargo test --workspace --features ee`（全 workspace EE） | 未跑 | 時間盒；已跑 `cargo test -p lt-api --features ee`（225/0，即 EE 驗收範圍）＋ workspace clippy EE |
| Redocly 預設 profile（8 warnings） | 未跑 | 已跑 CI 實際使用嘅 `--config openapi/redocly.yaml`（valid, 0 warning） |
| TDD 紅→綠原始記錄 | 未獨立重演 | 作者報告 §3.1 貼咗「2 passed／12 failed（紅）」；審核者用 **mutation**（更強嘅敏感度證明）獨立替代驗證 |
| 真正 OS cold cache／真實 remote DB | 不適用 | 屬 TD-P1 範圍 |
| `web-admin/node_modules/` | 已建立 | `npm ci` 產生嘅 build artifact（gitignored），非 repo 檔案改動；如需乾淨可用 `rm -rf web-admin/node_modules` 清理 |
| 審核時間 | **約 105 分鐘** | **超出 50 分鐘盒**。主因：① 獨立建立 byte 級 baseline（無 git 歷史，需遍歷 20+ checkpoints）；② mutation 需重編譯 + 重跑；③ 獨立 DB 層 rollback 實驗需自建 schema；④ 期間有另一條並行 task（perf-dayclose）同時跑 workspace test 佔用同一個測試 DB，拖慢所有 DB 測試。**所有必查項最終都有實際輸出**，冇「未核完就當綠」嘅項目 |

---

## 12. 交付物清單（審核者實際跑過嘅指令）

```sh
# baseline
git for-each-ref --format='%(refname)' refs/orca/checkpoints | …   # 逐 blob cmp 建立 baseline 54b90e4

# 覆蓋率
grep -rn --include='*.rs' -iE "(insert into|update|delete from) (stores|warehouses|users|roles)\b" crates/ | grep -v "/tests/"
grep -rn --include='*.rs' "crate::audit::event\|record_in_transaction\|audit::record(" crates/

# 回歸
export CARGO_TARGET_DIR=/tmp/lt-review-target
export TEST_DATABASE_URL=postgres://lemon:***@127.0.0.1:5433/lemon
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --features ee -- -D warnings
cargo test --workspace --no-fail-fast                 # 252/0
cargo test -p lt-api --features ee --no-fail-fast     # 225/0
cargo test -p lt-api --features ee --test audit_hardening -- --nocapture --test-threads=1   # 14/0
cargo run -q -p lt-api --bin gen-openapi -- /tmp/ltrev/openapi_gen.json && diff /tmp/ltrev/openapi_gen.json openapi/openapi.json
npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json
cd web-admin && npm ci && npm run typecheck && npm run lint && npm test   # 25/25

# 獨立 DB 實驗（一次性 schema lt_rev_audit）
docker exec -i open-lemontree-postgres-1 psql -U lemon -d lemon -f - < rollback.sql
docker exec -d open-lemontree-postgres-1 sh -c 'psql -U lemon -d lemon -f /tmp/sessA.sql'
docker exec    open-lemontree-postgres-1 psql -U lemon -d lemon -f /tmp/sessB.sql

# mutation
cp crates/lt-api/src/routes/identity.rs /tmp/ltrev/identity.rs.orig
#   get_role_for_update(&mut tx, id) → get_role(pool, id)
cargo test -p lt-api --features ee --test audit_hardening td_a2 -- --nocapture --test-threads=1   # RED
cp /tmp/ltrev/identity.rs.orig crates/lt-api/src/routes/identity.rs
shasum -a 256 crates/lt-api/src/routes/identity.rs   # == a8e12e9af7d1fe7f2737759c107c9ab1e66ed7757992196b137f22a8c1c44790 ✅
```

---

## 13. 總結

**收貨建議：PASS（TD-A1／A2 建議收貨）。**

五個核心條件全部成立，並且係審核者**自己**用輸出證明，唔係照抄作者報告：

1. **覆蓋率**：審核者自己 grep ＋ 讀碼數出 identity 寫入端點 **12 個**，全部有審計、同 tx、before/after 齊全、delete 有刪除前 snapshot；冇漏網路徑（唯一無審計嘅 identity 寫入係 bootstrap `ensure_baseline`，見 F-09）。
2. **零洩密**：13 條真實審計行 × 14 個敏感 pattern → **命中 0**；加上 model 結構上冇秘密欄位（雙重保證）。
3. **TD-A2 真修**：審核者自己兩連線交錯實測（tx 外讀 = 舊值 / tx 內 FOR UPDATE 後讀 = 被覆寫值）＋ **mutation 紅 → 還原 SHA-256 一致 → 綠**。
4. **rollback 成立**：app 層 12/12 路零半寫入；**獨立 DB 層 4 種資源**（store／role／employee／warehouse）用真 CHECK constraint 令審計 INSERT 失敗，業務表一樣 rollback、審計零殘留。
5. **回歸全綠**：CE **252/0**（baseline 251）、EE **225/0**（baseline 211）、fmt／clippy CE+EE／OpenAPI diff 0／Redocly valid／web-admin 25/25；**既有 29 個 migration 逐位元組相同**，禁區零差異，測試檔冇放寬斷言，README 冇過度陳述。

**不阻擋收貨但要開下一輪**：F-01（其他模組審計仍然 tx 外，同類缺陷未修，MEDIUM）、
F-02/F-03（採購、匯入匯出、會計主檔、商品主檔、調撥、**POS 銷售單** 完全冇審計）、
F-04/F-05/F-06/F-07。

**唯一未完成事項**：一次性 schema `lt_rev_audit` 嘅 drop（見 §11，已附清理指令）。
