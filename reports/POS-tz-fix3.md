# POS 日結跨日退貨／已入帳明細一致性修正（POS-TZ fix3）

日期：2026-12-29  
工作區：`/Users/apple/orca/workspaces/open-lemontree/pos-tz`  
測試 DB：`TEST_DATABASE_URL=postgres://lemon:***@127.0.0.1:5433/lemon`（每個整合測試使用獨立 `lt_test_*` schema）

## 0. 結果

- H-1 已修：日結不再向用戶展示原單的累計 `refunded_total` 當作本窗退款。新增 `GET /api/v1/pos/day-close/entries`，銷售與退貨分列，每列只含本窗實際發生金額；跨日退貨的原單日、退貨日都自洽。
- H-2 已修：日結總數與明細只計 `journal_entry_id is not null` 的已入帳單據。`/pos/orders` 歷史清單預設行為不變，仍看見 pending／cancelled；只有明示 `posted_only=true` 才收窄。
- 核心整合測試同時覆蓋跨日退貨、pending／cancelled、00:00／23:59:59.999、另一門店；每個窗口都做 **總數／明細／獨立 SQL 三方逐欄對帳**。
- CE **251 passed／0 failed**（250＋新測試 1）、EE **211／0**（210＋1）、前端 **68/68**（67＋新 API 測試 1）。fmt、CE／EE clippy、typecheck、lint、build、OpenAPI repeat diff、Redocly 全通過。
- 禁區及既有 migration 204 檔 hash 全過；0006 兩檔亦保持原 hash，只有新增 0007 idempotent 保險。

## 1. 曾用政策假設及日後改政策的位置

**本任務明確採用：**

1. **退款歸退貨發生日**：以 `sales_returns.occurred_at` 歸屬，不按原單日，也不把原單累計退款帶入其他窗口。
2. **日結只計已入帳**：銷售及退貨均要求 `journal_entry_id is not null`；pending／cancelled 不是日結銷售。
3. 銷售收入歸 `sales_orders.occurred_at`；窗口沿用 inclusive `occurred_from`／`occurred_to`。
4. 退貨列的 `refund_total` 是該退貨的 `refund_amount`；其 `net_income` 是該退貨行 `discount_reversal_amount - gross_refund_amount` 的合計，與 Journal 4002 的淨收入公式相同，稅／運費不會被誤算入 net income。

**如 David 改退貨歸屬政策**：只需更換 day-close scoped documents 及 day-close entries 中退貨列的歸屬規則（目前兩者都是 `r.occurred_at`），例如改為原單日或分列口徑；不需要改明細金額結構。因明細永遠使用「本列／本窗實際金額」而非累計欄位，`總數 ≡ 明細合計` 的不變式仍可保持，並應沿用本次三方測試驗證新政策。

## 2. 新日結明細契約

`GET /api/v1/pos/day-close/entries`：

- 與 `/pos/day-close` 使用完全相同的 `occurred_from`／`occurred_to`，必須成對；支援 page／per_page；權限 `pos:day_close` 及 store Scope。
- 只列已入帳單據。
- 每列有 `kind`＋`direction`：`sale`／`income` 或 `return`／`refund`，並附單號、原單、退貨號、時間、付款、分錄及狀態。
- 每列直接提供 `gross_sales`／`discount_total`／`refund_total`／`net_income`／`sale_count`／`return_count`，合計語義與總數一致。

| 列 | gross | discount | refund | net | counts |
|---|---:|---:|---:|---:|---|
| sale | `o.subtotal` | `o.discount_total` | 0 | `o.subtotal-o.discount_total` | sale=1, return=0 |
| return | 0 | 0 | `r.refund_amount` | `-sum(rl.gross_refund_amount-rl.discount_reversal_amount)` | sale=0, return=1 |

前端 `SummaryPage` 已改用此 endpoint；總數及明細仍共用同一 memoized range。表格可分辨銷售／退貨，退貨列顯示原單號，不再展示原單累計 `refunded_total` 作本窗退款。

## 3. H-2：歷史清單與日結明確分離

`OrderQuery` 新增可選 `posted_only`：

```sql
and (not coalesce($posted_only::bool,false) or o.journal_entry_id is not null)
```

- 不帶／false：完全保留歷史清單舊行為；
- `posted_only=true`：只返回已入帳；
- 日結使用獨立 entries endpoint，沒有改歷史清單預設，也沒有把日結規則偷套到 Returns 歷史頁。

實測同一 HKT 窗口有 4 張 posted 銷售＋1 pending＋1 cancelled：

```text
POS_TZ_POSTED_ONLY history_total=6 posted_only_total=4 pending_cancelled_visible_in_history=true
```

