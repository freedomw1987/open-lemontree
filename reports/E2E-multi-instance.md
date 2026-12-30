# E2E 多實例（M1–M4）實跑驗收報告

日期：2026-12-29（log 為 UTC）  
範圍：新增 `e2e/multi-instance.mjs`、更新 `e2e/README.md`；原 `run.mjs`／`plugin-failures.mjs`／`hardening.mjs` 不變。  
結論：**PASS**。正常產品碼下 M1–M4 連跑兩次全綠；移除 claim row lock 的 mutation 令 M2 真紅並實見重複成功 HTTP；還原 SHA-256 後再綠。原金路、CE 258、EE 246、fmt、clippy、OpenAPI 與最終清理全部通過。

## 1. 方法與邊界

執行方式（實跑使用指定 owner credential template，以下去敏）：

```sh
TEST_DATABASE_URL='postgres://lemon:<redacted>@127.0.0.1:5433/lemon' node e2e/multi-instance.mjs
# 單情境開發：--only=M1／M2／M3／M4
```

- 每個 M 都建立獨立 `lemon_e2e_<run>_<mN>`，先啟動 A 並待 migration／readiness 完成，再啟動 B；兩個都是同一個 EE binary、同一 DB、同一 JWT／EE license 設定，A/B port 為 `18430/18431`，mock 為 `18432`。
- 兩個 process 都真跑自己的 plugin dispatcher（poll 50 ms）；業務全部走真 HTTP，不用 mock 業務 API。外部 webhook 用本機真 HTTP mock，獨立驗 HMAC-SHA256、timestamp 與 event envelope；secret 不寫 log／evidence。
- 共同 fixture 用真 M09 採購收貨 `10@100 + 10@30 + 1@1`，再 POS 賣 2、退 1，所以期初庫存 20、FIFO=方向性 stock ledger=journal-backed account **1201=1201**。這同時覆蓋「1201 科目對帳」及 M1 的數值 1201 斷言。
- M2 mock 延遲 75 ms，令兩個 dispatcher 的 claim／HTTP 真正重疊；quiesce 400 ms 後才最終計數，避免漏掉遲來 duplicate。
- M3 為免靠估邊個實例 claim，先 `SIGSTOP` 本 run 的 B，A 取得 held claim 並留下 open attempt 後才 `SIGKILL A`，隨即 `SIGCONT B`。這只暫停／終止本 runner 自己啟動的 PID。
- 產品 claim lease 是 5 分鐘；M3 用現有 `plugin_schedule_retry` 將同一 pending row 提前到期，沒有改 status、attempt 或結果。自然等待 5 分鐘不在本測試範圍。
- Runner 強制本 run process／port／DB／idle transaction／orphan Chrome 為 0；全球 E2E DB／role 是觀察值，避免其他 Orca worktree 共用 container 時造成跨 run 假紅。最終另做全球外部對帳（見 §8）。

正式證據：

| Run | 總耗時 | 結果 | Evidence |
|---|---:|---|---|
| 1 | **9,230 ms** | `E2E_MULTI_INSTANCE_PASS` | `/tmp/e2e-multi-instance-final-run1/evidence-52397-8ce511c3b291.json` |
| 2 | **9,515 ms** | `E2E_MULTI_INSTANCE_PASS` | `/tmp/e2e-multi-instance-final-run2/evidence-53003-a16b8990fb32.json` |

兩次都是完整 M1→M4、每次新 DB／新雙 server，沒有用 retry 掩蓋失敗。

## 2. 請求分佈與回應狀態

下表含各情境的 fixture＋情境請求；M2 的 10 個事件請求另嚴格斷言 A=5、B=5，M4 的 6 個並發請求另嚴格斷言 A=3、B=3。所有正常 run 均無 transport error、無 5xx。

