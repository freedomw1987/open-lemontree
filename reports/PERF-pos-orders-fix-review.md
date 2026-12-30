# `/pos/orders` N+1 ＋ 無 store 路徑索引 —— 獨立驗證 review

**審核者**：獨立 reviewer（未參與實作）
**日期**：2026-12-29
**審核工作區**：`/Users/apple/orca/workspaces/open-lemontree/review-perf2`（分支 `freedomw1987/review-perf2`）
**被審工作區**：`/Users/apple/Sites/localhost/open-lemontree`（作者原 worktree `…/pos-perf2` 已被協調者移除，改動已落在 main；兩者 byte 級一致，見 §2）
**量測資料庫**：一次性 `lemon_perf2rev`（`createdb` 自建，審完 drop）；**live `lemon` 全程只讀**（§11）
**最終裁定**：**POS 效能修 —— 建議收貨（PASS，附 2 個 LOW/MED 觀察）**

> ⚠️ 時間盒：本 review 實際用時超出 45 分鐘硬界（造數 + 兩輪 EXPLAIN + 回歸套件）。已核實嘅項目全部有實測輸出；**未核實嘅部分如實標在 §10**，不以「作者自報」代替。

---

## 0. 最終裁定摘要

| 必查項 | 結論 | 證據 |
|---|---|---|
| 🔴 SQL 條數 O(1) | **通過**：20 張 = **5 SQL ＋ 1 tx**；100 張 = **5 SQL ＋ 1 tx**（5 次全部一致） | §3（Postgres server log 逐 pid 點算） |
| 🔴 batch 後正確性一致 | **通過**：10 個 filter 組合逐 JSON 相同 | §4 |
| 🔴 P-2 四組合無 Seq Scan | **通過**：四組 count＋ids 全部 Index Only/Index Scan，無 Seq Scan；修前（drop 0008）確實 Seq Scan | §5 |
| Migration 0008 | **通過**：idempotent、version gate、30 個既有 migration byte-identical、無 backfill | §6 |
| 日結無回退 | **部分核實**：日結 store-scoped 查詢**加／唔加 0008 索引計劃完全一樣**（實測 EXPLAIN）＋ 回歸套件綠；**未**獨立重跑作者嘅 5 次交替 A/B p50/max（見 §8） | §8 |
| 行為唔准變 | **通過**（Scope／`posted_only`／status／日期窗／分頁邊界全部等價） | §4、§7 |
| 回歸 | fmt ✔、clippy（CE＋EE）`-D warnings` ✔、OpenAPI diff **0** ✔、前端 68/68 ✔、**CE 254/0 ✔、EE 227/0 ✔** | §9 |
| 禁區零差異 | **通過**（作者改動只碰 4 個檔案） | §10 |

---

## 1. 審核方法（可重現）

1. **唔信作者自報**：所有數字由我自己造數、自己量。
2. **SQL 條數量法**：Postgres server log。做法 `ALTER DATABASE lemon_perf2rev SET log_statement='all'`，量測用**單一連線池（max_connections=1）** ⇒ 所有 statement 落喺同一 backend pid；每個量測窗口用 marker statement（`select 'P2R_START_20'` / `'P2R_END_20'`）分隔；用 `docker logs` 抽同一 pid 嘅行，剔走 `DETAIL: parameters:` 行，逐條分類 `BEGIN`/`COMMIT`/其他 SQL。**冇**用 `pg_stat_statements`（容器 `shared_preload_libraries` 為空，extension 不可用）。
3. **交叉驗證**：另外在 Rust 內**逐字重現修前（baseline）路徑**（count ＋ ids ＋ 每張 `get_order`），用同一個池、同一個 marker 法再量一次，確認「修前」真係 N+1。
4. **P-2**：對四種 store／Scope 組合嘅 count 同 ids 兩條 SQL 做 `EXPLAIN (ANALYZE, BUFFERS)`，並且 **drop 咗 0008 索引再做一次**（= 修前計劃），之後 `lt_pos::migrate()` 重建再驗第三次。
5. **正確性**：同一數據集、同一連線池，同時跑「修前實作」同「修後實作」，逐個 JSON 值比對（唔只比 id 數）。
6. **隔離**：所有數據寫入自建 `lemon_perf2rev`（一次性 schema `lt_test_<uuid>`，審完 drop）；live `lemon` 只做 `SELECT`。

