# M00-US-010 — 第五輪獨立 Review（最終收口，最後一輪）

| 項目 | 內容 |
|---|---|
| 任務 | `task_ce29ee184c38` / dispatch `ctx_e801dc7701dd` |
| 審查者 | 獨立 reviewer（非作者） |
| worktree | `/Users/apple/orca/workspaces/open-lemontree/review-us-010`（branch `freedomw1987/review-us-010`） |
| 審查對象 | 作者 worktree `us-010-accounting`（兩者除 `reports/` 外逐檔一致，已用 `diff -rq` 核對） |
| 日期 | 2026-12-28 |
| 本輪唯一焦點 | **R4-1**：shell 層 provisioning 測試令 CI 紅 → 作者新增「direct 連線模式」，需判斷 **CI 語境真係可綠**、且測試唔係恆真／唔會靜默 skip |

---

## 1. 一句話結論

**R4-1 真係修好咗**：新測試喺**冇 compose stack 嘅純 CI 語境**（`CI=true` ＋ 直連 `host:port`）可以**真係綠**，而且我用「compose 路徑但冇 stack」造出**真紅**對照，證明個測試唔係恆真、亦**冇**任何靜默 skip 分支。全量 `cargo test --workspace` 仍然 **123 綠／0 紅**；CI 語境唯一嘅工具前提（`psql` 喺 PATH）我由**官方來源逐級證實**喺 GitHub `ubuntu-latest` 存在，**冇工具前提缺口**。角色零殘留（18 → 18）、schema 零增長（62 → 62）、stack 冇被停／重建、營運安全冇顛倒。新問題全部只係 **LOW**（技術債），唔構成 BLOCKER 亦唔會令 CI／既有功能壞。

**判定：`succeeded`**

---

## 2. 全部重跑輸出（我自己跑，唔信作者報告）

| 檢查 | 指令 | 結果 |
|---|---|---|
| Rust 格式 | `cargo fmt --all --check` | **exit 0**（無輸出） |
| Rust lint | `cargo clippy --workspace --all-targets -- -D warnings` | **exit 0**，`Finished dev profile`（0 warning） |
| Rust 全量測試 | `TEST_DATABASE_URL=… cargo test --workspace` | **exit 0**，39 個 test binary，`passed=123 failed=0 ignored=0`，**冇任何 `test result: FAILED`** |
| 前端 typecheck | `npm run typecheck`（web-admin） | **exit 0** |
| 前端 lint | `npm run lint`（oxlint） | **exit 0** |
| 前端 test | `npm test`（node --test） | **exit 0** |
| 前端 build | `npm run build`（tsc --noEmit ＋ vite build） | **exit 0** |
| OpenAPI 生成 | `cargo run -q -p lt-api --bin gen-openapi -- /tmp/r5_openapi_gen.json` | **exit 0** |
| OpenAPI 漂移 | `diff -q /tmp/r5_openapi_gen.json openapi/openapi.json` | **完全一致**（238310 bytes 兩邊相同；repo 版 mtime 仍係作者嘅 11:33，**我冇覆寫 repo 規格**） |
| Redocly | `npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json` | **exit 0**：`openapi/openapi.json: validated in 37ms` → `Your API description is valid` |

**預算使用**：全量 `cargo test --workspace` **1/2** 次（其餘全部係單一 test binary 嘅針對性執行）；`npm ci` **0/2** 次（`web-admin/node_modules` 已存在，唔需要重裝）。

### 2.1 假綠掃描（fake-green scan）

```
grep -rn "#\[ignore\]\|assert!(true)\|todo!\|unimplemented!\|#\[allow(" crates/ web-admin/src
→ 只有 2 個 #[allow(dead_code)]：
   crates/lt-api/tests/common/mod.rs:157      （基線 /tmp/lt-base-us-010/.../mod.rs:154 —— 同一處，行號因 +3 行位移）
   crates/lt-foundation/tests/common/mod.rs:73（基線同一行 73 —— 完全相同）
→ 冇 #[ignore]、冇 assert!(true)、冇 todo!／unimplemented!、冇新增 #[allow]
```

