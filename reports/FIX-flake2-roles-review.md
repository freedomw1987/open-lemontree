# FIX-flake2-roles-review：TEST-FLAKE-2 獨立驗證 review

> **Reviewer**：獨立 reviewer worker（**未參與實作**；Orca coordinator 派發）
> **Task／Dispatch**：`task_783ec93a0d99`／`ctx_4fc8661a8557`
> **審查日期**：2026-12-29
> **審查工作區**：`/Users/apple/orca/workspaces/open-lemontree/review-flake2`
> **被審工作區**：`/Users/apple/orca/workspaces/open-lemontree/fix-flake2-roles`（作者）、`/Users/apple/Sites/localhost/open-lemontree`（主工作區）

---

## 結論

**TEST-FLAKE-2 建議收貨（PASS）。**

我用**自己製造的外來角色干擾**重現咗舊版真紅（`m00_us_010_review_fixes.rs:679` → `left: 37, right: 36`，同作者報告嘅簽名一致），再用**同一個干擾**驗證現行版本全綠；並用**真正嘅 pre-fix 原始檔**做 A/B 對照（3/3 紅 vs 3/3 綠）。逐個改動核對後，**冇任何斷言被放寬或刪除**；反而有 1 個純新增斷言、4 個由「叢集淨數」收緊成「自己個角色精確為 0」嘅強化。改動**完全限於 `crates/lt-api/tests/**` 5 個測試檔 ＋ 1 個報告**，生產程式、migration、docker／scripts、禁區**零差異**。

**冇 HIGH 級發現。** 有 2 個 LOW／INFO 殘留（見 §9），唔阻收貨。

---

## 1. 審查方法：點樣搵到「真正嘅 pre-fix baseline」

呢個 repo 嘅 git **只 tracking `README.md`**（`git ls-files` = 1 個檔），其餘源碼全部 untracked，所以一般 `git diff` 證明唔到禁區差異。但 Orca 每個工作區都會打 **checkpoint commit**（`author Orca <checkpoints@orca.local>`），而呢啲 commit **唔喺 `git log` 嘅 reachable 集合**（`git log --all` 只見 1 個 commit），但 object DB 仍然保留：

```text
$ git count-objects -v
count: 2798 …                       # 1719 blobs / 960 trees / 122 commits
$ git cat-file --batch-all-objects --batch-check | awk '$2=="commit"' | wc -l
122
```

我按 committer timestamp 排序搵到兩個關鍵 checkpoint：

| checkpoint commit | 時間（Asia/HK） | tree | 意義 |
|---|---|---|---|
| `96390fac5be9ef132dcfe343e9c74d1a8a9213af` | **2026-12-29 06:46:54** | `10a088df5930af629423cb0365cf14db938071ec` | **作者任務派發瞬間 ＝ PRE-FIX 基線** |
| `8b9633933c94a8f6817b0fc1db489731bb6e9af1` | 2026-12-29 07:20:37 | `2be02dc4aeb6ce302c7e297442c91854af411599` | **本 review 派發瞬間 ＝ POST-FIX 狀態** |

06:46:54 正是作者 task dispatch 時間（見 `docs/orca-run.md`），07:20:37 正是 review task dispatch 時間（07:20:39）。用 `git archive` 抽兩棵樹出嚟做 byte-level 對照：

```text
$ git archive 10a088df… | tar -x -C /tmp/flake2-pre
$ git archive 2be02dc4… | tar -x -C /tmp/flake2-post
$ diff -rq /tmp/flake2-pre /tmp/flake2-post
Files …/tests/m00_us_006_review_fixes.rs … differ
Files …/tests/m00_us_010_provisioning.rs … differ
Files …/tests/m00_us_010_review_fixes.rs … differ
Files …/tests/m00_us_010_shell_provisioning.rs … differ
Files …/tests/role_guard.rs … differ
Files …/docs/orca-run.md … differ
Files …/docs/trust-log.md … differ
Only in /tmp/flake2-post/reports: FIX-flake2-roles.md
```

→ **作者嘅完整改動集就係上面 8 項**，全 repo 其餘部分**零差異**。呢個同時亦解答咗任務要求 3.6（生產零改動）同 3.8（禁區零差異）：**唔使靠 mtime 猜、唔使靠作者自述**。

> 補充：我另外用 object DB 內嘅孤立 blob 獨立重建咗同一份 pre-fix 內容，兩條路徑得出嘅 5 個檔案 SHA-256 **完全一致**（例如 `role_guard.rs` pre = `3e25e801…`、post = `82cad280…`；`m00_us_010_review_fixes.rs` pre = `6c44dc79…`、post = `11018ba6…`），交叉驗證成立。

---

## 2. 逐項結果（對應任務 §3）

| # | 必查項 | 結果 | 證據位置 |
|---|---|---|---|
| 3.1 | **重現（核心）**：自己造干擾 → 舊版真紅、現行版綠 | ✅ **通過** | §3 |
| 3.2 | **冇放寬斷言**（逐檔逐改動 intent 保住） | ✅ **通過，0 個弱化** | §4 |
| 3.3 | 掃全 `tests/**` 仲有冇其他 unscoped 叢集級斷言 | ⚠️ **同 class 已修完**；搵到 1 個形式上 unscoped 但值不變嘅殘留（LOW） | §6 |
| 3.4 | **Mutation 自己驗** | ✅ **通過**（2 個 mutation 都真紅） | §5 |
| 3.5 | **穩定性**：並行 CE ≥4 次 ＋ EE ≥2 次 | ✅ **通過**（CE 4×233/0、EE 2×190/0，全部**干擾持續進行中**） | §7 |
| 3.6 | **冇改生產** | ✅ **通過**（改動集只有 5 個 `tests/**` 檔 ＋ 1 報告） | §1、§8 |
| 3.7 | fmt／clippy（CE＋EE） | ✅ **通過**（三條全部 exit 0） | §8 |
| 3.8 | **禁區**、migration 逐位元組相同 | ✅ **通過** | §8 |
| 3.9 | **最終裁定** | ✅ **PASS（建議收貨）** | §0、§10 |

