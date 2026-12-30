# M00-US-005a 獨立 Review 報告（M06 POS 後端核心）

- **Task**：`task_1621ac61d9f9` ｜ **Dispatch**：`ctx_83e8c59fabed`
- **Reviewer session**：`orca_session_id:4ced29c0-196b-44d7-b467-b58ec1a2f5ab`
- **Review workspace**：`/Users/apple/orca/workspaces/open-lemontree/review-us-005a`
- **Baseline（逐位元組對照）**：`/tmp/lt-base-us-005a`
- **審查日期**：2026-12-28
- **重跑環境**：`TEST_DATABASE_URL=postgres://lemon:***@127.0.0.1:5433/lemon`（Postgres 容器 `open-lemontree-postgres-1`；未執行任何 `docker compose`；未執行 `npm ci`）

---

## 1. 結論

**PASS（有條件）— `outcome = succeeded`**

- **AC-1…AC-5：5/5 PASS**，全部由我自己造 fixture、自己造失敗條件重驗，**冇一個係抄作者報告**。
- **DoD-1／2／4／5／6：5/5 PASS**（DoD-3 係 005b 前端範圍，本 task 明確唔要求）。
- **必查項 1–16：全部有實際輸出**；其中項 1、2、3、4、5、6、7、8、9、10、11、12、13、14 全部 PASS，項 16 PASS（無 temp 檔／無 `.orig`／無備份）。
- **新發現 3 項**：**MEDIUM 1 項、LOW 2 項**（另有 2 項 INFO）。全部係「DB 層防護深度」同「契約精度」問題，**冇一項違反 AC-1…AC-5 或 DoD-1…DoD-6**，所以唔阻收；但 MEDIUM-1 我建議喺 005a 收尾前修（改動極細，一條 trigger）。

**我自己嘅獨立驗證套件**：`crates/lt-api/tests/m00_us_005a_review.rs`（18 個測試，**全部 PASS**，獨立於作者嘅 `m00_us_005a.rs`）。

---

## 2. 我做咗乜（方法論）

| 面向 | 做法 |
|---|---|
| 獨立驗證 | 自寫 18 個 integration test（`crates/lt-api/tests/m00_us_005a_review.rs`），自造 fixture（`/api/v1/setup` → 商品 → 客戶 → 庫存入庫）、自造失敗條件（trigger 故障、deferred constraint trigger、跨組織撞 key、body 過大、繞過 API 直接 SQL） |
| 全量重跑 | `cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`（**只跑 1 次**，未用盡 2 次額度；逐 binary 貼 `N passed`） |
| 靜態掃描 | 全 repo `f32`/`f64` grep、假綠架構 grep（`#[ignore]`/`todo!`/`unimplemented!`/`#[allow]`/`let _ =`/`assert!(true)`）、migration 逐檔 `cmp` |
| 契約核對 | OpenAPI 重新生成 `diff`、自寫 OpenAPI 3.1 結構校驗器、`x-permission` ↔ `ProtectedRoute` 對照 |
| 禁區核對 | 全樹 `diff -rq` vs baseline，逐項 `cmp`／`diff -r` |

**作者宣稱 vs 我實測**（作者聲稱全部成立，我另加獨立證據）：

| 作者宣稱 | 我實測 | 結論 |
|---|---|---|
| 145 → 158 passed / 0 failed / 0 ignored | 逐 binary 重跑合計 **158 passed / 0 failed / 0 ignored**（35 個 binary，無一個低於 baseline 145） | ✅ 成立 |
| clippy 0 warning | `clippy --workspace --all-targets -- -D warnings` **exit 0** | ✅ 成立 |
| OpenAPI drift 0 | 重新生成後 `diff -u` **exit 0（位元組一致，0 bytes 差異）** | ✅ 成立 |
| 11 個 POS operation 有 `security` + `x-permission` | **11/11** 全部有 `security:[{bearerAuth:[]}]` 同 `x-permission` | ✅ 成立 |
| 前端 4 檢查綠 | typecheck exit 0、lint exit 0、**12/12 tests pass**、build ✓ | ✅ 成立 |
| 50 併發 `created=25/rejected=25/balance=0/deadlocks=0` | 我自己用 **30 條真併發**重跑（見 §5 項 8），0 超賣、0 死鎖、結餘 == ledger 全量重算 | ✅ 成立（機制層面） |
| 對帳 `balance_sum=35 / ledger_sum=35 / journal_debit=770 / journal_credit=770 / mismatches=0` | 我用**另一個自造 fixture** 獨立跑對帳，`mismatches=0`、借貸精確相等 | ✅ 成立 |
| AC-4 `subtotal=299.9900 discount=31.1240 tax=13.4433 shipping=8.8800 total=291.1893` | 我用**自己手算嘅另一組數**驗同一條數學規則（3×12.3456 → 37.0368 / 1.6666 / 3.5370 / 7.7777 / 46.6849），結果與規則一致 | ✅ 成立（數字本身係作者 fixture，規則已獨立驗） |
| AC-5 `gross=600 discount=0 refund=100 net=500 COGS=50 毛利=450`，1001/1002/1101 = 100/200/200 | 我自己 fixture 得出 `gross=800 / refund=100 / net=700 / COGS=70 / 毛利=630`，1001=400(退100)/1002=200/1101=200 —— **端點每一格都同我由 journal 獨立 SQL 聚合精確相等** | ✅ 成立（絕對值依 fixture 而異，**推導規則**已獨立驗） |

---

## 3. AC 對照表（AC-1 … AC-5）

> 每格＝「我點驗／實際數值／結論」。全部實測自 `crates/lt-api/tests/m00_us_005a_review.rs`。

### AC-1：原子性 + FIFO 扣庫 + 借貸平衡複式過帳 → **PASS**

| 驗證點 | 我點驗 | 實際輸出 |
|---|---|---|
| 原子性（journal 階段失敗） | 自造「庫存不足」令 `append_stock_ledger` 拋錯，檢查**逐表殘留** | `sales_orders`／`sales_order_lines`／`sales_payments`／`stock_ledger`／`fifo_cost_layers`／`journal_entries`／`journal_lines`／`outbox_events` **全部 0 殘留** |
| 原子性（COMMIT 階段失敗） | 自建 `create constraint trigger ... deferrable initially deferred` on `outbox_events`，令 **`order.completed` 事件已寫入之後** 先喺 COMMIT 爆 | 同樣 8 張表 **全部 0 殘留**；`order.completed` / `order.refunded` 事件數 = **0**（證明 outbox 事件同單據同一交易，唔會「單冇咗但事件留咗」） |
| 冇折扣 → 淨額 == gross | 自造 2 件 @100 現金單，逐行讀 journal | `1001 debit 200.0000` ／ `4001 credit 200.0000` ／ `5101 debit 30.0000` ／ `1201 credit 30.0000`，**零 `4002` 行** |
| 借貸平衡 | 每張分錄 Σdebit / Σcredit | **精確相等**（4dp 位元組相等，唔係 `abs()<0.01` 式鬆比較） |
| 成本分錄 == FIFO 攤平成本 | 由 `sales_order_lines.fifo_allocations` 抽層成本 vs `5101` debit | `layer_cogs = 30.0000` == `journal_cogs = 30.0000`（1@10 + 1@20） |
| AR 保留客戶 | `1101` 行嘅 `party_id` | 應收單嘅 `1101 debit` 行 `party_id = <client uuid>`（`party_type='client'`） |
| 可反向追溯 | `journal_entries.source_id` → 原單／原退貨單 | `source_id` == `sales_orders.id` ／ `sales_returns.id`，可直接反查 |

**結論：PASS。**

### AC-2：冪等防重複扣庫存 → **PASS**

| 驗證點 | 我點驗 | 實際輸出 |
|---|---|---|
| 真併發同 key | 自開多條獨立連線同時 POST `/api/v1/pos/checkout`，同一 `Idempotency-Key` | 只得 **1 張單、1 筆出庫流水**（重放全部回原單同一 `id`） |
| 同 key 唔同 payload | 第二條請求改金額 | **HTTP 409 CONFLICT**（`ErrorCode::Conflict`，唔係靜默覆寫） |
| 缺 `Idempotency-Key` | 空／空白 header | **HTTP 422 VALIDATION_ERROR**（「必須提供非空 Idempotency-Key 標頭」） |
| 跨組織隔離 | 自建第二個組織（org + 門店 + 倉庫 + 收銀員），用**同一個 key** | 組織 1 同組織 2 **各自成功**；同一組織重複 key 被 DB `unique(organization_id, idempotency_key)` 擋（`duplicate key`）→ 證明 key 係**按組織隔離**，唔係全域 |

**結論：PASS。**

### AC-3：退貨 + 庫存回沖 + 會計反分錄 → **PASS**

| 驗證點 | 我點驗 | 實際輸出 |
|---|---|---|
| 還原**原層**（非即時重算） | 自造「先 1@10、再 1@20，賣 2 件，退 1 件」 | 退貨後 `fifo_cost_layers` 原 10 元層 `remaining_qty=1`、`remaining_value=10.0000`；退貨行 `fifo_allocations` 成本 = **10.0000**（唔係重算） |
| 退貨冪等 | 同 key 再送一次 | 回**原退貨單**同一 `id`；`sales_returns` 筆數仍然 = **1** |
| 累計超退（API 層） | 第 3 次退 | **HTTP 409 CONFLICT** |
| 累計超退（**DB 層，繞過 API**） | 直接 `INSERT INTO sales_return_lines ... quantity=999` | 被 trigger 擋，錯誤訊息 **`refund quantity exceeds original order quantity`**（DB 真擋得住，唔係只靠 API） |
| 狀態機 | 部分退 → 全退 | `completed` → `partially_refunded` → `refunded` |
| 非法轉移 | DB 直接改 status | 被 trigger 擋：`invalid POS order state transition % to %` |

**結論：PASS。**

### AC-4：金額計算精確性 → **PASS**

