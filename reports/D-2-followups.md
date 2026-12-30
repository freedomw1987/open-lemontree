# D-2 follow-ups — F-1／F-4 修復與回歸證據

日期：2026-12-29  
範圍：只處理 `reports/D-2-review.md` 嘅非阻斷 findings；冇改返舊 blanket grant，冇改既有 migration。

## 0. 結果

- **F-1 已修**：採用方案①，provisioning 只向 runtime 授 `_sqlx_migrations` 嘅 `SELECT`；真 `lt_app`（`NOSUPERUSER`）實跑 HTTP `/health` 得 **200**，回報 `applied_migrations: 1`，健康檢查時段 PostgreSQL log 嘅 `permission denied` 數目係 **0**。`INSERT`／`UPDATE`／`DELETE` 全部仍被 ACL 拒絕。
- **F-4 已修**：shell provisioning 測試唔再有 compose fallback；一定要有明確 `TEST_DATABASE_URL`，可再用 `LT_PROVISION_PG_TARGET` 覆寫 host/port。無 target 時喺建立 DB pool 前 fail-fast；CI 已提供 `TEST_DATABASE_URL`，所以會直連 CI PostgreSQL，唔係 silent skip。
- **F-5 已補文檔**：披露 `users`／`employee_roles`／`role_permissions` 同 `outbox_events` 嘅直接寫入面及風險。
- **F-6 已補測試註解**：講清 migration-only 唔係舊 blanket 嘅真正 before；冇加舊 blanket 回灌情境。
- **F-2／F-3 冇做行為改造**：屬 pre-existing 設計取捨，已喺 `docker/RUNTIME_ROLE.md` 如實保留；受控函式／事件驗證改造應另開 task。
- 最終回歸：**CE 233 passed／0 failed、EE 188 passed／0 failed**，fmt／clippy／OpenAPI／Redocly／前端 25 tests 全綠。

## 1. 隔離環境與紀律

- 自起 PostgreSQL 16 容器 `d2follow-pg`，只綁定 `127.0.0.1:55445`；owner `lemon`，runtime 係真 `lt_app` LOGIN role。
- 測試統一使用 `TEST_DATABASE_URL=postgres://lemon:lemon@127.0.0.1:55445/lemon`；shell 測試另設 `LT_PROVISION_PG_TARGET=127.0.0.1:55445`。
- 本機冇 `psql`，所以 `/tmp/d2follow-psql.sh` 只將 direct psql 參數轉去上述隔離容器；冇經 compose。
- 對 live `open-lemontree-postgres-1` 只做 role／schema 數目及名稱嘅 read-only 對照；**冇跑根 `docker compose`**。
- 隔離容器已移除；輔助檔只放 `/tmp`。
- 全量 `cargo test --workspace` 同 `cargo test -p lt-api --features ee` **各跑 1 次**；冇指令超過 10 分鐘；冇 `git add`／`commit`／`push`／`stash`，冇刪 repo 檔。

## 2. F-1 — `/health` 唯讀 migration ledger

### 2.1 點解揀 `SELECT` grant，同安全性

`health()` 只需要成功 migration 數。`_sqlx_migrations` 係 SQLx 自己嘅部署 metadata（版本、描述、checksum、執行時間、成功狀態），唔含業務資料或認證 secret。喺 `docker/runtime-role-grants.sql` 加嘅係**單表、單一 `SELECT`**：

```sql
if to_regclass(format('%I._sqlx_migrations',current_schema())) is not null then
    execute format('grant select on table %I._sqlx_migrations to %I',current_schema(),v_role);
end if;
```

前置 `REVOKE ALL` 仍然先清走舊 blanket，所以 runtime 唔會保留任何 ledger 寫入權。各 module 嘅 `*_schema_migrations`、`plugin_secrets`、`audit_context_secrets` 等仍然零 table grant。咁做保留原有 `/health` 資訊契約，唔需要將 owner pool 暴露畀健康路由，亦唔使將權限錯誤當正常情況吞掉。