---

## 3. 重現：自己造干擾 → 舊版真紅、現行版綠

### 3.1 干擾工具（自己寫，喺 `/tmp`）

用**獨立 session**（`docker exec open-lemontree-postgres-1 psql`，唔經測試進程）反覆建立／刪除一個**與被測角色無關**嘅角色 `flake2_review_overlap`：

```sh
# /tmp/flake2_interfere.sh （節錄）
echo "drop role if exists flake2_review_overlap;"
echo "create role flake2_review_overlap nologin;"
echo "select pg_sleep(0.03);"
echo "drop role if exists flake2_review_overlap;"
echo "select pg_sleep(0.07);"
```

實測干擾確實在生效（連續抽樣見角色存在／不存在交替）：

```text
1
0
1
0
1
0
```

### 3.2 A/B：同一個干擾，PRE-FIX 原始檔 vs 現行檔

我把 **checkpoint 抽出嘅真正 pre-fix 原始檔**（唔係我自己改寫嘅近似版）放返落 `crates/lt-api/tests/`，然後喺**干擾持續進行**期間跑：

```text
########## PRE-FIX (OLD) CODE UNDER INTERFERENCE ##########
$ cargo test -p lt-api --test m00_us_010_review_fixes --no-fail-fast
test m05_review_c_least_privilege_role_posts_but_cannot_bypass_ledger_guards ... FAILED
test m05_runtime_role_provisioning_sql_is_idempotent_on_existing_schema ... FAILED
thread '…m05_review_c…' panicked at crates/lt-api/tests/m00_us_010_review_fixes.rs:620:5:
  left: 37
 right: 36
thread '…m05_runtime_role_provisioning_sql_is_idempotent_on_existing_schema' panicked at
  crates/lt-api/tests/m00_us_010_review_fixes.rs:679:5:
  left: 37
 right: 36
test result: FAILED. 8 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.22s
```

→ **重現成功，而且失敗簽名同作者報告完全一致（`m00_us_010_review_fixes.rs:679`、`left 37 / right 36`）**。呢個係**獨立**重現，唔係轉述。

再跑 3 輪，證明係**隨機紅**（每次紅 1–2 個）：

```text
--- old run 1   test result: FAILED. 9 passed; 1 failed; …
--- old run 2   test result: FAILED. 9 passed; 1 failed; …
--- old run 3   test result: FAILED. 8 passed; 2 failed; …
```

換回 **現行（post-fix）版本**，**同一個干擾進程一直開住**，再跑 3 輪：

```text
--- new run 1   m00_us_010_review_fixes   test result: ok. 10 passed; 0 failed; …
                m00_us_010_provisioning    test result: ok.  2 passed; 0 failed; …
--- new run 2   m00_us_010_review_fixes   test result: ok. 10 passed; 0 failed; …
                m00_us_010_provisioning    test result: ok.  2 passed; 0 failed; …
--- new run 3   m00_us_010_review_fixes   test result: ok. 10 passed; 0 failed; …
                m00_us_010_provisioning    test result: ok.  2 passed; 0 failed; …
```

### 3.3 另一組獨立證據：自己手改「數全叢集」→ 紅；現行版 → 綠

除咗用原始檔，我另外做咗兩次**由我手寫**嘅等價還原（任務要求 3.1 明文允許嘅「暫時改返數全叢集，跑一次再還原」）：

**(a) 確定性紅**——喺 `m00_us_010_review_fixes.rs` 加返舊式 `role_count()`（全叢集計數）before/after 斷言，測試跑到一半時由獨立 session 建立無關角色：

```text
thread 'm05_runtime_role_provisioning_sql_is_idempotent_on_existing_schema' panicked at
  crates/lt-api/tests/m00_us_010_review_fixes.rs:677:5:
assertion `left == right` failed: cluster role count changed
  left: 36
 right: 37
test result: FAILED. 0 passed; 1 failed; …            cargo_exit=101
```

**(b) 隨機性紅**——喺 `m00_us_010_provisioning.rs` 加返舊式叢集計數，持續干擾下連跑 8 次：

```text
run 1: RED    left: 36  right: 37
run 2: GREEN
run 3: GREEN
run 4: GREEN
run 5: RED    left: 37  right: 36
run 6: RED    left: 37  right: 36
run 7: GREEN
run 8: RED    left: 37  right: 36
OLD_STYLE provisioning.rs: red=4 green=4
```

**同一個干擾、同一個測試**，只係換成**現行（修好）版本**，連跑 8 次：

```text
run 1..8: GREEN × 8
FIXED provisioning.rs under interference: red=0 green=8
```

### 3.4 干擾期間受影響 binary 全部綠

干擾持續進行時，四個受影響 binary 實測：

```text
=== m00_us_010_review_fixes       test result: ok. 10 passed; 0 failed; …
=== m00_us_010_provisioning        test result: ok.  2 passed; 0 failed; …
=== m00_us_006_review_fixes       test result: ok.  1 passed; 0 failed; …
=== m00_us_010_shell_provisioning  test result: ok.  1 passed; 0 failed; …
```

`m00_us_010_shell_provisioning` 預設會 SKIPPED，所以我另外用真 wrapper 環境行咗**真跑**路徑（兩條路徑都驗）：