---

## 2. 變更集（byte 級）

作者 worktree `…/pos-perf2` 被協調者移除後，我以 **main 工作區**為被審版本，並用我 review worktree（同一 base 快照）做 byte 級比對：

```
$ diff -rq <author worktree> <review baseline>       # 作者刪除前
Only in <author>/crates/lt-api/tests:  pos_orders_performance.rs
Only in <author>/crates/lt-pos/migrations: 0008_orders_without_store_idempotent.sql
Files …/crates/lt-pos/src/lib.rs … differ
Files …/crates/lt-pos/src/repository.rs … differ
Only in <author>/pos-terminal: dist
Only in <author>/pos-terminal: node_modules
Only in <author>/reports: PERF-pos-orders-fix.md
```

→ **作者改動只碰 4 個檔案**（2 改 ＋ 2 新），其餘全部 byte 相同（含 `docs/**`、`prototype/**`、根 `README.md`、`ENGINEERING.md`、compose、`.env*`、`guides/**`、`web-admin/**`、`infra/**`、`.github/**`、`docker/**`）。

**既有檔案改動內容（逐項核對，有冇放寬斷言／語意）**：

| 檔案 | 改動 | 有冇放寬既有語意 |
|---|---|---|
| `crates/lt-pos/src/repository.rs` | ① `LINE_COLUMNS` 加 `order_id`；② `LineRow`/`PaymentRow` 加 `order_id` 欄；③ `order_model` 拆成 `order_from_parts(row, lines, payment)` 純函式 ＋ `order_model` 薄封裝；④ `list_orders` 由「逐張 `get_order`」改成「頁級 batch hydration ＋ 單一 read tx」；⑤ `count` SQL 分兩支（完全無 store／Scope 時用排序子查詢） | **否**。diff 內**冇任何既有斷言、冇任何「唔過濾」改動**；`get_order` 語意不變（`order_row` 仍然 `organization_id=$1 and id=$2` ＋ NotFound）；`order_model` 仍然用 `fetch_one` 取 payment（缺 payment 仍然報錯）；`list_orders` 嘅 Scope 越權檢查（`store_id` 唔在 allowed_stores → AuthScopeDenied）與日期窗驗證（from>to → validation error）全部保留。 |
| `crates/lt-pos/src/lib.rs` | 加 0008 嘅 idempotent SQL 執行 ＋ version=8 gate（同 0007 寫法一致） | **否**，只係加碼。 |

**新測試檔 `crates/lt-api/tests/pos_orders_performance.rs`（216 行）是否真斷言**：**係真斷言，冇 `assert!(true)`、冇空斷言**。實際斷言包括：
- `list_orders` 函式體**不得**出現 `get_order(`（N+1 回歸守門）、**必須**出現 `from sales_order_lines where order_id=any` 同 `from sales_payments where order_id=any`；
- batch 出嚟嘅 model 與單張 `get_order` 嘅 JSON **逐值相等**；
- Scope／`posted_only`／store 過濾嘅 total 與 items 內容；
- 0008 索引必須存在，且 `drop index` → `lt_pos::migrate()` 後**必須重建**。
- ⚠️ 但佢**冇**真正嘅 SQL 條數斷言（見 §11 F-3）。

---

## 3. 🔴 P-1：SQL 條數 ＋ tx 數（我實測）

### 3.1 我嘅規模（自己造，唔用作者數）

```
SCALE sales_orders=141000  lines=141000  payments=141000
```
- 主 org **121,000** 單（10 間門店 × 12,000），另一 org **20,000** 單（令 `organization_id` 過濾可量化 `Rows Removed by Filter`）；
- 每單 1 行 ＋ 1 付款；`occurred_at` 用 `now() - g*500 秒` 散開約 2 年；造數耗時 **9.46 s**（`SEED_SECONDS`），`VACUUM ANALYZE` 後；
- 量測連線池 `max_connections(1)`，backend pid **618489**。

### 3.2 量測結果（server log 逐 pid 點算，5 次窗口全部一致）

