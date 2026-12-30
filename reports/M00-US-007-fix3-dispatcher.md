# M00-US-007 fix3 — shipping dispatcher 收尾報告

日期：2026-12-28（UTC）  
工作區：`us-007-fix3-dispatcher`

## 1. 根因與修正範圍

### 根因

`lt_plugins::dispatcher::spawn_worker` 已存在，但出貨二進位 `lt-server` 沒有任何 call site。M07 測試自行建立 `Dispatcher` 並呼叫 `run_once`，所以測試全綠亦不能證明 server 會消費 outbox。

### 逐檔修正（只有以下 5 個源碼／測試檔）

1. `crates/lt-api/src/bin/server.rs`
   - 在 `build_router_with(state)` 後、HTTP `serve` 前啟動共用 dispatcher startup helper。
   - 明確使用 migration/definer pool，不用受限 runtime HTTP pool。
   - Axum graceful shutdown 後等待 dispatcher 停止；HTTP serve error 亦會先關 worker 再退出。
2. `crates/lt-api/src/dispatcher.rs`（新增）
   - `DispatcherSettings`：預設 poll 1000ms、request timeout 5000ms、base/max delay 60/3600s、4 attempts。
   - 可由 `LT_PLUGIN_DISPATCH_POLL_INTERVAL_MS`、`LT_PLUGIN_DISPATCH_REQUEST_TIMEOUT_MS`、`LT_PLUGIN_DISPATCH_BASE_DELAY_SECONDS`、`LT_PLUGIN_DISPATCH_MAX_DELAY_SECONDS`、`LT_PLUGIN_DISPATCH_MAX_ATTEMPTS` 調整。
   - 無效單項具名 log 並回退該項預設；worker 建立失敗只記錄錯誤並繼續核心 API，不令 server 啟動失敗。選擇此降級而非 fail-fast，因 webhook 是非核心背景能力，且任務明確要求不得拖垮 server。
   - `DispatcherWorker::shutdown` 提供可控停止；Drop 亦 abort，避免遺忘關閉時洩漏輪詢。
3. `crates/lt-plugins/src/dispatcher.rs`
   - 只新增 `spawn_worker_with_shutdown` API；原 `spawn_worker`、`Dispatcher`、outbox query、HMAC、重試及 DB 行為不變。
4. `crates/lt-api/src/lib.rs`
   - 匯出共用 `dispatcher` startup module。
5. `crates/lt-api/tests/m00_us_007_dispatcher_startup.rs`（新增）
   - 真 PostgreSQL、真 HTTP receiver、`build_router_with`、與 server 共用的 `start_dispatcher`。
   - 測試沒有呼叫 `Dispatcher::run_once` 或 `spawn_worker`，避免再次只覆蓋測試自建 worker。

沒有修改 M08／M09 實作、API contract 或 migration。`LT_AUDIT_HMAC_SECRET` 原本已在 server startup 載入；HMAC secret 原本已由 DB definer 使用。今次實跑未發現其他「只有測試會做」的 M07 出貨 gap。

## 2. 修前重現（真實 `lt-server`）

指令：`bash plugins/examples/jewelry-gia/e2e.sh`

```text
{"status":"ok","version":"0.1.0","database":{"status":"ok","latency_ms":0,"applied_migrations":1}}
SETUP RESPONSE=... organization.id=bf7295be-1621-47af-910e-0e9ee8fd18b5 ...
{"status":"ok","plugin":"jewelry-gia"}
TRIGGER product.updated 89c86c13-3f6d-4f01-ab7e-d0041b3ada23
Plugin did not produce verified execution record
{"plugin":"jewelry-gia","listening":19100,...}

Command exited with code 1
```

## 3. 修後原 GIA E2E

同一指令重跑，實際結果：

```text
TRIGGER product.updated 4ae03e05-df32-4227-b55b-02971f2ee7f4
valid
{"recorded_at":"2026-12-28T19:16:38.998Z","event_id":"1ff2a7cf-a329-48fc-bce1-4e5ddb577cf6","product_id":"4ae03e05-df32-4227-b55b-02971f2ee7f4","certificate":"GIA-24891022","signature_verified":true,"action":"verified","result":"valid","reason":"format_ok"}

RAW DB RESULT
 4ae03e05-df32-4227-b55b-02971f2ee7f4 | {"gia_status": "valid", "gia_certificate": "GIA-24891022"}

DELIVERY LOG
 product.updated | delivered | 1

REPLAY/BAD SIGNATURE HTTP=401 BODY={"error":"invalid_signature_or_replay"}
E2E PASS: signature verified; scoped read/write; DB gia_status=valid
```

