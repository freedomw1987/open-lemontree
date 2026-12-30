# SPIKE-502 / 03 — 「舊客遷移至 Open LemonTree」標準交付手冊

**讀者：實施工程師。** 本手冊以目前已落地的 API 為準，不要求修改 Rust core，也不允許直接寫新 PostgreSQL 表。範例 host `https://olt.example.internal`、幣種 HKD 只作示範；實際值以客戶簽認的遷移設計為準。

## 1. 標準交付範圍與停止條件

### 1.1 可標準交付

1. organization／store／warehouse 建立與舊 website／warehouse crosswalk。
2. `item → products`、`client → clients` 主檔及已註冊 Custom Fields。
3. 截止日正數庫存結餘，以 `opening_balances` dataset 產生 M04 `opening_balance` ledger＋FIFO layer。
4. 客戶簽認的截止試算表，以 M05 `source_type=opening` 產生借貸平衡 journal；AR 以新 client party 分拆。
5. 數量／估值／主檔筆數／試算表對帳、切換與整體回滾預案。

### 1.2 不屬標準交付，發現即另開變更單

- 歷史 `sale_order`／明細逐筆匯入（現行沒有 M06 POS 表或 endpoint）。
- 歷史 stock ledger 全量重放、lot／效期、多單位換算、舊商品媒體 binary、CMS。
- 診所預約／診症、珠寶金價計價引擎、供應商 CRUD、支付 token／會員整合、舊密碼。
- 會計期間關帳遷移（新表只有 `journal_entries.entry_date`，沒有期間表）。
- 負庫存期初、同倉同商品多個期初成本層、自訂 opening 發生時間。

**Go/No-Go：** 客戶若要求以上任一項作驗收必要條件，不得以「Custom Fields 可以裝」帶過；先停住正式匯入，另評估插件／核心開發。

## 2. 交付工作區與證據包

在客戶批准的**安全暫存區**建立以下結構，不要寫入舊 PHP 目錄：

```text
migration-<client>-<cutoff>/
  00-intake/          # DB 版本、SHOW CREATE TABLE、website/custom 目錄、範圍簽認
  01-source/          # 加密 MySQL dump、唯讀 CSV、row counts、checksums
  02-quality/         # R01–R10 逐行例外、處理決定、reviewer
  03-crosswalk/       # website/item/client/warehouse/account/user/舊單據 ID → 新 UUID
  04-input/           # products/clients/opening_balances CSV 或 JSON、opening journals JSON
  05-dry-run/         # 每批 request metadata＋完整 Dry-Run response
  06-commit/          # commit response、重試決定、import/export 證據
  07-reconcile/       # 主檔、庫存、FIFO、TB、AR/AP 對帳與簽認
  08-cutover/         # freeze、切換、回滾演練紀錄
```

所有檔案記錄 SHA-256；含個資／醫療／支付資料時加密、限制權限、設定保留期限，不用普通 chat／email 傳送。

## 3. 階段 A — 前置檢查（正式匯出前）

1. **鎖定範圍：** 逐個 `website_id` 決定獨立 organization 或排除；列出自訂目錄、倉庫、幣種、批次／負庫存／訂單／會計使用情況。新系統是單組織多門店，不把多 website 靜默混為一個 org。
2. **取得真 DDL：** 客戶提供 read-only DB 帳號與網絡路徑；在 replica 執行 `SELECT VERSION()`、各目標表 `SHOW CREATE TABLE`、`information_schema.COLUMNS`。model 欄位只是起點，客戶 schema drift 以真 DDL 重跑 mapping review。
3. **確認資料量：** 目標表 row count、custom **實目錄**數（symlink alias 不重複計）、髒資料比率、journal 行數、倉庫數，回填 `04-effort-estimate.md` 的變數；超範圍先改報價。
4. **核對新環境版本：** 本手冊對應的 OpenAPI 必含 `import-export`、`inventory/stock`、`accounting/journals/trial-balance`（`openapi/openapi.json:4396,4520,5220,531,944`）。缺任一項即停止，不假裝有替代工具。
5. **建立權限：** 遷移帳號需 `identity:manage`、`custom_field:write/read`、`data:import/export`、`stock:read`、`accounting:manage/post/read`；期初倉庫必須在 caller warehouse scope（`import_export.rs:719-731`）。正式後撤除不再需要的高權限。
6. **備份與還原演練：** 舊 MySQL 完整備份；新 PostgreSQL 在空白狀態備份並實測還原到獨立環境。只做過一次桌面演練不算完成，要記錄還原時間與對帳結果。
7. **兩次 rehearsal：** 至少一次全量、一次正式 cutoff 候選快照；用可丟棄的新實例，禁止首次在生產新實例試匯。

