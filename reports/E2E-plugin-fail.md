# E2E 插件派送失敗路徑（W1–W4）— 實作與實跑證據

日期：2026-12-29（UTC）  
工作區：`/Users/apple/orca/workspaces/open-lemontree/e2e-plugin-fail`  
範圍：`e2e/run.mjs`、新增 `e2e/plugin-failures.mjs`、`e2e/README.md`、本報告  
結論：**W1–W4 全部真 HTTP＋真 PostgreSQL 斷言；原 8 階段及 S1–S7 全保留；連跑 2 次全綠；PLG-S6 mutation 真紅後已還原。**

## 1. 實作內容

- mock receiver 改為按 path 綁定各插件獨立 HMAC secret，記錄 method、path、content-type、event-type、timestamp、event/envelope 內容、response status；原 `/events` 成功路徑不變。
- 新增可控行為：連續 500、永遠 500、200＋錯 response signature，以及健康 receiver。
- 所有 webhook log/evidence 只留 `signature_format=sha256:64hex`、獨立 HMAC 驗證結果及「wire signature/timestamp 與 DB attempt 相同」的 boolean；**原 signature 不寫 log/evidence**，原 Step 8 秘密掃描沒有削弱。
- W1–W4 集中在 `e2e/plugin-failures.mjs`，於原 Step 7 後、Step 8 前執行；沒有跳過或改寫原 Step 1–8／S1–S7。
- W4 的 org2 POS checkout 走真 HTTP API。由於既有 catalog／inventory／plugin 註冊仍是 first-org 實作，org2 identity、商品、FIFO stock 及額外 org2 receiver 只在一次性 DB 用 SQL／受控 definer function 建立；沒有改產品碼，亦沒有把這個邊界當成跨組織守門的豁免。

## 2. 最終兩次連跑

指令（兩次各自獨立 artifact/log，前台逐條跑）：

```sh
TEST_DATABASE_URL='postgres://lemon:***@127.0.0.1:5433/lemon' node e2e/run.mjs
```

| Run | 結果 | 耗時 | Evidence |
|---|---|---:|---|
| 修改前 baseline | `E2E_PASS` | 12,740 ms | `/tmp/e2e-plugin-fail-baseline/artifacts/evidence-14392-a263c6f187bc.json` |
| 最終 run 1 | `E2E_PASS` | **17,301 ms** | `/tmp/e2e-plugin-fail-final1/artifacts/evidence-20324-c476d50f5c1f.json` |
| 最終 run 2 | `E2E_PASS` | **16,571 ms** | `/tmp/e2e-plugin-fail-final2/artifacts/evidence-21157-66035e78be1e.json` |

兩次最終 run 均包含：

```text
STEP1_PASS … STEP8_PASS（全部）
S1_PASS / S2_PASS / S3_PASS / S4_PASS / S5_PASS / S6_PREVIOUS_PASS / S6_RETURN_PASS / S7_PASS
W1_PASS / W2_PASS / W3_PASS / W4_PASS
ORPHAN_ASSERT orphans=0 killed=0 remaining=0 scope=current_run
CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
SECRET_SCAN_ASSERT keyword_hits=0 exact_value_hits=0 stored_values_checked=120 evidence_and_text_logs=true
```

以下實際 row／HTTP 值取自最終 run 2；run 1 亦通過同一組斷言。

## 3. W1 — HTTP 500 → 重試 → dead_letter → 手動重送成功

### HTTP 證據

`event_id=2e760ebb-fac9-4bb2-8e32-66e9072b5692`，`delivery_id=2b7983ee-9af6-4623-8198-1ca47bee9f24`。

| 次序 | Method / path | Headers / event | 簽名與 timestamp | Response |
|---:|---|---|---|---:|
| 1 | `POST /w1-retry` | `content-type=application/json`; `x-lt-event-type=product.updated`; timestamp `1798564997` | `sha256:64hex`; independently verified=true；與 DB attempt wire 記錄一致 | 500 |
| 2 | 同上 | 同 event_id；timestamp `1798564998` | 同上 | 500 |
| 3 | 同上 | 同 event_id；timestamp `1798565000` | 同上 | 500 |
| 手動重送 | 同上 | 同 event_id；timestamp `1798565000` | 同上 | 200 |

### DB 實際 row 與斷言

