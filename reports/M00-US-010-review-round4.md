# M00-US-010（Round 4 最終收口驗證）— 獨立 Review 報告

- **Reviewer**：獨立 reviewer（非作者），worktree `review-us-010`
- **Task / Dispatch**：`task_106a65b1d0c4` / `ctx_cb978c276007`
- **Coordinator**：`orca_session_id:7161096a-9c9a-400c-be88-82d3c6ff4959`
- **範圍**：只驗 Round-3 §5 嘅 **R3-1**（`PGOPTIONS --set=` → `-c`）＋ 新加嘅 **shell 層回歸測試** ＋ 同步流程修正後嘅狀態
- **限制遵守**：**冇改任何 code 內容**、冇 `git add/commit/push/stash`、冇刪檔、**冇** `docker compose up/down/restart`、冇改 `.env`、冇 drop `lt_app`、運行中 stack 未被停止或重建（`restarts=0`，up 10 小時）；自己建立嘅角色／schema／副本全部已清。

---

## 0. 結論摘要

| 範圍 | 判定 |
|---|---|
| **R3-1 真修好**（三處都用 backend 合法嘅 `-c`，冇 `--set=` 殘留） | **PASS（我自己跑，唔信作者報告）** |
| **shell 層測試係真斷言**（真經 process 行 shell，紅→綠可證） | **PASS（我重做咗作者嘅紅／綠實驗）** |
| **角色衛生**（零殘留、panic 路徑都清） | **PASS（我自己查 ＋ 3 次故意失敗實測）** |
| **營運安全**（預設路徑 owner 憑證、無新必填變數、`.env`／`docs/**` 未被改） | **PASS** |
| **123 綠燈**（作者報 123） | **PASS（我重跑核實 123）** |
| **新問題** | **1 個新 MEDIUM：R4-1 —— 新增嘅 shell 層測試硬綁「本機有運行中嘅 docker compose stack」，喺 GitHub Actions CI 必定失敗 → CI 會紅** |
| **總判定** | **`failed`（只差 R4-1；R3-1 本身已確認修好）** |

> **一句話總結**：R3-1 **真係修好咗**——我自己用唯一角色名 + 自建 schema 跑作者真實嘅 `scripts/provision-runtime-role.sh`，exit 0、`RUNTIME_ROLE_PROVISION=PASS` 有印、5/5 definer EXECUTE + 28 表 × 4 種 DML 授權真落、scram TCP 真連線成功；「角色已存在且 NOLOGIN」情境亦都 `canlogin→true`；重跑 idempotent。新增嘅 shell 層測試**係真斷言**（我用舊寫法令佢真係紅：`FATAL: unrecognized configuration parameter "set"` → FAILED；用新寫法就綠）。角色零殘留、panic 路徑真清、營運安全無顛倒。
> **但**：新測試係**唯一**一個需要 `docker compose` 運行中 stack 嘅測試，而 `.github/workflows/ci.yml` 嘅 CI 只有 `services: postgres`（service container，**唔係** compose project）→ `docker compose exec postgres` 會報 `service "postgres" is not running` → **每個 PR 嘅 `cargo test --workspace` 都會紅**。我已用 `COMPOSE_PROJECT_NAME` 指向不存在嘅 project 實測重現。

---

## 1. 我自己重跑嘅指令

```text
$ cargo fmt --all --check                                    → exit 0
$ cargo clippy --workspace --all-targets -- -D warnings      → exit 0（獨立再跑一次核實 exit code）
$ TEST_DATABASE_URL=… cargo test --workspace                 → exit 0，123 passed / 0 failed / 0 ignored
```

逐 binary（我自己嘅輸出）：

