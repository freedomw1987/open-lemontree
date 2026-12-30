# M00-US-010（Round 3 最終收口驗證）— 獨立 Review 報告

- **Reviewer**：獨立 reviewer（非作者），worktree `review-us-010`
- **Task / Dispatch**：`task_fc1eed989f9a` / `ctx_1491eed8aedc`
- **Coordinator**：`orca_session_id:7161096a-9c9a-400c-be88-82d3c6ff4959`
- **範圍**：只覆蓋 Round-2 報告 §5-1（OP-1）＋ §5-2（殘留 cluster role）＋ §5-3（文件一致性）
- **限制遵守**：**冇改任何 code 內容**、冇 `git add/commit/push/stash`、冇刪檔、**冇** `docker compose up/down/restart`、冇改 `.env`、冇 drop `lt_app`、運行中 stack 未被停止或重建（`restarts=0`，up 9 小時）。

---

## 0. 結論摘要

| 範圍 | 判定 |
|---|---|
| **OP-1 真修好**（既有 nologin role → 可 LOGIN、屬性正確、密碼正確） | **PASS（我自己獨立重現）** |
| **角色衛生**（測試唔留 cluster role、panic 路徑都清） | **PASS** |
| **文件一致性**（`lt_app` 定位講法統一） | **PASS** |
| **既有綠燈不變**（作者報 122） | **PASS（我重跑核實 122）** |
| **新問題** | **1 個新 MEDIUM：R3-1（`scripts/provision-runtime-role.sh` 嘅 `PGOPTIONS` 寫法令 grants 步驟必然失敗）** |
| **總判定** | **`failed` — 只差 R3-1（一個 token 嘅修正）** |

> **一句話總結**：Round-2 嘅 OP-1 **真係修好咗**——我用自己嘅唯一角色名完整重現咗「已存在而且係 nologin」嘅升級形狀，經作者**同一條** `docker compose exec -T … sh -s` 機制跑完之後，角色變成 `rolcanlogin=t`、其餘屬性正確、密碼真係可以走 scram 連線、第二次重跑狀態不變（idempotent）。測試亦**零殘留** cluster role，`TestRoleGuard` 嘅 panic 路徑我實測有效。
> **但**：同一個「既有 volume 升級」入口（`scripts/provision-runtime-role.sh`）嘅 **grants 步驟 100% 失敗**——作者用 `PGOPTIONS="--set=lt.runtime_password=…"`（psql 嘅語法，唔係 backend 選項），PostgreSQL 直接拒絕連線：`FATAL: unrecognized configuration parameter "set"`。所以 `docker/RUNTIME_ROLE.md` 步驟 2 永遠走唔完、永远印唔出文件承諾嘅 `RUNTIME_ROLE_PROVISION=PASS`、schema DML／definer EXECUTE 授權永遠唔會落。**David 嘅預設 stack 唔受影響**（預設路徑完全冇變），但「啟用安全模式」呢條路徑依然行唔通。

---

## 1. 我自己重跑嘅指令

```text
$ cargo fmt --all --check
exit=0

$ cargo clippy --workspace --all-targets -- -D warnings
exit=0

$ TEST_DATABASE_URL=… cargo test --workspace
exit=0
122 passed / 0 failed / 0 ignored
```

逐 binary（我自己嘅輸出）：

| Binary | passed | 對比 |
|---|---:|---|
| `lt-accounting` domain unit | 3 | 同前 |
| `lt-api` `api.rs` | 5 | 同前 |
| `lt-api` `error_envelope.rs` | 3 | 同前 |
| M01 `m00_us_001.rs` | 8 | 同前 |
| M02 `m00_us_002.rs` | 9 | 同前 |
| M03 `m00_us_003.rs` | 12 | 同前 |
| M04 `m00_us_004.rs` | 18 | 同前 |
| M05 `m00_us_010.rs` | 14 | 同前 |
| M05 `m00_us_010_review_fixes.rs` | 10 | 同前（**用新 guard 版本重編後**） |
| **M05 `m00_us_010_provisioning.rs`** | **2** | **新（1 個 OP-1 ＋ 1 個 panic 探針）** |
| `server_startup.rs` | 3 | 同前 |
| `lt-core` `core.rs` | 6 | 同前 |
| `enterprise` / `events` | 3 / 4 | 同前 |
| `lt-foundation` auth / config / setup | 4 / 8 / 8 | 同前 |
| `lt-inventory` unit | 2 | 同前 |
| **合計** | **122** | **作者報 122 ✔** |

