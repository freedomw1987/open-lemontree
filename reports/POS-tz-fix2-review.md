# POS 日結本地日 ＋「總數 ≡ 明細」不變式 — fix2 獨立驗證 review

審查者：獨立 reviewer（未參與實作）
審查對象：`freedomw1987/pos-tz` fix2 快照
審查工作區：`/Users/apple/orca/workspaces/open-lemontree/review-pos-tz`
審查日期：2026-12-29
資料庫：`TEST_DATABASE_URL=postgres://lemon:***@127.0.0.1:5433/lemon`（全部用一次性隔離 schema `lt_test_*`，跑完 drop）

---

## 0. 最終裁定

**❌ 唔建議收貨 — 「總數 ≡ 明細」喺兩個常見邊界仍然不成立（2 個 HIGH）。**

| # | 發現 | 等級 |
|---|---|---|
| **H-1** | **跨日退貨**（退貨日 ≠ 原單日）：總數同明細**雙向**對唔埋 —— 退貨日「總數有但明細冇」，原單日「明細有但總數冇」 | **HIGH** |
| **H-2** | **pending／cancelled 單落喺窗口內**：`/pos/orders` 明細會包埋未入帳單（gross 1204 vs 總數 1050、sale_count 7 vs 5），同樣令總數 ≡ 明細失效 | **HIGH** |

- 同日退貨、全部單都已入帳嘅情況下，總數同明細**逐個數字完全相等**（我自己造數實測，見 §1）。
- H-1 作者已披露（`reports/POS-tz-fix2.md` §10.1），但**唔係單純「規則未定」**：現時行為令同一份日結單嘅兩個數字直接互相矛盾，正正係原本要修嘅病嘅同一種病根。任務準則訂明「如出現 → 報 HIGH」。
- H-2 **作者未披露**（新發現）。
- 其餘部分（時區切日、同一 range 共用、migration、測試檔 diff、回歸、禁區）我實測**全部乾淨**，無新問題（見下文逐項）。

**我嘅建議**：唔好就住呢個版本收貨。時區同 range 嘅修復本身係乾淨嘅（可以照收），但「日結單」呢個 feature 本身要有「總數 ≡ 明細」嘅硬驗收，就仲差兩個業務規則決定（David 決定）：退貨歸屬日、以及明細應唔應該包含未入帳單。呢兩條一落實，就要補三條整合測試（同日退貨／跨日退貨／含 pending 單嘅窗口）。


---

## 1. 🔴 核心不變式：總數 ≡ 明細（我自己造數，唔係跑作者測試）

### 1.1 我自己造嘅單（隔離 schema，8 張單 + 2 張退貨單）

單價／數量全部自己設定，`occurred_at` 由我用 SQL 逐張寫入（pending 階段寫，完成後 trigger 唔准改）。

| key | 門店 | occurred_at (UTC) | HKT 當地時間 | subtotal | discount | 備註 |
|---|---|---|---|---:|---:|---|
| `prev-day` | S1 | 2026-12-28T15:59:59.999Z | 前一日 23:59:59.999 | 60 | 0 | **前一日**，應被排除 |
| `hk-0000` | S1 | 2026-12-28T16:00:00Z | **00:00:00** | 100 | 0 | 下界 |
| `hk-0100` | S1 | 2026-12-28T17:00:00Z | **01:00** | 200 | 20 | 折扣 20；同日全退 180 |
| `hk-0500` | S1 | 2026-12-28T21:00:00Z | **05:00** | 50 | 0 | |
| `hk-2300` | S1 | 2026-12-29T15:00:00Z | **23:00** | 300 | 0 | |
| `hk-2359` | S1 | 2026-12-29T15:59:59Z | **23:59:59** | 400 | 0 | 上界 |
| `next-day` | S1 | 2026-12-29T16:00:00Z | 翌日 00:00:00 | 70 | 0 | **另一日**，應被排除 |
| `other-store` | **S2（另一門店）** | 2026-12-28T21:00:00Z | 05:00 | 999 | 0 | **另一門店**，應被排除 |

退貨：

| key | 原單 | refund_amount | 退貨 occurred_at | HKT | 備註 |
|---|---|---:|---|---|---|
| `r1` | `hk-0100`（今日） | 180.0000 | 2026-12-28T17:00:00Z | 01:00 | 同日退貨 |
| `r2` | `prev-day`（**前一日**） | 60.0000 | 2026-12-29T10:00:00Z | 18:00 | **跨日退貨** |

