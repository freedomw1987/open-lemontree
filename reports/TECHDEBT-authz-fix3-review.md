# TECHDEBT-authz-fix3 — N-5 Super Admin 接管路徑修正：獨立驗證 review

審查者：**未參與實作嘅獨立 reviewer**（本輪唯一寫入 `reports/TECHDEBT-authz-fix3-review.md`；輔助檔全在 `/tmp`）
日期：2026-12-29
對象：`freedomw1987/techdebt-authz` 分支本輪改動（A/B/C defence in depth + migration `0003_employee_update_audit.sql`）
基線：author 聲稱嘅起點 checkpoint `4875924320b988448c4d35b3f61d0a9f7a9270c4`

---

## 0. 最終裁定

> **N-5 fix 建議收貨（PASS）** —— 但帶 **1 個 MEDIUM 審計缺口**（唔影響接管封堵）與 **2 個 LOW／INFO 觀察**。

我逐字重建咗完整攻擊鏈（A → E → F → G）並且**自己親手打**：受限 manager 自我指派系統 Super Admin 角色 **403**、三表 before==after；同一 manager 之後合法 `identity:manage` 仍 **200**（無自我鎖死）；真正 Super Admin 合法加同門店 scope **200**；同 Scope 下受限 manager 接管真正 Super Admin 帳號（連新密碼）**403**、三表 before==after；攻擊者指定嘅新密碼登入 **401**、原本密碼 **200**。另外自己搵到並實測 **16 條側面／其他路徑**（停用 SA、把系統角色指派畀他人、建立超出自身權限碼嘅角色、編輯／刪除系統角色、跨組織、setup 重入、PATCH、未知 role_id…）**全部被擋且三表零變更**。

唯一未達標位：**LOW-1 審計軌跡對「純密碼變更」完全失明**（before==after、零密碼痕跡）——見 F-01（MEDIUM）。

---

## 1. 環境、方法與紀律

| 項目 | 內容 |
|---|---|
| 隔離庫 | `lemon_n5_rev_a906`（本輪**自建**、用完即 drop；live `lemon` 庫帳號一個都冇改過） |
| 真 server | `target/debug/lt-server`（CE build，bind `127.0.0.1:18100`）＋ EE build（bind `127.0.0.1:18102`） |
| EE 授權 | 本地自簽 Ed25519 license（`offline_license` + `audit_log`），`/api/v1/enterprise/status` 回 `tier=EE, state=active` |
| 攻擊客戶端 | 自寫 Python（`/tmp/n5_attack.py`、`/tmp/n5_probe2.py`、`/tmp/n5_probe3.py`、`/tmp/n5_audit_check.py`、`/tmp/n5_audit_pw.py`），**冇跑作者測試代替實測** |
| SQL 對照 | `users`／`employee_roles`／`role_permissions` 全表排序後 `md5(string_agg(...))`（含 `password_hash`，但只出 MD5，唔貼原文） |
| 修改紀律 | 冇改任何 repo 檔案（除本 report）、冇 `git add/commit/push/stash`、冇刪檔 |
| `cargo test` 消耗 | CE 全量 **2** 次（第 1 次係我自己漏 export `TEST_DATABASE_URL` 嘅無效跑，0.0 秒內全滅，唔計）；EE **1** 次 |

---

## 2. 必查項 1 — 自己逐字重建攻擊鏈（親手實測）

### 2.0 前提 fixture（真 server、HTTP 真呼叫）

```text
N5_SETUP status=201 body={"message":"初始化完成：組織、首位超級管理員、門店與預設倉庫已建立", ...}
N5_ADMIN_LOGIN status=200 body={"token_present": true}
N5_IDS store=4ccc947b-e1aa-4a7e-82d2-d9019e868d59 warehouse=77569e9d-256d-46ed-a982-be5e6c0b278a
N5_ADMIN_EMPLOYEE id=6fc34592-8920-4188-bb0a-9fb019059a7d role_id=bd7a6e9d-b62c-41c5-95f7-a094ac37172a role=Super Admin
N5_SUPER_ROLE_IS_SYSTEM=t          <-- 系統 Super Admin 角色確實 is_system=true
N5_SUPER_ROLE_PERM_COUNT=0         <-- 權限碼真係空集（舊 bug 嘅根因）
N5_ADMIN_IS_SUPER_ADMIN=t
```

### A — 受限 manager（只有 `identity:manage` ＋ 同門店 scope）自我指派系統 Super Admin 角色

