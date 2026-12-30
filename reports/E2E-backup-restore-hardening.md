# E2E 備份／還原守門硬化報告

- 任務：F-MED-1／F-MED-2／F-MED-3＋F-LOW-1/2/3
- 工作目錄：`br-hardening`
- 基線：Orca checkpoint `4304337664d225428667f34c60f074720dee54ff`（本 worker 開工）
- 結果：**三項 MEDIUM、三項 LOW 已修；另外發現並修復一條會輪換共享 `lt_app` 密碼的測試隔離問題。**
- 重要聲明：修正前首次全量 Rust 回歸曾觸發舊 D2 test 改寫共享 `lt_app` 密碼；原密碼不明，coordinator 指示**不要還原或重設**。修正後全量 CE＋EE 的 `lt_app` attributes 與密碼指紋均不變。詳見第 7 節。

## 1. 改動範圍

| 檔案 | 改動 |
|---|---|
| `e2e/backup-restore.mjs` | B4 75 秒觀察窗、真終局斷言、原始 observation、B3 server-side role 證據、無 grants request 分支、15 表 row count |
| `e2e/hardening.mjs` | 新增 B4 常數、窄化 role/permission matcher、純函數 `deriveB4Claims` |
| `e2e/hardening.test.mjs` | 新增 5 條 B4 推導／截斷／降級／regex／request 分支探針 |
| `docker/RUNTIME_ROLE.md` | F-MED-1 採文件方案：明確「同密碼才 safe to rerun」及輪換程序 |
| `crates/lt-api/tests/d2_least_privilege.rs` | 改用唯一 `lt_test_app_<uuid>`，真 provisioning 不再碰 `lt_app`，成功／panic 均清理 |
| `crates/lt-api/tests/role_guard.rs` | `TestRoleGuard` 拒絕 `lt_app` 及非 `lt_*` 角色名 |
| `crates/lt-api/tests/m00_us_010_provisioning.rs` | 新增角色名防線測試 |
| `reports/E2E-backup-restore-hardening.md` | 本報告 |

`scripts/**`、既有 migrations、`docker/runtime-role-grants.sql`、產品 runtime code 全部無改動。

## 2. F-MED-3：evidence 全部由觀察推導

### 2.1 實作

`e2e/hardening.mjs:20-56` 新增純推導器；`backup-restore.mjs` 不再寫死 `hard_failure: true`／`startup_ready: false`／`silent_degradation: false`。

```diff
+export const B4_EXIT_STARTUP_ERROR = 1;
+export const B4_OBSERVATION_WINDOW_MS = 75000;
+export function deriveB4Claims(observation, request, logTail) {
+  const processExited = observation.terminal_event === "exit";
+  const terminalExitObserved = processExited && observation.exit_code === B4_EXIT_STARTUP_ERROR;
+  const startupReady = healthResponses.some(({ status }) => status < 500);
+  const neverReady = Number(observation.health_poll_count) > 0 && !startupReady;
+  const requestExplicitError = Boolean(request?.transport_error) || Boolean(
+    request?.status >= 500 && explicitRoleOrPermissionError,
+  );
+  const silentDegradation = startupReady && Boolean(request) && request.status < 500;
+  const hardFailure = explicitRoleOrPermissionError && !silentDegradation &&
+    ((terminalExitObserved && neverReady) || requestExplicitError);
+  // 回傳上述由 raw observation 推導的欄位，不寫字面值。
+}
```

每項聲稱的同檔覆核來源：

| Evidence 聲稱 | 同一份 evidence 內的原始觀察 |
|---|---|
| `process_exited` | `observation.terminal_event === "exit"` |
| `terminal_exit_observed` | `terminal_event=exit`＋`observation.exit_code=1` |
| `startup_ready` | `observation.health_responses[]` 是否有 status <500 |
| `never_ready` | `health_poll_count>0` 且無 ready response |
| `observation_window_timeout` | `terminal_event=window_timeout` |
| `request_explicit_error` | `request.status`／`transport_error`＋role/permission 證據 |
| `explicit_role_or_permission_error` | `log_tail`／request body 的窄化 regex |
| `silent_degradation` | ready 且 request status <500 |
| `hard_failure` | 上述 raw-derived 終局／request 條件組合 |

### 2.2 真 evidence 片段（run 3）

```json
{
  "observation": {
    "terminal_event": "exit",
    "exit_code": 1,
    "health_poll_count": 579,
    "health_transport_errors": 579,
    "health_responses": [],
    "observation_window_ms": 75000,
    "elapsed_ms": 58980
  },
  "request": null,
  "process_exited": true,
  "terminal_exit_observed": true,
  "startup_ready": false,
  "never_ready": true,
  "observation_window_timeout": false,
  "request_explicit_error": false,
  "explicit_role_or_permission_error": true,
  "hard_failure": true,
  "silent_degradation": false
}
```

另外用獨立 Node script 重新讀取三份 JSON，對每個 claim 再呼叫 `deriveB4Claims(raw…)` 並逐項 `assert.equal`：run 1／2／3 全部 `ALL_MATCH`，包括兩次 `b4_ungranted`。

