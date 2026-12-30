# E2E 金路（真 Chrome + 真 server + 真 Postgres）

## 點解用 `run.mjs` 同 `pos-terminal`

- **Node runner**：同一個 `try/finally` 管理 DB、API、Vite、Chrome 及 mock webhook；HMAC、JSON、PDF MediaBox 同清理斷言毋須 shell 字串拼裝，失敗可帶具名訊息非零退出。
- **POS Terminal**：POS 是產品主生意流程，亦可直接重用 `scripts/print-smoke.mjs` 的 Chrome 選擇及 PDF 驗證方式。Admin API 只負責準備 catalog／inventory；開單、掃碼、結帳、日結及列印全走真 POS UI。

## 執行

```sh
cargo build -p lt-api --bin lt-server --features ee
npm ci --prefix pos-terminal
TEST_DATABASE_URL='postgres://lemon:<password>@127.0.0.1:5433/lemon' node e2e/run.mjs
```

`TEST_DATABASE_URL` **只係 owner 連線模板**。程式要求它的 database 名為 `lemon` 以防誤配，但業務流量絕不使用該 DB；每次生成獨立 `lemon_e2e_<pid>_<random>`，結尾 `DROP DATABASE ... WITH (FORCE)`。預設 port：API `18130`、Vite `18131`、mock webhook `18132`；可用 `E2E_API_PORT`、`E2E_WEB_PORT`、`E2E_WEBHOOK_PORT` 改。

前置條件（缺任何一個都硬失敗，不會 skip）：

- 本機 Chrome／Chromium，或用 `CHROME_PATH`／`PUPPETEER_EXECUTABLE_PATH` 指定；**一旦明確指定就只使用該 binary，路徑不存在即非零退出並指名環境變數，絕不 fallback**；只有兩個變數都未設定時才依序尋找系統 Chrome／Chromium（兩者同時設定時 `CHROME_PATH` 優先）；
- 正在運行的 PostgreSQL container（預設 `open-lemontree-postgres-1`，可用 `E2E_DOCKER_POSTGRES` 改）；
- EE `lt-server` binary 及 `pos-terminal` npm dependencies；`run.mjs`、`runtime-role.mjs`、`crash-restart.mjs` 及 `concurrency.mjs` 閱分一 `assertEeServerBinary` 檢查 EE-only compile-time marker，否則以 `E2E_EE_BINARY_REQUIRED` 在啟動伺服器前硬失敗；這防止 `cargo test --workspace` 後靜靜用錯 CE binary；
- 三個 port 未被佔用。

可選輸出：

```sh
E2E_ARTIFACT_DIR=/tmp/my-e2e E2E_LOG_FILE=reports/e2e-golden/my-run.log \
  TEST_DATABASE_URL='postgres://lemon:<password>@127.0.0.1:5433/lemon' node e2e/run.mjs
```

Artifact 包括 runner（預設 `<artifact>/runner-<run>.log`，可用 `E2E_LOG_FILE` 改路徑）、server／Vite log、三個紙張的真收據 PDF、去敏 JSON evidence；console 的 `STEP1_PASS` 至 `STEP8_PASS`、`S1_PASS` 至 `S7_PASS`（S6 另輸出前日／退貨日兩行）、`E2E_PASS` 是驗收主線。一次性 Ed25519 key 只簽發 24 小時測試 EE License，令真 `EeAuditHook` 寫 append-only audit；key、JWT、access／refresh token、HMAC secret、webhook signature 不寫 evidence。

## 覆蓋

