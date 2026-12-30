# POS 日結總數與明細共用本地日窗口（POS-TZ fix2）

日期：2026-12-29  
工作區：`/Users/apple/orca/workspaces/open-lemontree/pos-tz`  
測試 DB：`TEST_DATABASE_URL=postgres://lemon:***@127.0.0.1:5433/lemon`（每個整合測試使用獨立 `lt_test_*` schema）

## 0. 結果

- `/pos/day-close` 及 `/pos/day-close/receipt` 新增 `occurred_from`／`occurred_to`；總數不再以 `journal_entries.entry_date` 或 `stock_ledger.occurred_at::date` 切日。
- 總數、COGS、sale count、return count 全部按業務單據時間：`sales_orders.occurred_at`／`sales_returns.occurred_at`，與 `/pos/orders` 共用 inclusive UTC instants。
- `SummaryPage` 用一個 memoized range 同時請求總數與明細；Shell 的日結徽章亦改用本地日窗口，不再送舊 UTC date。
- 核心硬條件實測：HKT 當日總數與 `/pos/orders` 明細逐項相同：**gross 1000、discount 20、refund 180、net 800、sale 4、return 1**。UTC 對照為 **1200／0／0／1200、3／0**，前一日只有 **50／0／0／50、1／0**，HKT 01:00 沒有污染前一日。
- CE **250 passed／0 failed**（249＋新核心探針 1）、EE **210／0**（209＋1）、前端 **67/67**；fmt、CE／EE clippy、typecheck、lint、build、OpenAPI repeat diff、Redocly 全通過。
- 禁區及既有 migration **204/204 SHA-256 OK**；只新增兩個 migration，沒有修改任何既有 migration。

## 1. 設計與契約

### 1.1 同一個日界、同一個真相來源

採用與明細一致的 **inclusive** 窗口，而非另造一個上界語意：

```text
occurred_at >= occurred_from
occurred_at <= occurred_to
```

- 銷售分錄先由 `sales_orders` 的 org、store、`occurred_at` 選出，再經 `journal_entry_id` 連到 `journal_entries`／`journal_lines`。
- 退貨分錄由 `sales_returns.occurred_at` 選出，經原單確認 store，再經退貨的 `journal_entry_id` 連到分錄。
- COGS 由同一批 scoped business documents 連 `stock_ledger(reference_type,reference_id)`，不再用 ledger 自己的 UTC date。
- `sale_count`／`return_count` 亦使用完全相同窗口；沒有使用 `posted_at`，因此不需假設 posting time 等於業務發生時間。
- `day_close()` 的篩選 SQL 已無 `e.entry_date = ...` 或 `l.occurred_at::date = ...`。入帳時仍保留 `entry_date` 欄作會計記錄，但它不再是本地日日結的篩選依據。

### 1.2 新舊參數規則

| 輸入 | 行為 |
|---|---|
| `occurred_from`＋`occurred_to` | 新首選；RFC 3339 UTC instants，必須成對，包含兩界線 |
| 舊 `date=YYYY-MM-DD`（沒有新參數） | 保留兼容；明確標為 **deprecated UTC 會計日**，內部換算成該 UTC 日 00:00 至翌日前一微秒 |
| `date`＋任何新參數 | 422，避免兩種日界歧義 |
| 只有 from／只有 to、兩者都無且無 date | 422；day-close 需要明確窗口 |
| `from > to` | 422 `VALIDATION_ERROR`，無總數洩漏 |

Response `DayClose` 新增 `occurred_from`／`occurred_to` 回傳實際窗口。`date` 改為 nullable：只在 deprecated UTC-date 請求有值；新前端以用戶所選本地日顯示，不把 UTC from 的日期誤當本地日。

### 1.3 前端共用 range

`SummaryPage`：

```ts
const range = useMemo(() => date ? localDayUtcRange(date) : null, [date]);
posApi.dayClose(range, config.storeId)
posApi.orders(config.storeId, "", page, 20, range)
```

`posApi.dayClose` 接受新 range；字串參數只保留給舊呼叫作 UTC 會計日兼容。`Shell` 的淨收入徽章亦已切到新 range。

## 2. 實作及新 migration

主要改動：

