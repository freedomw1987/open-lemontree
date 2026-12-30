# TECHDEBT-authz-fix4 — 獨立驗證 review（未參與實作）

日期：2026-12-29
審查者：獨立 reviewer（worktree `freedomw1987/review-f01`），未參與 fix4 實作。
對象：`freedomw1987/techdebt-authz` fix4（F-01 密碼審計旗標、F-03 未知 role_id 422、F-02 組織邊界判定）。

## 0. 最終裁定

> **F-01／F-03 fix 建議收貨（PASS）。**
> F-01 五項全部實測通過；F-03 未知 role 422／不可授 403 分得清；三表零變更；
> 回歸 CE **245 passed / 0 failed**、EE **203 passed / 0 failed**（baseline 一個都冇跌）；
> fmt／clippy(CE+EE)／OpenAPI diff 0／Redocly valid／前端 25/25／禁區零差異全部達標。
>
> F-02：作者「單組織獨立實例、Super Admin 係實例全域角色 → 設計允許」嘅**方向站得住**，
> 但 README 嘅**措辭過度概括**（講「可以管理實例內任何 organization_id 的員工」），
> 與 codebase 現有強制不變量有出入 → 新開 **F-04（LOW，非阻收貨）**。
>
> 時間盒：本次 review 超過 30 分鐘硬界（實測＋建基線用掉較多時間），已盡量做完所有必查項；
> 未驗證項見 §7。

---

## 1. F-01 — 密碼變更可分辨（MEDIUM，必須修）→ **PASS**

實作：`crates/lt-api/src/routes/identity.rs:433`
```rust
let mut after_snapshot = crate::audit::snapshot(&model);
after_snapshot["password_changed"] = serde_json::Value::Bool(input.password.is_some());
```

### 1.1 五項實測（EE build，真 HTTP（axum Router in-process）、真 SQL）

執行：
```
TEST_DATABASE_URL=postgres://lemon:***@127.0.0.1:5433/lemon_f01_review \
  cargo test -p lt-api --features ee --test techdebt_authz -- --nocapture --test-threads=1
→ test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 22.78s
```
（`lemon_f01_review` 係本輪自建嘅一次性隔離庫，收工時已 drop；整合測試本身用 `lt_test_<uuid>` schema。）

| # | 必查項 | 結果 | 證據 |
|---|---|---|---|
| ① | 只改名字 → `password_changed = false` | ✅ | 審計行 1 after = `{... "name":"N5 Audit Name Only", "password_changed": false ...}` |
| ② | 只改密碼 → `true` | ✅ | 審計行 2 after = `{... "name":"N5 Audit Name Only", "password_changed": true ...}` |
| ③ | 密碼＋其他欄位 → `true` | ✅ | 審計行 3 after = `{... "name":"N5 Audit Role And Password", "password_changed": true, "role":"N5 Audit Stock" ...}` |
| ④ | 掃全行：無任何 hash／明文 | ✅ | 見 §1.2 獨立探針：0 次命中 |
| ⑤ | 被拒攻擊（受限 manager 改 Super Admin 密碼）→ 零成功審計行 | ✅ | `N5_AUDIT_DENIED status=403 Forbidden body={"code":"AUTH_SCOPE_DENIED","message":"系統保護資料不可修改或刪除"}`；事後 `select action,before_snapshot,after_snapshot from audit_logs where action='identity.employee.updated'` → **count = 3**（攻擊前 3、攻擊後 3） |

作者報告嘅三行 `false`/`true`/`true` **同我實測一致**。

### 1.2 ④ 獨立探針（唔靠作者測試，自己 select 出嚟睇）

我另外寫咗一個獨立 poller（`/tmp/f01_probe.sh`，輔助檔，只讀），
喺測試跑嘅同時每 0.2 秒掃一次隔離庫所有 `lt_test_*` schema 嘅 `audit_logs` **全行**
（`action, before_snapshot::text, after_snapshot::text`），並對
`argon2` / `$2b$` / `Passw0rd` / `password_hash` 做全文比對。

結果（`/tmp/f01_probe.txt`）：