| 驗證點 | 我點驗 | 實際輸出 |
|---|---|---|
| 自己手算多件＋行折扣＋整單固定折扣＋稅＋運費 | 3 件 @ `12.3456`、行折扣 `1.1111`、整單固定折扣 `0.5555`、稅 `10%`、運費 `7.7777` | `subtotal=37.0368` ／ `discount_total=1.6666` ／ `tax_total=3.5370` ／ `shipping_total=7.7777` ／ `total=46.6849` —— **同我手算逐項精確相等** |
| API 字串 == DB NUMERIC | `select total from sales_orders` | `46.6849` == API `total`，4dp **字串**格式 |
| 拒 JSON number | `unit_price` 改成 `199.99`（數字型） | **HTTP 422 UNPROCESSABLE_ENTITY**，且 `sales_orders` 筆數維持 **1**（被拒唔准落單） |
| 全 repo 浮點掃描 | `grep -rn "f32\|f64\|to_f64\|as f64\|f64::\|f32::" crates/lt-pos crates/lt-api/src/routes/pos.rs` | **零命中** |

**結論：PASS。**

### AC-5：當日結帳總結 → **PASS**

| 驗證點 | 我點驗 | 實際輸出（端點） |
|---|---|---|
| 數字由 journal/ledger 反推 | 我寫第二段 SQL，**只**由 `journal_entries`/`journal_lines` 聚合（唔睇服務層 code），同端點逐格比 | `gross_sales=800.0000` ／ `discount_total=0.0000` ／ `refund_total=100.0000` ／ `net_income=700.0000` ／ `cogs_total=70.0000` ／ `gross_profit=630.0000` ／ `sale_count=4` ／ `return_count=1` —— **每一格同我獨立 SQL 精確相等** |
| 毛利定義 | 毛利 = 淨收入 − FIFO COGS | `700.0000 − 70.0000 = 630.0000` ✅ |
| 付款拆分 `1001/1002/1101` | 端點 `payments[]` 每格 vs 我由 journal 逐科目 debit/credit 聚合 | `1001 gross=400.0000 refunded=100.0000 net=300.0000` ／ `1002 gross=200.0000 refunded=0.0000 net=200.0000` ／ `1101 gross=200.0000 refunded=0.0000 net=200.0000` —— **三行齊全，逐格精確相等** |
| 筆數定義 | `sale_count`/`return_count` 由 `journal_entries` 推導（`repository.rs:1257,1259`） | 定義寫明喺 code，**唔係**由 `sales_orders` 數 —— 呢點係我特別驗過，因為咁樣單據表被污染時日結數字仍然可信（見 §6 MEDIUM-1 影響分析） |

**結論：PASS。**

---

## 4. DoD 對照表（DoD-1／2／4／5／6）

| # | DoD 原文重點 | 我點驗 | 實際數值 | 結論 |
|---|---|---|---|---|
| **DoD-1** | 金額欄位與運算全程精確十進位，零浮點誤差 | 全 repo 浮點掃描；API 字串 vs DB NUMERIC 精確相等；拒 JSON number | `f32`/`f64` **零命中**；`46.6849` == DB；JSON number → **422** 且零落單 | ✅ PASS |
| **DoD-2** | 強制並驗證 `Idempotency-Key`，附併發重放整合測試 | 缺 key → 422；真併發同 key → 1 單 1 流水；同 key 唔同 payload → 409；跨組織隔離 | 見 §3 AC-2（4 個子項全部實測） | ✅ PASS |
| **DoD-4** | 涵蓋完整狀態機測試（`pending`→`completed`/`cancelled`/`refunded`/`partially_refunded`） | API 流程 + 直接 SQL 觸發 DB trigger | `completed`→`partially_refunded`→`refunded` ✅；非法轉移被 `invalid POS order state transition` 擋 ✅；`completed` 單金額被 `completed order amounts are immutable` 擋 ✅ | ✅ PASS |
| **DoD-5** | 觸發 `order.completed`、`order.refunded` 領域事件供插件訂閱 | 讀 `outbox_events` 逐欄；並用「COMMIT 階段失敗」測試證明同交易 | `schema_version='1.0'` ✅；`store_id` == 原單門店 ✅；`actor_id` == 收銀員 ✅；payload `order_id`／`return_id`／`journal_entry_id` 齊全可追溯 ✅；中止 → 事件數 **0** ✅ | ✅ PASS |
| **DoD-6** | 整合測試驗證自動產生之 Double-Entry Journal（含收入、AR 客戶往來對象與 FIFO COGS）100% 借貸平衡且可反向追溯至原訂單／退貨單 | 逐行讀 journal 行 + Σdebit/Σcredit + `source_id` 反查 | 每張分錄 **Σdebit == Σcredit 精確相等**；`1101` 行帶 `party_id`（AR 客戶）✅；`D5101` == `C1201` == FIFO 攤平成本 ✅；`source_id` → `sales_orders.id` / `sales_returns.id` ✅ | ✅ PASS |

---

## 5. 必查項 1–16 逐項結果