1. setup + login + `/auth/me`；
2. 商品 API 201 + DB row + `catalog.product.created` audit；
3. 兩批入庫（2@10、4@20）+ balance／ledger／FIFO layers + 兩行 audit；
4. 真 UI 掃碼三次 + checkout 201 + 跨層 COGS 40 + `1001/4001/5101/1201` 雙帳 + `pos_sale` ledger + audit；
5. 真 Summary UI 在 `Asia/Hong_Kong` 本地日窗請求 + `/day-close` 總數逐項等於 `/entries` 明細之和；
6. 成功收據真 Chrome print-to-PDF：`80mm`／`58mm`／`A4` 各跑一次真 UI 結帳，每張必須 1 頁、MediaBox **寬及高**符合物理換算（紙卷高 320mm；A4 為 210×297mm；容差 1pt）、含該單號；
7. 由 `lt-server` 自己啟動的 dispatcher 真送 `order.completed`；本地 mock 獨立驗證 HMAC 及 timestamp，DB delivery 必須 `delivered / attempt_count=1 / HTTP 200`。mock timestamp 窗口是 **300 秒**，產品 `verify_webhook` 是 **3600 秒**；金路只驗窗口內成功路徑，不驗產品 3600 秒邊界／窗口外重放；
8. 全路必需 audit actions 齊全，再做兩層秘密掃描：audit row 以 identifier 邊界掃 `password_hash`、`token_hash`、`api_key_hash`、`hmac_secret`、`private_key`、`access_token`、`refresh_token`、`argon2`、`bearer`、`hash`、`secret`、`token`、`refresh`（避免 `tokenizer` 子字串誤報）；另從 `users.password_hash`、`refresh_tokens.token_hash`、`plugins.api_key_hash`、`plugin_secrets.hmac_secret`、`plugin_api_tokens.token_hash`、`webhook_deliveries.signature`、`webhook_delivery_attempts.signature/claim_token` 取原值，連同 runtime JWT／audit key、license private key／envelope、setup password、DB credential，要求它們在 **audit、最終 evidence、runner／server／Vite text logs** 0 命中。webhook signature 只保留在記憶體供驗證，不寫 log／evidence。

上述保證**只限列明欄位、關鍵字及文字 artifact**，不是「全系統零秘密」：不掃 binary PDF 內容、瀏覽器 localStorage／記憶體、外部 terminal scrollback、任意未列欄位或其他 DB。

## 擴充情境清單

原八階段不削弱；同一 runner 另外硬斷言：

- **S1 部分退貨（錢路）**：金路 3 件銷售（FIFO `2@10 + 1@20`）退 1 件，HTTP 201；必須退回**原第一層**、退款 25、COGS 10、庫存 +1、`sales_orders.refunded_total=25`、`pos_return` ledger 與審計齊全；`4002/1001/1201/5101` 反分錄逐科目核對且借貸平衡。
- **S2 取消 pending**：pending 開單後取消，狀態 `cancelled`、journal／stock ledger 皆 0、庫存不變、`pos.order.created/cancelled` 審計齊全；取消後以原 key checkout 必須 409／422，且無成功審計。
- **S3 Scope 隔離**：真建店 B／倉 B／店 B 單及只綁店 A 收銀員；跨店寫入及指定店 B 列表均 403；不指定店的列表 `total` 只等於店 A DB 數，items／錯誤信封不含店 B UUID、店名、倉 UUID、單 UUID／單號；存在與不存在的越界店錯誤訊息一致，收銀員只有 login audit、無業務成功 audit。
- **S4 未認證／缺權限零變更**：無 token 開單 401、只有 `pos:read` 的 token 開單 403；products、orders、lines、payments、ledger、journal、audit 的 before/after 計數完全相等，無被拒請求的成功審計。
- **S5 審計失敗 rollback**：一次性 DB 真加 BEFORE INSERT trigger 令 `audit_logs` 寫入失敗，商品改名必須 HTTP 500，完整 product row JSON 與 audit count before==after；移除 trigger 後同名正常更新必須 HTTP 200 且有新審計，臨時 trigger 必須已移除。
- **S6 跨日全退＋日結不變式**：前一日 40 元開單（COGS 12）、今日全退；兩個本地日窗各查 summary／entries，六個明細欄位逐項 `summary=sum(entries)`，再同獨立業務表 SQL 對帳 gross／discount／refund／net／sale_count／return_count，並核對 COGS、gross profit、cash payments；前日只見原單（40／0／40／12），退貨日只見退貨，不重複原單。調時間後兩個 immutable guard 必須恢復啟用。
- **S7 快掃連打（keyboard wedge 模擬）**：真 Chrome 只手動聚焦一次，連續三次無鍵入延遲輸入同一 barcode＋Enter；每次等待該次掃描完成後立即下一次，焦點仍在條碼框、輸入已清空、同一商品維持一行且數量到 3。這不是實體掃描器 hardware 測試。
- **W1 500→重試→死信→手動恢復**：專用 `product.updated` endpoint 連續三次真回 HTTP 500；逐次斷言 mock 真收到 POST、request HMAC／timestamp 及 per-attempt DB wire 記錄一致，`attempt_count=1/2/3`、前兩次 `pending` 且 `next_attempt_at` 在該次完成時間之後，第三次實際終態是 `dead_letter`。切換同一 endpoint 回 200 後走真 resend API，斷言保留 `event_id`、`resend_count=1`、第四次真 HTTP 200，最終 `delivered / attempt_count=1 / attempt log=4`；這是「自動重試耗盡後手動重送成功」，不是自動死信復活。
- **W2 同一 claim batch 內壞插件不得拖垮全組織（PLG-S6）**：同 org 的 A／B 訂閱同一張 `product.updated`，兩者首次都真回 HTTP 500，形成 `pending/attempt_count=1`。停用 A、將 B 切回 200 後，一次性 DB fixture 在同一個 `DO` transaction 內兩次呼叫現有 `plugin_schedule_retry` SECURITY DEFINER 原語，**原子**把兩條真 retry 對齊到同一個未來 poll 窗口（A 早 1µs 確保壞行先處理）；fixture 只改 `next_attempt_at`，不改狀態、attempt 或結果。硬斷言 B 的 attempt 2 `signed_at` **完全等於** A 轉 `dead_letter` 的 `updated_at`：PostgreSQL `now()` 在同一 transaction 固定，因此這是兩行同屬一次 `plugin_claim_deliveries` 的證明，不是時間近似。A 只有首次 HTTP／attempt row，B 在同一批壞行結算後仍完成第二次真 HTTP 200、`attempt_count=2/delivered`，雙方零永久 `pending/failed`；輸出包含 `W2_BATCH_ASSERT` 及 `W2: bad plugin did not stall org in the same claim batch`。
- **W3 錯 response 簽名＋event 重放**：mock 對有效 request 回 HTTP 200 但附錯誤 response signature；E2E 自己必須判 `response_signature_verified=false`，同時如實斷言產品現行語意是只按 2xx 結算 `delivered`、不驗 response signature，不把壞 response 簽名冒充驗證成功。另以同一 idempotency key 重放真 POS checkout，斷言返回原 order、同一 `event_id` 只有一條 outbox／delivery／attempt，mock 只有一個真 HTTP，沒有第二次真派送。
- **W4 跨組織零洩漏（PLG-S2）**：一次性 DB 以 SQL 建立真 org2 admin／店倉／scope／商品及受控 FIFO stock fixture（既有 catalog／inventory 是 first-org 實作），再經真 API 建 org1 插件、以受控 DB function 建額外 org2 receiver，並由 org2 token 完成真 POS checkout。org2 單只準產生 org2 mock POST 及 org2 `delivered` row，org1 mock 和 delivery 都是 0；org1 再完成一單後，雙方各只有一次屬於自己的 POST／delivery，envelope 的 `organization_id/order_id/order_no` 逐項相符，交叉 HTTP 及 wrong-org DB row 皆為 0。

