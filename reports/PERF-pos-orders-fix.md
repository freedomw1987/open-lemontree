# `/pos/orders` N+1 與無 store 路徑 Seq Scan 修復實測

日期：2026-12-29  
工作區：`/Users/apple/orca/workspaces/open-lemontree/pos-perf2`  
資料庫：PostgreSQL 16.16，一次性 `lemon_perf2`（881 MB；`shared_buffers=128MB`、`work_mem=4MB`）

## 0. 結論

兩條問題均已修復：

- **P-1**：分頁 hydration 由每張單 3 條 SQL＋1 transaction，改為整頁 orders／lines／payments 各一批；**20 張與 100 張都是 5 SQL＋1 transaction**。20 張 p50 **31.960 → 4.518 ms**，100 張 p50 **130.807 → 8.869 ms**。
- **P-2**：新增 idempotent 0008 索引 `sales_orders_org_occurred_page(organization_id,occurred_at desc,id)`；完全無 store／Scope 的 total 使用無 LIMIT 的排序子查詢，令其與 ids 都選用新索引。其他路徑保留原 count，避免額外 Sort。**四種 store／Scope 組合的 count＋ids 均無 `sales_orders` Seq Scan**。
- 無 store／無 Scope ids：**19.569 → 0.028 ms**；`Rows Removed by Filter` 由三個 workers 各 6,667（合計 **20,001**）降至 **0**。
- `day_close`／`day-close/entries` 以作者相同的 `EXPLAIN (ANALYZE,BUFFERS)` SQL Execution Time 方法做五組正／反次序交替 A/B；修後 p50／max 均沒有變慢。
- 行為驗證：同一頁 20／100 張的 order IDs 及完整 JSON model 修前後逐值相同；Scope、`posted_only`、行排序及回傳欄位有整合探針。

指定必讀的 `reports/PERF-dayclose-review.md` 在本 worktree 及同項目其他 worktree 均不存在，因此無法假稱已讀；本報告以任務列出的 reviewer 發現及現有 `reports/PERF-dayclose.md` 為基線，並重新實測。

## 1. 改動

### 1.1 Batch hydration

`crates/lt-pos/src/repository.rs`：

1. total、頁 IDs 維持兩條查詢；
2. 非空頁只開 **一個 read transaction**；
3. `sales_orders ... id=any($2::uuid[])`、`sales_order_lines ... order_id=any($1::uuid[])`、`sales_payments ... order_id=any($1::uuid[])` 各查一次；
4. Rust 以 `BTreeMap` 組裝，按原頁 IDs 順序回傳；每張單 lines 仍是 `product_id,id` 排序；空頁只有 total＋ids 兩條 SQL、不開 hydration transaction；
5. 單張 `get_order()` 與批次路徑共用 `order_from_parts()`，避免欄位映射漂移。

只有完全無 `store_id` 且無 allowed-store Scope 時，total 使用以下形狀；**沒有任意 LIMIT**，所以 count 語意不變：

```sql
select count(*) from (
  select o.id from sales_orders o
  where ...原篩選...
  order by o.occurred_at desc,o.id
) counted_orders;
```

其餘三種組合沿用原 total SQL，不增加 Sort。

### 1.2 新 migration

`crates/lt-pos/migrations/0008_orders_without_store_idempotent.sql` 全內容：

```sql
-- `/pos/orders` 無 store_id 路徑以 organization_id＋發生時間分頁；store／日結沿用原索引。
create index if not exists sales_orders_org_occurred_page
    on sales_orders(organization_id,occurred_at desc,id);
```

`lt_pos::migrate()` 與 0007 一樣每次執行 idempotent SQL，再補記 version=8；整合測試實際 drop 新索引後重跑 migrate，成功重建。收窄索引不含 store／status／journal欄，避免日結 planner 改選新索引；最終日結仍用既有 `sales_orders_page`。

## 2. 隔離、造數與量測方法

