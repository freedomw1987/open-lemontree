# TD-TEST1（測試殘留清理）— 獨立驗證 review

> **Reviewer**：獨立 reviewer（未參與實作）
> **受審物**：
> - `e2e/cleanup-test-residue.mjs`（新，md5 `95aa918e4a9bf03e231c4521f2bbfacb`）
> - `e2e/cleanup-test-residue.test.mjs`（新，md5 `4d470146b00d3543c2004edfadfb0ef6`）
> - `crates/lt-api/tests/m00_us_010.rs`、`crates/lt-api/tests/m00_us_008_hardening.rs`（teardown 修正）
> - `reports/TEST-residue.md`（作者報告，299 行）
> - `TD-TEST1-coordinator-evidence.txt`（E1–E8）、`refusal-check.mjs`
> - `docs/orca-run.md`、`docs/trust-log.md`（背景帳）
>
> **工作區**：`/Users/apple/orca/workspaces/open-lemontree/review-test-residue`（worktree `review-test-residue`）
> **基線 commit**：`eba2bac`（2026-12-30 07:41）／交付 `5b0e54c`（08:08）
> **裁定**：**建議收貨（PASS）** — 9 項逐項核對 **7 PASS ／ 2 條件 PASS**；findings **0 HIGH ／ 2 MED ／ 5 LOW ／ 4 INFO**。見 §6。

---

## 0. 執行環境、方法與禁令遵守

| 項目 | 值 |
| --- | --- |
| PostgreSQL | 既有容器 `open-lemontree-postgres-1`（16.16） |
| DB 存取 | **只用** `docker exec open-lemontree-postgres-1 psql -U lemon -d lemon -c "…"`；**全程冇用過 `TEST_DATABASE_URL`**（含明文密碼） |
| Node | v22.23.1（`node --test`） |
| Rust | `cargo test --no-run`（編譯驗證）；**冇跑過任何連 DB 嘅 cargo test**（需要 `TEST_DATABASE_URL`，禁令內） |
| **冇執行** | `--apply`（一次都冇）、根 `docker compose`、`git add/commit/push/stash`、刪任何檔、改 `.env`、`mv`/`rm`/`ls` `pos-terminal/node_modules`、kill 任何非本次 run 嘅 process |
| **冇改** | 任何產品碼／測試碼（mutation 只為驗證，全部已還原，見 §5） |
| 判讀原則 | 「工具宣稱會拒絕」→ 我自己重做守衛判斷（36 個對抗案例 × apply=false/true）＋ 12 個 mutation；唔靠作者報告自證 |

> **審查者身份聲明**：本次 review 由**未參與 TD-TEST1 實作**嘅 reviewer 執行；`e2e/cleanup-test-residue.mjs` 同 `e2e/cleanup-test-residue.test.mjs` 嘅 **md5 同 main workspace 副本完全一致**（`95aa918e…`／`4d470146…`），即受審物同交付物係同一份位元組。

---

## 1. 逐項判定總表

| # | 審查項 | 判定 | 一句話理由 |
| --- | --- | --- | --- |
| 1 | §2.1 冇削弱任何斷言 | **PASS** | 兩個 Rust 檔 diff 純加法；全部 `assert`/`expect` 行同基線逐行相同，只多咗 1 條 `assert_role_absent` |
| 2 | §2.2 硬保護係真嘅 | **PASS** | 我自己 36 案例 × 2 模式 = 72 次判斷：51 拒絕／13 允許，**每個允許都係正當白名單測試資源** |
| 3 | §2.3 單元測試係真嘅 | **條件 PASS** | 基線 7/0 綠；12 個 mutation → **8 紅 4 綠**（4 個綠嘅係守衛未被獨立釘住，見 F-01／F-02） |
| 4 | §2.4 DB 端聲稱 | **PASS** | 殘留 0／`lt_app`＋6 definer 健在／`lt_*` role 剛好 7 個／`public` 190·133·116·1 全部實測吻合 |
| 5 | §2.5 清理次序 | **PASS** | schema(cascade) → role；每條 SQL 都 `quoteIdentifier`；`activeRoles` 只喺 `--apply` 先擋 |
| 6 | §2.6 coordinator 證據可信度 | **條件 PASS** | E1–E5／E7／E8 全部對得上；E6 有 1 個未解釋嘅 `ALLOWED_COUNT=1`（見 F-04） |
| 7 | §2.7 禁區 | **PASS**（附帶項見 F-07） | `crates/*/src`、migration、`docker/`、`scripts/`、`prototype/`、`.github/`、`web-admin/`、`pos-terminal/src`、`infra/`、`guides/` **全部零差異** |
| 8 | §2.8 作者報告誠實度 | **條件 PASS** | 主要數字全部對得上；`243,503` 唔可重現（F-06）、`BYTE_IDENTICAL` 字串唔係工具輸出（F-03） |
| 9 | §2.9 殘留政策風險 | **PASS**（3 項 INFO） | 搵唔到任何會刪非測試資源嘅路徑；覆蓋邊界見 F-08／F-09／F-10 |

---

## 2. 逐項證據

### 2.1 冇削弱任何斷言 — **PASS**

`git diff eba2bac -- crates/lt-api/tests/m00_us_010.rs crates/lt-api/tests/m00_us_008_hardening.rs` 全量 unified diff 我逐行睇過：

| 檔案 | 改動 | 性質 |
| --- | --- | --- |
| `m00_us_010.rs` | `+mod role_guard;`；admin pool + `probe_role` + `TestRoleGuard::new` **提早**到 `fixture(&db).await` 之前；尾端 `+assert_role_absent` `+admin.close()` `+role_guard.disarm()` | 純加法／純移動 |
| `m00_us_008_hardening.rs` | 同上模式（role 名 `lt_m08_<16hex>`） | 純加法／純移動 |

