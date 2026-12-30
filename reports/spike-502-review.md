# SPIKE-502 獨立 Review（引用真確性核實＋完整性核對）

- **審核者**：獨立 reviewer（未參與 spike-502 實作）
- **工作目錄**：`/Users/apple/orca/workspaces/open-lemontree/review-spike-502`
- **被審交付物**：`reports/spike-502/`（`01-field-mapping.md`、`02-cleaning-rules.md`、`03-migration-handbook.md`、`04-effort-estimate.md`、`05-evidence-and-limits.md`、`mapping.json`）
- **審核性質**：fact-check（引用真確性）＋完整性核對；**未改任何被審檔案**，唯一寫出係本檔
- **Gate**：Gate 4（品質審核）＋ Gate 4.5（需求對帳）— 本檔為兩者合併產出
- **日期**：2026-12-28

---

## 0. 結論摘要

| 判定項 | 結果 |
|---|---|
| 舊側引用真確性（抽樣） | ✅ **0 個實質錯誤**（抽樣 41 組 + mapping.json 全 479 條 old_evidence 程式化覆核） |
| 新側引用真確性（抽樣） | ✅ **0 個實質錯誤**（抽樣 13 個檔案／30+ 段行號；openapi.json 16 個行號**全部精確命中**） |
| 手冊提到嘅 API 端點 | ✅ **25/25 全部真實存在**於 `openapi/openapi.json`（46 條 path 全表比對） |
| `mapping.json` 一致性 | ✅ 可解析；**13 表／479 條**經獨立重算完全吻合；`(old_table, old_column)` **0 重複** |
| DoD-1／2／3 覆蓋 | ✅ **8/8 表有實質覆蓋**；髒資料／多態／CF 規則齊全；手冊＋報價模型齊備且可執行 |
| 限制如實 | ✅ 11 條限制明確列出，**「舊文檔與 code 不符」有 7 個具體例子**；無「把推斷寫成已證實」 |
| 越界檢查 | ✅ `~/www/lemontree` **零改動**；本 worktree 對 base 差異**只有** `reports/spike-502/**` |
| Markdown 結構 | ✅ 5 份文件 code fence 全部平衡、表格全部欄數一致／分隔行合法、引用的 repo 路徑全部存在 |

**總判定：PASS（succeeded）**。DoD-1／2／3 三項都有實質覆蓋，無引用錯行、無虛構端點、無「推斷當已證實」。

**但有一項 MEDIUM 必須在「用呢份文件實際報價之前」修**（見 §7 MEDIUM-1：報價檔次上限與人天公式自相矛盾）。

---

## 1. §4.1 舊側引用抽樣核實（41 組，全部正確）

方法：逐個開舊檔、逐行讀取行號原文，比對報告所述語意。