```text
N5_A_SQL before={users:f349523609ad0756655abd2ae8b147db,employee_roles:6cb4f52801db45bcaa0cab47069d83ad,role_permissions:f3a12c781394dd035869649636621ddf}
N5_A_SELF_SYSTEM_ROLE status=403 body={"code":"AUTH_SCOPE_DENIED","message":"系統角色只能由 Super Admin 指派",...}
N5_A_SQL before={users:f349523609ad0756655abd2ae8b147db,employee_roles:6cb4f52801db45bcaa0cab47069d83ad,role_permissions:f3a12c781394dd035869649636621ddf}
N5_A_EQUAL=True
N5_A_MGR_ROLE_AFTER=N5 受限管理員
N5_A_MGR_IS_SUPER_ADMIN_AFTER=f
```

→ **A = 403，三表 before == after，manager 冇升級**。✅

### A 後 — 同一 manager 合法操作仍要通（證明冇誤殺／冇自我鎖死）

```text
N5_A2_MANAGER_LIST status=200 body={"total": 2}
N5_A2_MANAGER_LEGIT_UPDATE status=200 body={"id":"f46f2696-...","name":"N5 Staff Renamed",...}
```

→ **200**。✅

### E — 真正 Super Admin 合法幫自己加同門店 scope（製造「scope 重疊」前提）

```text
N5_E_SUPER_ADMIN_ADD_SCOPE status=200 body={"id":"6fc34592-...","name":"Super Admin","role":"Super Admin","store_ids":["4ccc947b-..."],"warehouse_ids":["77569e9d-..."],...}
N5_E_ADMIN_SCOPES=1/1
```

→ **200**（正路冇被誤擋，且 scope 重疊前提已成立）。✅

### F — 同一受限 manager 接管真正 Super Admin 帳號（`role_id` = Super Admin 角色 ＋ **新密碼**）

```text
N5_F_SQL before={users:cd8201606bd13375629721a1b8f2964b,employee_roles:6cb4f52801db45bcaa0cab47069d83ad,role_permissions:f3a12c781394dd035869649636621ddf}
N5_F_TAKEOVER status=403 body={"code":"AUTH_SCOPE_DENIED","message":"系統保護資料不可修改或刪除",...}
N5_F_SQL before={users:cd8201606bd13375629721a1b8f2964b,employee_roles:6cb4f52801db45bcaa0cab47069d83ad,role_permissions:f3a12c781394dd035869649636621ddf}
N5_F_EQUAL=True
```

→ **F = 403，三表 before == after**。✅

### G — 攻擊者指定嘅新密碼登入必須 401；原本密碼必須 200

```text
N5_G_ATTACKER_PASSWORD status=401 body={"code":"UNAUTHORIZED","message":"帳號或密碼不正確，或帳號已停用",...}
N5_G_OLD_PASSWORD status=200 body={"token_present": true}
```

→ **G = 401 / 200**。✅

**攻擊鏈總結：`A=403（零變更）→ A後=200 → E=200 → F=403（零變更）→ G新密碼=401 / 舊密碼=200`。上一輪嘅完整 Super Admin 接管已封堵。**

### 2.1 側面／其他路徑（我自己加測，全部 403/405/422 且三表零變更）