**機械核對**：抽出兩檔全部含 `assert`／`expect` 嘅行同基線逐行 diff → **每個檔案只有 1 條新增**（`role_guard::assert_role_absent(&admin, &probe_role).await;`），其餘**逐位元組相同**。冇任何一條原有斷言被刪、被改、被 `#[ignore]`、被 `if false` 包住，或者被改成更弱嘅比較。

值得記一功嘅**次序正確性**：M08 檔案尾端註釋「Schema 已刪除，所有本測試自建 role 的 ACL 也已消失；現在才可安全清理」——`drop role` 確實排喺 `db.teardown()` 之後，唔會撞 ACL 依賴（見 §2.4 對 `pg_shdepend` 嘅實查）。

### 2.2 硬保護係真嘅 — **PASS**

我**自己**寫咗 36 個對抗案例（`adv-refusal-review.mjs`，純函數層、import worktree 副本），每個案例行 `apply=false` 同 `apply=true` 兩次 → 72 次判斷：**51 REFUSED ／ 13 ALLOWED**。

**應拒絕而真係拒絕**：

| 案例 | 結果 |
| --- | --- |
| `lt_app` 精確／`LT_APP`／`lt_app `（尾空白）／` lt_app`（首空白） | 全部 REFUSED |
| 6 個 `*_definer` 逐個 | 全部 REFUSED |
| `public`／`PUBLIC` | REFUSED |
| 真實非 public schema：`core`、`information_schema`、`lt_runtime_ops` | REFUSED |
| 非 lemon DB：`otherdb`／`LEMON`／`lemon2` | REFUSED |
| dependency 指向受保護 role | REFUSED |
| dependency 喺另一個 DB（dbid≠當前） | REFUSED |
| dependency 指向 `public` schema object | REFUSED |
| dependency schema 為 NULL | REFUSED |
| `parseArgs`：`["--yes"]`／`["--force"]`／`["--apply","--force"]`／`["--apply","x"]`／`["--APPLY"]`／`["--apply="]` | 全部 REJECTED |
| `assertLemonDatabase`：`/postgres`／`/`／`/LEMON`／`/lemon%2Fevil`／`/le%2Fmon`／缺 username／非 URL／空字串 | 全部 REJECTED |
| `quoteIdentifier('a"b')` | → `"a""b"`（內嵌引號有正確 doubled） |

**被允許嘅 13 個，逐個核對過，全部係正當測試資源**（唔係漏洞）：

| 被允許案例 | 點解應該允許 |
| --- | --- |
| `lt_test_x`、`lt_test_app_x`、`lt_shell_probe_x`、`lt_accounting_probe_x` | 係白名單測試 schema／role，工具就係要清佢哋 |
| `lt_m08_production` | `lt_m08_` 係白名單前綴；repo 入面 `lt_m08_` 只由測試用 |
| `active connection` 喺 `apply=false` | **by design**：dry-run 要能夠「報告」有 active role，只有 `--apply` 先應該拒絕。單元測試 5 明確 `assert.doesNotThrow(..., { apply: false })` |

> 註：`apply=false` 放行 active role 係**刻意**設計，唔係「守衛漏咗」。但 E6 證據冇解釋呢一點（F-04）。

### 2.3 單元測試係真嘅 — **條件 PASS**

**基線**：`node --test e2e/cleanup-test-residue.test.mjs` → `# tests 7 / # pass 7 / # fail 0`（Node v22.23.1）。

**Mutation（12 個，我自己做嘅 kill-mutant，每個都備份→改→跑→還原）**：

| ID | Mutation | 結果 |
| --- | --- | --- |
| M3 | `parseArgs` 接受任意參數 | 🔴 RED（被捉） |
| M4 | `assertLemonDatabase` 唔再核對 DB 名 | 🔴 RED |
| M5 | 清理次序倒轉（先 role 後 schema） | 🔴 RED |
| M6 | `quoteIdentifier` 唔再 escape 內嵌 `"` | 🔴 RED |
| M7 | `--apply` 下移除 active-connection 守衛 | 🔴 RED |
| M9 | schema 白名單放寬到 `lt_` | 🔴 RED |
| M11 | 移除 dependency dbid 守衛 | 🔴 RED |
| M12 | 移除 dependency schema 守衛 | 🔴 RED |
| **M1** | 移除 `PROTECTED_ROLES` 角色清單檢查 | 🟢 **GREEN（漏網）** |
| **M2** | 移除 `PROTECTED_ROLES` dependency 檢查 | 🟢 **GREEN（漏網）** |
| **M8** | 移除 `public` schema 保護 | 🟢 **GREEN（漏網）** |
| **M10** | 角色白名單放寬到 `lt_` | 🟢 **GREEN（漏網）** |

**驗證要求已達成**：任務要求 ≥2 個 mutation 真係行紅 —— 實際 **8 個行紅**，遠超要求。

**4 個綠嘅根因（重要，唔係工具有洞）**：
測試 3 嘅斷言正則係 `new RegExp("protected|whitelist", "i")` —— **鬆正則**。只要「其中一個」守衛 throw，個 test 就過。所以：

- M1 單獨移除 `PROTECTED_ROLES` 檢查 → `lt_app` 仍然被 `isWhitelistedRole()` 白名單擋（`lt_app` 唔匹配任何 10 個測試前綴）→ throw 嘅訊息含 "whitelist" → 正則仍然匹配 → 綠。
- M10 單獨把白名單放寬到 `lt_` → `lt_app` 仍然被 `PROTECTED_ROLES` 擋 → throw 訊息含 "protected" → 綠。
- M8 單獨移除 `public` 檢查 → `public` 仍然被 `startsWith("lt_test_")` 擋 → 綠。
- M2 移除 dependency 嘅受保護 role 檢查 → **根本冇測試案例覆蓋**（測試 4 只測咗 dbid 錯同 public schema 兩個 case）→ 綠。