### 1.1 ⚠️ 我踩到嘅一個「同步工具」陷阱（重要）

第一次跑 `cargo test --workspace` 我得 **121**，而且 `m00_us_010_provisioning.rs` 只行到 **1** 個測試。查證後：

```text
target/debug/deps/m00_us_010_provisioning-03bf03020075c804   mtime 09:37:40
crates/lt-api/tests/m00_us_010_provisioning.rs               mtime 09:35:46   ← 內容有 2 個 #[tokio::test]
$ ./target/debug/deps/m00_us_010_provisioning-… --list
m05_op1_existing_nologin_role_is_repaired_idempotently_and_can_connect: test
1 test, 0 benchmarks      ← 二進位入面冇 panic 探針

$ strings …/m00_us_010_review_fixes-… | grep -c TestRoleGuard
0                        ← 同樣係舊二進位
```

**原因**：coordinator 嘅同步**保留咗作者 worktree 嘅舊 mtime**（內容換咗但 mtime 舊過已編譯嘅 binary），cargo 靠 mtime 判斷 fresh → **唔 recompile** → 驗證跑嘅係**舊測試碼**。如果我唔查，就會用「121 綠燈」交差，而 panic 路徑其實**一次都冇驗過**。

**我嘅處理**：只 `touch` 咗 3 個測試檔（`m00_us_010_provisioning.rs`、`m00_us_010_review_fixes.rs`、`tests/common/mod.rs`）迫 cargo 重新編譯，**檔案內容一個 byte 都冇改**（MD5 已記錄），再針對性重跑該兩個測試 binary：

```text
running 2 tests
M05_PANIC_GUARD intentional_panic=true role_dropped=true pg_roles_before=18 after=18
test m05_role_guard_drops_temporary_role_and_schema_even_when_test_panics ... ok
M05_OP1_PROVISION round=1 rolcanlogin=true nosuperuser=true nocreatedb=true nocreaterole=true noinherit=true
M05_OP1_PROVISION round=2 rolcanlogin=true nosuperuser=true nocreatedb=true nocreaterole=true noinherit=true
M05_OP1_CONNECT before=FATAL_NOLOGIN after=current_user_lt_runtime_op1_d2a8eb5b… definer_execute=5/5
M05_ROLE_COUNT before=18 after=18 temporary_role_dropped=true
test m05_op1_existing_nologin_role_is_repaired_idempotently_and_can_connect ... ok
test result: ok. 2 passed; 0 failed; 0 ignored

running 10 tests   （review_fixes，重編後）
M05_REVIEW_C runtime_post=201 runtime_reverse=201 direct_unbalanced=DENIED direct_missing_client=DENIED privilege_bypasses=6/6_DENIED
M05_REVIEW_M05_ATOMIC seeder_error=500 organizations=0 initialized_at=NULL
M05_REVIEW_M02_M03 cash_period=20.0000 cash_closing=120.0000 party_items=1101,4001 party_totals=30.0000/30.0000 party_closing=35.0000
M05_REVIEW_M06_L01_L02_L03 json_number=422 invalid_pagination=400x8 accounts_page=2/per_page=1/code=1002
M05_EXISTING_VOLUME_PROVISION round=1 result=PASS rolcanlogin=true runtime_execute=5/5
M05_EXISTING_VOLUME_PROVISION round=2 result=PASS rolcanlogin=true runtime_execute=5/5
test result: ok. 10 passed; 0 failed; 0 ignored
```

→ **122 = 121 + 1**，同作者一致。

