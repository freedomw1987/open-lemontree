# TD-P1 — 日結效能實測 獨立驗證 review（PERF-dayclose-review）

日期：2026-12-29
審核者：獨立 reviewer（未參與實作）
工作區：`/Users/apple/orca/workspaces/open-lemontree/review-perf`（分支 `freedomw1987/review-perf`）
被審對象：`reports/PERF-dayclose.md`（作者工作區 `/Users/apple/orca/workspaces/open-lemontree/perf-dayclose`）
DB：PostgreSQL 16（`open-lemontree-postgres-1`），一次性 `lemon_perfrev`（量測）＋ `lemon_perfrev_test`（回歸測試）；兩者收尾已 drop

---

## 0. 最終裁定

**TD-P1 建議收貨（PASS），但附 2 個 MEDIUM（1 個作者已披露、1 個本次新發現）＋ 3 個 LOW。**

| 項目 | 裁定 |
|---|---|
| 效能量測可重現 | ✅ 通過（我自己重建 120,550 單／848,234 行 journal_lines，獨立跑出同量級數字） |
| 作者宣稱數字屬實 | ✅ 三組數字與我的獨立實測同一量級（誤差 <2 倍，且作者數字**略優於**我的） |
| 作者「真係喺大數據上跑」 | ✅ 內部一致（count 表 ↔ EXPLAIN rows 對得上），**不報 HIGH** |
| 「無需新 migration」 | ⚠️ **對作者實測嘅三條（全部單店釘住）查詢成立**；但 `/pos/orders` 嘅「全機構無 store 過濾」路徑**無可用索引 → Seq Scan**（本次新發現 MEDIUM-2） |
| 既有索引足夠 | ✅ day_close／entries 三條：足夠（見 §4 用到嘅索引名） |
| live 庫零改動 | ✅ 實測前後 `sales_orders`／`journal_lines`／`journal_entries`／`sales_returns`／`stock_ledger` 全部 0 |
| 既有 migration 未改 | ✅ lt-pos／lt-accounting 只有 0001–0007，無 0008；SHA-256 逐檔核對一致 |
| N+1（作者披露） | ⚠️ **確認成立**：一頁 20 張 = 62 條 SQL ＋ 20 個 transaction → MEDIUM-1 |
| 回歸 | ✅ CE 251／0（62 binaries）、EE 211／0（30 binaries）、fmt／clippy／openapi 全部綠 |

**未驗證（作者已披露，我未能獨立覆核）**：真 OS cold cache、高密度店日（單日 1,000+ 文件）、真硬件／真實流量 p95／p99。見 §9。

---

## 1. 方法與隔離

1. 自己開一次性 DB：`docker exec open-lemontree-postgres-1 createdb -U lemon lemon_perfrev`（收尾 drop）。
2. 用 `crates/*/migrations/*.sql` 逐個以 psql 套用（foundation → identity → catalog → inventory → accounting → pos → purchasing → plugins → enterprise），**冇改任何 migration 檔**。
3. 造數前先記錄 live 基線（`lemon`）：`sales_orders=0 / journal_lines=0 / journal_entries=0 / sales_returns=0 / stock_ledger=0 / stores=1`。
4. 合成資料期間對一次性 DB `disable trigger user`（journal／pos 直接寫入守衛會擋），收尾全部 `enable trigger user` 並 `ANALYZE`。
5. 量測全部用 `EXPLAIN (ANALYZE, BUFFERS)`，取 `Execution Time`；同一組查詢跑 **1 次首次觀測 ＋ 5 次熱跑**，報 p50／max。
6. **唔准寫入主工作區 `target/`**：全部 cargo 用 `CARGO_TARGET_DIR=/tmp/perfrev-target`（clippy 用 `/tmp/perfrev-clippy`）。

### 1.1 對任務指令嘅一項偏離（如實申報）