1. 開始前 live `lemon`：`sales_orders=0`、`journal_lines=0`。
2. `createdb lemon_perf2`；只用正式 `lt-server` migration runner 套用全部 migration，綁 `127.0.0.1:0` 後 SIGTERM。
3. 暫時 drop 0008 以保留修前計劃；用 `generate_series` 造數，只在一次性 DB 暫停相關觸發器，完成後全部重新啟用、`VACUUM ANALYZE`。
4. 另一 organization 有 20,000 單，令 organization filter 的 removed rows 可量化；journal debit／credit 全部平衡。
5. P-1 修前路徑逐字重現舊 `total + ids + 每 id get_order()`；修後呼叫正式 `list_orders()`。固定 S10、無日期篩選，隔離 hydration 差異。
6. 每種頁大小使用 **單一 DB connection**、session `log_statement=all`，記錄 `pg_backend_pid()`；一次 warm-up 後量 5 次 Rust repository wall time。每個 PID 的 `execute ... select/with` 減去一次 PID 查詢再除以 6（warm＋5），得每頁 SQL 數；`statement: BEGIN`／`COMMIT` 同法得 transaction 數。
7. P-2 對正式 SQL 做 prepared `EXPLAIN (ANALYZE,BUFFERS) EXECUTE`，四種組合均貼 count＋ids。
8. 日結沿用作者方法，以 SQL `Execution Time` 計五組 p50／max；五組交替 before→after／after→before，降低負載與先後次序偏差。P-1 wall time 不是 HTTP auth／JSON serialization 時間。

### 2.1 實際規模與耗時

```text
stores=11（主 org 10＋另一 org 1）
sales_orders=220000（主 org 200000＋另一 org 20000）
sales_order_lines=660000
sales_payments=220000
journal_entries=220000
journal_lines=1100000
stock_ledger=220000
unbalanced_entries=0
```

- 主 org 時間範圍：`2024-01-01 00:00:00+00` 至 `2026-12-30 05:52:47+00`，跨三個曆年。
- 主 org HKT 00:00–08:00 單：**66,725**；HKT `2026-01-02` 的 S10：**30 sales／0 returns**，所以日結主查詢回 150 journal lines。
- 主 fixture 寫入＋ANALYZE command wall **12.37 s**；另一 org **1.85 s**；合計 **14.22 s**。0008 初次建立約 **0.20 s**。
- 本 fixture 沒有合成退貨；退貨與日結語意由既有 M06 25 條真 DB 測試覆蓋，不把此 fixture 當成退貨分布壓測。

## 3. P-1：SQL／transaction 與 wall time 對照

| 頁大小 | 階段 | SQL／頁 | tx／頁 | 5 次 wall time（ms） | p50 | max |
|---:|---|---:|---:|---|---:|---:|
| 20 | 修前 | **62** | **20** | 32.795, 32.200, 31.634, 31.960, 26.142 | **31.960** | **32.795** |
| 20 | 修後 | **5** | **1** | 4.206, 4.518, 4.488, 4.534, 4.630 | **4.518** | **4.630** |
| 100 | 修前 | **302** | **100** | 134.541, 130.807, 129.374, 129.912, 139.034 | **130.807** | **139.034** |
| 100 | 修後 | **5** | **1** | 8.671, 8.514, 8.869, 8.869, 9.236 | **8.869** | **9.236** |

原始 log 計數：

```text
before20: select executes=373，減 PID 查詢 1 → 372/6=62；BEGIN=120/6=20
before100: select executes=1813，減 PID 查詢 1 → 1812/6=302；BEGIN=600/6=100
after20: select executes=31，減 PID 查詢 1 → 30/6=5；BEGIN=6/6=1
after100: select executes=31，減 PID 查詢 1 → 30/6=5；BEGIN=6/6=1
```

因此 SQL 數與頁大小無關（O(1)）；20／100 張 p50 分別下降約 **85.9%／93.2%**。本地 DB wall time 已含實際查詢 round trips，但沒有模擬遠端 DB 網絡。

## 4. P-2：四種組合計劃

下表是同一資料的修前→修後 Execution Time；索引名與 removed rows 以實際計劃為準。

