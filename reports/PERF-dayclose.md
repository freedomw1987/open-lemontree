# TD-P1 — 日結效能實測（production-scale）

日期：2026-12-29  
工作區：`/Users/apple/orca/workspaces/open-lemontree/perf-dayclose`  
資料庫：PostgreSQL 16.16，一次性 `lemon_perf`（879 MB；`shared_buffers=128MB`、`work_mem=4MB`）

## 0. 結論

**既有索引有效，三組查詢全部達到效能預算；沒有新增 migration，也沒有修改任何既有 migration。**

| 查詢（S10、HKT 2026-01-02） | 首次觀測 | 熱跑 5 次 p50 | 熱跑 max | 預算 | 結果 |
|---|---:|---:|---:|---:|---|
| `day_close`：主查詢＋COGS＋sale/return count 四條 SQL 合計 | 5.230 ms | **0.430 ms** | **0.507 ms** | p50 <300 ms、max <1 s | PASS |
| `day-close/entries`：total＋20 筆 items SQL 合計 | 3.265 ms | **0.217 ms** | **0.283 ms** | p50 <150 ms | PASS |
| `/pos/orders`：total＋20 筆 ids SQL 合計 | 0.068 ms | **0.035 ms** | **0.045 ms** | p50 <150 ms | PASS |

- `sales_orders_page`、`sales_returns_day_close`、`journal_lines_entry`、`stock_ledger_reference` 都被實際採用；核心查詢沒有 Seq Scan。
- `journal_lines_entry` 不再只是「小 fixture 有索引但未證明會用」：本次主查詢實際為 **Index Scan，17 loops × 5 rows = 85 journal lines**。
- `/pos/orders` 有既有 **N+1 hydration**：一頁 20 張最多是 **62 條 SQL＋20 個 transaction**。本表的 0.035 ms 只涵蓋 count＋ids，**不是完整 HTTP／Rust hydration 時間**；這是殘留風險，不改語意、不在本任務順手重構。
- 「冷」是指該 SQL 首次觀測執行；沒有為了清 cache 而 restart 共用 Postgres 或清 OS cache，以免影響 live 庫。首次 `day_close` 有 `shared read=157`，其後全部 `shared hit`，但仍不宣稱是整機真正冷開機。

## 1. 方法與隔離

1. 開始前 live 庫基線：`select count(*) from sales_orders` = **0**。
2. `docker exec open-lemontree-postgres-1 createdb -U lemon lemon_perf`。
3. 只在 `lemon_perf` 用正式 `lt-server` migration runner 套用全部 migration；server 綁 `127.0.0.1:0`，migrate 後由 timeout 送 SIGTERM，正常關閉。
4. 用 `generate_series` 批次 INSERT 合成資料；只在一次性 DB 暫停相關觸發器，完成後全部重新啟用並 `ANALYZE`。journal debit/credit 平衡，COGS 另有 stock ledger。
5. 初次量度發現合成資料 `source_id` 少了 UUID hyphen，令 app 的 `source_id=d.id::text` 對不上；已把一次性 DB 的 `source_id` 修正為標準 UUID 字串後重跑。這是造數問題，不是產品查詢問題；最終主查詢回 85 行。
6. 基準窗口：HKT `2026-01-02 00:00:00` 至 `2026-01-02 23:59:59.999999`，即 UTC `2026-01-01 16:00:00` 至 `2026-01-02 15:59:59.999999`（兩端包含，與 app 一致）。S10 當日 **12 sales＋5 returns**；12 張銷售全部落在 HKT 00:00–08:00。
7. 每組先做首次觀測，再做 5 次熱跑；每條都是 `EXPLAIN (ANALYZE, BUFFERS) EXECUTE ...`，以 PostgreSQL `Execution Time` 計 p50／max。

## 2. 造數規模與耗時

實際 `count(*)`：