| Binary | passed |
|---|---:|
| `lt-accounting` domain unit | 3 |
| `lt-api` `api.rs` | 5 |
| `lt-api` `error_envelope.rs` | 3 |
| M01 `m00_us_001.rs` | 8 |
| M02 `m00_us_002.rs` | 9 |
| M03 `m00_us_003.rs` | 12 |
| M04 `m00_us_004.rs` | 18 |
| M05 `m00_us_010.rs` | 14 |
| M05 `m00_us_010_review_fixes.rs` | 10 |
| M05 `m00_us_010_provisioning.rs` | 2 |
| **M05 `m00_us_010_shell_provisioning.rs`（新）** | **1** |
| `role_guard.rs` | 0（模組檔被當成獨立 target 編譯） |
| `server_startup.rs` | 3 |
| `lt-core` `core.rs` | 6 |
| `enterprise` / `events` | 3 / 4 |
| `lt-foundation` auth / config / setup | 4 / 8 / 8 |
| `lt-inventory` unit | 2 |
| **合計** | **123** ✔（作者報 123） |

```text
前端：typecheck 0｜lint 0｜npm test 10 passed / 0 failed｜build 0（JS 321.69 kB / gzip 88.57 kB，同 Round 3 一致 → 本輪前端無改動）
Redocly（CI 同一條指令）：npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json
                          → valid，exit 0，0 warnings
gen-openapi：重新生成到 /tmp → 同 openapi/openapi.json diff = 0 bytes（無 drift）
假綠掃描：#[ignore] 0｜assert!(true) 0｜todo!/unimplemented! 0
         #[allow(...)] 2 個，都係既有 test helper（lt-foundation common 嘅 reconnect()、lt-api common 嘅 get()），本輪冇新增
```

**同步流程修正（4a）有效**：今次 coordinator 已 touch 過所有 source 檔，我第一次 `cargo test --workspace` 就係 **123**（Round 3 嘅 121→122 假綠陷阱冇再出現）。✔

---

## 2. R3-1：我自己嘅 nologin → login 實測

### 2.1 讀碼：三處都用 backend 合法嘅 `-c`

| 檔案 | 現況 |
|---|---|
| `docker/initdb/01-runtime-role.sh:10` | `PGOPTIONS="-c lt.runtime_password=$LT_APP_DB_PASSWORD -c lt.runtime_role=${LT_RUNTIME_ROLE:-lt_app}"`，並以 `current_setting('lt.runtime_role'/'lt.runtime_password')` 組 SQL ✔ |
| `docker/runtime-role-grants.sql:6-18` | 由 `current_setting('lt.runtime_role', true)`／`current_setting('lt.runtime_password', true)` 讀；缺值 `raise exception`；不存在就 create，**一定**再執行權威 `alter role %I login nosuperuser nocreatedb nocreaterole noinherit password %L` ✔ |
| `scripts/provision-runtime-role.sh:20` | `PGOPTIONS="-c lt.runtime_password=$LT_APP_DB_PASSWORD -c lt.runtime_role=$LT_RUNTIME_ROLE -c search_path=$LT_RUNTIME_SCHEMA"` ✔ |

**全 repo 搵 `--set=` 殘留**：只剩喺 **markdown 報告**（我自己 round-3 報告 + 作者 `M00-US-010-op1-worker-report.md` 描述舊狀態），**冇** 任何 script／SQL／Rust 殘留 ✔

**語法檢查**：`sh -n` 三隻 script（`provision-runtime-role.sh`／`01-runtime-role.sh`／`ci-local.sh`）全部 OK ✔

### 2.2 我自己嘅實測（唔係作者報告）

我用**自己嘅唯一角色名 + 自己嘅 schema**（自建 schema，套用全部 migration → 5 個 definer function ＋ 28 張 base table），跑**作者真實嘅 `scripts/provision-runtime-role.sh`**：

**情境 A：角色全新**

```text
SCRIPT_A_EXIT=0
--- stdout ---
RUNTIME_ROLE_PROVISION=START role=lt_r4_role_a1b2c3d4 schema=lt_r4_probe_a1b2c3d4 (existing volume, no restart)
CREATE ROLE
ALTER ROLE
DO
RUNTIME_ROLE_PROVISION=PASS role=lt_r4_role_a1b2c3d4 schema=lt_r4_probe_a1b2c3d4 (role + schema DML + M04/M05 EXECUTE grants applied; safe to rerun)
NEXT: docker compose -f docker-compose.yml -f docker-compose.runtime-role.yml up -d
--- stderr ---（空）
```

授權真實落地（我自己查）：