| # | 報告引用 | 實際行內容 | 判定 |
|---|---|---|---|
| 1 | `Item_mdl.php:11` | `$this->table_name = 'item';` | ✅ |
| 2 | `Item_mdl.php:18` | `$this->varcharField('code');` | ✅ |
| 3 | `Item_mdl.php:22` | `$this->varcharField('pos_code');` | ✅ |
| 4 | `Item_mdl.php:23` / `:30` | `weight` / `class_number` | ✅ |
| 5 | `Item_mdl.php:40-41` | `memo4` / `memo5` | ✅ |
| 6 | `Item_mdl.php:47-57` | `is_pos`…`is_product` 11 個 boolean | ✅ |
| 7 | `Item_mdl.php:80-94` | `id=-100` 運費非存貨項 | ✅ |
| 8 | `Item_mdl.php:66-70` | `stripe_plan_object`…`expired_at` | ✅ |
| 9 | `Product_mdl.php:11` | `$this->table_name = 'product';` | ✅ |
| 10 | `Product_mdl.php:20,23` | 兩次 `$this->longtextField('route');`（重複宣告） | ✅ |
| 11 | `Product_mdl.php:55` | `code` //DO NOT USE! | ✅ |
| 12 | `Product_mdl.php:34-53` | `image1_url`…`image20_url` | ✅ |
| 13 | `Product_mdl.php:75-78` | `memo2` 在 BBHouse 當 code 用 | ✅ |
| 14 | `Client_mdl.php:11` / `:21` | `table_name='client'` / `code` | ✅ |
| 15 | `Client_mdl.php:19` | `enumField('gender', array('M','F','unknown'),'unknown')` | ✅ |
| 16 | `Client_mdl.php:22-24` | `name`/`lastname`/`fullname` | ✅ |
| 17 | `Client_mdl.php:67` / `:82-83` | `is_chinese_treatment` / `career`,`lang` | ✅ |
| 18 | `Warehouse_amount_mdl.php:18` | `$this->varcharField('amount','0');` | ✅ |
| 19 | `Warehouse_amount_mdl.php:15-25` | `item_id`/`lot_id`…`total_cost`（**無 book_amount**） | ✅ |
| 20 | `Warehouse_amount_mdl.php:93-117` | `warehouse_log_mdl->edit(..., 'enable'=>'-1')` 反轉 | ✅ |
| 21 | `Journal_mdl.php:33` | `enumField('direction', array('debit','credit'))` | ✅ |
| 22 | `Journal_mdl.php:19` | `enumField('account_type', array(..., 'enquity'))`（拼字 enquity） | ✅ |
| 23 | `Account_mdl.php:10` / `:25` | `table_name='account'` / `type` enum **無 equity** | ✅ |
| 24 | `General_ledger_mdl.php:56,90` | `$acc['amount'] −/+ $row['amount']/log_rate*$acc['rate']`（in 加／out 減） | ✅ |
| 25 | `General_ledger_mdl.php:10-20` | rel_type/rel_id/memo/user_id/enable/created_at/updated_at | ✅ |
| 26 | `Account_log_mdl.php:10-28` | `general_ledger_id`(:14)、`direction` in/out(:23) | ✅ |
| 27 | `Stock_entry_mdl.php:391-412` | 七類 entry_type：sale_order / purchase_order / void_sale / void_purchase / transfer / separate / production_order | ✅ |
| 28 | `Stock_entry_mdl.php:817-839` | `journal_mdl->debit` COGS + rel_type/rel_type2/3/4 | ✅ |
| 29 | `Sale_order_mdl.php:15` / `:17-107` | `table_name='sale_order'`；**全段確實無 `status`** | ✅ |
| 30 | `Sale_order_mdl.php:77,99,103-106` | `is_pay` / `type` / `enable` / `created_at` / `conclude_at` / `updated_at` | ✅ |
| 31 | `goldtouch/Stock.php:82-84` | `SUM(warehouse_amount.amount*cost*rate)`、`LEFT JOIN … warehouse_amount.item_id = item.id` | ✅ |
| 32 | `goldtouch/…/modal_add_item_tpl.php:69-75` | 貨品序號→`code`、Barcode→`pos_code` | ✅ |
| 33 | 同檔 `:126-133` / `:142-154` / `:227-233` | 重量／圈數／人工價格×2／貨商貨號·貨型編號 | ✅ |
| 34 | `clinic/…/modal_add_client_tpl.php:56-75` / `:102-113` / `:154-156` | 性別 M/F；年齡由 Unix birth_date 計；`is_chinese_treatment` 1/-1；`allergy_list[]` | ✅ |
| 35 | `api/Client.php:62-83` | `client_allergy_mdl` + `allergy_mdl` 組 allergy_list | ✅ |
| 36 | `Client_allergy_mdl.php:10-18` / `Allergy_mdl.php:12-16` | link = client_id + allergy_id（**無 severity**）／name 在 master | ✅ |
| 37 | `BabyInTheHouse.php:146-154` | `product_rel_item` INNER JOIN `product` | ✅ |
| 38 | `api/Statistic.php:964-974` | `journal.direction = "debit"` AND `account_code="COGS"` | ✅ |
| 39 | `Statistic_mdl.php:5757-5768` / `api/Statistic.php:271-274` | sale_order_item join sale_order / item | ✅ |
| 40 | `api/Sale_order.php:352-410` | `client.id=sale_order.client_id` | ✅ |
| 41 | `Purchase_receipt_mdl.php:80-96`、`Item_mdl.php:80-94`、`Sale_order_diagnosis_mdl.php:12-20`、`Schedule_mdl.php:12-29`、`Unit_mdl.php:12-15`、`Warehouse_mdl.php:30-41`、`MY_Model.php:555-567`、`database.php:65,71-72` | 全部命中所述語意 | ✅ |

**數量聲稱覆核（全部獨立重現）**：

| 聲稱 | 實測 | 判定 |
|---|---|---|
| `*_mdl.php` = 237 | 237 | ✅ |
| controllers PHP = 247，全部檔 249（+`index.html`、`test/README.md`） | 247 / 249 | ✅ |
| custom 頂層目錄 = 66 | 66（`find -type d`，見 LOW-2） | ✅ |
| goldtouch = 141 檔、clinic = 43 檔 | 141 / 43 | ✅ |
| `MIGRATION_TECHNICAL_DOCUMENTATION.md:1340,1345,1359,1364,1369` 五個 model 不存在 | Appointment/Prescription/Consignment/Diamond_cert/Custom_order **全部 NOT FOUND** | ✅ |

**舊技術文檔 16 條引用行全部命中**（`:33`、`:81`、`:388-390`、`:445`、`:500`、`:549`、`:578-580`、`:624-630`、`:636-646`、`:1315`、`:1340`、`:1345`、`:1359`、`:1364`、`:1369`、`:380-406`）——逐一開檔核對，內容同報告轉述一致。

---

## 2. §4.2 新側引用抽樣核實（全部正確）