作者原測試冇覆蓋嘅位，我全部有：`HKT 01:00` ✅、`05:00` ✅、`00:00:00` ✅、`23:59:59` ✅、**另一門店** ✅、**另一日** ✅、**跨日退貨** ✅。

### 1.2 實測結果（三方對照）

> 以下數字來自**情境 A**：8 張單全部已入帳（無 pending／cancelled）+ 2 張退貨單（1 同日、1 跨日）。
> §2b 嘅**情境 B** 係同一個 fixture 再加 2 張未入帳單（pending + cancelled），另一次 run。

窗口：**HKT 2026-12-29 全日** = `occurred_from=2026-12-28T16:00:00Z` / `occurred_to=2026-12-29T15:59:59.999Z`

```text
=== WINDOW HKT-2026-12-29 from=2026-12-28T16:00:00Z to=2026-12-29T15:59:59.999Z ===
  DAYCLOSE  gross="1050.0000" discount="20.0000" refund="240.0000" net="790.0000" cogs="30.0000" sale_count=5 return_count=2
  DETAIL    items=5 gross=1050.0000 discount=20.0000 refund=180.0000 net=850.0000
  SQL       {"sql_gross":"1050.0000","sql_discount":"20.0000","sql_refunded_on_orders":"180.0000",
             "sql_net":"850.0000","sql_order_rows":5,"sql_sale_count_posted":5,"sql_return_count":2,
             "sql_return_refund_amount_sum":"240.0000"}
  JOURNAL   {"journal_gross":"1050.0000","journal_discount":"20.0000","journal_refund":"240.0000","journal_net":"790.0000","journal_line_count":30}
  COMPARE gross:    day_close=1050.0000 detail=1050.0000 OK
  COMPARE discount: day_close=20.0000   detail=20.0000   OK
  COMPARE refund:   day_close=240.0000  detail=180.0000  *** MISMATCH ***
  COMPARE net:      day_close=790.0000  detail=850.0000  *** MISMATCH ***
  COMPARE sale_count: day_close=5 detail=5 | return_count: day_close=2 sql=2
```

逐個數字對照（**不含跨日退貨時全部相等**）：

| 指標 | day-close（總數） | /pos/orders（明細） | 自己 SQL（第三來源） | 判定 |
|---|---:|---:|---:|---|
| gross | 1050.0000 | 1050.0000 | 1050.0000（`sum(sales_orders.subtotal)`） | ✅ |
| discount | 20.0000 | 20.0000 | 20.0000（`sum(discount_total)`） | ✅ |
| refund | **240.0000** | **180.0000** | 單據層 180.0000（`sum(refunded_total)`）／退貨層 240.0000（`sum(sales_returns.refund_amount)`） | ❌ |
| net | **790.0000** | **850.0000** | 單據層 850.0000 | ❌ |
| sale_count | 5 | 5 單 | 5 | ✅ |
| return_count | 2 | — | 2 | ✅ |

補充判讀：

- **HKT 01:00 嗰張（`hk-0100`）確實喺 HKT 當日**：佢同時出現在總數（gross 200 + discount 20）同明細 id 清單（`faf177f4-c008-466d-843b-854f2fa367ce`）入面，冇走去前一日。
- **另一門店嗰張 999 完整排除**（總數 gross 1050 = 100+200+50+300+400，明細 5 單都係 S1）。
- **前一日／下一日完整排除**（prev-day 60、next-day 70 都冇入 HKT 當日）。
- 我自己重算嘅 journal 聚合（`journal_gross/discount/refund/net` = 1050/20/240/790）**同 API 總數逐個數字一樣** → 證明總數本身算得啱，問題係「退款應該歸邊一日」嘅**規則**，唔係算術 bug。

### 1.3 UTC 對照（證明真係改咗，兩者唔同）

```text
=== WINDOW UTC-2026-12-29 from=2026-12-29T00:00:00Z to=2026-12-29T23:59:59.999Z ===
  DAYCLOSE  gross="770.0000" discount="0.0000" refund="60.0000" net="710.0000" cogs="20.0000" sale_count=3 return_count=1
  DETAIL    items=3 gross=770.0000 discount=0 refund=0 net=770.0000
  COMPARE gross: 770.0000 vs 770.0000 OK   |   COMPARE refund: 60.0000 vs 0 *** MISMATCH ***   |   COMPARE net: 710.0000 vs 770.0000 *** MISMATCH ***
```

UTC 日界同 HKT 日界嘅**成員同總數都唔同**（770／3 單 vs 1050／5 單），證明 fix2 確實已經改用業務時間切日，冇沿用舊 UTC `entry_date`。