完整輸出：`reports/M00-US-007-e2e-evidence.txt`。

## 4. 真 server：重試 → 死信 → 手動重送

以實際 `target/debug/lt-server`、50ms poll、1s base delay、8s max delay、4 attempts 跑獨立 schema。receiver 前四次回 HTTP 500，第五次回 200。

### DB 狀態與 receiver 真時間戳

```text
ATTEMPT_1 db=pending|1|690dc694-e82d-4a4a-8a98-fa11d8fff32a|next=2026-12-28 19:17:02.182787+00
ATTEMPT_2 db=pending|2|690dc694-e82d-4a4a-8a98-fa11d8fff32a|next=2026-12-28 19:17:04.218694+00
ATTEMPT_3 db=pending|3|690dc694-e82d-4a4a-8a98-fa11d8fff32a|next=2026-12-28 19:17:08.264204+00
ATTEMPT_4 db=dead_letter|4|690dc694-e82d-4a4a-8a98-fa11d8fff32a

attempt=1 received_at=2026-12-28T19:17:01.182Z http_status=500
attempt=2 received_at=2026-12-28T19:17:02.217Z http_status=500
attempt=3 received_at=2026-12-28T19:17:04.263Z http_status=500
attempt=4 received_at=2026-12-28T19:17:08.285Z http_status=500
ACTUAL_INTERVAL_1_TO_2_MS=1035
ACTUAL_INTERVAL_2_TO_3_MS=2046
ACTUAL_INTERVAL_3_TO_4_MS=4022
```

### 手動重送

```text
MANUAL_RESEND delivery_id=a02a2755-8115-465f-958a-e7180875874a
original_event_id=690dc694-e82d-4a4a-8a98-fa11d8fff32a
RESEND_RESPONSE.event_id=690dc694-e82d-4a4a-8a98-fa11d8fff32a
RESEND_RESPONSE.resend_count=1
attempt=5 received_at=2026-12-28T19:17:08.504Z http_status=200
FINAL_DELIVERY=delivered|690dc694-e82d-4a4a-8a98-fa11d8fff32a|1|5
RETRY_E2E_PASS attempts=4 dead_letter=true manual_resend=delivered event_preserved=true total_http_attempts=5
```

Server 關閉日誌亦證明可控 shutdown：

```text
INFO lt_api::dispatcher: webhook dispatcher started with migration pool poll_interval_ms=50
INFO lt_plugins::dispatcher: webhook dispatcher stopped
```

完整輸出：`reports/M00-US-007-fix3-retry-evidence.txt`；原始 receiver 記錄：`reports/M00-US-007-fix3-retry-attempts.jsonl`。

## 5. 出貨 startup 回歸探針

測試：`m07_shipping_startup_builds_router_and_dispatches_outbox`

指令：

```sh
TEST_DATABASE_URL=... cargo test -p lt-api --test m00_us_007_dispatcher_startup -- --nocapture
```

實際輸出：

```text
M07_SHIPPING_STARTUP_DELIVERY event_id=78382d9c-7cfd-4f90-a8d4-07909c078b6a status=delivered attempt_count=1 signature_verified=true
test m07_shipping_startup_builds_router_and_dispatches_outbox ... ok
test result: ok. 1 passed; 0 failed
```

TDD 紅證據：加入測試後、實作前，compiler 報 `unresolved import lt_api::dispatcher`（E0432）；實作後轉為上述真派送綠測試。

## 6. Rust quality gates

### fmt / clippy

```text
cargo fmt --all --check
CARGO_FMT_CHECK=PASS

cargo clippy --workspace --all-targets -- -D warnings
Finished dev profile ... (0 warnings, exit 0)
```

### `cargo test --workspace`

只跑了 1 次全量 workspace（上限 2 次）：**231 passed / 0 failed**，即 baseline 230 + 新探針 1。

非零 test binary 分佈：