| 引用 | 實測 | 判定 |
|---|---|---|
| `0001_catalog_init.sql:5,6` | `id uuid primary key` / `organization_id uuid not null` | ✅ |
| 同檔 `:7,8` | `sku text not null` / `barcode text not null` | ✅ |
| 同檔 `:9,10,11,12` | `name` / `price numeric(19,4)` / `currency char(3)` / `unit` | ✅ |
| 同檔 `:14,15` | `is_active boolean` / `deactivated_at` | ✅ |
| 同檔 `:19,20` | `products_organization_sku_key` / `_barcode_key` unique index | ✅ |
| 同檔 `:24,25,26,31,38` | clients id/organization_id/code/address + org-code unique | ✅ |
| 同檔 `:41-58` | custom_field_definitions：entity check(product,client)、5 型別 check、enum_options、required、default_value、filterable、**show_in_pos**、sort_order | ✅ |
| `0001_accounting_init.sql:6,7,8,13` | accounts code/name/type（asset/liability/equity/income/expense）+ `unique (organization_id, code)` | ✅ |
| 同檔 `:19,24,25` | journal_entries id / source_type（**含 opening**）/ source_id | ✅ |
| 同檔 `:47,48,49` | journal_lines account_id FK / side debit·credit / `amount > 0 and = round(amount,4)` | ✅ |
| 同檔 `:50-55` | party_type(client,supplier)/party_id/party_name | ✅ |
| 同檔 `:107-120` | system/posted account 只可停用不可刪 | ✅ |
| 同檔 `:121-147` | journal/balance 直接寫入防線 + truncate 禁制 | ✅ |
| 同檔 `:304-325` | `account_balances` / `party_balances` 由過帳函式累計 | ✅ |
| `0002_data_driven_party_rules.sql:3-8` | `requires_party_type` + 1101→client / 2001→supplier | ✅ |
| 同檔 `:62-68` | idempotency key 重放 + base_currency＝org | ✅ |
| 同檔 `:91-121` | 2–1000 行、金額正數 4 位、party 三欄成套、借貸平 | ✅ |
| `0001_inventory_init.sql:4-10` | `warehouse_stock_balances` PK (warehouse_id, product_id) | ✅ |
| 同檔 `:12-28` | `stock_ledger` 定義；`:19` = `quantity numeric(19,4) check (quantity <> 0)` | ✅ |
| 同檔 `:17` | `product_id uuid not null references products(id)` | ✅ |
| 同檔 `:51-65` | `apply_stock_ledger_to_balance()` trigger 投影 | ✅ |
| `0002_inventory_hardening.sql:10-48` | revoke + `reject_inventory_direct_write` / SECURITY DEFINER 通道 | ✅ |
| `lt-catalog/src/validation.rs:25-105` | entity 只 product/client、key 小寫開頭、label 非空、5 型別、enum_options 規則 | ✅ |
| 同檔 `:170-190` | 定義結構 / 非 enum 必須空陣列 / date·boolean 規則 | ✅ |
| 同檔 `:225-249` | product basics：sku/barcode/name/unit 必填、price 非負、currency 三字母 | ✅ |
| 同檔 `:245-246` | currency 只收三個英文字母 | ✅ |
| 同檔 `:258-269` | client basics：code/name 必填、email 需含 `@` 與 `.` | ✅ |
| `lt-catalog/src/csv_io.rs:8-9` | `MAX_IMPORT_ROWS=50_000`、`MAX_FIELD_BYTES=64*1024` | ✅ |
| `lt-accounting/src/repository.rs:14-23` | `DEFAULT_COA` **10 個內建科目**（1001/1002/1101/1201/2001/3001/4001/4002/5001/5101） | ✅ |
| `lt-accounting/src/models.rs:31-40` | `SOURCE_TYPES` 8 個，含 `opening` | ✅ |
| 同檔 `:164-190` | source_type 驗證、memo 1000 字上限、lines 2–1000 | ✅ |
| 同檔 `:170-176` | `memo.chars().count() > 1_000` | ✅ |
| `lt-inventory/src/repository.rs:357-395` | `opening_balance_in_tx`：quantity>0、unit_cost≥0、existing!=0 拒絕（:381-383）、FIFO layer（:395） | ✅ |
| `lt-api/src/routes/import_export.rs:33` | `MAX_IMPORT_BYTES = 10 MiB` | ✅ |
| 同檔 `:43-80` | 三個 dataset + `required_headers`（products 6 / clients 2 / opening 4） | ✅ |
| 同檔 `:304-337` | decimal 解析：≤4 位小數、≥0 | ✅ |
| 同檔 `:339-391` | `custom_fields.` 前綴、CF 未註冊報錯、CSV 空 cell＝未提供 | ✅ |
| 同檔 `:474-510` / `:508-539` | clients code 查重（`existing` + `seen`） | ✅（實際判定式在 532-539，見 LOW-1） |
| 同檔 `:568-655` | opening 驗證：product/warehouse 必須 active、quantity>0、pair 不可重複 | ✅ |
| 同檔 `:625-641` | opening quantity / unit_cost 檢查 + `opening_exists` | ✅ |
| 同檔 `:719-731` | warehouse scope 越權攔截 | ✅ |
| 同檔 `:786-798` | commit 每列呼叫 `opening_balance_in_tx`（:794） | ✅ |
| 同檔 `:834-851` | commit 回 `transaction_mode=atomic`；dry-run docstring「不寫正式表／Outbox／Audit」 | ✅ |
| 同檔 `:927-978` | 官方 template 實際欄位（products 6 / clients 6 / opening 4） | ✅ |
| `lt-api/src/routes/accounting.rs:363-389` | `GET /accounts/{id}/ledger` | ✅ |
| `openapi/openapi.json` 行號 `:19,531,944,1708,4013,4396,4520,4634,4747,4928,5035,5220,6009,6745,8618,8667` | **16 個行號全部精確命中對應 path／schema 名**（逐行列印核對） | ✅ |

**新側引用：0 個實質錯誤。**

---

## 3. §4.3 端點真確性（25/25 全部存在）

方法：`openapi/openapi.json` 46 條 path 全表列出，再逐一比對手冊提到嘅每個 URL。