### 1.4 receipt（同一 range）

```text
RECEIPT status=200 OK len=898
  receipt contains 1050: true
  receipt contains 20:   true
  receipt contains 240:  true
  receipt contains 790:  true
```

HTML 日結單同 JSON 總數一致（1050／20／240／790）。

---

## 2. 🔴 跨日退貨（作者已披露嘅殘留 — 我獨立判斷）

**判定：HIGH（唔係「規則未定但一致」，而係真正對唔埋）。**

造法：`prev-day` 單（60，前一日 23:59:59.999）於今日 10:00Z 退貨（60）。

退貨後原單嘅 `refunded_total` 由 0 變 60（我直接讀 API 確認）：

```text
ORDER_AFTER_REFUND key=prev-day  subtotal="60.0000" discount="0" refunded="60.0000" total="60.0000"
```

**方向 A — 退貨日（今日 HKT 2026-12-29）：總數有、明細冇**

```text
  DAYCLOSE  refund="240.0000" net="790.0000" return_count=2
  DETAIL    refund=180.0000 net=850.0000 items=5
```

`day-close` 今日嘅退款含跨日嗰 60（退貨發生喺今日），但今日明細嘅 5 張單入面根本冇任何一張對應到呢 60（佢掛喺前一日嗰張單）→ **「總數有但明細冇」**。

**方向 B — 原單日（前一日 HKT 2026-12-28）：明細有、總數冇**

```text
  DAYCLOSE  gross="60.0000" discount="0.0000" refund="0.0000" net="60.0000" sale_count=1 return_count=0
  DETAIL    items=1 gross=60.0000 discount=0 refund=60.0000 net=0.0000
```

前一日明細嗰張單顯示 `refunded_total=60`，但當日總數退款係 0、淨額 60（明細推算淨額 0）→ **「明細有但總數冇」**，淨額亦相差 60。

**結論**：跨日退貨令同一日嘅「總數」同「明細」喺金額（refund）同衍生指標（net）上**雙向唔一致**，正正就係原本要修嘅病。同一 store 嘅門市收銀員如果用日結單同明細逐行對數，跨日退貨日就會對唔上。

**建議（交 David 決定業務規則，我推薦第 1 項）**：

1. **最推薦 —— 令明細同總數用同一個歸屬口徑**：日結明細要包含「退貨行」。最小改法係 `day-close` 回傳一個 `returns` 陣列（退貨單號／金額／原單號／退貨時間），前端 SummaryPage 明細表加一個退貨 section；咁「總數 ≡ 明細（銷售單 + 退貨單）」喺任何跨日情況都成立，而唔使改動退貨計入嘅會計日。
2. **次選 —— 改歸屬日**：退貨金額歸返原單嘅業務日（`sales_returns` 取原單 `occurred_at` 落窗）。好處係「一張單嘅收入淨額永遠喺同一日」，壞處係退貨日嘅日結單會完全睇唔到今日退咗幾多錢，櫃檯對數會更難；而且要改 `sales_returns_day_close` 索引同 journal 對帳口徑。
3. **唔建議 —— 而家咁「各自為政」**：保留現狀但喺 UI 標明兩者口徑不同。呢個做法就係留住「總數同明細對唔埋」嘅病根。

無論揀邊個，都要補一條**跨日退貨嘅整合測試**（現有測試只覆蓋同日退貨），並喺 API 契約寫明退款歸屬日。

---

## 3. 明細／總數係咪真共用同一個 range

**✅ 係，共用同一對 `occurred_from`／`occurred_to`。**

後端（`crates/lt-pos/src/repository.rs`）：

- `day_close_window()`（L1259-1300）：`date` 同新參數互斥 → 422；`from > to` → 422；新參數必須成對 → 422；舊 `date` 換算成該 UTC 日 00:00:00 至翌日前一微秒。
- `day_close()`（L1302-1401）：總數（journal 聚合）、COGS（stock_ledger）、`sale_count`、`return_count` **全部**用同一對 `window.from`／`window.to`，並且**全部**按業務單據時間過濾：
  - 銷售：`sales_orders.occurred_at >= $3 and <= $4`
  - 退貨：`sales_returns.occurred_at >= $3 and <= $4`（並經 `sales_orders ro` 回查原單門店）
  - 已無 `e.entry_date = ...` 或 `l.occurred_at::date = ...`（我用 `git diff` 逐行核對過 repository.rs 嘅改動）