```text
        table_name        |  count
--------------------------+---------
 stores                   |      10
 sales_return_lines       |    4000
 sales_returns            |    4000
 sales_payments           |  200000
 journal_entries          |  204000
 stock_ledger             |  204000
 sales_orders             |  200000
 sales_order_lines        |  600002
 journal_lines            | 1020000
 journal_lines_pos_return |   20000
 journal_lines_pos_sale   | 1000000
```

時間範圍與時區覆蓋：

```text
min=2024-01-01 00:06:55+00
max=2026-12-31 23:58:32+00
hkt_0000_0800_orders=66668
```

| 階段 | 實際寫入 | 耗時 |
|---|---|---:|
| 1：基礎主檔＋sale entries＋orders | 200,000＋200,000 | **4.17 s** |
| 2：sale lines＋payments＋sale journal lines | 600,002＋200,000＋1,000,000 | **15.01 s** |
| 3：returns＋return lines＋return journal lines | 4,000＋4,000＋20,000 | **0.76 s** |
| 4：stock ledger＋ANALYZE＋核數 | 204,000 | **3.40 s** |
| **合計** |  | **23.34 s** |

主要 table 總大小（含索引）：`journal_lines=268MB`、`journal_entries=187MB`、`sales_orders=121MB`、`sales_returns=2376kB`。

**合成偏差（限制）**：退貨用 `g % 50 = 0` 抽樣，剛好與門店公式相關，所以 4,000 張退貨全部在 S10。整體退貨率確為 2%、銷售均分 10 店，基準日也刻意選 S10；但不能把這個 fixture 當成「每店均勻退貨」的證據。

## 3. `day_close` 實測

### 3.1 五次熱跑明細（ms）

| 次數 | 主 journal rows | COGS ledger | sale count | return count | 合計 |
|---|---:|---:|---:|---:|---:|
| 首次觀測 | 3.967 | 1.190 | 0.026 | 0.047 | **5.230** |
| warm 1 | 0.330 | 0.113 | 0.026 | 0.038 | **0.507** |
| warm 2 | 0.255 | 0.116 | 0.025 | 0.034 | **0.430** |
| warm 3 | 0.240 | 0.101 | 0.030 | 0.036 | **0.407** |
| warm 4 | 0.281 | 0.101 | 0.020 | 0.032 | **0.434** |
| warm 5 | 0.199 | 0.112 | 0.017 | 0.027 | **0.355** |
| **熱跑 p50** | **0.255** |  |  |  | **0.430** |
| **熱跑 max** | **0.330** |  |  |  | **0.507** |

### 3.2 首次主查詢 `EXPLAIN (ANALYZE, BUFFERS)`（完整計劃）

