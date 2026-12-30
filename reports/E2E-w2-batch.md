# E2E W2 同一 claim batch 加硬（M-01 / PLG-S6）

> 日期：2026-12-30（HKT）　範圍：`e2e/**`；產品碼只在指定 mutation 期間臨時改動，已逐位元組還原。
> 目標：證明同一個 `plugin_claim_deliveries` transaction 內，停用壞插件被結算後，排在其後的健康 delivery 仍會真派 HTTP。

## 0. 結果

**PASS。** W2 不再依賴「下一張健康 event 恰好趕得上壞 retry」，而是同一張 event 的兩個插件首次都回 500，再把兩條真 pending retry 原子對齊到同一個未來 poll 窗口。

- 同 batch 證明：健康 attempt 2 的 `signed_at` 與壞 delivery 的 `dead_letter updated_at` **完全相等**。
- 指定 mutation（停用插件 `raise`）實跑：**W1 綠、W2 紅、process exit 1**。
- 還原後連跑兩次完整 E2E：`E2E_PASS duration_ms=16787`、`E2E_PASS duration_ms=15766`。
- CE 256／EE 244 全綠；fmt、CE/EE clippy、OpenAPI diff 全過。
- `crates/**` 與指定禁區 checksum diff=0；一次性 E2E DB、server process、三個 port 均 0 殘留。

修改檔：

1. `e2e/plugin-failures.mjs`：W2 fixture、同批 SQL evidence 及硬斷言。
2. `e2e/run.mjs`：新增 `retryThenOk` mock behavior（首次 500，開關切換後 200）。
3. `e2e/README.md`：更新 W2 的「同一 claim batch」契約。
4. `reports/E2E-w2-batch.md`：本證據報告。

## 1. 點樣穩定製造同一個 claim batch

### 1.1 Fixture 順序

1. A／B 經真 API 註冊，均訂閱 `product.updated`。
2. 同一張 product update 令兩者首次都真回 HTTP 500；DB 均為 `pending / attempt_count=1`。
3. 初次 claim 本身亦斷言兩個 attempt 1 的 `signed_at` 相等。
4. 真 API `DELETE` 停用 A；B 的 mock 切換為下一次回 200。
5. 一次性 DB 在同一個 `DO` statement／transaction 內，兩次呼叫**現有** `plugin_schedule_retry` SECURITY DEFINER 原語：A due=`now()+250ms`，B due=A+1µs。這只對齊 `next_attempt_at`，不改 status、attempt、HTTP response 或交付結果。
6. 兩個 due 在同一個 50ms poll 窗口到期；A 早 1µs，配合產品 `ORDER BY next_attempt_at,id` 確保壞行先處理。

實際排程 SQL（ID 由每輪真 delivery row 代入）：

```sql
do $$
declare v_due timestamptz=now()+interval '250 milliseconds';
begin
  perform plugin_schedule_retry('<bad-delivery-id>',v_due);
  perform plugin_schedule_retry('<good-delivery-id>',v_due+interval '1 microsecond');
end $$;
```

> 開發時曾先嘗試直接 `UPDATE webhook_deliveries`，被產品 `plugin_guard_delivery_write` 正確拒絕（`direct webhook delivery writes are forbidden`）。因此最終改用既有 definer 排程原語，沒有停用 trigger、繞過權限或直接寫交付狀態。

### 1.2 「同一批」嘅判定準則

`plugin_claim_deliveries` 在一次 SQL call／transaction 內：

- 對停用 A 執行 `updated_at=now()`，單獨轉 `dead_letter`；
- 對健康 B 建立 attempt 2，`signed_at=now()`。

PostgreSQL `now()` 是 **transaction start time**，同一 transaction 內固定。因此：

```text
B attempt2.signed_at == A dead_letter.updated_at
```

就是兩行由同一次 `plugin_claim_deliveries` 處理的證明，**不是**「兩個時間好接近所以當同批」。若壞行 `raise` 或 `break` 令健康行延到下一批，兩個 timestamp 會不同，W2 必紅。

核心斷言 SQL：

```sql
select json_build_object(
  'bad_dead_letter_updated_at',
    (select updated_at from webhook_deliveries where id='<bad-delivery-id>'),
  'good_retry_signed_at',
    (select signed_at from webhook_delivery_attempts
     where delivery_id='<good-delivery-id>' and attempt_no=2),
  'same_claim_transaction',
    (select d.updated_at=a.signed_at
     from webhook_deliveries d
     join webhook_delivery_attempts a
       on a.delivery_id='<good-delivery-id>' and a.attempt_no=2
     where d.id='<bad-delivery-id>'));
```