任務指令寫「`cargo test` 對 live `lemon` 跑」；**本次改為對一次性 DB `lemon_perfrev_test` 跑**（`TEST_DATABASE_URL=…/lemon_perfrev_test`）。
原因：整合測試會喺目標 DB 留低 `lt_test_*` schema（專案既有已知污染），為守住「live 零改動」邊界，改用一次性 DB 跑同一套測試。
等價性：`crates/lt-api/tests/common/mod.rs` 顯示每個測試自己 `create schema lt_test_<uuid>` → 自己套 migration → `drop schema cascade`，即係**目標 DB 只係個 admin 連線落點**，測試內容與 DB 名無關。
後果：`lemon` 嘅 `lt_test_*` schema 數目（465）**冇因本次review增加**；`pg_database` 亦無新增測試 DB。
其餘指令（禁止改檔、禁止 git 寫操作、只寫本報告、輔助檔放 `/tmp`、用過一次性 DB 並 drop）全部遵守。

---

## 2. 我自己造嘅規模（獨立，非作者數字）

```text
        table_name        |  count        （作者 fixture 對照）
--------------------------+-----------   ---------------------------
 stores                   |        10    |        10
 sales_orders             |   120550    |   200000
 journal_entries          |   121646    |   204000
 journal_lines            |   848234    |  1020000
 sales_order_lines        |   361650    |   600002
 sales_payments           |   120550    |   200000
 stock_ledger             |   121646    |   204000
 sales_returns            |     1096    |     4000
 products                 |        40    |    （作者未列）
```

- 時間跨度：`min=2023-12-31 16:00:00+00`（HKT 2024-01-01 00:00）→ `max=2026-12-31 09:03:00+00`（HKT 2026-12-31 17:03）＝**3 個 HKT 年**。
- 門店：**10 店**（S01–S10）。
- HKT 00:00–08:00 單：`hkt_0000_0800_orders = 32880`（27% 單落喺 HKT 午夜至早上 8 點，符合任務「必須含」要求）。
- 每店每日單量：10–12 張（store-day 平均 11 張）；退貨：每 10 個 store-day 1 張（1,096 張），分佈喺 10 店、唔集中喺單一店（作者 fixture 相反：4,000 張退貨全落 S10）。
- 單據組成（每張銷售單）：7 行 journal（付款科目 debit／4001 credit／4002 debit／2002 credit／4003 credit／5101 debit／1201 credit）、3 行 order line、1 筆 payment、1 行 stock ledger（pos_sale）；退貨單 4 行 journal ＋ 1 行 return line ＋ 1 行 stock ledger（pos_return），並且 **journal COGS 與 stock_ledger COGS 對得上**（同 app 嘅對帳條件一致）。

---

## 3. 我嘅計劃／耗時表

基準窗口：**HKT 2026-01-02**（UTC `2026-01-01 16:00:00` → `2026-01-02 15:59:59.999999`，兩端包含），門店 **S03**（該日 10 張單）。
查詢係由 `crates/lt-pos/src/repository.rs` **原文抽出**（day_close rows_sql :1341／COGS ledger_sql :1388／sale_count :1403／return_count :1405／entries total :1487／entries items :1496／orders total :1218／orders ids :1220）。

### 3.1 六次觀測（ms）

| 次數 | Q1 day_close 主 | Q2 COGS ledger | Q3 sale count | Q4 return count | Q5 entries total | Q6 entries items | Q7 orders total | Q8 orders ids |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 首次觀測 | 2.057 | 0.736 | 0.064 | 0.050 | 0.092 | 0.234 | 0.057 | 0.039 |
| warm 1 | 0.356 | 0.323 | 0.028 | 0.032 | 0.055 | 0.427 | 0.029 | 0.021 |
| warm 2 | 0.382 | 0.133 | 0.070 | 0.068 | 0.073 | 0.179 | 0.071 | 0.019 |
| warm 3 | 0.366 | 0.157 | 0.047 | 0.068 | 0.121 | 0.212 | 0.061 | 0.024 |
| warm 4 | 0.424 | 0.254 | 0.039 | 0.025 | 0.041 | 0.174 | 0.024 | 0.070 |
| warm 5 | 0.337 | 0.152 | 0.020 | 0.029 | 0.036 | 0.185 | 0.022 | 0.072 |