```
SCHEMA lt_test_841a7d6abdd048e7a50f141455795aa8s ROWCOUNT 0 → 1 → 2 → 3 → 4
FULLROW auth.login                || {} || {...admin@lemon.test...}
FULLROW identity.employee.updated || {"id":"eac1d073-...","name":"N5 Audit Target","role":"N5 Audit Staff","email":"n5-audit-target@lemon.test","role_id":"35d13ecb-...","is_active":true,"store_ids":[],"warehouse_ids":[]}
                                || {"id":"eac1d073-...","name":"N5 Audit Name Only",...,"password_changed":false}
FULLROW identity.employee.updated || {"...","name":"N5 Audit Name Only",...} || {"...","name":"N5 Audit Name Only",...,"password_changed":true}
FULLROW identity.employee.updated || {"...","name":"N5 Audit Name Only",...} || {"...","name":"N5 Audit Role And Password","role":"N5 Audit Stock","role_id":"cb3bd6d5-...","password_changed":true}

HASH_OR_PLAINTEXT_HIT 命中數 = 0        （全部 schema、全部行）
```

結論：
- **冇 `password_hash`、冇 argon2 hash、冇任何明文密碼**（連測試用嘅 `N5-New-Passw0rd!2026` / `Str0ng-Passw0rd!2026` 都搜唔到）。
- 該 schema 最終 ROWCOUNT = 4 = **1 條 `auth.login` ＋ 3 條 `identity.employee.updated`**；
  即係被拒攻擊**冇**產生第 4 條 `employee.updated` → 獨立佐證 ⑤。
- 結構上也唔可能漏：`Employee` 模型（`crates/lt-identity/src/models.rs`）根本冇 `password_hash` 欄位，
  snapshot 由 `crate::audit::snapshot(&Employee)` 生成 → 密碼欄位無路進入 payload。

### 1.3 F-01 補充觀察（唔阻收貨）

- 旗標喺 **after_snapshot**，before_snapshot 冇 `password_changed` key → 全行掃描時 before 唔會出現該 key，
  唔影響分辨力（分辨靠 after）。
- 旗標代表「**請求帶咗密碼**」，唔代表「密碼值與舊值不同」；同一明文重送都會 flag `true`
  （作者已喺 `reports/TECHDEBT-authz-fix4.md:223` 明示）。合理。

---

## 2. F-03 — 未知 role_id 422 / 不可授 403（LOW）→ **PASS**

實作：
- `crates/lt-identity/src/repository.rs:270-288` `role_assignment_metadata` → 回 `Option<(is_system, permission_codes)>`，
  角色唔存在 → `None`（唔會再回「空權限碼集」）。
- `crates/lt-api/src/routes/identity.rs:132-143` `ensure_assigned_role_in_caller_permissions`：
  `None` → `IdentityError::Validation("角色不存在或已停用")` → **422 `VALIDATION_ERROR`**；
  權限碼超出 caller → `PermissionEscalation` → **403 `AUTH_SCOPE_DENIED`**。兩條路徑**明確分開**。

### 2.1 實測輸出（同一個 EE test binary 內，`m02_f03_unknown_role_id_is_422_and_unassignable_role_is_403`）

```
F03_UNKNOWN_ROLE_PUT  status=422 Unprocessable Entity
  body={"code":"VALIDATION_ERROR","details":[],"message":"角色不存在或已停用",...}
F03_UNKNOWN_ROLE_POST status=422 Unprocessable Entity
  body={"code":"VALIDATION_ERROR","details":[],"message":"角色不存在或已停用",...}
F03_LEGAL_UNASSIGNABLE_ROLE status=403 Forbidden
  body={"code":"AUTH_SCOPE_DENIED","details":[],"message":"不可授出你未持有的權限碼：stock:adjust",...}
```

三表（`users` / `employee_roles` / `role_permissions`）before vs after 逐值相同 —— 我用 python
獨立比對過測試印出嘅 JSON 字符串：

```
F03_UNKNOWN_ROLE_PUT          before==after: True
F03_UNKNOWN_ROLE_POST         before==after: True
F03_LEGAL_UNASSIGNABLE_ROLE   before==after: True
```

→ **未知 role 422**、**合法但不可授 403**、**兩者唔係同一個碼**、**三表零變更**，全部達標。

### 2.2 Super Admin 路徑（code-read，未 runtime 實測）

`ensure_assigned_role_in_caller_permissions` 對 `auth.is_super_admin` 早退 `Ok(())`，
之後由 `repository::update_employee` → `validate_scopes()` 用
`select count(*) from roles where id=$1 and organization_id=$2 and is_active`
回同一個 `Validation("角色不存在或已停用")` → 422；
若目標係受保護帳號，`role_name(pool, unknown_role)` 亦先回 `Validation` → 422。
即係兩類 caller 都係 422，語意一致（作者報告 §2 亦咁講）。