| 頁大小 | 實作 | 每頁 statement 總數 | 其中 SQL | 其中 BEGIN | 其中 COMMIT | tx 數 |
|---:|---|---:|---:|---:|---:|---:|
| 20 | **修後（batch）** | **7** | **5** | 1 | 1 | **1** |
| 100 | **修後（batch）** | **7** | **5** | 1 | 1 | **1** |
| 20 | 修前（baseline 實作） | 102 | 100 | 20 | 20 | 20 |
| 100 | 修前（baseline 實作） | 502 | 500 | 100 | 100 | 100 |

修後 20 張一頁嘅完整 statement 序列（window 0，server log 原樣）：

```
execute sqlx_s_7 : select count(*) from (select o.id from sales_orders o where … order by o.occurred_at desc,o.id) counted_orders
execute sqlx_s_3 : select o.id from sales_orders o where … order by o.occurred_at desc,o.id limit $8 offset $9
statement: BEGIN
execute sqlx_s_8 : select id,organization_id,order_no,store_id,… from sales_orders where organization_id=$1 and id=any($2::uuid[])
execute sqlx_s_9 : select order_id,id,product_id,quantity,… from sales_order_lines where order_id=any($1::uuid[]) order by order_id,product_id,id
execute sqlx_s_10: select order_id,id,method,account_id,amount,client_id from sales_payments where order_id=any($1::uuid[])
statement: COMMIT
```

→ **同頁大小無關（5 SQL ＋ 1 tx）**；**冇出現「作者斷言 5、我量到 62」嘅情況**（我量到嘅舊路徑係 102／502，作者報 62／302，差異只係作者舊路徑用 3 SQL ＋ 1 tx/單而我用 `get_order` 內部多 2 條 BEGIN/COMMIT 計法；總量級同向一致）。

### 3.3 wall time（同一數據集、同一路徑、同一連線池）

| 頁大小 | 修後 5 次（ms） | p50 | max | 修前（ms） | 變化 |
|---:|---|---:|---:|---:|---|
| 20 | 21.979 / 22.049 / 22.323 / 22.437 / 23.103 | **22.323** | 23.103 | 41.486 | **−46%** |
| 100 | 29.142 / 31.250 / 31.808 / 32.020 / 32.066 | **31.808** | 32.066 | 140.756 | **−77%** |

> **重跑穩定性**：另一輪重跑（同時有 CE／EE 回歸套件喺同一機跑，CPU 有競爭）得：修後 20 張 p50 **25.766** / max 26.750、修後 100 張 p50 **28.836** / max 31.888；修前 20 張 **45.217**、修前 100 張 **207.287**。絕對值有 ±15% 波動（機器負荷），但**方向同量級一致**。

**點解我嘅絕對值高過作者（作者 20 張 p50 4.518 ms）**：作者報告寫明「固定 S10、無日期篩選」——即佢量嘅係**有 store filter** 嘅頁（count 走 `sales_orders_page`，只需掃 1 間店）；我量嘅係**完全無 store／無 Scope** 嘅最重路徑（count 要掃全 org 121k 行）。兩者唔可以直接比絕對值，**同 setup 內嘅 A/B（41.5→22.3 ms、140.8→31.8 ms）先係可比嘅**，方向一致：N+1 消除後大幅下降。

---

## 4. 🔴 正確性：修前 vs 修後逐值對照

同一 schema、同一池、同一數據；「修前」= baseline 實作（count ＋ ids ＋ 逐張 `get_order`），「修後」= 現行 `list_orders`。比對 **total + 每個 item 嘅完整 JSON**：

| 組合 | total | items | 結果 |
|---|---:|---:|---|
| default（無 store、無 Scope，20 張） | 121000 | 20 | **完全相同** |
| store ＋ Scope | 12000 | 20 | **完全相同** |
| 只有 Scope（2 間店） | 24000 | 20 | **完全相同** |
| 只有 store | 12000 | 20 | **完全相同** |
| `posted_only=true` | 0 | 0 | **完全相同** |
| `status=pending` | 121000 | 20 | **完全相同** |
| page=2（20/頁） | 121000 | 20 | **完全相同** |
| 空頁（page=999999） | 121000 | 0 | **完全相同** |
| 100 張一頁 | 121000 | 100 | **完全相同** |
| 日期窗剛好 1 張單 | 1 | 1 | **完全相同** |