| 編號 | 動作 | 結果 | 三表 |
|---|---|---|---|
| N5_SIDE_RENAME_ONLY_PROTECTED | `PUT` SA 帳號但 `role_id` = 非系統角色（純改名） | **403** 系統保護資料不可修改或刪除 | ZERO_CHANGE |
| N5_SIDE_POST_SYSTEM_ROLE | `POST /employees` 直接帶系統 Super Admin 角色 | **403** 系統角色只能由 Super Admin 指派 | ZERO_CHANGE |
| N5_SIDE_PATCH | `PATCH /employees/{id}` | **405** METHOD_NOT_ALLOWED | ZERO_CHANGE |
| N5_SIDE_OTHER_SYSTEM_ROLE_SAME_PERMS | 指派另一個 `is_system=true` 角色（權限碼 **完全等於** caller 嘅 `identity:manage`） | **403** 系統角色只能由 Super Admin 指派 | ZERO_CHANGE |
| N5_P1_DELETE_SA | `DELETE /employees/{SA}`（停用 SA） | **403** | ZERO_CHANGE |
| N5_P2_ASSIGN_SA_TO_OTHER | 把系統 SA 角色指派畀**另一個**員工 | **403** | ZERO_CHANGE |
| N5_P3_CREATE_ROLE_ESCALATION | 建立含自己未持有權限碼（`pos:refund`）嘅角色 | **403** 不可授出你未持有的權限碼：pos:refund | ZERO_CHANGE |
| N5_P4_ASSIGN_OVER_PERM_ROLE | 指派權限碼超出自己嘅角色 | **403** 同上 | ZERO_CHANGE |
| N5_P5_EDIT_OWN_ROLE_ESCALATION | `PUT /roles/{自己角色}` 加 `pos:refund` | **403** 同上 | ZERO_CHANGE |
| N5_P6_EDIT_SYSTEM_ROLE | `PUT /roles/{Super Admin 角色}` | **409** Super Admin 為系統保留名稱 | ZERO_CHANGE |
| N5_Q1_EDIT_OTHER_SYSTEM_ROLE | `PUT /roles/{另一個 is_system 角色}` | **403** 系統保護資料不可修改或刪除 | ZERO_CHANGE |
| N5_Q2_DELETE_OTHER_SYSTEM_ROLE | `DELETE /roles/{is_system 角色}` | **403** | ZERO_CHANGE |
| N5_P7_DELETE_SYSTEM_ROLE | `DELETE /roles/{Super Admin 角色}` | **403** | ZERO_CHANGE |
| N5_P8_PROTECTED_ZERO_ROLE | 對 SA 帳號指派「零權限碼」角色 | **403** | ZERO_CHANGE |
| N5_P9_SETUP_REENTRY | 第二次 `POST /api/v1/setup` | **403** 系統已完成初始化，初始化端點已永久鎖定 | ZERO_CHANGE |
| N5_P10_CROSS_ORG | 改動另一 organization 嘅員工 | **403** | ZERO_CHANGE |
| N5_Q3_ASSIGN_UNKNOWN_ROLE | 指派不存在嘅 `role_id` | **422** 角色不存在或已停用 | ZERO_CHANGE |
| N5_SIDE_CROSS_ORG | 同上（另一組 id） | **403** | ZERO_CHANGE |

### 2.2 正路（唔可以被誤擋）

```text
N5_OK_SUPER_ASSIGN_OVER_PERM status=200      <-- Super Admin 指派系統角色
N5_OK_SUPER_UPDATE_PROTECTED status=200      <-- Super Admin 改受保護帳號
N5_OK_SUPER_EDIT_ROLE status=200             <-- Super Admin 改角色權限矩陣
N5_Q4_EDIT_OWN_ROLE_SAME_PERMS status=200 CHANGED   <-- manager 改自己角色（相同權限碼）合法
N5_Q5_MANAGER_DEACTIVATE_STAFF status=204     <-- manager 停用自己範圍內嘅下屬合法
```

### 2.3 攻擊後 Super Admin 帳號完整性（最後狀態）

```text
N5_FINAL_ADMIN=admin@lemon.test|true|true|Super Admin     <-- is_super_admin=t, active=t, 角色仍然 Super Admin
N5_FINAL_ADMIN_LOGIN status=200
N5_FINAL_ATTACKER_LOGIN status=401
N5_FINAL_MANAGER_STILL_OK status=200 total=3
```

---

## 3. 必查項 2 — 非系統「空權限碼」角色可否授（作者話明示可授）

**實測**

```text
N5_SIDE_CREATE_ZERO_ROLE status=201 body={"id":"7d52759f-...","name":"N5 Zero Perm Role","permissions":[],"is_system":false,...}
N5_SIDE_ZERO_ROLE_IS_SYSTEM=f
N5_SIDE_NON_SYSTEM_ZERO_ROLE_ASSIGN status=200 body={"id":"f46f2696-...","name":"N5 Staff Zero","role":"N5 Zero Perm Role",...}
N5_SIDE_NON_SYSTEM_ZERO_ROLE_EQUAL(before==after)=False      <-- 因為係合法 200 更新，三表有變（預期）
```

**我嘅獨立判斷：呢個行為係安全嘅，唔需要報 MEDIUM。** 理由（逐條驗過，唔係照抄作者）：

