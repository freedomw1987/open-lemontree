# FIX-flake2-roles：移除共享叢集 `pg_roles` 總數斷言

## 結論

已修正 TEST-FLAKE-2 整個同類斷言：不再用共享 PostgreSQL 叢集的角色總數判斷測試有否污染，改為只斷言每個測試自己的 UUID 角色已回收。生產邏輯、migration、docker／scripts 均無改動；沒有使用 `#[ignore]`、`--test-threads=1` 或 serial 化。

驗收結果：並行 CE **6/6 全綠，每次 233 passed / 0 failed**；EE **3/3 全綠，每次 190 passed / 0 failed**。同一個外來角色干擾由修前穩定紅變成修後綠；test-only provisioning mutation 亦如期紅，還原後 SHA-256 完全一致。

## 1. 重現

環境：

```sh
export TEST_DATABASE_URL='postgres://lemon:***@127.0.0.1:5433/lemon'
```

### 1.1 自然並行 baseline

修前先跑 3 次 `cargo test --workspace --no-fail-fast` 及 2 次 `cargo test -p lt-api --features ee --no-fail-fast`：

| 次數 | CE 並行結果 | EE 結果 |
|---|---|---|
| 1 | 233 passed / 0 failed | 190 passed / 0 failed |
| 2 | 233 passed / 0 failed | 190 passed / 0 failed |
| 3 | 233 passed / 0 failed | — |

自然 baseline 今次沒有紅，不能因此否定 race；所以再用獨立 DB 連線製造可控干擾。

### 1.2 可重複的外來角色干擾（修前）

在 targeted test 開始約 0.4 秒後，由獨立 `docker exec ... psql` 連線建立 `flake2_external_overlap`，保持 5 秒再刪除。這角色完全不屬於被測試的 test binary，只模擬其他並行測試合法 create/drop role。

```text
$ cargo test -p lt-api --test m00_us_010_review_fixes \
    m05_runtime_role_provisioning_sql_is_idempotent_on_existing_schema -- --exact --nocapture
thread 'm05_runtime_role_provisioning_sql_is_idempotent_on_existing_schema' panicked at
  crates/lt-api/tests/m00_us_010_review_fixes.rs:679:5:
  left: 37
 right: 36
test m05_runtime_role_provisioning_sql_is_idempotent_on_existing_schema ... FAILED
test result: FAILED. 0 passed; 1 failed; 9 filtered out
cargo_exit=101
```

這直接證明斷言依賴其他 session 的無關角色，而非被測試行為失敗。

## 2. 涉及範圍

掃描到 3 個 test binary、7 個 unscoped `select count(*) from pg_roles` SQL 位置，以及 6 個總數前後相等斷言：

- `crates/lt-api/tests/m00_us_010_provisioning.rs`
  - 原 21、120–130：OP-1 provisioning 前後總數。
  - 原 142、162–173：panic guard 前後總數；原有 role-scoped `remaining=0` 與總數斷言重複。
- `crates/lt-api/tests/m00_us_010_shell_provisioning.rs`
  - 原 42–46、158–163：兩輪 shell provisioning 共用前後總數。
- `crates/lt-api/tests/m00_us_010_review_fixes.rs`
  - 原 476–482：全域 `role_count` helper。
  - 原 506、620–625；634、679；689、711：三個測試的前後總數。

`m00_us_008_hardening.rs` 沒有這類斷言。全 `crates/**/*.rs` 再掃描後，unscoped `select count(*) from pg_roles` 為 **0 matches**；只剩 `role_guard.rs` 內有 `where rolname=$1` 的局部查詢。

## 3. 修法（改前 → 改後）

新增共用測試 helper `crates/lt-api/tests/role_guard.rs:6–14`：

```rust
pub async fn assert_role_absent(pool: &PgPool, role: &str) {
    let remaining: i64 = sqlx::query_scalar(
        "select count(*) from pg_roles where rolname=$1"
    )
    .bind(role)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(remaining, 0, "temporary role 未回收：{role}");
}
```