| 階段 | status（實際） | attempt_count | next_attempt_at（UTC） | last_status_code | attempt log |
|---|---|---:|---|---:|---:|
| 失敗 1 | `pending` | 1 | `2026-12-29T17:23:18.630409+00:00`（在完成時間 `17:23:17.630409` 之後） | 500 | 1 |
| 失敗 2 | `pending` | 2 | `2026-12-29T17:23:20.680291+00:00`（在完成時間 `17:23:18.680291` 之後） | 500 | 2 |
| 上限 | **`dead_letter`** | 3 | `2026-12-29T17:28:20.681271+00:00` | 500 | 3 |
| 切回 200＋真 resend API | `delivered` | 1 | `2026-12-29T17:28:20.905644+00:00` | 200 | 4 |

額外斷言：自動重試剛好 3 次真 HTTP；`resend_count=1`；手動重送保留原 `event_id`；最後一次 HTTP 200。這是**自動重試耗盡後，管理員手動重送成功**，不是產品會自動從死信復活。

```text
W1_PASS statuses=pending(1),pending(2),dead_letter(3),delivered(manual-resend attempt=1) http_attempts=4 terminal_status=dead_letter final_status=delivered event_preserved=true
```

## 4. W2 — 一個壞插件不可拖垮全組織（PLG-S6）

同 org 的 A `/w2-bad` 永遠 500、B `/w2-good` 正常。第一事件兩者同時收到；A 首次失敗後停用，等 A 的舊 delivery 到期才發第二事件，確保舊壞 delivery 與 B 新 delivery 同批，真正覆蓋歷史 PLG-S6。

| Plugin / event | 真 HTTP | status | attempt_count | next_attempt_at（UTC） | last_status_code |
|---|---|---|---:|---|---:|
| A／`8fe0c2d2-aa30-4cf4-bbc6-d74f474098d6` | 一次 500，停用後零新增 HTTP | 首次 `pending`，最終 **`dead_letter`** | 1 | 最終 `2026-12-29T17:23:22.190366+00:00` | 最終 `null` |
| B／同第一 event | 200 | `delivered` | 1 | `2026-12-29T17:28:21.176821+00:00` | 200 |
| B／`c5500bce-8471-4ac3-bd79-5d0cf7e19023` | 第二次 200 | `delivered` | 1 | `2026-12-29T17:28:22.249438+00:00` | 200 |

硬斷言：A 只有一條 delivery、B 有兩條且全部 `delivered`；`bad_pending=0`、`good_pending=0`；A 停用後沒有新 HTTP 或第二條 delivery；B 第二次真 HTTP 不受 A 影響。所有 request 均獨立 HMAC／timestamp 驗證成功。

```text
W2: bad plugin did not stall org
W2_PASS bad_status=dead_letter bad_http=1 good_status=delivered,delivered good_http=2 good_pending=0 new_bad_deliveries=0
```

## 5. W3 — 錯 response 簽名及同一 event 重放

### 5.1 錯 response 簽名

mock 對有效 request 回 HTTP 200，並附 `sha256=000…000` response signature。E2E 用插件 secret 對實際 response body 重新計算 HMAC，而不是把預設文字寫死為失敗。

| 項目 | 實際值／斷言 |
|---|---|
| Request | `POST /w3-signature`; `content-type=application/json`; `event_type=product.updated`; request HMAC／timestamp verified=true |
| Response | HTTP 200；response signature present=true；**E2E independently verified=false** |
| DB | `event_id=e1769316-1ae7-44f1-9514-8c34161425a3`; `status=delivered`; `attempt_count=1`; `next_attempt_at=2026-12-29T17:28:22.522476+00:00`; `last_status_code=200` |

產品實際語意係 **dispatcher 只按 2xx 結算，沒有驗證 response signature**。因此本情境不虛構「被拒」狀態：E2E 明確斷言 response 簽名無效，同時如實斷言產品現行 `delivered` 行為，絕不把錯 response 簽名當成驗證成功。

### 5.2 同一 event／checkout 重放

同一 idempotency key 再 POST 真 POS checkout，兩次 HTTP 都 201、返回同一 order。原 delivery：

```text
event_id=3289627e-b0a3-4ac6-baa3-09d722c6072f
status=delivered attempt_count=1 last_status_code=200
next_attempt_at=2026-12-29T17:28:22.747059+00:00
```