### 2.2 禁區（既有斷言／既有檔案）零弱化

以凍結基線 `/tmp/lt-base-us-010`（story 開始時唯讀快照）逐檔比對：

- 既有測試檔只有 **一個** 改動：`crates/lt-api/tests/common/mod.rs`，diff 全部內容係**加法**（`+ lt_accounting::migrate(&db.pool)` 3 行），**冇改動任何既有斷言**。
- `docs/**` 與基線 **逐檔相同**（`diff -rq` 零輸出）→ 作者**冇**改 `docs/**`。
- 其餘差異全部係**新增檔**（`crates/lt-accounting/`、`m00_us_010*.rs`、`role_guard.rs`、`docker/initdb/`、`docker/runtime-role-grants.sql`、`docker-compose.runtime-role.yml` 等）。

---

## 3. R4-1 實測：新舊兩條路徑都存在、compose 行為未變

### 3.1 讀碼確認（兩種模式並存）

`scripts/provision-runtime-role.sh`（44 行）：

```sh
if [ -n "${LT_PROVISION_PG_TARGET:-}" ]; then     # ← 新增：DIRECT（直連 host:port）
  … export PGPASSWORD="$POSTGRES_PASSWORD"
  printf '… RUNTIME_ROLE_PROVISION=START mode=DIRECT host=… port=… role=… schema=…'
  … sh docker/initdb/01-runtime-role.sh          # 同一份 bootstrap SQL
  PGOPTIONS="-c lt.runtime_password=… -c lt.runtime_role=… -c search_path=…" \
    $PSQL -h "$PG_HOST" -p "$PG_PORT" -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" \
    < docker/runtime-role-grants.sql
else                                               # ← 原路徑：COMPOSE
  printf '… RUNTIME_ROLE_PROVISION=START mode=COMPOSE role=… schema=… (existing volume, no restart)'
  docker compose exec -T -e LT_APP_DB_PASSWORD=… -e LT_RUNTIME_ROLE=… postgres sh -s < docker/initdb/01-runtime-role.sh
  docker compose exec -T … postgres sh -c 'PGOPTIONS="-c lt.runtime_password=… " psql -v ON_ERROR_STOP=1 …' \
    < docker/runtime-role-grants.sql
fi
```

- `docker/initdb/01-runtime-role.sh` 亦加咗同一個 `LT_PROVISION_PG_TARGET` 分支（`RUNTIME_ROLE_BOOTSTRAP=DIRECT`），SQL 本體（`create role … if not exists` ＋ 無條件 `alter role … login nosuperuser …`）**一字未改**。
- **compose 路徑行為同 Round 4 一致**（同樣 `docker compose exec -T … sh -s`、同樣 `-c` backend option、冇 `--set=` 殘留）；唯一差異係 START 訊息多咗 `mode=COMPOSE`／`mode=DIRECT` 標記。→ **冇營運語意漂移**。
- 測試側（`crates/lt-api/tests/m00_us_010_shell_provisioning.rs:18-21`）：

```rust
let direct_target = std::env::var("LT_PROVISION_PG_TARGET").ok()
    .or_else(|| std::env::var("CI").ok().map(|_| target.to_string()));   // CI=true → 由 TEST_DATABASE_URL 推導
```

  → **CI 環境變數存在時自動走 direct**，唔需要 docker CLI／compose。

### 3.2 實測 A：CI 語境（**冇 compose stack 參與**，純直連）→ **綠**

模擬條件：`CI=true`、`COMPOSE_PROJECT_NAME=r5_no_such_project`（**保證任何 compose 指令都唔會碰到運行中 stack**）、直連目標 `172.22.0.2:5432`（容器 bridge IP，模擬 CI 嘅 `localhost:5432` 直連 service container）、`LT_PROVISION_PSQL` 指向我自己嘅容器版 psql client（本機**冇** psql，見 §5.1）。

