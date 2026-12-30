# E2E 守門硬化報告

日期：2026-12-29  
範圍：F-01、F-02、F-03、F-04、F-05（只補準聲明）、F-06  
改動：`e2e/run.mjs`、`e2e/hardening.mjs`（新）、`e2e/hardening.test.mjs`（新）、`e2e/README.md`；產品／前端行為零改動。

## 0. 結論

五項行為缺口已修，F-05 的 300s／3600s 覆蓋差異已寫準。兩次最終 E2E 連跑全綠；CE 256、EE 244、fmt、clippy、OpenAPI diff 全部通過。最後外查 0 個 `lemon_e2e_*` DB、0 個相關 process、三個 port 全 free，live `lemon` 五張關鍵商業表仍是 0 row。

核心原則已落實：log 不再講大過實際檢查；Chrome override、殘留數字、PDF 寬高、秘密掃描都有真檢查及 fail-loud 路徑。

## 1. Gate 1（TDD）：先紅後綠

### 修改前 baseline

指令：

```sh
CHROME_PATH=/nonexistent node e2e/run.mjs
```

實際舊行為：`BASELINE_INVALID_CHROME_EXIT=0`，`PREFLIGHT_PASS` 指向系統 Chrome，最後 `E2E_PASS`。即 reviewer 的 F-01 可重現，會假綠。

新增 `node --test e2e/hardening.test.mjs` 後，未實作時首先因 `hardening.mjs` 不存在而紅；補上 helper 後、未改 runner 時仍有 2 個紅：Puppeteer fixture 寫錯及 F-03 死碼。fixture 修正為只讓系統路徑存在，沒有放寬斷言。

### 修改後

```text
$ node --check e2e/run.mjs && node --check e2e/hardening.mjs
$ node --test e2e/hardening.test.mjs
# tests 8
# pass 8
# fail 0
```

八個探針覆蓋：兩個 Chrome override、無 override fallback、活 process 殘留、port 殘留、F-03 防復發、三個紙張物理尺寸、秘密 keyword 邊界／原值比對。

## 2. F-01：明確 Chrome override 不再靜默 fallback

`chromePath()` 現在按 `CHROME_PATH` → `PUPPETEER_EXECUTABLE_PATH` 選明確 override；override 有值但檔案不存在，即拋出具名 `E2E_FATAL`。只有兩者均未設定，才尋找系統 Chrome／Chromium。

### 硬失敗實測

```text
INVALID_CHROME_EXIT=1
E2E_FAIL Error: E2E_FATAL: CHROME_PATH points to a missing Chrome/Chromium executable: /nonexistent; explicit overrides never fall back
CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
E2E_EXIT code=1 duration_ms=141
```

正常 fallback（兩個 override 都不設）最終 Run 1 PASS；明確指定真 Chrome：

```text
PREFLIGHT_PASS chrome=/Applications/Google Chrome.app/Contents/MacOS/Google Chrome postgres_container=open-lemontree-postgres-1 api_port=18130 web_port=18131
E2E_PASS duration_ms=6372 evidence=/tmp/e2e-hardening/final-run-2/evidence-76960-cc49baef857c.json
```

README 已把「缺任何一個都硬失敗」收窄為準確語義：指定錯 override 硬失敗；未指定才 fallback。

## 3. F-02：殘留數字由真檢查計算，有殘留即 fail

`cleanup()` 現在會：

1. 用 `ps -axo pid=,ppid=,pgid=,args=` 查 tracked PID、detached process group、Chrome／子程序 descendants，過濾已 reaped 的 `<defunct>`；
2. 對 API／Vite／mock 三個 TCP port 真連線，區分 `free`／`occupied`／`unknown`；
3. drop 後查 `pg_database`，再查 `idle in transaction`；
4. 任一殘留、佔用或 unknown 都加入 cleanup failure，非零退出。

正常實跑：

```text
CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
```

### 人為殘留 mutation（只在 `/tmp`，repo 無此 mutation）

複製 runner 到 `/tmp/e2e-hardening/mutant-e2e/run.mjs`，令 cleanup 故意不停 `pos-vite`，並 unref 讓父程序能真實退出。結果：

```text
RESIDUAL_MUTATION2_EXIT=1
MUTANT_RESIDUAL skip=pos-vite
DB_DROP name=lemon_e2e_76356_dcea099a4b22 verified=true
CLEANUP_ASSERT residual_processes=1 occupied_ports=1 unknown_ports=0 idle_in_transaction=0 database_dropped=true
E2E_CLEANUP_FAIL Error: E2E_FATAL: cleanup failed: residual processes: 76400:...vite.js --host 127.0.0.1 --port 18131 --strictPort; occupied ports: 18131
E2E_EXIT code=1 duration_ms=7273
```