**決定性證據（M1+M10 合併）**：
```
=== SUITE under M1+M10 ===
# tests 7 / # pass 6 / # fail 1
  FAILING: TD-TEST1 hard assertions reject protected and unknown names

PLAN emitted by M1+M10 mutant for roles=[lt_app]:
  schema lt_test_x :: drop schema if exists "lt_test_x" cascade
  role lt_app     :: drop role if exists "lt_app"      ← 會 DROP 受保護 role
```

即：**每一條守衛各自都未被獨立釘住**；測試只捉到「同時打爛兩條」嘅組合。而 **M10 係一個非常自然嘅未來重構**（有人想順手清埋 `lt_e2e_*` role，就會把角色 LIKE 條件由 10 個前綴改成 `lt\_%`）—— 嗰個情況下 `PROTECTED_ROLES` 就會變成唯一防線，而套件係綠嘅。

**現時工具本身無漏洞**：M1 單獨缺失 → 白名單擋；M10 單獨缺失 → `PROTECTED_ROLES` 擋。M2／M8 對現實 runtime 係**完全無效碼**（見 F-02）。

### 2.4 DB 端聲稱 — **PASS**

全部經 `docker exec … psql` 實查（**冇印任何明文密碼**，只用屬性同 `md5()` fingerprint）：

| 聲稱 | 實測 | 判定 |
| --- | --- | --- |
| 殘留 = 0 | `lt_test_schemas=0`、`all_lt_schemas=0`、`lt_m08_roles=0`、`lt_test_app_*=0`、`lt_e2e_roles=0` | ✅ |
| `lt_*` role 總數 = 7 | `all_lt_roles=7`（就係 `lt_app` ＋ 6 definer，一個唔多） | ✅ |
| `lt_app` 健在 | `rolsuper=f`、`rolcanlogin=t`、`rolvaliduntil=<null>`、password fingerprint `92ea95ef7e24463603c889b46f45cdc8` | ✅ |
| 6 個 definer 健在 | 每個 `rolsuper=f`、`rolcanlogin=f`、fingerprint `7df1074bd6f415369eb335bff3ad1781` | ✅ |
| `public` 物件數 | `pg_class=190`、`pg_proc=133`、`pg_type=116`、schema=1 → **190／133／116／1**，同作者報告表（第 155 行）完全一致 | ✅ |
| `public` object fingerprint | `43e64e4eefd3c3f925db44f3d750b3f3`，同作者報告第 156 行一致 | ✅ |
| 非 lemon DB | 只有 `postgres`（`allowconn=t`）＋ template；工具對 `postgres` 會拒絕 | ✅ |

> `7df1074b…` 其實就係 `md5('<null>')` —— 即 6 個 definer **根本冇密碼**（`rolpassword IS NULL`）。報告叫佢「密碼 fingerprint」技術上啱（set 咗密碼就會變），但讀者可能誤以為佢哋有同一個密碼。見 F-11。

**受保護物件快照 byte-identical（我獨立重做）**：
用工具源碼入面**完全相同**嘅 `PROTECTED_SNAPSHOT_SQL` 現場重跑一次，同作者留低嘅最終快照逐行比：

```
diff <(head -9 /tmp/test-residue-protected-final.txt) <(head -9 /tmp/my-live-snapshot.txt)
→ BYTE-IDENTICAL
diff /tmp/test-residue-protected-before.txt /tmp/test-residue-protected-after-apply.txt
→ BYTE-IDENTICAL          ← 作者工具自己嘅 apply 前後相等斷言
```

**M08 審計核心聲稱（"0 owned objects，819 條 ACL 依賴"）—— 現況可驗證部分**：
`lt_app` 現時 `pg_shdepend` 只有 `deptype='a'`（ACL）90 條，**`deptype='o'`（ownership）0 條** → 「0 owned objects」對 `lt_app` **現時成立**（報告第 18 行亦係咁寫）。
11 個 `lt_m08_*` role 已被清走，819 條 ACL 依賴**已無從即時重驗**；但作者報告嘅 per-role 表 77×8 ＋ 62×2 ＋ 79 = **819 算術自洽**，而且同保留嘅 dry-run log 第 115／128 行 `role_dependencies=819` 完全一致。

### 2.5 清理次序 — **PASS**

| 檢查點 | 結果 |
| --- | --- |
| schema 先、role 後 | `buildCleanupPlan`（源碼 83–93 行）先 spread `schemas`（`drop schema if exists "…" cascade`）再 spread `roles`（`drop role if exists "…"`）—— 正確，因為 role 嘅 ACL 依賴住 schema 內物件 |
| 每條 SQL 用 `quoteIdentifier` | 兩種 SQL 都經 `quoteIdentifier(name)`（86／91 行） |
| `activeRoles` 檢查喺 `--apply` 前 | `assertSafeInventory(current, { apply })`（81 行）→ 76 行 `if (apply) { assert.deepEqual(current.activeRoles, [], …) }` |
| `main()` 有傳 `apply` 落去 | 175 行 `buildCleanupPlan(before, { apply })` |
| `parseArgs` 冇 arg = dry-run | 31 行 `return { apply: false }`；只有單獨 `--apply` 先 `apply:true` |
| 預設唔改嘢 | 178 行 `if (apply) psql(...)`；dry-run 分支只 `console.log`（193–194 行） |

> **設計上值得記一功**：清理係 **fail-closed**。如果 `assertSafeInventory` 任何一條唔過，`buildCleanupPlan` 直接 throw，**一條 SQL 都唔會執行**（plan 根本未生成）。
> **一個取捨（INFO，非缺陷）**：每個 action 都係**獨立一次 `docker exec psql`**（178 行），唔係一個 transaction。中途失敗會留下「清咗一半」嘅狀態；但 `apply` 後段會重新讀 inventory 並斷言剩餘 0，加上有 protected 快照前後相等斷言（186 行），所以**唔會靜靜地**留低保護物件被改。