真實輸出（節錄自已執行嘅 `cargo test --test m00_us_010_shell_provisioning -- --nocapture`）：

```
M05_SHELL_WRAPPER existing_nologin=false status=Some(0)
stdout=RUNTIME_ROLE_PROVISION=START mode=DIRECT host=172.22.0.2 port=5432 role=lt_shell_probe_295a01f8… schema=lt_test_eec9fcab…
RUNTIME_ROLE_BOOTSTRAP=DIRECT host=172.22.0.2 port=5432
RUNTIME_ROLE_PROVISION=PASS role=lt_shell_probe_295a01f8… schema=lt_test_eec9fcab… (role + schema DML + M04/M05 EXECUTE grants applied; safe to rerun)

M05_SHELL_GRANTS existing_nologin=false rolcanlogin=true definer_execute=5/5 table_dml_grants=132 expected=132
M05_SHELL_WRAPPER existing_nologin=true  status=Some(0)
M05_SHELL_GRANTS  existing_nologin=true  rolcanlogin=true definer_execute=5/5 table_dml_grants=132 expected=132
M05_SHELL_ROLE_COUNT before=18 after=18
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.78s
```

→ **CI 語境綠**：零 compose 參與、零 docker CLI 參與，兩個角色情境（全新／已存在且 NOLOGIN）都係 exit 0 ＋ `RUNTIME_ROLE_PROVISION=PASS` ＋ 5/5 definer EXECUTE ＋ 33 表 × 4 種 DML 授權齊。

### 3.3 實測 B：本機 compose 語境（真實運行中 stack）→ **綠**

條件：`CI` 未設、`LT_PROVISION_PG_TARGET` 未設、`COMPOSE_PROJECT_NAME=open-lemontree`（真 stack）：

```
M05_SHELL_WRAPPER existing_nologin=false status=Some(0)
M05_SHELL_GRANTS existing_nologin=false rolcanlogin=true definer_execute=5/5 table_dml_grants=132 expected=132
M05_SHELL_WRAPPER existing_nologin=true  status=Some(0)
M05_SHELL_GRANTS existing_nologin=true  rolcanlogin=true definer_execute=5/5 table_dml_grants=132 expected=132
M05_SHELL_ROLE_COUNT before=18 after=18
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.51s
```

→ **compose 路徑未變、依然綠**（同時證明 stack 未被停止／重啟，`restarts=0`）。

### 3.4 實測 C：**對照紅**（證明個測試唔係恆真）

條件：走 **compose 路徑**、但刻意令佢**搵唔到 stack**（`COMPOSE_PROJECT_NAME=r5_no_such_project`，`CI` 未設 → 測試唔會降級去 direct）：

```
M05_SHELL_WRAPPER existing_nologin=false status=Some(1)
stderr=service "postgres" is not running
thread 'm05_shell_wrapper_provisions_new_and_existing_nologin_roles' panicked at crates/lt-api/tests/m00_us_010_shell_provisioning.rs:71:9:
service "postgres" is not running
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.89s
```

→ **真紅、而且係斷言（assert）紅**，唔係「印個 warning 就算」。呢個正正就係 Round 4 嗰個 R4-1 失敗模式（R4-1 未修時 CI 必紅）——**同一個測試，環境一換就由綠轉紅**，證明佢係真斷言。

### 3.5 有冇靜默 skip？→ **冇**

