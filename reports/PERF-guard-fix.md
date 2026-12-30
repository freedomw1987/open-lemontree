# `/pos/orders` 真 SQL 條數守門（F-3）＋ F-1／F-2 量測

日期：2026-12-29  
工作區：`/Users/apple/orca/workspaces/open-lemontree/perf-guard`  
一次性量測 DB：`lemon_perf3`（已 drop）  
最終結果：**F-3 已修；F-1／F-2 量後決定不改；CE 254／EE 227 全綠。**

## 1. 改動範圍

最終只有兩個檔案屬本任務產出：

- `crates/lt-api/tests/pos_orders_performance.rs`：刪除 repository 源碼 substring 守門，改成真 query 執行事件計數；20／100 張分頁都斷言 SQL ≤5、兩者 SQL／tx 數相同、各只有 1 個 committed hydration transaction。
- `reports/PERF-guard-fix.md`：本報告。

`crates/lt-pos/src/repository.rs` 只曾短暫植入 mutation，已逐位元組還原；**最終沒有 production code、SQL、OpenAPI 或 migration 改動**。F-1／F-2 的篩選語意完全沒有改。

## 2. F-3：真 SQL／transaction 守門

### 2.1 方法及選擇理由

測試以 thread-default `tracing::Subscriber` 接收 **sqlx 在真 query 完成後發出的 `sqlx::query` event**。每個事件代表一次已執行 query；transaction 以 `COMMIT` event 計（sqlx 的 `BEGIN` 走 simple-query、沒有同一個 logger event）。

選這個方法而不用其他選項的原因：

- 現場 PostgreSQL `shared_preload_libraries` 為空，不能依賴 `pg_stat_statements`；
- 不需要 Docker log、`log_statement=all` 或外部手動點算，CI 內直接自動斷言；
- 不讀 `repository.rs`、不要求任何 SQL 字串或排版；改寫 SQL 格式不會假紅，真正加 per-row query 才會紅。

計數窗口包住 `/api/v1/pos/orders` handler 所呼叫的 `lt_pos::repository::list_orders` 整頁 DB 工作，與原獨立 review 的量測層一致。setup、login、造數不在窗口內；HTTP auth middleware／JSON serialization 不在這個 5 SQL 的資料層斷言內。

### 2.2 正常實作：20／100 張均為 5 SQL＋1 tx

命令：

```sh
export TEST_DATABASE_URL='postgres://lemon:***@127.0.0.1:5433/lemon'
cargo test -p lt-api --test pos_orders_performance --no-fail-fast -- --nocapture
```

實際輸出：

```text
SQL_COUNT per_page=20 statements=5 transactions=1
SQL_COUNT per_page=100 statements=5 transactions=1
test m06_pos_orders_batch_models_scope_posted_only_and_org_index_stay_compatible ... ok
test m06_pos_orders_list_sql_count_is_independent_of_page_size ... ok
test result: ok. 2 passed; 0 failed; 0 ignored
```

兩個窗口的 event 序列均為：total count、頁 IDs、batch orders、batch lines、batch payments、`COMMIT`；所以是 **5 SQL＋1 committed transaction**，與頁大小無關。斷言不是 `assert!(true)`，也不是源碼／SQL substring 檢查。

### 2.3 Mutation：故意每張單加一條 SQL，守門即紅

暫時在 `for id in ids` 內加入：

```rust
let _: i64 = sqlx::query_scalar("select count(*) from sales_order_lines where order_id=$1")
    .bind(id).fetch_one(&mut *tx).await.map_err(database)?;
```

同一測試實紅：

```text
SQL_COUNT per_page=20 statements=25 transactions=1
SQL_COUNT per_page=100 statements=105 transactions=1
N+1 回歸：per_page=20 實際發出 25 條 SQL（上限 5）；
請恢復頁級 orders/lines/payments batch hydration
test result: FAILED. 0 passed; 1 failed
```

