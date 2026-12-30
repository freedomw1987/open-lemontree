# E2E 清理補洞：本次 run 的 headless Chrome 孤兒

## 1. 結果與改動

已完成只針對**本次 run** 的孤兒偵測、清理及硬失敗：

- `e2e/run.mjs`
  - Puppeteer 改用 `<artifact>/chrome-profiles/<runId>/browser` 專屬 `userDataDir`。
  - cleanup 新增 `ORPHAN_ASSERT orphans=<n> killed=<n> remaining=<n> scope=current_run`；數字來自真 `ps`，不是字面值。
  - 若本次 run 曾出現孤兒，先對符合條件的 PID 送 `SIGKILL`，再記錄及令 run exit 1；即使 `remaining=0` 也不會假報清理成功。
  - 結果亦寫入 evidence 的 `cleanup.orphan_chrome`。
  - `E2E_ORPHAN_FIXTURE=1` 只供反向驗收，注入一個本次 run 的真孤兒。
- `e2e/hardening.mjs`
  - 新增真 `ps -axo pid=,ppid=,lstart=,args=` 解析、`findOrphanedChromes` 及 `reapOrphanedChromes`。
- `e2e/orphan-fixture.mjs`
  - 反向測試 helper：啟動 detached 真 Chrome 後 parent 退出，使其由 launchd 收養（`ppid=1`）。
- `e2e/hardening.test.mjs`
  - 新增 4 個 F-07 probes：`lstart` 真格式解析、run/profile/時間/ppid/executable 過濾、只 kill 命中 PID、乾淨掃描的真零數字。
- `e2e/README.md`
  - 記錄機制、反向驗收方法及安全界線。

沒有改 `crates/**`、POS／Admin source、根文件、compose、CI 或任何既有 migration。

## 2. 點解揀 runId 專屬 profile，而唔係全域 Puppeteer pattern

全域 `puppeteer_dev_chrome_profile-*` 無法可靠區分本次 E2E、其他並行 E2E、print-smoke 或使用者自己的 Puppeteer。每次 run 改用：

```text
<E2E_ARTIFACT_DIR>/chrome-profiles/<pid>-<random>/browser
```

反向 fixture 用同一 root 下的另一目錄 `injected-orphan`，避免兩個 Chrome 共用 profile lock。偵測必須**同時**符合：

1. command executable 是 Chrome／Chromium（排除只把 Chrome 字串包在 shell command 內的 process）；
2. 有 `--headless`／`--headless=new`；
3. `ppid=1`；
4. `--user-data-dir` 是本次 run root 本身或其子目錄；`run-current-evil` 這種前綴相似目錄不合格；
5. `lstart >= floor(run_started_at, 1 second)`。

只有符合全部條件的 PID 才會被 signal。其他 run、預設 Puppeteer profile、較早啟動、非孤兒及非 headless Chrome 都不會被 kill。

## 3. TDD／探針證據

修改前 baseline：

```text
node --test e2e/hardening.test.mjs < /dev/null
# tests 8
# pass 8
# fail 0
```

先寫 F-07 測試、未實作時的紅：

```text
SyntaxError: The requested module './hardening.mjs' does not provide an export named 'findOrphanedChromes'
# pass 0
# fail 1
```

最終綠：

```text
node --test e2e/hardening.test.mjs < /dev/null
# tests 12
# pass 12
# fail 0
```

Diff：舊 8 個 probes 全部保持通過；新增 4 個 F-07 probes，總數 8 → 12。語法閘 `node --check e2e/run.mjs`、`node --check e2e/hardening.mjs`、`node --check e2e/orphan-fixture.mjs` 全部 exit 0、0 error／0 warning。

## 4. 正向實測（最終修正版，連跑 2 次）

本 worktree 起初沒有 `target/debug/lt-server` 或 `pos-terminal/node_modules`。為遵守 `pos-terminal/**` 零差異及不刪檔，server 在本 worktree build；POS dependencies 則安裝在 `/tmp/e2e-orphan-runtime.5ZhyYL` runtime mirror，而非寫入 `pos-terminal/**`。執行前後核對：