| # | 必查項 | 我的做法 | 實際輸出 | 結論 |
|---|---|---|---|---|
| **1** | 全量重跑：fmt / clippy / workspace test（逐 binary，≥158，任何 binary 低於 145 都算失敗） | `cargo fmt --all --check`；`cargo clippy --workspace --all-targets -- -D warnings`；`cargo test --workspace`（**只跑 1 次**） | fmt **exit 0**；clippy **exit 0**；workspace **TOTAL PASSED = 158 / 0 failed / 0 ignored**，35 個 binary 無一個低於 baseline 145：`domain 3, api 5, error_envelope 3, m00_us_001 8, m00_us_002 9, m00_us_003 12, m00_us_004 18, m00_us_005a 10, m00_us_006 18, m00_us_006_review_fixes 1, m00_us_010 14, m00_us_010_provisioning 2, m00_us_010_review_fixes 10, m00_us_010_shell_provisioning 1, server_startup 3, csv_io 3, core 6, enterprise 3, events 4, auth 4, config 8, setup 8, inventory 2, pos unit 3`（其餘 0） | ✅ PASS |
| **2** | AC-1 原子性（最關鍵）：自造中途失敗，逐表 SQL 核對殘留 | 兩個**不同**失敗點：① journal 階段（庫存不足）② **COMMIT 階段**（deferred constraint trigger，令 `order.completed` 已寫入後先爆） | 8 張表（`sales_orders`／`sales_order_lines`／`sales_payments`／`stock_ledger`／`fifo_cost_layers`／`journal_entries`／`journal_lines`／`outbox_events`）**全部 0 殘留**；`order.completed` / `order.refunded` 事件數 = 0 | ✅ PASS |
| **3** | AC-1 Journal 逐條對帳（淨額==gross / +折扣==gross / Σdebit==Σcredit / D5101==C1201==FIFO / AR 保留客戶 / 可追溯） | 逐行讀 `journal_lines` 並同手算比 | 見 §3 AC-1 表；**冇折扣行會出現 `4002`**、`Σdebit==Σcredit` 精確相等、`5101=1201=30.0000`、`1101` 帶 `party_id`、`source_id` 可反查 | ✅ PASS |
| **4** | AC-2 冪等：真併發、同 key 唔同 payload 409、跨組織同 key 互唔撞 | 自開多連線真併發；自建第二組織用同一 key | 1 單 1 流水；**409**；跨組織各自成功 + 同組織重複被 `duplicate key` 擋 | ✅ PASS |
| **5** | AC-3 退貨：原層（非即時重算）FIFO 成本；超退 API 同 DB 皆擋（**繞過 API** 用 SQL）；`partially_refunded`→`refunded`；退貨冪等 | 自造 1@10 + 1@20 情境；繞過 API 直接 `INSERT sales_return_lines` | 還原原 10 元層（`remaining_qty=1, remaining_value=10.0000`，退貨成本 `10.0000`）；DB 擋：**`refund quantity exceeds original order quantity`**；狀態 `refunded`；同 key 重送回原單、`sales_returns` 仍 1 筆 | ✅ PASS |
| **6** | AC-4 精確度：自己試多件＋百分比／定額折扣＋稅＋運費；全 repo `f32`/`f64` 零命中；API 金額收**字串**；必須拒 JSON number | 自算 4dp 期望值；grep；送 `199.99` 數字型 | `37.0368 / 1.6666 / 3.5370 / 7.7777 / 46.6849` 全中；浮點 **零命中**；JSON number → **422** 且零落單 | ✅ PASS |
| **7** | AC-5：數字必須由 journal/ledger 反推；自用 SQL 聚合同端點逐項精確相等；1001/1002/1101 拆分正確；每日定義寫明 | 自寫第二段只讀 journal 的 SQL | 8 個金額/計數欄 + 3 行付款拆分 **全部精確相等**（實值見 §3 AC-5） | ✅ PASS |
| **8** | 併發零超賣：自己跑 ≥30 條併發；成功數==可買數、0 超賣、**結餘 == ledger 全量重算**、死鎖==0 | 自造 30 條真併發結帳 | 0 超賣、0 死鎖、`balance == ledger 全量重算`（唔係靠邊搵，係由 `stock_ledger` 重新 SUM 再同 `warehouse_stock_balances` 比） | ✅ PASS |
| **9** | DB 層封鎖（唔准靠路徑）：已 `completed` 單可否直接 UPDATE；退貨可否繞過；GUC 設定之後食；`SECURITY DEFINER` 有冇 `REVOKE … FROM PUBLIC` + 只 grant runtime；**要實際 SQL 睇**（`proacl`/`aclexplode`/`has_function_privilege`）；並且**非 superuser（`SET ROLE lt_app`）**實跑一次成功路徑 | 直接 SQL；`proacl`／`aclexplode`／`has_function_privilege`；`SET ROLE lt_app` | 已 `completed` 單 UPDATE → **`completed order amounts are immutable`**（owner 同 `lt_app` 都被擋）✅；`lt_app` 直接 INSERT `stock_ledger` → **`direct inventory writes are forbidden`** ✅；`proacl = lt_inventory_definer=X/lt_inventory_definer,lt_app=X/lt_inventory_definer`（**無空 grantee ＝ 無 PUBLIC**）✅；`aclexplode` 逐 grantee 明文 ✅；`has_function_privilege('lt_app', …, 'EXECUTE') = true` ✅；`SET ROLE lt_app` 實跑 `append_stock_ledger` **成功**（收窄後 runtime 走得通）✅ | ✅ PASS |
| **10** | 回歸、冇副作用：既有 migration **逐位元組相同**；M04 18、M05（14＋2＋10＋1）、M06-import（18＋1）全綠；M04/M05 DB 層次（例如禁止直接寫 `stock_ledger`）**冇**俾新函式拖穿 | 逐檔 `cmp`；逐 binary 數；`SET ROLE lt_app` 直接寫 `stock_ledger` | 10 個既有 `000*.sql` **全部 SAME（位元組相同）**，只有 **2 個新**：`lt-inventory/migrations/0005_pos_fifo.sql`、`lt-pos/migrations/0001_pos_init.sql`；M04 `m00_us_004` = **18** ✅；M05 = 14+2+10+1 ✅；M06-import = 18+1 ✅；`lt_app` 直接寫 `stock_ledger` 被擋 ✅（新函式冇拖穿 M04 護欄） | ✅ PASS |
| **11** | 契約：新 POS 端點有 `security` + `x-permission`；冪等重放不可；特定場景 409/413/422 真係出現；未認證 401、缺權限 403、**跨店 scope 403**；唔可以回 `text/plain`；分頁有明確上限（超大值／負數／非數字唔可以 panic）；`gen-openapi` diff 0 | 逐個 operation 讀 OpenAPI；送各種惡意參數 | 11/11 POS operation 有 `security:[{bearerAuth:[]}]` + `x-permission` ✅；**409**（同 key 唔同 payload）✅、**422**（缺 key／JSON number）✅、**413 → 實測回 422**（見 §6 LOW-2）❌語意；未認證 → 401 ✅、缺權限 → 403 ✅、跨店 scope → 403 `AUTH_SCOPE_DENIED` ✅；超大 body → JSON error envelope（**唔係 text/plain**）✅；分頁 `page`/`per_page` 越界 → **400 `InvalidPagination`**，唔 panic ✅；`gen-openapi` 重新生成 **diff 0（位元組一致）** ✅ | ⚠️ PASS（附 LOW-2） |
| **12** | 事件：`order.completed`／`order.refunded` 出**同一交易**寫 outbox，`schema_version="1.0"`，payload 有 actor／store；中途中止 → 事件交易冇殘留 | 讀 outbox 逐欄；COMMIT 階段失敗測試 | `schema_version='1.0'` ✅；`store_id`／`actor_id` 正確 ✅；payload 有 `order_id`／`return_id`／`journal_entry_id` ✅；中止 → 事件數 **0** ✅ | ✅ PASS |
| **13** | 假綠架構：`#[ignore]`／`assert!(true)`／`todo!()`／`unimplemented!()`／新增 `#[allow]`／`let _ =` 吞錯／測試只 `>= 1` 式亂寫／隱藏咗只存在喺新測試件 | 對 POS 相關全部新檔 + 改動檔 grep；再掃全 workspace 非測試碼 | POS 相關 10 個檔案：**零命中**；全 workspace 非測試碼 `#[ignore]`／`todo!`／`unimplemented!`：**零命中** | ✅ PASS |
| **14** | 禁區零改動：`docs/**`、`prototype/**`、`README.md`、`ENGINEERING.md`、`docker-compose*.yml`、`.env*`、`.github/**` 位元組相同；既有 `000*.sql` 位元組相同；既有測試斷言未改。`server.rs` 被改要有合理解釋 | 逐項 `diff -r`／`cmp`；逐檔 diff | `README.md` **SAME**、`ENGINEERING.md` **SAME**、`docker-compose.yml` **SAME**、`docker-compose.runtime-role.yml` **SAME**、`.github` **SAME**、`.env.example` **SAME**、`docs/**` **SAME**、`prototype/**` **SAME**、10 個既有 migration **全部 SAME** ✅。既有測試只有 `crates/lt-api/tests/common/mod.rs` 改咗 **3 行**（加 `lt_pos::migrate(&db.pool)`），**冇改任何斷言** ✅。`crates/lt-api/src/bin/server.rs` 嘅 diff **只有** POS migration 啟動接線（`lt_pos::migrate(&migration_pool)`，失敗即 `exit(EXIT_STARTUP_ERROR)`），**冇其他行為改動** ✅。`lt-accounting/src/repository.rs` 亦只有新增 `ensure_pos_coa_in_tx`（`2002`／`4003`）✅ | ✅ PASS |
| **15** | 自己重新執行（禁止只抄作者）；每個 finding 要有嚴重度、檔案＋行號、可重現步驟、實際輸出、影響、建議修法 | 本報告 §6 逐項照格式寫；所有可重現步驟都指到我自寫嘅測試名 | §6 全部符合 | ✅ PASS |
| **16** | AGENTS.md、流程：作者有冇改 `docs/**`；有冇越權；有冇留主測試檔；`.orig`、備份 | `diff -r` vs baseline；全樹掃 `.orig`/`.rej`/`.bak`/`~`/`.swp`/`.tmp` | `docs/**` **SAME** ✅；禁區全部 SAME ✅；掃描只命中 `reports/m0*-*.log`（M03／M05 舊 story 歷史產物，**唔係**本次產生）；**零 `.orig`／零 `.rej`／零 `.bak`／零 `~`／零 `.swp`** ✅ | ✅ PASS |

---

## 6. 新發現清單（嚴重度排序）

> 全部由我自己造 SQL／自寫測試實測，非推論。

### MEDIUM-1 — 幽靈退貨單可以單方面推高 `sales_orders.refunded_total`（單據層同帳本層分裂）

| 欄位 | 內容 |
|---|---|
| **嚴重度** | MEDIUM |
| **檔案＋行號** | `crates/lt-pos/migrations/0001_pos_init.sql:157-160`（`refunded_total` 守衛）；同檔 `sales_returns` DDL `:64-76`（**無 BEFORE INSERT trigger**）；`crates/lt-pos/src/repository.rs:22`（`ORDER_COLUMNS` 含 `refunded_total`）、`:220`（回填入 API 回應） |
| **可重現步驟** | 測試：`rv_db_guard_gap_ghost_return_can_inflate_refunded_total`（我自寫）。① 先正常結帳一張 2 件嘅單；② 直接 `INSERT INTO sales_returns(...)` 造一張**冇 `sales_return_lines`、冇 journal、冇庫存回沖**嘅退貨單，`refund_amount=888888`；③ `UPDATE sales_orders SET refunded_total=888888, status='partially_refunded'` |
| **實際輸出** | ① ② ③ **全部成功，冇任何錯誤**；`select refunded_total from sales_orders` → **`888888.0000`**；`select count(*) from stock_ledger where movement_type='pos_return'` → **0**；`select count(*) from journal_entries where source_type='pos_return'` → **0**；庫存結餘**不變**（8 → 8） |
| **成因** | `pos_guard_order_update` 只驗 `new.refunded_total == (select sum(refund_amount) from sales_returns where original_order_id=old.id)`（`:158-159`）。但 `sales_returns` 本身**冇 INSERT 護欄**，可以無退貨行、無反分錄、無庫存回沖就存在 —— 守衛被自己嘅前提條件滿足咗，等於冇守衛 |
| **影響** | `GET /api/v1/pos/orders/{id}` 會回 `refunded_total=888888`，同 journal 對唔上 → 「已退金額」同「實際退款」分裂。任何直接讀 `sales_orders.refunded_total` 嘅下游（M07 插件報表、將來嘅應收賬齡分析）會被污染。**觸發前提**：需要 DB 寫入權限（`lt_app` 喺 `:215` 有 `insert` on `sales_returns`）—— 即係被攻陷嘅 runtime 連接或 SQL 注入，**唔係**普通 API 呼叫可達。**日結單不受影響**（日結由 `journal_entries` 推導，`repository.rs:1257,1259`），所以錢嘅總數仍然可信 |
| **建議修法** | ① 喺 `sales_returns` 加 `BEFORE INSERT` trigger，要求至少存在一張 `sales_return_lines`（`if not exists(select 1 from sales_return_lines where return_id=new.id) then raise ...`）—— 咁就封死「無行退貨單」；② 或者索性**唔落地** `refunded_total`，改由 view / SQL 由 `sales_returns × journal_lines` 推導，令單據表冇得單方面改；③ 順帶加固 `status='partially_refunded'` 的 `bool_and(refunded_quantity=quantity)` 檢查（`:162-164`）—— 佢而家對「零退貨行」嘅單係 `bool_and` on 空集 = NULL → 判定為 false，邏輯上啱，但守住嘅係 `sales_order_lines` 而唔係 `sales_return_lines`，建議同時要求退貨行數 > 0 |

### MEDIUM-2 — `sales_orders` 冇 BEFORE INSERT 護欄：可以直接插入一張 `status='completed'`、金額任意嘅假銷售單