## CI 點跑

CI job 的前置條件與本機相同，缺一項就應讓 job 非零失敗，不可跳過：

1. 安裝 Rust toolchain、Node 22+，以及 Chrome／Chromium；用 `CHROME_PATH` 指到**真實存在**的 browser binary（路徑錯誤會硬失敗）。
2. 準備可連線 PostgreSQL，並啟動一個 runner 可 `docker exec` 的 Postgres container；預設名 `open-lemontree-postgres-1`，否則設 `E2E_DOCKER_POSTGRES`。不需要、亦不應呼叫根 `docker compose`。
3. 設定 `TEST_DATABASE_URL=postgres://lemon:<password>@<host>:<port>/lemon` 作 owner credential template；owner 要有 create／drop database 權限。runner 每次自建自刪 `lemon_e2e_*`，不可把業務流量指向 live `lemon`。
4. 執行 `cargo build -p lt-api --bin lt-server --features ee` 和 `npm ci --prefix pos-terminal`。
5. 保留 API／Vite／mock 三個 port（預設 `18130/18131/18132`），再以前台一次性命令執行 `node e2e/run.mjs`；需要隔離並行 job 時同時改 `E2E_API_PORT`、`E2E_WEB_PORT`、`E2E_WEBHOOK_PORT`、`E2E_ARTIFACT_DIR`。
6. 以上一次 run 的 `E2E_PASS` 為成功條件，保存 runner log、去敏 evidence JSON 及收據 PDF；失敗時亦要保存 log。`CHROME_PATH=/nonexistent node e2e/run.mjs` 可作獨立硬失敗 smoke，預期 exit 1。

此文件只描述 CI 跑法；本任務不修改 `.github/**`。

## 清理保證

