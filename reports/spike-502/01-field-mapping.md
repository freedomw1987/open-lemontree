# SPIKE-502 / 01 — 舊 MySQL → Open LemonTree 欄位映射

## 1. 範圍、證據與最重要結論

- 舊根目錄以下簡稱 `$OLD=/Users/apple/www/lemontree`；本報告只讀 code，**沒有 live MySQL／實際 DDL／資料列**。所謂「欄位」是 model constructor 的邏輯宣告，不等同已核實的生產 MySQL 型別、長度、索引或 nullable。
- 已盤點指定 8 表，共 **307 個唯一欄位**；再加入實際存貨商品 `item`、兩個明細表及真正含 debit/credit 的 `journal_entry`／`journal`，合計 **13 表、479 個唯一欄位**。欄位數由 constructor 掃描所得；`product.route` 宣告兩次，只計一次（`application/models/Product_mdl.php:20,23`）。
- **存貨商品其實是 `item`，不是 `product`。** `item.code/pos_code` 在存貨查詢使用（`application/models/Item_mdl.php:11,18,22`；`application/models/Stock_mdl.php:153-173`），而 `warehouse_amount.item_id` join `item.id`（`application/controllers/goldtouch/Stock.php:82-84`）。`product` 是 CMS／展示產品，含 URL、長文及 20 張圖（`application/models/Product_mdl.php:11,17-53`）。因此標準主檔遷移應以 `item → products` 為主，不应把兩者無條件合併。
- **現行新系統沒有銷售單／採購單／供應商表或 POS endpoint。** 全部現有 migrations 只含 M01–M05 所述表格；`openapi/openapi.json` 沒有 POS 路徑。`docs/system-design.md:97-98` 的 M06／M09 是設計邊界，不可當成已落地功能。因此 `sale_order` 只能封存或彙總成期初會計，不能匯入歷史訂單。
- **會計有兩套舊結構。** 指定的 `general_ledger + account_log` 以 `in/out` 及可變 `account.amount` 記錄（`application/models/General_ledger_mdl.php:40-113`）；另一套 `journal_entry + journal` 明確有 `debit/credit`（`application/models/Journal_mdl.php:10,28-35`），並被庫存及採購流程呼叫（例：`application/models/Stock_entry_mdl.php:817-839`、`application/models/Purchase_receipt_mdl.php:80-96`）。期初對帳必須判斷客戶實際使用哪套，不可只看 `account_log`。
- 映射類型：`1:1`＝語義直接對應；`轉換`＝需查表／計算／格式轉換；`拆表`＝舊一行或一組關係要拆成新多行；`CF`＝先註冊 product/client Custom Field；`封存`＝現行新核心刻意不收／無標準落點；`缺口`＝業務上需要但新系統未有；`推算`＝只可用於截止日彙總，不是歷史逐筆遷移。`CF` 不是把任意 JSON 直接塞入，必須遵守 `crates/lt-catalog/migrations/0001_catalog_init.sql:41-58` 與 `crates/lt-catalog/src/validation.rs:25-105`。

### 新舊 ID 總規則

舊整數 ID 不可當新 UUID。每個 website 先決定是否一個獨立 organization；建立 `old_website_id + old_table + old_id → new_uuid` crosswalk。新 `products/clients/accounts/journal_entries` 都是 UUID（`crates/lt-catalog/migrations/0001_catalog_init.sql:5,24`、`crates/lt-accounting/migrations/0001_accounting_init.sql:4,19`），`website_id` 對應 `organization_id` 是**轉換**而非 1:1。標準 CSV 不接受舊 ID、舊時間或 `is_active`，所以 crosswalk 與原值另存遷移證據包。

## 2. `product`（58 欄）— CMS 展示產品，不是存貨主檔

**表名證據：** `application/models/Product_mdl.php:11`；controller 亦明確 join `product_rel_item.product_id → product.id`（`application/controllers/test/BabyInTheHouse.php:146-154`），顯示它與 `item` 是不同實體。