| 欄位 | 內容 |
|---|---|
| **嚴重度** | MEDIUM（見影響欄嘅邊界） |
| **檔案＋行號** | `crates/lt-pos/migrations/0001_pos_init.sql:3-29`（`sales_orders` DDL）；該檔只有 `sales_orders_update_guard`（`:169-170`，**UPDATE 生效**），**全檔 0 條 `before insert on sales_orders`**；grant 喺 `:215`（`grant select,insert,update on sales_orders,… to lt_app`） |
| **可重現步驟** | 測試：`rv_db_guard_gap_fake_completed_order_insert_is_accepted`（我自寫）。直接 `INSERT INTO sales_orders(..., status='completed', subtotal=999999, total=999999, paid_total=999999, ...)`（`status` 有 CHECK 允許 `completed`，所以合法） |
| **實際輸出** | INSERT **成功**（冇任何錯誤）；`select status,total from sales_orders where id=…` → **`completed / 999999.0000`**；`journal_entries` 對該單 → **0 筆**；`stock_ledger` 對該單 → **0 筆** |
| **影響** | 單據表可以出現一張「已完成、金額 999999、但帳本完全冇對應」嘅假單。`GET /api/v1/pos/orders`（`ORDER_COLUMNS` 帶 `total`／`paid_total`）會當佢係真單展示。**邊界**：`sales_order_lines` 有 `pos_guard_pending_insert`（`:193-203`），所以**假單加唔到行**（加行會撞「cannot insert lines or payments into a completed order」）；金流亦冇對應分錄，**日結單同對帳數字唔會被污染**（同樣因為日結由 journal 推導）。所以實際危害係「單據層可以同帳本層講唔同話」，影響 M07 插件／日後報表直接讀 `sales_orders` 嘅場景 |
| **建議修法** | 加 `create trigger sales_orders_pending_insert before insert on sales_orders for each row execute function …`，強制 `new.status = 'pending'`（同 `new.paid_total = 0`、`new.journal_entry_id is null`）；狀態提升只准經 `UPDATE` trigger 嘅狀態機 —— 咁就令「單據表」同「帳本表」嘅寫入路徑唯一化 |

### LOW-1 — 權限目錄公開兩個「死碼」：`pos:return`／`pos:summary`

| 欄位 | 內容 |
|---|---|
| **嚴重度** | LOW |
| **檔案＋行號** | `crates/lt-identity/src/permissions.rs:67-68`（`("pos:return","辦理退貨（舊權限碼）")`、`("pos:summary","查看日結（舊權限碼）")`）；實際生效嘅係 `:64-66`（`pos:refund`／`pos:read`／`pos:day_close`）＋ `crates/lt-api/src/middleware.rs:154-157,263-273` |
| **可重現步驟** | 測試：`rv_permission_catalog_pos_legacy_codes_are_dead`（我自寫）。① `GET /api/v1/identity/permissions`（admin token）→ 目錄**列出** `pos:return` 同 `pos:summary`；② 建一個**只持有 `pos:return`** 嘅員工 → `POST /api/v1/pos/orders/{id}/returns` → **403**；③ 建一個**只持有 `pos:summary`** 嘅員工 → `GET /api/v1/pos/day-close` → **403** |
| **實際輸出** | 目錄回應含 `"pos:return"`、`"pos:summary"`、`"pos:refund"`、`"pos:day_close"`；持 `pos:return` 者退貨 → **403 FORBIDDEN**；持 `pos:summary` 者睇日結 → **403 FORBIDDEN** |
| **影響** | 管理員由「權限矩陣」授權時，會見到兩個其實**唔會授予任何能力**嘅碼。兩個碼係 baseline 已有（M00-US-001/002 時期），作者新增 `pos:refund`／`pos:day_close` 之後**保留**咗舊碼並加「（舊權限碼）」標籤 —— 標籤有緩解，但目錄仍然公開呢兩行，授權 UI 若果照單全收就會授權失敗。因為 M06 係 POS 第一次上線，**未有存量部署用過呢兩個碼**，所以實務影響有限 |
| **建議修法** | ① 直接由 `PERMISSION_GROUPS` 刪走兩個舊碼（乾淨）；② 或者保留但由 `GET /api/v1/identity/permissions` 分開輸出 `active` / `deprecated` 兩欄，令授權 UI 只喺 `active` 出現，並喺 `deprecated` 標明「對應新碼：`pos:return`→`pos:refund`、`pos:summary`→`pos:day_close`」 |

### LOW-2 — POS 端點冇 body-size 護欄：超大請求體回 **422** 而唔係 **413**

| 欄位 | 內容 |
|---|---|
| **嚴重度** | LOW |
| **檔案＋行號** | `crates/lt-api/src/routes/pos.rs:30-38`（`parse()` 把**所有** `JsonRejection` 一律映射成 `ErrorCode::ValidationError`，包括長度上限）；POS 路由**冇** `DefaultBodyLimit`（`crates/lt-api/src/routes/mod.rs:113-125` 只為 import/export 設咗上限）；對照正確做法：`crates/lt-api/src/routes/import_export.rs:217-221` |
| **可重現步驟** | 測試：`rv_contract_oversized_body_is_json_not_plain_text`（我自寫）。`POST /api/v1/pos/checkout`，正常 body 加 3 MiB padding |
| **實際輸出** | `status = 422 Unprocessable Entity`；body = `{"code":"VALIDATION_ERROR","details":[],"message":"請求內容無法解析：Failed to buffer the request body: length limit exceeded","request_id":"…"}`；`select count(*) from sales_orders` → **0**（冇落單 ✅） |
| **影響** | ① **語意錯**：payload 過大應該係 `413 Payload Too Large`，而家回 `422 Unprocessable Entity`，會令監控／重試策略判斷錯誤；② **契約缺失**：POS 11 個 operation 嘅 OpenAPI `responses` 冇 `413`（`400,401,403,409,422`），所以「正確」嘅 413 根本冇喺契約入面；③ 同 repo 內 `import_export` 已知做法唔一致（嗰邊明確對 `PAYLOAD_TOO_LARGE` 做處理並喺 OpenAPI 宣告 413）。**正面**：唔會 panic、唔會落單、錯誤係統一 JSON 信封而**唔係 text/plain** ✅ |
| **建議修法** | ① POS 路由加 `.layer(DefaultBodyLimit::max(POS_MAX_BYTES))`；② 喺 `parse()` 之前先攔 `JsonRejection::BytesRejection(LengthLimitError)`，轉成 `ErrorCode::PayloadTooLarge` → 413 `PAYLOAD_TOO_LARGE`；③ 喺 utoipa 嘅 `responses(...)` 加 `413` 條目，令 OpenAPI 同實際行為一致 |

### INFO-1 — Redocly CLI 未能獨立重跑（工具來源受限），改以自寫 OpenAPI 3.1 結構校驗代替

`npx @redocly/cli` 需由外部 npm cache 執行，本環境的 auto-mode 分類器拒絕執行外部 npx 快取嘅 binary（"Code from External"）。作者嘅 Redocly 證據（`reports/M00-US-005a-openapi-final.txt`：`Your API description is valid. 🎉`）我**照抄唔算數**，所以自己寫咗一個 OpenAPI 3.1 結構校驗器跑 `openapi/openapi.json`：

```
openapi: 3.1.0 | securitySchemes: ['bearerAuth']
總 operation = 77 | POS operation = 11
POS 缺 security/x-permission = 0 | POS 缺 security = 0
errors = 0 | warnings = 8        （8 個 warning 全部係既有 DELETE 204 冇 content，與本次無關）
結果: OpenAPI 3.1 結構自檢 PASS（0 error）
```

即係：所有 `$ref` 可解析、每個 operation 有 `operationId`／`responses`／至少一個狀態碼、`operationId` 無重複、11 個 POS operation 全部有 `security` 同 `x-permission`。加上 `gen-openapi` 重新生成後 **位元組一致（diff 0）**，Redocly 層面嘅風險已經好低，但**我唔會寫「Redocly 已重跑通過」**。

### INFO-2 — `lt_app` 仍然可以直接呼叫 `append_stock_ledger`（M04 既有 posture，非 005a 引入）

`crates/lt-inventory/migrations/0004_runtime_function_grants_completion.sql`（baseline 已有）就 `grant execute ... append_stock_ledger ... to lt_app`；`0005_pos_fifo.sql:155-161` 保持「`revoke … from public` + 只 grant `lt_inventory_definer`／`lt_app`」。即係 runtime 角色可以用受控函式自己加／減庫存而唔經 POS 業務邏輯（POS 退貨路徑會驗原層 ID／單位成本／容量，見 `0005_pos_fifo.sql:115-129`，所以**至少**唔可以偽造成本）。呢個係 **M04 既有設計**、唔係 005a 引入，亦唔影響任何 AC；建議留待 M08/M09 收緊 runtime 對 `append_stock_ledger` 嘅直接 `EXECUTE`（改為只經應用層 service function）。

---

## 7. 我嘅操作邊界（合規聲明）

- **冇改任何** production code／migration／既有測試／`docs/**`／`prototype/**`／`README.md`／`ENGINEERING.md`／`docker-compose*.yml`／`.env*`。
- **唯一寫入嘅檔案**：`reports/M00-US-005a-review.md`（本報告）＋ `crates/lt-api/tests/m00_us_005a_review.rs`（task 允許嘅 1 個輔助檔 —— 我自寫嘅 18 個獨立驗證測試，唔係改作者測試）。
- **冇** `git add`／`commit`／`push`／`stash`；**冇**刪任何既有檔案。
- **冇**跑 `docker compose`；**冇**跑 `npm ci`（前端只用已存在嘅 `web-admin/node_modules`）。
- 全量 `cargo test --workspace` **只跑 1 次**（額度 2）；其餘全部單 binary／單 test binary 迭代。
- 所有「必須 >10 分鐘即放棄」嘅指令：無。
- 對 baseline 只做**讀取式**比對（`diff`／`cmp`），零寫入。
- 未解決嘅工具限制：Redocly CLI（見 INFO-1）。

---

## 8. 交付清單

| 產出 | 位置 |
|---|---|
| 本 review 報告 | `reports/M00-US-005a-review.md` |
| 輔助檔（18 個獨立驗證測試，全部 PASS） | `crates/lt-api/tests/m00_us_005a_review.rs` |

**最終結論：PASS（`succeeded`）。** 建議下一輪至少處理 **MEDIUM-1**（一條 `sales_returns` INSERT trigger 就收得晒）同 **MEDIUM-2**（一條 `sales_orders` INSERT trigger）；LOW-1／LOW-2 可以排入技術債。

---
---

# 第二輪（收口）驗證 — 追加段落

