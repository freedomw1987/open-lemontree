# Audit Cleanup — TD-AU1／TD-AU3／REV-05

> 工作目錄：`/Users/apple/orca/workspaces/open-lemontree/audit-cleanup`
> DB：`TEST_DATABASE_URL=postgres://lemon:***@127.0.0.1:5433/lemon`
> 原始 finding：`reports/AUDIT-rollout-review.md` REV-01／REV-03／REV-05
> 結果：**三項完成；CE 256/0、EE package 244/0、EE workspace 299/0；零禁區差異。**

## 1. TD-AU1 — 刪除舊同步 AuditHook 死碼

### 1.1 實際調查

生產碼只有 no-op `CeAuditHook`；另外發現 `m00_us_006.rs` 有一個 **test-only** `AuditRecorder` implementor，所以「全 repo 只有一個 implementor」只對生產碼成立。兩個舊同步呼叫均在 `record_in_transaction` 之外，日後若換成真的 implementor，確實會形成無 rollback 保證嘅第二條審計通道。

已刪除以下**代碼構件（冇刪任何檔案）**：

- `import_export.rs`：import commit、export 兩個 `state.audit_hook.record(...)` 呼叫及不再需要的 `AuditEvent` import。
- `state.rs`：`AppState.audit_hook` 欄位、兩個初始化、`with_audit_hook`、Debug 欄位。
- `lt-enterprise/src/audit.rs`：同步 `AuditHook` trait、`CeAuditHook` 及其 no-op impl。
- `lt-enterprise/src/lib.rs`：同步 trait／struct re-export；保留唯一審計寫入介面 `AsyncAuditHook::record_in_transaction`。
- `m00_us_006.rs`：test-only `AuditRecorder`；原有用例改為 CE DB 斷言，EE 則由下方新防回歸測試直接數 `audit_logs`。
- `lt-enterprise` 既有 no-op／object-safety 測試改測 `CeAsyncAuditHook`，新增其 dev-only `tokio` 依賴，`Cargo.lock` 相應更新；crate README 同步移除過時名稱。

### 1.2 刪走前 `grep -RIn "audit_hook" crates/`

```text
crates/lt-api/tests/techdebt_authz.rs:1491:    .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
crates/lt-api/tests/techdebt_authz.rs:1744:    .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
crates/lt-api/tests/techdebt_authz.rs:1906:    .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
crates/lt-api/tests/m00_us_008_review_fix3.rs:89:        .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
crates/lt-api/tests/audit_hardening.rs:91:        .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
crates/lt-api/tests/audit_rollout.rs:138:        .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
crates/lt-api/tests/audit_rollout.rs:1574:        .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
crates/lt-api/tests/m00_us_008.rs:137:        .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
crates/lt-api/tests/m00_us_008.rs:528:        .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
crates/lt-api/tests/m00_us_008.rs:590:        .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
crates/lt-api/tests/m00_us_008.rs:702:        .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
crates/lt-api/tests/m00_us_006.rs:275:    let state = db.app_state().with_audit_hook(recorder.clone());
crates/lt-api/tests/m00_us_006.rs:1086:async fn m06_dod_export_emits_actor_timestamp_and_calls_audit_hook() {
crates/lt-api/tests/m00_us_006.rs:1090:    let state = db.app_state().with_audit_hook(recorder.clone());
crates/lt-api/src/bin/server.rs:120:        state.with_enterprise_services(runtime.license_validator(), runtime.audit_hook())
crates/lt-api/src/state.rs:25:    pub audit_hook: Arc<dyn AuditHook>,
crates/lt-api/src/state.rs:40:            audit_hook: Arc::new(CeAuditHook),
crates/lt-api/src/state.rs:53:            audit_hook: Arc::new(CeAuditHook),
crates/lt-api/src/state.rs:66:    pub fn with_audit_hook(mut self, hook: Arc<dyn AuditHook>) -> Self {
crates/lt-api/src/state.rs:67:        self.audit_hook = hook;
crates/lt-api/src/state.rs:91:            .field("audit_hook", &"configured")
crates/lt-api/src/routes/import_export.rs:826:    if let Err(error) = state.audit_hook.record(&AuditEvent::new(
crates/lt-api/src/routes/import_export.rs:1350:    if let Err(error) = state.audit_hook.record(&AuditEvent::new(
crates/lt-enterprise/tests/enterprise.rs:27:fn m01_ee_audit_hook_is_noop_in_ce_without_failing_core() {
crates/lt-enterprise/src/ee/runtime.rs:75:    pub fn audit_hook(&self) -> Arc<dyn AsyncAuditHook> {
```