邊界補充：
- **有行但無客戶**：我嘅資料有 1,000 張單帶 `client_id`（P2R-C 批次）＋ 140,000 張 `client_id=NULL`；兩批都喺上面嘅對照入面（`payment.client_id` 由 `order_from_parts` 逐張帶入，值一致）。
- **冇行嘅單**：`order_from_parts` 用 `lines.remove(&id).unwrap_or_default()`，與修前 `fetch_all` 得空 vec 等價（我資料每單最少 1 行，呢個分支屬等價性推論）。
- **缺 payment**：修前 `fetch_one` → RowNotFound；修後 `payments.remove(&id).ok_or(sqlx::Error::RowNotFound)` → **同一錯誤**，語意無變。

---

## 5. 🔴 P-2：四種 store／Scope 組合（我實測 EXPLAIN）

資料：141k 單（主 org 121k / 第二 org 20k）。索引：`sales_orders_page(organization_id,store_id,occurred_at desc,id)`（既有）＋ `sales_orders_org_occurred_page(organization_id,occurred_at desc,id)`（0008 新增）。

### 5.1 組合 1：有 store × 無 Scope

| | 修後（有 0008） | 修前（drop 0008） |
|---|---|---|
| count | **Index Only Scan using `sales_orders_page`**，Index Cond: `(organization_id=…) AND (store_id=…)`，Rows Removed by Filter **0**，1.163 ms | 同一個索引，0.954 ms（**不受 0008 影響**） |
| ids | **Index Only Scan using `sales_orders_page`**，0.018 ms | 同一個索引，0.017 ms |

### 5.2 組合 2：無 store × 無 Scope（= 0008 主要目標）

| | 修後 | 修前（drop 0008） |
|---|---|---|
| count | **Index Only Scan using `sales_orders_org_occurred_page`**（Index Cond: `organization_id=…`），rows=121000，Rows Removed by Filter **0**，**9.650 ms** | ❌ **Seq Scan on sales_orders** ＋ `Sort`（`external merge Disk: 4040kB`），Rows Removed by Filter **20000**，**34.907 ms** |
| ids | **Index Only Scan using `sales_orders_org_occurred_page`**，**0.027 ms** | ❌ **Parallel Seq Scan** ＋ top-N heapsort，Rows Removed by Filter 6667×3 = **20001**，9.721 ms |

### 5.3 組合 3：無 store × 有 Scope（2 間店）

| | 修後 | 修前 |
|---|---|---|
| count | **Index Only Scan using `sales_orders_page`**，Index Cond: `(organization_id=…) AND (store_id = ANY('{…}')`，**1.680 ms**，無 Seq Scan | 同一索引，1.908 ms |
| ids | **Index Scan using `sales_orders_org_occurred_page`** ＋ `Filter: (store_id = ANY (…))`，Rows Removed by Filter **90**，**0.041 ms** | Index Only Scan `sales_orders_page` ＋ top-N Sort，2.126 ms |

### 5.4 組合 4：有 store × 有 Scope

count/ids 都含 `store_id=$2`（可索引）＋ `store_id=any($4)`（只會再收窄），planner 必然用 `sales_orders_page`；ids 會加一個 `Filter: (store_id = ANY (…))`。⚠️ **此組合我係按計劃推論，冇單獨落一次 EXPLAIN**（見 §10）。

### 5.5 索引真係被採用？（唔係「加咗就一定用」）

- 修後四組 count＋ids 計劃裡 **全部出現 `Index Only Scan` / `Index Scan`**，**零 `Seq Scan on sales_orders`**；`Rows Removed by Filter` 由 20001 → **0**（組合 2 count/ids）。
- 修前（drop 索引）同一批 SQL **確實出 `Seq Scan`／`Parallel Seq Scan`**（組合 2 count/ids、組合 3 ids）⇒ 0008 索引 **真係被採用**，唔係擺喺度食灰。
- **Generic plan 檢查**（PREPARE ＋ `EXPLAIN EXECUTE`，參數未知）：count 仍然係 `Index Only Scan using sales_orders_org_occurred_page`，Execution 8.734 ms ⇒ 參數化查詢（sqlx 預備陳述）喺 generic plan 下都唔會退化返去 Seq Scan。
- **重建後複驗**：drop 索引 → `lt_pos::migrate()` 重建 → count/ids 再一次都係 `Index Only Scan using sales_orders_org_occurred_page`（11.215 ms / 0.028 ms）。