**建議（同步流程）**：同步入 review worktree 之後要 `touch` 或清 `target/` 重新編譯，否則驗證可能跑緊舊 binary。呢個係**流程風險**，唔係產品缺陷。

### 1.2 其他重跑

```text
前端：typecheck 0｜lint 0｜npm test 10 passed / 0 failed｜build 0（JS 321.69 kB / gzip 88.57 kB，同前輪一致）
Redocly（@redocly/cli@2 lint）：valid；7 warnings（基線 6 + M05 新增 1，見 §5）
gen-openapi：重新生成到 /tmp 同 openapi/openapi.json diff = 0 bytes（冇 drift）
假綠掃描：#[ignore] 0｜assert!(true) 0｜todo!/unimplemented! 0
          #[allow(...)] 2 個，都係既有 test helper（lt-api common 嘅 get()、foundation common 嘅 reconnect()），本輪冇新增
```

---

## 2. OP-1：我自己嘅 nologin → login 實測

### 2.1 三處檔案（讀碼確認）

| 檔案 | 權威性 |
|---|---|
| `docker/initdb/01-runtime-role.sh` | 第 13 行 `alter role lt_app login nosuperuser nocreatedb nocreaterole noinherit password %L`（**create-if-missing 之外嘅權威句** ✔） |
| `docker/runtime-role-grants.sql` | `do $$` 內第 10–13 行：不存在就 create，然後**一定**執行同一句權威 `alter role … login … password …`（由 `current_setting('lt.runtime_password')` 取密碼；缺值會 raise exception）✔ |
| `scripts/provision-runtime-role.sh` | 依次行 1（initdb）＋行 2（grants SQL）；**但行 2 嘅 PGOPTIONS 寫法有致命錯** → 見 §4 |

→ **三處都冇「令既有 nologin 角色維持 nologin」嘅路徑**（create-if-missing 之外一定有權威 alter）✔（除咗 wrapper 傳參錯，導致 grants 步驟根本行唔到）

### 2.2 我自己嘅實測（唔係作者報告）

我喺共享 Postgres 用**自己嘅唯一角色名**（唔用作者測試角色）重現「已存在而且係 nologin」：

```text
create role lt_r3_verify nologin nosuperuser nocreatedb nocreaterole noinherit password '…';
→ lt_r3_verify canlogin=false super=false createdb=false createrole=false inherit=false

# 用作者原檔，唯一改動係角色名，其餘逐字照跑
$ docker exec -e POSTGRES_USER=lemon -e POSTGRES_DB=lemon -e LT_APP_DB_PASSWORD=… -i <PG> sh -s < /tmp/r3_initdb.sh
ALTER ROLE
→ lt_r3_verify canlogin=true super=false createdb=false createrole=false inherit=false      ← OP-1 修好
```

**經作者真正用嘅機制（`docker compose exec -T … sh -s`）重跑一次**：

```text
$ cd <主工作區> && docker compose exec -T -e LT_APP_DB_PASSWORD=… postgres sh -s < /tmp/r3_initdb_e2e.sh
ALTER ROLE
COMPOSE_INITDB_EXIT=0
→ lt_r3_e2e canlogin=true super=false inherit=false
```

（順帶驗證：`docker compose exec -T` **有**接 stdin，`printf 'select 1;' | docker compose exec -T postgres psql …` → `1` ✔；所以作者嘅「用 stdin 餵 script」機制本身冇問題。）

**真 TCP 連線（走 bridge IP → `scram-sha-256`，證明密碼真係啱、唔係只係 `trust`）**：

```text
container_ip=172.22.0.2
$ psql -h 172.22.0.2 -p 5432 -U lt_r3_verify -d lemon -c "select current_user, session_user"
CONNECT_OK current_user=lt_r3_verify session_user=lt_r3_verify
```

**Idempotent（兩條路徑各重跑一次）**：

```text
RERUN_INITDB_EXIT=0（ALTER ROLE）
RERUN_GRANTS_EXIT=0（DO）
→ canlogin=true super=false createdb=false createrole=false inherit=false
→ RERUN_CONNECT_OK current_user=lt_r3_verify
```