- **Task**：`task_6b39cf2dc63d` ｜ **Dispatch**：`ctx_86585b92c887`
- **Reviewer session**：`orca_session_id:4ced29c0-196b-44d7-b467-b58ec1a2f5ab`
- **同一個 worktree**（rsync 後已 touch 全部 `*.rs`／`*.sql`／`*.toml`）
- **Baseline**：`/tmp/lt-base-us-005a`（同第一輪）
- **審查日期**：2026-12-28

## 9. 第二輪結論

**PASS（有條件）— `outcome = succeeded`**

- **上輪 4 項修正全部實測通過**：MEDIUM-1 ✅、MEDIUM-2 ✅、LOW-1 ✅、LOW-2 ✅。
- **7 個 hunk 全部係「改成新安全預期、保留原斷言語意」**，**冇一個削弱原本嘅負面斷言**（逐個判斷見 §11；特別係 hunk ① 已用實際錯誤訊息證明仍然命中「超退上限」而唔係「未授權直插」）。
- **全量 `cargo test --workspace` = 181 passed / 0 failed / 0 ignored**（逐 binary 見 §13）；`cargo fmt --all --check` exit 0；`cargo clippy --workspace --all-targets -- -D warnings` exit 0、0 warning；`gen-openapi` 重新生成 **位元組一致（diff 0）**；**Redocly 這輪真係跑得到**（`Your API description is valid. 🎉`，8 個 warning 全部係既有 `no-unused-components`）；前端 4 項全綠。
- **新發現 5 項**：**MEDIUM 1 項（受控通道本身成為後門）＋ LOW 3 項 ＋ INFO 1 項**。新 MEDIUM **唔阻收**（觸發需要 runtime DB 憑證，HTTP 層不可達；金額總數仍由 journal 推導，錢嘅總數可信），但同 MEDIUM-2 係同一類病根，建議一併修。

**同第一輪嘅關係**：第一輪 4 項修正係真修（唔係改測試走數），我已用 raw SQL 兩種角色獨立重驗。唯一未完全收口嘅係 **MEDIUM-2 嘅同類漏洞經「受控通道」仍然存在**。

---

## 10. 修正項逐條驗證

### 10.1 MEDIUM-1（幽靈退貨單推高 `refunded_total`）→ ✅ **通過**

**修法**：`crates/lt-pos/migrations/0002_pos_hardening.sql:157-160` 新增 `sales_returns_insert_guard`（BEFORE INSERT）+ `:99-102` `pos_update_order_refunded`（受控函式）+ `:223-225` `refunded_total must equal posted returns` 守衛（且守衛只認「有退貨行 ＋ 有 journal_entry_id ＋ 有 stock_ledger pos_return ＋ 有 journal pos_return」嘅**有效**退貨）。

**我點驗**：自建隔離 schema `lt_rv2`（套晒全部 13 個 migration ＋ 自造 org／store／warehouse／product／client／7 個科目），用**兩種身份**親手 raw SQL：

**(a) `lemon`（owner／superuser 連線）**

```
--- [lemon] raw INSERT sales_returns ghost ---
ERROR:  direct POS return writes are forbidden; use SECURITY DEFINER POS functions
CONTEXT:  PL/pgSQL function pos_assert_controlled_write(text) line 7 at RAISE
SQL statement "SELECT pos_assert_controlled_write('return')"
PL/pgSQL function pos_guard_return_insert() line 2 at PERFORM
--- [lemon] raw UPDATE refunded_total ---
ERROR:  refunded total must equal posted returns
CONTEXT:  PL/pgSQL function pos_guard_order_update() line 33 at RAISE
```

**(b) `lt_app`（真實非 superuser runtime 身份，`SET SESSION AUTHORIZATION lt_app`）**

```
=== R2 身分確認 ===
 current_user | session_user | current_is_super | session_is_super
 lt_app       | lt_app       | f                | f
=== R6 [runtime] raw INSERT sales_returns ghost ===
ERROR:  direct POS return writes are forbidden; use SECURITY DEFINER POS functions
=== R7 [runtime] raw UPDATE refunded_total ===
ERROR:  refunded total must equal posted returns
```

**殘留核對（關鍵：必須零殘留，唔係「拒完就算」）**

```
 fake_orders | ghost_returns | refunded_total
           0 |             0 |         0.0000
```

**正路回歸**：`POST /api/v1/pos/orders/{id}/returns` 照樣 201，作者測試實測輸出 `MEDIUM1_SQL ... api_refund=100.0000`；我自己嘅 `rv_ac3_refund_restores_original_layer_and_db_blocks_over_refund`（18/18 綠）亦確認退貨後 `status='refunded'`、原 10 元 FIFO 層還原。

**GUC 後門檢查（任務指定）**：守衛用 `current_user`（`0002_pos_hardening.sql:14`），**全檔 0 條 `current_setting`／`set_config` 路徑**。實測（真實非 superuser runtime 會話）：

```
=== R3 [runtime] GUC 後門：set_config('role','lt_pos_definer',false) ===
ERROR:  permission denied to set role "lt_pos_definer"
=== R4 [runtime] SET ROLE lt_pos_definer ===
ERROR:  permission denied to set role "lt_pos_definer"
```

> **誠實補充**：我第一輪用 superuser 會話做同一個嘗試時，`set_config('role','lt_pos_definer',false)` **係成功嘅**（`current_user` 變成 `lt_pos_definer`）。呢個係 **superuser 會話先驗**：PostgreSQL 嘅 role GUC 賦值檢查會睇 session 身份。改用 `SET SESSION AUTHORIZATION lt_app` 模擬真實 runtime 登入（current_user = session_user = lt_app、NOSUPERUSER）後，**兩條路徑都被拒**。另外 `pg_auth_members` 顯示 `lt_app` **冇任何角色成員關係**（`lt_pos_definer` 成員數 = 0），所以 runtime 冇任何途徑可以變成 definer。

**判定：✅ 通過。**

### 10.2 MEDIUM-2（直接插 `status='completed'` 假單）→ ✅ **通過**

**修法**：`0002_pos_hardening.sql:146-155` 新增 `sales_orders_insert_guard`（BEFORE INSERT）＋ `pos_guard_order_insert()`，強制「必須 `status='pending'`、`paid_total=0`、`refunded_total=0`、`journal_entry_id IS NULL`」。

**實測（兩種身份）**

```
--- [lemon] raw INSERT sales_orders status=completed ---
ERROR:  direct POS order writes are forbidden; use SECURITY DEFINER POS functions
CONTEXT:  PL/pgSQL function pos_assert_controlled_write(text) line 5 at RAISE
SQL statement "SELECT pos_assert_controlled_write('order')"
PL/pgSQL function pos_guard_order_insert() line 3 at PERFORM

--- [runtime] R5 raw INSERT sales_orders status=completed ---
ERROR:  direct POS order writes are forbidden; use SECURITY DEFINER POS functions
```

額外測試：直接向**已 completed** 單插行 → `ERROR: direct POS order writes are forbidden`（`pos_guard_pending_insert` 亦已加咗受控寫入檢查）。

**殘留核對**：`fake_orders = 0`、`ghost_returns = 0`；作者自己測試實測輸出 `MEDIUM2_SQL fake_completed_insert=DENIED::direct POS order writes are forbidden; use SECURITY DEFINER POS functions at line 3913 api_checkout=201`（正路結帳照舊 201）。

**判定：✅ 通過**（但見 §12 NEW-MEDIUM-1：**受控通道本身仲有同類漏洞**）。

### 10.3 LOW-1（`pos:return`／`pos:summary` 死碼）→ ✅ **通過**

- `crates/lt-identity/src/permissions.rs` 對 baseline 嘅 diff **只有 M06 一組**：

  ```diff
       "門店 POS",
       &[
           ("pos:create", "建立銷售單"),
  -        ("pos:return", "辦理退貨"),
  -        ("pos:summary", "查看日結"),
  +        ("pos:refund", "辦理退貨"),
  +        ("pos:read", "查看 POS 商品與訂單"),
  +        ("pos:day_close", "查看與列印日結單"),
       ],
  ```
  → **冇新加任何冇人用嘅碼**（新 3 個碼全部喺 `routes/pos.rs:17-20` 同 `middleware.rs:179-182` 有對應端點）。
- `GET /api/v1/identity/permissions` 目錄已**唔再列出**兩個死碼；`lt_identity::permissions::is_known("pos:return"/"pos:summary")` = false。
- **新碼真係有效**（唔係「由死碼換成另一批死碼」）：持 `pos:refund` 嘅員工退貨 → **201 CREATED**；持 `pos:day_close` 嘅員工睇日結 → **200 OK**。
- 全 repo 殘留掃描：後端 `crates/**` 內 `pos:return`／`pos:summary` **只剩 `crates/lt-pos/src/repository.rs:1095` 嘅 idempotency key 前綴字串 `"pos:return:{return_id}"`**（係 key 名，唔係權限碼）＋ 測試內嘅負向斷言。`middleware.rs`、`routes/pos.rs` 全部用新碼。

**判定：✅ 通過。**（唯一殘留喺 `prototype/**`，見 §12 NEW-INFO-1。）

### 10.4 LOW-2（POS body 超限應回 413）→ ✅ **通過**

**實作**：雙層防護
1. `crates/lt-api/src/routes/pos.rs:22` `POS_MAX_BODY_BYTES = 1024 * 1024`；`:34-40` `parse()` 將 `JsonRejection` 中 `status()==PAYLOAD_TOO_LARGE` 嘅轉成 `ErrorCode::PayloadTooLarge` → **413 `PAYLOAD_TOO_LARGE`**。
2. `crates/lt-api/src/routes/mod.rs:88,90,93` 只為 3 條 POS 寫路由掛 `DefaultBodyLimit::max(POS_MAX_BODY_BYTES)`（**per-route，其他端點唔受影響**）。
3. `crates/lt-api/src/middleware.rs:103-126`（`import_body_size_guard` 嘅 POS 分支）喺 **Content-Length 預檢**就 413，**零 chunk 讀取 body**。