## 2. 實跑證據（還原後 run 1）

指令：

```sh
TEST_DATABASE_URL='postgres://lemon:<password>@127.0.0.1:5433/lemon' \
E2E_ARTIFACT_DIR=/tmp/open-lemontree-e2e-w2batch-restored1 \
E2E_LOG_FILE=/tmp/w2batch-evidence/e2e-restored1.log \
node e2e/run.mjs
```

### 2.1 首次同批、retry 排程、attempt 次序

```text
DB_ASSERT w2_initial_shared_claim {
  "bad_first_signed_at":"2026-12-29T18:05:48.246167+00:00",
  "good_first_signed_at":"2026-12-29T18:05:48.246167+00:00",
  "same_claim_transaction":true
}

DB_ASSERT w2_same_batch_retry_schedule {
  "bad_next_attempt_at":"2026-12-29T18:05:48.706758+00:00",
  "good_next_attempt_at":"2026-12-29T18:05:48.706759+00:00",
  "bad_precedes_good":true,
  "one_microsecond_apart":true,
  "both_pending":true
}

DB_ASSERT w2_same_claim_batch {
  "bad_status":"dead_letter",
  "bad_dead_letter_updated_at":"2026-12-29T18:05:48.734702+00:00",
  "bad_attempts":[
    {"attempt_no":1,"signed_at":"2026-12-29T18:05:48.246167+00:00",
     "completed_at":"2026-12-29T18:05:48.248893+00:00","status_code":500}
  ],
  "good_attempts":[
    {"attempt_no":1,"signed_at":"2026-12-29T18:05:48.246167+00:00",
     "completed_at":"2026-12-29T18:05:48.25042+00:00","status_code":500},
    {"attempt_no":2,"signed_at":"2026-12-29T18:05:48.734702+00:00",
     "completed_at":"2026-12-29T18:05:48.740521+00:00","status_code":200}
  ],
  "good_retry_signed_at":"2026-12-29T18:05:48.734702+00:00",
  "same_claim_transaction":true,
  "good_completed_after_bad_dead_letter":true
}
```

解讀：壞行在 `48.734702` 被結算；健康 attempt 2 在同一 claim timestamp 建立，並在其後 `48.740521` 完成真 HTTP 200。壞插件沒有第二條 attempt／HTTP；健康插件 `attempt_count=2 / delivered`。

### 2.2 新 W2 輸出

```text
W2: bad plugin did not stall org in the same claim batch
W2_BATCH_ASSERT same_claim_transaction=true bad_dead_letter_updated_at=2026-12-29T18:05:48.734702+00:00 good_retry_signed_at=2026-12-29T18:05:48.734702+00:00 good_attempt_no=2
W2_PASS bad_status=dead_letter bad_http=1 good_status=pending(1),delivered(2) good_http=2 same_claim_batch=true good_pending=0 new_bad_deliveries=0
```

其他原有守門仍綠：8 階段全部 `STEP1_PASS` 至 `STEP8_PASS`，S1–S7 全綠，W1／W3／W4 全綠。

## 3. Mutation 實證（指定 PLG-S6 bug）

臨時把 `plugin_claim_deliveries` 的「單筆 dead_letter + `continue`」改為：

```sql
raise exception 'plugin % is inactive or signing secret is missing', v_delivery.plugin_id;
```

重新 `cargo build -p lt-api --bin lt-server --features ee` 後跑完整 E2E。 mutation run 的排程證據仍明確顯示兩者同時到期：

```text
W1_PASS statuses=pending(1),pending(2),dead_letter(3),delivered(manual-resend attempt=1) ...
DB_ASSERT w2_initial_shared_claim {"bad_first_signed_at":"2026-12-29T18:04:42.711649+00:00","good_first_signed_at":"2026-12-29T18:04:42.711649+00:00","same_claim_transaction":true}
DB_ASSERT w2_same_batch_retry_schedule {"bad_next_attempt_at":"2026-12-29T18:04:43.213496+00:00","good_next_attempt_at":"2026-12-29T18:04:43.213497+00:00","bad_precedes_good":true,"one_microsecond_apart":true,"both_pending":true}
```