---

## 3. F-02 — 組織邊界判定核（LOW）→ **結論方向成立，但措辭要改（見 F-04）**

### 3.1 我自己讀碼所得

| 事實 | 位置 | 對 F-02 嘅意義 |
|---|---|---|
| `update_employee` **冇**比對目標 `organization_id` | `crates/lt-identity/src/repository.rs:449-520` | 原 finding 成立（跨 org 冇硬欄） |
| `ensure_employee_in_scope` 對 super admin 直接 `Ok(())` | 同上 `:572-580` | Super Admin 唔受 target org / scope 限制 |
| **但** `validate_scopes()` 用**目標員工嘅 org** 驗 `role_id`（`roles.organization_id = target_org`） | 同上 `:629-646` | 跨 org 更新必須攞到目標 org 嘅 role UUID，唔係隨便就做到 |
| **但**審計 trigger 強制 `users.entity` 必須同事件 `organization_id` 同 org，否則 `raise exception 'audit entity does not match action and organization'` | `crates/lt-enterprise/migrations/0003_employee_update_audit.sql:44` | 跨 org 嘅 `identity.employee.updated` **寫唔到審計** |
| `single_organization()` 只 `select id from organizations order by created_at limit 1` | `crates/lt-identity/src/repository.rs:923-928` | 單組織係**慣例**（第一間 org），唔會拒絕第二行 org |
| 產品架構原則寫明「**單組織多門店自託管優先**：每間企業獨立實例部署，避免多租戶共享庫複雜度」 | `docs/system-design.md:12`（架構目標 2） | 作者引用嘅設計依據確實存在 |

### 3.2 判斷

- 引用嘅設計依據（`docs/system-design.md:12`）**真係存在**，而且寫得清楚：單組織、多門店、每間企業獨立實例。
- 在**受支援部署**（單一 org row）之下，F-02 描述嘅情況（Super Admin 跨 org 改員工）根本無從發生：
  `single_organization()` 令所有新建資源都落喺第一間 org；冇第二行 org 就冇「另一個 org 嘅員工」。
- 所以「唔係漏洞、係設計允許」呢個**結論方向係站得住嘅**，作者亦按要求補咗
  `crates/lt-identity/README.md`（記錄邊界 + 「若將來支援多組織共庫，必須先加 tenant 邊界」）。
- **但** README 寫「Super Admin 是實例全域角色，**可以管理實例內任何 `organization_id` 的員工**」——呢句講得太盡：
  照 codebase 現有不變量，跨 org 更新唔係「被允許並成功」，而係會喺**資料已 commit 之後**
  撞到審計 trigger 而失敗（見 F-04）。→ 新開 **F-04（LOW）**。

---

## 4. 新 findings

### F-04（LOW，非阻收貨）— F-02 README 措辭同 codebase 不變量唔一致

- **現況**：`crates/lt-identity/README.md` 寫「Super Admin …可以管理實例內任何 `organization_id` 的員工」。
- **問題**：若同一庫真係存在第二間 org，跨 org 更新嘅實際路徑係
  ① `ensure_employee_in_scope` 對 super admin 早退 → 通過；
  ② `validate_scopes()` 要求 `role_id` 屬**目標** org → 需要目標 org 嘅 role UUID；
  ③ `repository::update_employee` **獨立 transaction 已經 commit**（密碼／角色已改）；
  ④ 之後先寫審計 → trigger 檢查 `users.entity` 同 org → raise exception
     → HTTP 500、**零審計行**、但資料已改。
  即係「被允許」唔準確；真實語意係「跨 org 更新唔受支援，若被觸發會變成 500 ＋ 已提交變更 ＋ 零審計」。
- **為何 LOW**：受支援部署只有一間 org，觸發路徑需要直接改 DB 加第二行 org（超出支援範圍），
  且不影響 CE／EE 任何現行測試。
- **建議（唔阻收貨，一句話改）**：README 改成
  「受支援部署只有一間 `organization`；`single_organization()` 固定使用第一間 org，
  審計 trigger 亦要求被審計實體與事件同 org，因此跨 `organization_id` 的員工更新**並非受支援行為**
  （若被強行觸發會導致審計寫入失敗）；若將來正式支援多組織共庫，必須先加入 tenant 邊界與
  `organization_id` 檢查。」
- **未 runtime 實測**：我係 code-read 得出（未喺真實多 org 庫跑跨 org 更新）；時間盒所限。