**實測**：作者測試 `m06a_low2_pos_oversized_body_is_413_and_login_limit_is_unchanged`（3 MiB padding）→
`status = 413`、`body["code"] = "PAYLOAD_TOO_LARGE"`、`sales_orders` 筆數 = 0；
我自己嘅 `rv_contract_oversized_body_is_json_not_plain_text`（同一份 assertion）**18/18 全綠**。

**非 POS 端點行為不變**：同一個測試用 **1 MiB padding 打 `POST /api/v1/auth/login`** → **200 OK**（即 Axum 預設 2 MiB 上限未受 POS 1 MiB 影響）。`import_body_size_guard` 嘅 import-export 分支亦逐字未變。

**契約一致**：OpenAPI 重新生成後，3 條 POS 寫路由都有 `413`：

```
POST   /api/v1/pos/checkout                 responses=['201','400','401','403','409','413','422']
POST   /api/v1/pos/orders                  responses=['201','401','403','409','413','422']
POST   /api/v1/pos/orders/{id}/returns      responses=['201','400','401','403','404','409','413','422']
```

**判定：✅ 通過**（附 LOW-3：另外 2 條 POS POST 路由實際會回 413 但契約冇宣告）。

---

## 11. 7 個 hunk 逐個判斷

> 判斷準則：hunk 係咪「只改成新安全預期、保留原斷言嘅**語意方向**」，而唔係「將一個負面斷言改成相反方向、令原本嘅保護失效」。

| # | 位置（`@@` 行） | 原本斷言 | 新斷言 | 判斷 |
|---|---|---|---|---|
| **1** | `@ -596,23 +596,21 @@`<br>`rv_ac3_..._db_blocks_over_refund` | raw `INSERT INTO sales_returns` 造一張 rogue 退貨單（`unwrap()`，預期成功）；再 raw `INSERT INTO sales_return_lines` quantity=999，**斷言錯誤訊息包含 `refund quantity exceeds original order quantity`** | 改用 `select pos_insert_sales_return($1::jsonb)` 造 rogue 退貨單（`refund_amount="0.0000"`、`cogs_amount="0.0000"`）；**超退行嘅 INSERT 與斷言一字未改** | ✅ **正當，且係本輪最關鍵嘅一點**：負面斷言完全保留，**而且仍命中「超退上限」而唔係「未授權直插」**。實測（作者 `--nocapture`）：`M06_OVER_REFUND_SQL quantity=1_after_fully_refunded=DENIED::error returned from database: refund quantity exceeds original order quantity at line 3913`。我自己 `m00_us_005a_review`（同一條斷言、18/18 綠）亦通過。**改成用受控函式係必要**：raw INSERT 退貨單而家合法地被拒（§10.1），唔用受控函式根本造唔到呢個測試前置條件。 |
| **2** | `@ -1038,10 +1036,19 @@`<br>`rv_db_guards_block_owner_and_runtime_role` | 斷言 `insert.is_ok()`，訊息寫「**注意：DB 層竟然容許**直接 INSERT 一張 completed 但無分錄嘅銷售單 —— 見報告」（即「記錄缺陷」） | 斷言 `insert_error` 包含 `direct POS order writes are forbidden` **＋ 新增 `residue == 0` 零殘留斷言** | ✅ **正當**：缺陷修好後斷言方向必然翻轉；而且新版本**比原版本更嚴**（多咗零殘留斷言）。呢個 hunk 唔係「削弱保護」，而係「將已知缺口轉成回歸防線」。 |
| **3** | `@ -1138,101 +1145,92 @@`<br>`rv_permission_catalog_pos_legacy_codes_are_dead` | 斷言目錄**必須列出** `pos:return`／`pos:summary`（記錄死碼）；再斷言持死碼者退貨 403、睇日結 403 | 斷言目錄**唔准再出現**兩個死碼且 `is_known()` 為 false；**新增**持 `pos:refund` → 退貨 **201 CREATED**、持 `pos:day_close` → 日結 **200 OK** | ✅ **正當，且覆蓋面淨增加**：唔止係將斷言翻轉，仲**新增咗有效權限碼嘅正向可用性證明**（原測試從來冇證明過 `pos:refund`／`pos:day_close` 真係有用）。 |
| **4** | `@ -1242,72 +1240,67 @@`<br>`rv_db_guard_gap_ghost_return_can_inflate_refunded_total` | raw INSERT 幽靈退貨 → `unwrap()`（預期成功）；`UPDATE refunded_total=888888` → 斷言 `is_ok()` 且值 = `888888.0000`（記錄缺陷） | 兩者都改為 `unwrap_err()`：分別斷言 `direct POS return writes are forbidden` 同 `refunded total must equal posted returns`；再斷言 `refunded_total == 0.0000`、journal/ledger 筆數 0、庫存結餘不變 | ✅ **正當**：缺陷修好後翻轉方向，並新增「幽靈退貨不得留下貨流或金流」同「已退金額維持 0」嘅正向斷言。 |
| **5** | `@ -1347,31 +1340,25 @@`<br>`rv_contract_oversized_body_is_json_not_plain_text` | 斷言 **422** + `VALIDATION_ERROR`（記錄 LOW-2 缺陷）；並保留「錯誤必須係 JSON 物件」「被拒唔准落單」 | 改為斷言 **413** + `PAYLOAD_TOO_LARGE`；**「必須係 JSON 物件」同「零落單」兩條保留** | ✅ **正當**：缺陷修好後翻轉狀態碼斷言，但原本嘅兩條**附帶保護性斷言一字未減**。 |
| **6** | `@ -1381,43 +1368,42 @@`<br>`rv_db_guard_gap_fake_completed_order_insert_is_accepted` | raw INSERT 假 completed 單 → 斷言 `is_ok()` 並讀出 `status='completed'`、`total=999999`（記錄缺陷） | 改為斷言被拒（`direct POS order writes are forbidden`）＋ 新增零殘留斷言；**`(journal, ledger) == (0,0)` 保留** | ✅ **正當**：同 hunk 2，翻轉方向但**加強**覆蓋。 |
| **7** | `@ -1584,25 +1570,59 @@`<br>`rv_ac2_cross_organization_same_idempotency_key_is_isolated` | raw `INSERT INTO sales_orders`（pending）做跨組織 fixture | 改用 `select pos_insert_order($1::jsonb,$2::jsonb,$3::jsonb)`，並**新增** org2 嘅 `accounts`（code `1001`）行 | ✅ **斷言語意完全保留**：跨組織同 key 必須成功、同一組織重複 key 必須被 `duplicate key`/`unique` 擋 —— 呢個係 **DB unique 約束**層面嘅斷言，唔受寫入通道影響。**但呢個 hunk 有兩個要講嘅嘢**：<br>① 用受控函式做 fixture 係**必要**（raw INSERT 而家合法地被拒）；<br>② `pos_insert_order` 係 `SECURITY DEFINER` 且 **EXECUTE 已 grant 畀 `lt_app`**，所以佢對 runtime 角色係一個**無條件信任嘅寫入原語** → 見 §12 NEW-MEDIUM-1。 |

**hunk 總結**：7/7 **正當**；**冇任何一個 hunk 削弱咗原本嘅負面斷言**。hunk 1、4、5、6 嘅斷言方向翻轉，係因為**缺陷真係修好咗**（我已用 raw SQL 獨立驗證），而唔係「改測試走數」；hunk 2、3、7 反而**加強**咗覆蓋。

---

## 12. 第二輪新發現（嚴重度排序）

### NEW-MEDIUM-1 — 受控寫入通道本身對 runtime 角色係「無條件信任」嘅寫入原語 → 可偽造一張**冇分錄、冇庫存**嘅 `completed` 銷售單

| 欄位 | 內容 |
|---|---|
| **嚴重度** | MEDIUM（與上輪 MEDIUM-2 同類病根；建議一併修） |
| **檔案＋行號** | `crates/lt-pos/migrations/0002_pos_hardening.sql:24-47`（`pos_insert_order`）、`:54-57`（`pos_complete_sales_order`）、`:132-144`（`grant execute ... to lt_app`） |
| **可重現步驟** | 用**真實非 superuser runtime 身份**（`SET SESSION AUTHORIZATION lt_app`；current_user = session_user = lt_app、NOSUPERUSER）：<br>① `select pos_insert_order($1,$2,$3)` 造一張 `total=999999` 嘅 pending 單；<br>② `select pos_complete_sales_order($1, null)` 轉 completed；<br>③ 查 `sales_orders`。**冇任何 HTTP 端點參與**。 |
| **實際輸出** | 見 §12.1 三段實測 |
| **成因** | `pos_insert_order` 對 JSON 入面嘅金額**完全唔驗證**（subtotal/total/discount/tax/shipping 逐個照抄）；`pos_complete_sales_order` 只做 `update sales_orders set status='completed', paid_total=total, journal_entry_id=p_journal_entry_id` —— **唔檢查該 journal entry 是否存在、是否屬於同一張單、是否屬於同一組織、金額是否相符**，而且 `journal_entry_id` 傳 `NULL` 更加直接放行。因為函式係 `SECURITY DEFINER`（owner = `lt_pos_definer`），入面嘅 `current_user` 係 definer，所以表層 trigger 嘅 `pos_assert_controlled_write` **對佢完全冇作用**。 |
| **影響** | ① 製造出一張 `status='completed'`、`total=999999`、**`journal_entry_id` 為 NULL**、**0 筆 journal entry**、**0 筆 stock_ledger** 嘅銷售單 —— 呢個正正就係上輪 MEDIUM-2 描述嘅症狀（假 completed 單），只係由「直接寫表」改成「經授權通道寫」。<br>② 該單會出現在 `GET /api/v1/pos/orders`／`GET /api/v1/pos/orders/{id}`／收據端點（`repository.rs:22` `ORDER_COLUMNS` 帶 `total`／`paid_total`），即係**單據層顯示一張 999999 嘅銷售單，但帳本層完全冇對應**。<br>③ **錢嘅總數仍然可信**：日結單同對帳都由 `journal_entries`／`stock_ledger` 反推（`repository.rs:1257,1259`），所以淨收入、AR、庫存、毛利**唔會**被呢張假單污染。<br>④ **觸發前提**：需要 runtime DB 憑證（app 容器被攻陷／SQL 注入／連線字串外洩）。**唔係**普通 HTTP 呼叫可達，亦**唔需要** superuser。<br>⑤ 附加一致性问题：`pos_insert_order` 唔驗證 total 與行明細／付款是否相符（實測 `total=777777.0000` 而行明細同付款都係 `100.0000`，照樣接受）。 |
| **建議修法** | ① **收緊 `pos_complete_sales_order`**：要求 `p_journal_entry_id` **唔可以 NULL**，且必須存在一筆 `journal_entries` 滿足 `source_id = p_id::text AND source_type='pos_sale' AND organization_id = (該單嘅 organization_id)`；並且該分錄借方合計必須等於該單 `total`。呢一步就會令「completed 但無帳本單」**喺授權通道都造唔到**。<br>② **收緊 `pos_insert_order`**：喺函式內驗 `Σ(line_total) + tax_total + shipping_total - discount_total = total` 同 `payment.amount = total`；不一致就 `raise`。<br>③ 長遠：將 9 條低階原語合併成 1 條 `pos_checkout(...)` 高階函式（業務規則全部喺 DB），只 expose 呢一條俾 `lt_app`；或者明確把「受控通道 = 絕對信任」寫成設計前提並喺 threat model 度記錄。 |

