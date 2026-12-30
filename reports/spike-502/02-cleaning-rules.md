# SPIKE-502 / 02 — 髒資料、多態關聯與 Custom Fields 清洗規則

## 1. 使用方式與限制

以下 SQL 是給**舊 MySQL 8／MariaDB 相容語法**的唯讀檢測範例；`:website_id`、`:cutoff_ts`、`:tolerance` 是執行工具要綁定的參數，不是 MySQL 原生變數宣告。**本機沒有 live DB，這些 SQL 未實際執行**；上客戶前先用 `SHOW CREATE TABLE` 校準欄型，並在唯讀 replica 跑。字串數字一律先 trim／檢查格式再 CAST，避免 MySQL 隱式把非數字當 0。

每個問題都要輸出 `website_id, table_name, primary_key, rule_code, old_value, resolution, reviewer, evidence_file`；禁止只報總數不留逐行清單。新側硬規則：

- products：`sku/barcode/name/price/currency/unit` 必填，SKU／barcode 唯一，price 非負、currency 三字母（`crates/lt-api/src/routes/import_export.rs:75-79`、`crates/lt-catalog/src/validation.rs:225-249`）。
- clients：`code/name` 必填，code 唯一，email 基本格式（`crates/lt-catalog/migrations/0001_catalog_init.sql:26-38`、`crates/lt-catalog/src/validation.rs:258-269`）。
- opening：`quantity>0`、`unit_cost>=0`、product/warehouse 必須 active，且該 pair 沒有任何既有流水（`crates/lt-api/src/routes/import_export.rs:568-655`）。
- journal：每筆 2–1000 行、金額正數四位、借貸平；1101/2001 需要 party（`crates/lt-accounting/src/models.rs:164-190`、`crates/lt-accounting/migrations/0002_data_driven_party_rules.sql:107-121`）。

## 2. 通用檢測與清洗決策

### R01 — 缺必填／佔位字串

```sql
SELECT id, website_id, code, pos_code, name, price, unit_id, 'ITEM_REQUIRED' rule_code
FROM item
WHERE website_id=:website_id AND enable=1 AND (
  code IS NULL OR TRIM(code)='' OR pos_code IS NULL OR TRIM(pos_code)='' OR
  name IS NULL OR TRIM(name)='' OR price IS NULL OR TRIM(price)='' OR
  unit_id IS NULL OR TRIM(unit_id) IN ('','0') OR
  LOWER(TRIM(code)) IN ('null','n/a','na','-') OR LOWER(TRIM(name))='null');

SELECT id, website_id, code, name, fullname, lastname, email, 'CLIENT_REQUIRED' rule_code
FROM client
WHERE website_id=:website_id AND enable=1 AND (
  code IS NULL OR TRIM(code)='' OR LOWER(TRIM(code)) IN ('null','n/a','na','-') OR
  (COALESCE(NULLIF(TRIM(fullname),''), NULLIF(TRIM(CONCAT_WS(' ',lastname,name)),''), '')=''));
```

**規則：** 不可自動編碼掩蓋來源缺失。SKU 可由負責人批准的穩定規則補（例如 `LEGACY-<website>-<item_id>`），barcode 必須補實際可掃碼值或明確給唯一內部碼；二者不可互相無條件複製。unit 由 `unit_id → unit.name`；name 以 `fullname` 優先再組 lastname/name。無法補證的列進 quarantine，不進新庫。落點：`products.sku/barcode/name/unit`、`clients.code/name`。

### R02 — 重複 SKU／Barcode／客戶 code／科目 code