### 2.6 coordinator 證據 — **條件 PASS**

| 證據 | 我嘅核對 | 判定 |
| --- | --- | --- |
| **E1** 殘留計數 | `lt_test_schemas=0`、`lt_m08_roles=0`、`all_lt_roles=7`、`idle_in_tx=0` — 同我 §2.4 實查一致 | ✅ |
| **E2** role fingerprint | 7 行屬性 + fingerprint，同我實查逐行一致 | ✅ |
| **E3** `public_counts\|190\|133\|1` | 係工具 4 欄輸出嘅子集（class/proc/namespace）；我實查 4 欄 = `190\|133\|116\|1`，工具 §2.4 表亦寫 4 欄 —— 兩者一致，E3 只係揀咗 3 欄 | ✅（可理解但格式唔同，建議統一） |
| **E4** dry-run 輸出 | 同保留嘅 dry-run log 一致（`BEFORE … 0/0/0/0`、`PROJECTED_AFTER … actions=0`、`DRY_RUN_ONLY`） | ✅ |
| **E5** `# tests 7 / # pass 7 / # fail 0` | 我重跑：7 / 7 / 0 | ✅ |
| **E6** 拒絕矩陣 | 9 案例內容同我嘅 36 案例結論一致（唯一 `ALLOWED` 就係 apply=false 嘅 active-connection，by design）—— 但 **`ALLOWED_COUNT=1 (expected 0)` 冇解釋**，讀落似個漏網 | ⚠️ F-04 |
| **E7** CE 259/0、EE 247/0、fmt OK | 同 `docs/orca-run.md`／`docs/trust-log.md` 記錄一致；我自己冇重跑（需要 `TEST_DATABASE_URL`，禁令內） | ⚠️ 只可信作者／coordinator 帳 |
| **E8** 基線 `eba2bac` 07:41 | 我用 `git show eba2bac:…` 攞到基線兩檔，內容同 §2.1 對得上 —— `eba2bac` 確實係 pre-sync 基線 | ✅ |

### 2.7 禁區 — **PASS**（附帶項見 F-07）

`git diff --stat eba2bac -- .` 全量逐項核對：

| 禁區 | 差異 |
| --- | --- |
| `crates/*/src/**` | **0** |
| 任何既有 migration | **0** |
| `docker/**` | **0** |
| `scripts/**` | **0** |
| `prototype/**` | **0** |
| `.github/**` | **0** |
| `web-admin/**` | **0** |
| `pos-terminal/src` | **0** |
| `infra/**` | **0** |
| `guides/**` | **0** |
| 根 `README.md`／`ENGINEERING.md`／根 compose／`.env.example` | **0** |
| `docs/**` | ⚠️ **1 個非 TD-TEST1 改動**：`docs/backlog.md`（105 行重寫）→ F-07 |
| 其他非 TD-TEST1 | `.gitignore`（+`__pycache__/`、+`*.pyc`）、刪 3 個 `.pyc`、`plugins/examples/jewelry-gia/e2e.sh`（密碼 → 字面 `<redacted>`）、4 處報告憑證遮蔽 → F-07 |

`crates/**` 實際改動**只有**兩個測試檔（`m00_us_010.rs`、`m00_us_008_hardening.rs`），同交付清單一致。

**正面**：被遮蔽嘅係**真實明文密碼** → 交付樹由「tracked 檔有明文密碼」變成「冇」，**係淨安全 improvement**。我驗過遮蔽**唔會**整爛本機 e2e：`pg_hba` 對 local／127.0.0.1 係 `trust`，密碼根本唔參與（實測 `auth_ok`），所以 `e2e.sh` 嘅 default DSN 仍然通。

### 2.8 作者報告誠實度 — **條件 PASS**

**逐條核實（我用保留嘅 log／現時 DB／源碼三方對）**：

| 報告聲稱 | 位置 | 核實 |
| --- | --- | --- |
| `lt_test_*` schema 482 個 | 第 14 行 | ✅ dry-run log `lt_test_schemas=482` |
| `lt_m08_*` role 11 個 | 第 15 行 | ✅ dry-run log `test_roles=11` |
| **819 ACL dependencies** | 第 15／34 行 | ✅ dry-run log `role_dependencies=819`；per-role 77×8+62×2+79 = 819 自洽 |
| **M08 owned objects = 0**（`deptype='o'`=0，`'a'`=819） | 第 34 行 | ✅ `lt_app` 現況亦係 `'o'`=0／`'a'`=90；「owned≠ACL 依賴」呢個修正**係真嘅** |
| `public` 190／133／116／1 | 第 155 行 | ✅ 我實查完全一致 |
| `public` fingerprint `43e64e4e…` | 第 156 行 | ✅ 我重現，完全一致 |
| `lt_app` 0 owned object | 第 18 行 | ✅ 現況實查 `'o'`=0 |
| **28 檔／205 TestDb call site** | §3.3 | ✅ 我 `grep -rn "TestDb::new" --include='*.rs' crates/` → **28 檔、205 處**，數字準 |
| dry-run／apply 輸出 | §2.3 | ✅ apply log **493 條 `APPLY` 行、0 error**，尾行 `PROTECTED_UNCHANGED …` ＋ `CLEANUP_APPLY_PASS dropped_schemas=482 dropped_roles=11`（482+11=493 ✅） |
| before/after 快照 byte-identical | §2.4 | ✅ 我 `diff` 過兩份 `/tmp` 快照 → byte-identical |
| 7 unit tests 全綠 | §4 | ✅ 我重跑 7/7/0 |
| CE 259/0、EE 247/0、clippy 0、fmt OK | §4 | ⚠️ 只可信作者帳（我無法喺禁令內重跑 DB 測試） |
| `243,503` distinct catalog objects | 第 14／26 行 | ⚠️ **搵唔到對應 log**，而且 schema 已清走、現時不可重算 → F-06 |
| `PROTECTED_SNAPSHOT_BYTE_IDENTICAL=true`／`PROTECTED_FINAL_BYTE_IDENTICAL=true` | 第 159–160 行 | ⚠️ 呢兩個字串**唔存在於工具源碼任何地方**（`grep BYTE_IDENTICAL e2e/cleanup-test-residue.mjs` → NOT FOUND），亦唔存在於任何 log → F-03 |