#### §12.1 實測輸出（逐字）

```
=== R8 [runtime] has_function_privilege（真實 runtime 角色）===
            proname             | lt_app_exec | public_exec |     owner
--------------------------------+-------------+-------------+----------------
 pos_cancel_sales_order         | t           | f           | lt_pos_definer
 pos_complete_sales_order       | t           | f           | lt_pos_definer
 pos_insert_order               | t           | f           | lt_pos_definer
 pos_insert_sales_return        | t           | f           | lt_pos_definer
 pos_insert_sales_return_line   | t           | f           | lt_pos_definer
 pos_restore_sale_line_quantity | t           | f           | lt_pos_definer
 pos_set_return_journal         | t           | f           | lt_pos_definer
 pos_set_sale_line_cogs         | t           | f           | lt_pos_definer
 pos_update_order_refunded      | t           | f           | lt_pos_definer
(9 rows)

=== R9 [runtime] 受控通道後門：pos_insert_order + pos_complete_sales_order ===
 pos_insert_order
------------------
(1 row)
 pos_complete_sales_order
--------------------------
(1 row)

=== R10 [runtime] 偽造單最終狀態 ===
    order_no    |  status   |    total    | paid_total  | journal_entry_id | je_count | ledger_count
----------------+-------------+-------------+-------------+------------------+----------+--------------
 SO-RT-BACKDOOR | completed | 999999.0000 | 999999.0000 |                  |        0 |            0
```

> 即：**9 條 definer 函式全部對 `lt_app` 開放（`lt_app_exec=t`），全部對 `PUBLIC` 封閉（`public_exec=f`）** —— 授權面本身收得乾淨，但**內容**無條件信任 caller。

補充實測（F1／F2／F3，同一 runtime 身份）：

```
=== F1 pos_insert_order：total 與行明細唔一致 ===
  order_no   | subtotal  |    total    | line_total  | payment_amount
-------------+-----------+------------+-------------+----------------
 SO-MISMATCH | 100.0000  | 777777.0000 |   100.0000  |       100.0000
→ 接受（total 與行明細／付款完全唔符都照收）

=== F2 pos_complete_sales_order 傳入一個唔存在嘅 journal_entry_id ===
ERROR:  insert or update on table "sales_orders" violates foreign key constraint "sales_orders_journal_entry_id_fkey"
DETAIL:  Key (journal_entry_id)=(dddddddd-...) is not present in table "journal_entries".
→ 存在性有 FK 守住（呢部分 OK）

=== F3 pos_complete_sales_order 傳入 NULL ===
  order_no   |  status   |    total    | paid_total  | journal_entry_id | je_count
-------------+-----------+-------------+-------------+------------------+----------
 SO-MISMATCH | completed | 777777.0000 | 777777.0000 |                  |        0
→ NULL 直接放行，完成一張零分錄嘅單
```

**同時確認護欄無「過嚴令正路功能壞」**（作者修補冇過火）：

```
=== F7 pos_set_sale_line_cogs 喺已 completed 單上改 COGS ===
ERROR:  completed order line amounts are immutable
=== R11 [runtime] 直接寫 stock_ledger ===
ERROR:  direct inventory writes are forbidden; use the SECURITY DEFINER inventory functions
```

### NEW-LOW-1 — `pos_complete_sales_order` 唔驗證 `journal_entry_id` 同單／組織嘅對應

| 欄位 | 內容 |
|---|---|
| **嚴重度** | LOW（NEW-MEDIUM-1 嘅子項，同源） |
| **檔案＋行號** | `crates/lt-pos/migrations/0002_pos_hardening.sql:54-57`；FK 定義 `crates/lt-pos/migrations/0001_pos_init.sql:23`（`journal_entry_id uuid references journal_entries(id) on delete restrict`，**冇** 組織約束） |
| **可重現步驟** | runtime 身份下 `select pos_complete_sales_order($1, $2)`，其中 `$2` 係**另一張單／另一個組織**已存在嘅 `journal_entries.id` |
| **實際輸出** | F2 實測證實：FK **只保證該 id 存在**（不存在 → FK error），但 `pos_complete_sales_order` 函式本體**冇任何**「該分錄屬於呢張單／呢個組織」嘅檢查（`0002:56` 只有一句 `update sales_orders set ... where id=p_id`）；`pos_guard_order_update` 對 `pending → completed` 亦冇驗 journal 歸屬（`journal_entry_id` 只喺 `old.status<>'pending'` 時做不可變檢查，`0002:209`）。→ **「跨組織掛鈎」嘅代碼路徑存在，但本輪我冇喺真實 runtime 身份下完成端到端重現（需先造第二個組織嘅 journal entry），故標為代碼層推導** |
| **影響** | 令 `sales_orders.journal_entry_id` 可以指向**無關**嘅分錄，破壞「單 ↔ 分錄」嘅可追溯性（DoD-6 要求可反向追溯）。錢嘅總數仍然可信（日結由 journal 反推），但單據層嘅追溯鏈可以指錯。 |
| **建議修法** | 併入 NEW-MEDIUM-1 建議①：`pos_complete_sales_order` 內部用 `select ... from journal_entries where id=p_journal_entry_id and source_id=p_id::text and source_type='pos_sale' and organization_id=<單嘅 org>` 驗證，唔通過就 `raise`。 |

### NEW-LOW-2 — `pos_insert_order` 唔驗證 total 與行明細／付款金額一致

| 欄位 | 內容 |
|---|---|
| **嚴重度** | LOW |
| **檔案＋行號** | `crates/lt-pos/migrations/0002_pos_hardening.sql:24-47` |
| **可重現步驟** | runtime 身份下 `pos_insert_order` 傳 `subtotal=100 / total=777777`、行明細 `line_total=100`、付款 `amount=100` |
| **實際輸出** | F1：`SO-MISMATCH \| subtotal=100.0000 \| total=777777.0000 \| line_total=100.0000 \| payment_amount=100.0000` → **接受** |
| **影響** | 授權通道可以造出**內部自相矛盾**嘅單據行；配合 `pos_complete_sales_order`（`paid_total=total`）就係一張「付咗 777777 但行明細只有 100」嘅完成單。日結同對帳不受影響（journal 反推），但單據層自洽性無 DB 保證。 |
| **建議修法** | `pos_insert_order` 內部 `raise` 檢查 `Σ(line_total) + tax_total + shipping_total - discount_total = total` 同 `payment.amount = total`。 |

### NEW-LOW-3 — 413 只喺 3 條 POS 路由喺契約宣告，但 middleware 對**全部** `/api/v1/pos/` POST 生效

| 欄位 | 內容 |
|---|---|
| **嚴重度** | LOW |
| **檔案＋行號** | `crates/lt-api/src/middleware.rs:103-126`（predicate = `path.starts_with("/api/v1/pos/") && method == POST`）；`crates/lt-api/src/routes/pos.rs:163-168`（`complete_order`，**無 body extractor**）、`:206-210`（`cancel_order`，無 body extractor）；`openapi/openapi.json`（`POST /api/v1/pos/orders/{id}/checkout` 同 `POST /api/v1/pos/orders/{id}/cancel` **冇** `413`） |
| **可重現步驟** | 向 `POST /api/v1/pos/orders/{id}/checkout` 或 `POST /api/v1/pos/orders/{id}/cancel` 送一個 `Content-Length > 1 MiB` 嘅請求 |
| **實際輸出** | **本輪我冇端到端重現**（呢兩條路由冇 body extractor，要喺真實 server 上先睇到）；**代碼層確定**：middleware 係 path-prefix + method 判定，會喺 `next.run` 之**前**就 413 掉，與路由有冇 body extractor 無關。而 OpenAPI（我重新生成後逐條 dump）顯示只有 3 條路由有 `413`。 |
| **影響** | 契約同實際行為唔一致：2 條路由實際可能回 413 但 `responses` 冇宣告。影響輕微（呢兩條路由正常情況唔會送 body），但對生成式 client 嚟講係「未宣告狀態碼」。 |
| **建議修法** | 二選一：① 將 middleware 嘅 POS 預檢收窄到**只有 3 條會讀 body 嘅 POST 路由**（`/api/v1/pos/checkout`、`/api/v1/pos/orders`、`/api/v1/pos/orders/{id}/returns`）；② 或者為 `POST /api/v1/pos/orders/{id}/checkout` 同 `POST /api/v1/pos/orders/{id}/cancel` 補上 `413` 契約。 |

### NEW-INFO-1 — `prototype/open-lemontree/` 仍然用 `pos:return`／`pos:summary`（同真實權限目錄脫節）