```sql
SELECT website_id, TRIM(code) value, COUNT(*) n, GROUP_CONCAT(id) ids
FROM item WHERE website_id=:website_id AND TRIM(code)<>''
GROUP BY website_id, TRIM(code) HAVING n>1;
SELECT website_id, TRIM(pos_code) value, COUNT(*) n, GROUP_CONCAT(id) ids
FROM item WHERE website_id=:website_id AND TRIM(pos_code)<>''
GROUP BY website_id, TRIM(pos_code) HAVING n>1;
SELECT website_id, TRIM(code) value, COUNT(*) n, GROUP_CONCAT(id) ids
FROM client WHERE website_id=:website_id AND TRIM(code)<>''
GROUP BY website_id, TRIM(code) HAVING n>1;
SELECT website_id, TRIM(code) value, COUNT(*) n, GROUP_CONCAT(id) ids
FROM account WHERE website_id=:website_id AND TRIM(code)<>''
GROUP BY website_id, TRIM(code) HAVING n>1;
```

**規則：** 檢查範圍包含停用列，避免日後復活衝突；同時抽查大小寫／空白／全半形。由業務指定 survivor，建立所有舊 ID→survivor 新 UUID 的 crosswalk；**不可只改 item/client 主檔**，還要評估 sale_order_item、stock_entry_item、warehouse_amount、journal.rel_id* 等多態引用。新系統 org 唯一鍵會拒絕剩餘衝突（`0001_catalog_init.sql:19-20,38`、`0001_accounting_init.sql:13`）。

### R03 — 非數字、負數、過多小數、匯率零值

```sql
SELECT id, website_id, price, 'BAD_PRICE' rule_code FROM item
WHERE website_id=:website_id AND enable=1 AND (
  price IS NULL OR TRIM(price) NOT REGEXP '^-?[0-9]+(\\.[0-9]+)?$' OR
  CAST(price AS DECIMAL(30,4))<0 OR price REGEXP '\\.[0-9]{5,}$');

SELECT id, website_id, warehouse_id, item_id, lot_id, amount, cost, rate
FROM warehouse_amount
WHERE website_id=:website_id AND enable=1 AND (
  amount IS NULL OR cost IS NULL OR rate IS NULL OR
  amount NOT REGEXP '^-?[0-9]+(\\.[0-9]+)?$' OR
  cost NOT REGEXP '^-?[0-9]+(\\.[0-9]+)?$' OR
  rate NOT REGEXP '^-?[0-9]+(\\.[0-9]+)?$' OR
  CAST(amount AS DECIMAL(30,4))<0 OR CAST(cost AS DECIMAL(30,4))<0 OR
  CAST(rate AS DECIMAL(30,4))<=0 OR
  amount REGEXP '\\.[0-9]{5,}$' OR cost REGEXP '\\.[0-9]{5,}$');

SELECT id, website_id, amount, log_rate, rate FROM account_log
WHERE website_id=:website_id AND enable=1 AND (
  amount IS NULL OR log_rate IS NULL OR rate IS NULL OR
  amount NOT REGEXP '^-?[0-9]+(\\.[0-9]+)?$' OR CAST(amount AS DECIMAL(30,4))<0 OR
  CAST(log_rate AS DECIMAL(30,10))<=0 OR CAST(rate AS DECIMAL(30,10))<=0 OR
  amount REGEXP '\\.[0-9]{5,}$');
```

**規則：** 不用浮點修補，不静默四捨五入到 4 位；由原單據確認後以十進位字串輸出。負售價／成本／金額進 quarantine。負庫存見 R04。落點：`products.price`、opening `quantity/unit_cost`、`journal_lines.amount`（後者永遠正數，方向由 side）。

### R04 — 零／負庫存與成本聚合異常

```sql
SELECT warehouse_id, item_id, COUNT(*) rows_n,
       SUM(CAST(amount AS DECIMAL(30,4))) qty,
       SUM(CAST(amount AS DECIMAL(30,4))*CAST(cost AS DECIMAL(30,4))*CAST(rate AS DECIMAL(30,10))) value
FROM warehouse_amount
WHERE website_id=:website_id AND enable=1
GROUP BY warehouse_id,item_id
HAVING qty<=0 OR value<0 OR COUNT(*)>1;

SELECT warehouse_id,item_id,lot_id,amount,cost,rate,average_cost,total_cost
FROM warehouse_amount
WHERE website_id=:website_id AND enable=1
ORDER BY warehouse_id,item_id,lot_id;
```