### 3.2 p50／max（5 次熱跑）

| 查詢組 | p50 (ms) | max (ms) | 預算 | 結果 |
|---|---:|---:|---:|---|
| `day_close`（Q1+Q2+Q3+Q4 合計） | **0.653** | **0.742** | p50<300、max<1s | PASS |
| `day-close/entries`（Q5+Q6） | **0.252** | **0.482** | p50<150 | PASS |
| `/pos/orders`（Q7+Q8） | **0.090** | **0.094** | p50<150 | PASS |

### 3.3 計劃判斷：係咪真用索引？

**係，而且係全部大表都係索引 path。** 首次觀測（`/tmp/perfrev/run_1.txt`）實際輸出：

- Q1 主查詢：`Index Scan using sales_orders_page`（10 rows）→ `Index Scan using journal_entries_pkey`（loops=10）→ `Index Scan using journal_lines_entry`（rows=7 × 10 loops = **70 行 journal lines**）→ `accounts` 走 `Materialize + Seq Scan`。
- Q2 COGS：`Index Scan using stock_ledger_reference`（loops=10）。
- Q3/Q4：`Index Scan using sales_orders_page` / `Index Scan using sales_returns_day_close`。
- Q6 entries items：`Index Scan using sales_orders_page` + `Index Scan using sales_payments_order_id_key`（loops=10）。
- Q7/Q8 orders：**`Index Only Scan using sales_orders_page`，`Heap Fetches: 0`**。
- **大表零 Seq Scan**（`accounts` 只有 9 行，走 seq scan 係 planner 對小表嘅正常選擇；作者報告嗰個 fixture 係 `accounts_pkey` Index Scan，屬計劃形狀差異，唔係回歸）。

**作者 0.43ms 級數係咪合理？—— 合理，但要講清楚點樣合理。**
該數字係「單店單日」嘅 **per-day 文件數**（我 10–12 張／作者 12+5 張）嘅成本：數十行 index tuple ＋ 70–85 行 journal lines，nested-loop 主動做 point lookup。所以 0.4ms 係**真係用索引嘅自然結果**，唔係「大表被掃一遍」。**但呢個數字只證明「歷史資料變多」唔會拖慢日結，並唔證明「單日交易量高」時都咁快**——後者作者已披露未測（見 §9）。

### 3.4 作者數字對照（一致 / 唔一致）

| 查詢組 | 作者 p50 | 我 p50 | 差異 | 判斷 |
|---|---:|---:|---:|---|
| `day_close` | 0.430 ms | 0.653 ms | 1.5× | **一致（同一量級）**。我嘅資料只有作者 60%（120,550 vs 200,000 單），但單日文件數相近（10 vs 17），成本由 per-day 文件數主導，故差異屬正常波動 |
| `day-close/entries` | 0.217 ms | 0.252 ms | 1.16× | **一致** |
| `/pos/orders` | 0.035 ms | 0.090 ms | 2.6× | **一致量級**（本機 0.1ms 以下，兩者都遠低預算） |
| 作者首次觀測 `day_close` | 5.230 ms | 2.907 ms | — | 一致（首次含 planning + 冷 buffer） |