- `crates/lt-pos/src/models.rs`：`DayCloseQuery` 新參數；`DayClose` 回傳窗口及 nullable legacy date。
- `crates/lt-pos/src/repository.rs`：`day_close_window()` 驗證與舊 date 換算；Journal／Ledger／counts 全部改按業務時間。
- `crates/lt-api/src/routes/pos.rs`：JSON／receipt 共用 `EnvelopeQueryValidation<DayCloseQuery>`、422 契約及窗口文案；receipt 正確顯示新窗口。
- `pos-terminal/src/api.ts`、`SummaryPage.tsx`、`Shell.tsx`、`SummaryReport.tsx`、types／fixtures：新共用 range 與 response 形狀。
- `openapi/openapi.json`：重生。

新增索引（都是新檔，既有 migration byte 不變）：

```sql
-- crates/lt-accounting/migrations/0006_day_close_journal_line_lookup.sql
create index journal_lines_entry on journal_lines(entry_id);

-- crates/lt-pos/migrations/0006_day_close_business_time.sql
create index sales_returns_day_close on sales_returns(organization_id,occurred_at,id);
```

`lt-accounting/src/lib.rs`／`lt-pos/src/lib.rs` 已註冊版本 6；真整合測試新 schema 實際套用成功。

## 3. TDD 紅綠證據

### 3.1 先紅

前端：

```text
cd pos-terminal && TZ=Asia/Hong_Kong npm test -- src/summaryDate.test.tsx src/api.test.ts

Expected: /api/v1/pos/day-close?occurred_from=2026-12-28T16%3A00%3A00.000Z...
Received: /api/v1/pos/day-close?date=%5Bobject+Object%5D...
AssertionError: expected null to be '2026-12-28T16:00:00.000Z'
Tests 2 failed | 5 passed (7)
```

後端核心測試實作前：

```text
TEST_DATABASE_URL=... cargo test -p lt-api --test m00_us_005a \
  m06a_pos_tz_day_close_totals_equal_order_details_for_same_hkt_window --no-fail-fast -- --nocapture

hkt-2026-12-29: missing field `date`
left=400 right=200
test result: FAILED. 0 passed; 1 failed; 23 filtered out
```

### 3.2 後綠

- 前端同一指令：**2 files／7 tests passed**，真實輸出見 §5。
- 後端同一核心測試：**1 passed／0 failed**，實際輸出見 §4。
- 範圍回歸：`m00_us_005a` **24/24**；`m00_us_005a_review` **18/18**，包括舊 UTC `date` 日結及獨立 SQL 聚合測試。

## 4. 核心不變式：總數 ≡ 明細合計

測試：`m06a_pos_tz_day_close_totals_equal_order_details_for_same_hkt_window`。

### 4.1 數據

每張單 1 件，成本 10，無稅及運費；HKT 01:00 單有固定折扣 20，並全額退貨，退款淨額 180。退貨與原單同一 HKT 本地日。

| key | HKT | subtotal | discount | refunded_total |
|---|---|---:|---:|---:|
| `hk-previous` | 2026-12-28 23:59:59.999 | 50 | 0 | 0 |
| `hk-0000` | 2026-12-29 00:00 | 100 | 0 | 0 |
| `hk-0100` | 2026-12-29 01:00 | 200 | 20 | 180 |
| `hk-2300` | 2026-12-29 23:00 | 300 | 0 | 0 |
| `hk-2359` | 2026-12-29 23:59:59.999 | 400 | 0 | 0 |
| `hk-next` | 2026-12-30 00:00 | 500 | 0 | 0 |

每個窗口都實際呼叫兩條 API：

1. `/pos/day-close?store_id=...&occurred_from=...&occurred_to=...`
2. `/pos/orders?store_id=...&per_page=100&occurred_from=...&occurred_to=...`（完全相同的 from／to）

由第二條 response 逐單計算：

```text
detail_gross    = sum(subtotal)
detail_discount = sum(discount_total)
detail_refund   = sum(refunded_total)
detail_net      = detail_gross - detail_discount - detail_refund  （本批稅／運費均為 0）
```

逐項 assert `day-close == detail`，sale count 等於明細筆數，return count 另與同窗口的獨立 DB SQL 逐值對照。UUID 集合亦逐個比對指定 key，防止前後日污染。

### 4.2 實際輸出

格式為 `總數/明細合計`：