**規則：** opening 每對 warehouse+item 只可一行且 quantity>0。零數量不匯入；負數結餘先在舊系統做實盤／差異批准，**不可用負 opening 硬搬**，也不可開啟 `allow_negative_stock` 規避（opening API 仍會拒絕）。多 lot 聚合，正數 qty 的建議成本為 `SUM(amount*cost*rate)/SUM(amount)`，與舊查詢估值公式一致（`application/controllers/goldtouch/Stock.php:82-84`）；含負 lot 時不可直接套公式，逐案重算。lot_id／原成本層留封存包。

### R05 — 非法日期、Unix 秒／字串日期、時區

```sql
SELECT id, website_id, created_at, conclude_at FROM sale_order
WHERE website_id=:website_id AND (
  (created_at IS NOT NULL AND created_at<>'' AND created_at NOT REGEXP '^[0-9]+$') OR
  (created_at REGEXP '^[0-9]+$' AND FROM_UNIXTIME(created_at) IS NULL) OR
  (conclude_at IS NOT NULL AND conclude_at<>'' AND conclude_at NOT REGEXP '^[0-9]+$'));

SELECT id, website_id, birth_date FROM client
WHERE website_id=:website_id AND birth_date IS NOT NULL AND birth_date<>'' AND (
  birth_date NOT REGEXP '^[0-9]+$' OR FROM_UNIXTIME(birth_date) IS NULL OR
  FROM_UNIXTIME(birth_date) > CURRENT_DATE);

SELECT id, website_id, created_at FROM journal_entry
WHERE website_id=:website_id AND (created_at IS NULL OR created_at=0 OR
  created_at NOT REGEXP '^[0-9]+$' OR FROM_UNIXTIME(created_at) IS NULL);
```

舊 base model 會用 `strtotime('now')` 寫 `created_at/updated_at`（`application/core/MY_Model.php:555-567`），部分流程又把帶 `-`／`/` 的字串轉 Unix（例 `Sale_order_mdl.php:443`）。**規則：** 先保留原字串；統一按客戶簽認時區轉 `YYYY-MM-DD`／RFC3339，空值不代 epoch=1970-01-01。`birth_date → client CF date`，`journal_entry.created_at → entry_date`。opening stock API 不接受 backdate，故截止日另存快照，不可假稱 ledger occurred_at 是舊時間。

### R06 — 編碼、BOM、emoji、replacement character

```sql
SELECT TABLE_NAME,COLUMN_NAME,CHARACTER_SET_NAME,COLLATION_NAME
FROM information_schema.COLUMNS
WHERE TABLE_SCHEMA=DATABASE() AND TABLE_NAME IN
  ('item','client','product','sale_order','warehouse_amount','account','journal','general_ledger')
ORDER BY TABLE_NAME,ORDINAL_POSITION;

SELECT id,website_id,HEX(name) hex_name FROM item
WHERE website_id=:website_id AND (HEX(name) LIKE '%EFBFBD%' OR name LIKE '%Ã%' OR name LIKE '%é%');
SELECT id,website_id,HEX(name) hex_name FROM client
WHERE website_id=:website_id AND HEX(name) LIKE '%EFBFBD%';
```

舊 connection 是 `utf8/utf8_general_ci`（`application/config/database.php:65,71-72`），常是 utf8mb3，不等同 UTF-8 資料一定壞。**規則：** 不對全欄盲目 `CONVERT(... USING ...)`；先保存 HEX，對樣本判定原編碼，單次轉碼並逐行 diff。匯出／轉換工具遇非法 byte 必須 fail-loud。新 parser 只收合法 UTF-8，接受有／無 BOM（`crates/lt-catalog/src/csv_io.rs:47-58`）；官方匯出為 UTF-8 without BOM（同檔 `render_csv`：`crates/lt-catalog/src/csv_io.rs:207-226`）。emoji 要檢查舊列實際 charset，不能靠 connection 設定推斷。