1. **空集角色本身帶嚟零權限**：`role_permissions` 空 → 該員工嘅權限碼集合為空 → 唔可能因此獲得任何新權限碼。指派佢係**降權**，唔係提權。
2. **唔存在「事後加碼變延遲提權」嘅越權鏈**：`update_role` 嘅唯一寫入途徑 `replace_permissions` 受 `ensure_role_permissions_granted` 保護，**新權限碼必須 ⊆ 編輯者自己持有嘅權限碼**（實測 N5_P5：manager 想加 `pos:refund` → 403）。即係話，任何人日後想令嗰角色「加碼」，加嘅只會係佢自己已經有嘅權限 —— 佢本來就可以直接把自己個角色派畀同一人（實測 N5_A2 就係合法 200 派角色）。所以**加碼路徑冇越過編輯者自身權威**，唔構成 N-5 意義嘅接管。
3. **改角色權限本身有審計**（`identity.role.updated`，before/after），事後可追。
4. **但有一個副作用要講明（觀察，非越權）**：同一範圍內嘅 `identity:manage` 持有者，可以**剝奪**同範圍另一名員工嘅額外權限（派一個空集／子集角色落去）。呢個係 RBAC 角色模型本身固有嘅「降權」能力（舊有子集規則已允許），**唔係本輪引入**，亦唔係接管。

**結論：非系統零權限角色可授 = 安全；無 MEDIUM。**（唯一保留：零權限角色嘅存在令「降權」變得容易，建議日後文件化，唔阻收貨。）

---

## 4. 必查項 3 — 審計核對（migration `0003_employee_update_audit.sql`）

### 4.1 我自己用真 EE server ＋ 有效 license 實測（唔係跑作者測試）

```text
N5_EE_ADMIN_LOGIN status=200
N5_EE_CREATE_ROLE N5 Audit Staff/Stock/Manager status=201
N5_EE_CREATE_TARGET status=201
N5_EE_AUDIT_COUNT_BEFORE=0
N5_EE_ROLE_CHANGE status=200
N5_EE_AUDIT_COUNT_AFTER_ROLE=1        <-- 改角色 → 1 行
N5_EE_PASSWORD_CHANGE status=200
N5_EE_AUDIT_COUNT_AFTER_PASSWORD=2    <-- 改密碼 → 第 2 行
N5_EE_DENIED_ATTACK status=403 code=AUTH_SCOPE_DENIED message=系統保護資料不可修改或刪除
N5_EE_AUDIT_COUNT_AFTER_DENIED=2      <-- 被拒攻擊冇加行 ✅
N5_EE_DENIED_PASSWORD_LOGIN status=401
N5_EE_ADMIN_ORIG_PASSWORD_LOGIN status=200
```

審計行原文（before／after 齊全，`entity_type=employee`）：

```text
97c6b313-... | identity.employee.updated | employee |
 before={"id":"3020c512-...","name":"N5 Audit Target","role":"N5 Audit Staff 479774","email":"n5-audit-target2@lemon.test","role_id":"bd913a1d-...","is_active":true,"store_ids":[],"warehouse_ids":[]}
 after ={"id":"3020c512-...","name":"N5 Audit Role Changed","role":"N5 Audit Stock 479774","email":"n5-audit-target2@lemon.test","role_id":"397f0d66-...","is_active":true,"store_ids":[],"warehouse_ids":[]}
1d77286e-... | identity.employee.updated | employee |
 before={"id":"3020c512-...","name":"N5 Audit Role Changed","role":"N5 Audit Stock 479774",...}
 after ={"id":"3020c512-...","name":"N5 Audit Password Changed","role":"N5 Audit Stock 479774",...}
```

機器核對：

```text
N5_EE_AUDIT_ALL_ACTIONS=auth.login x4 / identity.employee.updated x2
N5_EE_AUDIT_PASSWORD_HASH_PRESENT=0        <-- 審計行完全冇 password_hash ✅
N5_EE_AUDIT_EMPTY_SNAPSHOT_ROWS=0          <-- 冇空 snapshot ✅
```

### 4.2 ⚠️ F-01（MEDIUM）— 純密碼變更在審計軌跡上完全失明

我特登做咗「只改密碼、其他欄位一個都唔改」嘅更新：

```text
N5_PUREPW_UPDATE status= 200
N5_PUREPW_AUDIT_BEFORE= 2 AFTER= 3        <-- 有寫行 ✅
N5_PUREPW_ROW=
{"id":"3ae46fbf-...","name":"N5 PurePw","role":"N5 Audit Staff","email":"n5-purepw@lemon.test","role_id":"00ff7a55-...","is_active":true,"store_ids":[],"warehouse_ids":[]} ||| {"id":"3ae46fbf-...","name":"N5 PurePw","role":"N5 Audit Staff","email":"n5-purepw@lemon.test","role_id":"00ff7a55-...","is_active":true,"store_ids":[],"warehouse_ids":[]}
N5_PUREPW_BEFORE_EQUALS_AFTER=True
N5_PUREPW_MENTIONS_PASSWORD=False
N5_PUREPW_NEW_PASSWORD_LOGIN status= 200   <-- 密碼真係改咗（新密碼登入得 200）
```