- `/pos/orders`（`list_orders` L1199-1232）用**完全相同**嘅 `occurred_at >= $5 / <= $6` 條件，兩邊都係 inclusive。
- `day_close`（JSON）同 `day-close/receipt`（HTML）用**同一個** `repository::day_close()` 函數（`crates/lt-api/src/routes/pos.rs` L438-490），所以兩者唔可能出現日界分歧。

前端：

- `pos-terminal/src/localDayRange.ts`（新檔）：`localDayUtcRange(localDate)` → `{from: 本地 00:00:00.000, to: 本地 23:59:59.999}` 轉 UTC instants；用 `Date` constructor 令 DST 地區自動用正確 offset；DST 不存在嘅日子會 throw。
- `pos-terminal/src/pages/SummaryPage.tsx`：`const range = useMemo(() => date ? localDayUtcRange(date) : null, [date])`，然後**同一個 `range` 物件**同時俾 `posApi.dayClose(range, config.storeId)` 同 `posApi.orders(config.storeId, "", page, 20, range)` → 兩邊唔可能各自計日界。
- `pos-terminal/src/components/Shell.tsx`：徽章亦已改用 `posApi.dayClose(localDayUtcRange(today()), config.storeId)`。
- `pos-terminal/src/api.ts`：`dayClose(range | string, storeId)`；新 range 走 `occurred_from`／`occurred_to`，**唔再送本地日期字串**。`orders()` 同樣收 `UtcInstantRange`。

**「仲有冇地方送本地日期字串畀後端切日」**：我用 grep 掃過 `pos-terminal/src` 同 `crates/lt-api/src/routes/pos.rs`：
- 前端已經冇 `dayClose(<date string>)` 嘅呼叫（`api.ts` 只保留 string 分支作 deprecated 兼容，冇任何呼叫者傳 string）。
- 後端 `DayCloseQuery.date` 已改 `Option<NaiveDate>`，只喺冇新參數時生效，並且係**UTC** 會計日（deprecated），唔係本地日。

⚠️ 一個附帶觀察（MEDIUM-low）：`localDayUtcRange` 用**終端瀏覽器時區**。香港門店（Asia/Hong_Kong）冇問題，但同一後端如果畀多時區門市用，時區係前端決定的、冇 per-store 設定。作者已喺 §10.2 披露。

---

## 4. 新 migration

### 4.1 內容

```sql
-- crates/lt-pos/migrations/0006_day_close_business_time.sql
-- POS 日結以退貨業務發生時間選單；原單門店經 sales_orders 主鍵回查。
create index sales_returns_day_close on sales_returns(organization_id,occurred_at,id);

-- crates/lt-accounting/migrations/0006_day_close_journal_line_lookup.sql
-- POS 日結按已選業務單據的 journal_entry_id 讀分錄行；避免全表掃 journal_lines。
create index journal_lines_entry on journal_lines(entry_id);
```

### 4.2 逐項判斷

| 檢查 | 結果 |
|---|---|
| 語法／版本號 | ✅ 兩條都係合法 PostgreSQL `create index`；`lt-pos/src/lib.rs` 同 `lt-accounting/src/lib.rs` 都註冊咗 version 6（`pos_schema_migrations`／accounting 對應表） |
| **可重複執行（idempotent）** | ⚠️ **SQL 本身唔係 idempotent**（冇 `if not exists`）。但 migration runner 係 version-gated：`lt-pos/src/lib.rs` 新增嗰段係 `if day_close_applied.is_none() { ... }` 先查 `pos_schema_migrations` 有冇 version 6，有就唔會再跑 → **由框架層保證唔會重複執行**，實測新 schema 套用成功、第二次 `migrate()` 不會再執行（`migrate()` 係冇條件先跑 migration 1-5，證明 0006 真係受 version gate 保護）。**建議**：SQL 加 `if not exists`（`create index if not exists ...`），咪就連「版本表遺失但索引已存在」嘅邊界都唔會炸。 |
| 既有 migration 0001–0005 逐位元組相同 | ✅ `git diff --name-status`（fix2 前 → fix2 後 checkpoint）顯示 `crates/lt-pos/migrations/` 同 `crates/lt-accounting/migrations/` **只有 0006 係 A（新增）**，0001–0005 冇任何 M |
| 索引對應實際查詢 | ⚠️ 部分對應，見 §5 |
| `journal_lines_entry` 會唔會撞名 | ✅ 既有 accounting migrations 只有 `journal_lines_account(account_id,entry_id)`、`journal_lines_party(...)`，冇同名索引 |