```text
 Nested Loop  (cost=1.41..248.70 rows=5 width=75) (actual time=0.732..3.810 rows=85 loops=1)
   Buffers: shared hit=292 read=157 dirtied=9
   ->  Nested Loop  (cost=1.26..247.88 rows=5 width=59) (actual time=0.162..3.167 rows=85 loops=1)
         Buffers: shared hit=124 read=155 dirtied=8
         ->  Nested Loop  (cost=0.84..247.03 rows=1 width=64) (actual time=0.109..0.943 rows=17 loops=1)
               Buffers: shared hit=98 read=45 dirtied=8
               ->  Append  (cost=0.42..86.29 rows=19 width=64) (actual time=0.052..0.487 rows=17 loops=1)
                     Buffers: shared hit=10 read=32
                     ->  Subquery Scan on "*SELECT* 1"  (cost=0.42..38.80 rows=18 width=64) (actual time=0.051..0.225 rows=12 loops=1)
                           Buffers: shared read=15
                           ->  Index Scan using sales_orders_page on sales_orders o  (cost=0.42..38.62 rows=18 width=72) (actual time=0.050..0.220 rows=12 loops=1)
                                 Index Cond: organization_id + store_id + occurred_at range
                                 Filter: (journal_entry_id IS NOT NULL)
                                 Buffers: shared read=15
                     ->  Subquery Scan on "*SELECT* 2"  (cost=0.70..47.39 rows=1 width=64) (actual time=0.114..0.258 rows=5 loops=1)
                           Buffers: shared hit=10 read=17
                           ->  Nested Loop  (cost=0.70..47.38 rows=1 width=72) (actual time=0.114..0.257 rows=5 loops=1)
                                 Buffers: shared hit=10 read=17
                                 ->  Index Scan using sales_returns_day_close on sales_returns r  (cost=0.28..13.62 rows=4 width=48) (actual time=0.071..0.116 rows=5 loops=1)
                                       Index Cond: organization_id + occurred_at range
                                       Filter: (journal_entry_id IS NOT NULL)
                                       Buffers: shared read=7
                                 ->  Index Scan using sales_orders_pkey on sales_orders ro  (cost=0.42..8.44 rows=1 width=16) (actual time=0.027..0.027 rows=1 loops=5)
                                       Index Cond: (id = r.original_order_id)
                                       Filter: store_id = S10
                                       Buffers: shared hit=10 read=10
               ->  Index Scan using journal_entries_pkey on journal_entries e  (cost=0.42..8.45 rows=1 width=62) (actual time=0.026..0.026 rows=1 loops=17)
                     Index Cond: (id = "*SELECT* 1".journal_entry_id)
                     Filter: organization_id + source_type + source_id
                     Buffers: shared hit=72 read=13 dirtied=8
         ->  Index Scan using journal_lines_entry on journal_lines l  (cost=0.42..0.80 rows=5 width=43) (actual time=0.057..0.130 rows=5 loops=17)
               Index Cond: (entry_id = e.id)
               Buffers: shared hit=26 read=110
   ->  Index Scan using accounts_pkey on accounts a  (cost=0.15..0.17 rows=1 width=48) (actual time=0.007..0.007 rows=1 loops=85)
         Index Cond: (id = l.account_id)
         Buffers: shared hit=168 read=2 dirtied=1
 Planning:
   Buffers: shared hit=810 read=66
 Planning Time: 5.567 ms
 Execution Time: 3.967 ms
```

> 為方便審閱，上面逐字保留 node、actual rows／loops、buffers 與耗時；只將很長的 UUID 常數條件縮寫成欄位說明。原始 psql 輸出在工作期間存於 `/tmp/dayclose_plan.txt`。

warm 1 的關鍵原始行：

```text
Nested Loop (actual time=0.039..0.251 rows=85 loops=1)
Buffers: shared hit=434
-> Index Scan using journal_lines_entry on journal_lines l
   (actual time=0.003..0.006 rows=5 loops=17)
   Index Cond: (entry_id = e.id)
   Buffers: shared hit=136
Planning Time: 0.570 ms
Execution Time: 0.330 ms
```

COGS 首次亦使用索引：

```text
-> Index Scan using stock_ledger_reference on stock_ledger l
   (actual time=0.034..0.034 rows=1 loops=17)
Execution Time: 1.190 ms
```

## 4. `/pos/day-close/entries` 實測

### 4.1 total＋items（一頁上限 20；本日實際 17 筆）

| 次數 | total (ms) | items (ms) | 合計 (ms) |
|---|---:|---:|---:|
| 首次觀測 | 0.424 | 2.841 | **3.265** |
| warm 1 | 0.080 | 0.203 | **0.283** |
| warm 2 | 0.060 | 0.157 | **0.217** |
| warm 3 | 0.056 | 0.143 | **0.199** |
| warm 4 | 0.061 | 0.143 | **0.204** |
| warm 5 | 0.066 | 0.158 | **0.224** |
| **熱跑 p50** | 0.061 | 0.157 | **0.217** |
| **熱跑 max** | 0.080 | 0.203 | **0.283** |

首次 items 計劃關鍵段（實際輸出）：