| 舊欄位（全部，相關欄分組） | 舊證據 | 新表／欄位 | 類型 | 規則／缺口 |
|---|---|---|---|---|
| `id`, `website_id`, `languages_id` | `Product_mdl.php:13-15` | 無直接匯入欄；organization／外部 crosswalk | 轉換／封存 | 舊 ID 不搬；多語言無新表。 |
| `name`, `price`, `currency`, `unit` | `Product_mdl.php:16,63-65` | 原則不搬；經客戶逐案批准時 `products.name/price/currency/unit`（`0001_catalog_init.sql:9-12`） | 轉換（可選） | 只在該 CMS row 經 `product_rel_item` 確認對應存貨時作補充；不可產生重複 SKU。 |
| `code` | `Product_mdl.php:55` | **不對應 `products.sku`** | 封存 | code 原註明「DO NOT USE」，不能當可靠 SKU。 |
| `url`, `content`, `info`, `route`, `departure`, `location`, `route_memo`, `route_detail`, `price_info`, `remove_policy`, `car_info` | `Product_mdl.php:17-26,29-30` | 無；新核心 CMS 是 non-goal（`docs/backlog.md:22-26`） | 封存 | 原樣保存在遷移封存包，不放入商品 CF 冒充 CMS。 |
| `memo`, `memo2`, `keyword`, `keyword2`, `start_at` | `Product_mdl.php:27-28,31-33` | 無標準落點 | 封存 | `memo2` 在個別客戶可能作 code，須按 website 实证（`Product_mdl.php:75-78`）。 |
| `image1_url` … `image20_url` | `Product_mdl.php:34-53` | 無媒體表／媒體匯入 | 封存／缺口 | URL 可封存，圖片 binary 搬遷不在標準服務。 |
| `is_member_price`, `is_feature`, `is_day`, `feature_image`, `rank`, `is_rel_item` | `Product_mdl.php:56,60-62,69-70` | 無 | 封存 |  CMS／網店展示邏輯。 |
| `lat`, `lng` | `Product_mdl.php:58-59` | 無 | 封存 | 地理位置非存貨商品核心。 |
| `status`, `enable`, `user_id`, `publish_at`, `created_at`, `updated_at` | `Product_mdl.php:66-68,71-73` | 無標準匯入欄 | 轉換／封存 | 只匯入 active 的可選情況；新匯入預設 active，舊時間不保留。 |

**文檔出入：** `MIGRATION_TECHNICAL_DOCUMENTATION.md:445,578-580` 聲稱有 `meta_title/meta_description/meta_keywords`，model 沒有；`Product_mdl.php:20,23` 反而重複宣告 `route`。以 code 為準。

## 3. `item`（58 欄，補充必要真實存貨表）→ `products`

**表名及第二來源：** `application/models/Item_mdl.php:11`；`application/models/Stock_mdl.php:153-173`、`application/controllers/goldtouch/Stock.php:65-84`。goldtouch 表單明確把 `code` 標為貨品序號、`pos_code` 標為 Barcode（`application/views/custom/goldtouch/js/tpls/modal_add_item_tpl.php:69-75`）。

| 舊欄位 | 新表／欄位 | 類型 | 規則 |
|---|---|---|---|
| `id`, `website_id` | `products.id`, `organization_id` | 轉換 | 新 UUID／organization crosswalk；CSV 不直接提供（新 schema：`0001_catalog_init.sql:5-6`）。 |
| `code` | `products.sku` | 1:1（需清洗） | trim、必填、同 organization 唯一；新證據 `0001_catalog_init.sql:7,19`；匯入欄 `crates/lt-api/src/routes/import_export.rs:73-79,394-445`。 |
| `pos_code` | `products.barcode` | 1:1（需清洗） | 新系統 barcode **必填且唯一**，舊空值／重複必須先補或隔離（`0001_catalog_init.sql:8,20`；`crates/lt-catalog/src/validation.rs:225-249`）。 |
| `name` | `products.name` | 1:1 | trim 必填；`0001_catalog_init.sql:9`。 |
| `price` | `products.price` | 轉換 | 字串→非負十進位、最多 4 位；`import_export.rs:304-337`、`0001_catalog_init.sql:10`。 |
| （item 無 currency） | `products.currency` | 轉換 | 由 organization base currency／客戶確認表填入，**不可因 goldtouch UI 印 HKD 就假定全部 HKD**；新只接受三個英文字母（`validation.rs:245-246`）。 |
| `unit_id` | `products.unit` | 轉換 | join `unit.id → unit.name`，舊 Unit 證據 `application/models/Unit_mdl.php:12-15`；不可把整數 ID 當單位文字。 |
| `name2`, `name3`, `weight`, `class_number`, `floor` | `products.custom_fields.*` | CF | 行業語義按 website 註冊；重量轉 number，其餘通常 string。舊證據 `Item_mdl.php:20-24,30`。 |
| `supplier_id`, `item_category_id`, `item_type_id`, `color_id`, `brand_id`, `symptom_id` | `custom_fields.*`（名稱快照）或封存關聯 | CF／缺口 | 新無 supplier/category/brand 主檔；先 join 舊名稱成 enum/string CF，不保留假 FK。`Item_mdl.php:15-17,34-36`。 |
| `po_man_price`, `man_price`, `change_name_price`, `contract_price`, `wholesale_price`, `wholesale_price2` | `custom_fields.*` | CF | number；只是屬性快照，新核心不會用它們自動計價。`Item_mdl.php:26-32`。 |
| `memo` … `memo10` | `custom_fields.*` | CF | 每個 key 的業務 label 必須由該客製 view 證明，不可十個都叫「備註」；goldtouch 的 `memo4=貨商貨號`、`memo5=貨型編號` 有實證（`modal_add_item_tpl.php:227-233`）。 |
| `is_pos`, `is_production`, `is_stock`, `is_temp`, `is_subscription_plan`, `is_lot`, `is_expire`, `is_ac`, `is_gift`, `is_feature`, `is_product` | `custom_fields.*`（部分）／封存 | CF／缺口 | boolean 只接受 true/false；**lot／expiry／production 沒有新核心引擎**，CF 不能令行為自動生效。`Item_mdl.php:47-57`。 |
| `alert_amount` | `custom_fields.alert_amount` | CF／缺口 | number 快照；新無低存量警示規則。`Item_mdl.php:58`。 |
| `photo_url1` … `photo_url6` | `custom_fields.photo_url1..6` 或封存 | CF／缺口 | 只保存 URL；不搬媒體，且每欄 64KiB 上限。`Item_mdl.php:59-64`；`csv_io.rs:9,60-72`。 |
| `enable` | `products.is_active/deactivated_at` | 轉換 | 標準 CSV 不收此欄，預設 active；停用資料先封存，或匯入後另走授權 CRUD。`0001_catalog_init.sql:14-15`。 |
| `expired_at`, `created_at`, `updated_at` | `created_at/updated_at`（新系統生成）；`expired_at` 可 CF date | 轉換／缺口 | 舊 Unix timestamp 轉 ISO；商品有效期沒有庫存批次行為。`Item_mdl.php:68-70`。 |
| `stripe_plan_object`, `paypal_plan_object` | 無 | 封存 | 支付方案 JSON 不屬商品核心，含敏感整合資料，不進 CF。`Item_mdl.php:66-67`。 |