### 1.3 刪走後 `grep -RIn "audit_hook" crates/`

```text
crates/lt-api/tests/techdebt_authz.rs:1491:    .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
crates/lt-api/tests/techdebt_authz.rs:1744:    .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
crates/lt-api/tests/techdebt_authz.rs:1906:    .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
crates/lt-api/tests/m00_us_008_review_fix3.rs:89:        .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
crates/lt-api/tests/audit_hardening.rs:91:        .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
crates/lt-api/tests/audit_rollout.rs:138:        .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
crates/lt-api/tests/audit_rollout.rs:1426:            "state.audit_hook.record",
crates/lt-api/tests/audit_rollout.rs:1430:            "pub audit_hook:",
crates/lt-api/tests/audit_rollout.rs:1434:            "with_audit_hook",
crates/lt-api/tests/audit_rollout.rs:1633:        .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
crates/lt-api/tests/m00_us_008.rs:137:        .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
crates/lt-api/tests/m00_us_008.rs:528:        .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
crates/lt-api/tests/m00_us_008.rs:590:        .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
crates/lt-api/tests/m00_us_008.rs:702:        .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
crates/lt-api/tests/m00_us_006.rs:256:async fn m06_ac2_atomic_import_opening_balance_reconciles_without_legacy_audit_hook() {
crates/lt-api/tests/m00_us_006.rs:1074:async fn m06_dod_export_emits_actor_timestamp_without_legacy_audit_hook() {
crates/lt-api/src/bin/server.rs:120:        state.with_enterprise_services(runtime.license_validator(), runtime.audit_hook())
crates/lt-enterprise/tests/enterprise.rs:27:async fn m01_ee_audit_hook_is_noop_in_ce_without_failing_core() {
crates/lt-enterprise/src/ee/runtime.rs:75:    pub fn audit_hook(&self) -> Arc<dyn AsyncAuditHook> {
```

上述 `audit_rollout.rs:1426–1434` 只係防回歸測試用嚟禁止舊符號嘅字串 literal，唔係呼叫。對全部 `crates/*/src` 再 grep `state.audit_hook.record|pub trait AuditHook|CeAuditHook|with_audit_hook|pub audit_hook`：**零輸出**。其餘 `runtime.audit_hook()` 全部回傳 `Arc<dyn AsyncAuditHook>`，係保留嘅同 tx 通道。

### 1.4 防回歸測試：先紅後綠＋真 SQL 單行斷言

測試名：`td_au1_f02_setup_import_and_export_have_exactly_one_in_transaction_audit`（`audit_rollout.rs:1422`）。佢同時：

1. source-level 禁止舊同步 trait／field／call 回歸；
2. 真 EE import commit 後斷言同一 action＋entity **只有一條**審計；
3. 真 EE export 後作同樣斷言；原 before／after snapshot 斷言全部保留。

**紅（刪實作前）**：

```text
$ cargo test -p lt-api --features ee --test audit_rollout td_au1_f02_setup_import_and_export_have_exactly_one_in_transaction_audit -- --exact --nocapture --test-threads=1
TD-AU1: .../src/routes/import_export.rs still contains `state.audit_hook.record`; keep audit writes on AsyncAuditHook::record_in_transaction only
test result: FAILED. 0 passed; 1 failed; 0 ignored
EXIT=101
```

**綠（刪實作後）＋實測 SQL**：

```text
TD_AU1_SQL select count(*) from audit_logs where action = 'catalog.import.completed' and entity_id = '12272ad5-75e1-4b0d-8412-d17e7d38b20c'; -- count=1
TD_AU1_SQL select count(*) from audit_logs where action = 'catalog.export.completed' and entity_id = '12272ad5-75e1-4b0d-8412-d17e7d38b20c'; -- count=1
SENSITIVE_SQL hits=0 predicate=password_hash|token|secret|refresh|argon2
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 16 filtered out
EXIT=0
```

