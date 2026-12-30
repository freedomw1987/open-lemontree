# SPIKE-502 / 05 — 證據索引、掃描紀錄與明確限制

## 1. 方法與實際掃描輸出摘要

採用「全域 `rg/find` 掃描 → 目標 model 精讀 → controller SQL／view 第二來源 → 新 migration／OpenAPI／實際 handler 核對」。**沒有逐個閱讀 237 個 model，沒有連接 MySQL，沒有改舊系統任何檔案。**

### 1.1 數量與目錄

執行：

```bash
find /Users/apple/www/lemontree/application/models -maxdepth 1 -type f -name '*_mdl.php' | wc -l
find /Users/apple/www/lemontree/application/controllers -type f -name '*.php' | wc -l
find /Users/apple/www/lemontree/application/controllers -type f ! -name '*.php' -print
find /Users/apple/www/lemontree/application/views/custom -mindepth 1 -maxdepth 1 -type d | wc -l
find /Users/apple/www/lemontree/application/views/custom -mindepth 1 -maxdepth 1 -type l | wc -l
find /Users/apple/www/lemontree/application/views/custom -mindepth 1 -maxdepth 1 | wc -l
```

實際輸出：

- `*_mdl.php` = **237**（與任務描述的 239 不同；與舊技術文檔的 237 一致）。
- controllers 下 PHP = **247**；全部檔案 = 249，另外兩個是 `controllers/index.html`、`controllers/test/README.md`。
- custom 頂層 **實目錄 = 66**，另有 **13 個 symlink 別名，總 entry = 79**；不是舊文檔宣稱的 80+。報價變數 C 以實際納入分析的 resolved 實目錄計數，alias 不重複計；`goldtouch` 與 `clinic` 都存在。抽樣目錄檔數：goldtouch 141、clinic 43；沒有宣稱逐檔審閱。

66 個目錄名：

```text
aacmauto, aippmcm, angelmission, autumn_boutique, babyinthehouse, bainian,
bannywines, bnielite, brandlee, ccentre, ccipamo, cfcforghk,
chunfengteahouse, ckshop, clinic, demoproduction, donation, douglas,
dpmacau, drwater, ellsworth, etalknews, excel_optical, fablongva,
filemanager_demo, game, goldtouch, healthyhk, herbalgy, hoihung,
hoiwao_real, ift_admission_website, ift_hotel_website, jporders,
kuongfuhong, kwongtai, lemontree-technology, liuchongboa, lokwamacau,
macausupport, marsbim, marscreative, marsgroup, marsgroup_new,
marsinternational, marsselection, marstree, mbimaorg, micah2023,
mingtakins, natraveltwaws, newmeo, opticalcentre, poison_wholesale,
professionalhonor, purezone, samurai_fish, sanwaseng, security_code,
smartdrug, smarthome, sunwacork, thanklife, thepureenergymo,
topix_uniform, webinarDemo
```

### 1.2 表名探索

執行（models＋controllers）：

```bash
rg -i -o --no-filename '(from|join)[[:space:]]+`?[a-zA-Z0-9_]+`?' \
  /Users/apple/www/lemontree/application/models \
  /Users/apple/www/lemontree/application/controllers |
  tr '[:upper:]' '[:lower:]' | awk '{print $2}' | tr -d '`' |
  sort | uniq -c | sort -nr | head -120