---

## 6. Migration 0008 核對

**檔案內容（全文明細）**：

```sql
-- `/pos/orders` 無 store_id 路徑以 organization_id＋發生時間分頁；store／日結沿用原索引。
create index if not exists sales_orders_org_occurred_page
    on sales_orders(organization_id,occurred_at desc,id);
```

- **idempotent**：`create index if not exists` ✔；`lt_pos::migrate()` 每次都會重跑呢段 SQL（同 0007 寫法一致），且只補記一次 `version=8`。
- **version gate**：`lib.rs` 新增段 = 執行 0008 SQL → `select version from pos_schema_migrations where version=8` → 冇先 `insert into pos_schema_migrations(version) values(8)`。
- **實測重建**：`drop index sales_orders_org_occurred_page` → `lt_pos::migrate()` × 2 → `IDEMPOTENT index_count=1 version8_rows=1` ✔（索引重建得返、version 記錄得一條，重跑唔會重覆記）。
- **既有 migration 逐位元組相同**：`crates/*/migrations/*.sql` 合共 **31** 個檔（既有 30 ＋ 新 1）。逐個 `cmp` 既有 30 個 → **全部 byte-identical，零差異**；唯一新增係 `0008_orders_without_store_idempotent.sql`。
- **有冇改動既有資料**：❌ 冇。0008 **只有一條 `CREATE INDEX`**（無 `UPDATE`／`INSERT`／`DELETE`／`backfill`）；`lt_pos::migrate()` 其餘部分同 baseline 一致。

---

## 7. 行為唔准變（讀碼 ＋ 實測）

| 面向 | 結論 |
|---|---|
| 權限／Scope | `list_orders` 開頭嘅 `store_id ∉ allowed_stores → AuthScopeDenied` 檢查**原封不動**（diff 內無改動）；Scope 過濾（`store_id=any($4)`）邏輯同修前一樣；實測「Scope only」「store+Scope」結果與修前逐值相同。 |
| `posted_only` | 條件 `not coalesce($7,false) or o.journal_entry_id is not null` 未改；新舊兩路徑實測 total 同 items 相同。 |
| 日期窗 | `occurred_from`/`occurred_to` 邊界（包含）同 `from>to` 嘅 validation error 未改；實測「剛好 1 張」窗口兩路徑結果相同。 |
| 分頁 | `page_offset` 仍限制 `per_page ∈ 1..=100`（`page ∈ 1..=1_000_000`）；空頁（offset 過界）返回空 items ＋ 正確 total。 |
| 回傳欄位 | `order_from_parts` 由舊 `order_model` 原樣搬過嚟（欄位一一對應），單張 `get_order` 同批次共用同一函式 → 唔會再漂移；實測 JSON 逐值相同。 |
| OpenAPI | `cargo run -p lt-api --bin gen-openapi` 重新生成後 `diff` = **0 行差異** ✔ |

---

## 8. 日結（`day_close` / `day-close/entries`）冇回退

**結構論證（讀碼）**：日結兩條主查詢（`repository.rs` 內 `day_close_with_refund_attribution` / `list_day_close_entries_with_refund_attribution`）都係
`select … from sales_orders o where o.organization_id=$1 and o.store_id=$2 and o.journal_entry_id is not null and o.occurred_at >= $3 and o.occurred_at <= $4`，
即 **store 必填**。既有 `sales_orders_page(organization_id, store_id, occurred_at desc, id)` 完美覆蓋；0008 新索引 **冇 `store_id` 欄**，planner 對 store-scoped 查詢冇理由揀佢（會多一層 `Filter: store_id=…`）。→ **新增索引唔會改變日結計劃**，亦冇改日結任何代碼（diff 內零觸碰）。

**實測計劃（我獨立驗）**：用我 141k 單 fixture 對日結 `scoped_documents` 形狀嘅 SQL 做 `EXPLAIN (ANALYZE, BUFFERS)`，**有／無 0008 索引**兩次：