```text
RUNTIME_MIRROR_IDENTICAL e2e_code=3 pos_source=all
```

即 mirror 的 `run.mjs`、`hardening.mjs`、`orphan-fixture.mjs` 與本 worktree `cmp` 相同，POS source 全樹 `diff -qr --exclude=node_modules` 無差異。兩次命令均為前台一次性：

```sh
TEST_DATABASE_URL='postgres://lemon:<password>@127.0.0.1:5433/lemon' \
E2E_ARTIFACT_DIR=/tmp/e2e-orphan-artifacts \
node /tmp/e2e-orphan-runtime.5ZhyYL/e2e/run.mjs < /dev/null
```

第 1 次：

```text
2026-12-29T17:01:14.379Z ORPHAN_ASSERT orphans=0 killed=0 remaining=0 scope=current_run
2026-12-29T17:01:14.433Z CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
2026-12-29T17:01:14.434Z E2E_PASS duration_ms=9556 evidence=/tmp/e2e-orphan-artifacts/evidence-6176-9be5326e0509.json
```

第 2 次：

```text
2026-12-29T17:01:36.721Z ORPHAN_ASSERT orphans=0 killed=0 remaining=0 scope=current_run
2026-12-29T17:01:36.775Z CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
2026-12-29T17:01:36.776Z E2E_PASS duration_ms=9040 evidence=/tmp/e2e-orphan-artifacts/evidence-6653-2b650062f63a.json
```

兩次完整業務流程、PDF、webhook、secret scan 均通過；以上 `orphans=0` 是在修正並驗證真 `ps` parser 後重新計算，並非沿用早期無效結果。

## 5. 反向實測（真 ppid=1 Chrome，先 kill 再 fail）

命令加 `E2E_ORPHAN_FIXTURE=1`，其餘與正常 run 相同。實際輸出：

```text
2026-12-29T16:59:52.708Z ORPHAN_FIXTURE_READY pid=5643 ppid=1 scope=current_run
2026-12-29T16:59:59.537Z STEP8_PASS ... sensitive_hits=0 ... artifact_secret_hits=0
2026-12-29T16:59:59.704Z DB_DROP name=lemon_e2e_5523_4725af621f8d verified=true
2026-12-29T16:59:59.753Z ORPHAN_ASSERT orphans=1 killed=1 remaining=0 scope=current_run
2026-12-29T16:59:59.808Z CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
2026-12-29T16:59:59.808Z E2E_CLEANUP_FAIL Error: E2E_FATAL: cleanup failed: current-run orphan Chrome detected (killed before reporting): 5643
2026-12-29T16:59:59.809Z E2E_EXIT code=1 duration_ms=9374
```

shell 實得 exit 1；fixture 已被 kill，沒有殘留。

### 開發期間抓到並修正的真 bug

首次反向 run 暴露 `lstart` parser destructuring 多一個位置，令真 process table 被丟棄；該輪 fixture timeout，留下 PID 4187。沒有把此前正常 run 的 `orphans=0` 當有效證據。新增真 `ps` row parser probe 先紅後綠，修正後直接偵測到：

```text
[{"pid":4187,"ppid":1,"startedAt":1798563529000}]
ORPHAN_RECOVERY orphans=1 killed=1 remaining=0 pids=4187
```

該 PID 屬本次測試產生，已由同一 reaper 清走；之後才重做上述兩次正向及完整反向驗收。

## 6. 錯誤 Chrome path 沒有回歸

```text
CHROME_PATH=/nonexistent node /tmp/e2e-orphan-runtime.5ZhyYL/e2e/run.mjs
2026-12-29T17:01:44.721Z E2E_FAIL Error: E2E_FATAL: CHROME_PATH points to a missing Chrome/Chromium executable: /nonexistent; explicit overrides never fall back
2026-12-29T17:01:44.740Z ORPHAN_ASSERT orphans=0 killed=0 remaining=0 scope=current_run
2026-12-29T17:01:44.782Z CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
2026-12-29T17:01:44.783Z E2E_EXIT code=1 duration_ms=83
```

shell 實得 exit 1。