### F-05（LOW，觀察，pre-existing，非 fix4 引入）— 建立員工時嘅初始密碼完全冇審計足跡

`append_audit_log` 允許嘅 action 清單（`crates/lt-enterprise/migrations/0003_employee_update_audit.sql:20-25`）
只有 `identity.role.updated`、`identity.employee.updated`，**冇 `identity.employee.created`**；
而 `create_employee` 亦冇發任何審計事件。
即係 F-01 修好咗「改密碼可分辨」，但「開新帳號 ＋ 設定初始密碼」仍然零審計足跡。
屬 pre-existing 缺口（唔係 fix4 造成），建議列為後續技術債，**唔影響今次收貨**。

### F-06（INFO）— `password_changed` 只喺 after_snapshot

before_snapshot 無 `password_changed` key。做「密碼有冇改過」查詢要睇 `after_snapshot->>'password_changed' = 'true'`；
唔影響分辨力，純記錄用。

---

## 5. 回歸（全部我自己跑，唔係引作者報告）

| 項目 | 指令 | 結果 |
|---|---|---|
| fmt | `cargo fmt --all --check` | **exit 0**，零輸出 ✅ |
| clippy（CE） | `cargo clippy --workspace --all-targets -- -D warnings` | **exit 0**，0 error／0 warning ✅（`Finished in 16.82s`） |
| clippy（EE） | `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | **exit 0**，0 error／0 warning ✅ |
| CE 全量 | `cargo test --workspace --no-fail-fast` | **exit 0**；**245 passed / 0 failed**（baseline 245，一個都冇跌）✅ |
| EE | `cargo test -p lt-api --features ee --no-fail-fast` | **exit 0**；**203 passed / 0 failed**（baseline 203）✅ |
| OpenAPI | `cargo run -q -p lt-api --bin gen-openapi -- /tmp/openapi_new.json` ＋ `diff` | `OPENAPI_DIFF=0` ✅（冇覆寫 repo 檔，輸出寫去 /tmp） |
| Redocly | `npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json` | `Woohoo! Your API description is valid. 🎉` ✅ |
| 前端 typecheck | `npm run typecheck`（web-admin） | exit 0 ✅ |
| 前端 lint | `npm run lint`（oxlint） | exit 0 ✅ |
| 前端 test | `npm run test` | `# tests 25 / # pass 25 / # fail 0` ✅ **25/25** |

### 5.1 CE／EE 逐 binary 分佈（我自己跑出嚟嘅數）

CE（`cargo test --workspace --no-fail-fast`）合計 **245**：
lt_accounting lib 0／domain 3；lt-api lib 0／gen-openapi 0／lt-server 0；
api 5；d2_least_privilege 1；error_envelope 3；m00_us_001 8；m00_us_002 9；m00_us_003 12；
m00_us_004 18；m00_us_005a 20；m00_us_005a_review 18；m00_us_006 18；m00_us_006_review_fixes 1；
m00_us_007 18；m00_us_007_dispatcher_startup 1；m00_us_008 0；m00_us_008_ce 1；m00_us_008_hardening 6；
m00_us_008_review_fix3 0；m00_us_010 14；m00_us_010_provisioning 2；m00_us_010_review_fixes 10；
m00_us_010_shell_provisioning 1；m00_us_011 8；m00_us_011_review_fixes 4；role_guard 0；server_startup 3；
techdebt_authz 12；lt_catalog lib 0／csv_io 3；lt_core lib 0／core 6；lt_enterprise lib 0／enterprise 3；
license_ee 0；lt_events lib 0／events 4；其餘 lib-only crate 0。**failed = 0**。

EE（`cargo test -p lt-api --features ee --no-fail-fast`）合計 **203**，**failed = 0**；
其中 `techdebt_authz` = **13**（比 CE 多 1 = `#[cfg(feature="ee")]` 嘅 `m08_f01_employee_update_password_flag_and_denied_attempt`）。

---

## 6. 禁區（vs 修前基線 checkpoint `7005194`＝fix4 dispatch 那一刻）

基線點樣搵到：本 repo 嘅 `refs/orca/checkpoints/*` 有大量快照；`7005194`（2026-12-29 11:34:18，
doc/orca-run.md 記錄「fix4 dispatched」）係**最後一個尚未包含 fix4 改動**嘅快照
（`git cat-file -p <sha>:crates/lt-api/src/routes/identity.rs | grep -c password_changed` = 0，
而最新嘅 `5b98ee9` = 1）。用 `git archive` 抽去 `/tmp/base_pre` 再 `diff -rq`（冇改任何 index／worktree）。