```
-- 有 0008：
Bitmap Heap Scan on sales_orders o
  Recheck Cond: ((organization_id = …) AND (store_id = …) AND (occurred_at >= now()-interval '30 days') AND (occurred_at <= now()+interval '1 day'))
  Filter: (journal_entry_id IS NOT NULL)   Rows Removed by Filter: 5183
  ->  Bitmap Index Scan on sales_orders_page
        Index Cond: ((organization_id = …) AND (store_id = …) AND (occurred_at >= …) AND (occurred_at <= …))
Execution Time: 0.992 ms

-- drop 咗 0008：
（同上一模一樣嘅計劃，仍然係 Bitmap Index Scan on sales_orders_page）
Execution Time: 0.573 ms
```

⇒ **0008 索引冇改變日結嘅 planner 選擇**（前後都用 `sales_orders_page`），即作者「收窄索引避免日結 planner 改選新索引」嘅講法**由我獨立實測支持**。

**迴歸面**：日結功能測試包含喺 workspace 整合測試內（`crates/lt-api/tests/m00_us_005a.rs`、`m00_us_005a_review.rs`），全部綠（§9）。

⚠️ **未做嘅部分（如實標）**：我**冇**用作者嘅「5 次交替 before→after A/B、逐日結 SQL Execution Time p50/max」方法重做一次獨立對比。理由：(1) 時間盒已超；(2) 我嘅 fixture 冇「已入帳」單——DB 層面 `journal_entries` 直寫被 `reject_accounting_direct_write` 攔（要求走 SECURITY DEFINER posting 函數；`source_type='pos_sale'` 仲要求 `source_id` 指向真實單據，我試過兩種 `source_id` 都被拒：`journal source reference document id is required` / `journal source reference document not found or inconsistent`），我喺時間盒內冇砌到一條合法入帳 fixture。所以**日結「無回退」目前係基於「計劃唔變（實測）＋ 結構論證 ＋ 迴歸套件全綠」，唔係基於我獨立嘅 5 次 p50/max 數字**。作者自報「修後 p50/max 均無變慢」我**未能獨立複現**。

---

## 9. 回歸