## 4. `client`（78 欄）→ `clients`

**表名及第二來源：** `application/models/Client_mdl.php:11`；`application/controllers/api/Sale_order.php:352-410` 的 `client.id=sale_order.client_id`；clinic 表單亦直接使用 `gender/birth_date/is_chinese_treatment`（`application/views/custom/clinic/js/tpls/modal_add_client_tpl.php:56-75,102-113`）。

| 舊欄位 | 新表／欄位 | 類型 | 規則 |
|---|---|---|---|
| `id`, `website_id` | `clients.id`, `organization_id` | 轉換 | UUID／org crosswalk；`0001_catalog_init.sql:24-25`。 |
| `code` | `clients.code` | 1:1（需清洗） | trim 必填、org 唯一；`Client_mdl.php:21` → `0001_catalog_init.sql:26,38`；匯入查重 `import_export.rs:532-539`。 |
| `name`, `lastname`, `fullname` | `clients.name` | 轉換 | 優先有效 `fullname`，否則組合 lastname/name；不可產生 `'null'` 字串。`Client_mdl.php:22-24`。 |
| `phone`, `email` | `clients.phone/email` | 1:1（需清洗） | trim；email 需基本 `@`＋`.` 驗證（`validation.rs:258-269`）；多電話以原字串保存。 |
| `contact_man` | `clients.contact_name` | 轉換 | 第一聯絡人；`contact_phone/contact_email` 無專用新欄，可 CF 或封存。 |
| `address` | `clients.address` | 1:1 | 長文字原樣（UTF-8）；`0001_catalog_init.sql:31`。 |
| `zone`, `street`, `building`, `floor`, `room`, `country`, `city`, `state`, `postal` | 可組合 `address`，原部件 `custom_fields.*`／封存 | 轉換／CF | 組合地址不可覆蓋已有完整 `address`；部件要查詢時才註冊 CF。 |
| `gender`, `birth_date`, `client_level_id`, `client_group_id`, `type`, `career`, `lang`, `come_from`, `school`, `child`, `homemate` | `clients.custom_fields.*` | CF | gender enum `[M,F,unknown]`；Unix birth_date→`YYYY-MM-DD`；ID 關聯先換名稱。`Client_mdl.php:14-20,39-40,68,70,82-83`。 |
| `warehouse_id`, `user_id`, `card_id` | `custom_fields.*`（名稱／舊 ID crosswalk）或封存 | CF／缺口 | 新 client 無預設倉／跟進人／會員卡外鍵。 |
| `fax`, `email2`, `country_number`, `contact_man2..4`, `contact_phone2..4`, `contact_email2..4` | `custom_fields.*` | CF | 多值聯絡資料保持字串；不可塞入 `clients.email` 破壞驗證。 |
| `memo`, `memo2`, `memo3`, `keyword`, `id_number`, `integral`, `credit_point`, `discount`, `show_price`, `is_contact`, `is_credit_point`, `is_chinese_treatment` | `custom_fields.*`（按行業選用） | CF／缺口 | 積分／折扣沒有核心計算引擎；boolean 要明確處理 `1/-1/0` 三態，未知不可硬改 false。 |
| `enable` | `clients.is_active/deactivated_at` | 轉換 | 同 product；標準匯入不能保留停用態。 |
| `status`, `created_at`, `updated_at`, `opened_at`, `close_at`, `login_at` | 時間戳新系統生成；其餘 CF／封存 | 轉換／封存 | waiting/online 是網店狀態，不等同 active。 |
| `username`, `password` | 無 | 刻意不支援 | 不搬舊密碼／登入憑證；新員工與客戶身分模型不同。 |
| `stripe_id`, `stripe_subscription_id`, `stripe_object`, `stripe_subscription_object`, `paypal_id`, `paypal_object`, `asiapay_ref`, `wechat_membercard_code`, `open_id`, `index` | 無標準落點 | 封存／安全例外 | 支付 token、會員整合與原始 gateway payload 另案評估；不得進一般 CF／日誌。 |