## 4. 階段 B — 舊庫匯出與凍結快照

### 4.1 邏輯備份（範例，於安全暫存主機執行）

```bash
mysqldump --host=<readonly-host> --user=<readonly-user> --password \
  --single-transaction --quick --routines --triggers --hex-blob \
  --default-character-set=utf8mb4 --databases <legacy_db> \
  --result-file=01-source/legacy-full.sql
```

`--single-transaction` 只對 transactional tables 提供一致快照；若舊庫混有 MyISAM，須短暫停寫或用服務商 snapshot，並如實記錄一致性邊界。`--default-character-set=utf8mb4` **不會修復**已雙重編碼資料。

### 4.2 結構與資料匯出

- 另做 `--no-data` schema dump；保存所有目標表及 lookup（`item, client, warehouse_amount, stock_entry, stock_entry_item, sale_order, sale_order_item, account, general_ledger, account_log, journal_entry, journal, warehouse, unit, lot, exchange_rate, supplier` 和實際多態類型）。
- 用 read-only SQL 匯出原始 CSV，不做即席 UPDATE；清洗只在 staging copy。保存 `created_at` 原字串與必要 HEX，避免時間／編碼不可追溯。
- 在匯出前後記錄每表 `COUNT(*)`、min/max id、max updated_at、schema fingerprint、dump checksum。正式 cutoff 時舊系統設 read-only／停寫，重做最終快照，不把 rehearsal 的舊數據當最終數據。

## 5. 階段 C — 清洗與產生匯入檔

依 `02-cleaning-rules.md` R01–R10 產生例外表；open exception 未簽認不得進入 Dry-Run。

### 5.1 Crosswalk 與共同規則

- `website_id → organization`、`warehouse_id → warehouse code/UUID`、`item.id → SKU/新 UUID`、`client.id → code/新 UUID`、`account.id/code → 新科目 code`。
- 時間先保留原值，再按簽認時區轉換；舊整數 ID 不當新 UUID。
- 主檔只匯入確定 active 的資料。CSV 沒有 `is_active/created_at/updated_at`；停用記錄封存，或成功後另走 CRUD。
- 數字以十進位字串，最多 4 位小數；金額不用 float；UTF-8 CSV（可有 BOM）或 JSON，單欄≤64KiB、單批≤50,000 rows、≤10MiB（`csv_io.rs:8-9`、`import_export.rs:33`）。切批後只保證**每批各自 atomic**，不是整個遷移一個交易。

### 5.2 `products` 官方格式

必需 headers：`sku,barcode,name,price,currency,unit`；clients CF 以外的商品行業欄用 `custom_fields.<key>`（`import_export.rs:75-79,339-391`）。

```csv
sku,barcode,name,price,currency,unit,custom_fields.weight,custom_fields.ring_size
GT-001,489000000001,示範戒指,12000.0000,HKD,件,3.250,12
```

- 來源以 `item.code/pos_code/name/price` 為主；currency 來自 org 簽認值；unit_id 先換 unit.name。
- 先註冊每個 CF，否則報「Custom Field 未註冊或已停用」。JSON 的 number/boolean 用原生型別，不要全部當字串。
- `product` CMS 表預設只封存，不與 item 無條件合併。

### 5.3 `clients` 官方格式

必需 `code,name`；可選 `contact_name,phone,email,address,custom_fields.<key>`（官方 template 實作 `import_export.rs:915-926`）。

```csv
code,name,contact_name,phone,email,address,custom_fields.gender,custom_fields.birth_date,custom_fields.had_chinese_treatment,custom_fields.allergy_notes
C-001,陳大文,陳大文,+85212345678,client@example.com,香港,M,1980-01-31,true,青霉素、花生
```

空 CF cell 等於未提供；required Schema 仍會擋缺值。多個 allergy 先組成字串；不可提交 array 給 string CF。

### 5.4 `opening_balances` 官方格式

必需且只有標準四欄：`product_sku,warehouse_code,quantity,unit_cost`（`import_export.rs:76-79,927-931`）。

```csv
product_sku,warehouse_code,quantity,unit_cost
GT-001,WH01,2.0000,3500.0000
```

- 由有效 `warehouse_amount` 按 warehouse+item 聚合；lot 不進新檔。
- quantity 必須>0、unit_cost≥0；同 pair 全批次只出現一次，且目標 pair 從無任何 stock ledger。
- 成本以批准公式轉基準幣；不要用 `average_cost/total_cost` 掩蓋與 `amount*cost*rate` 的差異。
- `occurred_at` 由正式匯入當下生成；截止日期保存在 `source_id/memo/快照證據`，不是假裝 backdate。