### R07 — 一般孤兒外鍵／0 與負數 sentinel

```sql
SELECT wa.id,wa.website_id,wa.item_id,wa.warehouse_id,wa.lot_id
FROM warehouse_amount wa
LEFT JOIN item i ON i.id=wa.item_id AND i.website_id=wa.website_id
LEFT JOIN warehouse w ON w.id=wa.warehouse_id AND w.website_id=wa.website_id
LEFT JOIN lot l ON l.id=wa.lot_id AND l.website_id=wa.website_id
WHERE wa.website_id=:website_id AND wa.enable=1 AND
  (i.id IS NULL OR w.id IS NULL OR (wa.lot_id>0 AND l.id IS NULL));

SELECT i.id,i.website_id,i.unit_id FROM item i
LEFT JOIN unit u ON u.id=i.unit_id AND u.website_id=i.website_id
WHERE i.website_id=:website_id AND i.enable=1 AND u.id IS NULL;

SELECT so.id,so.website_id,so.client_id,so.warehouse_id FROM sale_order so
LEFT JOIN client c ON c.id=so.client_id AND c.website_id=so.website_id
LEFT JOIN warehouse w ON w.id=so.warehouse_id AND w.website_id=so.website_id
WHERE so.website_id=:website_id AND so.enable=1 AND
  (so.client_id>0 AND c.id IS NULL OR so.warehouse_id>0 AND w.id IS NULL);

SELECT al.id,al.website_id,al.general_ledger_id,al.account_id FROM account_log al
LEFT JOIN general_ledger gl ON gl.id=al.general_ledger_id AND gl.website_id=al.website_id
LEFT JOIN account a ON a.id=al.account_id AND a.website_id=al.website_id
WHERE al.website_id=:website_id AND al.enable=1 AND (gl.id IS NULL OR a.id IS NULL);

SELECT ca.id,ca.website_id,ca.client_id,ca.allergy_id FROM client_allergy ca
LEFT JOIN client c ON c.id=ca.client_id AND c.website_id=ca.website_id
LEFT JOIN allergy a ON a.id=ca.allergy_id
WHERE ca.website_id=:website_id AND ca.enable=1 AND (c.id IS NULL OR a.id IS NULL);
```

**規則：** `0`／負數 ID 可能是「無」或特殊業務列，不可直接當 FK。Item model 會建立 `id=-100` 的運費非存貨項（`application/models/Item_mdl.php:80-94`），所以負 ID 必須查語義。孤兒不硬連新 UUID；列 exception，選擇補主檔、重指向已批准 survivor 或只封存。無法解析的 client 不可進 AR party。

### R08 — 多態關聯與未知 `entry_type`

```sql
SELECT entry_type,COUNT(*) n,COUNT(DISTINCT entry_id) ids
FROM stock_entry WHERE website_id=:website_id GROUP BY entry_type ORDER BY n DESC;

SELECT s.id,s.entry_type,s.entry_id FROM stock_entry s
LEFT JOIN sale_order so ON s.entry_type='sale_order' AND so.id=s.entry_id
LEFT JOIN purchase_order po ON s.entry_type='purchase_order' AND po.id=s.entry_id
LEFT JOIN void_sale vs ON s.entry_type='void_sale' AND vs.id=s.entry_id
LEFT JOIN void_purchase vp ON s.entry_type='void_purchase' AND vp.id=s.entry_id
LEFT JOIN transfer t ON s.entry_type='transfer' AND t.id=s.entry_id
LEFT JOIN separate_order sep ON s.entry_type='separate' AND sep.id=s.entry_id
LEFT JOIN production_order pr ON s.entry_type='production_order' AND pr.id=s.entry_id
WHERE s.website_id=:website_id AND s.enable=1 AND (
  (s.entry_type='sale_order' AND so.id IS NULL) OR
  (s.entry_type='purchase_order' AND po.id IS NULL) OR
  (s.entry_type='void_sale' AND vs.id IS NULL) OR
  (s.entry_type='void_purchase' AND vp.id IS NULL) OR
  (s.entry_type='transfer' AND t.id IS NULL) OR
  (s.entry_type='separate' AND sep.id IS NULL) OR
  (s.entry_type='production_order' AND pr.id IS NULL) OR
  s.entry_type NOT IN ('sale_order','purchase_order','void_sale','void_purchase',
                       'transfer','separate','production_order'));
```