```text
export LT_PROVISION_PG_TARGET='127.0.0.1:5433'
export LT_PROVISION_PSQL='scripts/psql-direct-docker.sh'
$ cargo test -p lt-api --test m00_us_010_shell_provisioning -- --nocapture
RUNTIME_ROLE_PROVISION=PASS role=lt_shell_probe_bfb7c9f02261459498e8fbe4e1ed31e6 schema=lt_test_addba5a9eaef488da5af54ab2eb01acd
M05_SHELL_GRANTS existing_nologin=true rolcanlogin=true definer_execute=5/5 table_dml_grants=85 below_blanket=228 secret_table_grants=0 stock_ledger_select=true api_key_hash_select=false
M05_SHELL_ROLE_CLEANUP existing_nologin=true role=lt_shell_probe_bfb7c9f02261459498e8fbe4e1ed31e6 temporary_role_dropped=true
test result: ok. 1 passed; 0 failed; …  finished in 3.28s
```

### 3.5 復原證明

所有臨時改動都係用 `git archive` 抽出嘅 canonical 檔案覆蓋返，唔係「反 patch」，所以唔可能殘留：

```text
$ diff -rq --exclude=target --exclude=.git /tmp/flake2-post /Users/apple/orca/workspaces/open-lemontree/review-flake2
（無輸出 ＝ 工作區與 post-fix 快照逐位元組相同）

$ shasum -a 256 crates/lt-api/tests/*.rs（受影響 5 檔）
6bab86736d47124bbf58eb463b7a58a7366f206af0c1ea177da37fd2ee7992af  m00_us_006_review_fixes.rs
82cad280d5283cd7db541206832d05bee66a5fe61c35a9e03fc200983b632aba  role_guard.rs
11018ba66ee476e584d177d7b6700b11f601142df45bc1a17c234709061d927d  m00_us_010_review_fixes.rs
553f4ec632079a1987ff0865f559c8ae44ca35ae43fe31ab70a82c9b1deae108  m00_us_010_provisioning.rs
d95eeebcbc0ef1fca38966b0fae65dd5a97fa5137f1e31139e83032a3c16dbaa  m00_us_010_shell_provisioning.rs
```

（最後一個 `m00_us_010_review_fixes.rs` = `11018ba6…`，**同作者報告裡面自己公布嘅 SHA-256 一致**。）

DB 側：`pg_roles` 由 review 開始到結束都係 **36**（干擾角色清走後亦係 36），冇任何測試角色殘留：

```text
$ docker exec open-lemontree-postgres-1 psql -U lemon -d lemon -tAc "select count(*) from pg_roles"
36
$ … "select count(*) from pg_roles where rolname like 'lt_runtime_%' or … or rolname like 'lt_m06_least_%'"
0
```

---

## 4. 逐個改動：改前驗咩 → 改後驗咩 → 意圖有冇保住

> 全部行號係 **pre-fix 原始檔** 行號（由 checkpoint tree 抽出）。「意圖」一欄係我按「原本想驗乜」逐條判斷，唔係轉述作者說法。

### 4.1 `crates/lt-api/tests/role_guard.rs`（+10 行）

| 改前 | 改後 |
|---|---|
| （無此 helper） | `pub async fn assert_role_absent(pool, role)`：`select count(*) from pg_roles where rolname=$1` → `assert_eq!(remaining, 0, "temporary role 未回收：{role}")` |

- **意圖**：無（純新增共用 helper）。
- **保住？** ✅ 純新增，**冇刪任何嘢**。helper 係**精確到單一角色名**（`rolname=$1`），唔係 delta、唔係 prefix，唔會被外來角色「抵銷」。
- 4 個 `mod role_guard;` binary **全部**都有 call site（避免 `-D dead_code`）：
  `m00_us_006_review_fixes:156`／`m00_us_010_provisioning:116,145`／`m00_us_010_review_fixes:612,667,698`／`m00_us_010_shell_provisioning:152`。

### 4.2 `crates/lt-api/tests/m00_us_010_provisioning.rs` — OP-1 測試

| 改前（原 21、120–130） | 改後（現 116） |
|---|---|
| `roles_before = select count(*) from pg_roles`（測試前）<br>`roles_after = select count(*) from pg_roles`（drop role 後）<br>`assert_eq!(roles_after, roles_before, "測試前後 cluster role 數目必須一致")` | `role_guard::assert_role_absent(&admin, &role).await;`（`lt_runtime_op1_<uuid>` 精確 0 筆） |

- **原本意圖**：①「provisioning 真係回收咗自己嘅角色」；②「測試零 cluster role 污染」（檔頭 doc comment 原文）。
- **保住？** ✅ **保住，而且更嚴**。
  - 舊斷言係**淨數**：只要有另一個 session 同時加／減角色就誤判；更關鍵係，**自己個角色殘留可以被外來角色嘅增減「抵銷」而唔被捉到**（例如自己漏 1 個、外來刪 1 個 → 淨數一樣 → 綠）。
  - 新斷言係**精確到角色名**，自己個角色殘留就必紅。
  - 「零 cluster 污染」嘅覆蓋面有冇縮？**冇**：`docker/runtime-role-grants.sql` 只會 `create/alter role` **GUC 指定嘅同一個**角色（`v_role`），`scripts/provision-runtime-role.sh` 亦只處理 `LT_RUNTIME_ROLE` 一個 → 每個測試只可能產生**一個**角色，逐名檢查 == 全覆蓋。