```text
lt_r4_role_a1b2c3d4 canlogin=true super=false createdb=false createrole=false inherit=false
definer_execute=5        ← 5/5 全部落到我嘅 schema
table_dml_grants=112     ← 28 表 × 4 種 DML
schema_usage=4           ← schema usage + 3 個 sequence usage
```

真 TCP 連線（走 container bridge IP → `scram-sha-256`，證明密碼真係啱、唔係 `trust`）：

```text
container_ip=172.22.0.2
CONNECT_OK current_user=lt_r4_role_a1b2c3d4
```

**情境 B：角色已存在而且係 NOLOGIN**（OP-1 形狀）

```text
$ alter role lt_r4_role_a1b2c3d4 nologin;   → canlogin=false
SCRIPT_B_EXIT=0
RUNTIME_ROLE_PROVISION=START … / ALTER ROLE / DO / RUNTIME_ROLE_PROVISION=PASS …
lt_r4_role_a1b2c3d4 canlogin=true super=false createdb=false createrole=false inherit=false
RERUN_CONNECT_OK current_user=lt_r4_role_a1b2c3d4
```

**情境 C：idempotency**（第三次重跑）→ exit 0、`canlogin=true` 不變、definer_execute 維持 5 ✔

### 2.3 對照組：舊寫法必敗（我重做咗，唔係引用上輪）

我喺 `/tmp` 整咗一個「舊寫法」副本（`PGOPTIONS="--set=lt.runtime_password=…"`），經**同一個 wrapper 機制**跑：

```text
M05_SHELL_WRAPPER existing_nologin=false status=Some(2)
stderr=psql: error: connection to server on socket "/run/postgresql/.s.PGSQL.5432" failed:
       FATAL:  unrecognized configuration parameter "set"
```

→ **R3-1 確認修好**（新寫法 exit 0 + 授權落；舊寫法 exit 2 + FATAL）。

---

## 3. 新增 shell 層測試：係真斷言（我重做咗紅／綠）

### 3.1 讀碼：真係經 process 行 shell

`crates/lt-api/tests/m00_us_010_shell_provisioning.rs:41-49`：

```rust
let output = std::process::Command::new("sh")
    .arg(script)                       // 預設 ${CARGO_MANIFEST_DIR}/../../scripts/provision-runtime-role.sh
    .env("LT_APP_DB_PASSWORD", &password)
    .env("LT_RUNTIME_ROLE", &role)
    .env("LT_RUNTIME_SCHEMA", &db.schema)
    .env("POSTGRES_PASSWORD", "probe-only")
    .env("LT_JWT_SECRET", "…")
    .output()
```

→ **真係 fork 出 `sh` 行 wrapper**（唔係 SQL 等價、唔係 `set_config` 替代）✔；而且**行嘅係作者真實嘅 wrapper 檔**（除非用 `LT_PROVISION_SCRIPT` 覆寫）。

斷言（全部係硬斷言，冇 conditional skip）：

```rust
assert!(output.status.success(), "shell wrapper 失敗：{stdout}{stderr}");   // 53
assert!(stdout.contains("RUNTIME_ROLE_PROVISION=PASS"), "{stdout}");           // 57
assert_eq!((can_login, superuser, createdb, createrole, inherit),
           (true, false, false, false, false));                                // 64-67
assert_eq!(function_grants, 5);            // 5 個 definer EXECUTE              // 73
assert_eq!(table_dml_grants, table_count * 4);  // 每表 4 種 DML               // 85
assert_eq!(roles_after, roles_before);     // 角色零殘留                        // 98
```

### 3.2 我自己重做紅／綠（作者只俾咗自己嘅 red/green 檔）

**綠**（作者原檔）：

```text
M05_SHELL_WRAPPER existing_nologin=false status=Some(0)
RUNTIME_ROLE_PROVISION=PASS role=lt_shell_probe_… schema=lt_test_…
M05_SHELL_GRANTS existing_nologin=false rolcanlogin=true definer_execute=5/5 table_dml_grants=132 expected=132
M05_SHELL_WRAPPER existing_nologin=true  status=Some(0)     ← 已有 NOLOGIN 角色情境
M05_SHELL_GRANTS existing_nologin=true  rolcanlogin=true definer_execute=5/5 table_dml_grants=132 expected=132
M05_SHELL_ROLE_COUNT before=18 after=18
test result: ok. 1 passed; 0 failed
```