**整體誠實度評價（高）**：作者**主動修正咗自己派工摘要嘅錯誤**（原摘要講「每個 role 擁有 77–79 object」，作者查 `pg_shdepend` 後改成「0 owned、819 ACL 依賴」），並喺 §3.3 **如實交代未做嘅範圍**（28 檔／205 call site 嘅一般 panic schema 防護冇做）。呢兩點都係正面嘅誠實訊號，唔係粉飾。

### 2.9 殘留政策風險（會唔會刪錯非測試資源）— **PASS**

**我逐個 source 追查過所有 cluster role／schema 製造者**：

| 製造者 | 造咩 | 係咪測試資源 |
| --- | --- | --- |
| `docker/initdb/01-runtime-role.sh`、`docker/runtime-role-grants.sql` | `lt_app` ＋ 6 definer | **真實 role** —— 工具白名單完全唔包含，query 都揀唔到 |
| `crates/lt-api/tests/{d2_least_privilege, m00_us_006_review_fixes, m00_us_010, m00_us_010_provisioning, m00_us_010_review_fixes, m00_us_010_shell_provisioning}.rs` | `lt_test_app_*`／`lt_m08_*`／`lt_runtime_probe_*`／`lt_runtime_op1_*`／`lt_m06_least_*`／`lt_panic_guard_*`／`lt_accounting_probe_*`／`lt_provision_probe_*`／`lt_acl_probe_*` | 全部落喺白名單 ✅ |
| `crates/lt-api/tests/{audit_hardening, audit_rollout, m00_us_002, techdebt_authz}.rs` | 叫「create role」但其實係 **HTTP API 建嘅應用層 RBAC row**（`POST /api/v1/identity/roles`），**唔係 cluster role** | 唔受影響 ✅ |
| `e2e/runtime-role.mjs` | `lt_e2e_app`（+ `public` 權限） | 白名單外 → 工具**睇唔見**（F-09） |
| `e2e/backup-restore.mjs` | `lt_e2e_br_app`（`E2E_RUNTIME_ROLE` 可改） | 白名單外（F-09） |
| `plugins/examples/jewelry-gia/e2e.sh` | `lt_e2e_gia_<ts>_<pid>` schema | 白名單外，但會令工具 **fail-closed**（F-08） |

**關鍵安全分析（三層）**：
1. **query 層（決定邊啲可以入 inventory）**：schema = `nspname like 'lt\_%'`；role = 10 個測試前綴 OR。所以 `public`／`lt_app`／definer **根本唔可能**入 inventory。
2. **assertion 層**：`assertSafeInventory` 再逐個核對（DB 名、schema 白名單、role 白名單、dependency dbid、dependency schema、active role）。
3. **執行層**：plan 全部 SQL 經 `quoteIdentifier`；`--apply` 先做；apply 完再對 protected 快照做相等斷言。

**搵唔到任何會刪非測試資源嘅路徑。** 唯一「誤傷」方向其實係相反：fail-closed 導致工具**唔清**（F-08），而唔係清錯。

**額外驗證（rollback 探測）**：我用 `BEGIN … ROLLBACK` 實測過——即使存在未撤銷嘅 `GRANT <role> TO lemon` 成員關係，PG 16.16 嘅 `DROP ROLE` **仍然成功**。即係 `role_guard.rs` 嘅 panic 路徑（唔 revoke 成員關係）喺呢個叢集唔會因此洩漏 role；但跨叢集就唔保證（F-10）。

---

## 3. Findings

### F-01 ｜ **MED** ｜ 4 條守衛冇被單元測試**獨立**釘住

**事實**：M1／M2／M8／M10 四個 mutation 單獨施加時，套件**全綠**；只有 M1+M10 同時施加先行紅（6 pass / 1 fail）。

**實測重現**：
```
node mutation-harness.mjs
→ M1  GREEN（漏網）／ M2  GREEN（漏網）／ M8  GREEN（漏網）／ M10 GREEN（漏網）
node /tmp/combo-m1-m10.mjs
→ # fail 1；但 mutant 會產生： drop role if exists "lt_app"
```

**根因**：測試 3 用鬆正則 `new RegExp("protected|whitelist","i")` —— 只要**其中一條**守衛 throw 就過；測試 4 根本冇「dependency 指向受保護 role」嘅案例。

**影響（現況 vs 未來）**：
- **現況**：工具無漏洞（M1 缺失 → 白名單擋；M10 缺失 → `PROTECTED_ROLES` 擋）。**唔構成當前安全問題。**
- **未來**：M10 係極自然嘅重構（想清埋 `lt_e2e_*` 就會把角色 LIKE 由 10 前綴改成 `lt\_%`）。到時 `PROTECTED_ROLES` 會變成唯一防線，而套件**唔會**響。

**建議**：
1. 將測試 3 拆成 per-guard 斷言，**釘錯誤訊息**而唔係模糊正則，例如 `assert.throws(() => …, /hard assertion: protected role must not be touched: lt_app/)`。
2. 喺**已交付**嘅測試檔加入「dependency 指向受保護 role」案例（目前只存在於 `refusal-check.mjs`，而嗰個檔案唔係測試）。
3. 加一條**全 plan 掃描**斷言：任何 `buildCleanupPlan` 輸出嘅 SQL 都唔可以包含 `PROTECTED_ROLES` 任何一個名（直接封死「萬一走神生成 `drop role … lt_app`」）。