| 手冊位置 | 端點 | openapi.json | 判定 |
|---|---|---|---|
| §6.1 | `POST /api/v1/setup` | `:6009` | ✅ |
| §6.1 | `POST /api/v1/auth/login` | 存在 | ✅ |
| §6.1 | `POST /api/v1/identity/stores` | 存在 | ✅ |
| §6.1 | `POST /api/v1/identity/warehouses` | `:4013` | ✅ |
| §6.2 | `POST /api/v1/catalog/custom-fields` | `:1708` | ✅ |
| §6.2 | `GET /api/v1/catalog/custom-fields` | 存在（支援 `entity`/`page`/`page_size`） | ✅ |
| §6.3 | `GET /api/v1/accounting/accounts` | `:19` | ✅ |
| §6.3 | `POST /api/v1/accounting/accounts` | 存在 | ✅ |
| §7.1 | `GET /api/v1/import-export/{dataset}/template` | `:4747` | ✅ |
| §7.2 | `POST /api/v1/import-export/{dataset}/dry-run` | `:4520` | ✅ |
| §7.3 | `POST /api/v1/import-export/{dataset}/commit` | `:4396` | ✅ |
| §7.3 | `GET /api/v1/import-export/{dataset}/export` | `:4634` | ✅ |
| §8 | `POST /api/v1/accounting/journals` | `:531` | ✅ |
| §8 | `POST /api/v1/accounting/journals/{id}/reverse` | 存在 | ✅ |
| §9.1 | `GET /api/v1/catalog/products` | 存在（`status=all`/`page`/`page_size` 參數齊） | ✅ |
| §9.1 | `GET /api/v1/catalog/clients` | 存在 | ✅ |
| §9.1 | `GET /api/v1/catalog/products/barcode/{barcode}` | 存在 | ✅ |
| §9.2 | `GET /api/v1/inventory/stock` | `:5220` | ✅ |
| §9.2 | `GET /api/v1/inventory/products/{id}/ledger` | `:5035` | ✅ |
| §9.2 | `GET /api/v1/inventory/products/{id}/layers` | `:4928` | ✅ |
| §9.3 | `GET /api/v1/accounting/trial-balance` | `:944` | ✅ |
| §9.3 | `GET /api/v1/accounting/journals` | 存在（`start_date`/`end_date`/`page`/`per_page` 齊） | ✅ |
| §9.3 | `GET /api/v1/accounting/accounts/{id}/ledger` | 存在 | ✅ |

**額外：手冊入面每個 payload / query 參數都對得齊真 schema**（`PostJournalInput` 必填 entry_date/memo/source_type/base_currency/lines；`PostJournalLine` 必填 account_code/side/amount；`Idempotency-Key` 標頭 required=true；`CreateWarehouse` 必填 store_id/code/name/allow_negative_stock；`SetupRequest` 必填 6 項且手冊 body 齊備；`StockBalance.valuation`；`FifoCostLayer.remaining_qty/unit_cost/remaining_value`；`TrialBalance.total_debit/total_credit/items/sub_ledgers`）。§3 權限清單 9 個權限字串亦全部見於 `lt-identity/src/permissions.rs`（`identity:manage`、`custom_field:write/read`、`data:import/export`、`stock:read`、`accounting:manage/post/read`）。

**§4.3 結論：手冊提到嘅端點 100% 真實存在，零虛構。**

---

## 4. §4.4 `mapping.json` 一致性

| 檢查 | 結果 |
|---|---|
| ① `jq empty` / `python3 -m json.tool` | ✅ 通過（object，keys: spike/scope/mapping_kinds/table_count/field_count/mappings） |
| ② 抽 20 個 entry 同 `01-field-mapping.md` 對得上 | ✅ 對得上（實際做咗 **39 個抽樣 + 2 項全量程式化比對**，見下） |
| ③ 欄位總數（聲稱 479）自己數一次 | ✅ **479**，獨立重算完全吻合 |
| ④ `(old_table, old_column)` 有冇重複 | ✅ **0 重複** |

**獨立重算 479（唔用作者嘅方法）**：我另寫一個 constructor 掃描（含 `primaryKey`），逐表得
`product 58 / item 58 / client 78 / warehouse_amount 16 / stock_entry 16 / stock_entry_item 28 / sale_order 91 / sale_order_item 50 / account 22 / general_ledger 9 / account_log 17 / journal_entry 9 / journal 27` → **合計 479**；指定 8 表小計 **307**；並重現 `product.route` 宣告兩次（raw 59 → unique 58）。**與報告數字完全一致。**

**全量程式化核對（超出抽樣要求，但成本低）**：

- **13 個表嘅欄位集合**（我重算 vs `mapping.json`）→ **完全相同，零差異**。
- **479 條 `old_evidence`** 全部逐條開檔開行：該行**必須係該 `old_column` 嘅實際 declaration 行** → **479/479 命中**（其中 13 條係 `primaryKey('id')`，同樣正確）。
- **122 個具體 `new_column`**（排除 `custom_fields.*` 通配寫法）→ **122/122 逐字出現於 `01-field-mapping.md`**。
- `kind` 分佈：1:1=10、transform=75、split=10、custom_field=95、opening_only=36、archive=243、gap=10 → **與 05 §1.3 聲稱完全一致**。
- `scope` 欄自述 `"code-only mapping; not verified against live MySQL DDL/data"` → 誠實 ✅。

---

## 5. §4.5 DoD 覆蓋判定

### DoD-1（8 表 × 新 Schema 欄位映射表）— ✅ 完整覆蓋

| DoD-1 指定表 | 覆蓋位置 | 欄數 | 判定 |
|---|---|---|---|
| `product` | 01 §2（完整欄位列舉＋決策） | 58 | ✅ |
| `client` | 01 §4 | 78 | ✅ |
| `warehouse_amount` | 01 §5 | 16 | ✅ |
| `stock_entry` | 01 §6（＋`stock_entry_item`） | 16(+28) | ✅ |
| `sale_order` | 01 §7（＋`sale_order_item`） | 91(+50) | ✅ |
| `account` | 01 §8 | 22 | ✅ |
| `general_ledger` | 01 §9 | 9 | ✅ |
| `account_log` | 01 §10 | 17 | ✅ |

**8/8 有覆蓋，307 欄每欄都有決策（直接／轉換／CF／封存／缺口）**，並附新 Schema 欄位同證據行號。

**關鍵判斷：「舊系統實際係 `item` 而唔係 `product`」係咪藉口漏做？→ 唔係，係有證據嘅更正，而且 `product` 亦做咗。**