日結明細及總數只計那 4 張 posted，歷史清單則實際返回全部 6 張。

## 4. H-1／C：跨日、邊界、跨店三方對帳

測試：`m06a_pos_day_close_entries_are_self_consistent_across_returns_and_posted_only`。

### 4.1 情境

| key | 業務時間（HKT） | 金額 | 狀態／退貨 |
|---|---|---:|---|
| `previous` | 2026-12-28 23:00 | 100 | 已入帳；HKT 2026-12-29 02:00 全退 100 |
| `a-next-refund` | 2026-12-29 01:00 | 200，折扣 20 | 已入帳；HKT 2026-12-30 02:00 全退 180 |
| `b` | 2026-12-29 23:00 | 300 | 已入帳 |
| `boundary-start` | 2026-12-29 00:00 | 50 | 已入帳 |
| `boundary-end` | 2026-12-29 23:59:59.999 | 400 | 已入帳 |
| `pending` | 2026-12-29 20:00 | 120 | pending，無 journal |
| `cancelled` | 2026-12-29 20:00 | 4 | cancelled，無 journal |
| `other-store` | 2026-12-29 20:00 | 999 | 已入帳，但屬另一門店 |

每個窗口均真呼叫 `/pos/day-close` 與 `/pos/day-close/entries`，再由測試自己的 SQL 直接聚合 DB：

- 銷售 SQL：只選 org＋store＋`journal_entry_id is not null`＋窗口，sum subtotal／discount／count；
- 退貨 SQL：以 `r.occurred_at` 選窗，sum `r.refund_amount`、退貨行淨額及 count；
- API entries 則逐列 sum 六個欄位；
- 三方逐個 Decimal 比較，不是只比總筆數。

### 4.2 實際輸出（順序：summary／details／SQL）

```text
POS_TZ_INVARIANT label=previous-day gross=100.0000/100.0000/100.0000 discount=0.0000/0/0 refund=0.0000/0/0 net=100.0000/100.0000/100.0000 sale=1/1/1 return=0/0/0 (summary/details/sql)
POS_TZ_INVARIANT label=current-day gross=950.0000/950.0000/950.0000 discount=20.0000/20.0000/20.0000 refund=100.0000/100.0000/100.0000 net=830.0000/830.0000/830.0000 sale=4/4/4 return=1/1/1 (summary/details/sql)
POS_TZ_INVARIANT label=next-day gross=0.0000/0/0 discount=0.0000/0/0 refund=180.0000/180.0000/180.0000 net=-180.0000/-180.0000/-180.0000 sale=0/0/0 return=1/1/1 (summary/details/sql)
test result: ok. 25 passed; 0 failed; 0 ignored; 0 measured
```

逐日意義：

- **原單日（previous-day）**：只有原銷售 100，refund=0、net=100；不會再把日後發生的累計退款倒灌入原單日。
- **當日（current-day）**：4 張 posted 銷售 gross=950、discount=20，加 1 張退貨 100，net=830；pending／cancelled／other-store 全部不在總數或明細。
- **翌日（next-day）**：沒有銷售，只有跨日退貨 180，net=-180、sale=0、return=1；退貨列本身完整解釋總數。

每列亦斷言 sale/income 的 refund=0，return/refund 的 gross=0，且 entries 不含 pending、cancelled 或另一門店 ID。Scope 測試另實回：

```text
POS_TZ_DAY_CLOSE_FORBIDDEN json=403 receipt=403 entries=403 zero_totals=true
```

## 5. TDD 紅綠

實作前：

```text
cd pos-terminal && TZ=Asia/Hong_Kong npm test -- src/summaryDate.test.tsx src/api.test.ts
TypeError: posApi.dayCloseEntries is not a function
Tests 2 failed | 6 passed (8)

TEST_DATABASE_URL=... cargo test -p lt-api --test m00_us_005a \
  m06a_pos_day_close_entries_are_self_consistent_across_returns_and_posted_only --no-fail-fast -- --nocapture
previous-day: 404 NOT_FOUND（/pos/day-close/entries 未存在）
test result: FAILED. 0 passed; 1 failed; 24 filtered out
```

實作後：

- 核心後端測試：1 passed，完整三方輸出見 §4；`m00_us_005a` 25/25。
- 前端同一指令：2 files／8 tests passed；全套 68/68。
- 新 entries route 已同時加入 Axum router、Bearer `PROTECTED_ROUTES` 及 OpenAPI，避免只掛 handler 而漏權限。

## 6. 前端同源實測