### 2.3 TDD

- 修改前 baseline：`node --test e2e/hardening.test.mjs`＝**14/14**。
- 先加 5 測試、未實作：紅，`SyntaxError … does not provide an export named 'B4_EXIT_STARTUP_ERROR'`，0 pass／1 fail。
- 實作後：同一指令＝**19/19**，舊 14 項保持綠。
- 最終再跑：19 pass／0 fail（`/tmp/br-hardening-node-final.log`）。

## 3. F-MED-2：B4 真正觀察 30 次 retry 後 exit

`B4_OBSERVATION_WINDOW_MS=75000`（不少於要求的 70 秒），並新增硬斷言：

- 必須觀察到 process 自己 exit，唔准以 test SIGTERM 或窗截斷代替；
- exit code 必須係產品 `EXIT_STARTUP_ERROR=1`；
- 75 秒窗內 health 從未 ready；
- 必須有 authentication／permission／missing-role 證據；
- `observation_window_timeout=false`。

實跑三次 B4 均觀察到 `attempt=30 max=30` 後 `啟動中止` 及真 exit 1：

| Run | B4 elapsed | Health polls | Exit | Never ready | 全套結果 |
|---|---:|---:|---:|---|---|
| 1 | 59.097s | 581 | 1 | true | B4 綠；cleanup 當刻見全叢集 idle tx=1，整體紅（其後自行歸零） |
| 2 | 58.999s | 580 | 1 | true | **全綠，70.283s** |
| 3 | 58.980s | 579 | 1 | true | **全綠，69.157s** |

Run 2／3 係要求的兩次連續全套綠。每次 B4 約 59 秒，沒有為速度縮短 retry 或觀察窗。

Evidence：

- `/tmp/br-hardening-backup-run1/evidence-86005-bbbaee104f56.json`
- `/tmp/br-hardening-backup-run2/evidence-95421-4fe76f946fcd.json`
- `/tmp/br-hardening-backup-run3/evidence-3105-de1cf1d44270.json`

## 4. F-MED-1：文件明確 safe-to-rerun 條件

採 **(b) 只改文件**。原因：provisioning 會先經 `docker/initdb/01-runtime-role.sh`，再經 grants SQL；本任務禁止改 `scripts/**`，亦限制 docker 改動面。單改 grants 會留下 bootstrap 仍改密碼的半修狀態，所以唔冒險做不完整行為變更。

`docker/RUNTIME_ROLE.md:5` 及升級步驟現在明寫：

> 只有重跑所用 `LT_APP_DB_PASSWORD` 與線上 server 現用密碼完全相同，先係 safe to rerun。用唔同值時，已有連線繼續，但新連線會即刻被拒。輪換必須將 provisioning 與 server `DATABASE_URL` 密碼更新當成同一次受控變更。

文件亦提醒 script 尾段既有的 `safe to rerun` 輸出必須按此密碼條件理解。`scripts/**` 與 provisioning SQL 無改動。

## 5. F-LOW-1／2／3

### F-LOW-1：B3 server-side role 證據

`verifyServerRuntimeIdentity` 在 B3 server 運行時查 `pg_stat_activity`，不是只看 env。三次 run 均見 2 條：

```text
B3_SERVER_IDENTITY_PASS … usename=lt_e2e_br_app connections=2
application_name=open-lemontree-api
```

Evidence `steps.b3_server_runtime_identity` 記錄 PID、`usename`、state、application name，並由 rows 計算 `all_observed_connections_match=true`。

### F-LOW-2：窄 regex＋真 request 分支

Regex 只接受：

- `password authentication failed`
- `permission denied`
- SQLSTATE `42501`
- `role … does not exist`

單元探針證明泛用 `database connection failed` **不會**被當成合規 role/permission error。

另外新增真實「role 存在但 grants=0」情境。Server 可 bind，但真 login request 回 500，log 有 permission denied：

| Run | request status | `request_explicit_error` | `hard_failure` | `silent_degradation` |
|---|---:|---|---|---|
| 2 | 500 | true | true | false |
| 3 | 500 | true | true | false |

呢個係真 HTTP 分支，唔係只靠 mock；主 B4 的「role 不存在、未 bind 已 exit」仍維持獨立終局斷言。

### F-LOW-3：擴充 row counts

由 8 表擴到 15 表，新增：

- `products`、`users`、`organizations`
- `warehouse_stock_balances`
- `sales_returns`、`sales_return_lines`
- `accounting_entry_counters`

並要求 catalog／identity／stock／returns fixture 非空。三次實跑全部 source=restored，例如 run 3：products=1、users=1、organizations=1、stock balances=1、returns=1、return lines=1、counters=1。

## 6. 全套回歸證據