| store | Scope | SQL | 修前計劃／ms | 修後計劃／ms |
|---|---|---|---|---|
| 有 | 無 | count | `sales_orders_page` Index Only／4.022 | `sales_orders_page` Index Only／6.853 |
| 有 | 無 | ids | `sales_orders_page` Index Only／0.025 | `sales_orders_page` Index Only／0.018 |
| 有 | 有 | count | `sales_orders_page` Index Only／1.851 | `sales_orders_page` Index Only／1.995 |
| 有 | 有 | ids | `sales_orders_page` Index Only／0.020 | `sales_orders_page` Index Only／0.018 |
| 無 | 無 | count | **Parallel Seq Scan**／17.635；removed=20,001 | `sales_orders_org_occurred_page` Index Only／30.062；removed=0 |
| 無 | 無 | ids | **Parallel Seq Scan**／19.569；removed=20,001 | `sales_orders_org_occurred_page` Index Only／0.028；removed=0 |
| 無 | 有 | count | `sales_orders_page` Index Only／1.653 | `sales_orders_page` Index Only／2.030 |
| 無 | 有 | ids | `sales_orders_page` Index Only＋top-N sort／2.168 | `sales_orders_org_occurred_page` Index Scan／0.103；removed=171 |

完全無 Scope 的 total 要讀全 org 200k rows，index-only full scan 本次比 parallel Seq Scan 慢（30.062 vs 17.635 ms），但分頁 ids 從 19.569 降至 0.028 ms，且整頁 N+1 已大幅消除；這個 count trade-off 如實保留在殘留風險。無 store＋有 Scope ids 為了避免全門店 sort 改用新索引，會過濾 171 個其他店 index entries，但時間由 2.168 降至 0.103 ms。

### 4.1 修前無 store／無 Scope（原始關鍵計劃）

```text
count:
Finalize Aggregate (actual time=16.293..17.584 rows=1 loops=1)
  Buffers: shared hit=774 read=7375
  -> Gather (actual time=16.233..17.579 rows=3 loops=1)
       -> Partial Aggregate
            -> Parallel Seq Scan on sales_orders o
               (actual time=0.016..12.013 rows=66667 loops=3)
               Filter: organization_id = 主 org
               Rows Removed by Filter: 6667
Execution Time: 17.635 ms

ids:
Limit (actual time=18.071..19.534 rows=20 loops=1)
  Buffers: shared hit=958 read=7279
  -> Gather Merge
       -> Sort (top-N heapsort)
            -> Parallel Seq Scan on sales_orders o
               (actual time=0.009..11.370 rows=66667 loops=3)
               Filter: organization_id = 主 org
               Rows Removed by Filter: 6667
Execution Time: 19.569 ms
```

### 4.2 修後四組 `EXPLAIN (ANALYZE,BUFFERS)` 關鍵行