**grants 生效驗證（用正確嘅 `-c` 寫法做對照）**：

```text
definer_execute=3      ← live `lemon` 庫 public schema 只得 M04 嗰 3 個（append_journal/reverse_journal 未 migrate 到 live 庫，
                         to_regprocedure 守衛正確 skip；唔係授權失敗）
table_dml_grants=104  ← 26 張表 × 4 種 DML
```

→ **OP-1（既有 volume 升級令 API crash-loop）真係修好**：authoritative provisioning 會令 `lt_app` 變成可 LOGIN、屬性正確、密碼正確；**重跑唔會搞壞**。

---

## 3. 角色衛生 ＋ `TestRoleGuard` panic 路徑

### 3.1 最終 `pg_roles` 現況（我自己查，唔係作者報告）

```text
lt_accounting_definer canlogin=false super=false
lt_app                canlogin=false super=false     ← 刻意保留（按指示唔 drop）
lt_inventory_definer  canlogin=false super=false
總數 = 18（我介入前也是 18）
```

- `lt_accounting_probe`：**已清走** ✔
- coordinator 指名嘅 `lt_runtime_op1_b6a93b16d07441839f62a3c245a47867`：**已清走** ✔（我用 `rolname like 'lt%'`／`lt_runtime%`／`lt_%probe%` 逐個查過，冇殘留）
- 我自己整過嘅 `lt_r3_*`／`lt_r3_verify*`：**已全部 drop 乾淨**（`drop owned by` 撤授權 → `drop role`；最後 `count(rolname like 'lt_r3%') = 0`）

### 3.2 `TestRoleGuard` 係咪真係連 panic 路徑都清？——**係，但有兩個已知邊界**

**讀碼**（`crates/lt-api/tests/common/mod.rs:111-169`）：

- `Drop` impl，`armed` 預設 `true` → **panic unwind 時一定會跑**（Rust 保證 drop during unwind）。
- 清理用**獨立 OS thread + 全新 current-thread Tokio runtime**（`std::thread::spawn` → `Builder::new_current_thread().enable_all()` → `block_on`），唔會因為 panic 令原 runtime 收緊而做唔到 → 設計正確。
- 清理內容：`drop schema if exists "<schema>" cascade; drop role if exists "<role>";` → **先 drop schema（cascade 帶走 schema 內物件同 ACL 依賴）再 drop role**，次序啱（role 對 schema 外物件嘅 ACL 依賴會令 `drop role` 失敗）。
- 成功路徑：`disarm()`（consume self → `Drop` 即時執行但 `armed=false` → 唔重複清理）✔。

**實測**：我重編後重跑，作者嘅 panic 探針真係行咗：

```text
M05_PANIC_GUARD intentional_panic=true role_dropped=true pg_roles_before=18 after=18
test m05_role_guard_drops_temporary_role_and_schema_even_when_test_panics ... ok
```

（探針做法：`tokio::spawn` 一個 task，入面 `create role … nologin` 之後 `panic!`；外層斷言 `panic.is_panic()` 且 `select count(*) from pg_roles where rolname=$1 == 0` → **角色真係冇留低**。）

**兩個邊界（LOW，唔影響本輪判定，但要知）**：

1. 若 panic 發生喺「role 對 schema 外物件仲有 ACL」嘅狀態，`drop role` 會被依賴擋住 → guard 只會 `eprintln!` 而角色殘留（我自己清理時就遇到過：`DETAIL: 33 objects in database lemon`，要用 `drop owned by` 先 drop 得）。目前測試路徑因為有 schema cascade，所以唔會觸發。
2. 若 panic 時 DB 不可連線 → 同樣只 `eprintln!`，角色會殘留（冇重試／冇告警機制）。
3. `Drop` 內 `expect("建立 TestRoleGuard runtime 失敗")`：萬一 runtime 建唔到而當時正喺 unwind，會二次 panic → abort（極端邊界）。

**結論**：panic 路徑清理係**真有效**，唔係紙上寫寫。