```text
POS_TZ_DAY_CLOSE label=hkt-2026-12-29 gross=1000.0000/1000.0000 discount=20.0000/20.0000 refund=180.0000/180.0000 net=800.0000/800.0000 sale_count=4/4 return_count=1/1
POS_TZ_DAY_CLOSE label=hkt-previous-day gross=50.0000/50.0000 discount=0.0000/0 refund=0.0000/0 net=50.0000/50.0000 sale_count=1/1 return_count=0/0
POS_TZ_DAY_CLOSE label=utc-2026-12-29 gross=1200.0000/1200.0000 discount=0.0000/0 refund=0.0000/0 net=1200.0000/1200.0000 sale_count=3/3 return_count=0/0
POS_TZ_DAY_CLOSE_FORBIDDEN json=403 receipt=403 zero_totals=true
test result: ok. 1 passed; 0 failed; 0 ignored; 23 filtered out
```

因此：

- HKT 當日包含 01:00 單，總數與明細四個金額及兩個 count 全部一致；
- HKT 前一日只有 `hk-previous`，01:00 單的 gross／discount／refund／net 均沒有污染；
- 純 UTC 日界得到不同集合及不同總數，證明不是沿用舊 UTC `entry_date`。

HKT 當日 receipt 亦實回 200，HTML 包含 `1000.0000`、`20.0000`、`180.0000`、`800.0000`。`from > to` 實回 422，`gross_sales`／`sale_count` 皆 null。Scope 不過時 JSON 與 receipt 均 403，無總數、目標 UUID 或金額洩漏。

## 5. 前端真實 TZ request 證據

測試 `M06-summary-hong-kong-local-day-sends-utc-instants-without-client-history-filter` 注入並驗證 `Intl` 時區為 `Asia/Hong_Kong`，render 真正 `SummaryPage`、改日期，再分別讀取總數及明細 fetch URL，斷言兩者 from／to 完全相同且沒有 `date`。

全套實際輸出：

```text
POS_TZ_FRONTEND timezone=Asia/Hong_Kong date=2026-12-27 from=2026-12-26T16:00:00.000Z to=2026-12-27T15:59:59.999Z orders_url=/api/v1/pos/orders?store_id=10000000-0000-4000-8000-000000000001&page=1&per_page=20&occurred_from=2026-12-26T16%3A00%3A00.000Z&occurred_to=2026-12-27T15%3A59%3A59.999Z day_close_url=/api/v1/pos/day-close?occurred_from=2026-12-26T16%3A00%3A00.000Z&occurred_to=2026-12-27T15%3A59%3A59.999Z&store_id=10000000-0000-4000-8000-000000000001
Test Files 16 passed (16)
Tests 67 passed (67)
```

## 6. `EXPLAIN (ANALYZE)` 實際計劃與索引取捨

核心測試對新 scoped business documents 查詢真跑 `EXPLAIN (ANALYZE, COSTS OFF)`。最後一次輸出節錄（保留實際 Seq Scan，不粉飾）：

```text
Nested Loop (actual time=0.184..0.236 rows=22 loops=1)
  -> Hash Join (actual time=0.129..0.140 rows=22 loops=1)
       Hash Cond: (l.entry_id = "*SELECT* 1".journal_entry_id)
       -> Seq Scan on journal_lines l (actual time=0.011..0.013 rows=30 loops=1)
       -> Hash
          -> Append (actual time=0.044..0.090 rows=5 loops=1)
             -> Index Scan using sales_orders_organization_id_idempotency_key_key on sales_orders o
                  Index Cond: (organization_id = '...'::uuid)
                  Filter: journal_entry_id is not null AND store_id=... AND occurred_at >= from AND occurred_at <= to
             -> Nested Loop
                -> Index Scan using sales_returns_organization_id_idempotency_key_key on sales_returns r
                     Index Cond: (organization_id = '...'::uuid)
                     Filter: journal_entry_id is not null AND occurred_at >= from AND occurred_at <= to
                -> Seq Scan on sales_orders ro (actual time=0.003..0.004 rows=6 loops=1)
  -> Index Scan using journal_entries_pkey on journal_entries e (actual time=0.002..0.002 rows=1 loops=22)
  -> Index Scan using accounts_pkey on accounts a (actual time=0.001..0.001 rows=1 loops=22)
Planning Time: 4.568 ms
Execution Time: 0.368 ms
```

判讀：