### F-02 ｜ **MED** ｜ 決定「咩可以入 inventory」嘅 SQL 篩選零測試覆蓋

**事實**：`readInventory` 係 module-private、**冇 export**，所以單元測試完全觸碰唔到；而 `PROTECTED_ROLES` 守衛喺 runtime 係**無效碼**（role query 只揀 10 個測試前綴，`lt_app`／definer 永遠入唔到 inventory；schema query 揀 `lt\_%`，`public` 永遠入唔到）。換句話講，**真正生效嘅係 query，而 query 完全冇測試**。

**實測重現**：改 `readInventory` 嘅 role LIKE 條件做一個 mutation（由 10 前綴改成 `lt\_%`），單元測試**一樣全綠**（因為測試根本唔行 `readInventory`）。

**影響**：F-01 嘅風險喺呢度被放大 —— 守衛本身冇被釘住，而真正守住嘅 query 亦冇被釘住，兩層之間冇任何一道被自動化驗證。

**建議**：將角色／schema 嘅 LIKE pattern 抽成 pure function export（例如 `roleLikePattern()`／`schemaLikePattern()`），加 4 條極平嘅單元測試：
`pattern 匹配 lt_test_x = true`、`匹配 lt_app = false`、`匹配 lt_pos_definer = false`、`schema pattern 匹配 public = false`。零 DB 成本，但直接封死「query 改錯 → 保護失效」。

### F-03 ｜ **LOW** ｜ `PROTECTED_SNAPSHOT_BYTE_IDENTICAL`／`PROTECTED_FINAL_BYTE_IDENTICAL` 唔係任何工具輸出

**事實**：報告 §2.4（第 158–162 行）用 ```text``` block 呈現呢兩行，但
`grep BYTE_IDENTICAL e2e/cleanup-test-residue.mjs` → **NOT FOUND**；`/tmp/test-residue-protected-*.txt` 入面亦冇呢兩行（final 檔只多咗一行 `FINAL_COUNTS|0|0|0`）。工具實際做嘅係 `assert.equal(protectedAfter, protectedBefore)`（源碼 186 行），輸出係 `PROTECTED_UNCHANGED lt_app=true six_definers=true public=true`（190 行）。

**實測重現**：
```
grep -n "BYTE_IDENTICAL" e2e/cleanup-test-residue.mjs   → 0 hits
grep -c BYTE_IDENTICAL /tmp/test-residue-protected-*.txt → 0 hits
```

**影響**：**聲稱本身係真嘅** —— 我 `diff` 過 before vs after-apply 兩份快照 → byte-identical；並且現場重跑工具同款 SQL 嘅結果同作者最終快照逐行相同。所以唔係造假，係**「手動比較後自己寫落去嘅判斷句」被擺成 raw output**。

**建議**：改標題為「reviewer 可重現嘅比較結論」並附比較指令；或者保留 code block 但標明「由 `cmp` 手動核對後填入」。

### F-04 ｜ **LOW** ｜ coordinator E6 嘅 `ALLOWED_COUNT=1 (expected 0)` 冇解釋

**事實**：`TD-TEST1-coordinator-evidence.txt:68` 寫住 `ALLOWED_COUNT=1 (expected 0)`，而第 60 行就係嗰個 `!!!ALLOWED!!! active connection to test role (apply) (apply=false)`。

**影響**：讀者見到「expected 0」但得 1，會合理懷疑有守衛漏網。實際上**唔係** —— dry-run 本來就應該放行（要 report 有 active role），unit test 5 明確 `assert.doesNotThrow(..., { apply: false })`。**係證據表述有誤，唔係工具缺陷。**

**建議**：coordinator 喺 E6 加一行註：`# 唯一 allowed = dry-run 唔應該拒絕；--apply 下同一案例已 REFUSED（見下一行），by design`。

### F-05 ｜ **LOW** ｜ `refusal-check.mjs` 嘅可重現性

**事實**：第 1 行用**絕對路徑** import main workspace：
```js
import { … } from "/Users/apple/Sites/localhost/open-lemontree/e2e/cleanup-test-residue.mjs";
```
即 E6 係對**另一份路徑**嘅檔案跑出嚟，唔係 worktree 內受審嗰份（兩份 md5 一致，所以我嘅結論仍然成立，但**證據本身唔自足**）。另外：檔案喺 repo 根目錄、**唔係** `node --test` 檔、冇任何 `assert`（淨係 print + 計數）、**冇被任何 CI／文件引用**（`grep -rn "refusal-check"` → 0 hits）。

**建議**：改成相對 import `./e2e/cleanup-test-residue.mjs`；或者索性將佢合併入 `e2e/cleanup-test-residue.test.mjs`（變成真正會 fail 嘅測試，順手解決 F-01 嘅「dependency 受保護 role」冇案例問題）。

### F-06 ｜ **LOW** ｜ `243,503` 個 distinct catalog objects 不可重現

**事實**：報告第 14 行同第 26 行（table 21,609 ＋ index 47,396 ＋ constraint 101,419 ＋ function 27,461 ＋ type 43,628 ＋ composite 205 ＋ sequence 1,785 = 243,503）。搵唔到任何保留嘅 log 印過呢個數，而且 schema 已清走，**現時無法重算**。其餘數字（482／11／819／493）全部喺 log 內有對應行。

**建議**：標註為「審計當時一次性統計，未保留原始 query log」；或者喺報告附上計數 SQL 令後人可重算。

### F-07 ｜ **LOW** ｜ 作者報告 §5 嘅「零差異」喺**交付樹層面**唔成立

**事實**：`reports/TEST-residue.md:294` 寫「`docs/**`（包括 coordinator 兩帳檔）…：`零差異`」。實際上交付 commit `5b0e54c` 相對基線 `eba2bac` 喺 `docs/**` 有 **`docs/backlog.md` 105 行重寫**（coordinator 08:07 按 David 指示做嘅），另外仲帶咗 `.gitignore`、3 個 `.pyc` 刪除、`plugins/examples/jewelry-gia/e2e.sh` 嘅密碼遮蔽、4 處報告憑證遮蔽。