修改前後範圍回歸對帳：

| 範圍 | 修改前 baseline | 修改後 | Diff |
|---|---:|---:|---|
| F-02 import/export EE | 1/0 | 1/0 | 測試改名並加強，無測試數跌幅 |
| `m00_us_006` CE | 18/0 | 18/0 | recorder 改為真 DB 斷言 |
| `lt-enterprise` CE | 3/0 | 3/0 | 改測保留嘅 async no-op |
| 全量 CE workspace | 256/0 | 256/0 | 無跌幅 |
| 全量 EE `lt-api` | 244/0 | 244/0 | 無跌幅 |

## 2. TD-AU3 — CE／EE 測試總數口徑

### 2.1 三個實跑指令總數

三個指令均逐條前台執行、exit 0，用獨立 parser 逐行加總 `test result`，再用第二個簡易 parser 複核，數字一致。

| 指令 | 範圍 | binaries | passed | failed | ignored |
|---|---|---:|---:|---:|---:|
| `cargo test --workspace --no-fail-fast -- --test-threads=1` | CE 全 workspace | 65/65 ok | **256** | 0 | 0 |
| `cargo test -p lt-api --features ee --no-fail-fast -- --test-threads=1` | 只跑 `lt-api` EE | 33/33 ok | **244** | 0 | 0 |
| `cargo test --workspace --features ee --no-fail-fast -- --test-threads=1` | EE 全 workspace | 66/66 ok | **299** | 0 | 0 |

**標準口徑**：

- 全倉完整回歸：**CE workspace 256**、**EE workspace 299**。呢個先係包含所有 crate 嘅完整口徑。
- 審計 rollout 嘅 API 聚焦回歸：**EE `lt-api` 244**。佢係有效但較窄嘅口徑，唔應同全 workspace 數字直接比。
- `license_ee.rs` 喺 CE workspace 顯示 0；喺 `-p lt-api --features ee` 完全唔屬測試範圍；喺 EE workspace 實跑 **3/3**。`lt-license-issue` binary 亦只在 EE workspace 出現。**冇發現任何測試漏跑，所以冇漏跑修正要做。**

### 2.2 作者 258／246 嘅真實原因

唔係 `license_ee` 範圍差異：嗰個差異會得出 299，而唔係 246。文件對帳顯示係 **POS 兩測試被重複人工加總**：

- `reports/AUDIT-rollout.md:252-253` 已記錄正確實測 **256／244**。
- 同檔 `:305-310` 附錄寫 **258／246**，並解釋為新 baseline 嘅 `pos_orders_performance` 兩測試各加 2。
- 本輪原始輸出證明該 binary 本來就已經包含喺 **256／244** 內：CE log `:384-390`、EE package log `:438-444` 均係 **2/2**。因此附錄嘅 +2 係重複計數，唔係新指令範圍，亦唔係 reviewer 漏跑。

### 2.3 `cargo test -p lt-api --features ee` 逐 binary 加總表

