# POS 日結明細本地日／UTC 時區修正（POS-TZ）

日期：2026-12-29  
工作區：`/Users/apple/orca/workspaces/open-lemontree/pos-tz`  
測試 DB：`TEST_DATABASE_URL=postgres://lemon:***@127.0.0.1:5433/lemon`（整合測試使用獨立 `lt_test_*` schema）

## 0. 結果

- `pos-terminal` 不再把 `YYYY-MM-DD` 本地日期字串直接交給 `/pos/orders`；它會先把終端瀏覽器所見的本地日換算成 **UTC instants**，再發請求。
- 後端 `occurred_from`／`occurred_to` 改為 RFC 3339 `date-time`，SQL 語意為 `occurred_at >= occurred_from` 及 `occurred_at <= occurred_to`，兩個界線都包含。
- 香港實測：HKT 2026-12-29 的 00:00、01:00、23:00、23:59:59.999 四張單全部且只有它們入選；HKT 前一日查詢不包括 01:00 那張；純 UTC 同日查詢得到不同集合。每個 API ID 集合都逐個等於獨立 DB SQL。
- CE **249 passed／0 failed**（原 248＋新探針 1）、EE **209／0**（原 208＋1）、`pos-terminal` **67/67**；fmt、CE／EE clippy、typecheck、lint、build、OpenAPI repeat diff、Redocly 全通過。
- 禁區及既有 migration 開工前建立 **204 檔 SHA-256**，收尾 **204/204 OK**。

## 1. 「商戶本地日」定義、契約及取捨

### 1.1 定義與假設

本任務的「商戶本地日」明確定義為：**POS 終端瀏覽器目前時區下，用戶所選日期的 00:00:00.000 至 23:59:59.999，包含兩個界線**。

- 香港 2026-12-29 即 UTC `[2026-12-28T16:00:00.000Z, 2026-12-29T15:59:59.999Z]`。
- 這是終端時區假設，不是每門店可設定時區；如果將來要跨地區門店各自設定時區，需要另做門店時區設定及契約／UI 改造。
- 實作使用 JavaScript 本地 `Date` 的年月日及時分秒 constructor，**沒有硬編碼 `-8h`**。因此 DST 地區的開始與結束會各自使用當時正確 offset，23／25 小時日不會被寫死成 24 小時；香港無 DST 亦適用。

### 1.2 點解揀前端換算 UTC instants

採用「前端送精確 UTC instants」而不是「送 date＋tz_offset」：

1. 後端不需要猜商戶時區，也不需保存／解析時區資料庫；請求本身已是無歧義的時間窗。
2. 一個固定 `tz_offset` 不能完整描述 DST 日；本地 `Date` 分別構造日初與日末可避免這個問題。
3. DB 繼續儲存及索引 `timestamptz`，查詢可直接使用精確界線，不在顯示層做任何補償。

### 1.3 API 契約

`GET /api/v1/pos/orders`：

| 參數 | 新語意 |
|---|---|
| `occurred_from` | 可選 RFC 3339 UTC instant；`occurred_at >= occurred_from`，包含下限 |
| `occurred_to` | 可選 RFC 3339 UTC instant；`occurred_at <= occurred_to`，包含上限 |
| 兩者省略 | 不加時間篩選，沿用舊行為 |
| 只帶一個 | 只加相應下／上限 |
| `from > to` | 422 `VALIDATION_ERROR` |
| 舊 `YYYY-MM-DD`／壞格式 | 422；這是有意的契約改動，外部舊客戶端需先升級 |

OpenAPI 已由 `gen-openapi` 重生，兩個參數均為 `type=string, format=date-time`，description 明確記錄 inclusive 語意及由客戶端按終端時區換算。

## 2. 實作改動

- `pos-terminal/src/localDayRange.ts`（新增）：`localDayUtcRange()` 把所選本地日轉成 inclusive UTC ISO instants；非法或被時區完整跳過的日期會 fail-loud。
- `pos-terminal/src/pages/SummaryPage.tsx`：每個日結明細請求在 `posApi.orders` 前呼叫上述換算；UI 文案改為瀏覽器本地日及 UTC instant 語意。
- `crates/lt-pos/src/models.rs`：`OrderQuery.occurred_from/to` 由 `Option<NaiveDate>` 改為 `Option<DateTime<Utc>>`。
- `crates/lt-pos/src/repository.rs`：兩條 count／list SQL 改用 `timestamptz >= $from`、`<= $to`；不再自行以 UTC date 加一日。
- `crates/lt-api/src/routes/pos.rs`：更新 OpenAPI route description。
- `openapi/openapi.json`：重生。
- `crates/lt-api/tests/m00_us_005a.rs`：新增香港核心探針；既有無參數／from-only／to-only／壞參數／Scope 探針改用 instants 並保留全部斷言。
- `pos-terminal/src/summaryDate.test.tsx`、`pos-terminal/src/api.test.ts`：斷言真實 request URL 是換算後的 instants，而不是本地日期。

## 3. TDD 與核心實測

### 3.1 先紅後綠

實作前指令：