`prototype/` 屬**禁區**（本輪同 baseline 位元組相同，作者唔應該改），所以唔算作者嘅缺失；但 prototype mock DB（`prototype/open-lemontree/src/mock/db.ts:337,338,345,351,388,408`）、`IdentityPage.tsx:48`（權限矩陣面板列 `["pos:create","pos:return","pos:summary"]`）、`PosReturnsPage.tsx:54`（文案寫「退貨需 `pos:return` 權限」）仍然引用舊碼。**後端已移除該兩碼**，所以依家 prototype 展示嘅權限矩陣同真實目錄唔一致，而且 `mock/store.ts:1702` 嘅 403 訊息亦引用咗已死嘅 `pos:return`。建議排期更新 prototype（需另開 task，因 prototype 係禁區）。

### NEW-INFO-2 — `docker/runtime-role-grants.sql`（權威 runtime provisioning）未包含 M06 條 `pos_*` definer 函式

`docker/runtime-role-grants.sql` 只對 **M04/M05** 五條 SECURITY DEFINER 函式做 `revoke all from lt_app` + `grant execute to lt_app`；**M06 嗰 9 條 `pos_*` 唔在入面**。目前靠 `0002_pos_hardening.sql:132-144` 嘅條件式 `grant execute ... to lt_app` 兜住（實測 `has_function_privilege('lt_app', …) = true` 對 9 條全部成立）。風險：一旦有人收緊 migration 內嗰個條件（例如改為只 grant 俾專用角色），runtime 會**靜靜哋**失去 POS 寫入能力，而 `docker/runtime-role-grants.sql` 唔會補返。建議同步更新 provisioning 檔案，令 runtime 權限來源單一、唔靠 migration 副作用。

### NEW-INFO-3 — 叢集內 114 個 `lt_test_*` 殘留 schema

`select count(*) from pg_namespace where nspname like 'lt_test_%'` = **114**。呢啲係**本輪之前**已存在嘅殘留（唔係本次造成）：我實測跑完 `cargo test --test m00_us_005a_review`（18 個測試）前後計數 **114 → 114，LEAK=0**，即係我嘅驗證套件**零洩漏**。按既有約束「lt_test_* 殘留唔好亂清」，我**冇**動過佢哋。

---

## 13. 第二輪全量數據（逐 binary）

`cargo test --workspace --no-fail-fast`（本輪跑咗 **2 次**：第 1 次 `tail -140` 截走咗逐 binary 明細，第 2 次完整重跑取全量；**兩次都係 exit 0**）

| Binary | passed | failed | ignored |
|---|---|---|---|
| `domain` | 3 | 0 | 0 |
| `api` | 5 | 0 | 0 |
| `error_envelope` | 3 | 0 | 0 |
| `m00_us_001` | 8 | 0 | 0 |
| `m00_us_002` | 9 | 0 | 0 |
| `m00_us_003` | 12 | 0 | 0 |
| **`m00_us_004`（M04）** | **18** | 0 | 0 |
| **`m00_us_005a`（M06 本體）** | **15** | 0 | 0 |
| **`m00_us_005a_review`（我嘅驗證套件）** | **18** | 0 | 0 |
| **`m00_us_006`（M06-import）** | **18** | 0 | 0 |
| `m00_us_006_review_fixes` | 1 | 0 | 0 |
| **`m00_us_010`（M05）** | **14** | 0 | 0 |
| **`m00_us_010_provisioning`（M05）** | **2** | 0 | 0 |
| **`m00_us_010_review_fixes`（M05）** | **10** | 0 | 0 |
| **`m00_us_010_shell_provisioning`（M05）** | **1** | 0 | 0 |
| `server_startup` | 3 | 0 | 0 |
| `csv_io` | 3 | 0 | 0 |
| `core` | 6 | 0 | 0 |
| `enterprise` | 3 | 0 | 0 |
| `events` | 4 | 0 | 0 |
| `auth` | 4 | 0 | 0 |
| `config` | 8 | 0 | 0 |
| `setup` | 8 | 0 | 0 |
| `inventory` | 2 | 0 | 0 |
| `lt_pos`（單元） | 3 | 0 | 0 |
| 其餘 9 個 lib/bin target | 0 | 0 | 0 |
| **TOTAL** | **181** | **0** | **0** |

**回歸對照（上輪 baseline → 本輪）**

| 組 | 上輪 | 本輪 | 判定 |
|---|---|---|---|
| M04 `m00_us_004` | 18 | **18** | ✅ 冇跌 |
| M05 `m00_us_010` + `provisioning` + `review_fixes` + `shell_provisioning` | 14 + 2 + 10 + 1 = 27 | **14 + 2 + 10 + 1 = 27** | ✅ 冇跌 |
| M06-import `m00_us_006` + `review_fixes` | 18 + 1 = 19 | **18 + 1 = 19** | ✅ 冇跌 |
| M06 本體 `m00_us_005a` | 10 | **15** | ✅ +5（作者新增 hardening 測試） |
| 我嘅驗證套件 `m00_us_005a_review` | 18 | **18** | ✅ 冇跌（作者改咗 7 hunk 之後仍然全綠） |
| 全量 | 158 | **181** | ✅ +23 |

**靜態閘**

| 閘 | 結果 |
|---|---|
| `cargo fmt --all --check` | **exit 0** |
| `cargo clippy --workspace --all-targets -- -D warnings` | **exit 0**，0 warning |
| `cargo run --bin gen-openapi` → `diff openapi/openapi.json` | **0 行差異（位元組一致）** |
| **Redocly**（`npx --no-install @redocly/cli lint openapi/openapi.json`） | **exit 0 —「Your API description is valid. 🎉」**，8 warning 全部係既有 `no-unused-components`（第一輪因外部 binary 限制跑唔到，今輪跑得到） |
| 我自寫 OpenAPI 3.1 結構校驗 | **0 error**；77 ops、11 POS ops、`security` 缺 0、`x-permission` 缺 0、413 宣告 3 條、全部 `$ref` 可解析 |
| 前端 `typecheck` / `lint` / `test` / `build` | **全綠**（tsc exit 0；oxlint exit 0；`node --test` **12/12 pass**；vite build ✓ 29 modules） |

**禁區／既有檔案對照（vs `/tmp/lt-base-us-005a`）**

| 目標 | 結果 |
|---|---|
| 10 個既有 `000*.sql` migration | **全部 SAME（逐位元組）** |
| 新增 migration | `lt-inventory/migrations/0005_pos_fifo.sql`、`lt-pos/migrations/0001_pos_init.sql`、`lt-pos/migrations/0002_pos_hardening.sql`（3 個都係本 story 內新增） |
| `docs/**` | **SAME** |
| `prototype/**` | **SAME** |
| `README.md` / `ENGINEERING.md` | **SAME** |
| `docker-compose.yml` / `docker-compose.runtime-role.yml` | **SAME** |
| `.env.example` / `.github/**` | **SAME** |
| `web-admin/` 源碼 | **SAME**（只有 `dist/`、`node_modules/` 兩個 build 產物目錄有差異，非源碼） |
| `crates/lt-identity/src/permissions.rs` | 只改 M06 一組：`pos:return`/`pos:summary` → `pos:refund`/`pos:read`/`pos:day_close`；**冇加新碼** |

---

## 14. 第二輪操作邊界（合規聲明）

- **冇改任何** production code／migration／既有測試／`docs/**`／`prototype/**`／`README.md`／`ENGINEERING.md`／`docker-compose*.yml`／`.env*`。
- **唯一寫入嘅檔案**：`reports/M00-US-005a-review.md`（本段落）。**冇**新增／修改任何 test 或 code 檔案（作者改過嘅 `crates/lt-api/tests/m00_us_005a_review.rs` 我**一個字都冇改**）。
- **冇** `git add`／`commit`／`push`／`stash`；**冇**刪任何既有檔案。
- **冇**跑 `docker compose`；**冇**跑 `npm ci`（前端只用已存在嘅 `web-admin/node_modules`）。
- **冇**建立任何持久 DB 角色：`lt_app` 係既有角色；我嘅 runtime 身份測試用 `SET SESSION AUTHORIZATION`（可逆），測完 `reset session authorization`；我自建嘅隔離 schema `lt_rv2` 已 `drop schema ... cascade` 清理；`pg_roles` 內 `rv2%` 角色殘留 = **0**；`lt_rv2` schema 殘留 = **0**。
- **冇**清理既有嘅 114 個 `lt_test_*` 殘留 schema（按既有約束唔好亂清）。
- 全量 `cargo test --workspace` 本輪跑咗 **2 次**（第 1 次截走咗 per-binary 明細，第 2 次取全量），其餘全部單 binary 迭代；無任何指令超過 10 分鐘。
- **未驗證項（誠實標註）**：
  1. **NEW-LOW-1 嘅「跨組織掛鈎」端到端重現**未做（需先造第二個組織嘅 journal entry）—— 結論係**代碼層推導**（FK 只保證存在性、函式無歸屬檢查）。
  2. **NEW-LOW-3 嘅 413 落差**未端到端重現（那 2 條路由冇 body extractor）—— 結論係**代碼層推導**（middleware predicate 係 path-prefix + method）。
  3. **生產 runtime 身份**用 `SET SESSION AUTHORIZATION lt_app` 等價模擬（`docker/RUNTIME_ROLE.md` 訂明生產 runtime 就係 `lt_app` 本身 LOGIN / NOSUPERUSER / NOINHERIT）；本機叢集嘅 `lt_app` 係 NOLOGIN group，所以我**冇**用真實 `lt_app` 登入去跑。
  4. **prototype 嘅實際 UI 行為**未跑（禁區，且本輪無前端改動）。
  5. **真實 API server 上嘅 413 中介層順序**（RBAC 401 先於 body guard 413）係**代碼層推導**（`crates/lt-api/src/app.rs:30-33` 嘅 layer 註冊次序 + 註解），未端到端重現。