- 證據鏈完整且互相獨立：`Item_mdl.php:11,18,22`（table_name / code / pos_code）＋ `Stock_mdl.php:153-173`（存貨查詢用 item.code/pos_code）＋ `goldtouch/Stock.php:82-84`（`warehouse_amount.item_id = item.id`）＋ `sale_order_item.item_id` / `stock_entry_item.item_id`。
- `product` 確實係另一實體：`Product_mdl.php:11,17-53`（url/content/info/長文/20 張圖）＋ `BabyInTheHouse.php:146-154`（`product_rel_item` join 獨立於 item）。
- **`product` 並無被跳過**：01 §2 有完整 58 欄表，全部標為封存（CMS 屬 `docs/backlog.md:22-26` non-goal），並解釋唔可以無條件同 `item` 合併。
- 結論：DoD-1 係 **8/8 覆蓋 ＋ 5 個額外表**（`item`、`stock_entry_item`、`sale_order_item`、`journal_entry`、`journal`），**無任何一表係用「無第二來源」帶過**。

**`account`／`general_ledger`／`account_log` 有冇做到？→ 有，而且做得好**：
- `account` §8：22 欄逐欄，`type` enum 四值（無 equity）→ 新 `account_type` 五值（`equity` 補），`code` 建議映射到真實存在的 10 個內建科目碼（已逐個對 `DEFAULT_COA` 核實），4 組 `rel_type/rel_id` → `journal_lines.party_*` 拆表，`amount` **明確唔可以直接寫** `account_balances`。
- `general_ledger` §9：9 欄，`rel_type/rel_id` → `source_type/source_id`，`created_at` → `entry_date`，並明講「新無會計期間表」；證據誠實註明「未找到此表的 raw controller SQL，故無聲稱完成 controller 交叉核對」。
- `account_log` §10：17 欄，**`in/out` → `debit/credit` 明確標示「轉換，非固定 1:1」**，並按科目 normal balance 逐類規則化，另指出舊 GL 雙匯率算法 `amount/log_rate*account.rate`（`General_ledger_mdl.php:56,90` 已核實）。
- 04 §7 另加「優先用另一套 `journal.direction`（已是 debit/credit）」嘅取捨指引。

### DoD-2（髒資料／多態／行業 CF → Custom Fields 清洗規則）— ✅ 齊全且對齊真實實作

- **髒資料**：R01–R10 十條規則，覆蓋缺必填／佔位字串、重複鍵、非數字負數多小數、零負庫存、非法日期時區、編碼 BOM emoji、孤兒 FK／0 與負數 sentinel、多態未知 type、軟刪除狀態混雜、舊會計不平斷鏈重複分錄。**每條都有可跑嘅 MySQL 8 SQL ＋ 落地決策**。
- **多態**：`Stock_entry_mdl.php:391-412` 七類 entry_type（已逐一核實）、`account/journal.rel_type*1..4` 四組鏈、`delete_*` 反轉；R08 用白名單逐類 JOIN 檢查 + unknown 檢測。
- **行業客製欄位**：goldtouch（`weight`→重量／`class_number`→圈數／`po_man_price`／`man_price`／`memo4`→貨商貨號／`memo5`→貨型編號）＋ clinic（`gender` M/F/unknown、`birth_date`、`is_chinese_treatment` 1/-1/0 三態、`allergy_list`）→ **兩份可直接 POST 嘅 Custom Field Schema payload**。
- **同 `docs/ac/M00-US-003.md` 實際規則對齊**（逐項核）：

| 規則 | M00-US-003 | 實際實作 | 報告寫法 | 判定 |
|---|---|---|---|---|
| entity | product/client | `check (entity in ('product','client'))` | 一致 | ✅ |
| key | （AC 未列） | 小寫開頭＋小寫/數字/底線 | 一致 | ✅ |
| 中文 label | AC-2 明文要求 | `label text not null` ＋ 中文錯誤訊息 | 一致 | ✅ |
| 5 型別 | string/number/boolean/date/enum | `field_type in (...)` | 一致 | ✅ |
| `enum_options` | （AC 未列） | enum 需非空字串陣列；非 enum 必須空陣列 | 一致 | ✅ |
| `required`／`default_value`／`filterable` | AC-2 明文要求 | 三欄皆存在 | 一致 | ✅ |
| `showInPos` | AC-2 用 **`showInPos`** 寫法 | DB 欄 `show_in_pos`；**serde `rename = "showInPos", alias = "show_in_pos"`** | 報告 payload 用 `showInPos` → **API 接受** ✅ | ✅ |
| 非法值 HTTP 422 | AC-3 | OpenAPI 422 response 存在 | 一致 | ✅ |

**特別核實咗一個容易踩嘅位**：報告 payload 用 `"showInPos"`，而 DB 欄名係 `show_in_pos`。`lt-catalog/src/models.rs:214` 係 `#[serde(default, rename = "showInPos", alias = "show_in_pos")]`，`openapi.json` `CustomFieldInput.properties` 亦列 `showInPos` → **報告寫法正確，不會被拒**。（`docs/system-design.md:94` 同樣用 `showInPos`，全 repo 一致。）

另外報告提出的 10 個建議 CF key（`weight`/`ring_size`/`purchase_labour_price`/`sale_labour_price`/`supplier_item_code`/`model_number`/`gender`/`birth_date`/`had_chinese_treatment`/`allergy_notes`）**全部符合 key 命名規則**，且 `enum_options` 對非 enum 一律 `[]`、entity 一律合法 → 可直接 POST。

### DoD-3（標準交付手冊＋報價／人天模型）— ✅ 齊備、可執行