- **其餘斷言全部保留（diff 內冇其他 hunk）**：修前 NOLOGIN 連線必失敗（`assert!(before.is_err())`）、`rolcanlogin/no superuser/no createdb/no createrole/no inherit` 五項、真 TCP 連線 + `current_user == role`、五個 definer `EXECUTE` = 5/5。

### 4.3 `crates/lt-api/tests/m00_us_010_provisioning.rs` — panic guard 測試

| 改前（原 142、162–173） | 改後（現 145） |
|---|---|
| `roles_before = count(pg_roles)`<br>`remaining = count(pg_roles where rolname=$1)`；`assert_eq!(remaining, 0, "panic 後角色仍殘留：{role}")`<br>`roles_after = count(pg_roles)`；`assert_eq!(roles_after, roles_before)` | `role_guard::assert_role_absent(&admin, &role).await;` |

- **原本意圖**：「panic 路徑會清理（角色＋schema）」。
- **保住？** ✅ **完全保住**。改前**本身已經有** role-scoped `remaining == 0` 斷言（SQL 同語義一模一樣：`count(pg_roles where rolname=$1) == 0`），改後只係**搬咗入共用 helper**；被刪嘅只係**重複而且會誤傷**嘅叢集總數斷言。**冇任何原本驗得到嘅嘢現在驗唔到**。
- `assert!(panic.is_panic())` 保留；`TestRoleGuard`（`Drop` → 獨立 OS thread 真 DB 收尾）完全冇改。

### 4.4 `crates/lt-api/tests/m00_us_010_shell_provisioning.rs`

| 改前（原 42、158–163） | 改後（現 152–156） |
|---|---|
| 迴圈**之前**取一次 `roles_before = count(pg_roles)`；迴圈**之後**取一次 `roles_after`；`assert_eq!(roles_after, roles_before)` | **每一輪** `drop role` 之後即刻 `role_guard::assert_role_absent(&admin, &role)`（`lt_shell_probe_<uuid>` 精確 0 筆） |

- **原本意圖**：①「新建 NOLOGIN 同既有 NOLOGIN 兩條路徑都 work」；②「兩輪角色都被回收」；③「零 cluster role 污染」。
- **保住？** ✅ **保住，而且更嚴**。舊版係**兩輪加埋嘅淨數**（一輪漏、另一輪多漏／多清都可能抵銷）；新版係**每一輪逐個角色精確檢查**，由「寬鬆淨數」收緊成「逐輪即時回收」。
- **其餘斷言全部保留（diff 內冇其他 hunk）**：shell exit code、`RUNTIME_ROLE_PROVISION=PASS`、五項 role attributes、`definer_execute = 5/5`、`table_dml_grants < table_count*4`（唔准 blanket DML）、`secret_table_grants == 0`、`stock_ledger` 有 SELECT、`plugins.api_key_hash` 冇 SELECT。

### 4.5 `crates/lt-api/tests/m00_us_010_review_fixes.rs` — 三個 role 測試

| 改前 | 改後 |
|---|---|
| 全域 helper `role_count(pool) = select count(*) from pg_roles`（原 477）<br>三個測試各自 `roles_before = role_count(&admin)`；收尾 `assert_eq!(role_count(&admin).await, roles_before)` | 移除 helper；三個測試收尾各自 `role_guard::assert_role_absent(&admin, &role).await`（`lt_runtime_probe_<uuid>`／`lt_provision_probe_<uuid>`／`lt_acl_probe_<uuid>` 精確 0 筆） |

| 測試 | 原本意圖 | 保住？ |
|---|---|---|
| `m05_review_c_least_privilege_role_posts_but_cannot_bypass_ledger_guards` | runtime role 過帳 201／可紅沖 201／不平衡入帳 DENIED／缺 client DENIED／6 條特權繞過全部 DENIED／分錄不可篡改 ＋ 角色回收 | ✅ 保住（角色回收由淨數→精確）；**其餘 9 條斷言 diff 內完全冇動** |
| `m05_runtime_role_provisioning_sql_is_idempotent_on_existing_schema` | 舊 volume 已有表／函式但 grant 被清 → 兩輪 provisioning 都成功（`grants == 5`、`rolcanlogin`）＋ 角色回收 | ✅ 同上 |
| `m05_review_l06_m04_and_m05_definer_functions_have_no_public_execute_and_runtime_grant` | **PUBLIC EXECUTE = 0**（5 個 M04/M05 definer 函式）＋ **runtime grant = 5** ＋ 角色回收 | ✅ 同上；`public_grants == 0`（現 682–687）同 `runtime_grants == 5`（現 688–691）**原封不動保留** |

### 4.6 `crates/lt-api/tests/m00_us_006_review_fixes.rs`

| 改前（現 152–157） | 改後（現 156） |
|---|---|
| `drop role {role}` → `cleanup.disarm()`（**冇任何角色回收斷言**） | `drop role {role}` → `role_guard::assert_role_absent(&admin, &role).await` → `cleanup.disarm()` |

- **原本意圖**：呢個檔案**本來就冇**叢集級／角色級回收斷言。
- **保住？** ✅ **純新增（強化）**，冇刪任何嘢。作用：①令共用 helper 喺呢個 binary 都有用（clippy `-D dead_code`），②順手補返同類角色回收驗證。
- 其餘斷言（lt_app EXECUTE 3/3、PUBLIC 0/3、`rolsuper/createdb/createrole` 全 false、真 receipt 3.0000、balance 3.0000、total_cost 37.5000）完全冇動。

### 4.7 意圖保住小結