**文檔出入：** 舊技術文檔把 `client_allergy` 寫成 `allergy_name + severity`（`MIGRATION_TECHNICAL_DOCUMENTATION.md:624-630`），實際 link model 是 `client_id + allergy_id`，沒有 severity（`application/models/Client_allergy_mdl.php:10-18`）；名稱在 `Allergy_mdl.php:12-16`。

## 5. `warehouse_amount`（16 欄）→ 截止日 `opening_balance`，不可直接搬結餘

**表名及第二來源：** `application/models/Warehouse_amount_mdl.php:11`；`application/controllers/goldtouch/Stock.php:82-87` 以 `warehouse_amount.item_id=item.id` 及 `amount*cost*rate` 計庫存估值。

| 舊欄位 | 新表／欄位 | 類型 | 規則 |
|---|---|---|---|
| `id`, `website_id` | 不搬；org crosswalk | 轉換 | 新結餘主鍵是 `(warehouse_id,product_id)`，沒有舊 row ID（`0001_inventory_init.sql:4-10`）。 |
| `item_id` | `products.id` → `stock_ledger.product_id` | 轉換 | 經 item/code crosswalk；`stock_ledger` FK `0001_inventory_init.sql:17`。 |
| `warehouse_id` | `warehouses.id` → `stock_ledger.warehouse_id` | 轉換 | 舊 warehouse code/name 證據 `Warehouse_mdl.php:30-41`；新倉先建立。 |
| `amount` | 標準 opening CSV `quantity` → `stock_ledger.quantity` | 轉換 | **按 warehouse+item 彙總；只接受正數。** 新入口 `import_export.rs:76-79,568-655`，M04 `opening_balance_in_tx` `crates/lt-inventory/src/repository.rs:357-395`；ledger 定義 `0001_inventory_init.sql:12-28`。 |
| `cost`, `rate` | 加權 `unit_cost` | 轉換 | 正數各 row 先換基準幣；建議 `SUM(amount*cost*rate)/SUM(amount)`，與舊估值公式一致。每倉每商品只有一個期初 FIFO layer。 |
| `average_cost`, `total_cost` | 對帳證據，不直接匯入 | 推算 | 用來交叉檢查上面加權結果；若矛盾先人工查明，不可任選一個。 |
| `currency`, `exchange_rate_id` | 成本換算依據／crosswalk | 轉換 | 新 opening CSV 不收原幣；新 ledger 只留基準成本。 |
| `lot_id`, `memo` | 無對應 | 缺口／封存 | 新 `stock_ledger` 無 lot/memo；多 lot 必須聚合，批次與效期歷史只封存。 |
| `enable` | 篩選有效結餘 | 轉換 | `-1` 反轉歷史不可再當現貨；但最終仍以客戶確認盤點快照為準。 |
| `created_at`, `updated_at` | 對帳用；新 `occurred_at` 由匯入時生成 | 封存 | 標準 opening 不能 backdate。 |

**為何不可搬餘額：** 新 `warehouse_stock_balances` 只由 ledger trigger 投影（`0001_inventory_init.sql:51-65`），hardening 後直接寫入被 SECURITY DEFINER 通道禁止（`0002_inventory_hardening.sql:10-48`）。期初只走 `opening_balance`，並同時建 FIFO layer（`repository.rs:385-395`）。同倉同商品已有**任何**流水就不能再 opening（`repository.rs:381-383`），故只可在乾淨目標實例做一次。

**文檔出入：** 技術文檔寫 `product_id/book_amount`（`MIGRATION_TECHNICAL_DOCUMENTATION.md:388-390,636-646`），實際 model 是 `item_id/lot_id` 且沒有 `book_amount`（`Warehouse_amount_mdl.php:15-25`）；文檔的 unique key 也無 live DDL 可核實。