| Run | 情境 | 實例 A | 實例 B |
|---|---|---|---|
| 1／2 | M1 | `200×1, 201×5`（共 6） | `200×3, 201×3`（共 6） |
| 1／2 | M2 | `200×1, 201×11` | `200×3, 201×8` |
| 1／2 | M3 | `200×2, 201×6` | `200×4, 201×4` |
| 1 | M4 | `200×1, 201×5, 409×1` | `200×2, 201×2, 409×2` |
| 2 | M4 | `200×1, 201×4, 409×2` | `200×2, 201×3, 409×1` |

M4 成功落在哪個實例可因真鎖競爭而不同；不變式是兩邊合共恰好三個 201＋三個 409，而不是指定哪個 PID 必勝。

## 3. M1 — 兩實例同一 DB，業務照跑

A/B 各六個請求，涵蓋 setup、login、`/auth/me`、供應商、商品、三批採購收貨、POS checkout、部分退貨及訂單查詢；HTTP 全為預期 200／201。

### 3.1 DB 對照（run 1／2 數值相同）

- 庫存 `20.0000`；FIFO normal remaining quantity `20.0000`；deficit／shape violation 全 0。
- FIFO layers 逐層：`9@100 = 900`、`10@30 = 300`、`1@1 = 1`，合共 **1201.0000**。
- 方向性 stock ledger 逐筆：
  1. `purchase_receipt +10 / cost 1000`
  2. `purchase_receipt +10 / cost 300`
  3. `purchase_receipt +1 / cost 1`
  4. `pos_sale -2 / cost 200`
  5. `pos_return +1 / cost 100`
- `fifo_remaining_value = stock_ledger_total_cost = account_1201_balance = 1201.0000`。
- 唯一銷售單是 `partially_refunded`，但**只有 1 份 pos_sale journal、1 條 sale ledger、1 條 order.completed outbox**；退貨是另一份獨立 return journal，不是重複銷售分錄。
- 銷售 journal：`1001 Dr300 / 4001 Cr300 / 5101 Dr200 / 1201 Cr200`；退貨 journal：`1001 Cr150 / 4002 Dr150 / 1201 Dr100 / 5101 Cr100`。
- 全部 journal debit=credit（run 1 為 `2051=2051`）；unbalanced／orphan／無 lines journal 全 0。

```text
M1_PASS instances=2 same_db=true A_requests=6 B_requests=6 5xx=0 stock=20 FIFO=1201 account_1201=1201 orders=1 journals_per_order=1 sale_ledger_per_order=1
```

## 4. M2 — 派送互斥（核心）

A/B 各五張唯一 key 的 checkout 同時送出，10 張全部 201，產生 10 個不同 `order.completed`。最終共 11 張單（含共同 fixture），每單仍是一 journal／一 sale ledger／一 outbox。

DB：`stock=10.0000`、`FIFO=stock ledger=account 1201=271.0000`、purchase ledger=3、sale ledger=11、return ledger=1、unbalanced=0。兩個正常 server log 都無 `webhook dispatcher database failure`／claim completion failure。

### 4.1 逐 event 成功 delivery 數（兩次正式 run）

每列兩次 run 都為：**delivery row=1、final delivered=1、成功 HTTP=1、成功 DB attempt=1、總 claim/attempt=1**。

| # | Run 1 event_id | Run 2 event_id | HTTP／DB success（兩次各自） |
|---:|---|---|---|
| 1 | `1aac8faa-5e2b-4acf-98d5-11be798f893b` | `5db739c0-290d-452b-a49f-ca772180cd99` | 1／1 |
| 2 | `cc5ada7d-00df-4487-8c62-c7b085fa21fd` | `7df12e1c-7a35-4e5c-9c43-e08b0e689afb` | 1／1 |
| 3 | `bb245a71-72bc-4b86-8648-ee7338f833f0` | `4552c3c1-f63c-4ecb-82ad-db203f727a99` | 1／1 |
| 4 | `8c2e6ea6-24de-474b-b6f1-0fb8862126e1` | `96eb3064-1934-4784-be30-529f5b472773` | 1／1 |
| 5 | `42af46f4-a781-4173-860b-c9c9aff0dc98` | `89e3716c-cebe-41c7-a111-0f546b1ea36a` | 1／1 |
| 6 | `51a96723-1ef6-40ea-9dd2-f6273bd5432d` | `b2281610-3e10-4c19-a3ee-e562a956f597` | 1／1 |
| 7 | `d4462135-d14c-4ce4-b934-9ef806b92f0b` | `4693ec06-8f4f-476b-bca0-0f2f1bafef3e` | 1／1 |
| 8 | `a9af5fe0-77ea-40cc-88e6-64f9279df476` | `d8e93500-b9de-4fd3-8c69-5581a07d154e` | 1／1 |
| 9 | `e44f7fd0-eedb-4358-b46f-3bfb2152a073` | `b4a52afe-f86b-4eaf-b33c-01b6454f4fbb` | 1／1 |
| 10 | `2d7afbfc-7f1a-4667-8777-8008ab2276a1` | `45ec0a3f-c7f1-407e-9789-feaa317e2504` | 1／1 |