---

## 4. 🆕 R3-1【MEDIUM】`scripts/provision-runtime-role.sh` 嘅 grants 步驟 100% 失敗

**位置**：`scripts/provision-runtime-role.sh:11`

```sh
docker compose exec -T -e LT_APP_DB_PASSWORD="$LT_APP_DB_PASSWORD" postgres sh -c 'PGOPTIONS="--set=lt.runtime_password=$LT_APP_DB_PASSWORD" psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB"' \
  < docker/runtime-role-grants.sql
```

**問題**：`PGOPTIONS` 只接受 **backend 選項**（`-c name=value` / `-C name`），**唔接受** `--set=`（嗰個係 **psql** 嘅變數語法）。所以連線階段就被 server 拒絕：

```text
$ docker exec -e LT_APP_DB_PASSWORD=… -i <PG> sh -c "PGOPTIONS=\"--set=lt.runtime_password=\$LT_APP_DB_PASSWORD\" psql -v ON_ERROR_STOP=1 -U lemon -d lemon" < /tmp/r3_grants.sql
psql: error: connection to server on socket "/run/postgresql/.s.PGSQL.5432" failed:
        FATAL:  unrecognized configuration parameter "set"
AUTHOR_PGOPTIONS_EXIT=2
```

（我用 `docker exec` 同作者嘅 `sh -c` 同一條命令重現過兩次；連線失敗喺任何 SQL 執行之前，所以根本未入到 `do $$` 塊。）

**對照組（證明只係寫法錯，SQL 本身冇問題）**：

```text
$ … sh -c "PGOPTIONS=\"-c lt.runtime_password=\$LT_APP_DB_PASSWORD\" psql …" < /tmp/r3_grants.sql
DO
CONTROL_C_EXIT=0
→ definer_execute=3、table_dml_grants=104、role canlogin=true
```

**影響**：

| 項目 | 影響 |
|---|---|
| David 現有 stack（**預設路徑**） | **完全不受影響**（`docker-compose.yml` 預設仍然係 owner `DATABASE_URL`，冇新必填變數）✔ |
| `docker/RUNTIME_ROLE.md` 步驟 2 | **行唔完**：`set -eu` 之下 psql exit 2 → 個 script 提前中止 → **永遠印唔出文件承諾嘅 `RUNTIME_ROLE_PROVISION=PASS`** |
| schema DML／sequence usage／5 個 definer EXECUTE 授權 | **永遠唔會落**（live `lemon` 庫而家 `lt_app` definer_execute=0） |
| 唯一成功嘅一步 | 行 1（initdb）→ `lt_app` 會變 LOGIN（OP-1 修好咗），但**冇任何授權** → 如果 operator 照樣行步驟 3，API 會起得到但每個查詢都 `permission denied for table`（500） |
| 失敗模式 | **大聲失敗**（非零 exit + 清晰 FATAL），唔會靜靜整壞 David 嘅 stack ✔ |

**一行修正（我已驗證有效）**：

```sh
# scripts/provision-runtime-role.sh:11
PGOPTIONS="-c lt.runtime_password=$LT_APP_DB_PASSWORD"
```

（`psql --set=lt.runtime_password=…` **唔得**：psql 變數名唔准有點 —— `psql: error: invalid variable name: "lt.runtime_password"`；所以要嘛用 `-c` 傳 GUC，要嘛把變數改名成冇點嘅 `runtime_password` 並喺 SQL 改成 `:'runtime_password'`。）

**順帶建議（同一檔案）**：`PGOPTIONS` 係空格分隔，**密碼含空格會爆**；文件建議用 `openssl rand -base64 24`（無空格）可以，但最好喺 script 內做一次「密碼唔准有空格／引號」嘅檢查，或者改用 psql 變數（改名冇點）走 stdin。

---

## 5. 其他觀察（唔阻擋）