- 測試檔內**冇** `#[ignore]`、冇 `if … { return Ok(()) }` 式早退、冇 `eprintln!("skip")`。
- 所有斷言都係**無條件**：`output.status.success()`、`stdout.contains("RUNTIME_ROLE_PROVISION=PASS")`、`(canlogin,superuser,createdb,createrole,inherit) == (true,false,false,false,false)`、`function_grants == 5`、`table_dml_grants == table_count*4`、`roles_after == roles_before`。
- 唯一嘅條件分支只係**「行邊條路」**（direct 定 compose），兩條路都要通關、都要驗同一批授權斷言 → 冇「一條路 skip、另一條路驗」嘅可能。
- `CI` 只影響**連線方式**，唔影響**斷言嚴格性**。

---

## 4. **最關鍵判斷：真 CI 會唔會紅？（工具前提逐級核實）**

`.github/workflows/ci.yml`（rust job）現況：

```yaml
runs-on: ubuntu-latest
services:
  postgres: { image: postgres:16-alpine, env: {POSTGRES_USER: lemon, POSTGRES_PASSWORD: lemon, POSTGRES_DB: lemon}, ports: [5432:5432] }
steps:
  - cargo fmt --all --check
  - cargo clippy --workspace --all-targets -- -D warnings
  - cargo test          # env: TEST_DATABASE_URL: postgres://lemon:lemon@localhost:5432/lemon
  - cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json
  - git diff --exit-code openapi/openapi.json
  - npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json
```

**CI 冇任何 `docker compose` step、冇 compose stack**（GitHub Actions service container **唔係** compose project）—— Round 4 我就係靠呢點判定 CI 必紅。

**今輪修好後嘅推理鏈（每一步都核實過）**：

1. **GitHub Actions 會全域設 `CI=true`** → 測試 `std::env::var("CI").ok()` 命中 → `direct_target = "localhost:5432"`（由 `TEST_DATABASE_URL` 拆出）。
2. → wrapper 走 **DIRECT** 分支 → **完全唔需要 `docker` CLI、唔需要 compose project、唔需要 bridge／host 網絡、唔需要 restart stack**（我 §3.2 嘅 CI 模擬正正就係 `COMPOSE_PROJECT_NAME` 指向不存在 project 之下跑綠嘅）。
3. **工具前提 = 只需要 `psql` 一個 binary**。我由官方來源逐級核實：

   | 級 | 證據 |
   |---|---|
   | runner image 裝 PostgreSQL | `actions/runner-images` → `images/ubuntu/scripts/build/install-postgresql.sh`：`apt-get install postgresql-$toolset_version`（＋ `libpq-dev`）；`images/ubuntu/Ubuntu2404-Readme.md` Databases 段列明 **PostgreSQL 16.16** |
   | server 包帶 client | packages.ubuntu.com/noble `postgresql-16` 依賴清單含 **`postgresql-client-16`** |
   | client 包帶 common | packages.ubuntu.com/noble `postgresql-client-16` 依賴清單含 **`postgresql-client-common (>= 182~)`** |
   | common 包提供 psql | packages.debian.org/bookworm `postgresql-client-common` 檔案清單唯一含 "psql" 嘅路徑 = **`/usr/bin/psql`** |

   → **`psql` 喺 `ubuntu-latest` 係喺 PATH 嘅**（`/usr/bin/psql`），**唔需要額外 step 安裝**。
4. **連線參數全部對得上**：service container `POSTGRES_USER=lemon / POSTGRES_PASSWORD=lemon / POSTGRES_DB=lemon`；測試由 `TEST_DATABASE_URL` 拆出同一組值再以 `POSTGRES_USER/POSTGRES_PASSWORD/POSTGRES_DB` 傳入 wrapper；direct 分支 `export PGPASSWORD="$POSTGRES_PASSWORD"` → TCP scram 認證得通（本地實測過同樣嘅 host/port/user/password 路徑）。
5. **權限對得上**：CI 裡面 `lemon` 係 service container 嘅 superuser（`POSTGRES_USER`），可以 `create role` → wrapper 建 `lt_shell_probe_<uuid>`（+ 設密碼 + `login`）得閒。
6. **授權 SQL 喺 checkout 內**：`docker/runtime-role-grants.sql` 係 repo 檔案 → direct 分支 `psql … < docker/runtime-role-grants.sql` 讀得到；`search_path` 指向測試自己建嘅 `lt_test_<uuid>` schema。
7. **search_path／schema 隔離**：direct 分支 `PGOPTIONS="… -c search_path=$LT_RUNTIME_SCHEMA"`，測試每次用獨立 schema → 唔會污染 CI 嘅 `public`。