W2 紅原文：

```text
2026-12-29T18:05:03.101Z E2E_FAIL Error: E2E_FATAL: W2 healthy retry in same claim batch as disabled bad plugin timed out after 20000ms
    at async runW2 (…/e2e/plugin-failures.mjs:213:21)
2026-12-29T18:05:03.352Z ORPHAN_ASSERT orphans=0 killed=0 remaining=0 scope=current_run
2026-12-29T18:05:03.352Z CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
2026-12-29T18:05:03.352Z E2E_EXIT code=1 duration_ms=34489
MUTATION_E2E_PROCESS_EXIT=1
```

server log 同時反覆出現：

```text
webhook dispatcher database failure error=... plugin 5bcc18be-b4dc-44fd-b952-f4a4681174d2 is inactive or signing secret is missing
webhook worker iteration failed error=InternalError: Webhook 派送資料庫操作失敗
```

這證明紅不是跨 batch 假象：fixture 已把壞行排在健康行之前 1µs，mutation 令健康 attempt 2 永遠沒有出現；W1 仍綠。

還原證據：

```text
mutation 前：0932748be5c303a1d47bf4327c17cb8655a8c892e00f8b14876ea503c876df26
mutation 中：57e27ec7c5a29fd32136146c712320102b935f2765135b111f1c50d135e07056
還原後：0932748be5c303a1d47bf4327c17cb8655a8c892e00f8b14876ea503c876df26
MIGRATION_RESTORED_BYTE_IDENTICAL
CRATES_TREE_BYTE_IDENTICAL_TO_PRE_MUTATION
```

`crates/` 全部 167 個檔案的 SHA-256 manifest 在 mutation 前與最終還原後 `diff=0`，包括所有既有 migration。

## 4. 還原後連續兩次完整 E2E

### Run 1

```text
W2_BATCH_ASSERT same_claim_transaction=true bad_dead_letter_updated_at=2026-12-29T18:05:48.734702+00:00 good_retry_signed_at=2026-12-29T18:05:48.734702+00:00 good_attempt_no=2
W2_PASS bad_status=dead_letter bad_http=1 good_status=pending(1),delivered(2) good_http=2 same_claim_batch=true good_pending=0 new_bad_deliveries=0
ORPHAN_ASSERT orphans=0 killed=0 remaining=0 scope=current_run
CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
SECRET_SCAN_ASSERT keyword_hits=0 exact_value_hits=0 stored_values_checked=116 evidence_and_text_logs=true
E2E_PASS duration_ms=16787 evidence=/tmp/open-lemontree-e2e-w2batch-restored1/evidence-60087-3de2cf7f8f18.json
RESTORED_E2E_1_PROCESS_EXIT=0
```

### Run 2

```text
DB_ASSERT w2_same_claim_batch {"bad_status":"dead_letter","bad_dead_letter_updated_at":"2026-12-29T18:06:24.934849+00:00","bad_attempts":[{"attempt_no":1,"signed_at":"2026-12-29T18:06:24.39403+00:00","completed_at":"2026-12-29T18:06:24.397252+00:00","status_code":500}],"good_attempts":[{"attempt_no":1,"signed_at":"2026-12-29T18:06:24.39403+00:00","completed_at":"2026-12-29T18:06:24.398283+00:00","status_code":500},{"attempt_no":2,"signed_at":"2026-12-29T18:06:24.934849+00:00","completed_at":"2026-12-29T18:06:24.94237+00:00","status_code":200}],"good_retry_signed_at":"2026-12-29T18:06:24.934849+00:00","same_claim_transaction":true,"good_completed_after_bad_dead_letter":true}
W2_BATCH_ASSERT same_claim_transaction=true bad_dead_letter_updated_at=2026-12-29T18:06:24.934849+00:00 good_retry_signed_at=2026-12-29T18:06:24.934849+00:00 good_attempt_no=2
W2_PASS bad_status=dead_letter bad_http=1 good_status=pending(1),delivered(2) good_http=2 same_claim_batch=true good_pending=0 new_bad_deliveries=0
ORPHAN_ASSERT orphans=0 killed=0 remaining=0 scope=current_run
CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
SECRET_SCAN_ASSERT keyword_hits=0 exact_value_hits=0 stored_values_checked=116 evidence_and_text_logs=true
E2E_PASS duration_ms=15766 evidence=/tmp/open-lemontree-e2e-w2batch-restored2/evidence-60911-5f679f4a800d.json
RESTORED_E2E_2_PROCESS_EXIT=0
```