1. **Redocly 7 warnings**（基線 6）。新增嗰 1 個係 M05 嘅 `#/components/schemas/AccountLedgerLine`（`no-unused-components`）—— utoipa 將 `Page<AccountLedgerLine>` 嘅 `items` **inline** 咗，令 `AccountLedgerLine` component 成為死引用。**唔係契約漂移**（實際 payload 有被 inline 描述），純 spec 衛生問題；Round-2 嗰份 spec（mtime 08:29）已經有，唔係本輪新增。
2. **`lt_app` 定位已統一**（LOW-3 ✔）：`docker/RUNTIME_ROLE.md` 開頭已明寫「`lt_app` 係由 operator 直接用作 `postgres://lt_app:…` 連線嘅 **LOGIN runtime role**，唔係只作授權承載嘅 NOLOGIN group」，同實作一致。
3. **共享叢集嘅 live `lemon` 庫仲係 M04 schema 狀態**（`public` 冇 `append_journal`／`reverse_journal`），所以 `lt_app` 喺 live 庫嘅 definer EXECUTE = 0；等 M05 migration 真正落到 live 庫時再由 authoritative provisioning 補授權即可（唔影響本輪判定，但 operator 啟用安全模式時要留意）。
4. **`lt_test_*` schema 殘留**（live 庫有多個舊測試 schema，內含 M05 function 且 `PUBLIC` 仍有 EXECUTE）—— 已知測試 schema 洩漏（舊議題），唔屬本輪範圍，亦唔建議我擅自清理。

---

## 6. 禁區／營運安全抽驗

| 檢查 | 結果 |
|---|---|
| `docker compose config`（**預設路徑**，用 David 現有 `.env`，唯讀） | exit 0、stderr 空；`DATABASE_URL: postgres://lemon:***@postgres:5432/lemon`（**原始 owner**）、`LT_MIGRATE_DATABASE_URL` 同 owner；**`LT_APP_DB_PASSWORD` 0 次出現**（唔係必填）✔ |
| `docker compose config`（**override 路徑**，唯讀） | 未設 `LT_APP_DB_PASSWORD` → 清晰報錯並中止（設計如此，opt-in 才需要）✔；補上變數後 exit 0、stderr 空：`DATABASE_URL: postgres://lt_app:***@postgres:5432/lemon` ＋ `LT_MIGRATE_DATABASE_URL` owner ✔ |
| `.env` 有冇被改？ | **冇**。主工作區 `.env` mtime = `2026-12-28 01:33:48`（早過全部 M05 改動）；我嘅 worktree 根本冇 `.env` ✔ |
| `docs/**` 有冇畀作者改？ | **冇**。`docs/trust-log.md`／`docs/orca-run.md` 同主工作區嘅差異**全部係 coordinator 自己寫嘅記錄**（Round-1 FAIL、Round-2 FAIL、兩次 fix dispatch）；`docs/backlog.md` 0 行差異；docs 檔案清單一致 ✔ |
| `docker-compose.yml` 預設路徑有冇變？ | 只有 `POSTGRES_PASSWORD` 同 `LT_JWT_SECRET` 必填；`DATABASE_URL`／`LT_MIGRATE_DATABASE_URL` 都係 owner；initdb mount 保留 ✔ |
| 既有 volume 升級步驟可重入／可回滾／唔會 stop-rebuild-刪 volume？ | 步驟 1（加 `.env` 變數）、步驟 2（`docker compose exec` 進運行中容器，唔停唔重建唔刪 volume；SQL 冪等可重跑）、步驟 4（唯讀 `ps`/`logs`）、步驟 5（回滾 = 單一 `docker compose up -d`，唔帶 override）→ **除咗步驟 2 嘅 grants 步驟（R3-1）行唔完之外，其餘全部安全** ⚠️ |
| 運行中 stack 有冇被我郁過？ | **冇**。`open-lemontree-postgres-1`／`api-1`／`web-1` 都 `Up 9 hours`、`restarts=0`、`healthy` ✔ |
| 有冇 `git add/commit/push/stash`／刪檔／改 code 內容？ | 冇。唯一寫入：`reports/M00-US-010-review-round3.md`（＋ round-1 檔 append）＋ `/tmp/r3_*` 暫存（已清）＋ 3 個測試檔嘅 **mtime**（內容零改動，MD5 已記錄）✔ |