**結論：真 CI 嘅 `cargo test --workspace` 會綠。** 唯一「前提」係 `psql` 喺 PATH，而呢個喺 GitHub 官方 `ubuntu-latest` **已滿足**（用官方 runner image）；**冇工具前提缺口**、**冇需要作者加任何 CI step**。

**唯一尾部風險（LOW）**：如果改用 **self-hosted runner** 而該機冇 `psql`，就會紅；此時 `scripts/psql-direct-docker.sh`（新檔）係後備，但它用 `docker run --network host`，喺 Docker Desktop for Mac 唔可靠 → **建議以「真 psql」為主、後備 script 為輔**，並喺 `docker/RUNTIME_ROLE.md` 寫清楚（見 §7 LOW-R5-3）。

---

## 5. 角色／schema 衛生（我前後各查一次）

| 指標 | Round 4 收尾 | 本輪收尾 | 判定 |
|---|---|---|---|
| `pg_roles` 總數 | 18 | **18** | 零新增 |
| `lt_%` 角色 | 3（`lt_app` / `lt_accounting_definer` / `lt_inventory_definer`） | **同樣 3 個** | 只剩刻意保留嗰三個 |
| 本輪自建 probe 角色 | — | **0 個**（`select count(*) … where rolname='lt_r5_probe_unbound'` → 0） | 零殘留 |
| `lt_test_*` schema 殘留 | 62 | **62** | **零增長**（本輪 5+ 次執行、含 1 次故意失敗 → 冇新洩漏；`role_guard` panic 路徑照樣收乾淨） |
| 角色屬性抽查 | `lt_app canlogin=false` | **同樣 `canlogin=false`**（其餘兩個 definer 角色亦 `canlogin=false`，屬預期） | 未被本輪改動 |
| 額外資料庫 / 容器 | — | **0**（`docker ps -a` 冇我自己嘅 container；我只用 `docker exec`／`docker compose exec`，冇 `docker run` 留殘） | 零殘留 |

> `lt_app` 仍然 `canlogin=false`：**係 Round 4 已知現況**（該 volume 早於 R3-1 嘅 `alter role … login` 修正而初始化），**唔係本輪回歸**；`scripts/provision-runtime-role.sh` 對 `LT_RUNTIME_ROLE=lt_app` 執行時會即時改為 `login`（Round 4 已實測過 nologin→canlogin 情境）。

---

## 6. 營運安全抽驗

| 抽驗項 | 結果 |
|---|---|
| `docker-compose.yml` 預設路徑 | `DATABASE_URL` ＋ `LT_MIGRATE_DATABASE_URL` 都係 **owner 憑證**（`postgres://${POSTGRES_USER:-lemon}:${POSTGRES_PASSWORD}@postgres:5432/…`）→ **冇新嘅必要環境變數**（`LT_APP_DB_PASSWORD` 只喺 opt-in 嘅 `docker-compose.runtime-role.yml` 出現，且以 `:?` 明確要求）✔ |
| fresh volume 初始化 | `docker/initdb/01-runtime-role.sh:4-7` 喺 `LT_APP_DB_PASSWORD` 未設時**直接 SKIP exit 0** → 預設（owner）模式嘅新 volume 行為**完全不受影響** ✔ |
| override 路徑 | `DATABASE_URL: postgres://lt_app:${LT_APP_DB_PASSWORD}@…` ＋ `LT_MIGRATE_DATABASE_URL` 仍係 owner → migrate／runtime 分離維持 ✔ |
| `.env` | 本 worktree **根本冇 `.env`**（只有 `.env.example`）；我**冇**建立、修改或刪除任何 `.env` ✔ |
| `docs/**` | 與基線**逐檔相同** → 作者冇改 `docs/**`，我亦冇 ✔ |
| stack 狀態 | `postgres` / `api` / `web` 全部 `running`，`restarts=0`，`started=2026-12-27T17:41Z`（約 10 小時前）→ **全程冇 `docker compose up/down/restart`**，只做過 `exec`（唔影響容器生命週期）✔ |
| `openapi/openapi.json` | 我生成到 `/tmp/r5_openapi_gen.json` 比對，**repo 版未動**（mtime 仍 11:33、238310 bytes）✔ |
| git 操作 | 全程 **冇** `git add/commit/push/stash`、冇刪檔、冇改任何 code ✔ |

