# M00-US-010 — R3-1 PGOPTIONS 修正與 Shell-layer 回歸

## 1. 修前實際失敗

先以唯讀 SQL 對現行容器重現舊 `PGOPTIONS=--set`：

```text
psql: error: connection to server ... failed:
FATAL:  unrecognized configuration parameter "set"
PGOPTIONS_SET_RED_EXIT=2
```

證據：`reports/m05-r3-1-pgoptions-red.txt`。

新增 shell-layer 測試以 `/tmp` 中保留舊 token 的 wrapper 跑相同情境：

```text
M05_SHELL_WRAPPER existing_nologin=false status=Some(2)
FATAL: unrecognized configuration parameter "set"
test result: FAILED. 0 passed; 1 failed
```

證據：`reports/m05-r3-1-shell-red.txt`。測試 panic 後由 `TestRoleGuard` 清走唯一臨時 role/schema，沒有污染共享叢集。

## 2. 修正

三處現在一致使用 PostgreSQL backend 真正支援的 `-c`：

- `docker/initdb/01-runtime-role.sh`：`PGOPTIONS="-c lt.runtime_password=... -c lt.runtime_role=..."`。
- `scripts/provision-runtime-role.sh`：第二段授權同樣用 `-c`，不再用 psql-only `--set`。
- `docker/runtime-role-grants.sql`：由正確的自訂 GUC 讀 role／password；不再依賴 SQL 字串替換或錯誤 backend option。

Wrapper 額外支援以環境指定唯一測試 role／schema；正式 operator 未指定時仍為 `lt_app`／`public`。角色建立、LOGIN／安全屬性、密碼與授權全部維持權威 idempotent。

## 3. 修後 Shell 紅→綠證據

真正執行 `sh scripts/provision-runtime-role.sh`（不是 Rust `set_config` 代替）：

### 全新角色

```text
status=Some(0)
RUNTIME_ROLE_PROVISION=PASS
rolcanlogin=true
definer_execute=5/5
table_dml_grants=132 expected=132
```

### 已存在 NOLOGIN 角色

```text
status=Some(0)
ALTER ROLE
DO
RUNTIME_ROLE_PROVISION=PASS
rolcanlogin=true
definer_execute=5/5
table_dml_grants=132 expected=132
```

最後：

```text
M05_SHELL_ROLE_COUNT before=18 after=18
test result: ok. 1 passed; 0 failed
```

證據：`reports/m05-r3-1-shell-green.txt`。授權不是只看 stdout；測試另查 function ACL 與 `information_schema.role_table_grants`，精確驗證每張表四種 DML privilege。

## 4. 既有路徑回歸

- OP-1 provisioning 測試：2/2（包括故意 panic guard）通過；NOLOGIN→LOGIN、真連線、兩次 idempotent 均保持。
- 原 review-fixes：10/10 通過，包含 runtime post／reverse 與完整攻擊矩陣。
- `sh -n` 兩隻 script：PASS。
- `cargo fmt --all --check`：PASS。
- `cargo clippy --workspace --all-targets -- -D warnings`：PASS。
- 全 workspace：**123 passed / 0 failed / 0 ignored**（122 基線＋1 個 shell-layer 測試）。
- 前端：**10 passed**。

## 5. 角色現況與限制

最終 `pg_roles` 仍只有以下刻意保留角色，全部 NOLOGIN：

```text
lt_accounting_definer
lt_inventory_definer
lt_app
```

`lt_app` 沒有被 drop 或修改，仍待 operator 用 authoritative provisioning 修正；沒有 `lt_shell_probe_*` 或其他測試角色殘留。沒有修改 `.env`、`docs/**`，沒有停止或重建運行中 stack。