舊 code 證實這七類及 direction 組合（`application/models/Stock_entry_mdl.php:391-412`），另有 delete_* 反轉，故 unknown 不可預設跳過。**規則：** `entry_type+entry_id` 必須成對解析並帶 website scope；新 reference UUID 由 crosswalk 產生。標準 snapshot 遷移不重放這些流水，原多態鏈封存；`account/journal.rel_type*` 同樣逐類白名單解析，只把 client/supplier 轉成新 party。

### R09 — 軟刪除狀態缺失、混合有效結餘

```sql
SELECT 'item' table_name,id,website_id,enable FROM item
WHERE website_id=:website_id AND (enable IS NULL OR enable NOT IN ('1','0','-1'))
UNION ALL SELECT 'client',id,website_id,enable FROM client
WHERE website_id=:website_id AND (enable IS NULL OR enable NOT IN ('1','0','-1'))
UNION ALL SELECT 'warehouse_amount',id,website_id,enable FROM warehouse_amount
WHERE website_id=:website_id AND (enable IS NULL OR enable NOT IN ('1','0','-1'));

SELECT warehouse_id,item_id,lot_id,cost,currency,rate,COUNT(*) n,
       SUM(enable=1) active_n,SUM(enable=-1) reversed_n,SUM(enable=0) disabled_n
FROM warehouse_amount WHERE website_id=:website_id
GROUP BY warehouse_id,item_id,lot_id,cost,currency,rate
HAVING active_n>0 AND (reversed_n>0 OR disabled_n>0);
```

**規則：** code 證明 `-1` 用於反轉（`Warehouse_amount_mdl.php:93-117`），但 `0/-1` 在不同模組語義不可想當然。先按 model 流程建立狀態字典並由業務簽認；活躍主檔匯入，停用主檔封存或另走 CRUD；反轉庫存不進截止餘額。不可把 `status=publish/disable`、`is_pay` 當 enable。

### R10 — 舊會計不平、斷鏈、重複分錄

```sql
SELECT j.journal_entry_id,j.entry_type,j.entry_id,
  SUM(CASE WHEN j.direction='debit' THEN CAST(j.amount AS DECIMAL(30,4))*CAST(j.rate AS DECIMAL(30,10)) ELSE 0 END) debit,
  SUM(CASE WHEN j.direction='credit' THEN CAST(j.amount AS DECIMAL(30,4))*CAST(j.rate AS DECIMAL(30,10)) ELSE 0 END) credit,
  COUNT(*) lines_n
FROM journal j
WHERE j.website_id=:website_id AND j.enable=1
GROUP BY j.journal_entry_id,j.entry_type,j.entry_id
HAVING lines_n<2 OR ABS(debit-credit)>:tolerance;

WITH x AS (
  SELECT al.*,LAG(al.current_amount) OVER (
    PARTITION BY al.website_id,al.account_id,al.currency ORDER BY al.created_at,al.id) prev_current
  FROM account_log al WHERE al.website_id=:website_id AND al.enable=1
)
SELECT id,account_id,general_ledger_id,previous_amount,current_amount,prev_current
FROM x WHERE prev_current IS NOT NULL AND
  ABS(CAST(previous_amount AS DECIMAL(30,4))-CAST(prev_current AS DECIMAL(30,4)))>:tolerance;
```