**作者「真係喺大數據上跑」核對（任務必查 1 後半段）：**
作者報告 `count(*)`：`sales_orders=200,000`、`journal_lines=1,020,000`、`journal_entries=204,000`、`sales_order_lines=600,002`。
作者 §3.2 計劃：`rows=85` journal lines、`17 loops × 5 rows`、`sales_orders_page` 讀 12 rows、`sales_returns_day_close` 讀 5 rows。
核對：`204,000 entries × 5 行 = 1,020,000 journal_lines` ✅；`200,000 單 ÷ 1,096 日 ÷ 10 店 ≈ 18 張/店/日`，基準日 12 張 ✅；`600,002 order lines ÷ 200,000 單 = 3.0 行/單` ✅；`1,020,000 ÷ 204,000 = 5.0 行/entry` ✅。
→ **作者報告內部自洽，規模聲稱同 EXPLAIN 輸出對得上，不報 HIGH。**
另：作者 §3.1／§4.1／§5 各表嘅 p50 我逐格重算（warm 5 值排序取中位、max 取最大）——**全部同作者自報一致**，算術無誤。

---

## 4. 索引評估（自己判斷）

**用到嘅索引名（我嘅實測計劃）**：

| 索引 | 用喺 |
|---|---|
| `sales_orders_page` (organization_id, store_id, occurred_at desc, id) | day_close 主查詢、entries total/items、orders total/ids（Index Only Scan） |
| `sales_returns_day_close` (organization_id, occurred_at, id) | day_close / entries 嘅退貨分支 |
| `journal_lines_entry` (entry_id) | day_close 主查詢逐 entry 取行 |
| `journal_entries_pkey` | day_close 主查詢取 entry |
| `stock_ledger_reference` (reference_type, reference_id) | COGS 對帳 |
| `sales_payments_order_id_key` | entries items 逐單取付款 |
| `sales_return_lines_return_id_original_line_id_key` | entries items 退貨行聚合（本次基準日無退貨，節點 `never executed`） |
| `sales_orders_pkey` | 退貨 join 原單 |

**判斷：對「單店 + 日期窗」嘅三條日結／清單查詢，既有索引足夠，唔需要新 migration ✅**（作者結論成立）。
**但有一個作者未覆蓋嘅缺口 → MEDIUM-2，見 §10。**

---

## 5. Migration／禁區

- **無新增 migration**：`crates/lt-pos/migrations/` 只有 0001–0007；`crates/lt-accounting/migrations/` 只有 0001–0007；**無 0008** ✅
- **既有 0001–0007 逐位元組核對**（我自己 sha256，與作者報告公布值對照）：

```text
4b31482eedbc02a9e832db4f83db36e0a845c26ce5f1f5bc5fee62701ce08534  lt-pos/0006_day_close_business_time.sql
15137e8cbd1cf432f714d1682c9fd3dde340786bf3e108950efda08f6e465ee4  lt-pos/0007_day_close_indexes_idempotent.sql
67ed48b3b7229a4a50eebab47ecdcb57d8c426712ae9c156e69737b966243854  lt-accounting/0006_day_close_journal_line_lookup.sql
5333e7e809ad51cf41dbb67f164b623b8a807564b80751c54881021ba08cc92b  lt-accounting/0007_day_close_indexes_idempotent.sql
```
→ 同作者報告 §7 公布嘅值**逐字元組一致**；另外 worktree 版 vs 主工作區版 `diff -rq` → **零差異** ✅
- **禁區**：`docs/**`（`docs/orca-run.md`、`docs/trust-log.md` 有差異，但係 coordinator 兩帳檔，屬豁免）、`prototype/**`、根 `README.md`／`ENGINEERING.md`、根 compose、`.env*`、`guides/**`、`pos-terminal/**`、`web-admin/**`、`infra/**`、`.github/**`、`docker/**` → **源碼零差異**（只見主工作區多咗 `node_modules/`、`dist/`、`cdk.out/` 等未追蹤 build 產物，唔係本次作者改動）。

---

## 6. N+1（作者披露項）——我獨立核實

**量度方法：讀碼統計**（`pg_stat_statements` 喺呢個 cluster **未啟用**：`shared_preload_libraries` 空、extension 未裝；server log 亦無 statement logging → 呢兩條路都唔可行，故用碼路徑點算，任务明文准許）。