| # | binary | passed | failed | ignored |
|---:|---|---:|---:|---:|
| 1 | `lt-api` lib unittests | 0 | 0 | 0 |
| 2 | `gen_openapi` unittests | 0 | 0 | 0 |
| 3 | `server` unittests | 0 | 0 | 0 |
| 4 | `tests/api.rs` | 5 | 0 | 0 |
| 5 | `tests/audit_hardening.rs` | 14 | 0 | 0 |
| 6 | `tests/audit_rollout.rs` | 17 | 0 | 0 |
| 7 | `tests/d2_least_privilege.rs` | 1 | 0 | 0 |
| 8 | `tests/error_envelope.rs` | 3 | 0 | 0 |
| 9 | `tests/m00_us_001.rs` | 8 | 0 | 0 |
| 10 | `tests/m00_us_002.rs` | 9 | 0 | 0 |
| 11 | `tests/m00_us_003.rs` | 12 | 0 | 0 |
| 12 | `tests/m00_us_004.rs` | 18 | 0 | 0 |
| 13 | `tests/m00_us_005a.rs` | 25 | 0 | 0 |
| 14 | `tests/m00_us_005a_review.rs` | 18 | 0 | 0 |
| 15 | `tests/m00_us_006.rs` | 18 | 0 | 0 |
| 16 | `tests/m00_us_006_review_fixes.rs` | 1 | 0 | 0 |
| 17 | `tests/m00_us_007.rs` | 18 | 0 | 0 |
| 18 | `tests/m00_us_007_dispatcher_startup.rs` | 1 | 0 | 0 |
| 19 | `tests/m00_us_008.rs` | 7 | 0 | 0 |
| 20 | `tests/m00_us_008_ce.rs` | 1 | 0 | 0 |
| 21 | `tests/m00_us_008_hardening.rs` | 6 | 0 | 0 |
| 22 | `tests/m00_us_008_review_fix3.rs` | 2 | 0 | 0 |
| 23 | `tests/m00_us_010.rs` | 14 | 0 | 0 |
| 24 | `tests/m00_us_010_provisioning.rs` | 2 | 0 | 0 |
| 25 | `tests/m00_us_010_review_fixes.rs` | 10 | 0 | 0 |
| 26 | `tests/m00_us_010_shell_provisioning.rs` | 1 | 0 | 0 |
| 27 | `tests/m00_us_011.rs` | 8 | 0 | 0 |
| 28 | `tests/m00_us_011_review_fixes.rs` | 4 | 0 | 0 |
| 29 | `tests/pos_orders_performance.rs` | 2 | 0 | 0 |
| 30 | `tests/role_guard.rs` | 0 | 0 | 0 |
| 31 | `tests/server_startup.rs` | 3 | 0 | 0 |
| 32 | `tests/techdebt_authz.rs` | 16 | 0 | 0 |
| 33 | Doc-tests `lt_api` | 0 | 0 | 0 |
| **總計** | **33/33 binaries ok** | **244** | **0** | **0** |

### 2.4 `cargo test --workspace --features ee` 逐 binary 加總表