| 檢查 | 最終結果 |
|---|---|
| `node --check`（3 個改動 JS 檔） | exit 0，無輸出 |
| `node --test e2e/hardening.test.mjs` | **19/19** |
| `node e2e/backup-restore.mjs` 連跑 | **run 2＋run 3 全綠** |
| `node e2e/run.mjs` | **E2E_PASS，17.973s**；Chrome、PDF、POS、webhook、cleanup、secret scan 全綠 |
| `cargo fmt --all --check` | exit 0，無 diff |
| CE clippy：`cargo clippy --workspace --all-targets -- -D warnings` | exit 0，0 warning |
| EE clippy：同上＋`--features ee` | exit 0，0 warning |
| `cargo test --workspace --no-fail-fast` | **259 passed／0 failed**（原 258＋1 防線） |
| `cargo test -p lt-api --features ee --no-fail-fast` | **247 passed／0 failed**（原 246＋1 防線） |
| `gen-openapi` 後與跑前檔案 `cmp` | **OPENAPI_DIFF=0** |

完整最終 log：`/tmp/br-hardening-ce-final.log`、`/tmp/br-hardening-ee-final.log`、`/tmp/br-hardening-clippy-ce-final.log`、`/tmp/br-hardening-clippy-ee-final.log`。

## 7. 額外 finding：舊 D2 test 會輪換共享 `lt_app` 密碼（已修）

### 7.1 發現與現況（必須保留）

首次按任務要求跑全量 Rust tests 後，前後比對發現 `lt_app` 密碼指紋改變，其他 role attributes 不變。根因係舊 `d2_least_privilege.rs` 對固定 `lt_app` 執行權威 `runtime-role-grants.sql`，SQL 內 `ALTER ROLE … PASSWORD` 使用隨機測試密碼。

**所以共享叢集的 `lt_app` 密碼已被修正前測試（包括本輪首次全量回歸）輪換；原值未知。** 當時及現時本機 API stack 的 DSN 仍使用 owner，冇服務使用 `lt_app`。Coordinator 明確指示：不要嘗試還原原憑證，亦不要為 `lt_app` 再設新憑證；本 worker 沒有再做這兩種操作。

**給 David 的建議**：如日後要切去 `lt_app`，請用一個新選擇的密碼，按 `docker/RUNTIME_ROLE.md` 的受控輪換流程重跑權威 provisioning，並同步更新 server DSN、驗證新連線；唔好依賴目前未知的舊密碼。

### 7.2 修正

- D2 改用唯一 `lt_test_app_<uuid>`，先建測試 role，再對該 role 跑同一份權威 SQL。
- privilege queries 全部 bind 此測試 role；不再對 `lt_app` 做 create／alter／drop／revoke。
- 成功路徑 drop role 並斷言不存在；`TestRoleGuard` 在 panic unwind 時亦 drop schema＋role。
- `TestRoleGuard::new` 拒絕 `lt_app` 與非 `lt_*` 名。
- 新測試 `role_guard_rejects_live_or_unprefixed_role_names` 先紅（E0425 helper 不存在）後綠，覆蓋 `lt_app`／`postgres`／`lemon` 拒絕及合法測試名。
- Repo 搜尋其他 create／alter／drop：其餘 provisioning tests 已用唯一 `lt_m08_*`／`lt_runtime_*`／`lt_m06_*` 等測試名；`SET ROLE lt_app` 的讀寫探針不涉及 role DDL；`scripts/**`／`docker/**` 生產檔未改；既有 migrations 未改。

### 7.3 實測不變

以 `pg_authid` attributes＋`md5(rolpassword)` 做前後比對，**沒有印出 hash 原文**：

```text
D2 isolated test: LT_APP_ATTRIBUTES_AND_PASSWORD_FINGERPRINT_UNCHANGED=true
Full CE + EE:    LT_APP_UNCHANGED_AFTER_FULL_CE_AND_EE=true
Temporary `lt_test_app_*` roles=0; temporary schemas=0
```

## 8. 禁區與清理

以 baseline checkpoint 逐 blob SHA-1 比對（排除 `.git` metadata、build artifacts、`node_modules`）：

```text
CHANGED = 上述 7 個 source/test/doc 檔（其後加本報告）
NEW = .git（worktree metadata，非產品檔）
MISSING = 0
```

- `docs/**`、根 `README.md`、`ENGINEERING.md`、根 compose、`.env*`、`guides/**`、`web-admin/**`、`pos-terminal/**` source、`infra/**`、`.github/**`、`prototype/**`：零差異。
- `scripts/**` 零差異；`docker/**` 只改 `RUNTIME_ROLE.md`；`runtime-role-grants.sql` 無改。
- 既有 migration 全部 byte-identical；OpenAPI byte-identical。
- `pos-terminal/node_modules` 起初不存在，只以 `npm ci` 安裝 E2E 所需依賴；沒有對 symlink 做 mv／rm／ls，沒有改 package/source。
- 無 `git add/commit/push/stash`、無刪 repo 檔、無根 `docker compose`、無 kill 非本次 process。

最終共享叢集：

```text
lemon_e2e_* databases = 0
lt_e2e_* / lt_test_app_* roles = 0
idle in transaction = 0
run 2/3 residual processes = 0; occupied ports = 0; orphan Chrome = 0
```

固定 `lt_app` 的密碼歷史狀態已如第 7 節如實披露；修正後沒有再被測試改動。