**紅**（我自製舊寫法副本，`LT_PROVISION_SCRIPT` 指過去）：

```text
M05_SHELL_WRAPPER existing_nologin=false status=Some(2)
stderr=… FATAL:  unrecognized configuration parameter "set"
thread '…' panicked at crates/lt-api/tests/m00_us_010_shell_provisioning.rs:53:9:
shell wrapper 失敗：…
test result: FAILED. 0 passed; 1 failed; 0 ignored
```

→ **測試係真斷言**：同一個測試 binary，舊寫法紅、新寫法綠。呢個正正補返 Round-3 指出嘅「冇覆蓋 wrapper 層 PGOPTIONS 寫法」漏洞 ✔

### 3.3 `role_guard.rs` 係真模組，唔係空殼

- `crates/lt-api/tests/common/mod.rs` 嘅舊 `TestRoleGuard` 已被**移走**（`common/mod.rs` 只剩 `TestDb`），新實作集中喺 `tests/role_guard.rs`，**冇重複實作** ✔
- 所有建角色嘅測試路徑都改用 `role_guard::TestRoleGuard`（`m00_us_010_provisioning.rs` ×2、`m00_us_010_review_fixes.rs` ×3、`m00_us_010_shell_provisioning.rs` ×1）✔
- `role_guard.rs` 因為放喺 `tests/` 根目錄，會被 Cargo 當成獨立 integration-test target 編譯（0 tests）—— 無害（clippy `-D warnings` 都過），但屬少少噪音（LOW）。

---

## 4. 角色衛生 ＋ panic 路徑（我自己查）

### 4.1 最終 `pg_roles`

```text
總數 = 18（我介入前都係 18）
lt_accounting_definer canlogin=false super=false
lt_app                canlogin=false super=false   ← 按指示保留，我冇 drop、冇改
lt_inventory_definer  canlogin=false super=false
leftover lt_shell_probe_* = 0
leftover lt_r4_*（我自己嘅）= 0
leftover lt_r4_probe_* schema = 0
```

### 4.2 panic 路徑清理：今次係**真實發生過**嘅清理，唔係推論

我今次故意令 shell 層測試 **失敗 3 次**（舊寫法 ×2、CI 模擬 ×1），每次都真係 panic：

```text
第一次（旧寫法，fake root 缺 grants SQL）：FAILED → lt_test_0ba71e96… / lt_shell_probe_562f4e8…
第二次（舊寫法，fake root 齊全）      ：FAILED → lt_test_7fef5e79… / lt_shell_probe_62aa30e8…
第三次（CI 模擬，冇 compose stack）    ：FAILED → lt_test_80c93408… / lt_shell_probe_ee072b91…
```

失敗後全部查：

```text
leftover_shell_probe_roles = 0
ci_sim_schema_present     = 0（lt_test_80c93408… 已被 guard 清理）
```

→ **panic 路徑嘅 guard 清理係真有效**（`Drop` → 獨立 OS thread + 自建 Tokio runtime → `drop schema … cascade; drop role …`），唔係只靠成功路徑。呢點比 Round-3 嘅「讀碼推論」更實在。✔

### 4.3 `lt_test_*` schema 殘留（**已知舊技術債，本輪冇惡化**）

```text
lemon 庫現存 62 個孤兒 lt_test_* schema（M00-US-003 Round-3 review 已記錄為 36 個，屬跨 session 累計殘渣）
我實測 delta：
  cargo test --test m00_us_010              → SCHEMA_BEFORE=62 AFTER=62 DELTA=0
  cargo test --test m00_us_010_shell_provisioning → SCHEMA_BEFORE=62 AFTER=62 DELTA=0
```

→ 成功路徑唔漏；本輪新增嘅 shell 測試**冇**加重洩漏（新角色/新 schema 都由 teardown／guard 收乾淨）。呢 62 個係歷史上被中斷／失敗嘅測試殘渣，**按已知技術債處理，我冇批量清理**（避免誤刪其他 session 殘留）。