## 6. `stock_entry`（16 欄）＋ `stock_entry_item`（28 欄）→ 概念映射；歷史流水無標準匯入

**表名／關聯證據：** `Stock_entry_mdl.php:10`、`Stock_entry_item_mdl.php:10`；`application/models/Stock_mdl.php:127-133` join header/item/sale_order 並使用 `status='delivered'`。

| 舊欄位 | 新表／欄位 | 類型 | 規則 |
|---|---|---|---|
| header `id`, `code`, `website_id`; item `id`, `website_id`, `stock_entry_id` | `stock_ledger.id/reference_id/organization_id` | 轉換（概念） | 新 UUID；標準 opening 由 batch UUID 取代，不保留原單號。 |
| `entry_type + entry_id`（header/item） | `stock_ledger.reference_type/reference_id` | 拆表／多態 | 依 type 解到 sale_order/purchase_order/transfer 等，再換 UUID；`Stock_entry_mdl.php:391-412` 列出多種 type。opening 固定 `reference_type=opening_balance`，不能保留原 type。 |
| header `rel_type + rel_id`; item `rel_type + rel_id`, `entry_item_id` | 無通用新欄 | 封存／多態 | 另一組多態關聯；不可把 `rel_id` 當 product_id。 |
| `direction` + item `amount`, `extra` | `stock_ledger.quantity` | 轉換（概念） | in 為正、out 為負，quantity=`amount+extra`；但標準遷移只取截止結餘，**不重放全歷史**。 |
| item `item_id` | `stock_ledger.product_id` | 轉換 | item crosswalk。 |
| header/item `warehouse_id` | `stock_ledger.warehouse_id` | 轉換 | warehouse crosswalk；若不一致列 exception。 |
| item `cost`, `currency`, `rate`, `exchange_rate_id` | `stock_ledger.unit_cost/total_cost` | 轉換（概念） | 新 FIFO 會計算 total；舊原幣雙率需先換基準幣。 |
| `user_id`, `deliver_user_id`, `delivering_user_id` | `stock_ledger.actor_id`（只一人）／其餘封存 | 轉換／缺口 | 新 opening actor 是執行匯入的新用戶，不冒充舊員工。 |
| `status`, `enable`（header/item） | 篩選／無 | 轉換 | delivered 才構成已交付概念，enable=-1 為反轉；現行遷移以盤點快照為準。 |
| item `lot_id`, `lot_code`, `lot_memo`, `expired_at`, `is_lot`, `unit_id`, `is_stock`, `memo` | 無完整對應；部分可外部封存 | 缺口 | 新無 lot/expiry/UOM 明細；不能用 CF 附在 ledger（ledger 無 CF）。 |
| header/item `created_at`, `updated_at` | `stock_ledger.occurred_at`（概念） | 轉換／限制 | 標準 opening 無法回填歷史時間。 |

**多態證據：** `entry_type` 至少有 sale_order、purchase_order、void_sale、void_purchase、transfer、separate、production_order（`Stock_entry_mdl.php:391-412`），另有 delete_* 反轉流程。檢測時不可只 JOIN sale_order。

## 7. `sale_order`（91 欄）＋ `sale_order_item`（50 欄）→ 現行無訂單落點

**表名及第二來源：** `Sale_order_mdl.php:15`、`Sale_order_item_mdl.php:10`；`application/controllers/api/Statistic.php:271-274` join order/item/item；client join 見 `application/models/Statistic_mdl.php:5757-5768`。