---

## 7. 新問題（**全部 LOW**，按協調者規則記入技術債、唔開修正輪）

- **LOW-R5-1｜direct 模式 `POSTGRES_USER`／`POSTGRES_DB` 未設時係 raw shell 錯誤**
  `scripts/provision-runtime-role.sh:22-24,27` 喺 `set -eu` 下引用 `$POSTGRES_USER`／`$POSTGRES_DB`，但**冇**學 `POSTGRES_PASSWORD`（line 15 有 `:?…` friendly message）咁加守衛。實測：`POSTGRES_PASSWORD=dummy` 而 `POSTGRES_USER` 未設 → `line 18: POSTGRES_USER: unbound variable`，**exit 1**、**冇建立任何角色**（probe 角色數 = 0）→ **fail-safe，只係訊息唔友善**。
  **建議**：`scripts/provision-runtime-role.sh` direct 分支加 `: "${POSTGRES_USER:?…}" "${POSTGRES_DB:?…}"`。
- **LOW-R5-2｜本機開發（冇 `CI`、冇 stack）會紅**
  `CI` 未設又冇 `LT_PROVISION_PG_TARGET` 時，測試行 compose 路徑 → 無 stack 就 `service "postgres" is not running`（§3.4 就係咁紅）。訊息清晰（唔會誤判為「測試壞」），但對新開發者唔友善。**建議**：wrapper／測試在「compose stack 不可用但 `TEST_DATABASE_URL` 指向可達主機」時，容許降級 direct（但**唔可以**靜默 skip）。
- **LOW-R5-3｜`scripts/psql-direct-docker.sh` 用 `--network host`**
  喺 Linux 冇問題；喺 **Docker Desktop for Mac**，`--network host` 要額外 opt-in，先前行為唔穩定。CI 唔會用（CI 走真 `psql`）。**建議**：`docker/RUNTIME_ROLE.md` 註明「優先用真 psql；此 script 只係冇 psql 機嘅後備」。
- **LOW-R5-4｜live stack 嘅 `lt_app` 仍係 `canlogin=false`**（既有 volume 早於 R3-1 初始化，非本輪回歸）——建議喺收口時以 `LT_RUNTIME_ROLE=lt_app` 跑一次 wrapper，令 live stack 同新部署一致。
- **LOW-R5-5｜`lt_test_*` schema 洩漏（既有技術債）**：本輪 **零增長**（62 → 62），但洩漏機制本身仍在（成功路徑由 `db.teardown()` 清、panic 路徑由 `role_guard` 清；歷史上被中斷嘅執行會留低）。屬 M00-US-003 已知債，**按既定慣例我冇批量清理**。

---

## 8. 限制與未驗項（如實聲明）