無論成功或斷言失敗，均關 Chrome、Vite、API、mock receiver，drop 一次性 DB，再真查 `ps`（tracked PID、process group 及 descendants）、三個 TCP port、`pg_database` 及 `idle in transaction`。`CLEANUP_ASSERT` 的數字全由這些檢查計算；任何殘留 process、port 仍被佔、DB 未 drop、檢查結果 unknown 或其他清理失敗，同樣非零退出。根 `docker compose` 不被呼叫，live `lemon` 不會接收任何商業寫入。

Chrome 使用 `<artifact>/chrome-profiles/<runId>/browser` 作專屬 `userDataDir`。收尾另以 `ps pid/ppid/lstart/args` 真查同時符合以下條件的 process：Chrome executable、`--headless`、`ppid=1`、profile 位於本次 run 專屬 root 內、啟動時間不早於本次 run 的開始秒。`ORPHAN_ASSERT orphans=<偵測> killed=<已 kill> remaining=<仍存在>` 全部是實測數字；只要本次 run 曾出現孤兒，reaper 會先對**這些 PID**送 `SIGKILL`，再記錄並令 run 非零退出，即使已清走也不會假報成功。其他 run、預設 Puppeteer profile、較早啟動或非孤兒 Chrome 都不會被 signal。

這道防線**不清理以往 run 的孤兒**，因為跨 run kill 會違反只處理本次 run 的安全界線；若 runner 本身被 `SIGKILL`，`finally` 也無法執行，須由操作者核實後手動清理。`ps lstart` 只有一秒精度，所以時間過濾包含 run 開始的同一秒；runId 專屬 profile root 提供進一步隔離。自訂 profile 會留在 artifact dir 作診斷，不自動刪除。

反向驗收可注入一個同屬本次 run root、由 launchd 收養的真 Chrome；這個選項只供測試，預期業務步骤完成後 cleanup 回報 `orphans=1 killed=1 remaining=0` 並 exit 1：

```sh
E2E_ORPHAN_FIXTURE=1 TEST_DATABASE_URL='postgres://lemon:<password>@127.0.0.1:5433/lemon' node e2e/run.mjs
```

## Least-privilege runtime role（`runtime-role.mjs`）

`runtime-role.mjs` 驗真正部署形態，而唔係再用 owner 跑業務流量。每次建立獨立 `lemon_e2e_*` DB，先由 owner `lt-server` 套齊 migration，再經 **未修改的** `scripts/provision-runtime-role.sh` ＋ `docker/runtime-role-grants.sql` 建立 `lt_e2e_app`；實際 HTTP server 的 `DATABASE_URL` 只指向此非 superuser、非 owner role，`LT_MIGRATE_DATABASE_URL` 才保留 owner 畀 migration／dispatcher。任何連線或 grant 失敗都非零退出，絕不 fallback 去 owner runtime DSN。

前置條件與 `run.mjs` 相同；唔會呼叫根 `docker compose`。預設獨立 port 係 API `18230`、Vite `18231`、mock `18232`，可用同一組 `E2E_*_PORT` 變數覆寫。

```sh
cargo build -p lt-api --bin lt-server --features ee
npm ci --prefix pos-terminal
TEST_DATABASE_URL='postgres://lemon:<password>@127.0.0.1:5433/lemon' node e2e/runtime-role.mjs
```

完整模式涵蓋：role／DSN 身分、setup／login、商品、兩批收貨、真 Chrome POS 結帳、日結總數＝明細、單頁 80mm PDF、插件真 HMAC 派送，以及直接以 `lt_e2e_app` 用 psql 做負面保證。啟動前會逐條核對 7 條 M07 runtime API definer functions `runtime_execute=true/public_execute=false`；dispatcher-only `plugin_insert_delivery`、claim／complete／mark／schedule 則必須 `runtime_execute=false`。`append_journal`／`append_stock_ledger` 係 D-2 有意保留的高階入口，因此測試用偽造 source document 要求語意拒絕；`append_journal_low_level`／`plugin_mark_delivered` 則要求 EXECUTE 本身被拒。

**D-2 已披露的兩個例外**：`users.password_hash` 與 `refresh_tokens.token_hash` 必須可讀，分別供本地 Argon2id 認證及 refresh rotation 使用。runner 用 `limit 0` 驗權限而唔印 hash，並輸出 `D2_DOCUMENTED_AUTH_EXCEPTION ... technical_debt=true`；呢兩項只列技術債，唔會誤當成必須 denied。

Mutation 自證（每個模式都會自建自刪 DB／role）：