| 舊欄位群（完整列舉） | 新表／欄位 | 類型 | 規則 |
|---|---|---|---|
| `id`, `website_id`, `code`, `order_code`, `client_id`, `warehouse_id`, `clinic_id`, `line`, `wechat`, `id_card` | 無銷售單表；`client_id` 可供 AR 彙總 crosswalk | 封存／推算 | 不可匯成 clients CF（一客多單）或 journal 逐單假裝新銷售。 |
| `total`, `grown`, `child`, `memo` … `memo4`, `deliver_memo`, `item_choice`, `full_number`, `passport_lastName`, `passport_firstname`, `item_memo`, `company_memo`, `address_memo` | 無 | 封存 | 護照／診所資料屬敏感封存，權限另案。 |
| `discount_percent`, `subtotal`, `discount`, `discount_value`, `shipping_fee`, `other_fee`, `gold_price`, `gold_price2`, `gold_price3`, `total_amount`, `exchange_rate_id`, `currency`, `rate` | 截止 AR／收入對帳輸入，不是逐欄新落點 | 推算 | 只對**未結清餘額**彙總到期初；不能把全部 `total_amount` 再記一次收入。 |
| `stripe_invoice_id`, `stripe_object`, `paypal_invoice_id`, `paypal_object`, `alipay_trade_no`, `wx_uepay_trade_no`, `fps_transaction_id`, `cybersource_id`, `upop_id`, `mpay_id`, `marsepay_id`, `marsepay_memo`, `uepay_id`, `mpay_channel_type`, `asiapay_id`, `asiapay_ref`, `asiapay_object`, `fps_object` | 無 | 封存 | 支付整合不隨標準主檔遷移。 |
| `is_cook`, `is_recook`, `meal_amount`, `meal_at`, `is_pay`, `is_m7`, `is_print`, `is_sick_leave`, `sick_start_at`, `sick_end_at` | 無 | 封存／推算 | `is_pay` 只可輔助判斷結清；仍需 receipts/journal 核對。 |
| `pickup_warehouse_id`, `pickup_at`, `user_id`, `user_id2`, `user_id3`, `prepaired_user_id`, `prepaired_at`, `produced_user_id`, `produced_at`, `delivering_user_id` | 無 | 封存 | 多員工角色無新訂單表。 |
| `card_charge`, `card_charge_value`, `discount_memo`, `complain_memo`, `symptom_memo`, `diagnosis_memo`, `type`, `show_qty`, `show_unit_price`, `show_subtotal`, `enable`, `created_at`, `conclude_at`, `updated_at`, `spec_offer` | 無；時間可用於截止日篩選 | 封存 | `enable=1` 與時間是篩選依據，不是新欄。 |
| item `id`, `website_id`, `sale_order_id`, `client_id`, `warehouse_id`, `item_id`, `lot_id`, `lot_code`, `is_lot`, `is_stock`, `is_print`, `is_product`, `expired_at`, `installed_at`, `price`, `amount`, `weight`, `amount_per_meal`, `meal_per_day`, `day`, `work_price`, `work_discount`, `work_discount_value`, `man_price`, `change_name_price`, `contract_price`, `ac_price`, `company_ac_price`, `meeting_price`, `transport_price`, `other_ac_price`, `discount`, `discount_value`, `subtotal`, `is_ac`, `extra`, `exchange_rate_id`, `currency`, `rate`, `memo`, `pos_tab_id_0` … `pos_tab_id_6`, `enable`, `created_at`, `updated_at` | 無銷售明細表 | 封存／推算 | 只用於核對舊銷售／成本／未交付差異；不可重放成期初庫存。 |

**文檔出入：** `MIGRATION_TECHNICAL_DOCUMENTATION.md:500` 宣告 sale_order `status ENUM(...)`，但 `Sale_order_mdl.php:17-107` 全段沒有 `status`；實際以 `is_pay/type/enable/conclude_at` 等運作（同檔 `77,99,103-106`）。所以清洗 SQL 不可照文檔查 `sale_order.status`。

## 8. `account`（22 欄）→ `accounts`＋期初餘額推算

**表名／欄位證據：** `Account_mdl.php:10-33`；`General_ledger_mdl.php:51-77,85-111` 第二來源證明 `account.id/amount/rate` 的用途。內建 code 如 cash/account_receivable/inventory/account_payable/COGS 見 `Account_mdl.php:49-78,175-220`。

| 舊欄位 | 新表／欄位 | 類型 | 規則 |
|---|---|---|---|
| `id`, `website_id` | `accounts.id`, `organization_id` | 轉換 | UUID／org crosswalk。 |
| `code`, `uniq_code` | `accounts.code` | 轉換 | 建議映射至標準碼：cash→1001、account_receivable→1101、inventory→1201、account_payable→2001、COGS→5101；舊 code 留 crosswalk。新唯一鍵 `0001_accounting_init.sql:6,13`；內建科目碼實作 `crates/lt-accounting/src/repository.rs:14-23`。 |
| `name` | `accounts.name` | 1:1 | `0001_accounting_init.sql:7`。 |
| `type` | `accounts.account_type` | 轉換 | expense/income/asset/liability 1:1；舊 account enum 無 equity，另一套 journal 的拼字 `enquity` 要轉新 `equity`（`Journal_mdl.php:19` → `0001_accounting_init.sql:8`）。 |
| `rel_type + rel_id`, `rel_type2 + rel_id2`, `rel_type3 + rel_id3`, `rel_type4 + rel_id4` | `journal_lines.party_type/party_id/party_name`（只一組）＋外部 crosswalk | 拆表／多態 | client→新 client UUID；supplier 主檔現行不存在。其餘三組關聯不能全塞入單一 party。新 party 欄 `0001_accounting_init.sql:50-55`。 |
| `amount` | **不可直接寫 `account_balances`** | 推算 | 只作舊截止餘額交叉核對；新餘額由過帳函式累計（`0001_accounting_init.sql:304-325`）。 |
| `currency`, `rate`, `exchange_rate_id` | `journal_entries.base_currency/orig_currency/exchange_rate`（分錄層，需彙總） | 轉換 | accounts 本身無幣種；base currency 必須等於 organization（`append_journal`，`0002_data_driven_party_rules.sql:62-68`）。 |
| `memo` | `journal_entries.memo`（期初彙總摘要）或封存 | 轉換 | 非 accounts 欄。 |
| `enable` | `accounts.is_active` | 轉換 | 已過帳科目只能停用不能刪（`0001_accounting_init.sql:107-120`）。 |
| `created_at`, `updated_at` | 新 `accounts.created_at` | 限制 | API 新建時間，不接受舊時間。 |