### 4.3 索引對應查詢嘅核對

- `sales_returns_day_close(organization_id, occurred_at, id)` → 對應退貨選單 CTE：`where r.organization_id=$1 and r.occurred_at >= $3 and <= $4` ✅ 欄位順序完全對得上。
- `journal_lines_entry(entry_id)` → 對應 `join lateral (select ... from journal_lines l where l.entry_id=e.id)` ✅ 對得上。
- ⚠️ **銷售單選單冇對應新索引**：`sales_orders` 嘅時窗查詢（`organization_id + store_id + occurred_at`）靠既有嘅 `sales_orders_page(organization_id,store_id,occurred_at desc,id)`，index 定義同查詢條件對得上 ✅（作者報告亦提到）。
- ⚠️ **退貨 CTE 嘅原單回查**（`join sales_orders ro on ro.id=r.original_order_id`）用 `sales_orders` 主鍵 ✅。

---

## 2b. 🔴 H-2（新發現，作者未披露）：pending／cancelled 單令明細多過總數

我喺同一個 HKT 窗口再擺多兩張單（作者測試冇覆蓋）：

```text
EDGE key=pending-in-window   ts=2026-12-29T02:00:00Z status="pending"   subtotal="77.0000" total="77.0000" journal=null
EDGE key=cancelled-in-window ts=2026-12-29T03:00:00Z status="cancelled" subtotal="77.0000" total="77.0000" journal=null
```

（`journal=null` = 冇 `journal_entry_id`，即未入帳。pending 係開咗單未結帳；cancelled 係 `POST /pos/orders/{id}/cancel` 取消。）

HKT 2026-12-29 窗口結果：

```text
  DAYCLOSE  gross="1050.0000" discount="20.0000" refund="240.0000" net="790.0000" sale_count=5 return_count=2
  DETAIL    items=7 gross=1204.0000 discount=20.0000 refund=180.0000 net=1004.0000
  COMPARE gross:      day_close=1050.0000 detail=1204.0000 *** MISMATCH ***
  COMPARE discount:   day_close=20.0000   detail=20.0000   OK
  COMPARE refund:     day_close=240.0000  detail=180.0000  *** MISMATCH ***
  COMPARE net:        day_close=790.0000  detail=1004.0000 *** MISMATCH ***
  COMPARE sale_count: day_close=5 detail=7
```

根因（我讀過 code）：

- `day_close` 嘅 `sale_count`／journal 聚合都要求 `journal_entry_id is not null`（即已入帳）—— `crates/lt-pos/src/repository.rs` L1308、L1355。
- `/pos/orders` 嘅 `list_orders`（L1218-1220）**冇** status 或 `journal_entry_id` 過濾，只要 `occurred_at` 落窗就會回傳，pending／cancelled 單一樣有 `subtotal`／`total`。

即係話：**任何一日有未結帳或已取消嘅單，櫃檯用「日結單總數」對「明細列表」就必然對唔埋**（金額多計 77×2、筆數多計 2）。呢個喺真實門市係常見狀態（客人走咗未埋單、單被取消）。

**建議**：明細同總數一定要用同一個「已入帳」口徑。最直接做法係 `/pos/orders` 支援並預設 `status=completed|partially_refunded|refunded`（或者加一個 `posted_only` 參數），前端日結明細亦只顯示已入帳單；另亦建議前端喺明細表明確標示狀態（`status` 欄位已經有），避免收銀員將未入帳單當成已入帳。

---

## 5. 效能：EXPLAIN（作者披露有兩處 Seq Scan）

我喺自己嘅隔離 schema（8 張單 + 2 張退貨 + 2 張未入帳單，journal_lines 42 行）對 fix2 嘅三條新查詢真跑 `EXPLAIN (ANALYZE, BUFFERS)`：

**day-close journal 聚合**