`crates/lt-pos/src/repository.rs`：

- `list_orders()` (:1195)：`total` 查詢 1 條（:1218）＋ `ids` 查詢 1 條（:1220），然後 `for id in ids { items.push(get_order(...)) }`（:1223-1225）。
- `get_order()` (:747)：`pool.begin()` → `order_row()` 1 條（:161 `select ... from sales_orders where organization_id=$1 and id=$2`）→ `order_model()` 2 條（:175 `sales_order_lines`、:201 `sales_payments`）→ `tx.commit()`。

→ **一頁 20 張單 = 2 ＋ 20×3 = 62 條 SQL ＋ 20 個 transaction**。作者披露嘅數字 **完全成立** ✅

**判斷：本機 0.035／0.090 ms 冇問題，但對「遠端 DB」係真問題 —— MEDIUM-1。**
理由：被量嘅 0.035 ms 只係 `count` ＋ `ids` 兩條嘅 **SQL 執行時間**，唔包含 60 條 hydration 查詢、20 個 BEGIN/COMMIT、JSON 序列化同網絡 round trip。喺同機 Unix socket／本機 loopback，每條 round trip 近乎零；喺跨主機 RDS／Managed PG（例如 2–20 ms RTT），**62 次 round trip 本身就係 0.12–1.24 s**，即係數量級大過作者報嘅「0.035 ms」，亦大過日結 p50 預算。SQL 端嘅 62 次係「每次 0.1 ms」→ 合計 6 ms SQL + 62 次 RTT，遠端就係 RTT 主導。

**建議（只提建議，唔改碼）**：改用 **batch hydration** —— 一次 `select ... from sales_order_lines where order_id = any($1)` 取 20 張單嘅行，再一次 `select ... from sales_payments where order_id = any($1)` 取 20 筆付款，並且用**單一 transaction** 取代 20 個 transaction。62 → 4 條 SQL、20 → 1 個 transaction；同時消除 N+1 嘅鎖／快照不一致風險。

---

## 7. live 庫零改動

| 檢查點 | `lemon` 內容 |
|---|---|
| 造數前 | `sales_orders=0 / journal_lines=0 / journal_entries=0 / sales_returns=0 / stock_ledger=0 / stores=1` |
| 量測後（drop 前） | 同上，全部 0 |
| drop 後 | 同上，全部 0 |

- 我嘅所有寫入只發生喺 `lemon_perfrev` / `lemon_perfrev_test`，兩者收尾已 drop。
- `pg_database` 現況：`lemon`、`postgres`、`template0/1` → **無我嘅殘留 DB**。
- `pg_roles`：量測前後 `lt_*` / `lt_m08_*` / `lt_shell_probe_*` 角色清單**完全一致**（migration 嘅 `create role` 全部有 `if not exists` 守衛，且角色本來已存在 → **本次無新增 cluster 級 role**）。
- `lemon` 內 `lt_test_*` schema 數目（465）**冇因本次 review 增加**（見 §1.1）。

---

## 8. 回歸