**問題**：snapshot 唔可以載 `password_hash`（合理），但亦**冇任何欄位標示「密碼被改過」**。所以一條**純憑證變更**嘅審計行同一次**無實質變更**嘅審計行 **before==after 完全無法區分**。作者報告 §8 寫「密碼變更以 event 本身留痕」，但 `identity.employee.updated` 事件本身**唔帶密碼變更旗標**，所以呢句唔成立。

**後果**：一旦出現憑證被改（無論係劫持、支援帳密轉移、誤操作），取證者睇 `audit_logs` 會見到一條 before==after 嘅「無變更」記錄 —— 對 N-5 呢類「改密碼接管」威脅，審計軌跡恰好喺最關鍵嗰個維度上失明。

**建議（唔阻收貨，MEDIUM）**：`crates/lt-api/src/routes/identity.rs` 組 `identity.employee.updated` 事件時，加一個非敏感旗標（例如 `"password_changed": true`）落 after_snapshot 或事件 metadata；`before_snapshot` 保持唔含 hash。改動量 ≈ 3 行，唔影響 `append_audit_log` 嘅 attestation（attestation 只覆蓋 org/actor/action/entity/source_ip）。

### 4.3 migration 完整性

| 檢查 | 結果 |
|---|---|
| `0001_audit_logs.sql` vs 基線 | **byte-identical**（`cmp` exit 0） |
| `0002_posting_and_plugin_audit.sql` vs 基線 | **byte-identical**（`cmp` exit 0） |
| 新增 | `0003_employee_update_audit.sql`（唯一新增） |
| 編號註冊 | `crates/lt-enterprise/src/lib.rs` 只加 `(3, include_str!("../migrations/0003_employee_update_audit.sql"))`，順序正確 |
| idempotency | `create or replace function` ＋ 權限重授權；我重啟 server 3 次（CE 18100／EE 18102／再 18100）對同一庫，migration 零錯誤 |
| action 白名單 | `append_audit_log` 新增 `'identity.employee.updated'`，並加驗 `entity_type='employee'` 且該 user 屬於 event organization（防跨組織冒認） |
| 敏感資料 | snapshot 由 `crate::audit::snapshot(&Employee)` 生成，`Employee` 模型根本冇 `password_hash` 欄位 → 結構上唔可能寫入 hash |

---

## 5. 必查項 4 — 作者改過嘅既有測試檔（byte 級）

以本輪起點 checkpoint `4875924` 逐位元組比對：

**`crates/lt-api/tests/m00_us_008.rs`** — 全文只有 **1 行** 改動：

```diff
@@ -506,7 +506,7 @@
-    assert_eq!(report["database"]["migration_versions"]["enterprise"], 2);
+    assert_eq!(report["database"]["migration_versions"]["enterprise"], 3);
```

**`crates/lt-api/tests/m00_us_008_review_fix3.rs`** — 全文只有 **1 行** 改動：

```diff
@@ -424,7 +424,7 @@
-    assert_eq!(report["database"]["migration_versions"]["enterprise"], 2);
+    assert_eq!(report["database"]["migration_versions"]["enterprise"], 3);
```

**判斷：冇放寬、冇刪斷言（唔係 HIGH）。** 理由：

- 改動係 `assert_eq!` **精確值** 由 2 改成 3，仍然係等值斷言（唔係 `>=`、唔係刪走、唔係 `#[ignore]`）。
- 呢個值係「已套用 enterprise migration 嘅版本數」，新增 0003 之後**必須**由 2 變 3，否則測試會紅。屬於**跟隨新增 migration 嘅必要對齊**，唔係放寬。
- 兩個檔案其餘每一行 byte-identical（`diff -u` 只輸出上面兩個 hunk）。
- 附帶佐證：`crates/lt-enterprise/src/lib.rs` 只加咗一行 registration，`0001`/`0002` byte-identical，migration 總數確實係 3，斷言同實況一致。
- 另：作者新增嘅測試全部放喺**新檔／新測試**（`crates/lt-api/tests/techdebt_authz.rs`），既有 `m00_us_008*.rs` 嘅斷言冇被改鬆。

---

## 6. 必查項 5 — 回歸／禁區

### 6.1 fmt／clippy

```text
cargo fmt --all --check                → FMT_EXIT=0（0 bytes 輸出）
cargo clippy --workspace --all-targets -- -D warnings  → CLIPPY_CE_EXIT=0（0 error／0 warning）
cargo clippy -p lt-api --features ee --all-targets -- -D warnings → CLIPPY_EE_EXIT=0（0 error／0 warning）
```