### 2.2 TDD 紅 → 綠

先喺 `crates/lt-api/tests/d2_least_privilege.rs` 加 `has_table_privilege`、三種寫入拒絕及 runtime `/health` 探針。未加 grant 時實紅：

```text
D2_AB_MIGRATION_ONLY plugin_secrets=ERROR: ... permission denied for table plugin_secrets ...
thread 'd2_provisioning_revokes_blanket_grants_and_preserves_six_module_paths' panicked:
health() 需要唯讀 migration ledger；寫入權限仍須全拒
test result: FAILED. 0 passed; 1 failed
```

加 grant 後同一測試：

```text
D2_LEDGER_PRIV SELECT=true INSERT=false UPDATE=false DELETE=false
D2_RUNTIME_GUARD sql=insert into _sqlx_migrations(version) values(-1) ERROR: ... permission denied for table _sqlx_migrations ...
D2_RUNTIME_GUARD sql=update _sqlx_migrations set success=false ERROR: ... permission denied for table _sqlx_migrations ...
D2_RUNTIME_GUARD sql=delete from _sqlx_migrations ERROR: ... permission denied for table _sqlx_migrations ...
D2_RUNTIME_HEALTH status=200 body={"database":{"applied_migrations":1,"latency_ms":0,"status":"ok"},"status":"ok","version":"0.1.0"}
test result: ok. 1 passed; 0 failed; 0 ignored
```

### 2.3 真非 superuser 實跑 HTTP `/health`

先以 owner 套用全部 migrations，再對 `public` 跑 provisioning，最後用 `DATABASE_URL=postgres://lt_app:…@127.0.0.1:55445/lemon` 啟動真正 `lt-server`；`LT_MIGRATE_DATABASE_URL` 仍指向 owner。

Role 與 `has_table_privilege` 實際輸出：

```text
 rolname | rolsuper | rolcreaterole | rolcreatedb | rolcanlogin
---------+----------+---------------+-------------+-------------
 lt_app  | f        | f             | f           | t

 select_allowed | insert_allowed | update_allowed | delete_allowed
----------------+----------------+----------------+----------------
 t              | f              | f              | f
```

實際 HTTP 回應：

```text
HTTP/1.1 200 OK
content-type: application/json

{"status":"ok","version":"0.1.0","database":{"status":"ok","latency_ms":1,"applied_migrations":1}}
```

PostgreSQL `log_statement=all` 喺健康檢查時段見到正常查詢，而 `permission denied` count = **0**：

```text
LOG:  execute sqlx_s_1: select 1
LOG:  execute sqlx_s_1: select count(*) from _sqlx_migrations where success
```

### 2.4 真 `lt_app` 寫入仍全拒

以 `lt_app` SCRAM 連線逐句實跑，三句都回真 ERROR；psql 以非零結束：

```text
ERROR:  permission denied for table _sqlx_migrations
ERROR:  permission denied for table _sqlx_migrations
ERROR:  permission denied for table _sqlx_migrations
```

owner 其後核對 ledger `count(*)` 仍係 **1**，冇被改。

## 3. F-4 — 測試必須有明確 target

### 3.1 改動

`crates/lt-api/tests/m00_us_010_shell_provisioning.rs` 而家：

1. 冇 `TEST_DATABASE_URL` 即刻具名 panic，唔會先連 DB 或執行 script；
2. `TEST_DATABASE_URL` 嘅 host/port 本身就係明確 direct target；
3. 非空 `LT_PROVISION_PG_TARGET` 可覆寫 host/port；
4. 無條件將 direct target 傳畀 provisioning script，**移除 `CI` 缺失時嘅 compose fallback**。

CI `.github/workflows/ci.yml` 已有 `TEST_DATABASE_URL: postgres://lemon:lemon@localhost:5432/lemon`，所以 CI 會正常 direct run，唔使改 workflow，亦唔會 silent skip。