每次 mock 總 HTTP 請求恰好 10，不多不少；receiver 對每個 request 的 HMAC／timestamp 都獨立驗證成功。

```text
M2_PASS events=10 A_event_requests=5 B_event_requests=5 unique_events=10 delivery_rows=10 successful_http=10 successful_db_attempts=10 duplicates=0
```

## 5. M3 — 一死一活

### 5.1 Crash 前後（run 1）

- B PID 暫停後，A 的 `product.updated` event `64be3a15-3990-48e6-b5fe-5c3165b4b254` 到達 mock 並 held。
- crash 前 DB：delivery `4770ff3e-d0bb-470f-8dd4-044434a03b75` 為 `pending / attempt_count=0`，唯一 attempt 是 `status_code=NULL, completed=false`；`next_attempt_at=2026-12-29T22:40:11.496197+00:00`，確實是未來 lease。
- 對 A PID `52685` 送真 `SIGKILL`；mock 實測第一個 socket `interrupted=true`。B `SIGCONT` 後仍活，`GET /health=200`，新 checkout=201。
- 原 event 最終 attempts：`[NULL/open, 200/completed]`；HTTP 序列是 interrupted→200。新 event `6c799cbb-8939-42e9-b0a2-69a787c1599a` 亦一次 200。
- 兩個 event 均 delivery row=1、成功 HTTP=1、成功 DB attempt=1，沒有 0 或 2，沒有卡住。

Run 2 同樣通過：A PID `54023` 被 `SIGKILL`；interrupted event `919f8475-b265-4f49-97e2-34cbd3a7f237` 最終 `[open,200]`，kill 後新 event `5c912fad-b321-4678-a59c-fbd3eaca47b3` 一次 200。

兩次最終業務 DB 均為：`stock=19.0000`、FIFO=stock ledger=account 1201=`1101.0000`、orders=2、sale ledger=2、return ledger=1，每單一 journal／ledger／outbox，unbalanced=0。

```text
M3_PASS killed=A survivor=B interrupted_event=64be3a15-… final_delivery=1 successful_http=1 post_kill_event=6c799cbb-… post_kill_delivery=1 duplicates=0 stuck=0
```

## 6. M4 — 跨實例並發寫入

同一商品只有 3 件，六個唯一 key 經 A/B 同時 checkout。

| Run | 六個回應（按實際完成順序） | 成功／拒絕 |
|---|---|---|
| 1 | A201、B201、A201、B409、B409、A409 | 3×201／3×409 |
| 2 | A201、B201、B201、B409、A409、A409 | 3×201／3×409 |

所有 409 的業務碼都是 `INV_INSUFFICIENT_STOCK`，無 5xx／deadlock／transport error。兩次 DB 都是：

- 庫存 `0.0000`，FIFO remaining `0.0000`，無 deficit layer，無超賣。
- `FIFO=stock ledger=account 1201=0.0000`。
- 恰好三張 completed order、三份 balance journal、三條 sale ledger、三條 outbox；失敗三單零殘留。
- 每份銷售 journal 都是 `1001 Dr150 / 4001 Cr150 / 5101 Dr10 / 1201 Cr10`，debit=credit=160。