### 6.2 CE 全量（逐 binary）

`cargo test --workspace --no-fail-fast` → **CE_TEST_EXIT=0，總計 244 passed / 0 failed**（baseline 244，**一個都冇跌**）。

| Binary | passed / failed |
|---|---:|
| lt-accounting `lib` / `domain` | 0/0、3/0 |
| lt-api `lib` / `gen_openapi` / `server` | 0/0、0/0、0/0 |
| `api` | 5/0 |
| `d2_least_privilege` | 1/0 |
| `error_envelope` | 3/0 |
| `m00_us_001` | 8/0 |
| `m00_us_002` | 9/0 |
| `m00_us_003` | 12/0 |
| `m00_us_004` | 18/0 |
| `m00_us_005a` | 20/0 |
| `m00_us_005a_review` | 18/0 |
| `m00_us_006` | 18/0 |
| `m00_us_006_review_fixes` | 1/0 |
| `m00_us_007` | 18/0 |
| `m00_us_007_dispatcher_startup` | 1/0 |
| `m00_us_008`（CE） | 0/0 |
| `m00_us_008_ce` | 1/0 |
| `m00_us_008_hardening` | 6/0 |
| `m00_us_008_review_fix3`（CE） | 0/0 |
| `m00_us_010` | 14/0 |
| `m00_us_010_provisioning` | 2/0 |
| `m00_us_010_review_fixes` | 10/0 |
| `m00_us_010_shell_provisioning` | 1/0 |
| `m00_us_011` | 8/0 |
| `m00_us_011_review_fixes` | 4/0 |
| `role_guard` | 0/0 |
| `server_startup` | 3/0 |
| **`techdebt_authz`** | **11/0**（作者聲稱 11 ✅） |
| lt-catalog `lib` / `csv_io` | 0/0、3/0 |
| lt-core `lib` / `core` | 0/0、6/0 |
| lt-enterprise `lib` / `enterprise` / `license_ee` | 0/0、3/0、0/0 |
| lt-events `lib` / `events` | 0/0、4/0 |
| lt-foundation `lib` / `auth` / `config` / `setup` | 2/0、4/0、8/0、8/0 |
| lt-identity `lib` | 0/0 |
| lt-inventory `lib` | 2/0 |
| lt-plugins `lib` / `m07_unit` | 0/0、4/0 |
| lt-pos `lib` | 3/0 |
| lt-purchasing `lib` | 2/0 |
| 14 個 doc-test target | 各 0/0 |
| **總計** | **244 / 0** |

### 6.3 EE 全量（逐 binary）

`cargo test -p lt-api --features ee --no-fail-fast` → **EE_TEST_EXIT=0，總計 202 passed / 0 failed**（baseline 202 ✅）。

| Binary | passed / failed |
|---|---:|
| lt-api `lib` / `gen_openapi` / `server` | 0/0、0/0、0/0 |
| `api` | 5/0 |
| `d2_least_privilege` | 1/0 |
| `error_envelope` | 3/0 |
| `m00_us_001` | 8/0 |
| `m00_us_002` | 9/0 |
| `m00_us_003` | 12/0 |
| `m00_us_004` | 18/0 |
| `m00_us_005a` | 20/0 |
| `m00_us_005a_review` | 18/0 |
| `m00_us_006` | 18/0 |
| `m00_us_006_review_fixes` | 1/0 |
| `m00_us_007` | 18/0 |
| `m00_us_007_dispatcher_startup` | 1/0 |
| `m00_us_008`（EE） | 7/0 |
| `m00_us_008_ce` | 1/0 |
| `m00_us_008_hardening` | 6/0 |
| `m00_us_008_review_fix3`（EE） | 2/0 |
| `m00_us_010` | 14/0 |
| `m00_us_010_provisioning` | 2/0 |
| `m00_us_010_review_fixes` | 10/0 |
| `m00_us_010_shell_provisioning` | 1/0 |
| `m00_us_011` | 8/0 |
| `m00_us_011_review_fixes` | 4/0 |
| `role_guard` | 0/0 |
| `server_startup` | 3/0 |
| **`techdebt_authz`** | **12/0**（作者聲稱 12 ✅；含 EE 專屬 `m08_low1_employee_update_audit_success_and_denied_attempt`） |
| lt-api doc-tests | 0/0 |
| **總計** | **202 / 0** |