| 測試 | 改前驗證 | 改後驗證 | 為何等價或更嚴 |
|---|---|---|---|
| `m00_us_010_provisioning.rs` OP-1（現 116） | 整個 cluster 在測試前後角色總數相等 | `drop role` 後，該測試的 `lt_runtime_op1_<uuid>` 必須精確為 0 筆 | 直接驗證本測試唯一建立的角色已回收；不受外來角色增減影響，亦不會被外來反向 delta 抵銷。原 LOGIN／NOLOGIN 修復、五項 role attributes、TCP connect、5/5 EXECUTE 全保留。 |
| 同檔 panic guard（現 145） | 先驗自己的 role 為 0，再驗全 cluster 總數不變 | 共用 helper 驗 `lt_panic_guard_<uuid>` 為 0 | 保留原 panic-safe cleanup 的核心斷言，移除重複且會誤傷的總數斷言。 |
| `m00_us_010_shell_provisioning.rs`（現 152–156） | 兩輪完成後才比較全 cluster 總數 | 每一輪 `drop role` 後立即驗自己的 `lt_shell_probe_<uuid>` 為 0 | 由寬鬆的兩輪淨數字，收緊成兩個具名角色各自即時回收。新建／既有 NOLOGIN 兩條路徑、attributes、function／table／secret grants 全保留。 |
| `m00_us_010_review_fixes.rs` 三個 role tests（現 612、667、698） | 全域 `role_count()` 前後相等 | 各自驗 `lt_runtime_probe_<uuid>`／`lt_provision_probe_<uuid>`／`lt_acl_probe_<uuid>` 為 0 | 精確綁定各測試資源；runtime 過帳／紅沖／權限阻擋、idempotent grants、PUBLIC=0／runtime=5 等原斷言全保留。 |
| `m00_us_006_review_fixes.rs`（現 156） | 手動 drop 後只 disarm guard | 同用 helper 驗 `lt_m06_least_<uuid>` 為 0 | 額外補強同類角色回收驗證，亦令共用 helper 在每一個引用它的 integration-test binary 都有使用，通過 `-D dead-code`。 |

### 修後同一干擾測試

外來 `flake2_external_overlap` 仍在測試期間重疊存在：

```text
test m05_runtime_role_provisioning_sql_is_idempotent_on_existing_schema ... ok
test result: ok. 1 passed; 0 failed; 9 filtered out; finished in 0.93s
cargo_exit=0
```

## 4. 可證偽 mutation

只在 `m00_us_010_review_fixes.rs` 的 test helper `provision_unique_role` 暫時加入：當 `FLAKE2_SKIP_PROVISION=1` 時提早 return，使 provisioning 不建立預期角色。沒有改生產檔。

```text
$ FLAKE2_SKIP_PROVISION=1 cargo test -p lt-api \
    --test m00_us_010_review_fixes \
    m05_review_l06_m04_and_m05_definer_functions_have_no_public_execute_and_runtime_grant \
    -- --exact --nocapture
thread 'm05_review_l06_m04_and_m05_definer_functions_have_no_public_execute_and_runtime_grant' panicked at
  crates/lt-api/tests/m00_us_010_review_fixes.rs:694:5:
  left: 0
 right: 5
test ... ... FAILED
test result: FAILED. 0 passed; 1 failed; 9 filtered out
cargo_exit=101 (expected)
```

這證明改完後，原本「provisioning 必須建立角色並授予五個 definer EXECUTE」的意圖仍可失效被捉到，不是放寬成永遠綠。

移除 mutation 後：

```text
crates/lt-api/tests/m00_us_010_review_fixes.rs: OK
11018ba66ee476e584d177d7b6700b11f601142df45bc1a17c234709061d927d  .../m00_us_010_review_fixes.rs
test result: ok. 1 passed; 0 failed; 9 filtered out
cargo_exit=0
```

上述 SHA-256 與 mutation 前完全相同；`FLAKE2_SKIP_PROVISION` 在源碼為 0 matches。

## 5. 硬性驗收輸出

全部用預設並行，沒有 `--test-threads=1`。每條命令均在 10 分鐘內完成。全 workspace 總共跑 9 次（修前 3＋修後 6），不超過 10 次上限。

### 5.1 CE：修後連續 6 次

命令：`cargo test --workspace --no-fail-fast`

| Run | 實測總數 | Exit |
|---|---|---|
| 1 | **233 passed / 0 failed / 0 ignored** | 0 |
| 2 | **233 passed / 0 failed / 0 ignored** | 0 |
| 3 | **233 passed / 0 failed / 0 ignored** | 0 |
| 4 | **233 passed / 0 failed / 0 ignored** | 0 |
| 5 | **233 passed / 0 failed / 0 ignored** | 0 |
| 6 | **233 passed / 0 failed / 0 ignored** | 0 |

### 5.2 EE：修後連續 3 次

命令：`cargo test -p lt-api --features ee --no-fail-fast`

| Run | 實測總數 | Exit |
|---|---|---|
| 1 | **190 passed / 0 failed / 0 ignored** | 0 |
| 2 | **190 passed / 0 failed / 0 ignored** | 0 |
| 3 | **190 passed / 0 failed / 0 ignored** | 0 |