**影響**：對**作者本人**嘅改動嚟講「零差異」係真嘅（佢冇改過）；但讀者若當成「交付樹 vs 基線」嘅總結就會誤導。附帶嘅憑證遮蔽係**淨改善**（移除 tracked 檔嘅真實明文密碼），我亦驗過唔會整爛本機 e2e（`pg_hba` local/127.0.0.1 係 `trust`，實測 `auth_ok`）。

**建議**：報告加一行界定「以上為**本次工作**嘅改動範圍；`5b0e54c` 同場另有 coordinator 嘅 backlog／憑證遮蔽改動」。

### F-08 ｜ **INFO** ｜ `lt_e2e_gia_*` schema 會令工具 **fail-closed 全部中止**

**事實**：schema query 揀 `nspname like 'lt\_%'`（**所有** `lt_` schema），而 `assertSafeInventory` 要求每個都 `startsWith("lt_test_")`。`plugins/examples/jewelry-gia/e2e.sh:8` 造嘅 `lt_e2e_gia_<ts>_<pid>` 唔匹配 → **整個 run 中止，一個都清唔到**（安全方向啱，但可用性方向差）。同理任何非測試嘅 `lt_*` schema 都会触发。

**影響**：如果 e2e 被 `SIGKILL` 留低 `lt_e2e_gia_*`，之後每次跑清理工具都會失敗，直到人手手動清理。

**建議**：要麼喺 schema query 明確排除 `lt_e2e_gia_%`（並喺報告寫低），要麼喺工具頭部註明「all-or-nothing 設計：見到非 `lt_test_` 嘅 `lt_*` schema 即中止」。

### F-09 ｜ **INFO** ｜ `lt_e2e_app` / `lt_e2e_br_app` 唔喺白名單 → 工具睇唔見亦清唔到

**事實**：兩者由 `e2e/runtime-role.mjs:41` 同 `e2e/backup-restore.mjs:20,863` 製造（後者名可經 `E2E_RUNTIME_ROLE` 改），都唔喺 `ROLE_PREFIXES` 10 個前綴之內 → role query 揀唔到佢哋 → 工具**唔會清、亦唔會因為佢哋中止**。現況 `lt_e2e_*` = 0。

**影響**：方向上係安全嘅（呢啲 role 持有 `public` 權限，唔應該被批量 drop）；但工具嘅**覆蓋邊界**（10 個前綴）窄過 repo 內實際會產生 cluster role 嘅範圍。報告 §1.1 只講「`lt_e2e_*` role: 0（最終亦為 0）」，冇講「工具唔負責清佢哋」。

**建議**：喺工具頭部註明白名單覆蓋邊界；並喺報告加一句「`lt_e2e_*` 由各自 e2e script 自己 teardown，唔喺本工具範圍」。

### F-10 ｜ **INFO** ｜ `role_guard.rs` panic 路徑唔 revoke 成員關係、錯誤只 `eprintln!`

**事實**：`crates/lt-api/tests/role_guard.rs` 嘅 `Drop` 只行 `drop schema if exists "…" cascade; drop role if exists "…";`，**唔會** `revoke`，而且失敗只 `eprintln!`（**唔會**令 test 失敗）。

**實測**：我用 `BEGIN … ROLLBACK` 實測過，存在 `GRANT <role> TO lemon` 成員關係時 PG 16.16 嘅 `DROP ROLE` **仍然成功** → 呢個叢集唔會洩漏。但跨叢集／跨版本未必。

**建議**：panic 路徑加 `revoke` 嘅 best-effort（或用 `DROP OWNED BY`），並將失敗由 `eprintln!` 升級為令 test 紅（否則「panic-safe」其實只係「panic-大致-safe」）。

### F-11 ｜ **INFO** ｜ 兩點措辭／邊界提示

1. 報告第 154 行「6 個 definer 密碼 fingerprint = `7df1074b…`」—— 呢個值其實就係 `md5('<null>')`，即佢哋**根本冇密碼**。用「密碼 fingerprint」描述會令讀者以為佢哋有同一個密碼；建議改寫成「`rolpassword` 為 NULL 嘅 fingerprint」。
2. `assertLemonDatabase` 只要求 username **非空**，唔要求係 `lemon`；container 名又可由 `CLEANUP_DOCKER_POSTGRES` 覆寫。不過 `psql()` 硬編碼 `-d lemon`，而且 `readInventory` 會再查 `select current_database()` 斷言係 `lemon` → **非 lemon DB 嘅禁令實際上守得住**。屬邊界說明，唔係漏洞。

---

## 4. 附帶觀察（正面）

| 觀察 | 說明 |
| --- | --- |
| **作者主動修正自己嘅錯誤結論** | 派工摘要寫「每個 role 擁有 77–79 object」，作者查 `pg_shdepend` 後改成「`deptype='o'`=0／`'a'`=819」→ **誠實修正**，而且方向正確 |
| **fail-closed 設計** | 任何守衛唔過 → plan 唔生成 → 一條 SQL 都唔執行 |
| **逐層防護** | query（白名單揀名）→ assertion（逐個核對）→ 執行（`quoteIdentifier` + `--apply` 才動 + apply 後 protected 快照相等斷言） |
| **乾淨嘅還原** | 我做完 12＋1 個 mutation 後，工具 md5 `95aa918e4a9bf03e231c4521f2bbfacb`、測試檔 md5 `4d470146b00d3543c2004edfadfb0ef6`，同受審前完全一致 |
| **`--apply` 預設關閉** | `parseArgs` 只認單獨 `--apply`；其它一切參數組合都 reject（我測過 12 組） |
| **交付樹移除咗 tracked 明文密碼** | 淨安全改善；且 `pg_hba` trust 令本機 e2e 唔受影響 |