| 判斷 | 數量 |
|---|---|
| 變成**弱斷言**或**刪斷言**（＝HIGH） | **0** |
| **純新增**斷言 | 1（`m00_us_006_review_fixes.rs`）＋ 1 個共用 helper |
| **由叢集淨數收緊成自己個角色精確 0** | 6 處（原 6 條 `assert_eq!(count(pg_roles), before)`） |
| **純搬位／去重**（語義不變） | 1 處（panic guard 嘅 role-scoped `remaining == 0` → helper） |

**冇任何一處意圖冇保住。**

---

## 5. Mutation：自己驗，斷言真係仲識咬人

### 5.1 Mutation A — 令 provisioning 被跳過

改 `provision_unique_role`：當 `FLAKE2_SKIP_PROVISION=1` 時提早 return（**只改測試 helper，冇改生產**）：

```text
$ FLAKE2_SKIP_PROVISION=1 cargo test -p lt-api --test m00_us_010_review_fixes \
    m05_review_l06_m04_and_m05_definer_functions_have_no_public_execute_and_runtime_grant -- --exact --nocapture
thread '…m05_review_l06…' panicked at crates/lt-api/tests/m00_us_010_review_fixes.rs:694:5:
assertion `left == right` failed: 五個函式都要只授目前 runtime login role
  left: 0
 right: 5
test result: FAILED. 0 passed; 1 failed; …            cargo_exit=101 (expected)
```

**`left: 0, right: 5`** — 同作者報告一致。另外兩個 role 測試喺同一 mutation 下亦真紅：

```text
--- m05_review_c_least_privilege_role_posts_but_cannot_bypass_ledger_guards
    panicked at crates/lt-api/tests/m00_us_010_review_fixes.rs:519:10
    test result: FAILED. 0 passed; 1 failed; …
--- m05_runtime_role_provisioning_sql_is_idempotent_on_existing_schema
    panicked at crates/lt-api/tests/m00_us_010_review_fixes.rs:655:9   left: 0  right: 5
    test result: FAILED. 0 passed; 1 failed; …
```

→ **證明「5 個 EXECUTE grant 齊」、「PUBLIC=0／runtime=5」、「idempotent grants」呢啲原意圖仍然會失效被捉到，唔係放寬成永遠綠。**

### 5.2 Mutation B — 令角色唔被回收（驗證新 helper 本身唔係空斷言）

故意刪走 L06 測試嘅 `drop role`（令 `lt_acl_probe_<uuid>` 殘留）：

```text
thread '…m05_review_l06…' panicked at crates/lt-api/tests/role_guard.rs:12:5:
assertion `left == right` failed: temporary role 未回收：lt_acl_probe_de8c45a9a4d74150b6621a1b8306f5c9
  left: 1
 right: 0
test result: FAILED. 0 passed; 1 failed; …
```

→ **新 helper 確實會捉到殘留角色**，唔係一句 `assert!(true)`。

### 5.3 還原證明

```text
$ shasum -a 256 crates/lt-api/tests/m00_us_010_review_fixes.rs
11018ba66ee476e584d177d7b6700b11f601142df45bc1a17c234709061d927d   （= post-fix 快照，同作者公布值一致）
$ diff -rq --exclude=target --exclude=.git /tmp/flake2-post .            （無輸出）
$ grep -rn "FLAKE2_SKIP_PROVISION" crates/    → 0 matches（還原乾淨）
```

---

## 6. 掃描：`tests/**` 仲有冇其他 unscoped 叢集級斷言

### 6.1 `pg_roles`（本 class）

| | unscoped `count(*) from pg_roles` |
|---|---|
| PRE-fix | **7 處**（`m00_us_010_provisioning` 6 處 SQL、`m00_us_010_shell_provisioning` 2 處 SQL、`m00_us_010_review_fixes` helper 1 處）→ 共 **6 條** before/after 相等斷言 |
| POST-fix | **0 處**。剩下嘅 `pg_roles` 全部係 `where rolname = $1`（單一角色） |

→ **同作者報告 §2 嘅「7 個 SQL 位置／6 條斷言」完全對得上**，我獨立數返係 7 / 6。**呢個 class 修完。**

### 6.2 其他 catalogue（`pg_indexes`／`pg_namespace`／`pg_class`／`pg_proc`／`pg_extension`／`pg_stat_activity`／`pg_database`）

逐個 catalog 掃全 `crates/*/tests/**`（35 個測試檔）：

| Catalog / 物件 | 發現 | 判定 |
|---|---|---|
| `pg_index`（`pg_indexes` 前科） | `m00_us_003.rs:221/681/698` 全部有 `join pg_namespace n … where n.nspname = current_schema()` | ✅ schema-scoped，安全 |
| `pg_class` / `pg_namespace` | 只出現喺上面嘅 `pg_index` join，同 `m00_us_005a*.rs:1131`、`m00_us_007.rs:1064/1468`、`m00_us_011.rs:845/871` —— 全部有 `n.nspname = current_schema()` 或 `pronamespace = current_schema()::regnamespace` | ✅ 安全 |
| `pg_proc` | `m00_us_005a.rs:1131`、`m00_us_005a_review.rs:1424/1446`、`m00_us_007.rs:1064/1468`、`m00_us_011.rs:845/871`、`m00_us_010_review_fixes.rs:649/682/688`、`m00_us_010_provisioning.rs:101`、`m00_us_010_shell_provisioning.rs:100` —— 全部 schema-scoped | ✅ 安全 |
| **`pg_proc`（無 schema filter）** | **`m00_us_010.rs:518`**：`select coalesce(sum(case when acl.grantee = 0 then 1 else 0 end),0) from pg_proc p … where p.proname in ('append_journal','reverse_journal')` | ⚠️ **LOW 殘留**，見 §9 F-1 |
| `pg_extension` | `m00_us_007.rs:1674`（`count(*) from pg_extension where extname='pgcrypto'`，喺**全新 database** 上斷言 == 0）、`:1681` | ✅ per-database 且值恆定，安全 |
| `pg_stat_activity` | `m00_us_007.rs:1688`（`pg_terminate_backend`，唔係計數斷言）；`crates/lt-api/src/routes/enterprise.rs:453`（**生產**診斷用，唔係測試斷言） | ✅ 安全 |
| `pg_database`／`pg_authid`／`pg_tables`／`pg_settings`／`pg_depend`／`pg_type` | `tests/**` **0 matches** | ✅ |
| `information_schema` | `m00_us_010_shell_provisioning.rs:106/111/121` —— 全部有 `table_schema=$1`／`grantee=$1` filter | ✅ 安全 |