### 5.3 Shell wrapper 真跑（補充）

一般 CE／EE run 的 shell test 在沒有 `LT_PROVISION_PG_TARGET` 時按原設計回報 `SKIPPED` 但通過。為免修改後該路徑只有語法覆蓋，另設：

```sh
export LT_PROVISION_PG_TARGET='127.0.0.1:5433'
export LT_PROVISION_PSQL='scripts/psql-direct-docker.sh'
cargo test -p lt-api --test m00_us_010_shell_provisioning --no-fail-fast -- --nocapture
```

```text
RUNTIME_ROLE_PROVISION=PASS role=lt_shell_probe_62278d25... schema=lt_test_f8862683...
M05_SHELL_ROLE_CLEANUP existing_nologin=false ... temporary_role_dropped=true
RUNTIME_ROLE_PROVISION=PASS role=lt_shell_probe_02dce2e3... schema=lt_test_0e4447ed...
M05_SHELL_ROLE_CLEANUP existing_nologin=true ... temporary_role_dropped=true
test result: ok. 1 passed; 0 failed; finished in 3.22s
cargo_exit=0
```

### 5.4 Format／Clippy

```text
cargo fmt --all -- --check
fmt_exit=0

cargo clippy --workspace --all-targets -- -D warnings
Finished `dev` profile ...
clippy_ce_exit=0

cargo clippy -p lt-api --features ee --all-targets -- -D warnings
Finished `dev` profile ...
clippy_ee_exit=0
```

Clippy 初次曾指出共用 helper 在 `m00_us_006_review_fixes` binary 未使用；已在該測試的手動 drop 後加入同一個精確回收斷言，最終 CE／EE clippy 都綠。沒有用 `allow(dead_code)` 掩蓋。

## 6. 禁區與改動清單

實際修改只有：

1. `crates/lt-api/tests/role_guard.rs`
2. `crates/lt-api/tests/m00_us_006_review_fixes.rs`
3. `crates/lt-api/tests/m00_us_010_provisioning.rs`
4. `crates/lt-api/tests/m00_us_010_shell_provisioning.rs`
5. `crates/lt-api/tests/m00_us_010_review_fixes.rs`
6. `reports/FIX-flake2-roles.md`（本報告）

沒有 `git add`、`commit`、`push`、`stash`，沒有刪檔，沒有跑 root docker compose，沒有改生產邏輯或既有 migration。

以任務開始時間 `2026-12-28 22:47 UTC` 掃描：所有既有 migration、`docs/**`、`prototype/**`、`README.md`、`ENGINEERING.md`、根 `docker-compose*.yml`、`.env*`、`guides/**`、`pos-terminal/**`、`infra/**`、`.github/**` 的修改時間命中皆為 **0**；同期 `crates/` 下只有上述五個測試檔被修改。

已為 24 個未改動的既有 migration 建立逐檔 SHA-256 manifest，manifest 本身 SHA-256 為：

```text
8e247bec2ad251f52d745c24c1fbc0047b9da98a3b820d5816571bf70d6f77c7
```

環境備註：這個工作區的 HEAD 只 tracking `README.md`，其餘源碼在任務開始時已全是 untracked，且 `README.md` 一開始已是 modified；因此不能用一般 `git diff` 對 untracked 源碼證明禁區差異。以上以實際寫入紀錄、開始時間 mtime 掃描及 migration checksum manifest 作證，沒有把預存的 `README.md` 改動當成本任務改動。

## 7. 未做／殘留風險

- 自然 baseline 的 3 次 CE／2 次 EE 沒有隨機紅；本次用可重複外來角色重疊證明病因，再用同一干擾驗證修復，沒有假稱自然重現成功。
- 這次只修 `pg_roles` 全叢集總數這個 flake class；其他 catalogue 全域計數或其他外部資源 race 不在本任務範圍。
- 預設 CE／EE 的 shell wrapper test 仍按原設計在無 direct target 時 skip；已另做真 wrapper 兩路徑測試，但 CI 若要有同樣覆蓋，需由 CI 環境提供對應變數，未在本任務改 CI。
- 沒有已知未修的本類斷言，亦沒有遺留 mutation；本任務建立的 targeted／forced／shell UUID 角色全部為 0 筆，`pg_roles` 總數由任務開始的 36 到收尾仍是 36。DB 另有 3 個任務前已存在的 `lt_shell_probe_*` 角色（本任務真跑的兩個 UUID 不是它們），未擅自清理別人的舊資料。