```text
[store=yes scope=no COUNT]
Aggregate (actual time=6.831..6.833 rows=1 loops=1)
  Buffers: shared hit=5 read=332
  -> Index Only Scan using sales_orders_page on sales_orders o
     (actual time=0.051..6.214 rows=20000 loops=1)
     Index Cond: organization_id = 主 org AND store_id = S10
     Heap Fetches: 0
Execution Time: 6.853 ms

[store=yes scope=no IDS]
Limit (actual time=0.009..0.011 rows=20 loops=1)
  Buffers: shared hit=4
  -> Index Only Scan using sales_orders_page on sales_orders o
     (actual time=0.008..0.009 rows=20 loops=1)
     Index Cond: organization_id = 主 org AND store_id = S10
     Heap Fetches: 0
Execution Time: 0.018 ms

[store=yes scope=yes COUNT]
Aggregate (actual time=1.986..1.987 rows=1 loops=1)
  Buffers: shared hit=337
  -> Index Only Scan using sales_orders_page on sales_orders o
     (actual time=0.005..1.368 rows=20000 loops=1)
     Index Cond: organization_id = 主 org AND store_id = ANY(scope) AND store_id = S10
     Heap Fetches: 0
Execution Time: 1.995 ms

[store=yes scope=yes IDS]
Limit (actual time=0.008..0.010 rows=20 loops=1)
  Buffers: shared hit=4
  -> Index Only Scan using sales_orders_page on sales_orders o
     (actual time=0.008..0.009 rows=20 loops=1)
     Index Cond: organization_id = 主 org AND store_id = S10
     Heap Fetches: 0
Execution Time: 0.018 ms

[store=no scope=no COUNT]
Aggregate (actual time=30.051..30.052 rows=1 loops=1)
  Buffers: shared hit=1 read=1431
  -> Index Only Scan using sales_orders_org_occurred_page on sales_orders o
     (actual time=0.029..24.492 rows=200000 loops=1)
     Index Cond: organization_id = 主 org
     Heap Fetches: 0
Execution Time: 30.062 ms

[store=no scope=no IDS]
Limit (actual time=0.012..0.014 rows=20 loops=1)
  Buffers: shared hit=4
  -> Index Only Scan using sales_orders_org_occurred_page on sales_orders o
     (actual time=0.012..0.013 rows=20 loops=1)
     Index Cond: organization_id = 主 org
     Heap Fetches: 0
Execution Time: 0.028 ms

[store=no scope=yes COUNT]
Aggregate (actual time=2.020..2.020 rows=1 loops=1)
  Buffers: shared hit=337
  -> Index Only Scan using sales_orders_page on sales_orders o
     (actual time=0.008..1.528 rows=20000 loops=1)
     Index Cond: organization_id = 主 org AND store_id = ANY(scope)
     Heap Fetches: 0
Execution Time: 2.030 ms

[store=no scope=yes IDS]
Limit (actual time=0.023..0.093 rows=20 loops=1)
  Buffers: shared hit=4 read=8
  -> Index Scan using sales_orders_org_occurred_page on sales_orders o
     (actual time=0.023..0.092 rows=20 loops=1)
     Index Cond: organization_id = 主 org
     Filter: store_id = ANY(scope)
     Rows Removed by Filter: 171
Execution Time: 0.103 ms
```

以上八個計劃沒有 `sales_orders` Seq Scan。

## 5. 行為不變與日結無回歸

### 5.1 行為探針

- 在 220k fixture 上直接比較舊實作與新實作：20／100 張均輸出 `same_order_ids_and_models=true,total=20000`；比較是完整 `serde_json::Value`，不只是 IDs。
- `crates/lt-api/tests/pos_orders_performance.rs` 兩個探針：
  - 防止 `list_orders()` 再逐張 `get_order()`，並要求 lines／payments 批次 SQL；
  - 兩店三張 pending 單驗證完整 batch model 等於逐張 `get_order()`、有／無 store filter、allowed-store Scope、`posted_only=true` 不混入 pending、0008 drop 後 migrate 重建。
- TDD 紅：`cargo test -p lt-api --test pos_orders_performance --no-fail-fast` → **0 passed／2 failed**（逐張 get_order、缺索引）。
- TDD 綠：同一指令最終 → **2 passed／0 failed**。

### 5.2 日結五組交替 A/B

S10、HKT `2026-01-02`；每輪 `day_close` 是主 journal rows＋COGS ledger＋sale count＋return count 四條 SQL 合計，entries 是 total＋20 items 兩條 SQL 合計。奇數組 before→after，偶數組 after→before。

| 查詢 | 修前五輪合計（ms） | 修後五輪合計（ms） | 修前 p50／max | 修後 p50／max |
|---|---|---|---|---|
| `day_close` | 2.179, 0.515, 0.459, 0.429, 0.663 | 0.793, 0.486, 0.430, 0.430, 0.477 | **0.515／2.179** | **0.477／0.793** |
| `day-close/entries` | 0.598, 0.204, 0.194, 0.167, 0.293 | 0.307, 0.197, 0.179, 0.181, 0.280 | **0.204／0.598** | **0.197／0.307** |