### 5.5 歷史訂單與會計輸入

- `sale_order` 全量只封存；不能用 products/clients CSV 假裝遷移訂單。
- 以舊 receipts／journal／未結清單據三方核對截止 AR/AP，不能只靠 `sale_order.is_pay`。
- 每個 organization 產生平衡的 opening journal JSON；資產正餘額通常 debit、負債／權益正餘額通常 credit， contra／負餘額須反方向，全部經會計負責人簽認。
- `journal.direction=debit/credit` 可直接換 side；`account_log.direction=in/out` 必須按科目 normal balance 換邊。舊 `enquity` 轉新 `equity`。

## 6. 階段 D — 新系統初始化與 Schema 先行

### 6.1 初始化與登入

`POST /api/v1/setup` 只可成功一次（`openapi/openapi.json:6009`）：

```bash
curl -sS -X POST "$BASE/api/v1/setup" -H 'Content-Type: application/json' --data-binary @- <<'JSON'
{"company_name":"示範公司","admin_name":"遷移管理員","admin_email":"migration@example.com","admin_password":"<由秘密管理工具注入且至少12字元>","store_name":"總店","store_code":"S01","warehouse_name":"主倉","warehouse_code":"WH01","base_currency":"HKD"}
JSON

TOKEN=$(curl -sS -X POST "$BASE/api/v1/auth/login" \
  -H 'Content-Type: application/json' \
  --data '{"email":"migration@example.com","password":"<秘密注入>"}' | jq -r '.token')
AUTH="Authorization: Bearer $TOKEN"
```

不要在 command history／證據包留下真密碼或 token。額外 store／warehouse 用已存在的 `POST /api/v1/identity/stores`、`POST /api/v1/identity/warehouses`（OpenAPI `4013` 起），warehouse payload 為 `store_id,code,name,allow_negative_stock,is_default`；保存回傳 UUID。

### 6.2 註冊 Custom Fields

逐一 `POST /api/v1/catalog/custom-fields`，payload 取自已簽認的 `02-cleaning-rules.md`；用 GET 列表確認 entity/key/enabled，再產生主檔檔案。Schema 沒有註冊完成前，不准 Dry-Run 後用「忽略 CF 錯」通關。

### 6.3 科目準備

1. `GET /api/v1/accounting/accounts?per_page=100&page=1` 取得十個內建科目及 UUID（`openapi/openapi.json:19`）。
2. 其他舊科目用 `POST /api/v1/accounting/accounts`，payload `code,name,account_type,parent_id,requires_party_type`；先保存 old→new code crosswalk。
3. `1101` requires client、`2001` requires supplier。現行沒有 supplier CRUD，AP 若在必交付範圍，先另案確認穩定 supplier UUID／名稱與主檔缺口，不可假稱已完成供應商遷移。

## 7. 階段 E — 官方範本、Dry-Run 與正式匯入

### 7.1 下載範本（可選但建議）

```bash
curl -sS "$BASE/api/v1/import-export/products/template?format=csv" -H "$AUTH" -o 04-input/products-template.csv
curl -sS "$BASE/api/v1/import-export/clients/template?format=csv" -H "$AUTH" -o 04-input/clients-template.csv
curl -sS "$BASE/api/v1/import-export/opening_balances/template?format=csv" -H "$AUTH" -o 04-input/opening-template.csv
```

需要 `data:import`。商品官方 CSV template 只列標準欄；實際已註冊的 `custom_fields.*` 要按本手冊加上。

### 7.2 每批 Dry-Run

```bash
curl -sS -X POST "$BASE/api/v1/import-export/products/dry-run" \
  -H "$AUTH" -H 'Content-Type: text/csv; charset=utf-8' \
  --data-binary @04-input/products-001.csv \
  -o 05-dry-run/products-001.json -w '%{http_code}\n' | tee 05-dry-run/products-001.http
jq '{total_rows,importable_rows,error_count:(.errors|length),errors}' 05-dry-run/products-001.json
```

將 dataset 換成 `clients`、`opening_balances` 重複。**HTTP 200 不代表無錯**，必須 `.errors|length==0`；回報包含 row_number/field/code/message、total/importable、transaction_mode=atomic。Dry-Run 不寫正式表／Outbox／Audit（`import_export.rs:834-851`）。

### 7.3 Commit 順序與失敗處理

1. Custom Fields → 2. products → 3. clients → 4. opening_balances → 5. opening journals。每批 commit 前用**同一 bytes、同一目標狀態**重跑 Dry-Run。