---

## 5. 🆕 R4-1【MEDIUM】新 shell 層測試會令 GitHub Actions CI 紅

**問題**：新增嘅 `m05_shell_wrapper_provisions_new_and_existing_nologin_roles` 係**全 repo 唯一**一個需要「本機有運行中嘅 docker compose stack」嘅測試：

```text
$ grep -rn "docker compose" crates/*/tests/*.rs
crates/lt-api/tests/m00_us_010_shell_provisioning.rs:41:  let output = std::process::Command::new("sh")
（透過 scripts/provision-runtime-role.sh 內部呼叫 docker compose exec -T … postgres sh -s）
```

而 `.github/workflows/ci.yml` 嘅 rust job 係：

```yaml
    runs-on: ubuntu-latest
    services:
      postgres:            # ← GitHub service container，唔係 compose project
        image: postgres:16-alpine
        ports: [5432:5432]
    steps:
      - run: cargo test --workspace      # ← 會行到新嘅 shell 層測試
```

CI **冇** `docker compose up`，compose project `open-lemontree`（`docker-compose.yml` 內 `name: open-lemontree`）喺 runner 上唔存在 → `docker compose exec postgres` 必然失敗。

**我嘅實測（模擬 CI：指向一個不存在嘅 compose project）**：

```text
$ COMPOSE_PROJECT_NAME=r4_project_does_not_exist cargo test --test m00_us_010_shell_provisioning
M05_SHELL_WRAPPER existing_nologin=false status=Some(1)
stdout=RUNTIME_ROLE_PROVISION=START role=lt_shell_probe_ee072b91… schema=lt_test_80c93408… (existing volume, no restart)
stderr=service "postgres" is not running
thread '…' panicked at crates/lt-api/tests/m00_us_010_shell_provisioning.rs:53:9: shell wrapper 失敗：…
test result: FAILED. 0 passed; 1 failed
```

**影響**：

| 項目 | 影響 |
|---|---|
| 本機（David 個機，有 stack） | 123 全綠 ✔ |
| GitHub Actions CI（每個 PR） | **`cargo test --workspace` 會紅** → CI 閘門失效 ✘ |
| 資料安全／營運風險 | 冇（測試失敗唔會改資料；失敗路徑 guard 亦清得乾淨）✔ |

**建議修法（三選一，我推薦 A）**：

- **A（推薦）**：令 wrapper 支援「直接連線」模式，測試用它，令 PGOPTIONS 回歸喺 CI 都覆蓋到。
  例如 `scripts/provision-runtime-role.sh` 加一個可選分支：若設定 `LT_PROVISION_PG_TARGET=host:port`（或 `LT_PROVISION_MODE=direct`），就**唔用** `docker compose exec`，直接行 `PGOPTIONS="-c …" psql -h … -p … -U … -d …`。測試就傳 CI 嘅 `localhost:5432`（CI service postgres）＋ `TEST_DATABASE_URL` 同一個庫 → 測試 schema 喺同一個 DB → 授權斷言仍然成立。**好處**：唔使喺 CI 起 compose stack（而且 CI service 喺 :5432、compose 喺 :5433，兩者唔同庫，方案 B 會斷言失敗）。
- **B**：CI 加一步 `docker compose up -d postgres`（需要 `POSTGRES_PASSWORD`／`LT_JWT_SECRET`）。但 CI 嘅 compose postgres（:5433）同 `TEST_DATABASE_URL`（:5432 service container）**唔係同一個庫** → 測試 schema 唔存在 → `definer_execute=5` 斷言會失敗；除非同時改測試用 compose 庫做 TEST_DATABASE_URL。改動較大。
- **C（最弱）**：測試開頭偵測「冇運行中嘅 compose stack」就**大聲** `eprintln!` 後 return（唔算 silent skip）。但等於 CI 永遠唔覆蓋呢個回歸 —— 同一個漏洞下次會再漏。

---

## 6. 營運安全抽驗