```text
M4_PASS A_requests=3 B_requests=3 success=3 insufficient_409=3 5xx=0 oversell=0 stock=0 FIFO=0 account_1201=0
```

## 7. Mutation、TDD 與回歸

### 7.1 Claim 不互斥 mutation

暫時把 `crates/lt-plugins/migrations/0001_plugins_init.sql` 的：

```sql
order by next_attempt_at,id for update skip locked limit p_limit
```

改為：

```sql
order by next_attempt_at,id limit p_limit
```

重新 build EE 後跑 `node e2e/multi-instance.mjs --only=M2`。這是整個 row lock 被移除，不是只移除 `SKIP LOCKED` 而仍保留阻塞鎖。

**實際紅（exit 1，4,004 ms）**：mock 的 sequence 1／2 是同一 event `58c72171-4da7-48d5-85c6-2fdd0f18bf7a`、同一 order，兩次都回 HTTP 200；event `d6ce16e7-…` 亦同樣重複。A/B log 都出現後到 completion 的 immutability 錯誤，但兩次外部 HTTP 已真發出，不能靠 DB 最終狀態粉飾。核心失敗：

```text
M2: duplicate or missing successful HTTP delivery for event 58c72171-4da7-48d5-85c6-2fdd0f18bf7a; success=2
2 !== 1
MUTATION_M2_EXIT=1
```

還原後：

```text
before:   0932748be5c303a1d47bf4327c17cb8655a8c892e00f8b14876ea503c876df26
mutated:  1696d85604a38d1f245e4d0add96b181661c6d78799fe1f63b9ff87cbca25990
restored: 0932748be5c303a1d47bf4327c17cb8655a8c892e00f8b14876ea503c876df26
BYTE_RESTORE_ASSERT=true
```

重新 build 正常 EE，M2 先單跑轉綠，再完成 §1 兩次全量綠 run。最終 `crates/**` 與 baseline 零差異，既有 migration 逐位元組相同。

### 7.2 Gate 1／2／3 證據

- **TDD 紅**：實作前 `node e2e/multi-instance.mjs --only=M1` exit 1，`MODULE_NOT_FOUND`。
- **TDD 綠**：實作後 M1 `E2E_MULTI_INSTANCE_PASS duration_ms=1960`；M2／M3／M4 再分別實跑轉綠。M1 開發中曾將 `partially_refunded` 誤寫成只接受 `completed`，即時修正斷言狀態類別，沒有削弱一單一 journal／ledger 的金額與數量檢查。
- **Gate 2**：`node --check e2e/multi-instance.mjs` exit 0、無 output／warning。
- **修改前 baseline**：hardening **14/14**；原 `node e2e/run.mjs` **17,579 ms PASS**。
- **修改後**：hardening **14/14**；原 `node e2e/run.mjs` **16,503 ms PASS**，Step 1–8、S1–S7、W1–W4、PDF、secret scan、orphan／cleanup 全綠。
- **Diff**：`run.mjs`／`plugin-failures.mjs`／`hardening.mjs` SHA 不變；只新增 runner、補 README、加此報告。原情境零削弱。

### 7.3 Rust／OpenAPI（逐條前台跑）

