# M00-US-010 — R4-1 CI Direct Provisioning 修復報告

## 1. 修前 CI 模擬紅證據

舊 wrapper 只支援 `docker compose exec`。以無 compose command 的 CI 情境模擬，並設定 `LT_PROVISION_PG_TARGET=127.0.0.1:5433`：

```text
M05_SHELL_WRAPPER existing_nologin=false status=Some(1)
RUNTIME_ROLE_PROVISION=START ...
test result: FAILED. 0 passed; 1 failed
```

舊路徑沒有直連模式，因此 CI services: postgres 雖然存在，wrapper 仍無法使用。證據：`reports/m05-r4-1-ci-red.txt`。

## 2. 實作

- `LT_PROVISION_PG_TARGET=host:port` 存在時，wrapper 全程使用 `psql -h <host> -p <port>`，完全不經 `docker compose exec`。
- 未設定時保留原本兩步 compose provisioning，現有升級指令不變。
- 直連以 `POSTGRES_USER`／`POSTGRES_DB`／`POSTGRES_PASSWORD` 做 owner SCRAM 登入。
- `LT_PROVISION_PSQL` 可指定 client executable；本機無 psql 時，`scripts/psql-direct-docker.sh` 用 **獨立 ephemeral container** 直連，同樣不經 compose exec，並以 `-i` 傳入 SQL stdin。
- Shell 測試解析 `TEST_DATABASE_URL`；`CI` 環境存在時自動選其 host:port，沒有「偵測不到 stack 就 skip」分支。
- `docker/RUNTIME_ROLE.md` 的預期輸出已補 `role=… schema=…`，並加入直連用法。

## 3. CI 直連紅→綠

指令等價於 CI 語境：

```sh
CI=true TEST_DATABASE_URL=postgres://lemon:***@127.0.0.1:5433/lemon \
LT_PROVISION_PSQL=.../scripts/psql-direct-docker.sh \
  cargo test -p lt-api --test m00_us_010_shell_provisioning -- --nocapture
```

兩種情境實際輸出均為：

```text
RUNTIME_ROLE_PROVISION=START mode=DIRECT host=127.0.0.1 port=5433 role=<unique> schema=<isolated>
RUNTIME_ROLE_BOOTSTRAP=DIRECT host=127.0.0.1 port=5433
CREATE ROLE（全新）／ALTER ROLE（已存在 NOLOGIN）
DO
RUNTIME_ROLE_PROVISION=PASS ...
rolcanlogin=true
definer_execute=5/5
table_dml_grants=132 expected=132
```

最終 `M05_SHELL_ROLE_COUNT before=18 after=18`、`1 passed`。證據：`reports/m05-r4-1-ci-direct-green.txt`、`reports/m05-r4-1-ci-equivalent.txt`。

## 4. 本機 Compose 模式仍然可行

不設 `LT_PROVISION_PG_TARGET` 重跑同一測試：

```text
RUNTIME_ROLE_PROVISION=START mode=COMPOSE ...
CREATE ROLE／ALTER ROLE
DO
RUNTIME_ROLE_PROVISION=PASS ...
definer_execute=5/5
table_dml_grants=132 expected=132
M05_SHELL_ROLE_COUNT before=18 after=18
```

全新角色與已存在 NOLOGIN 都通過。證據：`reports/m05-r4-1-compose-green.txt`。

## 5. 最終回歸與角色衛生

- `sh -n` 三隻 script：PASS。
- `cargo fmt --all --check`：PASS。
- `cargo clippy --workspace --all-targets -- -D warnings`：PASS。
- `cargo test --workspace`：**123 passed / 0 failed / 0 ignored**。
- 前端：**10 passed**。
- 最終 `lt_%` 仍只有 `lt_accounting_definer`、`lt_inventory_definer`、`lt_app`；沒有測試角色殘留。
- 沒有修改 `.env`、`docs/**`，沒有 drop `lt_app`，沒有停止或重建運行中 stack。