mutation 後已停 PID 76400；還原外查三個 port free、`lemon_e2e_%` DB=0。

## 4. F-03：刪除死碼

選擇 **刪除**，不實作 `E2E_FORCE_DB_NAME`。理由：強制固定 DB 名會增加並行碰撞及誤用 live DB 的風險；現有 `lemon` pathname credential-template 檢查＋每次 random `lemon_e2e_<pid>_<random>`＋drop 驗證已是真保護，毋須保留一個誤導維護者的假開關。

```diff
-  if (process.env.E2E_FORCE_DB_NAME === "lemon") fail("refusing to use live lemon; generated one-time DB is mandatory");
```

`e2e/run.mjs` 已無此字串；Node 探針防止死碼回流。

## 5. F-04：三個紙張都驗頁數、寬、高、文字

Step 6 對 `80mm`、`58mm`、`A4` 各開一個真 POS tab，經真掃碼及 checkout 201 產生收據，再 Chrome print-to-PDF。額外兩單之前會真補貨，避免第二單後庫存歸零令第三單 409。

期望值由物理 mm 獨立換算，不是從量出來的 PDF 回填：紙卷 `58/80 × 320mm`，A4 `210 × 297mm`，寬高容差各 1pt；每張必須 1 頁並含自己的單號。

最終 Run 2：

```text
PDF_ASSERT {"paper":"80mm","pages":1,"width_pt":227.03999,"height_pt":906.95996,"expected_width_pt":226.7716535433071,"expected_height_pt":907.0866141732284,"contains_order":true}
PDF_ASSERT {"paper":"58mm","pages":1,"width_pt":163.919998,"height_pt":906.95996,"expected_width_pt":164.40944881889766,"expected_height_pt":907.0866141732284,"contains_order":true}
PDF_ASSERT {"paper":"A4","pages":1,"width_pt":594.95996,"height_pt":841.91998,"expected_width_pt":595.2755905511812,"expected_height_pt":841.8897637795276,"contains_order":true}
STEP6_PASS papers=80mm,58mm,A4 pages_each=1 width_height_text_verified=true
```

## 6. F-06：秘密掃描覆蓋擴闊，並列明界線

### 6.1 audit keyword 掃描

`audit_logs::text` 用 case-insensitive identifier 邊界 `(^|[^a-z0-9_])...(…)([^a-z0-9_]|$)`，避免舊 `token` 子字串策略誤中 `tokenizer`。實際覆蓋：

- `password_hash`、`token_hash`、`api_key_hash`、`hmac_secret`、`private_key`；
- `access_token`、`refresh_token`、`argon2`、`bearer`；
- 獨立字詞 `hash`、`secret`、`token`、`refresh`。

核心 SQL：

```sql
select count(*)
from audit_logs
where audit_logs::text ~* '(^|[^a-z0-9_])(password_hash|token_hash|api_key_hash|hmac_secret|private_key|access_token|refresh_token|argon2|bearer|hash|secret|token|refresh)([^a-z0-9_]|$)';
```

### 6.2 DB credential 原值掃描

從以下欄位取原值（只留記憶體，不寫 evidence／log），逐一要求不能在 serialized audit rows、最終 evidence、runner／server／Vite text logs 出現：

```text
users.password_hash
refresh_tokens.token_hash
plugins.api_key_hash
plugin_secrets.hmac_secret
plugin_api_tokens.token_hash
webhook_deliveries.signature
webhook_delivery_attempts.signature
webhook_delivery_attempts.claim_token
```

SQL 形態是各欄 `union all` 成 `{source,value}` JSON；掃描結果只輸出命中來源類別，不輸出秘密值。另加入 runtime JWT／audit key、license private key／envelope、DB owner password／完整 credential template、access／refresh token、plugin API key／HMAC、setup password。

webhook signature 仍在記憶體做 HMAC 斷言，但 `WEBHOOK_RECEIVED`、Step 7 evidence、最終 `webhook_records` 都移除 signature，避免為了掃描而先把敏感 authentication artifact 寫落 artifact。

### 6.3 實測 0 命中