## 9. `general_ledger`（9 欄）→ `journal_entries`（期初彙總，不逐筆搬）

**證據：** `General_ledger_mdl.php:10-20`；`Account_log_mdl.php:14` 的 `general_ledger_id` 是第二結構證據。未找到此表的 raw controller SQL，故無聲稱完成 controller 交叉核對。

| 舊欄位 | 新表／欄位 | 類型 | 規則 |
|---|---|---|---|
| `id`, `website_id` | `journal_entries.id/organization_id`（概念）；舊 ID 放 `source_id`／crosswalk | 轉換 | 新 UUID；期初 source_id 可為 `legacy-gl:<id>`。 |
| `rel_type + rel_id` | `source_type/source_id`（概念） | 多態／限制 | 期初 `source_type` 必須是 `opening`，原 rel_type 只能放 memo／封存，不能覆寫 opening。 |
| `memo` | `journal_entries.memo` | 1:1（彙總時改寫） | 新上限 1000 字（`crates/lt-accounting/src/models.rs:170-176`）。 |
| `user_id` | `journal_entries.actor_id` | 轉換 | 新執行者 UUID；原 user 另存。 |
| `enable` | 篩選／reversal 判斷 | 轉換 | 不可把刪除／反轉行靜默當有效分錄。 |
| `created_at` | `journal_entries.entry_date` | 轉換 | Unix timestamp→客戶確認時區的日期；新沒有會計期間表／期間關帳，只有 entry_date。 |
| `updated_at` | 無 | 封存 | 新 journal append-only。 |

## 10. `account_log`（17 欄）→ `journal_lines`（借貸方向須轉換）

**證據：** `Account_log_mdl.php:10-28`；`General_ledger_mdl.php:56-76,90-111` 證明 in/out 對 `account.amount` 的加減。

| 舊欄位 | 新表／欄位 | 類型 | 規則 |
|---|---|---|---|
| `id`, `website_id` | 無；org crosswalk | 封存 | 新 line UUID 不保留舊整數。 |
| `general_ledger_id` | `journal_lines.entry_id` | 轉換 | 同 GL 群組對應一個新 entry；期初也可按科目／客戶彙總。 |
| `account_id` | `journal_lines.account_id` | 轉換 | 經 account code crosswalk；新 FK `0001_accounting_init.sql:47`。 |
| `direction=in/out` | `journal_lines.side=debit/credit` | **轉換，非固定 1:1** | General_ledger 的 in 加、out 減 `account.amount`。asset/expense：in=debit、out=credit；liability/equity/income：in=credit、out=debit。若客戶帳科目符號例外，須由試算表確認。優先用另一套 `journal.direction`，它已是 debit/credit。 |
| `amount` | `journal_lines.amount` | 轉換 | 新金額必為正數、4 位小數；符號由 side 表達（`0001_accounting_init.sql:48-49`）。 |
| `log_currency`, `log_rate`, `currency`, `rate`, `exchange_rate_id`, `log_exchange_rate_id` | `journal_entries.orig_currency/exchange_rate`＋基準幣金額 | 轉換 | 舊 GL 算法是 `amount/log_rate*account.rate`（`General_ledger_mdl.php:56,90`）；新 header 只有一組原幣／匯率，雙率與逐行不同幣須拆分錄或封存。 |
| `previous_amount`, `current_amount` | 無；對帳證據 | 封存 | 新 `account_balances/party_balances` 由過帳函式投影，不接受快照。 |
| `enable` | 篩選 | 轉換 | 反轉紀錄須整組判斷，不可單行略過造成不平。 |
| `created_at`, `updated_at` | entry date／posted_at（概念） | 轉換／限制 | 新 posted_at 由過帳當下生成。 |

### 借貸與期初的硬規則