- 測試 schema 只有 6 張銷售單、1 張退貨、30 條分錄行；PostgreSQL 在這個基數下選擇 `journal_lines` 及原單 `sales_orders ro` Seq Scan 是合理的低成本計劃，**不能假稱自然計劃全部使用索引**。
- 為規模化路徑已新增 `journal_lines_entry(entry_id)` 及 `sales_returns_day_close(organization_id,occurred_at,id)`，讓分錄行及退貨時間窗有合適索引可用；原單 `sales_orders ro` 本來就有 primary key `sales_orders.id` 可供較大數據量的 nested-loop lookup，無需重複加索引。
- 銷售單已有 `sales_orders_page(organization_id,store_id,occurred_at desc,id)`；新查詢使用直接 `$from/$to` 條件，不再以 optional OR 妨礙時間窗索引。此微型 plan 選了 org unique index，屬 planner 成本選擇。
- 尚未有 production-scale row count 的 plan；大型門店上線前應以真實基數再跑一次，不能由 0.368ms 測試數字推論 production latency。

## 7. 全量驗證

所有 cargo／npm 均逐條前台跑；沒有 background，沒有指令達 10 分鐘。

| 指令 | 實際結果 |
|---|---|
| `cargo fmt --all --check` | exit 0，零輸出 |
| `cargo clippy --workspace --all-targets -- -D warnings` | `Finished`，零 warning |
| `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | `Finished`，零 warning |
| `TEST_DATABASE_URL=... cargo test --workspace --no-fail-fast` | **CE_BINARIES=62 CE_PASSED=250 CE_FAILED=0 FAILED_MARKERS=0** |
| `TEST_DATABASE_URL=... cargo test -p lt-api --features ee --no-fail-fast` | **EE_BINARIES=30 EE_PASSED=210 EE_FAILED=0 FAILED_MARKERS=0** |
| `cd pos-terminal && npm ci` | added 171 packages，0 vulnerabilities |
| `npm run typecheck` | `tsc --noEmit` exit 0 |
| `npm run lint` | `oxlint` exit 0，零 warning |
| `TZ=Asia/Hong_Kong npm test` | **16 files／67 tests passed** |
| `npm run build` | 42 modules，`✓ built in 72ms` |

全量 CE／EE 各跑一次。新增的一條核心測試解釋 CE 249→250、EE 209→210；原有測試沒有刪減或轉紅。

## 8. OpenAPI

連續重生兩次：

```text
cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json
wrote openapi/openapi.json
OPENAPI_FINAL_REPEAT_DIFF_EXIT=0
0 /tmp/pos-tz-fix2-evidence/openapi-final-repeat.diff
```

兩條 day-close route 均包含：

```text
date:          required=false format=date       description=Deprecated：舊 UTC 會計日...
occurred_from: required=false format=date-time  inclusive、按業務 occurred_at
occurred_to:   required=false format=date-time  inclusive、按業務 occurred_at
responses:     200,400,401,403,422
```

Route description 明寫新參數必須成對、舊 date 不可與新參數同用。Response `date` 為 `['string','null']`，`occurred_from/to` 亦正確生成 nullable `date-time`。

Redocly：

```text
npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json
openapi/openapi.json: validated in 65ms
Woohoo! Your API description is valid. 🎉
```

## 9. 禁區與紀律

開工前對指定禁區及當時全部既有 migration 建立 204 檔 SHA-256；收尾：

```text
PROTECTED_CHECK_EXIT=0
PROTECTED_OK=204
```

`docs/**`、`prototype/**`、根 `README.md`／`ENGINEERING.md`、根 compose、`.env.example`、`guides/**`、`web-admin/**`、`infra/**`、`.github/**`、`docker/**` 及既有 migration 全部零差異。沒有 `git add/commit/push/stash`、沒有刪檔、沒有跑根 `docker compose`、沒有新增 `.env*`。

## 10. 未做／殘留風險

1. **跨日退貨的展示歸屬**：依本任務指定，退貨總數按 `sales_returns.occurred_at` 歸退貨日，而 `/pos/orders` 明細按原銷售單 `occurred_at`。本次硬條件的退貨與原單在同一本地日，全部逐項對平；若退貨跨本地日，要讓 UI 總數與「原單明細」逐項對帳，需另定退貨明細 endpoint 或原單日歸屬規則，未假稱覆蓋。
2. **門店時區仍是終端瀏覽器時區**：每門店固定時區設定不在本任務。
3. **效能只有小型真實 DB fixture**：自然 plan 的 Seq Scan 及新增索引取捨已如實披露；production-scale plan 未驗。
4. 後端使用真 Postgres＋真 Axum Router，未另起 socket server 做完整瀏覽器→HTTP→DB E2E；前端以真實 component fetch URL 在 HKT TZ process 驗證。
