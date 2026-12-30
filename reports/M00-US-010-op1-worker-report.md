# M00-US-010 — OP-1／LOW-2／LOW-3 修復報告

## 1. OP-1：既有 NOLOGIN 角色的行為對照

### 修前

既有 volume 若已有一個 `NOLOGIN` runtime role，舊 provisioning 只改密碼，不會補 `LOGIN`；用 runtime-role override 後，API 以該角色連線會被 PostgreSQL 拒絕，形成 crash-loop。

本輪測試以唯一臨時角色重現同一形狀：

```text
create role <unique> nologin ... password <probe>
rolcanlogin = false
connect_with(<unique>) = Err（修前 NOLOGIN 連線失敗）
```

新增測試初跑 `m05_op1_existing_nologin_role_is_repaired_idempotently_and_can_connect`：**0 passed / 1 failed**，實際 `(rolcanlogin=false)` 對預期 `true`（`reports/m05-op1-red.txt`）。

### 修正（三處都係權威 idempotent）

1. `docker/initdb/01-runtime-role.sh` 的 `alter role` 現在同時設定：
   `login nosuperuser nocreatedb nocreaterole noinherit password ...`。
2. `docker/runtime-role-grants.sql` 會先檢查密碼，角色不存在則建立；無論之前是否存在，之後一律執行同屬性 `alter role ... login ... password ...`，再重入授權。
3. `scripts/provision-runtime-role.sh` 將 operator 密碼傳入上述兩步；第二段 SQL 亦以 `PGOPTIONS --set=lt.runtime_password=...` 取得同一密碼，毋需依賴 fresh-volume init。

### 修後真 DB 實測

同一個已存在 NOLOGIN 角色，連續 provisioning 兩次：

```text
round=1 rolcanlogin=true nosuperuser=true nocreatedb=true nocreaterole=true noinherit=true
round=2 rolcanlogin=true nosuperuser=true nocreatedb=true nocreaterole=true noinherit=true
before=FATAL_NOLOGIN
after=current_user_lt_runtime_op1_<uuid>
definer_execute=5/5
M05_ROLE_COUNT before=20 after=20 temporary_role_dropped=true
```

因此「修之前會 crash-loop、修之後可以真連線」不是只讀 code 的推論。證據：`reports/m05-op1-green.txt`、`reports/m05-op1-provisioning-final.txt`。

## 2. 測試不再建立固定 cluster role

原有三個 review-fixes 測試不再建立或繼承固定 `lt_app`：

- 全部改用 UUID 唯一 role，並以同一 provisioning SQL 代入該唯一名稱。
- 每個結尾都在獨立 schema teardown 後 drop role。
- runtime、ACL、idempotency 及 OP-1 測試均斷言 `pg_roles` 前後總數一致。
- 為避免並行測試彼此短暫增加 role 令總數誤判，相關測試用 PostgreSQL advisory lock 串行；最終 parallel run 10/10 通過，沒有放寬斷言。

最終共享叢集查詢：沒有 `lt_*_probe_*` 殘留角色。

## 3. LOW-2：殘留角色處理

- `lt_accounting_probe`：先查 `owned_tables=0`；殘留只有兩個舊測試 schema 的 ACL，已逐一 revoke，再 `drop role if exists`。最終查詢已不存在。
- `lt_app`：**沒有 drop，也沒有改密碼或屬性**。現時仍是 `rolcanlogin=f / rolsuper=f`，屬早前測試遺留；operator 日後執行 `scripts/provision-runtime-role.sh` 時，權威 provisioning 會將它修正為 LOGIN、正確密碼與指定安全屬性。

最終角色狀態證據：`reports/m05-op1-final-role-state.txt`、`reports/m05-low2-role-cleanup.txt`。

## 4. LOW-3：文件統一 LOGIN role

`docker/RUNTIME_ROLE.md` 現明確定義 `lt_app` 是可直接用於 `postgres://lt_app:…` 的 **LOGIN runtime role**，不是 NOLOGIN group；文件列出 provisioning 必須保證的 LOGIN 與安全屬性。舊 worker report 的「group」稱謂亦已修正。

## 5. 最終驗證

- `sh -n docker/initdb/01-runtime-role.sh`：PASS。
- `sh -n scripts/provision-runtime-role.sh`：PASS。
- 預設與 override 兩條 `docker compose config`：均 exit 0。
- `cargo fmt --all --check`：PASS。
- `cargo clippy --workspace --all-targets -- -D warnings`：PASS。
- `cargo test --workspace`：**121 passed / 0 failed / 0 ignored**（120 基線＋1 個 OP-1 測試）。
- 前端 `CI=1 npm test`：**10 passed**。
- 沒有修改 `.env` 或 `docs/**`；沒有停止／重建 stack；沒有執行 `docker compose up/down/restart`。

## 6. 本機狀態與未驗證項

本機運行中 stack 未經重建，仍使用 superuser；`lt_app` 目前仍是 NOLOGIN 測試遺留。要啟用安全模式，必須按 `docker/RUNTIME_ROLE.md` 跑 provisioning，再使用 override。

按限制沒有對現有 stack 執行真正的 `up -d`；NOLOGIN 失敗與修復後成功是以獨立臨時角色做真 PostgreSQL connection 對照，而非修改 David 的 runtime 環境。