| 檢查 | 結果 |
|---|---|
| `docker compose config`（**預設路徑**，用 David 現有 `.env`，唯讀） | exit 0、**stderr 空**；`DATABASE_URL: postgres://lemon:***@postgres:5432/lemon`（owner）、`LT_MIGRATE_DATABASE_URL` 同 owner；**`LT_APP_DB_PASSWORD` 出現 0 次**（唔係必填）✔ |
| `docker compose config`（**override 路徑**，唯讀） | exit 0、stderr 空；`DATABASE_URL: postgres://lt_app:***@postgres:5432/lemon` ＋ `LT_MIGRATE_DATABASE_URL` owner ＋ `LT_APP_DB_PASSWORD` 有傳入 ✔ |
| `.env` 有冇被改？ | **冇**（主工作區 `.env` mtime `Dec 28 01:33`，早過全部 M05 改動；我嘅 worktree 根本冇 `.env`）✔ |
| `docs/**` 有冇畀作者改？ | **冇**。`docs/orca-run.md`／`docs/trust-log.md` 同主工作區嘅差異**全部係 coordinator 自己嘅記錄**（Round-3 判決、4a 同步鐵律、時間線）—— review worktree 仲係舊一版，即係 coordinator 未同步落嚟，**唔係作者改的**；`docs/backlog.md` 0 行差異；docs 檔案清單一致 ✔ |
| `docker-compose.yml` 預設路徑有冇變？ | 冇：只 `POSTGRES_PASSWORD`＋`LT_JWT_SECRET` 必填、兩個 URL 都 owner、initdb mount 保留 ✔ |
| 既有 volume 升級步驟可重入／可回滾／唔會 stop-rebuild-刪 volume？ | 可以：步驟 2 係 `docker compose exec`（容器行入去，唔停唔重建唔刪 volume；SQL 冪等可重跑）；步驟 5 回滾 = 單一 `docker compose up -d`（唔帶 override）✔。**而家步驟 2 真係行得通**（我實測 exit 0 ＋ PASS）✔ |
| `docker/RUNTIME_ROLE.md` 講法 | 已明寫「Wrapper 以 PostgreSQL backend 正確支援嘅 `PGOPTIONS="-c ..."` 傳遞自訂 GUC，唔會誤用 psql-only 嘅 `--set`」✔。**小瑕**：「預期輸出」code block 寫 `RUNTIME_ROLE_PROVISION=START (existing volume, no restart)`，實際 script 會多印 ` role=… schema=…`（前綴一致，只是唔完整）—— cosmetic |
| fresh volume + override 會唔會漏授權？ | **唔會**：initdb 會建 `lt_app`（LOGIN），之後 api 啟動跑 migration，`0003_runtime_role_grants.sql`／inventory `0003` 見 `lt_app` 存在就授 DML／sequence／5 個 definer EXECUTE ✔（已讀碼核實） |
| 運行中 stack 有冇被我郁過？ | **冇**：postgres／api／web 都 `Up 10 hours (healthy)`、`restarts=0`、`started=2026-12-27T17:41:23Z` ✔ |
| 有冇 `git add/commit/push/stash`／刪檔／改 code 內容？ | 冇。唯一寫入：`reports/M00-US-010-review-round4.md`（＋ round-1 檔 append）＋ `/tmp/r4_*` 暫存（已清）✔ |

---

## 7. 其他觀察（唔阻擋）

1. **`openapi/openapi.json` 被我嘅一次指令原地重寫過（我的疏忽，如實申報）**：我第一次跑 `cargo run -q -p lt-api --bin gen-openapi` 冇帶輸出路徑 → 佢按預設寫入 `openapi/openapi.json`（in-place）。**內容零變動**：重寫後嘅檔案同作者 worktree 嘅 `openapi/openapi.json`（238310 bytes，mtime 08:29）**逐 byte 相同**，亦同重新生成到 `/tmp` 嘅結果 diff = 0 bytes；只係 mtime 由同步時間變成 11:22。之後我改用 `gen-openapi -- /tmp/…` 做正式比對。CI 嘅 `git diff --exit-code openapi/openapi.json` 因此不受影響。
2. **`role_guard.rs` 會被編譯成獨立 integration-test target**（0 tests）—— 無害，但會多編譯一次同一個模組。
3. **live `lemon` 庫仍係 M04 schema 狀態**（`public` 冇 `append_journal`／`reverse_journal`）→ 現時 `lt_app` 喺 live 庫 definer EXECUTE = 0；等 M05 migration 落到 live 庫時由 authoritative provisioning／migration 補授權（不影響本輪判定）。