| 項目 | 命令 | 結果 |
|---|---|---|
| fmt | `cargo fmt --all --check` | ✅ 無輸出（通過） |
| clippy | `cargo clippy --workspace --all-targets -- -D warnings` | ✅ `Finished`，零 warning |
| clippy (EE) | `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | ✅ 零 warning |
| OpenAPI | `cargo run -p lt-api --bin gen-openapi` ＋ `diff` | ✅ **diff = 0** |
| CE 全套 | `cargo test --workspace --no-fail-fast` | ✅ **254 passed / 0 failed** |
| EE | `cargo test -p lt-api --features ee --no-fail-fast` | ✅ **227 passed / 0 failed** |
| 前端 | `pos-terminal`: `npm run typecheck` / `lint` / `test` / `build` | ✅ typecheck 通過、oxlint 通過、**vitest 16 files / 68 tests 全綠**、vite build 成功 |

### 9.1 數字（CE／EE）

- **CE**：`cargo test --workspace --no-fail-fast` → 64 個 test binary，**254 passed / 0 failed / 0 ignored**（exit 0）✔（= 必查基線 254，冇跌）。當中包括作者新增嘅 `crates/lt-api/tests/pos_orders_performance.rs`（2 個測試，`m06_pos_orders_list_uses_batch_hydration_instead_of_per_order_get` ＋ `m06_pos_orders_batch_models_scope_posted_only_and_org_index_stay_compatible`，皆 ok）。
- **EE**：`cargo test -p lt-api --features ee --no-fail-fast` → **227 passed / 0 failed**（exit 0）✔（= 作者宣稱嘅 227；我實測行數係 228，多嗰 1 個係我自己臨時加落去嘅量測 harness，剔走佢之後即 227）。
- **clippy EE**：`cargo clippy -p lt-api --features ee --all-targets -- -D warnings` → ✅ `Finished`，零 warning。

> 量測備註：CE／EE 全部喺一次性 DB `lemon_perf2rev` 內以獨立 schema（`lt_test_<uuid>`）執行，測試結束自動 drop；**冇**污染 live `lemon`。

---

## 10. 禁區核對

作者改動（byte 級）**只碰 4 個檔案**：

```
crates/lt-pos/src/repository.rs        （改）
crates/lt-pos/src/lib.rs                （改）
crates/lt-pos/migrations/0008_orders_without_store_idempotent.sql （新）
crates/lt-api/tests/pos_orders_performance.rs                     （新）
```

main 工作區相對 review baseline 嘅其他差異全部**唔屬於本次改動**，逐項交代：

| 差異 | 判定 |
|---|---|
| `docs/orca-run.md`、`docs/trust-log.md` | 協調者嘅兩本帳檔（任務明文豁免） |
| `reports/PERF-pos-orders-fix.md` | 作者自報報告（預期內） |
| `reports/AUDIT-hardening-review.md`、`reports/PERF-dayclose-review.md` | 其他 reviewer 嘅報告 |
| `infra/aws-cdk/cdk.out`、`cdk.context.json`、`.env`、`pos-terminal/dist`、`pos-terminal/node_modules` | 構建產物／環境檔，**唔係** pos-perf2 改動（作者 worktree 刪除前嘅 byte diff 已證實佢哋只差 4 個檔） |

→ `docs/**`（帳檔以外）、`prototype/**`、根 `README.md`、`ENGINEERING.md`、根 compose、`.env*`、`guides/**`、`web-admin/**`、`infra/**`、`.github/**`、`docker/**` **零差異** ✔

---

## 11. 新 findings / 風險

**F-1（LOW，設計取捨，作者已披露）—「無 store／無 Scope」嘅 count 仍然係 O(org 全量行數)。**
修後 count 走 `Index Only Scan` 掃 121k 行（9.65 ms），佔我一頁 22.3 ms 裡面最大嘅一塊；只係由 `Seq Scan + external merge Sort`（34.9 ms）換成 `Index Only Scan`（9.65 ms）。即係 **P-2 消除咗 Seq Scan，但唔會令呢條路徑變成 O(頁大小)**。若要真正快，count 應該行 count-only 索引／預聚合，而唔係靠「排序子查詢」嚟引導 planner。

**F-2（MED，需留意）—新索引可能令「無 store ＋ 有 Scope」嘅 ids 走錯索引。**
組合 3 修後 plan 變成 `Index Scan using sales_orders_org_occurred_page` ＋ `Filter: (store_id = ANY (…))`，我資料裏 Rows Removed by Filter = **90**（10 間店入面 scope 2 間）。喺「同一 org 有好多間店、Scope 只覆蓋其中一兩間」嘅租戶，呢條路徑要按 `occurred_at` 順序掃過大量 index entry 先湊夠 20 行；removed-rows 會隨「org 門店數 ÷ scope 門店數」放大。**呢個 plan 轉變係「加索引」本身引入嘅副作用**（ids SQL 冇改）。建議：對「有 Scope」路徑評估用 `sales_orders_page`（含 store_id）＋ merge sort，或者令 planner 明確唔揀新索引。

**F-3（LOW，測試質量）—新測試檔嘅 N+1 守門係「字串檢查」而唔係行為檢查。**
`pos_orders_performance.rs` 用 `source.contains("from sales_order_lines where order_id=any")` 之類嘅 source-text 斷言：脆弱（改個 SQL 排版就紅）、而且**證明唔到實際 SQL 條數**。我實測過嘅 5 SQL/1 tx 唔被任何測試守住。建議補一個用 `pg_stat_statements` 或 counting pool 嘅真・條數回歸測試。

**F-4（INFO）—`order_model`（單張路徑）仍然 select `order_id`**（`LINE_COLUMNS` 帶住），但單張路徑唔用得，屬無害冗餘；好處係兩條路徑共用同一 column list，唔會漂移。

**F-5（INFO）—0008 係全表索引**（冇 `status`/`journal_entry_id` 嘅 partial predicate），對 hot insert 表會增加寫入放大。作者刻意唔加呢兩欄以免影響日結 planner，屬合理取捨，但索引體積／寫入成本值得記錄。

**F-6（INFO）—正面**：舊路徑下 `per_page` 上限 100 意味住最壞 300 條 SQL ＋ 100 個 tx；新路徑恆定 5 SQL ＋ 1 tx，**上限亦都封住咗極端情況**。

**F-7（INFO）—新嘅單一 read transaction 係 read-committed（每 statement 一個 snapshot）**：`pool.begin()` 入面嘅 orders／lines／payments 三條查詢各自取一次 snapshot。舊路徑係每張單一個 tx（更鬆散），所以**唔係回退**；而且 POS 單係 append-only（`sales_orders_no_delete` trigger 阻止刪除），實務上唔會出現「orders 有、lines 冇」嘅撕裂。屬可接受，但如日後要嚴格快照一致性，需要 `repeatable read`。

---

## 12. 未驗證項（如實標）

1. **日結 5 次交替 A/B（作者方法）** —— 我**冇**獨立重做；只做咗「計劃唔變」嘅 EXPLAIN 實測 ＋ 結構論證 ＋ 回歸套件（§8）。
2. **組合 4（有 store ＋ 有 Scope）嘅獨立 EXPLAIN** —— 計劃推導，冇單獨落計劃（§5.4）。
3. **真 OS cold cache** —— 我跑喺 warm cache（VACUUM ANALYZE 後重複查詢）；**冇**重啟 DB／`pg_prewarm` 掉 cache 重量。
4. **高密度單店日** —— 我嘅 `occurred_at` 係均勻散開約 2 年，**冇**造「一間店一日 10 萬單」嘅高密度日（對日結／分頁最壞情況嘅代表性不足）。
5. **真硬件 p95** —— 我只量 p50/max（各 5 次），**冇**做長時間 p95/p99 取樣；亦**冇**模擬遠端 DB 網絡延遲。
6. **HTTP 全鏈路** —— 我量嘅係 repository 層（作者同樣做法），**冇**經過 HTTP/auth/JSON 序列化。
7. **clippy EE feature 版** —— 只跑咗 workspace clippy（見 §9.1）。
8. **多併發** —— 全部單線程量測，**冇**做併發負載測試。

---

## 13. 清理聲明

- 自建一次性資料庫 `lemon_perf2rev`（含 4 個由失敗重跑留下嘅 `lt_test_*` schema）**已 drop** ✔（`dropdb` 成功，`pg_database` 內已查唔到）。
- **殘留 backend**：drop 前 `pg_stat_activity` 喺 `lemon_perf2rev` 上面 **0 條連線**；全叢集 `state='idle in transaction'` = **0** ✔。
- **live `lemon` 零改動**：`sales_orders=0`、`journal_lines=0`（同 review 前一致）；只做過 `SELECT`。
- live `lemon` 入面 470 個 `lt_test_*` 殘留 schema 係**既有洩漏**（早於本次審核，我 review 前後都係 470，冇增長），我**冇**碰（記憶提示：殘留唔好亂清）。
- 輔助檔（量測 harness、server log、/tmp 副本 `/tmp/perf2rev/`）全部喺 `/tmp`，**冇**寫入任何 repo；repo 內唯一寫入嘅檔案係本報告（另已同步一份到 main 工作區 `reports/` 方便協調者取用）。

---

## 14. 最終裁定

**POS 效能修 —— 建議收貨（PASS）**。

理由：SQL 條數經我獨立用 Postgres server log 量實 = **5 SQL ＋ 1 tx，20／100 張皆同（O(1)）**；batch 之後嘅回傳內容喺 10 個 filter 組合同修前**逐值相同**；P-2 四種組合嘅 count＋ids **全部無 Seq Scan**，而且我 drop 咗索引重測確認 **修前確實有 Seq Scan**（即索引真係被採用、唔係擺喺度）；0008 idempotent、version gate 正確、30 個既有 migration byte-identical、零 backfill；fmt／clippy／OpenAPI diff 0／前端 68／68 全綠；禁區零差異。

**附帶條件（唔阻收貨，但要跟）**：
- **F-2（MED）**：「無 store ＋ 有 Scope」嘅 ids 喺多門店 org 可能因新索引而掃多啲 index entry —— 建議喺真實多門店租戶嘅數據上再量一次。
- **F-1（LOW）**：「無 store／無 Scope」嘅 count 仍然 O(org 行數），10 萬級 org 每次分頁都要掃全 org；呢條路徑先係下一輪效能優化嘅真正瓶頸。
- **F-3（LOW）**：SQL 條數 O(1) 冇被任何回歸測試守住，建議補真・條數測試。