**規則：** journal 明確 debit/credit 優先；account_log 的 in/out 先按科目 normal balance 換邊。不平、單行、斷鏈不可「差額自動配平」；會計師出具調整清單後，將批准後的截止試算表以 `source_type=opening` 過帳。`previous/current_amount` 只用於對帳，不直接搬入新 balance。新 posted journal 不可 UPDATE/DELETE，錯誤只能 reverse（`crates/lt-accounting/migrations/0001_accounting_init.sql:121-139`）。

## 3. 行業客製欄位 → Custom Fields Schema

### 3.1 必守規則

`docs/ac/M00-US-003.md:8-16` 要求：entity 只可 product/client，五種型別 string/number/boolean/date/enum，完整中文 label，enum_options、required/default_value/filterable/showInPos，非法值 HTTP 422。實作另要求 key 由小寫字母開頭，只含小寫字母／數字／底線；非 enum 的 enum_options 必須空陣列；date 是 `YYYY-MM-DD`；boolean 只收 JSON true/false（`crates/lt-catalog/src/validation.rs:25-105,170-190`）。先 `POST /api/v1/catalog/custom-fields` 註冊（`openapi/openapi.json:1708`），再用 CSV `custom_fields.<key>` 或 JSON `custom_fields:{key:value}`（`import_export.rs:339-391`）。

**遷移策略：** 首輪全部 `required:false`、未知值不設 default，避免把缺資料偽裝成事實；清洗完成後才收緊必填。`filterable:true` 只用於確實要檢索的欄；`showInPos` 預設 false，敏感醫療資料要另行私隱審批。

### 3.2 goldtouch 實證抽樣

抽樣 `application/views/custom/goldtouch/`（此 checkout 141 個檔，未逐一閱讀）：

- `weight` 以 parseFloat／三位小數顯示，label=重量（`js/tpls/modal_add_item_tpl.php:126-129`）。
- `class_number` label=圈數（同檔 `131-133`）。
- `po_man_price` 的 view placeholder 實際只寫「人工價格」；`man_price` 寫「銷售人工價格」（同檔 `142-154`）。下方將 `po_man_price` 命名為 `purchase_labour_price`／「入貨人工價格」是**由 `po_` 前綴推斷，不是 view 直接證明，必須待客戶簽認後才可註冊**。
- `memo4=貨商貨號`、`memo5=貨型編號`（同檔 `227-233`）。
- 舊文檔宣稱 `Diamond_cert_mdl`（`MIGRATION_TECHNICAL_DOCUMENTATION.md:1364`），但該 model **不存在**；不可憑此自動生成 GIA 欄。

建議 Schema payload（逐個 POST，均為提議，需客戶簽認）：

```json
[
  {"entity":"product","key":"weight","label":"重量","field_type":"number","enum_options":[],"required":false,"default_value":null,"filterable":true,"showInPos":true,"sort_order":10},
  {"entity":"product","key":"ring_size","label":"圈數","field_type":"string","enum_options":[],"required":false,"default_value":null,"filterable":true,"showInPos":true,"sort_order":20},
  {"entity":"product","key":"purchase_labour_price","label":"入貨人工價格","field_type":"number","enum_options":[],"required":false,"default_value":null,"filterable":false,"showInPos":false,"sort_order":30},
  {"entity":"product","key":"sale_labour_price","label":"銷售人工價格","field_type":"number","enum_options":[],"required":false,"default_value":null,"filterable":false,"showInPos":true,"sort_order":40},
  {"entity":"product","key":"supplier_item_code","label":"貨商貨號","field_type":"string","enum_options":[],"required":false,"default_value":null,"filterable":true,"showInPos":false,"sort_order":50},
  {"entity":"product","key":"model_number","label":"貨型編號","field_type":"string","enum_options":[],"required":false,"default_value":null,"filterable":true,"showInPos":false,"sort_order":60}
]
```