**手冊（03）**：8 個階段（A 前置檢查 → B 匯出與凍結 → C 清洗 → D 初始化與 Schema 先行 → E 範本/Dry-Run/Commit → F 期初過帳 → G 對帳 → H 切換）＋ 回滾預案 ＋ 完成定義。

- **真係「可以照做」**：每個步驟有具體指令（curl / SQL / 檔案佈局 / 權限清單 / 驗收條件）；所有 API 端點存在（§3）；所有 payload 對得齊 schema（§3）；每個 curl 例子嘅參數名逐一核對（`page`/`page_size`/`per_page` 冇混用）。
- **風險提示夠深**：Dry-Run HTTP 200 都可能帶錯、commit **非冪等**（正確指出重放會撞 unique key，`import_export.rs:788-793` 確係 plain INSERT＋新 UUID）、批次非全局 atomic、期初不可 backdate、不可手動 DELETE ledger/journal 回滾、`warehouse_stock_balances` 只由 trigger 投影。
- **有 Go/No-Go 停止條件同「唔包範圍」清單**（§1.2、§9.4 排除項簽核表）。

**報價／人天模型（04）**：可量度變數 **T/F/C/K/r/Q/P/J/R/E 十個**，每個有定義同量法；**三檔規模**（細／中／大），每檔有「可量度邊界」＋「典型投入」＋「報價人天」＋「假設金額」；**風險表 10 條**；**不包範圍 8 條**；§4.1 有可逐項覆算嘅工作示例（算術核對 ✅：53.0 raw → 66.25 → HKD 530,000–795,000）。

→ 判斷：**唔係空泛**，係真係可量度、可執行、可照做。**但有一處內部算術矛盾（MEDIUM-1，見 §7）。**

---

## 6. §4.6 誠實性判定

**限制如實列出 ✅**，逐項對照任務要求：

| 要求列出的限制 | 報告有冇 | 位置 |
|---|---|---|
| 無 live MySQL／dump | ✅ 明文，且列明未核實型別/nullable/index/row count/髒資料比例 | 05 §5.1 |
| 無 DDL（Model ≠ 完整 DDL） | ✅ 明文，警告要 `SHOW CREATE TABLE` 重做 | 05 §5.2 |
| cleaning SQL 未實跑 | ✅ 明文（「這些 SQL 未實際執行」） | 02 §1、05 §5.1 |
| 66 個客製目錄未逐一審閱 | ✅ 明文（「未逐一讀 66 目錄或 goldtouch 141／clinic 43 檔」） | 05 §5.4、02 §3.2／3.3 |
| 報價係數係假設 | ✅ 明文（「全是假設模型，不是市場報價或過往項目實績」） | 05 §5.9、04 §3 |

**額外限制亦齊全且準確**：account/general_ledger/account_log **未找到 raw controller SQL**（明文唔宣稱完成 controller 交叉驗證）、會計權威待客戶確認、API 未實跑（明文「手冊中的 HTTP 行為來自實際 handler／OpenAPI，而非本次 E2E」）、mapping.json 只係機械索引未經業務簽認、`archive` 不代表可合法無限期保存個資。

**「舊技術文檔多處與 code 不符」有冇指出具體例子？→ ✅ 有，而且係 7 條可覆核嘅具體例子**（05 §3）：warehouse_amount `product_id/book_amount` vs `item_id/lot_id`（並附文檔 `388-390,636-646` 同 model `15-25` 對照）、sale_order `status ENUM` vs model 無 status、product meta_* vs model 無、client_allergy severity vs link model、客製數目 80+ vs 66、五個不存在嘅 model、庫存更新例子 product_id/amount_change vs item 導向。**每條我都開返兩邊核對過，全部成立。**

**過度聲稱掃描**：全 6 份交付物 grep「已證實／已驗證／保證／一定／全部正確／完整覆蓋」→ **零命中不當宣稱**；命中嘅 4 條全部係反向語句（「不等同 UTF-8 資料一定壞」「只保證每批各自 atomic」「本報告當未來版本保證」「不保證舊帳本身正確」）。DoD 對照表（05 §6）每項都帶狀態限定詞：**「完成（code-only）」「完成（規則層）」「完成（設計層）」「完成（假設模型）」** —— **冇把推斷寫成已證實**。

---

## 7. §4.7 越界檢查

**① `~/www/lemontree`（舊系統，唯讀）— ✅ 零改動**

```
find /Users/apple/www/lemontree -newermt '2026-12-28 13:00' -type f | wc -l   →  0
```
全庫最新 mtime 為 `2026-12-23 23:19`（`.git/index`），全部程式檔停留在 `2026-11-07`。本次審核期間亦只做讀取（`grep`/`find`/`python` 讀檔）。

**② 本 worktree 對 base 嘅差異 — ✅ 只有 `reports/spike-502/**`**

```
diff -rq us-006-import-export  review-spike-502   (排除 .git)
→ Only in review-spike-502/reports: spike-502
→ Only in us-006-import-export: target
→ Only in us-006-import-export/web-admin: dist, node_modules
```
即：**新增內容只有 `reports/spike-502/`**；`target/`、`web-admin/dist`、`web-admin/node_modules` 係 base worktree 既有嘅未追蹤 build 產物，唔係本次引入。`diff -rq spike-502 review-spike-502` 亦只差 `.git`（review worktree 係 spike worker 成果嘅唯讀複本，內容 byte-identical）。

**③ 未執行任何 git 寫操作**：本次審核**冇** `git add`／`commit`／`push`／`stash`。

---

## 8. §4.8 可讀性／自足性