## 7. Rust 全量閘

逐條前台執行；全量 `cargo test` 各只跑一次（合共 2 次，低於上限 3）：

| 命令 | 結果 |
|---|---|
| `cargo fmt --all --check` | exit 0，無輸出 |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0，`Finished ... in 16.85s` |
| `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | exit 0，`Finished ... in 4.21s` |
| `cargo test --workspace --no-fail-fast` | **CE passed=256 failed=0** |
| `cargo test -p lt-api --features ee --no-fail-fast` | **EE passed=244 failed=0** |

CE／EE 總數由完整 log 的每條 `test result: ok.` 累加；兩份 log 的非 ok test result 均為 0。

## 8. 主機清理及禁區

E2E 後主機實查：

```text
HOST_HEADLESS_CHROME_COUNT=0
LEMON_E2E_DATABASES=0
LEMON_E2E_IDLE_IN_TRANSACTION=0
ALL_IDLE_IN_TRANSACTION=0
E2E_PORTS
18130 free
18131 free
18132 free
```

以任務開始時 `/tmp/e2e-orphan-baseline-1428` 的 SHA-256 manifests 對照最終 tree：

```text
FORBIDDEN_IDENTICAL crates.sha256 files=167
FORBIDDEN_IDENTICAL docker.sha256 files=4
FORBIDDEN_IDENTICAL docs.sha256 files=48
FORBIDDEN_IDENTICAL guides.sha256 files=5
FORBIDDEN_IDENTICAL infra.sha256 files=24
FORBIDDEN_IDENTICAL pos-terminal.sha256 files=62
FORBIDDEN_IDENTICAL prototype.sha256 files=52
FORBIDDEN_IDENTICAL root.sha256 files=5
FORBIDDEN_IDENTICAL web-admin.sha256 files=40
FORBIDDEN_IDENTICAL .github.sha256 files=1
MIGRATION_FILES=32
```

因此 `docs/**`（包括 coordinator 兩帳檔也沒有被本 worker 改）、`prototype/**`、根 `README.md`／`ENGINEERING.md`／compose、`.env.example`、`guides/**`、`web-admin/**`、`pos-terminal/**`、`infra/**`、`.github/**`、`docker/**`、`crates/**` 全部零差異；32 個既有 migration 亦逐位元組相同。沒有跑根 `docker compose`，沒有 git add/commit/push/stash，沒有刪檔。

## 9. 界線及殘留風險

- **不清理以往 run 的孤兒**：這是刻意安全界線，避免誤殺其他 session；操作者須核實舊 PID 後手動清理。
- **runner 被 `SIGKILL` 時無法跑 `finally`**：本補洞覆蓋正常結束、業務失敗及可執行 cleanup 的中斷，不能保證強殺 runner 時即時收尾。
- **一秒時間精度**：`ps lstart` 無毫秒，所以包含 run 開始的同一秒；runId profile root 使同一秒的其他 Chrome 也不會被納入。
- **PID reuse 的極小 race**：掃描至 `kill(pid)` 之間理論上可能換 PID；實務上由即時清理、runId 隨機目錄、`ppid`／`lstart`／full command 多重匹配把風險壓低，但沒有聲稱是原子 process-handle API。
- **profile 診斷檔會保留**：自訂 `userDataDir` 留在 artifact dir；本任務禁止刪檔，所以沒有自動移除。這是磁碟診斷資料，不是仍在執行的 process。
- **平台覆蓋**：真機證據來自本機 macOS `ps lstart`＋Google Chrome；parser／command pattern 同時支援常見 Linux Chromium 名稱，但沒有在本輪取得 Linux 實機證據。

## 10. 指定輸入文件缺漏

任務指定必讀 `reports/E2E-coverage-review.md`，但本 worktree 及當時可見的兄弟 worktree 路徑均找不到該檔（`find /Users/apple/orca/workspaces/open-lemontree -path '*/reports/E2E-coverage-review.md'` 無結果）。沒有假稱讀過；實作依任務逐項 AC、完整 `e2e/run.mjs`、`e2e/README.md` 及現有 hardening tests 進行。