```bash
curl -sS -X POST "$BASE/api/v1/import-export/products/commit" \
  -H "$AUTH" -H 'Content-Type: text/csv; charset=utf-8' \
  --data-binary @04-input/products-001.csv \
  -o 06-commit/products-001.json -w '%{http_code}\n' | tee 06-commit/products-001.http
```

成功應回 `imported_rows`＋`transaction_mode=atomic`。任一列失敗整批回滾；422 是逐行錯、409 是唯一鍵／opening 衝突。**不可盲目重放：** products/clients commit 不是冪等 API，成功後重放會撞 unique key；先核對 HTTP／body、DB 狀態與網絡超時是否真的未 commit，再決定重建整個目標或從下一批續做。

期初 commit 的每列實際呼叫 `opening_balance_in_tx`（`import_export.rs:786-798`），同批建立 Stock Ledger＋FIFO。它禁止已有任何流水的 pair；因此 `opening_balances` export 可用於對帳或另一個**空目標**，不可原樣再匯回同一實例。

## 8. 階段 F — 期初會計過帳

使用 `POST /api/v1/accounting/journals`（`openapi/openapi.json:531`），每個請求必帶唯一 `Idempotency-Key`。例：把已確認的 AR 截止餘額與期初權益配平；金額必須是正數字串，party 三欄成套。

```bash
curl -sS -X POST "$BASE/api/v1/accounting/journals" \
  -H "$AUTH" -H 'Content-Type: application/json' \
  -H 'Idempotency-Key: migration-2026-12-31-ar-0001' \
  --data-binary @- <<'JSON'
{
  "entry_date":"2026-12-31",
  "memo":"舊系統截止 2026-12-31 期初應收；來源對帳包 AR-0001",
  "source_type":"opening",
  "source_id":"legacy-cutoff-2026-12-31-ar-0001",
  "base_currency":"HKD",
  "lines":[
    {"account_code":"1101","side":"debit","amount":"1000.0000","party_type":"client","party_id":"<新 client UUID>","party_name":"陳大文"},
    {"account_code":"3001","side":"credit","amount":"1000.0000"}
  ]
}
JSON
```

- 存貨估值另以 `1201` 借方與已確認的期初權益／差額科目配平；金額應等於 opening FIFO 總估值，不再把舊銷售收入重過一次。
- 每筆 2–1000 行、Σ借=Σ貸；每個 entry_date 是截止日，posted_at 是實際過帳時間。相同 key＋相同 payload 可安全重放；同 key 不同 payload 會 409，所以 key 來自穩定批次 ID，不要重用。
- 舊幣種與兩個匯率不能完整表示時，先以基準幣計算每行金額，將原幣證據留對帳包；不要為遷就 API 任意選率。
- 過帳後不可修改／刪除。資料錯誤只能用 `POST /api/v1/accounting/journals/{id}/reverse` 紅沖再開正確分錄；這是會計更正，**不是整體 rollback**。

## 9. 階段 G — 對帳（只用真 endpoint）

所有查詢保存 request URL、分頁、response、執行時間與 reviewer；金額用十進位工具加總，不用 jq 浮點算術。

### 9.1 主檔

```bash
curl -sS "$BASE/api/v1/catalog/products?status=all&page=1&page_size=100" -H "$AUTH" -o 07-reconcile/products-p1.json
curl -sS "$BASE/api/v1/catalog/clients?status=all&page=1&page_size=100" -H "$AUTH" -o 07-reconcile/clients-p1.json
curl -sS "$BASE/api/v1/catalog/custom-fields?entity=product&page=1&page_size=100" -H "$AUTH" -o 07-reconcile/product-cf.json
```

逐頁核對 `total`、SKU/barcode/code、價格／單位／幣種及 CF。需要新 UUID 時用 products 精確 barcode 查詢或 clients 查詢後在本地驗證 code；不要用模糊 q 的第一筆直接配對。另用 `/import-export/{dataset}/export` 驗證 UTF-8、欄位與 custom fields 可讀回；export 每頁最多 1000 筆，需讀 `X-Total-Count/X-Page/X-Page-Size`（`import_export.rs:980-990`）。

### 9.2 庫存與 FIFO

```bash
curl -sS "$BASE/api/v1/inventory/stock?warehouse_id=<UUID>&page=1&page_size=100" -H "$AUTH" -o 07-reconcile/stock-p1.json
curl -sS "$BASE/api/v1/inventory/products/<productUUID>/ledger?warehouse_id=<UUID>&page=1&page_size=100" -H "$AUTH" -o 07-reconcile/ledger-p1.json
curl -sS "$BASE/api/v1/inventory/products/<productUUID>/layers?warehouse_id=<UUID>&page=1&page_size=100" -H "$AUTH" -o 07-reconcile/layers-p1.json
```