| # | binary | passed | failed | ignored |
|---:|---|---:|---:|---:|
| 1 | `lt-accounting` lib unittests | 0 | 0 | 0 |
| 2 | `lt-accounting tests/domain.rs` | 3 | 0 | 0 |
| 3 | `lt-api` lib unittests | 0 | 0 | 0 |
| 4 | `gen_openapi` unittests | 0 | 0 | 0 |
| 5 | `server` unittests | 0 | 0 | 0 |
| 6 | `lt-api tests/api.rs` | 5 | 0 | 0 |
| 7 | `lt-api tests/audit_hardening.rs` | 14 | 0 | 0 |
| 8 | `lt-api tests/audit_rollout.rs` | 17 | 0 | 0 |
| 9 | `lt-api tests/d2_least_privilege.rs` | 1 | 0 | 0 |
| 10 | `lt-api tests/error_envelope.rs` | 3 | 0 | 0 |
| 11 | `lt-api tests/m00_us_001.rs` | 8 | 0 | 0 |
| 12 | `lt-api tests/m00_us_002.rs` | 9 | 0 | 0 |
| 13 | `lt-api tests/m00_us_003.rs` | 12 | 0 | 0 |
| 14 | `lt-api tests/m00_us_004.rs` | 18 | 0 | 0 |
| 15 | `lt-api tests/m00_us_005a.rs` | 25 | 0 | 0 |
| 16 | `lt-api tests/m00_us_005a_review.rs` | 18 | 0 | 0 |
| 17 | `lt-api tests/m00_us_006.rs` | 18 | 0 | 0 |
| 18 | `lt-api tests/m00_us_006_review_fixes.rs` | 1 | 0 | 0 |
| 19 | `lt-api tests/m00_us_007.rs` | 18 | 0 | 0 |
| 20 | `lt-api tests/m00_us_007_dispatcher_startup.rs` | 1 | 0 | 0 |
| 21 | `lt-api tests/m00_us_008.rs` | 7 | 0 | 0 |
| 22 | `lt-api tests/m00_us_008_ce.rs` | 1 | 0 | 0 |
| 23 | `lt-api tests/m00_us_008_hardening.rs` | 6 | 0 | 0 |
| 24 | `lt-api tests/m00_us_008_review_fix3.rs` | 2 | 0 | 0 |
| 25 | `lt-api tests/m00_us_010.rs` | 14 | 0 | 0 |
| 26 | `lt-api tests/m00_us_010_provisioning.rs` | 2 | 0 | 0 |
| 27 | `lt-api tests/m00_us_010_review_fixes.rs` | 10 | 0 | 0 |
| 28 | `lt-api tests/m00_us_010_shell_provisioning.rs` | 1 | 0 | 0 |
| 29 | `lt-api tests/m00_us_011.rs` | 8 | 0 | 0 |
| 30 | `lt-api tests/m00_us_011_review_fixes.rs` | 4 | 0 | 0 |
| 31 | `lt-api tests/pos_orders_performance.rs` | 2 | 0 | 0 |
| 32 | `lt-api tests/role_guard.rs` | 0 | 0 | 0 |
| 33 | `lt-api tests/server_startup.rs` | 3 | 0 | 0 |
| 34 | `lt-api tests/techdebt_authz.rs` | 16 | 0 | 0 |
| 35 | `lt-catalog` lib unittests | 0 | 0 | 0 |
| 36 | `lt-catalog tests/csv_io.rs` | 3 | 0 | 0 |
| 37 | `lt-core` lib unittests | 0 | 0 | 0 |
| 38 | `lt-core tests/core.rs` | 6 | 0 | 0 |
| 39 | `lt-enterprise` lib unittests | 0 | 0 | 0 |
| 40 | `lt-license-issue` unittests | 0 | 0 | 0 |
| 41 | `lt-enterprise tests/enterprise.rs` | 3 | 0 | 0 |
| 42 | `lt-enterprise tests/license_ee.rs` | 3 | 0 | 0 |
| 43 | `lt-events` lib unittests | 0 | 0 | 0 |
| 44 | `lt-events tests/events.rs` | 4 | 0 | 0 |
| 45 | `lt-foundation` lib unittests | 2 | 0 | 0 |
| 46 | `lt-foundation tests/auth.rs` | 4 | 0 | 0 |
| 47 | `lt-foundation tests/config.rs` | 8 | 0 | 0 |
| 48 | `lt-foundation tests/setup.rs` | 8 | 0 | 0 |
| 49 | `lt-identity` lib unittests | 0 | 0 | 0 |
| 50 | `lt-inventory` lib unittests | 2 | 0 | 0 |
| 51 | `lt-plugins` lib unittests | 0 | 0 | 0 |
| 52 | `lt-plugins tests/m07_unit.rs` | 4 | 0 | 0 |
| 53 | `lt-pos` lib unittests | 3 | 0 | 0 |
| 54 | `lt-purchasing` lib unittests | 2 | 0 | 0 |
| 55 | Doc-tests `lt_accounting` | 0 | 0 | 0 |
| 56 | Doc-tests `lt_api` | 0 | 0 | 0 |
| 57 | Doc-tests `lt_catalog` | 0 | 0 | 0 |
| 58 | Doc-tests `lt_core` | 0 | 0 | 0 |
| 59 | Doc-tests `lt_enterprise` | 0 | 0 | 0 |
| 60 | Doc-tests `lt_events` | 0 | 0 | 0 |
| 61 | Doc-tests `lt_foundation` | 0 | 0 | 0 |
| 62 | Doc-tests `lt_identity` | 0 | 0 | 0 |
| 63 | Doc-tests `lt_inventory` | 0 | 0 | 0 |
| 64 | Doc-tests `lt_plugins` | 0 | 0 | 0 |
| 65 | Doc-tests `lt_pos` | 0 | 0 | 0 |
| 66 | Doc-tests `lt_purchasing` | 0 | 0 | 0 |
| **總計** | **66/66 binaries ok** | **299** | **0** | **0** |

## 3. REV-05 — 只改 log 文字

```diff
-    eprintln!("M08_HIGH1 active->grace_period(EE,audit=2)->expired(CE,402,audit=2,same process)");
+    eprintln!("M08_HIGH1 active->grace_period(EE,audit=3)->expired(CE,402,audit=3,same process)");
```