```sh
# A：撤新授嘅 plugin_create EXECUTE → 註冊插件 HTTP 500；重跑權威 provisioning → 201，SQL SHA-256 不變
TEST_DATABASE_URL='postgres://lemon:<password>@127.0.0.1:5433/lemon' node e2e/runtime-role.mjs --mutation=A

# B：回灌舊 blanket → plugin_secrets 負面保證變紅；重跑權威 provisioning → 再拒讀
TEST_DATABASE_URL='postgres://lemon:<password>@127.0.0.1:5433/lemon' node e2e/runtime-role.mjs --mutation=B

# 錯 runtime 密碼：必須具名失敗，唔准 owner fallback
TEST_DATABASE_URL='postgres://lemon:<password>@127.0.0.1:5433/lemon' node e2e/runtime-role.mjs --startup-failure

# 只聚焦直接 SQL 負面保證（完整模式仍會跑佢哋，唔係替代驗收）
TEST_DATABASE_URL='postgres://lemon:<password>@127.0.0.1:5433/lemon' node e2e/runtime-role.mjs --negative-only
```

所有模式都在 `finally` 關 Chrome／server／Vite／mock，drop 一次性 DB 及 `lt_e2e_app`，再硬斷言 0 `lemon_e2e_*`、0 本 role、0 `idle in transaction`、0 本次 residual process／port／孤兒 Chrome。Artifact 預設喺 `/tmp/open-lemontree-e2e-runtime-role-<mode>`；密碼、token、HMAC secret 與 webhook signature 唔寫 evidence。

### OpenAPI 全表面 least-privilege 掃描

`--surface` 重用上述同一個 owner migration／provisioning／runtime DSN／cleanup lifecycle，由 `openapi/openapi.json` **自動列舉全部 operation**（目前 108，同 reviewer 嘅 48 GET＋60 write 對照），唔維護手抄 endpoint 清單。runner 先以 runtime API 造真商品、庫存、單據、供應商、插件、token 及自然 retry 耗盡嘅 dead-letter，再逐個 operation 用合法 payload／path／query 實打；每個 2xx GET 都有非空或指定 ID 的內容斷言，避免缺欄權限造成靜默空列表。

```sh
TEST_DATABASE_URL='postgres://lemon:<password>@127.0.0.1:5433/lemon' node e2e/runtime-role.mjs --surface
```

回應分類：`2xx`＝work（須過內容斷言）、`401/403`＝權限模型拒絕、`400/409/422`＝輸入／狀態；任何 `5xx`、`permission denied`／`42501` 或靜默內容缺失都係 BUG。結果輸出 `surface-results-<run>.json` 及 `.md`（全表＋統計），server log 會保留每個 BUG 嘅原始權限錯誤行。重複 setup 嘅 403 初始化鎖屬正常，唔會為咗全 2xx 而放寬。

兩個 mutation 都會還原權威 provisioning 並核對 SQL SHA-256：

```sh
# A：撤走本輪新授 grants → supplier create 必須 500；還原後 201，並驗證所有新 ACL false→true
TEST_DATABASE_URL='postgres://lemon:<password>@127.0.0.1:5433/lemon' node e2e/runtime-role.mjs --surface-mutation=A

# B：回灌全表 blanket → plugin_secrets 負面斷言必須紅；還原後重新拒讀
TEST_DATABASE_URL='postgres://lemon:<password>@127.0.0.1:5433/lemon' node e2e/runtime-role.mjs --surface-mutation=B
```

掃描另驗 9 條新 function grant、4 個單欄 row-lock grant、6 張 diagnostics 唯讀 migration metadata 的 privilege 與 PUBLIC 界線；`plugins`／`plugin_api_tokens`／`webhook_deliveries`／`suppliers` 嘅單欄 UPDATE 唔可以繞過 guard trigger 直接寫入。

## 備份／還原＋還原後 provisioning（`backup-restore.mjs`）

獨立 runner 以真 HTTP 建立三批收貨、兩張 POS 單及一筆退貨，再實跑 custom-format `pg_dump`、新 DB `pg_restore`。B1 對逐表行數、全庫及每商品 FIFO=1201、借貸平衡，以及隨機兩單的 `row_to_json` 全欄位；B2 對還原庫連跑三次未修改的權威 provisioning，驗 7 條 plugin、8 條 purchasing、4 個 row-lock 欄、6 張 metadata 表及負面保證；B3 以還原後由同一路徑產生嘅獨立 least-privilege role DSN 登入、建商品、收貨、POS 結帳及日結；B4 對無 role／無 ACL 的還原庫要求明確資料庫認證錯、server 不就緒，唔准 owner fallback。