- **code fence**：01（0）／02（26）／03（26）／04（4）／05（10）→ **全部偶數、平衡** ✅
- **Markdown 表格**：5 份文件所有表格 pipe 欄數一致、分隔行合法 → **0 個結構問題** ✅
- **文件自足性**：報告引用嘅 `docs/ac/M00-US-003.md`、`docs/system-design.md`、`docs/backlog.md`、`01/02/04/05` 同系列檔案 —— **全部真實存在**；repo 內 `crates/**`、`docs/**`、`openapi/**` 引用路徑 **100% 存在**；冇叫讀者去睇一份唔存在嘅文件 ✅
- **手冊示例值**（HKD、`olt.example.internal`、`陳大文`、`GT-001`）全部明示為示範 ✅

---

## 9. 問題清單

### MEDIUM-1 — 報價「檔次上限」與人天公式自相矛盾（`04-effort-estimate.md` §4）｜**報價前必須修**

檔次表聲稱「全部須滿足，否則升檔」，但用該檔次自己宣稱嘅**上限輸入**代公式，出嘅人天**超出該檔次自己報嘅區間**：

| 檔次 | 檔次自己宣告嘅上限輸入 | 依 §3 公式算出 PD_raw | 依 contingency 換算 PD_quote | 檔次報嘅人天 | 差距 |
|---|---|---|---|---|---|
| 細 | T=8,F=250,C=1,K=30,r=.05,Q=2,P=3,J=1,R=1,E=0 | **24.0** | 24.0×1.2 = **28.8** | 22–30 | ✅ 一致 |
| 中 | T=16,F=500,C=4,K=80,r=.15,Q=10,P=7,J=6,R=2,E=1 | **65.6** | 65.6×1.25 = **82.0** | 45–70 | ❌ **超出 12 人天** |
| 大 | T=30,F=1000,C=10,K=200,r=.30,Q=50,P=15,J=25,R=3,E=3 | **174.0** | 174.0×1.30 = **226.2** | 110–175 | ❌ **超出 51 人天** |

即：一個**完全符合「中」檔所有邊界**嘅個案，公式會算出 82 人天，但「中」檔只報 45–70 —— 銷售／交付團隊按檔次報價會**報低咗**（少報 12 人天，中檔單價 8,000–12,000 HKD → 少收 HKD 96,000–144,000）；「大」檔差距更大（少報 51 人天 → HKD 408,000–612,000）。§4.1 嘅示例個案（T=14,F=450,…）計出 53.0 raw 落喺「中」檔帶內，**所以示例睇落冇問題，但邊界值爆咗**。

**可執行修正方向（揀一個）**：
- (a) 把「中」／「大」檔嘅**宣稱上限**改到公式最大值仍落在報價區間內 —— 例如「中」把 `J` 上限由 6 降到 4、`C` 由 4 降到 3（重算 ≤56 raw）；或把「中」報價帶改為 45–85、「大」改為 110–230；**或**
- (b) 明確寫低「檔次上界係**目標區間**、唔係**保證上限**；任何一項變數超標即另做 solution design」，並喺表底加一句「PD_raw 依 §3 公式計算為準，檔次區間只係報價參考」—— 把優先權明確交返公式。

（我建議 (b)＋將「中／大」上限重算一次，因為 (a) 收窄上限會令「升檔」門檻變嚴，可能唔符合作者原意。）

### LOW-1 — 引用行號輕微偏移（多處，方向一致；**唔影響任何結論**）

| 報告引用 | 實際位置 | 影響 |
|---|---|---|
| `csv_io.rs:8` 用於「每欄 64KiB 上限」 | `MAX_FIELD_BYTES` 在 **:9**（:8 係 `MAX_IMPORT_ROWS`）；同一文件 03 §5.1 寫 `csv_io.rs:8-9` 反而正確 | 無（限值本身正確） |
| `lt-inventory/…/repository.rs:370-380` 用於「已有任何流水就不能 opening」 | `if existing != 0` 判定在 **:381-383**（:373-380 只係 count query 開頭） | 無 |
| `import_export.rs:474-510` 用於「匯入查重」 | duplicate 判定在 **:532-539**（:508-513 係 codes 收集） | 無 |
| `import_export.rs:1275-1296` 用於 `X-Total-Count`／`X-Page` 標頭 | 標頭實際寫出在 **:980-990**；:1275-1296 係 docstring（內文確有提及該三個標頭） | 無（事實正確） |
| `import_export.rs:941-956` 用於 opening 範本四欄 | header 實際在 **:927-931** | 無 |
| `import_export.rs:933-956` 用於 clients 範本 | client template headers 實際在 **:915-926** | 無 |
| `csv_io.rs:47-58,193-195` 用於「官方匯出為 UTF-8 without BOM」 | parse 端 BOM strip 在 :56；**export 端 `render_csv` 在 :207-226**（實測確認無 BOM） | 無（事實正確） |

### LOW-2 — custom 目錄計數未披露 13 個 symlink（`05-evidence-and-limits.md` §1.1、§3.5）

`find -type d`（唔跟 symlink）= **66 個實目錄**，但 `application/views/custom` 另有 **13 個 symlink 別名**（`goldtouchtest→goldtouch`、`chongan→clinic`、`purezone_test→purezone`、`fablongva_test→fablongva`、`thepureenergyhk→thepureenergymo`、`sengfa→poison_wholesale`、`test_smarthome→smarthome`、`davidaasm→babyinthehouse`、`macau_dsama→game`、`webglgame→game`、`macauin→donation`、`kuongfuhong26→kuongfuhong`、`cheemo→filemanager_demo`），entry 總數 **79**。
→ 報告嘅「66」對其所用指令而言**正確**，而且 79 仍然 < 文檔聲稱嘅「80+」，所以**結論不變**；但 04 嘅報價變數 `C`（「實際要分析嘅 custom 目錄數」）嘅量度基礎有歧義。
**修正方向**：補一句「66 個實目錄 ＋ 13 個指向既有目錄嘅 symlink（別名／測試視圖），共 79 個 entry；C 應按實目錄計」。