### 3.2 無 target：fail-fast，且證明冇叫 docker

實跑時同時移除 `TEST_DATABASE_URL`、`LT_PROVISION_PG_TARGET`、`CI`，並將 `PATH` 最前面換成會記錄任何調用嘅 docker shim：

```text
必須明確設定 TEST_DATABASE_URL（可另設 LT_PROVISION_PG_TARGET 覆寫 host:port）；此測試唔准喺冇 target 時 fallback 到 docker compose／live stack
test result: FAILED. 0 passed; 1 failed; 0 ignored
```

結果係預期嘅測試隔離 fail-fast（exit 101）；**docker shim invoked = NO**，marker 檔冇出現，證明未進入 compose／docker 路徑。

### 3.3 有 target：正常跑，live 對照零差異

隔離 target 實跑：

```text
RUNTIME_ROLE_PROVISION=START mode=DIRECT host=127.0.0.1 port=55445 role=lt_shell_probe_… schema=lt_test_…
RUNTIME_ROLE_BOOTSTRAP=DIRECT host=127.0.0.1 port=55445
RUNTIME_ROLE_PROVISION=PASS role=lt_shell_probe_… schema=lt_test_…
M05_SHELL_GRANTS existing_nologin=false … table_dml_grants=85 below_blanket=228 secret_table_grants=0 …
M05_SHELL_GRANTS existing_nologin=true  … table_dml_grants=85 below_blanket=228 secret_table_grants=0 …
M05_SHELL_ROLE_COUNT before=22 after=22
test result: ok. 1 passed; 0 failed; 0 ignored
```

同一 controlled run 嘅 live read-only 對照（`shell probe roles | lt_test schemas`）：

```text
live before = 3|368
live after  = 3|368
```

即 shell role 同 test schema 數目都冇變。live stack 同時有其他 agent 使用，所以全量測試期間曾見外部新增 schema；額外核對 live 同我隔離 DB 嘅 schema UUID **交集 = 0**，shell role 數亦維持 3，冇將共享總數變化誤當本測試效果。

## 4. 其餘 LOW／INFO

| Finding | 處理 | 殘餘 |
|---|---|---|
| F-2 outbox 可偽造事件 | 喺 runtime 文檔新增「Runtime 直接寫入面」披露 | 事件類型／業務單據 trigger 驗證另開 task |
| F-3 身份表可改密／提權 | 同上文檔披露 `users.role`／`is_super_admin`／`password_hash`、`employee_roles`、`role_permissions` | 受控函式／欄位級收窄另開 task |
| F-5 文檔只講讀面 | **已修** | 無新增代碼風險 |
| F-6 A/B 註解唔貼切 | **已補註解** | 未加「回灌舊 blanket」測試段；現有 shell 測試仍禁止 blanket |
| R-1／R-2 舊 blanket migration／舊 volume | 冇改既有 migration；原有升級文檔仍要求重跑 provisioning | 殘餘風險如實保留 |

## 5. 全量驗證

| 檢查 | 結果 |
|---|---|
| `cargo fmt --all --check` | PASS |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASS，零 warning |
| `cargo test --workspace` | **233 passed / 0 failed / 0 ignored**，baseline 233 無跌 |
| `cargo test -p lt-api --features ee` | **188 passed / 0 failed / 0 ignored**，baseline 188 無跌 |
| `cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json` | PASS；重生前後 `cmp` byte diff 0 |
| `npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json` | PASS：`validated in 148ms` |
| `web-admin`: `npm ci` → typecheck → lint → `npm test` | 全部 PASS；**25/25**，0 skipped／0 failed |

### 5.1 CE 逐 binary（48 個，含 0-test binary）