```text
Nested Loop (actual time=0.034..0.062 rows=30 loops=1)
  Buffers: shared hit=127
  ->  Nested Loop
        Join Filter: (("*SELECT* 1".journal_entry_id = e.id) AND ...)
        ->  Hash Join (actual time=0.025..0.030 rows=30 loops=1)
              Hash Cond: (l.entry_id = "*SELECT* 1".journal_entry_id)
              ->  Seq Scan on journal_lines l (actual time=0.001..0.002 rows=42 loops=1)
                    Buffers: shared hit=1
              ->  Hash ... Append
                    ->  Index Scan using sales_orders_organization_id_idempotency_key_key on sales_orders o
                          Index Cond: (organization_id = '...')
                          Filter: (journal_entry_id IS NOT NULL AND store_id = '...' AND occurred_at >= ... AND occurred_at <= ...)
                    ->  Nested Loop
                          ->  Index Scan using sales_returns_organization_id_idempotency_key_key on sales_returns r
                                Index Cond: (organization_id = '...')
                                Filter: (journal_entry_id IS NOT NULL AND occurred_at >= ... AND occurred_at <= ...)
                          ->  Seq Scan on sales_orders ro (actual time=0.000..0.001 rows=6 loops=2)
                                Filter: (store_id = '...')
  ->  Index Scan using journal_entries_pkey on journal_entries e
  ->  Index Scan using accounts_pkey on accounts a
Execution Time: 0.112 ms
```

**sale_count**

```text
Aggregate -> Index Scan using sales_orders_organization_id_idempotency_key_key on sales_orders o
             Filter: (journal_entry_id IS NOT NULL AND store_id = ... AND occurred_at >= ... AND occurred_at <= ...)
Execution Time: 0.015 ms
```

**return_count**

```text
Aggregate -> Nested Loop
               -> Index Scan using sales_returns_organization_id_idempotency_key_key on sales_returns r
               -> Seq Scan on sales_orders ro (rows=6 loops=2)
Execution Time: 0.017 ms
```

### 5.1 我嘅判斷

- **兩處 Seq Scan 喺呢個規模係「規劃器偏好」，唔係缺索引**：`journal_lines` 全表得 42 行（1 個 buffer），`sales_orders ro` 得 6 行；Seq Scan 成本遠低過 index lookup，PostgreSQL 揀佢係正確嘅。Execution time 0.015–0.112 ms。
- **新加嘅兩個索引定義同查詢條件對得上**（`journal_lines_entry(entry_id)` 對 `l.entry_id = e.id`；`sales_returns_day_close(organization_id,occurred_at,id)` 對退貨時窗），但**喺呢個規模冇被用到**（planner 揀咗 org unique index）—— 屬預期，等有夠行數先用得著。
- ⚠️ **真正嘅 production 風險唔係「缺索引」，而係 planner 喺大表上可能仍然揀 hash join + 全表掃 `journal_lines`**：`journal_lines` 係全系統共享嘅會計表（唔只 POS），一間大門店嘅單日窗口只佔全表好小一部分。若 planner 決定 hash join，`journal_lines` 就要全表掃 —— 屆時 `journal_lines_entry` 索引救唔到。**所以作者嘅「已加索引就算」唔夠，production-scale EXPLAIN 一定要做**（用真實基數灌入至少單日數千張單嘅 fixture，或者直接喺 staging 行一次 `EXPLAIN (ANALYZE, BUFFERS)`）。
- **建議改寫查詢形狀，令 index-only nested loop 唔會被 hash join 取代**：例如將 `join lateral (... where l.entry_id = e.id)` 改成直接 `join journal_lines l on l.entry_id = e.id`，並在 `scoped_documents` 上先做 `distinct`；同時可考慮為 `journal_lines` 加包含常用欄位嘅 index（`(entry_id) include (account_id, side, amount)`），令 index-only scan 有可能。
- ⚠️ **退貨時窗索引冇被用上**：`sales_returns_organization_id_idempotency_key_key`（org unique）被揀咗，因為 org 內退貨行數少。行數多咗就會轉用新索引 —— 但呢個轉折點無實測。


---

## 6. 作者改過嘅既有測試檔：byte 級判斷

**✅ 冇放寬、冇刪任何斷言；全部係加法或更嚴。**

基準：作者 orca checkpoint（fix2 前 = `6a23d1d7…` 14:53:41；fix2 後 = `7a0e410c…` 15:26:14，與本 worktree **逐檔 byte 相同**）。

`git diff --name-status 6a23d1d 7a0e410`（即 fix2 全量 delta）：

```text
A crates/lt-accounting/migrations/0006_day_close_journal_line_lookup.sql
A crates/lt-pos/migrations/0006_day_close_business_time.sql
A reports/POS-tz-fix2.md
M crates/lt-accounting/src/lib.rs
M crates/lt-api/src/routes/pos.rs
M crates/lt-api/tests/m00_us_005a.rs
M crates/lt-pos/src/lib.rs
M crates/lt-pos/src/models.rs
M crates/lt-pos/src/repository.rs
M docs/orca-run.md
M docs/trust-log.md
M openapi/openapi.json
M pos-terminal/src/api.test.ts
M pos-terminal/src/api.ts
M pos-terminal/src/components/Shell.tsx
M pos-terminal/src/components/SummaryReport.tsx
M pos-terminal/src/localDayRange.ts
M pos-terminal/src/pages/SummaryPage.tsx
M pos-terminal/src/summaryDate.test.tsx
M pos-terminal/src/test/fixtures.ts
M pos-terminal/src/types.ts
```