---

## 5. 還原證明（我冇改任何產品／測試碼）

```text
$ md5 -q e2e/cleanup-test-residue.mjs        → 95aa918e4a9bf03e231c4521f2bbfacb   （同受審前一致）
$ md5 -q e2e/cleanup-test-residue.test.mjs  → 4d470146b00d3543c2004edfadfb0ef6   （同受審前一致）
$ md5 -q <main workspace 兩份>              → 同上，完全一致
$ git status --porcelain -- crates e2e       → （空）
$ git status --porcelain
?? TD-TEST1-coordinator-evidence.txt      ← 交付物（coordinator 提供）
?? refusal-check.mjs                     ← 交付物（coordinator 提供）
?? adv-refusal-review.mjs                ← reviewer 自己嘅對抗矩陣（見下）
?? mutation-harness.mjs                   ← reviewer 自己嘅 mutation harness（見下）
```

> **我自己嘅兩個 scratch 檔**：為咗做到「唔准刪檔」嘅約束下仍然保持 repo 乾淨，我**冇刪**佢哋，而係喺報告度標明佢哋係 reviewer 產物、唔屬交付物：
> - `adv-refusal-review.mjs` —— 36 案例對抗拒絕矩陣（§2.2 嘅數據來源）
> - `mutation-harness.mjs` —— 12 mutation harness（§2.3 嘅數據來源）
>
> 兩者都係純讀／純函數，**唔會**連 DB、**唔會**改任何嘢（mutation harness 每次跑完自動還原，已驗證）。**請 coordinator 決定：刪除、抑或移入 `e2e/` 收為正式工具。**（我曾嘗試搬去 scratchpad，但搬運動作含刪除原檔，被「唔准刪檔」規則擋下 —— 最終選擇保留原檔 + 本段說明。）

**我冇改過嘅東西（按禁令自查）**：
`lt_app`／6 個 definer／任何 `public` object／任何非 `lemon` DB —— **全部只讀查詢**，一次 create/alter/drop 都冇發過；
`--apply` —— 一次都冇跑；
根 `docker compose` —— 冇跑過；
`git add/commit/push/stash` —— 冇做過；
任何檔案 —— 冇刪過、改過（除咗我自己新增嘅 `reports/TD-TEST1-review.md` 同兩個標明嘅 scratch 檔）；
`.env` —— 冇碰；
`pos-terminal/node_modules` —— 冇 `mv`／`rm`／`ls`；
任何非本次 run 嘅 process —— 冇 kill；
`TEST_DATABASE_URL` —— **全程冇用過**（連讀都冇讀過值）。

---

## 6. 最終裁定

### **裁定：建議收貨（PASS）— 條件：F-01 + F-02 列入下一輪 tech debt（唔阻塞本次交付）**

**理由**：
1. **核心目標達成**：482 個 `lt_test_*` schema ＋ 11 個 `lt_m08_*` role 真實清走，殘留 0；`lt_app`／6 個 definer／`public` **完全未變**（我現場重跑工具同款快照 SQL，**逐位元組吻合**作者最終快照）。
2. **工具安全**：預設 dry-run、`--apply` 才動、三層防護（query 白名單 → 硬斷言 → 執行期 `quoteIdentifier` ＋ 快照相等斷言）。我 36 案例對抗測試入面**搵唔到任何一條可以令佢觸碰 `lt_app`／definer／`public`／非 lemon DB 嘅路徑**。
3. **冇削弱任何測試**：兩個 Rust 檔全部 `assert`/`expect` 行同基線逐位元組相同，只多咗 1 條 `assert_role_absent`。
4. **禁區乾淨**：`crates/*/src`、migration、`docker/`、`scripts/`、`prototype/`、`.github/`、`web-admin/`、`pos-terminal/src`、`infra/`、`guides/` 全部零差異。
5. **作者誠實**：主動修正自己嘅錯誤結論、坦白交代未做嘅範圍、冇誇大。

**唔算阻塞、但要入債嘅理由**：
F-01／F-02 係**測試覆蓋**問題，唔係**現行安全漏洞** —— 我實測過 M1 單獨缺失時白名單仍然擋住 `lt_app`，M10 單獨缺失時 `PROTECTED_ROLES` 仍然擋住；而且真正常生效嘅係 query（`PROTECTED_ROLES` 喺 runtime 係防禦縱深）。但「守衛未釘住 + 真正生效嘅 query 亦未釘住」兩層都冇自動化驗證，**一旦有人改 query 或改白名單，CI 唔會叫**。呢個正正係 TD-TEST1 呢條債嘅同類病根（共享環境被改而冇自動偵察），所以值得即刻開一條 follow-up。

**建議下一輪（唔阻塞）**：
- **TD-TEST1-FU-1（承接 F-01 + F-02）**：拆鬆正則為 per-guard 訊息斷言；加「dependency 指向受保護 role」案例；加「任何 plan SQL 都唔可以含 `PROTECTED_ROLES`」掃描；抽 `roleLikePattern()`／`schemaLikePattern()` 出嚟做純函數測試（`lt_app`／definer／`public` 必須唔匹配）。→ 一個 session 可完成，零 DB 成本。
- **TD-TEST1-FU-2（F-08 + F-09）**：喺工具頭部寫低覆蓋邊界同 fail-closed 行為；決定 `lt_e2e_gia_*` 要排除定要保留中止。
- **TD-TEST1-FU-3（F-10）**：`role_guard` panic 路徑加 revoke／`DROP OWNED BY`，失敗升級為令 test 紅。
- **證據層面（F-03～F-07）**：報告同 E6 嘅措辭修正成本近乎零，建議一併做。

**下一步**：建議照原定 HALT 指示 —— 收貨 TD-TEST1、更新 `docs/backlog.md`、停低自動派工。FU-1 應該只喺你確認要開新一輪時先排。