```text
Limit  (cost=247.90..247.94 rows=19 width=318) (actual time=2.699..2.701 rows=17 loops=1)
  -> Sort (actual time=2.698..2.699 rows=17 loops=1)
       Sort Key: entries.occurred_at DESC, entries.id
       -> Append (actual time=0.402..2.651 rows=17 loops=1)
            -> Nested Loop (actual time=0.402..2.260 rows=12 loops=1)
                 -> Index Scan using sales_orders_page on sales_orders o
                    (actual time=0.008..0.018 rows=12 loops=1)
                 -> Index Scan using sales_payments_order_id_key on sales_payments p
                    (actual time=0.185..0.185 rows=1 loops=12)
            -> Nested Loop (actual time=0.116..0.388 rows=5 loops=1)
                 -> Index Scan using sales_returns_day_close on sales_returns r
                    (actual time=0.009..0.012 rows=5 loops=1)
                 -> Index Scan using sales_orders_pkey on sales_orders ro
                    (actual time=0.003..0.003 rows=1 loops=5)
                 -> Index Scan using sales_payments_order_id_key on sales_payments p_1
                    (actual time=0.047..0.047 rows=1 loops=5)
                 -> Index Scan using sales_return_lines_return_id_original_line_id_key
                    on sales_return_lines rl (actual time=0.020..0.020 rows=1 loops=5)
Planning Time: 1.688 ms
Execution Time: 2.841 ms
```

首次 total 同樣是 `sales_orders_page`＋`sales_returns_day_close`＋`sales_orders_pkey`，回 17，`Execution Time: 0.424 ms`；沒有 Seq Scan。

## 5. `/pos/orders` 日期分頁實測

| 次數 | total (ms) | ids (ms) | 合計 (ms) |
|---|---:|---:|---:|
| 首次觀測 | 0.055 | 0.013 | **0.068** |
| warm 1 | 0.019 | 0.012 | **0.031** |
| warm 2 | 0.023 | 0.022 | **0.045** |
| warm 3 | 0.023 | 0.012 | **0.035** |
| warm 4 | 0.014 | 0.011 | **0.025** |
| warm 5 | 0.017 | 0.018 | **0.035** |
| **熱跑 p50** | 0.019 | 0.012 | **0.035** |
| **熱跑 max** | 0.023 | 0.022 | **0.045** |

首次 ids 計劃：

```text
Limit  (cost=0.42..4.87 rows=18 width=24) (actual time=0.006..0.007 rows=12 loops=1)
  Buffers: shared hit=4
  -> Index Only Scan using sales_orders_page on sales_orders o
       (cost=0.42..4.87 rows=18 width=24) (actual time=0.006..0.006 rows=12 loops=1)
       Index Cond: organization_id + store_id + occurred_at range
       Heap Fetches: 0
Planning Time: 0.132 ms
Execution Time: 0.013 ms
```

total 也是 `Index Only Scan using sales_orders_page`，12 rows，`Execution Time: 0.055 ms`。

## 6. Scope／重複查詢檢查

### 6.1 organization／store 過濾

**未發現缺 scope 導致跨門店掃描。**

- `day_close` 主查詢：sales 有 `organization_id＋store_id`；returns 有 `organization_id`，並經 original order 限 `store_id`。
- COGS ledger：scoped documents 同上，ledger join 另有 `organization_id`。
- sale count／return count：都有 org＋store。
- entries total／items：同上。
- orders total／ids：有 org，並套用 requested store 與 allowed stores。

### 6.2 N+1（既有問題，未改）

`list_orders()` 先跑 total、ids，再對每個 id 呼叫 `get_order()`；每個 `get_order()` 開一個 transaction，並逐張查：

1. order row；
2. order lines；
3. payment。

因此一頁 20 張最多是 `2 + 20×3 = 62` 條 SQL、20 個 transaction。本基準日只有 12 張，也會是 38 條 SQL、12 個 transaction。後續最推薦以 **batch hydration（一次查 20 張 lines＋一次查 20 張 payments）** 消除 N+1；這是獨立優化，不屬今次索引修正。

## 7. Migration／禁區／API 契約

