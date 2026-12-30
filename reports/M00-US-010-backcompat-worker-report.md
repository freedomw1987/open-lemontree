# M00-US-010 — Runtime Role Backward Compatibility 修復報告

## 1. 問題與修前紅證據

舊 Compose 在無 `LT_APP_DB_PASSWORD` 時，於 interpolation 階段已拒絕啟動：

```text
error while interpolating services.postgres.environment.LT_APP_DB_PASSWORD:
required variable LT_APP_DB_PASSWORD is missing a value
BACKWARD_COMPAT_CONFIG_RED exit=1
```

證據：`reports/m05-backcompat-compose-red.txt`。這只是 `docker compose config`，沒有啟動、停止或重建任何容器。

## 2. 第 1 項：預設零破壞

- 原始 `docker-compose.yml` 的 API `DATABASE_URL` 已還原為 `${POSTGRES_USER:-lemon}`＋`POSTGRES_PASSWORD`，行為等同安全模式推出前。
- postgres service 不再有必填 `LT_APP_DB_PASSWORD`。
- fresh volume 的 init script 在變數未設定時回 0：`RUNTIME_ROLE_PROVISION=SKIP`。
- 新增 `docker-compose.runtime-role.yml`；只有使用者明確加 `-f docker-compose.runtime-role.yml` 才使用 `lt_app`，安全模式是 opt-in。
- `LT_MIGRATE_DATABASE_URL` 仍是可選；Rust config 的 fallback 探針保持通過。

實際 `docker compose config`：

```text
DEFAULT_CONFIG_EXIT=0
預設 DATABASE_URL=postgres://lemon:probe-only@postgres:5432/lemon
預設 postgres_LT_APP_DB_PASSWORD=None

OVERRIDE_CONFIG_EXIT=0
override DATABASE_URL=postgres://lt_app:probe-runtime@postgres:5432/lemon
```

及：

```text
RUNTIME_ROLE_PROVISION=SKIP (LT_APP_DB_PASSWORD 未設定；保留預設 owner 模式)
INIT_DEFAULT_SKIP_EXIT=0
```

因此 David 現有 `.env` 即使完全沒有 `LT_APP_DB_PASSWORD`，下次 `docker compose up -d` 也不會再被新變數卡住，亦不會自動改用一個舊 volume 未建立的角色。

## 3. 第 2 項：既有 volume 可重入 provisioning

新增：

- `scripts/provision-runtime-role.sh`：透過 `docker compose exec` 對正在運行的 postgres 執行，無需停止或重建。
- `docker/runtime-role-grants.sql`：冪等補 schema DML／sequence usage、M04/M05 五個 definer EXECUTE，並移除 PUBLIC EXECUTE。
- `docker/RUNTIME_ROLE.md`：完整升級與回滾說明。

獨立測試 schema 模擬「表與函式已存在、runtime grants 尚未補」；連續執行同一 SQL 兩次：

```text
M05_EXISTING_VOLUME_PROVISION round=1 result=PASS lt_app_execute=5/5
M05_EXISTING_VOLUME_PROVISION round=2 result=PASS lt_app_execute=5/5
```

測試：`m05_runtime_role_provisioning_sql_is_idempotent_on_existing_schema`；證據 `reports/m05-existing-volume-provisioning.txt`。

真 runtime role 重跑過帳與攻擊矩陣：

```text
runtime_post=201 runtime_reverse=201
UPDATE journal = DENIED
DELETE journal = DENIED
UPDATE balance = DENIED
TRUNCATE = DENIED
session_replication_role = DENIED
ALTER TABLE DISABLE TRIGGER = DENIED
direct unbalanced append = DENIED
direct 1101 missing client = DENIED
```

證據：`reports/m05-backcompat-runtime-attacks.txt`。

## 4. 既有安裝嘅升級步驟

1. 在 gitignored `.env` 加獨立密碼（本輪沒有修改任何 `.env`）：

   ```sh
   LT_APP_DB_PASSWORD=<以 openssl rand -base64 24 產生的獨立密碼>
   ```

2. 在 repo 根目錄執行：

   ```sh
   export LT_APP_DB_PASSWORD
   ./scripts/provision-runtime-role.sh
   ```

   預期：

   ```text
   RUNTIME_ROLE_PROVISION=START (existing volume, no restart)
   RUNTIME_ROLE_PROVISION=PASS (role + schema DML + M04/M05 EXECUTE grants applied; safe to rerun)
   NEXT: docker compose -f docker-compose.yml -f docker-compose.runtime-role.yml up -d
   ```

   可重跑，不會因角色／grant 已存在而失敗。

3. 明確啟用安全模式：

   ```sh
   docker compose -f docker-compose.yml -f docker-compose.runtime-role.yml up -d
   ```

4. 預期 API 正常啟動，可登入、過帳、紅沖。檢查：

   ```sh
   docker compose ps
   docker compose logs --tail=100 api
   ```

5. 若 provisioning 或 override 失敗，使用不含 override 的原始指令即可回復舊 owner runtime 行為：

   ```sh
   docker compose up -d
   ```

   Provisioning 只加角色與授權，不刪改業務資料；回滾不需要刪 role 或 volume。

**明確聲明：本機運行中嘅 stack 未經重建，所以而家仍然用 superuser；要生效須按此步驟執行。**

## 5. 最終回歸

- `cargo fmt --all --check`：PASS。
- `cargo clippy --workspace --all-targets -- -D warnings`：PASS。
- `cargo test --workspace`：**120 passed / 0 failed / 0 ignored**（上一輪 119＋本輪 1 個 provisioning 探針）。
- 原 MEDIUM-1…7 與 L-01…06 修復全部保留。
- 兩個 helper script 均 `sh -n` PASS。
- 沒有修改 `.env`、`docs/**`，沒有停止／重建運行中 stack。

未驗證項：按限制沒有對現有 stack 執行 `up -d` 或實際升級；預設與 override 已用 Compose 自身 `config` 解析驗證，provisioning 則在獨立 schema 真實執行兩次。