- `/inventory/stock` 的每列 `quantity/valuation` 與舊批准快照逐 pair 比對；逐頁以 Decimal 加總 valuation。
- ledger 必須是 `movement_type=opening_balance`、`reference_type=opening_balance`，quantity 正數；layers 的 remaining_qty/unit_cost/remaining_value 與期初檔及 stock valuation 一致。
- 只比對總數不合格；每個 SKU×warehouse 都要比。lot 差異屬已知不保留項，不可寫成「批次完全一致」。

### 9.3 會計

```bash
curl -sS "$BASE/api/v1/accounting/trial-balance?start_date=2026-12-31&end_date=2026-12-31" -H "$AUTH" -o 07-reconcile/trial-balance.json
curl -sS "$BASE/api/v1/accounting/journals?start_date=2026-12-31&end_date=2026-12-31&page=1&per_page=100" -H "$AUTH" -o 07-reconcile/journals-p1.json
jq '{total_debit,total_credit,items,sub_ledgers}' 07-reconcile/trial-balance.json
```

驗收：`total_debit==total_credit`；逐科目 `closing_balance` 與簽認 TB 一致；`sub_ledgers` 逐 client AR 與舊未收明細一致；1201 closing 與 FIFO 總估值一致。需要逐科目明細時用 `/api/v1/accounting/accounts/{id}/ledger`（`accounting.rs:363-389`）。party filter 會以完整分錄過濾，不能用其 totals 當全帳總計（OpenAPI trial-balance 描述）。

### 9.4 對帳簽核表

| 類別 | 必過條件 |
|---|---|
| 商品／客戶 | 筆數與逐鍵一致；CF schema 和值抽樣全量規則通過；重複鍵=0 |
| 庫存 | 每倉每 SKU quantity 一致；開账 ledger／FIFO 齊；valuation 差異在簽認十進位容差內 |
| AR／AP | 每 party 與總額均一致；缺 supplier 主檔不得宣稱 AP 主檔完成 |
| Trial Balance | 總借=總貸；逐科目差異=0或各有批准調整；1201=庫存估值 |
| 排除項 | 歷史訂單／lot／CMS／支付等列明「只封存」且封存包 checksum 可讀 |

## 10. 階段 H — 上線切換

1. 全量 rehearsal 對帳簽核後，公告停寫窗口；舊 PHP／cron／webhook／支付回調全部停寫，不只關 POS 畫面。
2. 做最終一致快照與 delta 檢查；若停寫前仍有交易，不能沿用舊 Dry-Run，必須重做受影響批次。
3. 按本手冊完成最終匯入與對帳，由業務＋倉庫＋會計三方簽字。
4. 才開放新系統寫入；舊系統保持唯讀作查歷史，監察首筆入庫／銷售／退貨（若對應新模組已在客戶版本落地）及首日日結。
5. 交付證據包、已知排除項、新管理員／權限、備份還原說明；撤除暫時高權限與暫存個資。

## 11. 回滾預案（必須事前演練）

- **單批未 commit／commit 失敗：** 該批 atomic rollback；修正檔案後重跑 Dry-Run。先前成功批次不會自動回滾。
- **切換前發現重大錯誤：** 停止所有新寫入，關閉新入口，將**整個新 PostgreSQL**還原到遷移前空白備份，再從修正後證據包重跑；舊 MySQL 保持原狀可恢復服務。不可手動 DELETE stock ledger／balances／journals 當回滾，因新核心刻意禁止（`0002_inventory_hardening.sql:10-48`、`0001_accounting_init.sql:121-147`）。
- **已開放新交易後：** 還原空白備份會刪掉新交易，不能直接執行。先凍結並啟動事故決策；保存新交易，會計錯誤用 reversal，庫存錯誤用受控調整流程，必要時在獨立環境重建後再切換。
- 回滾目標、最長停機、資料損失點（RPO）、還原時間（RTO）、決策人與聯絡方式寫入 `08-cutover/rollback-signoff.md`；未演練不得正式切換。

## 12. 完成定義

只有同時滿足才算交付：所有適用批次 Dry-Run 無錯、commit 有證據、三方對帳簽核、排除項與限制白紙黑字、回滾演練成功、舊資料與 crosswalk 可審計、權限與個資暫存已收尾。沒有歷史訂單或 lot 的標準落點時，交付敘述必須是「主檔＋期初快照遷移」，不得寫「整個舊 ERP 完整遷移」。