```sh
cargo build -p lt-api --bin lt-server --features ee
TEST_DATABASE_URL='postgres://lemon:<password>@127.0.0.1:5433/lemon' node e2e/backup-restore.mjs
# 反證：跳過還原後 provisioning，B3 必須紅，B4 必須硬失敗
TEST_DATABASE_URL='postgres://lemon:<password>@127.0.0.1:5433/lemon' node e2e/backup-restore.mjs --mutation=skip-provisioning
```

預設 API port `18430`、獨立 role `lt_e2e_br_app`；可用 `E2E_API_PORT` 及 `E2E_RUNTIME_ROLE` 隔離並行 run。runner 永遠禁止 create／alter／adopt／drop live `lt_app`，只讀取及記錄佢是否存在；測試 role 已存在會硬失敗，絕不接管其他 run。正常 restore 保留物件 ownership，令內部 `SECURITY DEFINER` 擁有者不變；B4 專用 `--no-acl` 模擬未 provisioning。dump 放在 `/tmp` 並於 `finally` 刪除；三個一次性 DB、測試 role、server、port、dump、`idle in transaction` 及本次 orphan Chrome 全部硬斷言清零（live `lt_app` 唔屬測試殘留，唔會碰）。

## 程序崩潰／重啟（`crash-restart.mjs`）

獨立 runner 不修改金路 lifecycle；每個 R 情境各自建立及刪除一次性 DB，對同一 DB 的真 EE `lt-server` 送 `SIGKILL` 後重啟。預設 API／mock port 為 `18330/18332`，可用 `E2E_API_PORT`／`E2E_WEBHOOK_PORT` 改；artifact 預設 `/tmp/open-lemontree-e2e-crash`。

```sh
TEST_DATABASE_URL='postgres://lemon:<password>@127.0.0.1:5433/lemon' node e2e/crash-restart.mjs
# 開發單一情境：--only=R1／R2／R3／R4（完整驗收不設 --only）
```

每個情境以真 HTTP 建 `10@100 + 10@30 + 1@1` 三批收貨、賣 2 件再退 1 件，令崩潰前後 FIFO `remaining_value` 及帶方向 stock ledger 成本都等於 **1201**，逐筆分錄借貸平衡，並檢查 order／return／journal／ledger／FIFO source 無孤兒。R1 對完整業務 snapshot 做重啟前後 byte-equivalent JSON 對帳；R2 用一次性 `pg_sleep` trigger 將已送出、未回應 checkout 停在交易途中，重啟後先證整筆 rollback，再以同 idempotency key 成功重試及重放；R3 真走 `500 → held in-flight → restart → 200`，一個 event 只有一條 delivery 及一次成功 HTTP/DB attempt；R4 兩條已送出 checkout 同時崩潰，重啟後並發重試，無 500／卡住或重複單。

R3 產品實際 claim lease 為 5 分鐘；測試重啟後只以現有 `plugin_schedule_retry` 將同一 pending row 提前到期，不改 status、attempt 或結果。R2/R4 暫停 trigger 在重試前移除。此 runner 是 API／DB 持久性測試，不啟動 Chrome／Vite；原 `run.mjs` 的真 Chrome 金路仍是獨立必跑驗收。收尾硬斷言本次 process、port、`lemon_e2e_*`、E2E role、`idle in transaction` 及本次 profile orphan Chrome 全為 0。

## 並發鎖次序（`concurrency.mjs`）

```sh
TEST_DATABASE_URL='postgres://lemon:<password>@127.0.0.1:5433/lemon' node e2e/concurrency.mjs
# 鎖次序 mutation 的藉點單情境
TEST_DATABASE_URL='postgres://lemon:<password>@127.0.0.1:5433/lemon' node e2e/concurrency.mjs --only=C5
```

C1–C4 覆蓋超賣防線、同單同 key replay 及並發日結讀寫；C5 用相反順序雙商品購物車真行使 M04 鎖次序；C6 跨兩倉並在每倉加一組相反順序競爭者，使跨倉及每倉鎖環都有覆蓋；C7 斷多行庫存不足全交易回滾；C8 斷由零開始同 key 建單＋結帳；C9 以 30 並發及真 `FOR UPDATE` lock holder 斷 `lock_timeout`／deadlock。所有情境同時斷全庫及**每商品** FIFO ≡ journal-backed 1201；C4 另斷每個並發回應的內部金額關係。