| 指令 | 結果 | 完整輸出 |
|---|---|---|
| `cargo fmt --all --check` | exit 0，無輸出 | `/tmp/e2e-multi-instance-cargo-fmt.log` |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0，0 warning | `/tmp/e2e-multi-instance-clippy-ce.log` |
| `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | exit 0，0 warning | `/tmp/e2e-multi-instance-clippy-ee.log` |
| `cargo test --workspace --no-fail-fast` | **65 suites，258 passed／0 failed** | `/tmp/e2e-multi-instance-workspace-tests.log` |
| `cargo test -p lt-api --features ee --no-fail-fast` | **33 suites，246 passed／0 failed** | `/tmp/e2e-multi-instance-ee-tests.log` |
| `cargo run -p lt-api --bin gen-openapi -- /tmp/e2e-multi-instance-openapi-generated.json`＋diff | **diff 0**；兩邊 SHA `0eeacde8…a158648` | `/tmp/e2e-multi-instance-openapi.diff` |

全量 cargo test 總共兩次，未超過上限。測試後已重新 build EE，並以共用 `assertEeServerBinary` 實際確認 marker，避免留下 CE binary。

## 8. 清理、禁區與位元組對帳

### 8.1 清理

Run 1 結尾：本 run process／port／DB／idle／orphan 全 0，全球觀察亦全 0。Run 2 結尾本 run 同樣全 0；當刻另有其他 Orca worktree 的兩個短暫 E2E DB，故全球觀察值為 2，runner 沒有 drop 別人的 DB，也沒有把別人的活動冒充自己的殘留。

最終獨立外部檢查（不是只信 runner 自報）：

```text
E2E_DATABASES=0
RESIDUAL_E2E_ROLES=0
IDLE_IN_TRANSACTION=0
PORT_18430=free
PORT_18431=free
PORT_18432=free
PORT_18130=free
PORT_18131=free
PORT_18132=free
HEADLESS_CHROME_PROCESSES=0
```

A/B 兩個 server 每個情境都停止；M3 的 A 是預期 SIGKILL，B 是正常停止。沒有根 `docker compose`、沒有 live `lemon` 商業流量、沒有 kill 非本 run process。

### 8.2 禁區／migration

任務開始對 1,230 個非 generated 檔記 SHA-256。最終 scope 對帳只允許 `e2e/README.md`、`e2e/multi-instance.mjs`、`reports/E2E-multi-instance.md`：

```text
MISSING=0
CRATES_DIFF_COUNT=0
MIGRATION_DIFF_COUNT=0
UNEXPECTED_SOURCE_DIFF_COUNT=0
```

`docs/**`、`prototype/**`、根 `README.md`／`ENGINEERING.md`／compose／`.env*`、`guides/**`、`web-admin/**`、`pos-terminal/**` source、`infra/**`、`.github/**`、`docker/**`、`scripts/**` 全零差異。`npm ci` 只安裝 ignored `pos-terminal/node_modules`；無 git add／commit／push／stash，無刪檔。

五個入口（原四個＋新 runner）都實際 import 並呼叫同一個 `hardening.mjs` 的 `assertEeServerBinary`：`run.mjs`、`runtime-role.mjs`、`crash-restart.mjs`、`concurrency.mjs`、`multi-instance.mjs`。

## 9. 殘留風險（不冒充已覆蓋）

1. **同機兩 process，不是真 multi-node**：未覆蓋跨機時鐘偏差、網絡分割、DNS／LB、不同機的 PostgreSQL 連線故障、共用檔案系統或真 Kubernetes rolling update。
2. **Lease 被提前**：M3 證明 open claim 可經現有 scheduling primitive 到期後由 B 完成；沒有實等自然 5 分鐘，也沒有長時間 soak／時鐘漂移測試。
3. **At-least-once 不是端到端 exactly-once**：若商戶已處理成功但 server 在記錄 2xx 前死亡，重試仍可再次到達；receiver 必須以 `event_id` 做 idempotency。本測試保證所列情境的成功次數，不消滅這個分布式語意。
4. **Loopback HTTP mock**：未覆蓋真 TLS、certificate rotation、proxy、長途 packet loss 或商戶端並發處理。
5. **瀏覽器不在此 runner**：M1–M4 是真 API／DB／dispatcher 測試；真 Chrome POS 金路由原 `run.mjs` 另行實跑並通過，沒有假稱本 runner 覆蓋 UI crash／列印。
6. **負載規模有限**：核心互斥用 10 events＋75 ms 重疊窗口，M4 用 6 並發；未做長時間高吞吐、大型 outbox backlog 或多於兩實例的競爭。

本報告是實作者 Gate 1–3 與實跑證據；未冒充另跑人手觸發的獨立 Gate 4 reviewer。