```text
cd pos-terminal && TZ=Asia/Hong_Kong npm test -- src/summaryDate.test.tsx src/api.test.ts
```

紅輸出（舊實作直接送本地日期）：

```text
AssertionError: expected '2026-12-29' to be '2026-12-28T16:00:00.000Z'
Tests 1 failed | 6 passed (7)
```

後端實作前指令：

```text
TEST_DATABASE_URL=... cargo test -p lt-api --test m00_us_005a \
  m06a_pos_tz_hong_kong_local_day_differs_from_utc_and_matches_db --no-fail-fast -- --nocapture
```

紅輸出（舊 `NaiveDate` 不收 instant）：

```text
hkt-2026-12-29: occurred_from: trailing input
left=422 right=200
test result: FAILED. 0 passed; 1 failed; 22 filtered out
```

實作後前端同一指令：**2 files／7 tests passed**；後端同一探針：**1 passed／0 failed**。

### 3.2 DB 數據與獨立對照 SQL

測試 `m06a_pos_tz_hong_kong_local_day_differs_from_utc_and_matches_db` 真建六張單，再以 `lt_pos_definer` 調整 `occurred_at`：

| key | HKT 本地時刻 | DB `occurred_at`（UTC） |
|---|---|---|
| `hk-previous` | 2026-12-28 23:59:59.999 | 2026-12-28T15:59:59.999Z |
| `hk-0000` | **2026-12-29 00:00:00.000** | 2026-12-28T16:00:00Z |
| `hk-0100` | **2026-12-29 01:00** | 2026-12-28T17:00Z |
| `hk-2300` | **2026-12-29 23:00** | 2026-12-29T15:00Z |
| `hk-2359` | **2026-12-29 23:59:59.999** | 2026-12-29T15:59:59.999Z |
| `hk-next` | 2026-12-30 00:00 | 2026-12-29T16:00Z |

獨立 DB 對照 SQL（不是 repository 查詢的複製函式）：

```sql
select id::text from sales_orders
where organization_id=$1 and store_id=$2
  and occurred_at >= $3::timestamptz
  and occurred_at <= $4::timestamptz
order by id::text
```

每個情境都把排序後的 **API UUID 集合 == DB SQL UUID 集合 == 指定 key 集合** 逐個斷言，而非只比總數。實際 `--nocapture` 輸出：

```text
POS_TZ_RANGE label=hkt-2026-12-29 from=2026-12-28T16:00:00Z to=2026-12-29T15:59:59.999Z keys=["hk-0000", "hk-0100", "hk-2300", "hk-2359"] api_total=4 db_total=4 ids=["0fadb3d1-beaf-4564-ba68-5a32b871a105", "42b5fc19-4e37-433b-bbae-931b43cdb7d6", "4c7f46b8-d9a5-4148-baee-d81550302aae", "eed5946b-47a9-43a2-adc0-406eefb6b6d4"]
POS_TZ_RANGE label=hkt-previous-day from=2026-12-27T16:00:00Z to=2026-12-28T15:59:59.999Z keys=["hk-previous"] api_total=1 db_total=1 ids=["9e02db17-1e52-43df-a123-4e96e83d4452"]
POS_TZ_RANGE label=utc-2026-12-29 from=2026-12-29T00:00:00Z to=2026-12-29T23:59:59.999Z keys=["hk-2300", "hk-2359", "hk-next"] api_total=3 db_total=3 ids=["27757647-96c1-4656-9b87-936f123a2ce1", "42b5fc19-4e37-433b-bbae-931b43cdb7d6", "eed5946b-47a9-43a2-adc0-406eefb6b6d4"]
test result: ok. 23 passed; 0 failed; 0 ignored
```

對照結論：

- HKT 當日 **4 張**，包括 `hk-0100`；
- HKT 前一日只有 `hk-previous`，**沒有 `hk-0100`**；
- UTC 2026-12-29 是另一個 **3 張**集合，沒有 HKT 00:00／01:00，反而包括 HKT 翌日 00:00；證明舊 UTC 切日與新本地日窗確實不同。

### 3.3 向後兼容、壞參數及權限

同一 `m00_us_005a` 23 條測試的實際輸出：

```text
POS_D1_RANGE label=none      api_total=4 db_total=4
POS_D1_RANGE label=from-only api_total=3 db_total=3
POS_D1_RANGE label=to-only   api_total=3 db_total=3
POS_D1_RANGE label=same-day  api_total=2 db_total=2
POS_D1_RANGE label=cross-day api_total=3 db_total=3
POS_D1_BAD_QUERY query=occurred_from=2026-01-03T00:00:00Z&occurred_to=2026-01-02T23:59:59.999Z status=422 code=VALIDATION_ERROR
POS_D1_BAD_QUERY query=occurred_from=2026-02-30 status=422 code=VALIDATION_ERROR
POS_D1_BAD_QUERY query=occurred_to=not-a-date status=422 code=VALIDATION_ERROR
POS_D1_FORBIDDEN scope=403 permission=403 zero_items_zero_total=true
test result: ok. 23 passed; 0 failed
```