```

實際高頻輸出摘要：`item=16, sale_order=14, sale_order_item=7, void_sale=6, purchase_order_item=6, client=6, purchase_order=5, warehouse_log=4, warehouse_amount=4, cost=4, stock_entry=3, product=3`。這個 regex 只捕捉直接 SQL 字串，不是全庫表數或完整使用次數；動態 Query Builder 要另以 model table_name 補充。

目標 table_name 精確掃描證實：

```text
Product_mdl.php:11 product                 Item_mdl.php:11 item
Client_mdl.php:11 client                   Warehouse_amount_mdl.php:11 warehouse_amount
Stock_entry_mdl.php:10 stock_entry         Stock_entry_item_mdl.php:10 stock_entry_item
Sale_order_mdl.php:15 sale_order           Sale_order_item_mdl.php:10 sale_order_item
Account_mdl.php:10 account                 General_ledger_mdl.php:10 general_ledger
Account_log_mdl.php:10 account_log         Journal_entry_mdl.php:11 journal_entry
Journal_mdl.php:10 journal
```

### 1.3 欄位計數

以 constructor 中 `primaryKey/*Field` regex 取唯一欄位，實際輸出：

| 舊表 | 欄數 | 舊表 | 欄數 |
|---|---:|---|---:|
| product | 58 | item | 58 |
| client | 78 | warehouse_amount | 16 |
| stock_entry | 16 | stock_entry_item | 28 |
| sale_order | 91 | sale_order_item | 50 |
| account | 22 | general_ledger | 9 |
| account_log | 17 | journal_entry | 9 |
| journal | 27 | **合計** | **479** |

指定 8 表小計 **307**；`product.route` 有兩次 declaration，只計一次。`mapping.json` 驗證為 **13 tables / 479 mappings**，`jq empty` 通過；kind 統計：1:1=10、transform=79、split=10、custom_field=95、opening_only=36、archive=239、gap=10（stock_entry／stock_entry_item 的 id／code／stock_entry_id 已統一為 transform）。這些數字是本次 code 掃描，不是生產 DB column count。

## 2. 關鍵結論證據索引

### 2.1 舊側

| 結論 | 第一證據 | 交叉證據 |
|---|---|---|
| 存貨商品是 item，code/pos_code 對應 SKU/barcode | `application/models/Item_mdl.php:11,18,22` | `application/models/Stock_mdl.php:153-173`；goldtouch `js/tpls/modal_add_item_tpl.php:69-75` |
| product 是另一 CMS 實體 | `application/models/Product_mdl.php:11,17-53` | `application/controllers/test/BabyInTheHouse.php:146-154` 的 product_rel_item join |
| warehouse_amount 用 item_id 而非 product_id | `application/models/Warehouse_amount_mdl.php:11-25` | `application/controllers/goldtouch/Stock.php:82-87` |
| 舊庫存成本公式含 amount×cost×rate | `application/models/Warehouse_amount_mdl.php:18-25` | `application/controllers/goldtouch/Stock.php:82-84` |
| stock entry 多態至少七類 | `application/models/Stock_entry_mdl.php:391-412` | `application/models/Stock_mdl.php:127-133` join sale/purchase 實例 |
| sale_order/client/item 關聯 | `application/models/Sale_order_mdl.php:17-27`；`Sale_order_item_mdl.php:12-18` | `application/models/Statistic_mdl.php:5757-5768` |
| general_ledger 的 in/out 是加減 account.amount | `application/models/Account_log_mdl.php:22-25` | `application/models/General_ledger_mdl.php:51-77,85-111` |
| 真正 debit/credit 在 journal | `application/models/Journal_mdl.php:10,28-35` | `application/models/Journal_entry_mdl.php:87-128`；`application/controllers/api/Statistic.php:964-974` |
| 舊時間主要是 Unix timestamp | `application/core/MY_Model.php:555-567` | `application/models/Sale_order_mdl.php:443` |
| 舊 connection charset 是 utf8 | `application/config/database.php:65,71-72` | 只證明連線設定，未證明每列實際 encoding |
| goldtouch 重量／圈數／貨號語義 | `application/models/Item_mdl.php:23,30,40-41` | `application/views/custom/goldtouch/js/tpls/modal_add_item_tpl.php:126-154,227-233` |
| clinic 性別／出生／中醫／過敏 | `application/models/Client_mdl.php:19-20,67` | `application/views/custom/clinic/js/tpls/modal_add_client_tpl.php:56-75,102-113,154-156`；`application/controllers/api/Client.php:62-83` |
| client_allergy 是 link，不含 severity | `application/models/Client_allergy_mdl.php:10-18` | `application/models/Allergy_mdl.php:12-16` |

### 2.2 新側（權威 schema／實作）

| 結論 | 證據 |
|---|---|
| products/clients 標準欄、唯一鍵、JSONB | `crates/lt-catalog/migrations/0001_catalog_init.sql:4-39` |
| Custom Fields 五型別與完整 schema | `crates/lt-catalog/migrations/0001_catalog_init.sql:41-58`；`crates/lt-catalog/src/validation.rs:25-105,170-190`；`docs/ac/M00-US-003.md:8-16` |
| CSV/JSON encoding、50k rows、64KiB field | `crates/lt-catalog/src/csv_io.rs:8-9,47-91,207-226` |
| 10MiB、三個 dataset、required headers | `crates/lt-api/src/routes/import_export.rs:33,43-80` |
| Dry-Run 200 可帶錯；commit atomic | `crates/lt-api/src/routes/import_export.rs:677-714,736-832,834-925` |
| 官方範本實際欄位 | `crates/lt-api/src/routes/import_export.rs:927-978` |
| Stock Ledger 唯一事實來源、balance 由 trigger 投影 | `crates/lt-inventory/migrations/0001_inventory_init.sql:1-65` |
| opening 必須正數且 pair 無任何既有流水 | `crates/lt-inventory/src/repository.rs:357-395`；`crates/lt-api/src/routes/import_export.rs:568-655` |
| 直接寫庫存／balance 被禁止 | `crates/lt-inventory/migrations/0002_inventory_hardening.sql:10-48` |
| accounts/journal/lines 與 opening source_type | `crates/lt-accounting/migrations/0001_accounting_init.sql:3-58` |
| journal 2–1000 行、正數、借貸平 | `crates/lt-accounting/src/models.rs:164-236`；`crates/lt-accounting/migrations/0002_data_driven_party_rules.sql:91-121` |
| 1101/2001 party 規則 | `crates/lt-accounting/migrations/0002_data_driven_party_rules.sql:3-8,107-118` |
| 真查詢／過帳端點 | `openapi/openapi.json:19` accounts、`531` journals、`944` trial-balance、`4396` commit、`4520` dry-run、`4634` export、`4747` template、`4928` layers、`5035` ledger、`5220` stock、`6009` setup |
| Custom Fields API | `openapi/openapi.json:1708`；request schema `6745` |
| journal request／line schema | `openapi/openapi.json:8618,8667` |

## 3. 舊技術文檔與 code 的具體出入

`MIGRATION_TECHNICAL_DOCUMENTATION.md` 有參考價值，但不可當 schema 權威：

1. **warehouse_amount：** 文檔 `388-390,636-646` 寫 `product_id/book_amount`；model `Warehouse_amount_mdl.php:15-25` 是 `item_id/lot_id`，沒有 book_amount。
2. **sale_order：** 文檔 `500` 寫 `status ENUM(...)`；`Sale_order_mdl.php:17-107` 沒有 status，實際是 is_pay/type/enable/conclude_at 等。
3. **product：** 文檔 `445,578-580` 寫 meta_title/meta_description/meta_keywords；model 沒有。文檔 `549` 起的 product 結構也沒有反映 route 重複 declaration（`Product_mdl.php:20,23`）及 code 不可用註記（`55`）。
4. **client_allergy：** 文檔 `624-630` 寫 allergy_name/severity；model `Client_allergy_mdl.php:14-18` 是 client_id/allergy_id，無 severity。
5. **客製數量：** 文檔 `33,81,1315` 寫 80+；current checkout 實數 66 個實目錄，加 13 個 symlink 別名亦只有 79 個 entry；兩種計法都不能證明 80+。
6. **不存在 model：** 文檔 `1340,1345,1359,1364,1369` 的 Appointment/Prescription/Consignment/Diamond_cert/Custom_order model，在 `application/models` 對應檔均不存在。診所實際可證的是 Schedule、sale_order symptom/diagnosis/complain 等，不能照文檔生成 GIA／寄賣映射。
7. **庫存更新例子：** 文檔 `380-406` 的 product_id/amount_change 描述與 Warehouse_amount／Warehouse_log 實際 item 導向不一致；本報告沒有採用該示例作欄位依據。

## 4. 端到端映射示例（完成驗證第 7.3 項）

1. `application/models/Item_mdl.php:18` → `crates/lt-catalog/migrations/0001_catalog_init.sql:7`：`item.code → products.sku`；view 第二來源 `application/views/custom/goldtouch/js/tpls/modal_add_item_tpl.php:69-70`。
2. `application/models/Item_mdl.php:22` → `crates/lt-catalog/migrations/0001_catalog_init.sql:8,20`：`item.pos_code → products.barcode`；view 第二來源同檔 `74-75`。
3. `application/models/Client_mdl.php:21` → `crates/lt-catalog/migrations/0001_catalog_init.sql:26,38`：`client.code → clients.code`。
4. `application/models/Warehouse_amount_mdl.php:18` → `crates/lt-api/src/routes/import_export.rs:625-641` → `crates/lt-inventory/migrations/0001_inventory_init.sql:19`：舊結餘數量→opening CSV quantity→Stock Ledger；controller 公式第二來源 `application/controllers/goldtouch/Stock.php:82-84`。
5. `application/models/Journal_mdl.php:33` → `crates/lt-accounting/migrations/0001_accounting_init.sql:48`：debit/credit→side。

## 5. 無法核實／未完成項目（不得過度聲稱）

1. **沒有 live MySQL／dump：** 未核實實際 table 是否存在、MySQL 型別、nullable、default、index、constraint、row count、髒資料比例、實際編碼或數據值。所有 cleaning SQL 未執行。
2. **Model 不是完整 DDL：** 部分 model 可能繼承／動態改表，controller SQL regex 亦會漏 dynamic query；生产漂移必須以 `SHOW CREATE TABLE` 重做。
3. **交叉來源限制：** product/item/client/warehouse_amount/stock_entry/sale_order 有 controller／view 交叉證據；account/general_ledger/account_log 主要以 model 間引用交叉，未找到它們的 raw controller SQL，故不宣稱三者完成 controller 交叉驗證。
4. **Custom 抽樣有限：** 只精讀 goldtouch/clinic 的關鍵表單與相關 model，未逐一讀 66 目錄或 goldtouch 141／clinic 43 檔；其他行業欄位、同 key 不同義仍未盤點。
5. **會計權威待客戶確認：** code 同時有 general_ledger/account_log 與 journal_entry/journal，但沒有數據可判斷特定客戶哪套是實際帳務來源，亦未核實所有反轉／期間／外幣案例。
6. **sale_order 行為：** 已核實現行新系統無落點；沒有評估未來 M06/M09 實作後的逐單遷移，不應把本報告當未來版本保證。
7. **lot／UOM／成本層：** 已確認新 core 無完整舊 lot 映射，但沒有 live lot 數據驗證聚合成本；加權公式是與舊查詢一致的建議，仍須會計簽認。
8. **API 未實跑：** 沒有啟動新系統、呼叫 endpoint、上傳 CSV、產生 ledger/journal 或執行對帳；手冊中的 HTTP 行為來自實際 handler／OpenAPI，而非本次 E2E。
9. **報價未經項目校準：** 係數、人天、HKD 8,000–12,000/day、檔次及付款方式全是假設模型，不是市場報價或過往項目實績。
10. **mapping.json 是輔助索引：** constructor 逐欄機械生成＋本報告規則分類，未經客戶業務逐欄簽認；`archive` 不代表可以合法無限期保存個資。
11. **未跑重量級測試：** 本任務只有文件改動，未跑 cargo/npm；這不是代碼回歸通過聲明。

## 6. DoD 對照與交付檔

| 要求 | 狀態 | 交付／限制 |
|---|---|---|
| DoD-1 指定 8 表映射 | **完成（code-only）** | `01-field-mapping.md`：8/8、307 欄；擴展 13 表、479 欄；包含多態、opening 與借貸方向 |
| DoD-2 髒資料／多態／行業 CF | **完成（規則層）** | `02-cleaning-rules.md`：R01–R10 MySQL 檢測 SQL＋goldtouch/clinic schema；SQL 未對 live DB 執行 |
| DoD-3 標準交付手冊 | **完成（設計層）** | `03-migration-handbook.md`：匯出、清洗、官方格式、Dry-Run、commit、M04/M05 opening、真 endpoint 對帳、切換與回滾 |
| DoD-3 人天／報價模型 | **完成（假設模型）** | `04-effort-estimate.md`：可量度公式、三檔、風險與排除項；單價與係數待實績校準 |
| 證據與限制 | **完成** | 本檔；明確列出不可核實項目 |
| 機器可讀映射（可選） | **完成** | `mapping.json`：13 表、479 欄，jq 語法驗證通過 |

交付檔全部位於允許目錄：

```text
reports/spike-502/01-field-mapping.md
reports/spike-502/02-cleaning-rules.md
reports/spike-502/03-migration-handbook.md
reports/spike-502/04-effort-estimate.md
reports/spike-502/05-evidence-and-limits.md
reports/spike-502/mapping.json
```