```text
  0 src/lib.rs (lt-core)                 3 tests/domain.rs
  0 src/lib.rs (lt-api)                  0 src/bin/gen_openapi.rs
  0 src/bin/server.rs                    5 tests/api.rs
  1 tests/d2_least_privilege.rs          3 tests/error_envelope.rs
  8 tests/m00_us_001.rs                  9 tests/m00_us_002.rs
 12 tests/m00_us_003.rs                 18 tests/m00_us_004.rs
 20 tests/m00_us_005a.rs                18 tests/m00_us_005a_review.rs
 18 tests/m00_us_006.rs                  1 tests/m00_us_006_review_fixes.rs
 18 tests/m00_us_007.rs                  1 tests/m00_us_007_dispatcher_startup.rs
  0 tests/m00_us_008.rs                  1 tests/m00_us_008_ce.rs
  6 tests/m00_us_008_hardening.rs       14 tests/m00_us_010.rs
  2 tests/m00_us_010_provisioning.rs    10 tests/m00_us_010_review_fixes.rs
  1 tests/m00_us_010_shell_provisioning.rs
  8 tests/m00_us_011.rs                  4 tests/m00_us_011_review_fixes.rs
  0 tests/role_guard.rs                  3 tests/server_startup.rs
  0 src/lib.rs (lt-catalog)              3 tests/csv_io.rs
  0 src/lib.rs (lt-enterprise)           6 tests/core.rs
  0 src/lib.rs (lt-enterprise tests)     3 tests/enterprise.rs
  0 tests/license_ee.rs                  0 src/lib.rs (lt-events)
  4 tests/events.rs                      2 src/lib.rs (lt-foundation)
  4 tests/auth.rs                        8 tests/config.rs
  8 tests/setup.rs                       0 src/lib.rs (lt-identity)
  2 src/lib.rs (lt-inventory)            0 src/lib.rs (lt-plugins)
  4 tests/m07_unit.rs                    3 src/lib.rs (lt-pos)
  2 src/lib.rs (lt-purchasing)
TOTAL = 233 passed / 0 failed / 0 ignored
```

### 5.2 EE 逐 binary（27 個）

```text
  0 src/lib.rs / gen-openapi / server    5 tests/api.rs
  1 tests/d2_least_privilege.rs          3 tests/error_envelope.rs
  8 tests/m00_us_001.rs                  9 tests/m00_us_002.rs
 12 tests/m00_us_003.rs                 18 tests/m00_us_004.rs
 20 tests/m00_us_005a.rs                18 tests/m00_us_005a_review.rs
 18 tests/m00_us_006.rs                  1 tests/m00_us_006_review_fixes.rs
 18 tests/m00_us_007.rs                  1 tests/m00_us_007_dispatcher_startup.rs
  7 tests/m00_us_008.rs                  1 tests/m00_us_008_ce.rs
  6 tests/m00_us_008_hardening.rs       14 tests/m00_us_010.rs
  2 tests/m00_us_010_provisioning.rs    10 tests/m00_us_010_review_fixes.rs
  1 tests/m00_us_010_shell_provisioning.rs
  8 tests/m00_us_011.rs                  4 tests/m00_us_011_review_fixes.rs
  0 tests/role_guard.rs                  3 tests/server_startup.rs
TOTAL = 188 passed / 0 failed / 0 ignored
```

## 6. 改動集與禁區核對

實際改動只有：

- `docker/runtime-role-grants.sql`
- `docker/RUNTIME_ROLE.md`
- `crates/lt-api/tests/d2_least_privilege.rs`
- `crates/lt-api/tests/m00_us_010_shell_provisioning.rs`
- `reports/D-2-followups.md`（本報告）

由於 repo 除 `README.md` 外大多係 untracked，開工前對 **1,057 個檔**建立 SHA-256 manifest，收尾再生成逐檔比對；禁區唔只靠 `git diff`：

- `docs/**`、`prototype/**`、`README.md`、`ENGINEERING.md`、根 compose、`.env*`、`guides/**`、`pos-terminal/**`、`infra/**`、`.github/**`：**byte-identical**；
- `crates/*/migrations/*.sql`：**22/22 byte-identical**；
- 冇改舊 blanket migration，亦冇喺 provisioning 回復 blanket grant。
