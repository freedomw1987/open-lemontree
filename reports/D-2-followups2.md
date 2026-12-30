# D-2 follow-ups 2 — F-4 預設測試紅／live stack 隔離修正

日期：2026-12-29  
範圍：只改 shell provisioning 整合測試基建；無生產邏輯、既有 migration 或 API 契約改動。

## 1. 改動與行為

改動 `crates/lt-api/tests/m00_us_010_shell_provisioning.rs`：

1. `LT_PROVISION_PG_TARGET` 未設或只含空白時，在任何 DB pool、test schema、role 或 subprocess 建立之前，直接寫入 **stderr**：
   `SKIPPED: no provisioning target (set LT_PROVISION_PG_TARGET or run with docker)`，然後正常 return（passed，非 ignored）。
   直接寫 stderr 係必要嘅：一般 `cargo test` 會 capture 通過測試嘅 `println!`／`eprintln!`，而家無需 `--nocapture` 都真係見到原因。
2. 移除了「冇 `LT_PROVISION_PG_TARGET` 就攞 `TEST_DATABASE_URL` host/port 當 direct target」嘅隱式 fallback。只有 operator 明確提供 target 先會真跑 shell wrapper。
3. 測試冇 compose／live-stack fallback；`LT_PROVISION_ALLOW_LIVE_STACK` 唔需要、亦唔會開啟任何隱藏路徑。direct 真跑仍由 `TestDb` 建立獨立 `lt_test_<uuid>` schema，臨時 role 前後數目必須一致。
4. 檔頂加入 operator 指引：`TEST_DATABASE_URL` 與 `LT_PROVISION_PG_TARGET` 要指向同一個**專用** PostgreSQL；本機無 `psql` 可設 `LT_PROVISION_PSQL=scripts/psql-direct-docker.sh`。

`scripts/psql-direct-docker.sh` 實測可用，但**無改動**。

### Operator 真跑方式

```sh
TEST_DATABASE_URL=postgres://lemon:lemon@127.0.0.1:55446/lemon \
LT_PROVISION_PG_TARGET=127.0.0.1:55446 \
LT_PROVISION_PSQL=scripts/psql-direct-docker.sh \
cargo test -p lt-api --test m00_us_010_shell_provisioning -- --nocapture
```

上述 port 只係今次隔離容器示例；實際使用時要換成自己嘅專用 PostgreSQL，唔好指向 live stack。

## 2. 修復前重現

隔離 DB、只設 `TEST_DATABASE_URL`、無 `LT_PROVISION_PG_TARGET`／`LT_PROVISION_PSQL` 時，舊測試仍暗中當 direct 真跑，因本機無 `psql` 喺原第 76 行失敗：

```text
M05_SHELL_WRAPPER existing_nologin=false status=Some(127)
stderr=docker/initdb/01-runtime-role.sh: line 23: psql: command not found
thread 'm05_shell_wrapper_provisions_new_and_existing_nologin_roles' panicked at crates/lt-api/tests/m00_us_010_shell_provisioning.rs:76:9:
shell wrapper 失敗：...
test result: FAILED. 0 passed; 1 failed; 0 ignored
```

## 3. 預設模式：明確 skip，CE／EE 全綠

### 3.1 單條測試（無 `--nocapture`）

```text
running 1 test
SKIPPED: no provisioning target (set LT_PROVISION_PG_TARGET or run with docker)
test m05_shell_wrapper_provisions_new_and_existing_nologin_roles ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

### 3.2 `cargo test --workspace --no-fail-fast`

環境只設隔離 `TEST_DATABASE_URL`，明確移除 `LT_PROVISION_PG_TARGET`／`LT_PROVISION_PSQL`／`LT_PROVISION_ALLOW_LIVE_STACK`。全 workspace 無 failure；該 binary 原樣輸出：

```text
running 1 test
SKIPPED: no provisioning target (set LT_PROVISION_PG_TARGET or run with docker)
test m05_shell_wrapper_provisions_new_and_existing_nologin_roles ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

逐 binary `test result` 機械加總：

```text
CE binaries=61 passed=233 failed=0 ignored=0
```