Scope 測試 `m06a_pos_d1_date_filter_scope_denial_has_zero_order_leakage` 另逐字斷言 403 body 不含目標 order UUID、order number，`items`／`total` 皆 null；無 `pos:read` 權限亦為 403。

### 3.4 真實 HKT 前端 TZ 情境

測試 `M06-summary-hong-kong-local-day-sends-utc-instants-without-client-history-filter` 注入 `TZ=Asia/Hong_Kong`，並以 `Intl.DateTimeFormat().resolvedOptions().timeZone` 斷言真時區；再 render `SummaryPage`、改日期、讀取實際 fetch URL。最終全套指令亦在外層帶 `TZ=Asia/Hong_Kong` 跑。

實際輸出：

```text
POS_TZ_FRONTEND timezone=Asia/Hong_Kong date=2026-12-27 from=2026-12-26T16:00:00.000Z to=2026-12-27T15:59:59.999Z url=/api/v1/pos/orders?store_id=10000000-0000-4000-8000-000000000001&page=1&per_page=20&occurred_from=2026-12-26T16%3A00%3A00.000Z&occurred_to=2026-12-27T15%3A59%3A59.999Z
Test Files 16 passed (16)
Tests 67 passed (67)
```

斷言同時要求兩個 query 值不等於 `2026-12-27`，並精確等於 HKT 00:00:00.000／23:59:59.999 對應的 UTC instants。這是實際 component request 驗證，不是純函式推論。

## 4. Format、lint、全量回歸

所有 cargo／npm 指令均逐條前台執行；沒有 background，沒有指令達 10 分鐘。

| 指令 | 實際結果 |
|---|---|
| `cargo fmt --all --check` | exit 0，零輸出 |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0，`Finished`，零 warning |
| `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | exit 0，`Finished`，零 warning |
| `TEST_DATABASE_URL=... cargo test --workspace --no-fail-fast` | **CE_BINARIES=62 CE_PASSED=249 CE_FAILED=0 FAILED_MARKERS=0** |
| `TEST_DATABASE_URL=... cargo test -p lt-api --features ee --no-fail-fast` | **EE_BINARIES=30 EE_PASSED=209 EE_FAILED=0 FAILED_MARKERS=0** |
| `cd pos-terminal && npm ci` | added 171 packages，0 vulnerabilities |
| `cd pos-terminal && npm run typecheck` | `tsc --noEmit` exit 0，零輸出 |
| `cd pos-terminal && npm run lint` | `oxlint` exit 0，零 warning |
| `cd pos-terminal && TZ=Asia/Hong_Kong npm test` | **16 files／67 tests passed** |
| `cd pos-terminal && npm run build` | 42 modules，`✓ built in 92ms` |

全量 workspace／EE 各只跑一次。CE／EE 比指定 baseline 各多一條，來自新增香港探針；沒有刪減或放寬舊測試。

## 5. OpenAPI

連續執行兩次：

```text
cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json
wrote openapi/openapi.json
OPENAPI_REPEAT_DIFF_EXIT=0
0 /tmp/pos-tz-evidence/openapi-repeat.diff
```

生成參數實況：

```text
occurred_from: required=false type=string format=date-time
occurred_to:   required=false type=string format=date-time
```

Redocly：

```text
npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json
openapi/openapi.json: validated in 64ms
Woohoo! Your API description is valid. 🎉
```

## 6. 禁區與紀律

開工前對 `docs/**`、`prototype/**`、根 `README.md`／`ENGINEERING.md`、根 compose、`.env.example`、`guides/**`、`web-admin/**`、`infra/**`、`.github/**`、`docker/**` 及全部既有 migration 建立 204 檔 SHA-256。收尾：

```text
PROTECTED_CHECK_EXIT=0
PROTECTED_OK=204
MIGRATIONS_CHECK 0 non-OK
```

沒有 `git add/commit/push/stash`、沒有刪檔、沒有跑根 `docker compose`、沒有新增 `.env*`。本次 source／contract 改動只有 §2 所列九個檔案，另新增本報告。

## 7. 未做／殘留風險（不當已驗）

1. **門店時區設定未做**：目前以終端瀏覽器時區為準；同一門店若使用不同時區的終端，會按各自終端本地日查詢。每門店固定時區需另立需求。
2. **`/pos/day-close` 總數仍沿用會計 `entry_date`**：本任務按指定範圍修正 `/pos/orders` 日結明細的 `occurred_from/to`，沒有改 day-close aggregate、journal `entry_date` 或其 API。如果業務要求總數也由 UTC accounting date 改為門店本地日，需要另做並一併處理入帳日期語意；本報告不假稱它已改。
3. **毫秒界線**：依任務指定，上界是本地 `23:59:59.999` 且 inclusive；API 支援精確 `timestamptz`，前端 JS `Date` 以毫秒產生窗口。若有 DB 時刻在該最後一毫秒内帶更小數位，需另定次毫秒上界策略。
4. 後端驗證是真 Postgres＋真 Axum Router integration test，未另起 socket server 做完整瀏覽器→HTTP→DB E2E；前端則以真實 component fetch URL 在 HKT TZ process 驗證。