修後 sale_count=30、return_count=0、gross=2700、COGS=300，entries total=30，與修前一致。最終主日結及 entries 都仍用 `sales_orders_page`；另由既有 M06 測試確認退貨、`posted_only`、日結與明細對帳語意不變。

## 6. Migration、測試與禁區

### 6.1 既有 migration 位元組不變

開始前對 POS／accounting 0001–0007 共 14 檔記錄 SHA-256；最終 `shasum -a 256 -c` **14／14 OK**。重點雜湊：

```text
4b31482eedbc02a9e832db4f83db36e0a845c26ce5f1f5bc5fee62701ce08534  POS 0006
15137e8cbd1cf432f714d1682c9fd3dde340786bf3e108950efda08f6e465ee4  POS 0007
67ed48b3b7229a4a50eebab47ecdcb57d8c426712ae9c156e69737b966243854  accounting 0006
5333e7e809ad51cf41dbb67f164b623b8a807564b80751c54881021ba08cc92b  accounting 0007
```

### 6.2 實跑結果

- `cargo fmt --all --check`：exit 0、零輸出。
- `cargo clippy --workspace --all-targets -- -D warnings`：exit 0，**0 error／0 warning**。
- `cargo clippy -p lt-api --features ee --all-targets -- -D warnings`：exit 0，**0 error／0 warning**。
- `cargo test --workspace --no-fail-fast`：逐 binary 實跑，**52 test binaries／254 passed／0 failed**；baseline 51／252，Diff=+2 新探針、既有 252 無跌。
- `cargo test -p lt-api --features ee --no-fail-fast`：**31 test binaries／227 passed／0 failed**；baseline 30／225，Diff=+2。
- 全量 workspace 合共跑 3 次（1 baseline＋2 修正後），沒有超過限制；所有命令前台非 watch。
- `gen-openapi` 輸出 `/tmp/pos-perf2-openapi.json`，與 `openapi/openapi.json` **diff 0**；Redocly：`Woohoo! Your API description is valid.`
- `cd pos-terminal && npm ci`：171 packages、0 vulnerabilities；typecheck／oxlint 全過；**16 test files／68 tests passed**；Vite build 成功。
- 本任務寫入只有：`repository.rs`、`lt-pos/src/lib.rs`、0008、新探針、這份報告。根 README 的既有 diff 不是本任務產生；`docs/**`、`prototype/**`、根 `README.md`／`ENGINEERING.md`／compose、`.env*`、`guides/**`、`web-admin/**`、`infra/**`、`.github/**`、`docker/**` 零寫入；沒有 `git add/commit/push/stash`，沒有跑根 compose。

## 7. 殘留風險／未驗範圍

1. 完全無 store／Scope 的 total 必須精確數全 org；為滿足不 Seq Scan，本次 index-only full scan 比 parallel Seq Scan 慢。大 org 的 total 仍是 O(org rows)，不是 O(page)；若需再優化，應另做可證明一致性的計數策略，不能用估計數冒充 total。
2. 真 OS cold cache 未驗；沒有 restart 共用 Postgres 或清 OS cache。`EXPLAIN` 有 shared read/hit，但主要是熱跑。
3. 高密度單店日（例如每日 1,000–10,000 docs）、retained mode、並發寫入／鎖競爭未驗。
4. 遠端 DB 真網絡未驗；O(1) SQL／transaction 已證明，但遠端 p95／p99 改善幅度仍需 production-like network 實測。
5. 合成 fixture 沒有退貨，亦非真實商戶資料分布；日結退貨行為由整合測試保證，不等於高密度退貨壓測。
6. 本報告量 Rust repository wall time 與 SQL Execution Time，不是完整 HTTP auth／JSON serialization，也不是真實流量負載測試。

## 8. 清理與 live 零改動

已實際執行 `dropdb lemon_perf2`；`pg_database` 查詢零 rows。另只刪除首次 TDD 紅跑留下、以 `perf-batch-*` 明確辨認的本任務測試 schema，沒有刪其他 DB／schema。live `lemon` 的 `sales_orders`／`journal_lines` 在開始前、drop 前及 drop 後均為 **0／0**。