映射：`weight→weight`、`class_number→ring_size`、`po_man_price→purchase_labour_price`（label 待簽認）、`man_price→sale_labour_price`、`memo4→supplier_item_code`、`memo5→model_number`。這些 CF 只是資料屬性，新核心不會按重量／金價／人工價自動計價；`sale_order.gold_price*` 與 gold_price 交易引擎不能降格成 product CF。

CSV 示例（標準欄＋已註冊 CF）：

```csv
sku,barcode,name,price,currency,unit,custom_fields.weight,custom_fields.ring_size,custom_fields.sale_labour_price,custom_fields.supplier_item_code,custom_fields.model_number
GT-001,489000000001,示範戒指,12000.0000,HKD,件,3.250,12,800.0000,SUP-7788,M-88
```

### 3.3 clinic 實證抽樣

抽樣 `application/views/custom/clinic/`（43 個檔，未逐一閱讀）：

- `gender=M/F`，model 另有 unknown 預設（view `js/tpls/modal_add_client_tpl.php:56-68`；`Client_mdl.php:19`）。
- 年齡由 Unix `birth_date` 動態計算，應保存出生日期而非年齡快照（view `70-71`）。
- `is_chinese_treatment`：1=有、-1=沒有（view `102-113`）；model 預設 0，故 0 應視未知，不可轉 false。
- `allergy_list` 是多個 allergy 名稱（view `154-156`）；實際由 client_allergy link＋allergy.name 組成（`application/controllers/api/Client.php:62-83`）。

建議 Schema：

```json
[
  {"entity":"client","key":"gender","label":"性別","field_type":"enum","enum_options":["M","F","unknown"],"required":false,"default_value":"unknown","filterable":true,"showInPos":false,"sort_order":10},
  {"entity":"client","key":"birth_date","label":"出生日期","field_type":"date","enum_options":[],"required":false,"default_value":null,"filterable":false,"showInPos":false,"sort_order":20},
  {"entity":"client","key":"had_chinese_treatment","label":"曾接受中醫治療","field_type":"boolean","enum_options":[],"required":false,"default_value":null,"filterable":true,"showInPos":false,"sort_order":30},
  {"entity":"client","key":"allergy_notes","label":"過敏史","field_type":"string","enum_options":[],"required":false,"default_value":null,"filterable":false,"showInPos":false,"sort_order":40}
]
```

轉換：

1. gender 空值→unknown；非 M/F/unknown 進 quarantine。
2. Unix birth_date 按客戶時區→`YYYY-MM-DD`；不存計算後的 age。
3. `1→true`、`-1→false`、`0/NULL→不輸出 key`，避免把未知當「沒有」。
4. allergy 先 join link 與 master，按穩定順序去重，以 `、` 連接成字串；link ID 留 crosswalk。**新 CF 沒有多值 array／多對多關聯**，不可把 JSON array 塞入 string 欄。

`sale_order_symptom/diagnosis/complain` 是**每次診症／訂單**關聯（各 model 均有 sale_order_id＋client_id，例如 `Sale_order_diagnosis_mdl.php:12-20`），新 CF entity 沒有 sale_order；不可把它們平移到 client 當永久病史。`Schedule_mdl.php:12-29` 的預約亦無新核心落點，均封存／另案插件。

## 4. 清洗完成閘門

- R01–R10 的 open exceptions=0，或由客戶逐條簽認「不遷移／只封存」；不可只寫口頭豁免。
- 產生三個官方 dataset 的 Dry-Run 全部 `errors=[]`；注意 Dry-Run HTTP 200 也可帶逐行 errors，必須檢查 body。
- products/clients 匯出再解析欄位、總數、SKU/code、CF 值一致；opening 每倉每商品數量與估值同批准快照一致。
- 舊試算表、AR/AP subtotal、新 trial balance 的差異為 0 或有簽認調整；全部 opening journal 借貸相等。
- 敏感欄（醫療、身份證、支付 object）有獨立保留期限／存取決策，不進一般 CSV、log 或 Custom Fields。