這正好證明會捕捉「每 row 多一條」：20 張由 5→25、100 張由 5→105。測試在斷言前已 teardown，mutation 紅跑沒有遺留本次測試 schema。

還原後：

```text
8f84765187c53d61c9fc9181f5e0dff96f5e48fe602ed8b7a27405f383719dce  crates/lt-pos/src/repository.rs
RESTORED byte-identical
SQL_COUNT per_page=20 statements=5 transactions=1
SQL_COUNT per_page=100 statements=5 transactions=1
test result: ok. 2 passed; 0 failed
```

## 3. F-1／F-2：141k 單實測

### 3.1 隔離及 fixture

只在一次性 `lemon_perf3` 造數，沒有在 live `lemon` 造大數據，也沒有跑根 `docker compose`。

```text
sales_orders=141000（主 org 121000＋另一 org 20000）
sales_order_lines=141000
sales_payments=141000
主 org 門店=10；每單 1 line＋1 payment；VACUUM ANALYZE 已跑
```

以 `max_connections=1` 的 repository pool，每條路徑 warm-up 一次後量 7 次，per_page=20；p50 為排序後第 4 次。

| 路徑 | total | 7 次 wall time（ms） | p50 | max |
|---|---:|---|---:|---:|
| F-1：無 store＋無 Scope | 121000 | 8.728, 8.309, 8.039, 8.326, 8.758, 10.618, 8.938 | **8.728** | **10.618** |
| F-2：無 store＋Scope 2/10 店 | 24200 | 5.782, 5.533, 5.530, 5.427, 5.579, 6.123, 6.252 | **5.579** | **6.252** |

### 3.2 F-1 `EXPLAIN (ANALYZE,BUFFERS)`

**count：**

```text
Aggregate (actual time=10.821..10.822 rows=1 loops=1)
  -> Index Only Scan using sales_orders_org_occurred_page on sales_orders o
       (actual time=0.024..7.929 rows=121000 loops=1)
       Index Cond: organization_id = 主 org
       Heap Fetches: 0
Execution Time: 10.846 ms
```

沒有 Filter，因此沒有 `Rows Removed by Filter`（removed=0）；但它確實讀取主 org 全部 **121,000** rows，仍是 **O(org rows)**。

**ids：**

```text
Limit (actual time=0.007..0.009 rows=20 loops=1)
  -> Index Only Scan using sales_orders_org_occurred_page on sales_orders o
       (actual time=0.007..0.008 rows=20 loops=1)
       Index Cond: organization_id = 主 org
       Heap Fetches: 0
Execution Time: 0.015 ms
```

ids 只回 20 rows，removed=0。

**決定：不改。** API 必須回傳精確 `total`；在沒有額外篩選時，精確 count 本質上仍需計全 org。改用 planner estimate 會改語意，預聚合／count cache 則引入寫入路徑與一致性風險，均不是本任務的低風險修正。建議技術債另立「精確 total 的預聚合／一致性設計」，不要以估計數冒充 total。

### 3.3 F-2 `EXPLAIN (ANALYZE,BUFFERS)`

**count：**

```text
Aggregate (actual time=2.503..2.504 rows=1 loops=1)
  -> Index Only Scan using sales_orders_page on sales_orders o
       (actual time=0.019..1.911 rows=24200 loops=1)
       Index Cond: organization_id = 主 org AND store_id = ANY(scope 2 stores)
       Heap Fetches: 0
Execution Time: 2.510 ms
```

count 以 store index condition 直接收窄，removed=0。

**ids：**

```text
Limit (actual time=0.011..0.023 rows=20 loops=1)
  -> Index Scan using sales_orders_org_occurred_page on sales_orders o
       (actual time=0.011..0.022 rows=20 loops=1)
       Index Cond: organization_id = 主 org
       Filter: store_id = ANY(scope 2 stores)
       Rows Removed by Filter: 72
Execution Time: 0.029 ms
```