- 沒有新增 0008；因全部達標，沒有「前後對照表」或「planner 拒用索引」需要報告。
- `lt-pos`／`lt-accounting` 0001–0007 實跑 SHA-256 與開始前完全相同；重點：

```text
4b31482eedbc02a9e832db4f83db36e0a845c26ce5f1f5bc5fee62701ce08534  pos 0006
15137e8cbd1cf432f714d1682c9fd3dde340786bf3e108950efda08f6e465ee4  pos 0007
67ed48b3b7229a4a50eebab47ecdcb57d8c426712ae9c156e69737b966243854  accounting 0006
5333e7e809ad51cf41dbb67f164b623b8a807564b80751c54881021ba08cc92b  accounting 0007
```

- `cargo fmt --all --check`：exit 0、零輸出。
- `cargo clippy --workspace --all-targets -- -D warnings`：`Finished ... 16.40s`，0 error／0 warning。
- `cargo clippy -p lt-api --features ee --all-targets -- -D warnings`：`Finished ... 4.20s`，0 error／0 warning。
- `cargo test --workspace --no-fail-fast`：**62 binaries／251 passed／0 failed**；baseline 251，Diff 0。
- `cargo test -p lt-api --features ee --no-fail-fast`：**30 binaries／211 passed／0 failed**；baseline 211，Diff 0。
- `gen-openapi` 輸出 `/tmp/perf-openapi.json`，`diff -q openapi/openapi.json /tmp/perf-openapi.json`：exit 0（diff 0）。
- `npx @redocly/cli lint --config openapi/redocly.yaml openapi/openapi.json`：`Woohoo! Your API description is valid.`
- 本任務只新增此報告；`docs/**`、`prototype/**`、根 `README.md`／`ENGINEERING.md`／compose、`.env*`、`guides/**`、`pos-terminal/**`、`web-admin/**`、`infra/**`、`.github/**`、`docker/**` 沒有寫入。

## 8. Production 建議與殘留風險

1. **現有索引保留，不需補索引。** 10 倍資料量約為 2,000,000 orders／10,200,000 journal lines；若只是歷史資料變多、單店單日文件數仍約 17，B-tree range＋nested-loop lookup 的 I/O 應近似對數增長，而非隨全表線性掃描。
2. **若 10 倍是「單日交易量」而非歷史累積**，要另測高密度店日（例如每日 1,000–10,000 docs）。entries 的 sort／return-line 聚合和 day_close 的 Rust rows 聚合會隨當日 rows 增長；不能只憑本 fixture 保證同樣 p50。
3. **優先處理 orders N+1。** 本測試的 count／ids 很快，不能代表完整 endpoint；高延遲網絡下 62 次 round trip 會主導時間。先做 batch hydration，再量完整 HTTP p50／p95。
4. 定期 `ANALYZE`、autovacuum 以維持統計與 index-only visibility map；監控 `shared read`、index hit、實際 heap fetch。10 倍資料後若索引／WAL／vacuum 維護成本成為問題，再評估按時間 partition，**不建議現在無實證硬加 partition**。
5. 本次是單一 Docker Postgres、SQL 層 micro-benchmark，不含 HTTP auth、JSON serialization、Rust 網絡 round trips，也不含並發寫入／鎖競爭；正式 production 仍應以真實流量做 p95／p99。
6. 合成退貨集中 S10，且真正 OS cold cache、跨店均勻退貨、高密度店日未測；這些是後續壓測範圍。

## 9. 清理與 live 庫零改動

實際執行：

```sh
docker exec open-lemontree-postgres-1 dropdb -U lemon lemon_perf
```

結果：**exit 0、零輸出**。隨後執行：

```sh
docker exec open-lemontree-postgres-1 psql -U lemon -d postgres -Atc \
  "select datname from pg_database where datname='lemon_perf'"
```

結果：**零 rows**，確認一次性 DB 已刪除。live `lemon` 的 `select count(*) from sales_orders` 在造數前、drop 前、drop 後均為 **0**；沒有對 live 庫做 schema 或資料改動。