| 檢查 | 指令 | 結果 |
|---|---|---|
| fmt | `cargo fmt --all --check` | exit 0、零輸出 ✅ |
| clippy CE | `cargo clippy --workspace --all-targets -- -D warnings` | `Finished … 30.11s`，0 error／0 warning ✅ |
| clippy EE | `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | `Finished … 5.65s`，0 error／0 warning ✅ |
| CE 測試 | `cargo test --workspace --no-fail-fast` | **62 binaries／251 passed／0 failed** ✅（baseline 251，diff 0） |
| EE 測試 | `cargo test -p lt-api --features ee --no-fail-fast` | **30 binaries／211 passed／0 failed** ✅（baseline 211，diff 0） |
| OpenAPI | `cargo run -p lt-api --bin gen-openapi` → `diff -q openapi/openapi.json` | exit 0、**diff 0**（兩檔均 416,758 bytes）✅ |

（測試用 `TEST_DATABASE_URL` 指向一次性 DB，見 §1.1。）

---

## 9. 新 findings

### MEDIUM-1 — `/pos/orders` 每頁 20 張 = 62 條 SQL ＋ 20 個 transaction（作者已披露，我確認成立）
遠端 DB 情境下 RTT 主導，見 §6。建議 batch hydration（4 條 SQL／1 transaction）。

### MEDIUM-2 — **新發現**：`/pos/orders` 「全機構、無 store 過濾」路徑**冇可用索引 → Seq Scan**（作者未覆蓋）

作者三條量測全部**釘住單店**，所以「既有索引全部有效」對佢量測嘅形狀成立。但 `list_orders()` 嘅 SQL 係：

```sql
... where o.organization_id=$1 and ($2::uuid is null or o.store_id=$2)
      and (... or o.store_id=any($4)) and (... or o.occurred_at >= $5) and (... or o.occurred_at <= $6) ...
```

當 `store_id` 為空**而且** `allowed_stores` 為空（`auth.allowed_store_ids()` 對超級管理員／無門店 Scope 嘅用戶回傳 `None`）→ **完全冇 store 條件**，而 `sales_orders_page` 係 `(organization_id, store_id, occurred_at desc, id)` —— `store_id` 唔固定，`occurred_at` 就**做唔到 index bound**。

**實測（一次性 DB、20,000 單／10 店／3 年、`lemon_perfrev`）：**

```text
A：單店 ＋ 日期區間
   -> Index Only Scan using sales_orders_page
      Index Cond: (organization_id = … AND store_id = '…' AND occurred_at >= … AND occurred_at <= …)
      Heap Fetches: 11        Execution Time: 0.037 ms

B：多店（store_id = ANY(10 店)）＋ 日期區間
   -> Index Only Scan using sales_orders_page
      Index Cond: (organization_id = … AND (store_id = ANY ($0)) AND occurred_at >= … AND occurred_at <= …)
      rows=133                 Execution Time: 0.126 ms     ← 多店仍然走索引 ✅

C：全機構（無 store 過濾）＋ 日期區間
   -> Sort
        -> Seq Scan on sales_orders o
             Filter: (occurred_at >= … AND occurred_at <= … AND organization_id = …)
             Rows Removed by Filter: 19867
   Execution Time: 1.588 ms                                    ← 全表掃描 ❌

D：全機構 count（無 store 過濾）
   -> Seq Scan on sales_orders o   Rows Removed by Filter: 19867
   Execution Time: 1.181 ms