```text
DB_ASSERT audit_final {...,"row_count":14,"sensitive_hits":0}
STEP8_PASS ... sensitive_hits=0 stored_values_checked=13 artifact_secret_hits=0
SECRET_SCAN_ASSERT keyword_hits=0 exact_value_hits=0 stored_values_checked=24 evidence_and_text_logs=true
```

13 個 DB 原值＋11 個 runtime 值，共 24 個原值；audit keyword 0、audit／evidence／text logs 原值 0。

### 6.4 覆蓋範圍聲明（不是「全系統零秘密」）

覆蓋：上述列明 keyword、DB 欄位、runtime 值，以及 serialized audit、最終 JSON evidence、runner／server／Vite 文字 log。  
不覆蓋：binary PDF 內容、瀏覽器 localStorage／記憶體、外部 terminal scrollback、未列欄位、其他 DB、全系統所有可能的秘密形式。

## 7. F-05：只補準聲明

風險維持低，未改產品或 mock 行為。README 現明確寫：mock timestamp 窗口 **300 秒**，產品 `verify_webhook` **3600 秒**；金路只驗窗口內成功路徑，不驗 3600 秒邊界或窗口外重放。

## 8. 最終 E2E 連跑兩次

兩次均設 `TEST_DATABASE_URL` credential template，業務流量只去一次性 `lemon_e2e_*`。

### Run 1（無 Chrome override，驗正常 fallback）

```text
FINAL_RUN_1_EXIT=0
DB_DROP name=lemon_e2e_76714_b920ff1e61f5 verified=true
CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
SECRET_SCAN_ASSERT keyword_hits=0 exact_value_hits=0 stored_values_checked=24 evidence_and_text_logs=true
E2E_PASS duration_ms=6816 evidence=/tmp/e2e-hardening/final-run-1/evidence-76714-b920ff1e61f5.json
```

### Run 2（明確真 `CHROME_PATH`）

```text
FINAL_RUN_2_EXIT=0
DB_DROP name=lemon_e2e_76960_cc49baef857c verified=true
CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
SECRET_SCAN_ASSERT keyword_hits=0 exact_value_hits=0 stored_values_checked=24 evidence_and_text_logs=true
E2E_PASS duration_ms=6372 evidence=/tmp/e2e-hardening/final-run-2/evidence-76960-cc49baef857c.json
```

## 9. Rust／OpenAPI 回歸

| 指令 | 結果 |
|---|---|
| `cargo fmt --all --check` | exit 0，無輸出 |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0，Finished，0 warning |
| `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | exit 0，Finished，0 warning |
| `cargo test --workspace --no-fail-fast` | exit 0；**CE_PASSED=256 CE_FAILED=0 CE_IGNORED=0** |
| `cargo test -p lt-api --features ee --no-fail-fast` | exit 0；**EE_PASSED=244 EE_FAILED=0 EE_IGNORED=0** |
| `cargo run -p lt-api --bin gen-openapi -- /tmp/e2e-hardening/openapi.json`＋diff | **OPENAPI_DIFF_LINES=0** |
| `node --check e2e/run.mjs`／`e2e/hardening.mjs` | exit 0 |
| `node --test e2e/hardening.test.mjs` | 8 passed，0 failed |

全量 `cargo test` 各只跑一次，沒有超過 10 分鐘指令。

## 10. 改動邊界、migration 與最終殘留

以任務開始時保存的 `/tmp/e2e-hardening/run.before.mjs` 為時間基準，排除 `target`、npm dependencies、CDK 產物後，源檔 mtime 變更只有：

```text
e2e/README.md
e2e/hardening.mjs
e2e/hardening.test.mjs
e2e/run.mjs
```

另新增本報告 `reports/E2E-hardening.md`。沒有改 `docs/**`、`prototype/**`、根 README／ENGINEERING、根 compose、`.env*`、`guides/**`、`web-admin/**`、`pos-terminal/**` 源碼、`infra/**`、`.github/**`、`docker/**`。`npm ci`／Cargo 只產生 dependencies／build artifacts，沒有改前端行為。

逐 crate 對主工作區 `crates/*/migrations` 做 `diff -rq`：**MIGRATION_BYTE_DIFF=0，LINES=0**，既有 migration 逐位元組相同。

最後外查：

```text
18130 free
18131 free
18132 free
e2e_databases=0
e2e_idle_in_transaction=0
live_products=0
live_sales_orders=0
live_audit_logs=0
live_webhook_deliveries=0
live_stock_ledger=0
```

沒有 `git add/commit/push/stash`，沒有跑根 `docker compose`，沒有用 live `lemon` 做 E2E 業務流量。