---

## 8. 未核對／限制（如實標明）

1. 按約束**冇**做真 `docker compose up -d` → 安全模式「實際啟動後 API 正常」仍未端對端驗；我用 `docker compose config` 兩條路徑 ＋ 直接以唯一角色身份走 scram 連線 ＋ 經作者同一條 `compose exec` 機制跑 wrapper 去推斷。
2. 我**冇**對真 `lt_app` 跑 `scripts/provision-runtime-role.sh`（會改 David 共享叢集嘅 `lt_app` 密碼／授權）；改用等價嘅唯一角色 + 自建 schema 驗證同一段邏輯。`lt_app` 現況維持 `canlogin=false`（按指示冇 drop）。
3. 全量 `cargo test --workspace` **只跑咗 1 次**（123 全綠）；另外跑咗 3 次**針對性**單 binary 測試（`m00_us_010`、兩次 `m00_us_010_shell_provisioning`），未超「最多 2 次全量」嘅指引。
4. `npm ci` **冇跑過**（`node_modules` 已在），所以冇用到嗰 2 次額度。
5. **CI 我冇真係跑**（GitHub Actions runner 唔喺本機）；R4-1 係用「指向不存在嘅 compose project」**模擬** CI 環境實測重現，並讀 `.github/workflows/ci.yml` 確認 CI 只用 `services: postgres`。
6. 本輪**冇**重測 MEDIUM-1…7／L-01…L-06／OP-1（按 coordinator 指示唔需要）；相關回歸斷言喺重跑嘅 `m00_us_010_review_fixes.rs`（10/10）仍然全綠。

---

## 9. 判定

**`--outcome failed`** —— 理由：

- ✅ **R3-1 真修好**（我自己用唯一角色 + 自建 schema 跑作者真實 wrapper：exit 0、`RUNTIME_ROLE_PROVISION=PASS`、5/5 definer EXECUTE、28×4 DML、scram 真連線、NOLOGIN→LOGIN、idempotent；舊寫法對照組 exit 2 + FATAL）。
- ✅ **shell 層測試係真斷言**（真 fork `sh` 行 wrapper；我重做紅→綠：舊寫法 FAILED、新寫法 ok）。
- ✅ **角色零殘留**（`pg_roles` = 18，只剩 3 個刻意保留角色；我 3 次故意失敗嘅 panic 路徑亦零殘留）。
- ✅ **營運安全無顛倒風險**（預設路徑 owner 憑證、無新必填變數、`.env`／`docs/**` 未被改、stack 未被郁）。
- ✅ **123 綠燈**、無新 `#[allow]`／死碼、禁區乾淨。
- ❌ **R4-1（MEDIUM）**：新 shell 層測試硬綁「本機運行中嘅 docker compose stack」，喺 GitHub Actions（只有 service container、冇 compose stack）**必定失敗** → **CI 閘門會紅**。

**建議下一步（約 20 分鐘可收口）**：

1. **修 R4-1**：令 `scripts/provision-runtime-role.sh` 支援 direct-psql 模式（例如 `LT_PROVISION_PG_TARGET=host:port`），測試改用 CI 嘅 `localhost:5432` service postgres，令 PGOPTIONS 回歸喺 CI 都覆蓋到（方案 A，最推薦）；或者喺 CI 加 `docker compose up -d postgres` 步驟並令測試用同一個庫（方案 B）；或者測試偵測到冇 stack 就大聲 skip（方案 C，最弱）。
2. 順手：`docker/RUNTIME_ROLE.md` 步驟 2 嘅「預期輸出」code block 補返 `role=… schema=…`，避免 operator 對唔上。
3. 同步流程 4a ✔ 有效（今次第一次跑就係 123），唔使再改。

做完 1 即可 Round-5 收口；**其餘項目唔需要再檢**。