### 6.3 其他防「走後門」檢查

```text
$ grep -rn "#\[ignore\]" crates/*/tests/*.rs                → 0 matches
$ grep -rn "serial_test|test-threads" crates/ scripts/ .github/ → 0 matches
$ grep -rn "flake2|FLAKE2" crates/ docker/ scripts/         → 0 matches（還原乾淨）
```

---

## 7. 穩定性實測

**全部用預設並行**（冇 `--test-threads=1`、冇 `#[ignore]`、冇 serial 化）。
**6 輪全過程中，干擾程式一直開住**（反覆 create/drop `flake2_review_overlap`）。

```text
$ cargo test --workspace --no-fail-fast          # CE
$ cargo test -p lt-api --features ee --no-fail-fast   # EE
```

| Run | 結果 | Exit |
|---|---|---|
| CE 1 | **233 passed / 0 failed / 0 ignored** | 0 |
| CE 2 | **233 passed / 0 failed / 0 ignored** | 0 |
| CE 3 | **233 passed / 0 failed / 0 ignored** | 0 |
| CE 4 | **233 passed / 0 failed / 0 ignored** | 0 |
| EE 1 | **190 passed / 0 failed / 0 ignored** | 0 |
| EE 2 | **190 passed / 0 failed / 0 ignored** | 0 |

原始 log：`/tmp/flake2_ce_1..4.log`、`/tmp/flake2_ee_1..2.log`、`/tmp/flake2_stability.log`（輔助檔放 `/tmp`，符合任務要求）。

**額外 targeted 穩定性**（干擾持續中）：現行版 `m00_us_010_review_fixes` 3/3 綠、`m00_us_010_provisioning` 3/3 綠（§3.2）。

---

## 8. 冇改生產、禁區零差異、fmt／clippy

### 8.1 改動集（byte-level，用 checkpoint tree 對照）

```text
$ diff -rq /tmp/flake2-pre /tmp/flake2-post
Files …/crates/lt-api/tests/m00_us_006_review_fixes.rs … differ
Files …/crates/lt-api/tests/m00_us_010_provisioning.rs … differ
Files …/crates/lt-api/tests/m00_us_010_review_fixes.rs … differ
Files …/crates/lt-api/tests/m00_us_010_shell_provisioning.rs … differ
Files …/crates/lt-api/tests/role_guard.rs … differ
Files …/docs/orca-run.md … differ
Files …/docs/trust-log.md … differ
Only in /tmp/flake2-post/reports: FIX-flake2-roles.md
```

→ **全部改動喺 `crates/lt-api/tests/**`（5 個檔）＋ 新報告 1 個**。`docs/**` 兩處差異**唔係作者做嘅**，而係 coordinator 記 task 帳（diff 內容只有 `TEST-FLAKE-2` 派工／決策行），屬「coordinator 兩帳檔」白名單。

### 8.2 禁區逐區 byte-level 對照（PRE vs POST）

```text
IDENTICAL  prototype          IDENTICAL  docker            IDENTICAL  crates/lt-api/src
IDENTICAL  README.md          IDENTICAL  scripts           IDENTICAL  crates/lt-core
IDENTICAL  ENGINEERING.md     IDENTICAL  crates/lt-foundation/src
IDENTICAL  docker-compose.yml IDENTICAL  crates/lt-inventory
IDENTICAL  docker-compose.runtime-role.yml  IDENTICAL  crates/lt-catalog
IDENTICAL  .env.example       IDENTICAL  crates/lt-accounting
IDENTICAL  guides             IDENTICAL  crates/lt-pos
IDENTICAL  pos-terminal       IDENTICAL  crates/lt-purchasing
IDENTICAL  infra              IDENTICAL  crates/lt-identity
IDENTICAL  .github            IDENTICAL  crates/lt-plugins
IDENTICAL  docker             IDENTICAL  crates/lt-enterprise
IDENTICAL  crates/lt-foundation/migrations   IDENTICAL  crates/lt-inventory/migrations
DIFFERS    docs  →  只有 docs/orca-run.md ＋ docs/trust-log.md（coordinator 帳檔）
```

### 8.3 24 個既有 migration 逐位元組相同

```text
$ (cd /tmp/flake2-pre  && find crates -path "*/migrations/*" -name "*.sql" | sort | xargs shasum -a 256) > /tmp/mig_pre.txt
$ (cd /tmp/flake2-post && find crates -path "*/migrations/*" -name "*.sql" | sort | xargs shasum -a 256) > /tmp/mig_post.txt
$ diff /tmp/mig_pre.txt /tmp/mig_post.txt && echo MIGRATIONS_PRE_POST_IDENTICAL
MIGRATIONS_PRE_POST_IDENTICAL
$ wc -l < /tmp/mig_pre.txt
24
$ shasum -a 256 /tmp/mig_pre.txt /tmp/mig_post.txt
8e247bec2ad251f52d745c24c1fbc0047b9da98a3b820d5816571bf70d6f77c7  /tmp/mig_pre.txt
8e247bec2ad251f52d745c24c1fbc0047b9da98a3b820d5816571bf70d6f77c7  /tmp/mig_post.txt
```