1. 每張新分錄 2–1000 行、Σdebit=Σcredit、金額為正；`opening` 是允許的 source_type（`crates/lt-accounting/src/models.rs:31-40,164-190`；schema `0001_accounting_init.sql:24`）。
2. `1101` 必須附 client party，`2001` 必須附 supplier party（`0002_data_driven_party_rules.sql:3-8,107-118`）。AR 用已匯入 client 的新 UUID；現行無 supplier CRUD，AP 須另建 crosswalk 並確認供應商主檔缺口。
3. **不可直接 INSERT 舊帳。** `journal_entries/journal_lines/account_balances/party_balances` 有直接寫入防線（`0001_accounting_init.sql:121-147`）；只能 `POST /api/v1/accounting/journals`（`openapi/openapi.json:531`）。
4. 截止後舊收入／費用不重過帳；以客戶簽認試算表建立平衡 opening，例如資產借方、負債／權益貸方，差額落經會計師確認的期初權益科目，而非憑空配平。

## 11. 補充：`journal_entry`（9 欄）＋ `journal`（27 欄）— 真正借貸來源

**證據：** `Journal_entry_mdl.php:11-21`、`Journal_mdl.php:10-38`；`Journal_entry_mdl.php:87-128` 建立一借一貸，COGS 統計亦直接讀 `journal.direction='debit'`（`application/controllers/api/Statistic.php:964-974`）。

| 舊欄位 | 新表／欄位 | 類型 | 規則 |
|---|---|---|---|
| entry `id`, `website_id`, `warehouse_id`, `type`, `memo`, `user_id`, `enable`, `created_at`, `updated_at` | `journal_entries.*`（概念） | 轉換／封存 | type 不能取代期初 opening；warehouse 無新 entry 欄；時間／actor 同前述。 |
| line `journal_entry_id`, `entry_type + entry_id` | `entry_id`, `source_type/source_id`（概念） | 轉換／多態 | 以 entry 群組；原 entry_type 另存。 |
| `account_id`, `account_code`, `account_name`, `account_type` | `accounts.*` → `journal_lines.account_id` | 轉換 | code/name 可作 crosswalk 快照；`enquity→equity`。 |
| `direction` | `journal_lines.side` | **1:1** | debit/credit 直接對應（`Journal_mdl.php:33` → `0001_accounting_init.sql:48`）。 |
| `amount`, `currency`, `rate`, `exchange_rate_id` | `journal_lines.amount`＋entry 幣種欄 | 轉換 | 以基準幣正數入帳，先核對匯率方向。 |
| `rel_type + rel_id` | `party_type/party_id/party_name` | 多態轉換 | 只解析 client/supplier；其他類型封存。 |
| `rel_type2 + rel_id2`, `rel_type3 + rel_id3`, `rel_type4 + rel_id4` | 無 | 封存 | 新每行只有一個 party；舊多態鏈完整留證。 |
| `current_amount` | 對帳用 | 封存 | 不直接寫新 balance。 |
| `warehouse_id`, `enable`, `created_at`, `updated_at`, line `id`, `website_id` | 部分概念對應／封存 | 轉換 | warehouse 不屬新 journal line；enable 整組判斷。 |

## 12. 端到端示例與覆蓋統計

1. **SKU：** `application/models/Item_mdl.php:18`（`item.code`）＋ goldtouch `modal_add_item_tpl.php:69-70` → `crates/lt-catalog/migrations/0001_catalog_init.sql:7`（`products.sku`）→ CSV required header `crates/lt-api/src/routes/import_export.rs:73-79`。
2. **Barcode：** `application/models/Item_mdl.php:22`（`item.pos_code`）＋ view `modal_add_item_tpl.php:74-75` → `0001_catalog_init.sql:8,20`（`products.barcode`＋unique index）。
3. **客戶編號：** `application/models/Client_mdl.php:21` → `0001_catalog_init.sql:26,38`（`clients.code`＋org unique）→ 匯入查重 `import_export.rs:532-539`。
4. **庫存數量：** `application/models/Warehouse_amount_mdl.php:18`＋`application/controllers/goldtouch/Stock.php:82-84` → opening CSV `quantity`（`import_export.rs:76-79,625-641`）→ `crates/lt-inventory/migrations/0001_inventory_init.sql:19`（`stock_ledger.quantity`），不是直接寫 balance。
5. **借貸方向：** `application/models/Journal_mdl.php:33`（debit/credit）→ `crates/lt-accounting/migrations/0001_accounting_init.sql:48`（`journal_lines.side`）。

- 指定 8 表：8/8 已覆蓋；307 欄均有對應決策（直接、轉換、CF、封存或缺口）。
- 擴展後：13 表、479 欄；主要新落點涉及 `products/clients/custom_field_definitions/warehouses/stock_ledger/warehouse_stock_balances/fifo_cost_layers/accounts/journal_entries/journal_lines/account_balances/party_balances` 12 表。後兩者只作投影對帳，**不是匯入目標**。
- `mapping.json` 提供機器可讀逐欄版本；其 `evidence` 為 constructor 行，規則說明以本文件為準。