只有一行 `eprintln!` 改動；`assert_eq!(before, 3)`、`assert_eq!(after, before, ...)` 及其他斷言全部冇郁。EE 全量入面 `m00_us_008.rs` **7/7** 通過。

## 4. Gate 2 — fmt／clippy

依 Gate 規範，Gate 2 (lint / syntax) 需要：對應語言的 linter 0 error / 0 warning，並在對話貼出 linter 完整 output。

```text
cargo fmt --all --check
→ 初次只指出新測試格式；按 auto_fix 跑 cargo fmt --all 後重跑：零輸出，exit 0

cargo clippy --workspace --all-targets -- -D warnings
→ Checking lt-api ...
→ Finished `dev` profile [unoptimized + debuginfo] target(s) in 17.00s
→ 0 error / 0 warning，exit 0

cargo clippy -p lt-api --all-targets --features ee -- -D warnings
→ Checking lt-enterprise ...
→ Checking lt-api ...
→ Finished `dev` profile [unoptimized + debuginfo] target(s) in 4.28s
→ 0 error / 0 warning，exit 0
```

## 5. Gate 3 — 最終全量回歸

依 Gate 規範，Gate 3 (regression) 需要：探針埋好 + 改動範圍內測試套件跑過，並在對話貼出「修改前 baseline + 修改後 output + Diff 對比」。範圍對帳見 §1.4；全量結果如下。

```text
full-ce-workspace.log result_lines=65 passed=256 failed=0 ignored=0 FAILED_lines=0
full-ee-lt-api.log result_lines=33 passed=244 failed=0 ignored=0 FAILED_lines=0
full-ee-workspace.log result_lines=66 passed=299 failed=0 ignored=0 FAILED_lines=0
```

- 全量 `cargo test` 共跑 **3 次**，冇超過任務上限；每次均喺 10 分鐘內完成。
- CE baseline **256 冇跌**；指定 EE package **244 冇跌**。
- `m00_us_010_shell_provisioning.rs` 顯示既有 `SKIPPED: no provisioning target`，但 libtest 將其計為 1 passed；三個口徑均一致，唔係本輪新漏跑。

## 6. OpenAPI／Redocly

```text
cargo run -q -p lt-api --bin gen-openapi -- /tmp/audit-cleanup-evidence/openapi-regenerated.json
wrote /tmp/audit-cleanup-evidence/openapi-regenerated.json
OPENAPI_CMP_EXIT=0

npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json
openapi/openapi.json: validated in 65ms
Woohoo! Your API description is valid. 🎉
```

## 7. 禁區／migration／檔案完整性

- 開工前對 `docs/**`、`prototype/**`、`guides/**`、`pos-terminal/**`、`web-admin/**`、`infra/**`、`.github/**`、`docker/**`、根 `README.md`、`ENGINEERING.md`、根 compose、`.env*` 共 **242 個檔案**做 SHA-256；收尾重新計算：**diff 0**。
- `crates/**/migrations/**` 共 **32 個檔案**開工前後 SHA-256：**逐位元組相同，diff 0**。
- `openapi/openapi.json` SHA-256 檢查：**OK**。
- **冇刪除任何檔案**；只有 §1.1 列明嘅死碼構件被刪。
- 冇跑根 `docker compose`；冇 `git add/commit/push/stash`；冇改 `docs/**` 或任何指定禁區。

## 8. 本輪改動檔案

```text
Cargo.lock
crates/lt-api/src/routes/import_export.rs
crates/lt-api/src/state.rs
crates/lt-api/tests/audit_rollout.rs
crates/lt-api/tests/m00_us_006.rs
crates/lt-api/tests/m00_us_008.rs
crates/lt-enterprise/Cargo.toml
crates/lt-enterprise/README.md
crates/lt-enterprise/src/audit.rs
crates/lt-enterprise/src/lib.rs
crates/lt-enterprise/tests/enterprise.rs
reports/AUDIT-cleanup.md
```

原始完整輸出及 baseline 保存在本機 `/tmp/audit-cleanup-evidence/`；核心數字、紅綠證據、SQL、逐 binary 表及禁區結果已內嵌本報告。