```

**影響**：成本由「單日文件數」轉為「**全機構歷史單數**」。以作者自己嘅 200,000 單規模計，C/D 兩條各約 16 ms；10 倍（2,000,000 單）就係約 160 ms ＋ 排序成本；再大就係秒級。呢條路徑係 `GET /api/v1/pos/orders?occurred_from=…&occurred_to=…`（**唔帶 store_id**），對超級管理員／區域主管（多店或無店 Scope）**係預設可達路徑**。

**建議**（只提建議，唔改碼）：新增 migration 加一個機構級索引，例如
`create index sales_orders_org_page on sales_orders(organization_id, occurred_at desc, id);`
並令 `ids` 查詢嘅 `order by o.occurred_at desc,o.id` 得以走 index（避免 Sort）；或喺 API 層面要求「跨店清單必須帶日期窗／單店」，把無日期窗嘅機構級掃描擋住。
**注意**：呢個唔影響 day_close／day-close/entries（兩者永遠釘住單一 store），所以**唔推翻作者嘅日結結論**；但佢令「**無需新 migration**」呢句對 `/pos/orders` 而言**過於樂觀**。

### LOW-1 — 首次觀測嘅「冷」唔係真 OS cold cache
作者已如實披露（「冷」＝該 SQL 首次觀測；為免影響 live 庫無 restart Postgres、無清 OS cache）。我沿用同一做法（本機亦無權清 OS cache），故**兩邊都未驗證真 cold start**。屬揭露範圍內，列 LOW。

### LOW-2 — 單店單日文件數太低，0.4ms 唔可以外推去高密度日
兩邊 fixture 都係 ~10–20 單/店/日。`day-close/entries` 嘅 `Sort` ＋ `sales_return_lines` 聚合，同 `day_close` 嘅 Rust 端 rows 聚合，都會隨**當日 rows** 增長。作者已披露未測；我亦未測（時間盒）→ LOW。

### LOW-3 — plans 形狀有差異：`accounts` 喺我呢邊係 `Seq Scan + Materialize`
`accounts` 只有 9 行，planner 揀 seq scan；作者 fixture 係 `accounts_pkey` Index Scan。屬小表統計差異，**唔影響效能結論**；但若 `accounts` 增長到成百上千行，`Join Filter`（我首次觀測 `Rows Removed by Join Filter: 335`）會開始食時間 → 值得日後留意，唔需即刻行動。

---

## 10. 未驗證項（如實標）

| 項目 | 狀態 |
|---|---|
| 真 OS cold cache／真 cold start 開機 | ❌ 未驗（作者亦未驗；避免影響 live 庫） |
| 高密度店日（單店單日 1,000–10,000 文件） | ❌ 未驗（作者已披露；我亦未驗） |
| 真硬件／真實流量 p95／p99、並發寫入、鎖競爭 | ❌ 未驗（單機 Docker Postgres、SQL 層 micro-benchmark） |
| HTTP 層完整時間（auth、JSON、hydration、網絡） | ❌ 未量（作者亦只量 SQL 層；我用碼路徑核實 N+1 條數） |
| 跨店均勻退貨分佈 | ⚠️ 我嘅 fixture 做到（退貨分散 10 店，作者 fixture 全部集中 S10）；**但兩邊都未用真實退貨分佈驗證** |
| `pg_stat_statements` 實測 N+1 | ❌ 未做（cluster 未啟用 extension；server log 無 statement logging） |
| `accounts` 增長到大量科目嘅 join 成本 | ❌ 未測（LOW-3） |

---

## 11. 清理

```sh
docker exec open-lemontree-postgres-1 dropdb -U lemon lemon_perfrev        # exit 0
docker exec open-lemontree-postgres-1 dropdb -U lemon lemon_perfrev_test   # exit 0
docker exec open-lemontree-postgres-1 psql -U lemon -d postgres -Atc \
  "select datname from pg_database where datname like 'lemon%'"
# → lemon      （只剩 live 庫，無殘留）
```

輔助檔全部留喺 `/tmp/perfrev/`（造數 SQL、量測 SQL、6 次 EXPLAIN 輸出、log），未寫入 repo。
本次 review **只新增 `reports/PERF-dayclose-review.md`** 一個檔；冇改任何程式碼／migration，冇 `git add/commit/push/stash`，冇刪任何檔。

---

## 12. 收貨建議

**PASS（TD-P1 收貨）**，理由：效能量測**可獨立重現**、作者數字屬實、既有索引對日結三條查詢**足夠**、既有 migration **逐位元組未改**、live 庫**零改動**、回歸**全綠**。
**附帶條件**（唔阻收貨，但要入 backlog）：
1. **MEDIUM-1** `/pos/orders` N+1 → batch hydration（4 條 SQL／1 transaction）。
2. **MEDIUM-2** `/pos/orders` 機構級無 store 過濾路徑 Seq Scan → 加 `(organization_id, occurred_at desc, id)` 索引，或 API 層要求跨店查詢必須帶日期窗／單店。
3. **LOW** 真 cold cache／高密度店日／真硬件 p95 仍屬未驗；建議另立壓測 story。