重放後實際計數：`outbox_rows=1`、`delivery_rows=1`、`all_plugin_delivery_rows=1`、`attempt_rows=1`、`/w3-replay` 真 HTTP=1。即沒有第二條真 delivery。

```text
W3_PASS request_signature_verified=true response_signature_verified=false product_status=delivered replay_http=201 same_event_delivery_rows=1 replay_http_attempts=1
```

## 6. W4 — 跨組織零洩漏（PLG-S2）

### org2 完成真 POS checkout

`organization_id=852fa2e2-4c3e-4695-8390-df5a92055ea5`，`order_id=8fdfdb45-4f96-45f0-aec1-d019247c1742`，`order_no=SO-8FDFDB454F96`，HTTP 201／completed。

- 真 webhook：`POST /w4-org2`，`event_id=50b169df-7691-44b2-8d72-89f08b907143`，`event_type=order.completed`，request HMAC／timestamp verified=true，envelope 的 org／order／order_no 全對。
- DB：`org2_delivery.status=delivered`、`attempt_count=1`、`last_status_code=200`、`next_attempt_at=2026-12-29T17:28:23.94836+00:00`。
- **org1 洩漏：`org1_plugin_delivery_rows=0`、`wrong_org_rows=0`、`/w4-org1` request count=0。**

### org1 再完成真 POS checkout

`organization_id=bde64500-4aaf-4bf5-9bdb-099557aedd19`，`order_id=827dbc94-7aaa-4940-ac05-6b73eca9709c`，`order_no=SO-827DBC947AAA`，HTTP 201／completed。

- 真 webhook：`POST /w4-org1`，`event_id=e38b3094-f67c-409f-9c39-f197b9d2effe`，envelope org／order／order_no 全對，HMAC／timestamp verified=true。
- DB：`org1_delivery.status=delivered`、`attempt_count=1`、`last_status_code=200`、`next_attempt_at=2026-12-29T17:28:24.11288+00:00`。
- `w4_org1_delivery_rows=1`、`org2_event_delivery_rows=0`、`wrong_org_rows=0`。org1 的其他同 org 訂閱者可以有自己的 delivery，所以不會錯誤假設全 event 只有一條；關鍵係 org2 對此 event 仍然是 0。
- 最終 `/w4-org1` 與 `/w4-org2` 各一次，org2 沒有收到 org1 order。

```text
W4_PASS org2_pos_http=201 org1_pos_http=201 org1_requests=1 org2_requests=1 cross_org_http_leaks=0 cross_org_delivery_rows=0
```

## 7. Mutation 證明（PLG-S6 產品碼真紅）

暫時把 `plugin_claim_deliveries` 的 inactive/missing-secret 單筆結算改回歷史 `raise exception 'claimed plugin is inactive or secret is missing'`，重新 build 真 EE server，再跑同一條 E2E：

```text
W1_PASS …
E2E_FAIL Error: E2E_FATAL: W2 healthy second event despite disabled bad plugin timed out after 20000ms
lt_plugins::dispatcher: webhook dispatcher database failure
  error returned from database: claimed plugin is inactive or secret is missing
lt_plugins::dispatcher: webhook worker iteration failed （連續出現）
CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
E2E_EXIT code=1 duration_ms=35122
```

這不是只改測試期望：B 第二次真 HTTP 在壞 A 傳染下確實收不到，W2 真紅。完整 log 在 `/tmp/e2e-plugin-fail-mutation/run.log`。

還原後逐位元組相同：

```text
before/after SHA-256 = 0932748be5c303a1d47bf4327c17cb8655a8c892e00f8b14876ea503c876df26
file = crates/lt-plugins/migrations/0001_plugins_init.sql
```

重新 build 乾淨 server 後，最終 run 1／2 均綠。最終 `crates/**` 與任務開始 baseline 零差異。

## 8. Gate 1–3、硬失敗與全回歸

### Gate 1（測試先紅後綠）

- 指令：`node e2e/run.mjs`。
- 紅：上述 PLG-S6 產品 mutation，`W2 healthy second event … timed out`，exit 1。
- 綠：還原後 `E2E_PASS duration_ms=17301` 及 `E2E_PASS duration_ms=16571`。
- 本任務沒有產品實作需要改；紅綠證明新測試能捉到目標歷史 bug，而不是為測試而改產品。

### Gate 2（syntax / lint）