即 **CE 233 passed／0 failed／0 ignored**，達到 baseline；skip 係通過測試內明確回報，唔係 `#[ignore]`。

### 3.3 `cargo test -p lt-api --features ee --no-fail-fast`

同樣只有隔離 `TEST_DATABASE_URL`，shell 測試印出相同 `SKIPPED` 原因。逐 binary 加總：

```text
EE binaries=29 passed=190 failed=0 ignored=0
```

即 **EE 190 passed／0 failed／0 ignored**，無跌 baseline。

## 4. 有明確 target：direct 真跑成功

用獨立 PostgreSQL 16 容器 `d2followups2-pg`（只綁定 `127.0.0.1:55446`）及原有 `scripts/psql-direct-docker.sh` ephemeral client 真跑；無經 compose。兩個情境都成功：

```text
M05_SHELL_WRAPPER existing_nologin=false status=Some(0)
RUNTIME_ROLE_PROVISION=START mode=DIRECT host=127.0.0.1 port=55446 role=lt_shell_probe_683946ad73ae479cb7e06ebe0f56c99a schema=lt_test_8614d5e0932f4b969d9550d452eedbe7
RUNTIME_ROLE_BOOTSTRAP=DIRECT host=127.0.0.1 port=55446
RUNTIME_ROLE_PROVISION=PASS role=lt_shell_probe_683946ad73ae479cb7e06ebe0f56c99a schema=lt_test_8614d5e0932f4b969d9550d452eedbe7
M05_SHELL_GRANTS existing_nologin=false rolcanlogin=true definer_execute=5/5 table_dml_grants=85 below_blanket=228 secret_table_grants=0 stock_ledger_select=true api_key_hash_select=false

M05_SHELL_WRAPPER existing_nologin=true status=Some(0)
RUNTIME_ROLE_PROVISION=START mode=DIRECT host=127.0.0.1 port=55446 role=lt_shell_probe_e07944e8c8ab49e1ad3a97d98c300811 schema=lt_test_935e1aa355f845c1a939e50df87f8c91
RUNTIME_ROLE_BOOTSTRAP=DIRECT host=127.0.0.1 port=55446
RUNTIME_ROLE_PROVISION=PASS role=lt_shell_probe_e07944e8c8ab49e1ad3a97d98c300811 schema=lt_test_935e1aa355f845c1a939e50df87f8c91
M05_SHELL_GRANTS existing_nologin=true rolcanlogin=true definer_execute=5/5 table_dml_grants=85 below_blanket=228 secret_table_grants=0 stock_ledger_select=true api_key_hash_select=false
M05_SHELL_ROLE_COUNT before=22 after=22
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

## 5. 無 opt-in 時唔會觸碰 live stack

### 5.1 方法

安全測試故意將 `TEST_DATABASE_URL` 設為 live `127.0.0.1:5433/lemon`，但**不設** `LT_PROVISION_PG_TARGET`／`LT_PROVISION_ALLOW_LIVE_STACK`。另將 `PATH` 最前面換成會寫 marker 並即敗嘅 docker shim；若測試嘗試叫 docker，會即時暴露。

```text
SKIPPED: no provisioning target (set LT_PROVISION_PG_TARGET or run with docker)
test m05_shell_wrapper_provisions_new_and_existing_nologin_roles ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
DOCKER_SHIM_INVOKED=NO
```

對 live `open-lemontree-postgres-1` 只做 read-only `psql` 快照；無跑根 `docker compose`。前後快照 `cmp` byte-identical：

```text
LIVE_SNAPSHOT_CMP=IDENTICAL
before SHA-256 = 9147fefa0cb973b34de8a5d243f8adc8399804fba215381bf34651d5310db7bf
after  SHA-256 = 9147fefa0cb973b34de8a5d243f8adc8399804fba215381bf34651d5310db7bf
```

### 5.2 Before／after 對帳

| Live 項目 | Before | After |
|---|---|---|
| `pg_roles` 完整排序清單＋role 屬性 | 36 roles；納入上述 SHA／`cmp` | 完全相同 |
| `lt_app` table grants（schema/table/privilege 排序序列） | `count=50772`, `md5=f1a42800faa5eff9718d516e5068580f` | `count=50772`, `md5=f1a42800faa5eff9718d516e5068580f` |
| `lt_app` raw function ACL | `count=6723`, `md5=b41c37125fa4acd39d32d552821244c4` | `count=6723`, `md5=b41c37125fa4acd39d32d552821244c4` |
| `lt_app` raw schema ACL | `count=327`, `md5=8f9bdd7e09952443ccd2f825019dd62d` | `count=327`, `md5=8f9bdd7e09952443ccd2f825019dd62d` |
| `lt_app` public `_sqlx_migrations` 權限 | `SELECT=false INSERT=false UPDATE=false DELETE=false` | 完全相同 |
| public `_sqlx_migrations` 行（version/description/success 排序序列） | `count=1`, `md5=2f2be6d5333a42e883ea0d49b36ca071` | `count=1`, `md5=2f2be6d5333a42e883ea0d49b36ca071` |

36-role 清單喺 before／after 完全相同（snapshot 亦保存各 role 嘅 super/createdb/createrole/inherit/login 屬性）：

```text
lemon
lt_accounting_definer
lt_app
lt_enterprise_definer
lt_inventory_definer
lt_m08_01e7c3d226f74d87
lt_m08_0aa420db490145e4
lt_m08_2063b3d426e14052
lt_m08_5a332b6b58754976
lt_m08_5c2a158794264fe9
lt_m08_633e4aa8384e4026
lt_m08_8afcc113d3b84de9
lt_m08_91162dd7c1f6452e
lt_m08_ceac48d08d3e4a1c
lt_m08_e4a7e1a6d3784d07
lt_m08_f499f0e665e14c19
lt_plugins_definer
lt_pos_definer
lt_purchasing_definer
lt_shell_probe_a7b872dd32694f27b358456c9af6cb99
lt_shell_probe_cbd29595c28a44a3b157a50841e3e77a
lt_shell_probe_eaca42d0c71d46eebb429781c46511f1
pg_checkpoint
pg_create_subscription
pg_database_owner
pg_execute_server_program
pg_monitor
pg_read_all_data
pg_read_all_settings
pg_read_all_stats
pg_read_server_files
pg_signal_backend
pg_stat_scan_tables
pg_use_reserved_connections
pg_write_all_data
pg_write_server_files
```

三個 `lt_shell_probe_*` 係對帳前已存在嘅 live 殘留；今次 before／after 無增減，冇擅自清理。

## 6. 其餘閘點

| 檢查 | 實跑結果 |
|---|---|
| `cargo fmt --all --check` | PASS，無 diff |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASS，零 warning |
| `cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json` | PASS；重生前後 `cmp` byte-identical，SHA-256 同為 `6a9e1b10c4c8d17bfcf39f5b31585f7cc6bb151945cf7e623ecd81613844cdda` |
| `npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json` | PASS：`validated in 65ms` |
| `npm ci --prefix web-admin` | PASS：48 packages added，0 vulnerabilities |
| `npm run typecheck --prefix web-admin` | PASS |
| `npm run lint --prefix web-admin` | PASS |
| `npm test --prefix web-admin` | **25 tests／25 pass／0 fail／0 skipped** |

## 7. 禁區、清理與未做

- 本 task 只寫入上述測試檔及本報告；無改 `docs/**`、`prototype/**`、`README.md`、`ENGINEERING.md`、根 compose、`.env*`、`guides/**`、`pos-terminal/**`、`infra/**`、`.github/**`。以修復前 log 時間做 `find -newer` 檢查，上述範圍零新增修改。
- 既有 `crates/**/migrations/**` 同樣 `find -newer` 零修改；無重写或刪除 migration。
- 無 `git add`／`commit`／`push`／`stash`，無刪 repo 檔，無跑根 `docker compose`，無指令超過 10 分鐘。
- 隔離容器 `d2followups2-pg` 已移除；live postgres 仍為 `running`。輔助 log／SQL／shim 只放 `/tmp`。
- **未做**：無新增 live-stack opt-in 路徑（刻意保持任何情況都唔自動打 live）；無改生產 provisioning script；無處理對帳前已存在嘅 live 殘留 role。