**決定：不改。** 本輪 2/10 店窄 Scope 的 ids 只需 0.029 ms、removed=72，整頁 p50/max 為 5.579/6.252 ms，主要時間其實是精確 count。強制改用 `sales_orders_page` 後再排序，或加入 per-store LATERAL 限頁，會增加查詢／分頁語意複雜度；在這個量測結果下不是有證據支持的低風險改善。保留 reviewer 的觀察：若是「很多門店＋極窄 Scope」租戶，應用其真實分布再量 `Rows Removed`，才評估 per-store bounded LATERAL／merge 方案；本次不為靚數字改篩選語意。

## 4. 驗證證據

全部指令逐條前台、非 watch 執行；全量 `cargo test` 只跑 CE 一次＋EE 一次，沒有超過 3 次限制，沒有指令達 10 分鐘。

| 檢查 | 實跑結果 |
|---|---|
| Targeted baseline | 原測試 **2 passed／0 failed** |
| Targeted 修改後 | 新真計數測試＋原有兼容性測試 **2 passed／0 failed**；mutation 紅→還原綠見 §2 |
| `cargo fmt --all --check` | **exit 0，零輸出** |
| `cargo clippy --workspace --all-targets -- -D warnings` | **Finished，0 error／0 warning** |
| `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | **Finished，0 error／0 warning** |
| `cargo test --workspace --no-fail-fast` | **64 test binaries／254 passed／0 failed／0 ignored**；baseline 254 沒有跌 |
| `cargo test -p lt-api --features ee --no-fail-fast` | **32 test binaries／227 passed／0 failed／0 ignored**；EE 227 沒有跌 |
| `cargo run -q -p lt-api --bin gen-openapi -- /tmp/perf-guard-openapi.json`＋`diff` | **diff exit 0／0 行差異** |
| Redocly `lint --config openapi/redocly.yaml /tmp/perf-guard-openapi.json` | **Woohoo! Your API description is valid.** |

CE／EE 測試輸出逐 binary 均有 `test result: ok`，上述總數由完整 log 的 result 行累計，不是只跑 targeted test 代替全量。

## 5. 禁區、migration 與清理

- 以任務開始時的 baseline marker 檢查：`docs/**`（包括 coordinator 帳檔）、`prototype/**`、根 `README.md`、`ENGINEERING.md`、根 compose、`.env*`、`guides/**`、`pos-terminal/**`、`web-admin/**`、`infra/**`、`.github/**`、`docker/**` 在任務期間 **0 個檔案被寫入**。根 README 的既有 modified 狀態不是本任務產生。
- 任務開始時記錄全部 **31** 個既有 migration 的 SHA-256；最終 `shasum -a 256 -c` **31/31 OK**，逐位元組相同。
- repository mutation 已還原並 `cmp` byte-identical；最終 SHA-256 為 `8f84765187c53d61c9fc9181f5e0dff96f5e48fe602ed8b7a27405f383719dce`。
- 沒有 `git add/commit/push/stash`，沒有刪 repo 檔案，沒有跑根 `docker compose`。
- `lemon_perf3` 已 `dropdb`；之後 `pg_database` 查詢 `perf3_exists=0`。
- 全叢集 `state='idle in transaction'` = **0**。
- live `lemon` 最終 `sales_orders=0`、`journal_lines=0`，與開始前一致；本任務沒有在 live 造大數據。

## 6. 殘留技術債／未驗範圍

1. F-1 的精確 count 仍為 O(org rows)；本報告只證明 141k fixture 的現狀與不作高風險改動的依據，沒有宣稱把它變成 O(page)。
2. F-2 只在 10 店、Scope 2 店的均勻合成 fixture 量測；更多門店、極窄 Scope、偏斜時間分布仍需 production-like 數據再量。
3. SQL 條數探針守護 route 的 repository 資料層，不是完整 HTTP auth／JSON latency 測試；wall time 是本機 single-connection warm-cache p50/max，不是多併發或遠端 DB p95/p99。