逐個測試檔：

| 檔案 | 改動 | 判定 |
|---|---|---|
| `crates/lt-api/tests/m00_us_005a.rs` | **純新增**一個測試 `m06a_pos_tz_day_close_totals_equal_order_details_for_same_hkt_window`（+339 行）；diff 入面**刪除行數 = 0** | ✅ 冇放寬 |
| `pos-terminal/src/api.test.ts` | 原本 `dayClose(fixtureDayClose.date, ...)` 改成傳 range，**並新增**一條 URL 斷言（`expect(url).toBe("/api/v1/pos/day-close?occurred_from=...&occurred_to=...&store_id=...")`）；原有 `expect(result).toEqual(fixtureDayClose)` 等斷言全部保留 | ✅ 更嚴 |
| `pos-terminal/src/summaryDate.test.tsx` | **新增** 5 條斷言：day-close URL 嘅 `occurred_from`／`occurred_to` 必須同明細 URL **完全相同**，而且 `date` 參數必須係 `null`；原有斷言全部保留；只有一行 `process.stdout.write` 日志格式改動（唔係斷言） | ✅ 更嚴 |
| `pos-terminal/src/test/fixtures.ts` | `fixtureDayClose` 加 `occurred_from: null, occurred_to: null` 兩個欄位 | ✅ 純加 |
| `pos-terminal/src/types.ts` | `DayClose.date: string` → `string \| null`，加 `occurred_from`／`occurred_to` | ✅ 型別跟 API 契約（`date` 只喺 deprecated UTC-date 請求有值） |

另外：`crates/lt-api/tests/m00_us_005a_review.rs` **完全冇改動**（唔喺 delta 清單內），即係上一輪 reviewer 嘅獨立對照測試未被動過。

---

## 7. 禁區

**✅ 零差異。**

以 fix2 前 checkpoint `6a23d1d7…` 同 fix2 後 checkpoint `7a0e410c…` 逐檔 blob 比對：

- `docs/**`：只有 `docs/orca-run.md`、`docs/trust-log.md` 被改 —— 呢兩個係 coordinator 嘅兩本帳（任務豁免），其餘 `docs/**` 零差異。
- `prototype/**`、根 `README.md`、`ENGINEERING.md`、`docker-compose.yml`、`docker-compose.runtime-role.yml`、`.env.example`、`.env*`、`guides/**`、`web-admin/**`、`infra/**`、`.github/**`、`docker/**`：**全部零差異**（唔喺 delta 清單內）。
- 既有 migration（lt-pos 0001–0005、lt-accounting 0001–0005、其它 module）：零差異。

（另：我用 `git ls-tree` 逐檔 `cmp` 過 fix2 後 checkpoint 同本 worktree：**零 DIFF、零 MISSING**，即本 review 睇嘅正正係作者最終快照。）

---

## 7b. 回歸（我全部自己跑，逐條前台）

| 指令 | 結果 |
|---|---|
| `cargo fmt --all --check` | ✅ exit 0，零輸出 |
| `cargo clippy --workspace --all-targets -- -D warnings` | ✅ `Finished`，零 warning |
| `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | ✅ `Finished`，零 warning |
| `TEST_DATABASE_URL=... cargo test --workspace --no-fail-fast` | ✅ **62 binaries／250 passed／0 failed**（baseline CE 250 **冇跌**） |
| `TEST_DATABASE_URL=... cargo test -p lt-api --features ee --no-fail-fast` | ✅ **30 binaries／210 passed／0 failed**（EE 210 **冇跌**） |
| `pos-terminal: npm ci` | ✅ added 171 packages，0 vulnerabilities |
| `pos-terminal: npm run typecheck` | ✅ `tsc --noEmit` exit 0 |
| `pos-terminal: npm run lint` | ✅ `oxlint` exit 0，零 warning |
| `pos-terminal: TZ=Asia/Hong_Kong npm test` | ✅ **16 files／67 tests passed**（67 **冇跌**） |
| `pos-terminal: npm run build` | ✅ 42 modules，`✓ built in 73ms` |
| `cargo run -q -p lt-api --bin gen-openapi -- /tmp/openapi-check.json` → `diff` | ✅ **diff 0**（用 /tmp 目標，冇改 repo 入面嘅 openapi.json） |
| `npx @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json` | ✅ `validated in 54ms`／`Your API description is valid` |

前端 HKT 真實輸出（證明總數同明細用同一 range）：

```text
POS_TZ_FRONTEND timezone=Asia/Hong_Kong date=2026-12-27 from=2026-12-26T16:00:00.000Z to=2026-12-27T15:59:59.999Z
  orders_url=/api/v1/pos/orders?...&occurred_from=2026-12-26T16%3A00%3A00.000Z&occurred_to=2026-12-27T15%3A59%3A59.999Z
  day_close_url=/api/v1/pos/day-close?occurred_from=2026-12-26T16%3A00%3A00.000Z&occurred_to=2026-12-27T15%3A59%3A59.999Z&store_id=...