```text
node --check e2e/run.mjs                 exit 0
node --check e2e/plugin-failures.mjs     exit 0
node --test e2e/hardening.test.mjs       tests 12 / pass 12 / fail 0 / skipped 0
cargo fmt --all --check                  exit 0，零輸出
cargo clippy --workspace --all-targets -- -D warnings
  Finished dev profile，0 error / 0 warning
cargo clippy -p lt-api --features ee --all-targets -- -D warnings
  Finished dev profile，0 error / 0 warning
```

### Gate 3（baseline → 修改後回歸）

- Baseline：原 runner `E2E_PASS 12740ms`、Node 12/12；原 8 階段及 S1–S7 全 PASS。
- 修改後：新增 W1–W4 全 PASS；原 8 階段及 S1–S7 輸出全部仍在且斷言未改弱；PLG-S6 探針在 mutation 時如預期觸發。

```text
cargo test --workspace --no-fail-fast
CE_RESULT_LINES=65  CE_PASSED=256  CE_FAILED=0  CE_IGNORED=0  CE_NON_OK=0

cargo test -p lt-api --features ee --no-fail-fast
EE_RESULT_LINES=33  EE_PASSED=244  EE_FAILED=0  EE_IGNORED=0  EE_NON_OK=0

cargo run -q -p lt-api --bin gen-openapi -- /tmp/e2e-plugin-fail-openapi.json
OPENAPI_DIFF_LINES=0
```

全量 `cargo test` 每模式各跑 1 次（上限 3 次）；沒有指令超過 10 分鐘。

### Chrome 硬失敗

```text
CHROME_PATH=/nonexistent node e2e/run.mjs
E2E_FATAL: CHROME_PATH points to a missing Chrome/Chromium executable: /nonexistent; explicit overrides never fall back
ORPHAN_ASSERT orphans=0 killed=0 remaining=0 scope=current_run
CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
BAD_CHROME_EXIT=1
```

`ORPHAN_ASSERT`／`CLEANUP_ASSERT` 仍由真 process／port／DB 檢查計算，沒有寫死。

## 9. 禁區與清理

任務開始為 403 個禁區檔及 7 個根／OpenAPI 檔記錄 SHA-256；最終：

```text
FORBIDDEN_HASH_FAILURES=0
ROOT_HASH_FAILURES=0
UNEXPECTED_NEW_SOURCE_FILES=[]
MISSING_SOURCE_FILES=[]
```

所以 `docs/**`（coordinator 兩帳檔亦無差異）、`prototype/**`、根 `README.md`／`ENGINEERING.md`／compose、`.env*`、`guides/**`、`web-admin/**`、`pos-terminal/**`（source；`npm ci` 只裝 dependencies）、`infra/**`、`.github/**`、`docker/**` 零差異；**`crates/**` 及全部既有 migration 零差異**。沒有 `git add/commit/push/stash`、刪檔、根 compose 或 live `lemon` 商業流量。

最終外部衛生檢查：

```text
LEMON_E2E_DBS=0
GLOBAL_IDLE_IN_TX=0
CURRENT_RUN_ORPHAN_CHROMES=0
18130:free 18131:free 18132:free
```

## 10. 殘留風險／未覆蓋

1. 全部是 loopback HTTP mock；未覆蓋真 TLS、DNS、外部 endpoint、proxy、證書錯誤及公網延遲。
2. 單一 `lt-server` process；未覆蓋多實例競爭 claim、部署重啟、網路分裂或多 worker 跨 process 的負載。
3. 沒有真掃描器、打印機或其他硬件；原 S7 仍是 keyboard-wedge 模擬，原 PDF 仍是 Chrome print-to-PDF。
4. W3 證明產品目前**不驗 response signature**；這是已明示的產品行為，不應誤讀為 response 簽名驗證已存在。request HMAC／timestamp 則有真獨立驗證。
5. W4 的 org2 非 POS 前置資料使用一次性 DB fixture，因既有 catalog／inventory／plugin 註冊仍是 first-org；真正 `order.completed` 來自 org2 token 的 HTTP 201 POS checkout。未把這個 fixture 當成全產品多租戶 CRUD 已覆蓋。
6. 未覆蓋真 timestamp 窗口外的 receiver replay、多種網路 timeout／connection reset、response body 巨型或 malformed 的情況。