→ **我獨立重算嘅 24 個 migration manifest SHA-256，同作者報告公布嘅 `8e247bec…` 一模一樣**（PRE 樹同 POST 樹都係）。migration **逐位元組未改**。

### 8.4 fmt／clippy

```text
$ cargo fmt --all -- --check
fmt_exit=0

$ cargo clippy --workspace --all-targets -- -D warnings
clippy_ce_exit=0        （0 warning / 0 error）

$ cargo clippy -p lt-api --features ee --all-targets -- -D warnings
clippy_ee_exit=0
```

---

## 9. 新 findings

| # | 級別 | 位置 | 內容 | 建議 |
|---|---|---|---|---|
| **F-1** | **LOW** | `crates/lt-api/tests/m00_us_010.rs:518` | 唯一殘留嘅**形式上 unscoped** 斷言：`select coalesce(sum(case when acl.grantee = 0 then 1 else 0 end),0) from pg_proc p … where p.proname in ('append_journal','reverse_journal')` —— **冇 schema filter**，會數到**全叢集所有 schema** 嘅同名函式。實測叢集現存 666 個同名函式（`lt_test_*` schema 洩漏累積），但總值恆為 0（`docker/runtime-role-grants.sql` 冇任何 `to public` grant，函式預設 PUBLIC ACL 令 `proacl` 為 NULL → `coalesce` → 0 行），所以**現實唔會隨機紅**。 | 建議加 `and p.pronamespace = current_schema()::regnamespace`（同 `m00_us_010_review_fixes.rs:682` 一致）。**唔係今次改動造成、亦唔阻今次收貨**，可列做後續清理。 |
| **F-2** | **INFO** | 5 個測試檔嘅 print marker | `M05_ROLE_COUNT` / `M05_SHELL_ROLE_COUNT` 已改為 `M05_ROLE_CLEANUP` / `M05_SHELL_ROLE_CLEANUP`；舊 marker 只殘留喺 `reports/**` 嘅歷史證明檔。冇任何 CI script／guide／docs 靠 grep 呢啲 marker（已掃 `*.md`/`*.sh`/`*.yml`/`*.json`），所以**冇破壞任何自動化**。 | 知會性質；如日後有人靠 marker 人工查紀錄，記得改用新 marker。 |
| **F-3** | **INFO** | 測試 schema | 本 review 期間 DB 內有 **386 個殘留 `lt_test_*` schema**。呢個係**既有**技術債（項目 memory 已記錄「lt_test_* schema 跑完唔 drop，殘留唔好亂清」），**唔係今次改動造成**（角色數 36 → 36 冇變）；我**冇**擅自清理。 | 唔好亂清；如要處理，另開任務（本次唔擴範圍）。 |

**冇 HIGH。** 冇任何一項會令斷言變成永遠綠或令 flake 靜靜雞走甩。

---

## 10. 最終裁定

**TEST-FLAKE-2 建議收貨（PASS）。**

理由：

1. **病因證實**：我用自己造嘅外來角色干擾，令**真正嘅 pre-fix 原始檔**喺 `m00_us_010_review_fixes.rs:679` 真紅（`left: 37 / right: 36`），同作者簽名一致 → 病根確係「斷言數全叢集角色」。
2. **修復有效**：同一個干擾下，現行版本 3/3 綠、4 次全 workspace CE 233/0、2 次 EE 190/0 全部綠；干擾全程持續。
3. **冇放寬**：逐個改動核對，**0 個弱化／刪斷言**；6 處淨數斷言收緊成逐個自己角色精確 0，1 處純新增。
4. **仍然識咬人**：2 個 mutation（跳過 provisioning → `left: 0, right: 5`；唔 drop role → `left: 1, right: 0`）都真紅。
5. **零越界**：改動集只有 5 個 `tests/**` 檔 ＋ 1 報告；生產、migration（24 個 manifest SHA 同作者公布值一致）、docker／scripts、禁區全部零差異；無 `#[ignore]`／無 serial／無 `--test-threads=1`。
6. **fmt／clippy**：CE＋EE 三條全綠。

---

## 11. 未驗證項 / 誠實聲明

| 項 | 狀態 | 說明 |
|---|---|---|
| 「自然」隨機紅（唔加人工干擾就自己撞紅） | **未重現** | 本 review 4 次 CE ＋ 2 次 EE 自然跑全部綠；作者報告亦承認自然 baseline 冇紅。**我唔會聲稱自然重現成功**；病因係用**可重複、可控**的外來角色干擾證明嘅。 |
| `docs/**`（coordinator 兩帳檔以外） | **零差異，已 byte-level 驗** | 用 checkpoint tree 對照：除 `docs/orca-run.md`／`docs/trust-log.md`（coordinator 帳檔）外，`docs/**` 其餘部分 byte-identical。 |
| CI 環境真實並行度 | **未驗** | 本 review 只驗本地預設並行（cargo 預設 threads）。CI 若有更高並行度、或者多個 job 共用同一叢集，理論上仍可能撞到**未覆蓋**嘅 catalog 級斷言（見 F-1）。 |
| `m00_us_010_shell_provisioning` 喺 **CI** 會真跑 | **未驗** | 預設 CE／EE run 會 SKIPPED（需 `LT_PROVISION_PG_TARGET`／`LT_PROVISION_PSQL`）。我本地用真 wrapper 跑過兩條路徑（綠），但**冇改 CI** 去提供變數 —— 同作者一致，屬範圍外。 |
| `prototype/**`、`web-admin/**`、`pos-terminal/**` 前端測試 | **未跑** | 與本任務無關（本次零改動），任務亦無要求。 |
| git 歷史層面的「baseline」 | **已用 checkpoint 補足** | repo HEAD 只 tracking `README.md`，`git diff` 唔會顯示 untracked 源碼。我用 Orca checkpoint commits（object DB 內、唔 reachable）重建咗 **pre-fix 完整樹**，先至做到 byte-level 對照 —— 呢個係本 review 嘅證據基礎。 |