```

兩條 URL 嘅 from／to **完全一樣**，而且都冇 `date` 參數 ✅。

DB 紀律：全部用一次性隔離 schema（`lt_test_<uuid>`），成功跑完自動 drop；我因 panic 走剩嘅 4 個 schema（用 `idempotency_key like 'tzrev%'` 精準識別）已 drop。冇改 live 帳號、冇跑根 `docker compose`、冇 `git add/commit/push/stash`、冇刪檔、冇改任何 repo 檔案（唯一寫入係本 report）。

---

## 8. 未驗證項（如實標）

- **真熱感機／真 Safari 前端 E2E**：未驗。作者亦只驗到「真 component ＋ 瀏覽器 TZ process」。`localDayRange.ts` 依賴終端裝置本地時區，真機時區設定、DST 邊界實機行為未驗。
- **production-scale 效能**：未驗。§5 嘅 EXPLAIN 只喺小型 fixture（8 張單、30 條分錄行）跑過；作者同一限制。大門店（例如單日 5,000 張單、journal_lines 過百萬行）嘅實際 plan 未測。
- **多時區門市**：只驗過 Asia/Hong_Kong 語意；per-store 時區設定屬未做範圍。
- **`lt-pos` 既有 migration 0001–0005 嘅 database 端 byte 相同**：已由 git blob 比對確認；我冇逐個 migration 喺真 DB 重新執行比對（sqlx 會按序全部套用，等效）。
- **migration 0006 嘅「重複執行」**：我核對咗 runner 邏輯（`lt-pos/src/lib.rs` 用 `pos_schema_migrations` version gate；`lt-accounting/src/lib.rs` 用 `accounting_schema_migrations` version gate，兩者都係 `if applied.is_none()` 先執行），但**我冇再單獨對同一個 schema 連跑兩次 `migrate()` 做實測**（時間盒）。邏輯上係 idempotent；SQL 本身冇 `if not exists`，建議照加。
- **跨日退貨喺「原單日」嘅明細**：我已實測（方向 B，見 §2），但**我冇測「退貨喺第三日」或者「同一張單退兩次跨多日」**等更複雜情況。
- **POS 日結嘅權限／Scope 邊界**（403、跨 org）：作者上一輪已驗，我今輪**冇重測**（時間盒）。
- **`/pos/day-close/receipt` HTML 內嘅窗口字串**：我確認過 receipt 回傳嘅總數同 JSON 一致（1050／20／240／790），但我第一次用 `2026-12-28T16:00:00Z` 去 grep HTML 係 `false` —— 原因係 receipt 用 `to_rfc3339()` 印成 `2026-12-28T16:00:00+00:00`（唔係 `Z`），唔係 bug。

---

## 9. 附：點樣重現我嘅實測（審計用）

我嘅測試程式喺 `/tmp/tzrev`（**冇寫入 repo**）：一個獨立 cargo package，path-dep 全部 workspace crate，複製 `crates/lt-api/tests/common/mod.rs` 做隔離 schema harness，自己造 8+2+2 張單、三方對照、EXPLAIN。跑法：

```sh
cd /tmp/tzrev
TEST_DATABASE_URL=postgres://lemon:***@127.0.0.1:5433/lemon cargo run
```

關鍵取捨（供日後重現）：`occurred_at` **只可以喺 pending 階段改**（`pos_guard_order_update` trigger：非 pending 狀態改 `occurred_at` 會 raise `completed order amounts are immutable`）；退貨嘅 `occurred_at` 要 `alter table sales_returns disable trigger sales_returns_update_guard`（以表 owner 身份）先改得。