```text
POS_TZ_FRONTEND timezone=Asia/Hong_Kong date=2026-12-27 from=2026-12-26T16:00:00.000Z to=2026-12-27T15:59:59.999Z entries_url=/api/v1/pos/day-close/entries?occurred_from=2026-12-26T16%3A00%3A00.000Z&occurred_to=2026-12-27T15%3A59%3A59.999Z&store_id=10000000-0000-4000-8000-000000000001&page=1&per_page=20 day_close_url=/api/v1/pos/day-close?occurred_from=2026-12-26T16%3A00%3A00.000Z&occurred_to=2026-12-27T15%3A59%3A59.999Z&store_id=10000000-0000-4000-8000-000000000001
Test Files 16 passed (16)
Tests 68 passed (68)
```

測試以真實 HKT TZ 注入及 `Intl` 驗證，render `SummaryPage`，逐個 URL 比較總數與 entries 的 from／to，並顯示「銷售」型別。

## 7. Migration 與效能披露

沒有修改既有 0001–0006。新增：

```sql
-- accounting 0007_day_close_indexes_idempotent.sql
create index if not exists journal_lines_entry on journal_lines(entry_id);

-- pos 0007_day_close_indexes_idempotent.sql
create index if not exists sales_returns_day_close on sales_returns(organization_id,occurred_at,id);
```

0007 已註冊 runner 並由整合測試新 schema 真套用。0006 原 hash：

```text
67ed48b3b7229a4a50eebab47ecdcb57d8c426712ae9c156e69737b966243854  accounting 0006
4b31482eedbc02a9e832db4f83db36e0a845c26ce5f1f5bc5fee62701ce08534  pos 0006
```

既有 `EXPLAIN (ANALYZE)` 在 30 條 `journal_lines` 的微型 fixture 仍顯示 planner 偏好 Seq Scan；這是全系統共享大表，**不能聲稱新索引在自然小數據 plan 被用到**。已提供 entry_id 索引作大型數據 nested-loop 路徑及 idempotent 保險，沒有硬塞無效索引或假報零 Seq Scan；production-scale 仍需按真實基數複驗。

## 8. 全量驗證

所有 cargo／npm 指令逐條前台跑，沒有 background，沒有指令達 10 分鐘。

| 指令 | 實際結果 |
|---|---|
| `cargo fmt --all --check` | exit 0，零輸出 |
| `cargo clippy --workspace --all-targets -- -D warnings` | `Finished`，零 warning |
| `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | `Finished`，零 warning |
| `TEST_DATABASE_URL=... cargo test --workspace --no-fail-fast` | **CE_BINARIES=62 CE_PASSED=251 CE_FAILED=0 FAILED_MARKERS=0** |
| `TEST_DATABASE_URL=... cargo test -p lt-api --features ee --no-fail-fast` | **EE_BINARIES=30 EE_PASSED=211 EE_FAILED=0 FAILED_MARKERS=0** |
| `cd pos-terminal && npm ci` | added 171 packages，0 vulnerabilities |
| `npm run typecheck` | `tsc --noEmit` exit 0 |
| `npm run lint` | `oxlint` exit 0，零 warning |
| `TZ=Asia/Hong_Kong npm test` | **16 files／68 tests passed** |
| `npm run build` | 42 modules，`✓ built in 73ms` |

## 9. OpenAPI

連續重生：

```text
cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json
OPENAPI_REPEAT_DIFF_EXIT=0
0 /tmp/pos-tz-fix3-openapi-repeat.diff
```

實際生成：

- `/api/v1/pos/day-close/entries`：GET、`x-permission=pos:day_close`、window＋分頁參數、200／400／401／403／422；
- `DayCloseEntry` schema 含 kind／direction、本窗金額及 counts；
- `/api/v1/pos/orders` 新增可選 boolean `posted_only`，description 明確「預設全部；true 才只計已入帳」。

Redocly：

```text
openapi/openapi.json: validated in 65ms
Woohoo! Your API description is valid. 🎉
```

## 10. 禁區與殘留驗證

禁區及既有 migration hash：

```text
PROTECTED_CHECK_EXIT=0 PROTECTED_OK=204
```

`docs/**`、`prototype/**`、根 `README.md`／`ENGINEERING.md`、根 compose、`.env.example`、`guides/**`、`web-admin/**`、`.github/**`、`docker/**` 及既有 migration 零差異；沒有 `git add/commit/push/stash`、刪檔、根 `docker compose` 或新 `.env*`。

殘留驗證：production-scale index plan 未驗；後端為真 Postgres＋真 Axum Router integration test，未另起 socket server 做完整瀏覽器 E2E。跨日退貨政策現在明確為退貨發生日，原單日與退貨日均由整合測試實證自洽，不再是已知矛盾。