**fix4 全部改動（完整清單）**：

```
M crates/lt-api/src/routes/identity.rs
M crates/lt-api/tests/techdebt_authz.rs
M crates/lt-identity/src/repository.rs
A crates/lt-identity/README.md
M docs/orca-run.md          <- coordinator 帳檔（豁免）
M docs/trust-log.md         <- coordinator 帳檔（豁免）
A reports/TECHDEBT-authz-fix4.md
A reports/TECHDEBT-authz-fix2-review.md / fix3-review.md / authz-review.md（review 產物）
```

**禁區全部零差異 ✅**：
`docs/**`（除上面兩份 coordinator 帳檔）、`prototype/**`、`README.md`、`ENGINEERING.md`、
根 `docker-compose.yml` / `docker-compose.runtime-role.yml`、`.env*`、`guides/**`、`pos-terminal/**`、
`infra/**`、`.github/**`、`docker/**`、`web-admin/**` —— **冇一項出現喺 diff 清單**。

**既有 migration 逐位元組相同 ✅**（md5，`pre` = 修前基線 `7005194`，`now` = 現時工作樹）：

| 檔案 | md5 |
|---|---|
| `crates/lt-enterprise/migrations/0001_audit_logs.sql` | `fccffdfe6aefc5a6c796a3af71b3eda6`（pre = now） |
| `crates/lt-enterprise/migrations/0002_posting_and_plugin_audit.sql` | `1fde88d8f235ac833390d8ff03d40f47`（pre = now） |
| `crates/lt-enterprise/migrations/0003_employee_update_audit.sql` | `bfe29879804b626a13cf39169375f0ef`（pre = now） |
| `crates/lt-identity/migrations/0001_identity_init.sql` | `dae2d2348948f1f50ab5efdb33306f2e`（pre = now） |

即 fix4 **冇動過任何 migration**，EE 審計 trigger 邏輯同上一輪完全一樣。

---

## 7. 未驗證項 / 限制（如實聲明）

1. **超時**：本次 review 超過 30 分鐘硬界（建基線 + 首次 workspace 編譯用掉較多時間）。
   所有 §1／§2 必查項同 §5／§6 回歸都做齊並有實際輸出，但係我冇做「作者報告以外嘅額外前端瀏覽器 E2E」。
2. **F-02 跨 org runtime 未實測**：F-04 嘅「跨 org 更新 → 500 ＋ 已提交 ＋ 零審計」係**讀碼推論**，
   我冇喺真實多 org 資料庫跑過（需要手動加第二行 org，超出受支援部署範圍）。
3. **冇跑 live 帳號改動**：全程用一次性隔離庫 `lemon_f01_review`（已 drop），
   冇改 `lemon` 庫任何帳號／角色資料；`lt_test_*` schema 由測試自己 teardown。
4. **冇做跨版本 migration 升級演練**（例如由 0002 庫升到 0003）——但 fix4 根本冇改 migration，
   呢個風險同上一輪 review 相同（上一輪已驗過）。
5. **冇審 `plugins/`、`pos-terminal/`、`spikes/`** 嘅完整內容（禁區零差異，無回歸可能）。
6. **一次 cargo 測試輸出被 `head` 截斷**：第一次跑 CE workspace 時我用 `| head -80`，導致 SIGPIPE
   令該次 run 中途終止；之後已重跑完整版（exit 0，245/0）並以該次為準。

---

## 8. 結論

- **F-01（MEDIUM）**：五項全部實測通過 → **已修好，建議收貨**。
- **F-03（LOW）**：未知 role 422、不可授 403、三表零變更、兩者分得清 → **已修好，建議收貨**。
- **F-02（LOW）**：判定方向（單組織獨立實例 → 唔係漏洞）**成立**，README 已補邊界與未來 tenant 要求；
  但 README 一句話講得太盡 → **F-04（LOW）** 建議下一輪順手改字，**唔阻今次收貨**。
- **回歸**：fmt／clippy(CE+EE)／CE 245／EE 203／OpenAPI diff 0／Redocly valid／前端 25/25／禁區零差異／
  migration 0001-0003 逐位元組相同 —— 全部達標。
- **最終裁定：F-01／F-03 fix 建議收貨（PASS）。**