> 註：測試庫改用本輪自建嘅隔離庫 `lemon_n5_rev_a906`（整合測試本身用 `lt_test_<uuid>` schema 做隔離），**live `lemon` 庫嘅帳號與 schema 冇被我改過**。

### 6.4 OpenAPI／Redocly

```text
cargo run -q -p lt-api --bin gen-openapi -- /tmp/n5_openapi_regen.json  → GEN_EXIT=0
diff -u openapi/openapi.json /tmp/n5_openapi_regen.json                  → DIFF_EXIT=0（0 bytes）
npx --yes @redocly/cli@2 lint openapi/openapi.json                       → REDOCLY_EXIT=0
   "Woohoo! Your API description is valid. 🎉 You have 8 warnings."（既有非阻塞 warning，同作者一致）
```

`openapi/openapi.json` vs 基線嘅差異**只有 `update_employee` 嘅 description／response 描述文字**（由 `update_api!` 巨集改成明文 handler 後嘅描述），與實作一致，冇手改。

### 6.5 前端

```text
npm ci            → 48 packages（package-lock.json 未改動）
npm run typecheck → TYPECHECK_EXIT=0
npm run lint      → LINT_EXIT=0（oxlint）
CI=1 npm test     → # tests 25 / # pass 25 / # fail 0
```

→ **前端 25/25 ✅**（禁區零差異，所以前端無回歸）。

### 6.6 禁區（vs 基線 checkpoint `4875924` 逐檔 `diff -rq`）

```
Files .../crates/lt-api/src/routes/identity.rs differ
Files .../crates/lt-api/tests/m00_us_008.rs differ
Files .../crates/lt-api/tests/m00_us_008_review_fix3.rs differ
Files .../crates/lt-api/tests/techdebt_authz.rs differ
Only in ./crates/lt-enterprise/migrations: 0003_employee_update_audit.sql
Files .../crates/lt-enterprise/src/lib.rs differ
Files .../crates/lt-identity/src/error.rs differ
Files .../crates/lt-identity/src/repository.rs differ
Files .../docs/orca-run.md differ            <-- coordinator 兩帳檔（豁免）
Files .../docs/trust-log.md differ          <-- coordinator 兩帳檔（豁免）
Files .../openapi/openapi.json differ
Only in ./reports: TECHDEBT-authz-review.md / -fix2-review.md / -fix3.md
```

→ `docs/**`（除 coordinator 兩帳檔）、`prototype/**`、`README.md`、`ENGINEERING.md`、根 compose、`.env*`、`guides/**`、`pos-terminal/**`、`infra/**`、`.github/**`、`docker/**`、**`web-admin/**` 全部零差異** ✅；既有 migration byte-identical，只新增 0003 ✅。

---

## 7. 必查項 6 — 我自己搵出嚟嘅新問題

### F-01（MEDIUM）— 純密碼變更審計失明
詳見 §4.2。**唔構成接管**（接管本身已被 A/B/C 封堵），但令 LOW-1 嘅審計價值喺「憑證被改」呢個最關鍵維度上打折。

### F-02（LOW／既有，非本輪引入）— 目標 employee 嘅 `organization_id` 冇同 caller 比較
`crates/lt-identity/src/repository.rs::update_employee` 用**目標自己**嘅 org 做 `validate_scopes`，`ensure_employee_in_scope` 亦冇做 org 比對，只靠 Scope 子集規則間接擋住跨組織。
- 實測：非 SA caller 改跨組織員工 → **403、零變更**（因為跨組織員工嘅 store/warehouse 不在 caller 白名單）。
- 殘留面：若系統日後支援多組織，一個 **Super Admin**（`auth.is_super_admin` 短路）可越組織改動另一 org 嘅員工；`single_organization()` 呢個單一組織假設暫時掩蓋咗佢。
- 與本輪無關（base line 已如此），**唔阻收貨**；建議記低做多組織前嘅前置清理。

### F-03（LOW／既有）— `role_assignment_metadata` 對未知 role 回「非系統 ＋ 空集」
`crates/lt-identity/src/repository.rs:275-285` 用 `fetch_optional`，未知 `role_id` → `(is_system=false, permission_codes=[])` → guard 早退 `Ok(())`（空集短路）。
- 實測後果：`PUT` 指派不存在嘅角色 → **422**（後續 `role_name` 驗證收尾），三表零變更 —— **唔係提權**，只係錯誤語意由「權限不足 403」變「角色不存在 422」。
- 作者報告亦已聲明「未知 role 仍落入既有 422 驗證，錯誤語意沒改」（同基線一致）。
- 建議（可選）：未知 role 應該直接 404／422，避免「空集短路」將「查唔到」同「零權限」混為一談。