兩次都由真查 process／port／DB／idle transaction 計出清理數字，不是硬寫 0；最終另查：

```text
lemon_e2e_databases=0
lt_server_processes=0
e2e_ports=0 listeners
```

## 5. 負面 preflight

```sh
CHROME_PATH=/nonexistent TEST_DATABASE_URL='postgres://lemon:<password>@127.0.0.1:5433/lemon' node e2e/run.mjs
```

```text
E2E_FAIL Error: E2E_FATAL: CHROME_PATH points to a missing Chrome/Chromium executable: /nonexistent; explicit overrides never fall back
ORPHAN_ASSERT orphans=0 killed=0 remaining=0 scope=current_run
CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
E2E_EXIT code=1 duration_ms=99
BAD_CHROME_PROCESS_EXIT=1
```

## 6. Gate 1–3 與全量回歸

### Gate 1（先紅後綠）

- Baseline：`node --test e2e/hardening.test.mjs`＝12/12；完整 E2E＝`E2E_PASS duration_ms=19673`。
- 紅：上述指定 mutation，`W1_PASS` + W2 timeout + `E2E_EXIT code=1`。
- 綠：還原後兩次完整 E2E 均 exit 0，並有同 transaction timestamp 證據。

### Gate 2（lint / syntax）

```text
node --check e2e/plugin-failures.mjs                    exit 0
node --check e2e/run.mjs                               exit 0
cargo fmt --all --check                                CARGO_FMT_EXIT=0
cargo clippy --workspace --all-targets -- -D warnings  CLIPPY_CE_EXIT=0（零 warning）
cargo clippy -p lt-api --all-targets --features ee -- -D warnings
                                                       CLIPPY_EE_EXIT=0（零 warning）
```

### Gate 3（regression）

```text
node --test e2e/hardening.test.mjs                     12 passed / 0 failed
cargo test --workspace --no-fail-fast                  CE_BINARIES=65 passed=256 failed=0
cargo test -p lt-api --features ee --no-fail-fast      EE_BINARIES=33 passed=244 failed=0
cargo run -q -p lt-api --bin gen-openapi -- /tmp/w2batch-evidence/openapi-generated.json
diff openapi/openapi.json /tmp/w2batch-evidence/openapi-generated.json
                                                       OPENAPI_DIFF_0
```

OpenAPI 雙方 SHA-256 均為 `0eeacde815e002852681bcbad06238922794648210f5edacd2aa8f605a158648`。

> 操作記錄：第一次 CE 全量測試漏帶 `TEST_DATABASE_URL`，因此整合測試按設計 fail-loud（65 binaries 合計 71 passed／185 failed，總數仍 256）；補上指定 env 後同一指令實跑為 **256 passed／0 failed**。這是測試環境設定錯誤，不是產品或本次 W2 改動失敗。全量 `cargo test --workspace` 共跑 2 次，未超過 3 次上限。

原 8 階段／S1–S7／W1／W3／W4 沒有刪改斷言；`run.mjs` 對舊情境只新增一個 mock behavior 分支。W2 自身則把原本較弱的跨 event 終態檢查改成更強的同 event retry＋同 transaction 斷言。

## 7. 禁區與檔案完整性

開始前與完成後均以相對路徑排序的 SHA-256 manifest 比對：

```text
CRATES_FINAL_DIFF_0 (includes all existing migrations)
FORBIDDEN_PATHS_FINAL_DIFF_0
```

覆蓋：`docs/**`（只排除 coordinator 的 `docs/orca-run.md`、`docs/trust-log.md`）、`prototype/**`、根 `README.md`、`ENGINEERING.md`、根 compose、`.env.example`、`guides/**`、`web-admin/**`、`pos-terminal/**`、`infra/**`、`.github/**`、`docker/**`。`node_modules`／`dist` 不屬源檔，未納入 manifest；`npm ci` 只準備 E2E 所需依賴。

最終只有上述三個 `e2e/` 源檔及本報告是本次工作內容；沒有 `git add/commit/push/stash`，沒有跑根 `docker compose`，沒有對 live `lemon` 做業務流量，也沒有 kill 非本次 run 的 process。