---

## 12. 附錄：作者改動完整 diff（PRE → POST，由 checkpoint tree 抽出）

<details>
<summary>點開</summary>

```diff
--- a/crates/lt-api/tests/role_guard.rs
+++ b/crates/lt-api/tests/role_guard.rs
@@ -2,6 +2,16 @@
 use sqlx::PgPool;

+/// 只驗證本測試的 UUID 角色已回收，避免受共享叢集其他角色影響。
+pub async fn assert_role_absent(pool: &PgPool, role: &str) {
+    let remaining: i64 = sqlx::query_scalar("select count(*) from pg_roles where rolname=$1")
+        .bind(role)
+        .fetch_one(pool)
+        .await
+        .unwrap();
+    assert_eq!(remaining, 0, "temporary role 未回收：{role}");
+}
+
 pub struct TestRoleGuard {

--- a/crates/lt-api/tests/m00_us_006_review_fixes.rs
+++ b/crates/lt-api/tests/m00_us_006_review_fixes.rs
@@ -153,5 +153,6 @@
         .execute(&admin)
         .await
         .unwrap();
+    role_guard::assert_role_absent(&admin, &role).await;
     cleanup.disarm();
 }

--- a/crates/lt-api/tests/m00_us_010_review_fixes.rs
+++ b/crates/lt-api/tests/m00_us_010_review_fixes.rs
@@ -471,13 +471,6 @@
-async fn role_count(pool: &sqlx::PgPool) -> i64 {
-    sqlx::query_scalar("select count(*) from pg_roles")
-        .fetch_one(pool)
-        .await
-        .unwrap()
-}
@@ -503,7 +496,6 @@
-    let roles_before = role_count(&admin).await;
@@ -617,11 +609,8 @@
-    assert_eq!(role_count(&admin).await, roles_before);
-    println!("M05_ROLE_COUNT before={roles_before} after={} temporary_role_dropped=true", role_count(&admin).await);
+    role_guard::assert_role_absent(&admin, &role).await;
+    println!("M05_ROLE_CLEANUP role={role} temporary_role_dropped=true");
@@ -631,7 +620,6 @@
-    let roles_before = role_count(&admin).await;
@@ -676,7 +664,7 @@
-    assert_eq!(role_count(&admin).await, roles_before);
+    role_guard::assert_role_absent(&admin, &role).await;
@@ -686,7 +674,6 @@
-    let roles_before = role_count(&admin).await;
@@ -708,7 +695,7 @@
-    assert_eq!(role_count(&admin).await, roles_before);
+    role_guard::assert_role_absent(&admin, &role).await;

--- a/crates/lt-api/tests/m00_us_010_provisioning.rs
+++ b/crates/lt-api/tests/m00_us_010_provisioning.rs
@@ -18,10 +18,6 @@
-    let roles_before: i64 = sqlx::query_scalar("select count(*) from pg_roles")
@@ -117,17 +113,8 @@
-    let roles_after: i64 = sqlx::query_scalar("select count(*) from pg_roles")
-    assert_eq!(roles_after, roles_before, "測試前後 cluster role 數目必須一致");
-    println!("M05_ROLE_COUNT before={roles_before} after={roles_after} temporary_role_dropped=true");
+    role_guard::assert_role_absent(&admin, &role).await;
+    println!("M05_ROLE_CLEANUP role={role} temporary_role_dropped=true");
@@ -139,10 +126,6 @@
-    let roles_before: i64 = sqlx::query_scalar("select count(*) from pg_roles")
@@ -159,16 +142,6 @@
-    let remaining: i64 = sqlx::query_scalar("select count(*) from pg_roles where rolname=$1")
-    assert_eq!(remaining, 0, "panic 後角色仍殘留：{role}");
-    let roles_after: i64 = sqlx::query_scalar("select count(*) from pg_roles")
-    assert_eq!(roles_after, roles_before);
+    role_guard::assert_role_absent(&admin, &role).await;

--- a/crates/lt-api/tests/m00_us_010_shell_provisioning.rs
+++ b/crates/lt-api/tests/m00_us_010_shell_provisioning.rs
@@ -39,10 +39,6 @@
-    let roles_before: i64 = sqlx::query_scalar("select count(*) from pg_roles")
@@ -153,12 +149,10 @@
+        role_guard::assert_role_absent(&admin, &role).await;
+        println!("M05_SHELL_ROLE_CLEANUP existing_nologin={existing_nologin} role={role} temporary_role_dropped=true");
         role_guard.disarm();
     }
-    let roles_after: i64 = sqlx::query_scalar("select count(*) from pg_roles")
-    assert_eq!(roles_after, roles_before);
-    println!("M05_SHELL_ROLE_COUNT before={roles_before} after={roles_after}");
```

</details>

**（本 review 只寫咗 `reports/FIX-flake2-roles-review.md` 呢一個檔；輔助檔全部放喺 `/tmp`：干擾腳本、穩定性 log、checkpoint tree 抽檔、mutation 備份。冇 `git add`／`commit`／`push`／`stash`，冇刪任何 repo 檔。）**