1. **我冇真係喺 GitHub Actions 跑過**（唔會 push／唔會派 workflow）。CI 可綠性 = 「本機 CI 語境模擬（`CI=true` ＋ 零 compose 參與）實測綠」＋「CI 檔案逐行讀碼」＋「runner image 工具鏈由官方來源逐級證實」三項疊加，**唔係**真實 CI run 嘅截圖。
2. **本機冇 `psql` client**（`command -v psql` → 無；無 homebrew／Postgres.app）。direct 模式模擬時我用**自己寫喺 `/tmp` 嘅容器版 psql client**（`docker exec` 入運行中 postgres 容器）頂替 `LT_PROVISION_PSQL`；即係**「真 runner 有 psql」呢條路徑冇喺本機用真 psql 走過**，但 §4 嘅工具鏈證據（`/usr/bin/psql` 由 `postgresql-client-common` 提供）足以支撐該結論。`scripts/psql-direct-docker.sh` 呢條後備路徑**我冇實測**（會 `docker run` 拉 image，喺共享叢集環境唔適合）。
3. **冇重驗 Round 1–3 已被接受嘅項目**（MEDIUM-1…7、L-01…L-06、OP-1、R3-1、角色衛生、shell 測試係真斷言），按協調者指示視為已收；本輪只做「**冇回歸**」嘅抽驗。
4. **全量 `cargo test --workspace` 只跑咗 1 次**（預算 2），其餘係單 binary 針對性執行。
5. **我冇做過真 E2E／瀏覽器驗證**（本輪範圍係 provisioning 與 CI 可綠性）。
6. **`docker compose config` 唔喺本 worktree 直接跑**（本 worktree 冇 `.env`，而 `POSTGRES_PASSWORD`／`LT_JWT_SECRET` 係 `:?` 必填）；我改為**直接讀碼** `docker-compose.yml` / `docker-compose.runtime-role.yml` 核對環境變數與預設路徑（§6）。

---

## 9. 清理聲明

- **已刪除**：本輪全部 `/tmp/r5_*` 暫存（腳本、輸出、openapi 生成檔、psql client wrapper）。
- **零殘留**：自建角色 0、自建 schema 0、自建資料庫 0、自建 container 0；`pg_roles` 18 → 18；`lt_test_*` schema 62 → 62。
- **保留**（按指示）：`lt_app` / `lt_accounting_definer` / `lt_inventory_definer` 三個刻意保留角色、`lemon` 庫既有 62 個 `lt_test_*` 孤兒 schema、`web-admin/dist`。
- **未執行**：`git add/commit/push/stash`、任何檔案刪除、`.env` 改動、`docker compose up/down/restart`、drop `lt_app`、停／重建 stack。
- **唯一寫入**：`reports/M00-US-010-review-round5.md`（＋ `reports/M00-US-010-review.md` 尾段追加），**冇改任何 code／migration／docs／CI／openapi／frontend**。

---

## 10. 判定

| 判準（協調者規則） | 結果 |
|---|---|
| R4-1 真修好（CI 語境可綠、無工具前提缺口） | ✅ CI 語境實測綠；compose 語境實測綠；對照真紅；`psql` 前提由官方來源證實滿足 |
| 123 綠燈不變 | ✅ `cargo test --workspace` → 123 passed / 0 failed / 0 ignored（39 binaries）＋ fmt／clippy／前端 4 項／Redocly／gen-openapi 逐項綠 |
| 營運安全無顛倒風險 | ✅ 預設路徑仍係 owner 憑證、冇新必要變數、fresh volume 初始化不變、`.env`／`docs/**` 未動、stack `restarts=0` 未停未重建 |
| 角色零殘留 | ✅ `pg_roles` 18 → 18、`lt_%` 只剩刻意保留嘅 3 個、自建 probe 角色 0、schema 零增長、panic 路徑照樣清乾淨 |
| 新 LOW | 5 條（LOW-R5-1…5），**唔構成否決** |

**判定：`succeeded`** — 建議協調者**收 US-010**；5 條 LOW 入技術債（LOW-R5-1 / LOW-R5-2 建議併入下一輪清理，LOW-R5-4 可喺收口時一次 `LT_RUNTIME_ROLE=lt_app` 執行解決）。