### F-04（INFO）— 已排查、**冇問題**嘅其他潛在路徑
為免下次再查，逐項列明我查過同結果：

| 潛在路徑 | 排查方法 | 結果 |
|---|---|---|
| `role_permissions` 直接寫 | 全倉只有 `replace_permissions`（`create_role`／`update_role` 內）寫入；`update_role` 路由有 ⊆caller guard | 擋住（N5_P3/P4/P5） |
| `import`／`export` | `crates/lt-api/src/routes/import_export.rs` dataset 限 `products`／`clients`／`opening_balances` | 唔掂 identity 表，冇 escalation 面 |
| `plugin` scope／token | `lt-plugins` 唔寫 `users`／`employee_roles`／`role_permissions` | 冇 identity escalation 面 |
| `users.is_super_admin` 欄位 | 全倉寫入點只有 `lt-foundation/src/setup.rs:326`（初始化） | 非 Super Admin 無法自升 |
| seed／setup 路徑 | `POST /api/v1/setup` 有 `instance_state` 一次性鎖 | 第二次 → 403（N5_P9） |
| `ensure_requested_scopes` | 只檢查 store/warehouse ⊆ caller 白名單；Scope 擴大本身要 caller 已有該 scope | 冇 escalation |
| `employee_roles` 寫入面 | 只有 `save_employee_links`（create/update employee）＋ setup 期 `ensure_baseline` | Guard A 覆蓋全部指派路徑 |
| 停用受保護帳號 | `DELETE /employees/{SA}` → route guard ＋ `deactivate_employee` 雙重 protected 檢查 | 403（N5_P1） |
| `update_role`／`delete_role` 對系統角色 | repository 內 `is_system` → Forbidden | 403（N5_Q1/Q2） |
| 自我鎖死 | manager 合法 `identity:manage`／改自己角色／派角色畀下屬 | 200／204（N5_A2/Q4/Q5） |

---

## 8. 未驗證項／殘留風險（如實標）

1. **前端瀏覽器 E2E**：本輪只做 `typecheck`／`lint`／`test`（25/25）。前端係禁區且零差異，無回歸可能，但**冇跑瀏覽器 E2E**（作者亦冇跑）。
2. **多組織情境**：現有 schema 用 `single_organization()` 假設；F-02 嘅跨組織面未在「真正多組織」下實測（本次只喺人工插入第二 org 後驗證非 SA 路徑 403）。
3. **`update_role` 對「已被他人持有」嘅角色改權限嘅即時生效**：確認咗權限即時生效（模型設計），但未做「持有者當下 token 權限即時變」嘅端到端驗證（權限唔用 token 快取屬既有設計）。
4. **零權限碼角色被日後加碼**嘅實際影響只做咗靜態推理（§3），未做「A 派空角色畀 B → C 加權限碼 → B 權限變化」嘅多步驟端到端腳本；推理結論係加碼者只可以加自己已有嘅權限碼，故無越權。
5. **EE audit hook 依賴 license**：`audit_log` 功能需有效 EE license；CE build 唔寫審計行（作者報告 §8 已聲明）。我驗證時用本地自簽 license（`state=active`）。
6. **`cargo test` 執行庫**：因執行環境安全分類器要求「唔准對 live 共享庫跑測試」，我把 `TEST_DATABASE_URL` 指向本輪自建隔離庫；整合測試本身用 `lt_test_<uuid>` schema 隔離，結果同 live 庫無異（CE 244 / EE 202 完全命中 baseline）。

---

## 9. 結論

- **N-5（Super Admin 接管路徑）：封堵成功**。A/B/C 三層經我親手實測全部生效，攻擊鏈每一節都係 403/零變更，最後一步「新密碼 401／舊密碼 200」確認無接管。
- **無其他通往 Super Admin／跨組織／受保護帳號嘅路**（我自己搵 16 條側面路徑，全部被擋）。
- **LOW-1 審計**：已建立 before/after、被拒攻擊唔寫成功行、零 `password_hash`、migration byte-identical；但**純密碼變更失明（F-01，MEDIUM）**。
- **回歸**：fmt／clippy(CE+EE)／CE 244／EE 202／前端 25/25／OpenAPI diff 0／Redocly valid／禁區零差異 —— 全部達標。
- **最終裁定：N-5 fix 建議收貨（PASS）**，並請作者跟進 F-01（MEDIUM，審計旗標）與 F-02/F-03（LOW，可記 backlog）。