### LOW-3 — `mapping.json` 同 `01-field-mapping.md` 對 `stock_entry.id/code` 嘅類型標籤粒度不一

01 §6 把 header `id`/`code`、item `id`/`stock_entry_id` 歸為「**轉換（概念）**」；`mapping.json` 對呢 4 個 entry 用 `kind=archive`（其 `notes` 另述「概念上可作 reference crosswalk」）。05 已聲明「規則說明以本文件為準」，屬粒度差異而非矛盾；但**機械讀 `mapping.json` 嘅下游會讀到 `archive` 而唔係「轉換（概念）」**。
**修正方向**：統一兩邊術語（例如 mapping.json 對呢 4 個 entry 加 `notes` 關鍵字或喺 05 加一個「kind 粒度說明」小節）。

### LOW-4 — `po_man_price` 嘅建議 CF label「入貨人工價格」屬推斷

view `modal_add_item_tpl.php:140` 嘅 label 實為「**人工價格**」（`man_price` 嗰個係「銷售人工價格」）；「入貨」係由 `po_` 前綴推斷而來。報告已明確標示 payload 係「提議，需客戶簽認」，影響有限。

### INFO-1 — 整體觀察

引用真確度**遠高於一般 spike 交付**（479 條 old_evidence 全量命中、openapi 16 個行號全中、479 欄數獨立重算完全一致），文件間互相引用一致、限制寫得克制而具體。真正需要動手的只有 MEDIUM-1（報價表兩段數字對唔上）同 4 條 LOW（全部屬行號偏移／披露不足，**唔改變任何結論**）。

---

## 10. Gate 4 / Gate 4.5 對帳

### Gate 4（品質審核）

- checker 回傳原文：**見本檔 §1–§8（全部逐項附實測行號／實測數字）**。
- playwright-cli E2E：**不適用** —— 本任務為研究／文件交付物，無 UI 改動（05 §5.11 亦已聲明本任務只改文件、未跑 cargo/npm）。依 `dav-reviewer/gates.md` 豁免條款：「無 UI 故不適用」。
- 品質 verdict：**PASS（附 MEDIUM-1 待修）**。

### Gate 4.5（需求對帳）

| R-ID / DoD | 覆蓋 | 交付物位置 | 判定 |
|---|---|---|---|
| DoD-1（8 表 → 新 Schema 欄位映射表） | 8/8 表、307 欄全部有決策；另加 5 表 | `01-field-mapping.md` §2–§10、`mapping.json` | ✅ 100% |
| DoD-2（髒資料／多態／行業 CF → CF 清洗規則） | R01–R10＋多態七類白名單＋goldtouch/clinic Schema payload | `02-cleaning-rules.md` §2–§3 | ✅ 100% |
| DoD-3a（標準交付手冊） | 8 階段＋回滾＋完成定義，25 個端點全部真實 | `03-migration-handbook.md` | ✅ 100% |
| DoD-3b（報價／人天模型） | 10 個可量度變數、3 檔、風險 10 條、不包 8 條、可覆算示例 | `04-effort-estimate.md` | ✅ 覆蓋（**MEDIUM-1 內部數字矛盾待修**） |
| 業務規則（不破壞新核心乾淨度） | opening 只走 `opening_balance`、禁止直接寫 balance/journal、一次一 pair、不可 backdate | 01 §5／§9／§10、03 §7.3／§11 | ✅ 100% |
| 驗收方式（欄位映射＋遷移評估報告） | 5 份 Markdown ＋ 1 份 mapping.json | `reports/spike-502/` | ✅ 100% |

**需求對帳覆蓋率：100%（5/5 R-ID／DoD 有實質覆蓋）。**

---

## 11. 剩餘限制（本次審核本身）

1. 本次**未**跑 `cargo test`／`npm`（依任務指示，屬研究交付物；亦不需要）。
2. 本次**未**連線 legacy MySQL —— 所有舊側結論都係「code 讀出嚟嘅」，與 spike worker 同一限制；報告已如實聲明。
3. 舊側核實係**抽樣＋mapping.json 全量程式化比對**，唔係逐個 237 個 model 全文讀。
4. 新側核實讀嘅係**權威來源**（`crates/*/migrations/*.sql`、`crates/*/src/**`、`openapi/openapi.json`），**未**起新系統實測任何 HTTP 行為 —— 手冊嘅 curl 例子「語法／參數／schema」已核，但「實際回應」未跑過。
5. 報價檔次一致性（MEDIUM-1）係我依 04 自己寫嘅公式重算，唔係作者口徑；若作者對 `r`／`Q` 有「不可同時取上限」之類未寫明嘅互斥假設，差距會收窄 —— 但**該假設喺文件內並無聲明**，所以喺現有文字下差距成立。
6. 本 worktree 嘅 `reports/spike-502/**` 與 `spike-502` worktree byte-identical；即**本次審核無對被審檔案做任何改動**（唯一寫出係 `reports/spike-502-review.md`）。

---

**審核結論：PASS（succeeded）。** 引用真確性抽樣與全量程式化覆核均無實質錯誤；DoD-1／2／3 實質覆蓋；手冊端點 100% 真實存在；限制如實且有具體例子；無越界。**唯一須跟進嘅實質問題係 MEDIUM-1（報價檔次上限與公式矛盾），建議喺對外報價前修正或明確聲明「公式優先」。**