```text
lt-accounting tests/domain.rs                                      3
lt-api tests/api.rs                                                5
lt-api tests/error_envelope.rs                                     3
lt-api tests/m00_us_001.rs                                         8
lt-api tests/m00_us_002.rs                                         9
lt-api tests/m00_us_003.rs                                        12
lt-api tests/m00_us_004.rs                                        18
lt-api tests/m00_us_005a.rs                                       20
lt-api tests/m00_us_005a_review.rs                                18
lt-api tests/m00_us_006.rs                                        18
lt-api tests/m00_us_006_review_fixes.rs                            1
lt-api tests/m00_us_007.rs                                        17
lt-api tests/m00_us_007_dispatcher_startup.rs                      1 (new)
lt-api tests/m00_us_008_ce.rs                                      1
lt-api tests/m00_us_008_hardening.rs                               6
lt-api tests/m00_us_010.rs                                        14
lt-api tests/m00_us_010_provisioning.rs                            2
lt-api tests/m00_us_010_review_fixes.rs                           10
lt-api tests/m00_us_010_shell_provisioning.rs                      1
lt-api tests/m00_us_011.rs                                         8
lt-api tests/m00_us_011_review_fixes.rs                            4
lt-api tests/server_startup.rs                                     3
lt-catalog tests/csv_io.rs                                         3
lt-core tests/core.rs                                              6
lt-enterprise tests/enterprise.rs                                  3
lt-events tests/events.rs                                          4
lt-foundation src/lib.rs                                           2
lt-foundation tests/auth.rs                                        4
lt-foundation tests/config.rs                                      8
lt-foundation tests/setup.rs                                       8
lt-inventory src/lib.rs                                            2
lt-plugins tests/m07_unit.rs                                       4
lt-pos src/lib.rs                                                  3
lt-purchasing src/lib.rs                                           2
TOTAL                                                            231
```

其餘 lib/bin/test target（包括 `lt-api src/lib.rs`、`gen-openapi`、`lt-server`、`m00_us_008.rs`、`role_guard.rs`、`license_ee.rs` 及 doc-tests）均為 0 tests、0 failed。

### `cargo test -p lt-api --features ee`

**186 passed / 0 failed**，即 baseline 185 + 新探針 1。分佈與上表 lt-api 相同，但 `tests/m00_us_008.rs` 為 7，其餘非零 targets 為：

```text
api 5; error_envelope 3; us_001 8; us_002 9; us_003 12; us_004 18;
us_005a 20; us_005a_review 18; us_006 18; us_006_review_fixes 1;
us_007 17; us_007_dispatcher_startup 1; us_008 7; us_008_ce 1;
us_008_hardening 6; us_010 14; us_010_provisioning 2;
us_010_review_fixes 10; us_010_shell_provisioning 1; us_011 8;
us_011_review_fixes 4; server_startup 3. TOTAL 186.
```

原始輸出：`reports/M00-US-007-fix3-workspace-tests.txt`、`reports/M00-US-007-fix3-ee-tests.txt`。

## 7. OpenAPI / Redocly

```text
cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json
wrote openapi/openapi.json
cargo run -q -p lt-api --bin gen-openapi -- /tmp/M00-US-007-fix3-openapi.json
wrote /tmp/M00-US-007-fix3-openapi.json
OPENAPI_TMP_DIFF=0
npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json
openapi/openapi.json: validated in 65ms
Woohoo! Your API description is valid.
```

沒有 API contract 改動。

## 8. 前端四項（web-admin）

```text
npm ci                 added 48 packages, 0 vulnerabilities
npm run typecheck      PASS
npm run lint           PASS
npm test               25 tests, 25 pass, 0 fail
npm run build          PASS (35 modules transformed)
```

原始輸出：`reports/M00-US-007-fix3-web-admin.txt`。

## 9. 禁區與 migration

以任務開始時間（本地 2026-12-29 03:13）核查 mtime，以下沒有檔案被本任務觸碰：

- `docs/**`、`prototype/**`、`guides/**`、`pos-terminal/**`、`infra/**`、`.github/**`
- 根 `docker-compose.yml`、`.env*`、`README.md`、`ENGINEERING.md`
- 所有 `crates/*/migrations/*.sql`（22 個既有 migration）

同期實際源碼變更只有第 1 節列出的 5 個檔。migration SHA-256 manifest 在 `/tmp/M00-US-007-fix3-migrations.sha256`；scope 輸出在 `reports/M00-US-007-fix3-scope-check.txt`。

備註：工作區初始 git 狀態本身已有 `README.md` modified，且幾乎全部其他檔案為 untracked；這是任務開始前狀態，本任務沒有修改 README，亦沒有 add/commit/push/stash/delete。

## 10. 未完成項與殘留風險

- 未完成項：**無**。
- 所有指定驗證均已完成且全綠；沒有指令逾 10 分鐘。
- 部署需注意：無效 `LT_PLUGIN_DISPATCH_*` 會留下具名日誌；若組合令 retry policy 無效（例如 max delay 小於 base delay），核心 API 會繼續但 webhook worker 不啟動，這是有意的降級策略。
- 本任務沒有啟動根 Docker Compose；只用既有 PostgreSQL container、demo Node receiver 與真 `lt-server`。