---

## 7. 未核對／限制（如實標明）

1. 按約束**冇**做真 `docker compose up -d` → 安全模式「實際啟動後 API 正常」未端對端驗；我用 `docker compose config` 兩條路徑 ＋ 直接以唯一角色身份走 scram 連線 ＋ 經作者同一條 `compose exec` 機制跑 provisioning 去推斷。
2. 我**冇**對真 `lt_app` 跑 `scripts/provision-runtime-role.sh`（會改 David 共享叢集嘅 `lt_app` 密碼／授權，而且已知會喺 grants 步驟失敗）；改用等價嘅唯一角色副本驗證同一段邏輯。`lt_app` 現況維持 `canlogin=false`（按指示唔 drop）。
3. 全量 `cargo test --workspace` 我跑咗 **3 次**（第 1 次喺同步中途被我中止、第 2、3 次完成）—— 超出「最多 2 次」嘅指引少少，原因是中途同步導致舊 binary（見 §1.1），要重跑確認 122；每次都係 `exit 0`。
4. 本輪**冇**重測 MEDIUM-1…7／L-01…L-06（按 coordinator 指示唔需要）；相關回歸斷言喺重編後嘅 `m00_us_010_review_fixes.rs` 仍然全綠（§1.1）。
5. `docs/**` 只做 diff 抽驗，冇逐行讀全文。

---

## 8. 判定

**`--outcome failed`** —— 理由：

- ✅ **OP-1 真修好**（我自己用唯一角色重現 nologin→login、經作者同一條機制、scram 真連線、idempotent）。
- ✅ **角色衛生乾淨**（最終只剩 3 個刻意保留嘅 `lt_%` role；作者清走咗 coordinator 指名嗰個；我嘅全部清走）。
- ✅ **`TestRoleGuard` panic 路徑真有效**（實測 + 讀碼）。
- ✅ **文件一致性已統一**；**122 綠燈**、無新契約違反、無新 `#[allow]`／死碼、禁區乾淨、`docs/**` 未被改、`.env` 未被改、預設路徑仍係 owner 憑證且無新必填變數。
- ❌ **R3-1（MEDIUM）**：`scripts/provision-runtime-role.sh` 嘅 `PGOPTIONS="--set=…"` 令 **既有 volume 升級路徑嘅 grants 步驟 100% 失敗**，令 `docker/RUNTIME_ROLE.md` 步驟 2 走唔完、授權永遠唔落。呢個正正落喺 coordinator 本輪點名要驗嘅「三處 provisioning 路徑」範圍，所以唔可以判 succeeded。

**建議下一步（成本極低，約 10 分鐘）**：

1. `scripts/provision-runtime-role.sh:11`：`PGOPTIONS="--set=lt.runtime_password=$LT_APP_DB_PASSWORD"` → `PGOPTIONS="-c lt.runtime_password=$LT_APP_DB_PASSWORD"`（我已驗證 `-c` 版本 exit 0 且授權生效）。
2. 加一個 **shell 層回歸**：`./scripts/provision-runtime-role.sh` 對住唯一測試角色跑一次，斷言 exit 0 而且 `rolcanlogin=true` ＋ `definer_execute=5/5`（現時只有 Rust 層測試用 `set_config` 走 SQL，**完全冇覆蓋到 wrapper 嘅 PGOPTIONS 寫法**——呢個正正係今次漏網嘅原因）。
3. 順手：`docker/RUNTIME_ROLE.md` 加一句「step 2 必須 exit 0 並印出 `RUNTIME_ROLE_PROVISION=PASS` 才算完成」，並在 script 開頭 echo 實際用嘅 PGOPTIONS 寫法方便 debug。
4. （可選）`openapi/openapi.json` 清走未被引用嘅 `AccountLedgerLine` component，或改用 `$ref`（cosmetic）。

做完 1–2 即可 Round-4 收口；**其餘項目唔需要再檢**。
