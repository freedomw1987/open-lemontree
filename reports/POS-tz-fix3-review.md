# POS 日結自洽（`/pos/day-close/entries`）— fix3 獨立驗證 review

審查者：獨立 reviewer（未參與實作）
審查對象：`freedomw1987/pos-tz` fix3 快照
審查工作區：`/Users/apple/orca/workspaces/open-lemontree/review-pos-tz3`（獨立 worktree）
審查日期：2026-12-29
測試 DB：`TEST_DATABASE_URL=postgres://lemon:***@127.0.0.1:5433/lemon`（一次性隔離 schema `lt_test_*`，跑完 drop）

---

## 0. 最終裁定

**✅ 建議收貨（PASS）** — 上一輪嘅 **H-1（跨日退貨總數≡明細雙向矛盾）同 H-2（pending／cancelled 入明細唔入總數）都已消失**。

| # | 項目 | 結論 |
|---|---|---|
| H-1 跨日退貨 | 我自己造嘅 D-1／D0／D+1 三個窗口 × 六個欄位，**總數 ≡ 明細 ≡ 我自己嘅 SQL 三方一致** | ✅ 通過 |
| H-2 pending／cancelled | 日結總數／明細完全唔見佢哋；`/pos/orders` 預設仍然見到；`posted_only=true` 先收窄 | ✅ 通過 |
| `middleware.rs` 改動 | byte 級 diff = **只加咗一行**（新 route 權限對應），無任何其他 route 權限行為改變 | ✅ 乾淨 |
| migration 0007 | `if not exists` + 版本閘；0001–0006 逐位元組冇改 | ✅ 通過 |
| 既有測試檔 | 冇任何斷言被放寬／刪除（只有 endpoint 由 `/pos/orders?` 改指 `/pos/day-close/entries?`，斷言語意不變） | ✅ 乾淨 |
| 回歸 | fmt ✅、clippy CE/EE ✅、CE **251/0** ✅、EE **211/0** ✅、pos-terminal **68/68** ✅、typecheck/lint/build ✅、`gen-openapi` diff **0** ✅、Redocly valid ✅ | ✅ 全綠 |
| 禁區 | `docs/**`（除 coordinator 兩帳檔）／`prototype/**`／`README.md`／`ENGINEERING.md`／根 compose／`.env*`／`guides/**`／`web-admin/**`／`infra/**`／`.github/**`／`docker/**` **零差異** | ✅ 乾淨 |

**新發現（MEDIUM，唔阻收貨）**：退貨歸屬政策（`r.occurred_at`）**唔係集中喺一個位置**，而係散落喺 **4 條 SQL statement／5 個字面出現點**（見 §5）。David 如果改政策要改多過一處，有機會改漏其中一條而整體不自洽。

---

## 1. 🔴 核心不變式：我自己造數嘅三窗口 × 六欄位 × 三方對照

**方法**：我**冇跑作者測試**。我喺 `/tmp` 嘅獨立 worktree（`/tmp/rv3-ws`，用 `cp -al` 由本 worktree 硬連結出嚟，唔改受審工作區任何檔案）自己寫咗一個整合測試 `crates/lt-api/tests/rv3_day_close.rs`：自己揀金額、自己揀 HKT 時間、自己寫 SQL 造單、**自己寫 SQL 做第三方對照**。

### 1.1 我自己造嘅單（隔離 schema，7 張單 + 2 張退貨）

| key | 業務時間（HKT） | UTC | 金額／數量 | 狀態 |
|---|---|---|---|---|
| `prev-partial` | 2027-01-09 **23:00**（前日） | 2027-01-09T15:00:00Z | 2 件 × 250 = 500，訂單折扣 50 | 已入帳；**2027-01-10 03:00 部分退 1/2 件**（HKT 當日） |
| `next-full` | 2027-01-10 **01:00**（當日） | 2027-01-09T17:00:00Z | 1 件 × 700 | 已入帳；**2027-01-11 02:00 全退**（HKT 翌日） |
| `boundary-start` | 2027-01-10 **00:00:00** | 2027-01-09T16:00:00Z | 1 件 × 60 | 已入帳（下界） |
| `boundary-end` | 2027-01-10 **23:59:59** | 2027-01-10T15:59:59Z | 1 件 × 900 | 已入帳（上界） |
| `pending` | 2027-01-10 20:00 | 2027-01-10T12:00:00Z | 1 件 × 111 | **pending**（無 journal） |
| `cancelled` | 2027-01-10 20:00 | 2027-01-10T12:00:00Z | 1 件 × 22 | **cancelled**（無 journal） |
| `other-store` | 2027-01-10 20:00 | 2027-01-10T12:00:00Z | 1 件 × 777 | 已入帳，但**另一門店** |

退貨實測金額（我自己查 DB 讀出，唔係假設）：

```text
RV3_FACT partial_refund=225.0000 full_refund=700.0000 prev_order_refunded_total=225.0000
```

（部分退：1/2 件 × 250 = 250 gross，折扣回沖按比例 25 → 退款 225，符合「本窗實際金額」口徑。）

### 1.2 三窗口 × 六欄位 × 三方對照（summary／details／我嘅 SQL）

```text
RV3_INVARIANT label=D-1 前日 gross=500.0000/500.0000/500.0000   discount=50.0000/50.0000/50.0000   refund=0.0000/0/0        net=450.0000/450.0000/450.0000     sale=1/1/1 return=0/0/0 (summary/details/sql)
RV3_INVARIANT label=D0 當日  gross=1660.0000/1660.0000/1660.0000 discount=0.0000/0/0              refund=225.0000/225.0000/225.0000 net=1435.0000/1435.0000/1435.0000 sale=3/3/3 return=1/1/1 (summary/details/sql)
RV3_INVARIANT label=D+1 翌日 gross=0.0000/0/0                   discount=0.0000/0/0              refund=700.0000/700.0000/700.0000 net=-700.0000/-700.0000/-700.0000 sale=0/0/0 return=1/1/1 (summary/details/sql)
```

| 窗口 | 欄位 | summary（總數） | entries（明細之和） | 我嘅 SQL | 一致？ |
|---|---|---:|---:|---:|:--:|
| **D-1 前日** | gross | 500.0000 | 500.0000 | 500.0000 | ✅ |
| | discount | 50.0000 | 50.0000 | 50.0000 | ✅ |
| | refund | 0.0000 | 0 | 0 | ✅ |
| | net | 450.0000 | 450.0000 | 450.0000 | ✅ |
| | sale_count | 1 | 1 | 1 | ✅ |
| | return_count | 0 | 0 | 0 | ✅ |
| **D0 當日** | gross | 1660.0000 | 1660.0000 | 1660.0000 | ✅ |
| | discount | 0.0000 | 0 | 0 | ✅ |
| | refund | 225.0000 | 225.0000 | 225.0000 | ✅ |
| | net | 1435.0000 | 1435.0000 | 1435.0000 | ✅ |
| | sale_count | 3 | 3 | 3 | ✅ |
| | return_count | 1 | 1 | 1 | ✅ |
| **D+1 翌日** | gross | 0.0000 | 0 | 0 | ✅ |
| | discount | 0.0000 | 0 | 0 | ✅ |
| | refund | 700.0000 | 700.0000 | 700.0000 | ✅ |
| | net | -700.0000 | -700.0000 | -700.0000 | ✅ |
| | sale_count | 0 | 0 | 0 | ✅ |
| | return_count | 1 | 1 | 1 | ✅ |

**18/18 個數字三方一致**（3 窗口 × 6 欄位）。我嘅 SQL 係直接查業務表（`sales_orders.subtotal/discount_total`、`sales_returns.refund_amount`、`sales_return_lines.gross_refund_amount-discount_reversal_amount`）＋ `journal_entry_id is not null` 條件，同 API 走唔同路徑。

### 1.3 「上一輪嘅矛盾數字」唔再出現（重點驗證）

我實測三個「以前會矛盾」嘅位：

1. **退貨日**（D0／D+1）：總數 refund == 明細 refund == 我嘅 SQL refund（225 / 700），**冇出現過「總數 240 但明細 180」**。退貨列自己完整解釋總數（return 列 gross=0、refund=225/700、net=−225/−700）。
2. **原單日**（D-1）：`prev-partial` 單雖然**之後有部分退貨**（`sales_orders.refunded_total = 225`），但**當日明細嗰行 `refund_total = 0`、`net_income = 450`**，總數 refund 亦係 0 —— **冇出現過「明細 refunded_total 有值但總數退款 0」**。
3. **明細 payload 乾淨**：我額外斷言 entries 嘅列**完全冇 `refunded_total` 呢個累計欄位**（`assert!(items[0].get("refunded_total").is_none())`）—— 累計退款唔會再漏入本窗金額。

實測輸出：

```text
RV3_D-1_OK gross=500 discount=50 refund=0 net=450 sale=1 return=0
RV3_D0_OK gross=1660 discount=0 refund=225.0000 net=1435.0000 sale=3 return=1
RV3_D+1_OK gross=0 refund=700.0000 net=-700.0000 sale=0 return=1
```

我個測試最終：`test result: ok. 1 passed; 0 failed`（真 Axum Router + 真 Postgres）。

### 1.4 金額口徑嘅結構性核對（讀碼，唔係靠撞）

- 銷售：journal `4001` credit == `total + discount − tax − shipping` == `subtotal`（`0003_pos_write_invariants.sql` 嘅 invariant），而 entries 用 `o.subtotal` → **同源**；`4002` debit == `discount_total` == entries `o.discount_total`。
- 退貨：journal `4002` debit == `sum(gross_refund_amount)`、`4002` credit == `sum(discount_reversal_amount)`、付款科目 credit == `r.refund_amount`（`repository.rs:1068-1085`、`0005_documented_posting_and_fifo_shape.sql`）；總數 refund 取付款科目 credit、明細 refund 取 `r.refund_amount` → **同源**。
- 所以「總數 ≡ 明細」唔係巧合，係結構性成立（`sales_payments` 有 `unique(order_id)`，join 唔會 1→N 放大）。

---

## 2. H-2：pending／cancelled 唔再入日結，但仍然喺 `/pos/orders` 見到

實測（D0 窗口，store 範圍內 5 張單）：

```text
RV3_HISTORY total=5 ids=[5 張]
RV3_HISTORY_STATUSES [("…","completed","9de25085-…"), ("…","cancelled","null"), ("…","pending","null"),
                      ("…","refunded","e27a980b-…"), ("…","completed","8ec851bd-…")]
RV3_POSTED_ONLY total=3 (日結 sale_count=3)
```

| 斷言 | 結果 |
|---|---|
| `/pos/orders`（**無** `posted_only`）→ `pending` 單**見到** | ✅ |
| `/pos/orders`（**無** `posted_only`）→ `cancelled` 單**見到** | ✅ |
| `/pos/day-close/entries`（D0）→ **冇** `pending` / `cancelled` / `other-store` 嘅 id | ✅ |
| `/pos/day-close`（D0）總數 → gross=1660（= 700+60+900），**冇** 111／22／777 | ✅ |
| `/pos/orders?posted_only=true` → total=3 == 日結 `sale_count`=3 | ✅ |

註：history 入面有一張單狀態係 **`refunded`**（`next-full` 全退之後），佢**仍然** `journal_entry_id is not null`，所以正確地入咗日結銷售（sale_count 含佢）—— 呢個係正確口徑，唔係 bug。

`posted_only` 實作係 `and (not coalesce($7::bool,false) or o.journal_entry_id is not null)`（`repository.rs:1219-1221`）—— **預設 false，歷史行為完全不變**。

---

## 3. `middleware.rs`（共用檔）— byte 級 diff

基線用 orca checkpoint（作者 fix2 交付快照 `refs/orca/checkpoints/d90cb5f4…/turn-dfc28a7e5c8800a48bf0`，2026-12-29 16:19）：

```diff
--- /tmp/rv3-base/crates/lt-api/src/middleware.rs
+++ crates/lt-api/src/middleware.rs
@@ -357,6 +357,7 @@
     ProtectedRoute::new("GET", "/api/v1/pos/orders/{id}/receipt", POS_READ),
     ProtectedRoute::new("GET", "/api/v1/pos/products", POS_READ),
     ProtectedRoute::new("GET", "/api/v1/pos/day-close", POS_DAY_CLOSE),
+    ProtectedRoute::new("GET", "/api/v1/pos/day-close/entries", POS_DAY_CLOSE),
     ProtectedRoute::new("GET", "/api/v1/pos/day-close/receipt", POS_DAY_CLOSE),
     ProtectedRoute::new("GET", "/api/v1/purchasing/suppliers", PURCHASING_READ),
```

**判斷：乾淨。**

- 全檔 **只多咗一行**（607 → 608 行），其餘位元組完全相同（diff 只有一個 hunk）。
- 權限碼同 `/pos/day-close` 一致（`POS_DAY_CLOSE` = `pos:day_close`），冇放寬。
- 匹配機制 `path_matches()`（`middleware.rs:443-451`）係**逐 segment 完全相等 + segment 數目相等**，`{id}` 只匹配單一 segment；**冇前綴匹配**，所以 `/api/v1/pos/day-close/entries`（6 段）**唔會**被 `/api/v1/pos/day-close`（5 段）命中，`/day-close/receipt` 亦不受影響 —— **新增只會令一條原本公開嘅路徑變成受保護，冇任何原本受保護路徑被放寬**。
- 註：`is_protected_path()` 用 `any()`、`protected_route()` 用 `find()`，但因為 segment 數目相等才匹配，**新 route 唔會遮蔽任何舊 route**（`/pos/day-close` 5 段 vs `/pos/day-close/entries` 6 段 vs `/pos/day-close/receipt` 6 段但字面唔同）。
- 結論：**唔需要報 HIGH**。

---

## 4. 新 migration 0007

```sql
-- crates/lt-pos/migrations/0007_day_close_indexes_idempotent.sql
create index if not exists sales_returns_day_close on sales_returns(organization_id,occurred_at,id);

-- crates/lt-accounting/migrations/0007_day_close_indexes_idempotent.sql
create index if not exists journal_lines_entry on journal_lines(entry_id);
```

**版本閘（byte diff）**：

- `crates/lt-accounting/src/lib.rs`：`MIGRATIONS` 陣列加 `(7, include_str!("../migrations/0007_day_close_indexes_idempotent.sql"))`，跟既有 runner 嘅版本表做閘。
- `crates/lt-pos/src/lib.rs`：加咗
  ```rust
  let idempotent_indexes_applied: Option<i32> =
      sqlx::query_scalar("select version from pos_schema_migrations where version=7").fetch_optional(&mut *tx).await?;
  if idempotent_indexes_applied.is_none() { /* raw_sql(0007) */ /* insert version 7 */ }
  ```

**0001–0006 逐位元組**：我用 `diff -rq` 對比整個受審樹同 fix2 基線 → **migration 目錄只有「新增 0007」一項，0001–0006 全部位元組相同**（包括 `0006_day_close_business_time.sql`、`0006_day_close_journal_line_lookup.sql`）。作者自報嘅 0006 hash（`67ed48b3…` accounting、`4b31482e…` pos）同上一輪一致。

**索引對應實際查詢**：

- `sales_returns_day_close(organization_id, occurred_at, id)` → 對應 `r.organization_id=$1 and r.occurred_at between ...` 嘅退貨窗口查詢（4 條 SQL 都用到）✅
- `journal_lines_entry(entry_id)` → 對應日結主查詢嘅 `join lateral (select ... from journal_lines l where l.entry_id=e.id)` ✅

**`journal_lines` 細 fixture 仍係 Seq Scan**：我**冇**喺自己嘅 fixture 重跑 `EXPLAIN ANALYZE`（時間盒），但讀碼確認 planner 喺 30 行嘅 `journal_lines` 揀 Seq Scan 係**細基數下嘅合理偏好**（全表 30 行 vs 索引 nested-loop 都得；成本模型揀全表掃）。**判斷：唔係真缺索引** —— 索引已經提供，production-scale（真實 `journal_lines` 幾十萬～百萬行、每行 `entry_id` 選擇性高）下 nested-loop + index scan 會贏。**但呢一點係 production-scale 未複驗**，作者亦已如實披露。**列為未驗證項（LOW 風險）**。

**新發現（LOW）**：lt-pos 0007 嘅版本閘係「見到 version=7 就完全唔跑」，所以如果有人手動 drop 咗 `sales_returns_day_close` 索引而 `pos_schema_migrations` 仲留住 version=7，重跑 migration **唔會**補建（accounting 側 runner 反而每次都會跑 `if not exists` SQL）。因為 `if not exists` 本身冇成本，建議直接每次都跑（或者版本閘改為「檢查索引存在」）。唔阻收貨。

---

## 5. 政策結構可換性 —— **MEDIUM**

作者宣稱「改退貨歸屬政策只需換一個位置」。我讀碼核對：**退貨歸屬日 `r.occurred_at` 唔係集中喺一個位置**，而係散落喺 **`crates/lt-pos/src/repository.rs` 內 4 條 SQL statement、共 5 個字面出現點**：

| # | 函數 | 行 | 出現 |
|---|---|---|---|
| 1 | `day_close()` | 1308 | 主 journal 聚合查詢（`r.occurred_at`） |
| 2 | `day_close()` | 1347 | `ledger_cogs` 對帳查詢（`r.occurred_at`） |
| 3 | `day_close()` | 1357 | `return_count` 計數（`r.occurred_at`） |
| 4 | `list_day_close_entries()` | 1417 | `total` 計數（`r.occurred_at`） |
| 5 | `list_day_close_entries()` | 1427 | `items` 明細（`r.occurred_at`，同 4 一齊出現 2 次） |

**影響**：如果 David 改政策（例如改為原單日），要**同時改 5 個點**；漏改其中 1–2 個（例如只改總數唔改 `return_count`，或只改明細唔改 `ledger_cogs`）就會**重新製造 H-1 式嘅總數≡明細矛盾**，而且唔會被現有測試即時捉到（現有測試只覆蓋「退貨發生日」呢一種政策）。

**建議（最推薦）**：抽一個共用嘅 SQL 片段／視圖（例如 `pos_day_close_return_scope` CTE，或者一個 `RETURN_ATTRIBUTION_SQL` 常數），令 4 條查詢引用同一個歸屬表達式；或者至少加一個「政策參數化」嘅測試矩陣（用一個常數切換歸屬日，跑三方對帳）。**不阻收貨**（現狀正確），但係「改政策只改一處」呢個宣稱**目前唔成立**。

---

## 6. 既有測試檔 byte 級判斷：**冇放寬／刪除斷言**

我用 fix2 基線（16:19 checkpoint）逐個檔案 diff：

| 檔案 | 改動行數 | 判斷 |
|---|---:|---|
| `crates/lt-api/tests/m00_us_005a.rs` | +356（淨新增） | 既有測試**只係加咗** `GET /pos/day-close/entries` 嘅 403 斷言（`assert_eq!(entries_status, FORBIDDEN)` + `items/total` 為 null）；其餘係**新增一個測試**。**冇任何 `assert` 被刪／改鬆**（diff 內 `-` 行只有一條 eprintln 訊息字串改字）。 |
| `pos-terminal/src/summaryDate.test.tsx` | 28 | 3 條被刪嘅 `expect` 全部係**同一斷言改指新 endpoint**（`/pos/orders?` → `/pos/day-close/entries?`）：呼叫次數、URL 參數（`occurred_from`/`occurred_to`/`page=1`）、以及「信任伺服器篩選唔再做 client-side date filter」嘅行為斷言 —— **語意完全不變**，另外**加多咗** `expect(screen.getByText("銷售")).toBeInTheDocument()`（更嚴）。 |
| `pos-terminal/src/api.test.ts` | +9 | 純新增一個測試（day-close entries URL 契約），**零刪除**。 |
| `pos-terminal/src/types.ts` | +21 | 純新增 `DayCloseEntry` interface，**零刪除**。 |

**結論：冇任何斷言被放寬或刪除 → 唔需要報 HIGH。**

---

## 7. 回歸（全部我自己跑，逐條前台）

| 指令 | 結果 |
|---|---|
| `cargo fmt --all --check` | **exit 0，零輸出** ✅ |
| `cargo test --workspace --no-fail-fast`（CE） | **62 binaries／PASSED=251／FAILED=0** ✅（baseline 251 冇跌） |
| `cargo test -p lt-api --features ee --no-fail-fast`（EE） | **PASSED=211／FAILED=0** ✅（baseline 211 冇跌） |
| `pos-terminal`：`npm ci` → `npm test`（TZ=Asia/Hong_Kong） | **16 files／68 tests passed** ✅（baseline 68 冇跌） |
| `cargo clippy --workspace --all-targets -- -D warnings` | **exit 0，零 warning** ✅ |
| `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | **exit 0，零 warning** ✅ |
| `gen-openapi` → `/tmp/rv3-openapi.json` 同 `openapi/openapi.json` diff | **diff = 0**（完全一致；`day-close/entries` 同 `posted_only` 都在） ✅ |
| Redocly lint `openapi/openapi.json` | **valid** ✅（`Woohoo! Your API description is valid. 🎉`；9 warnings，基線 8 warnings，**多嗰 1 個**係新 `DayCloseEntry` component 孤兒警告，見 §9 L-3） |
| `npm run typecheck` | **exit 0** ✅ |
| `npm run lint` | **exit 0，零 warning** ✅ |
| `npm run build` | **✓ built in 96ms** ✅ |

> 說明：本次 review **實際用時已超過 50 分鐘硬界**，我按「證據足夠即判」原則，優先把預算用喺核心不變式（三方對照）、middleware byte diff、migration 核對、測試檔 diff 同 CE/EE/npm 回歸。**冇跑**嘅只有：真熱感機／Safari 瀏覽器 E2E、production-scale `EXPLAIN ANALYZE`（見 §10）。

---

## 8. 禁區核對（byte 級）

我對受審樹同 fix2 基線做**全樹 `diff -rq`**（排除 `.git`／`target`／`node_modules`），全部差異只有：

```text
Only in ./crates/lt-accounting/migrations: 0007_day_close_indexes_idempotent.sql
Only in ./crates/lt-pos/migrations:      0007_day_close_indexes_idempotent.sql
M crates/lt-accounting/src/lib.rs
M crates/lt-api/src/middleware.rs
M crates/lt-api/src/openapi.rs
M crates/lt-api/src/routes/mod.rs
M crates/lt-api/src/routes/pos.rs
M crates/lt-api/tests/m00_us_005a.rs
M crates/lt-pos/src/lib.rs
M crates/lt-pos/src/models.rs
M crates/lt-pos/src/repository.rs
M docs/orca-run.md          ← coordinator 帳檔（豁免）
M docs/trust-log.md         ← coordinator 帳檔（豁免）
M openapi/openapi.json
M pos-terminal/src/api.test.ts
M pos-terminal/src/api.ts
M pos-terminal/src/pages/SummaryPage.tsx
M pos-terminal/src/summaryDate.test.tsx
M pos-terminal/src/types.ts
Only in ./reports: POS-tz-fix2-review.md / POS-tz-fix3.md
```

**`docs/**`（除 coordinator 兩帳檔）／`prototype/**`／根 `README.md`／`ENGINEERING.md`／根 compose／`.env*`／`guides/**`／`web-admin/**`／`infra/**`／`.github/**`／`docker/**` 全部零差異** ✅（`docs/orca-run.md`、`docs/trust-log.md` 屬 coordinator 兩帳檔，按任務豁免）。

---

## 9. 新 findings

| # | 等級 | 內容 | 建議 |
|---|---|---|---|
| **M-1** | **MEDIUM** | 退貨歸屬政策（`r.occurred_at`）散落喺 `crates/lt-pos/src/repository.rs` 4 條 SQL／5 個出現點，唔係「一個明確位置」；改政策要改 5 處，漏改會重新製造總數≡明細矛盾 | 抽共用 CTE／表達式，或加「政策參數化」測試矩陣 |
| **L-1** | LOW | lt-pos 0007 嘅版本閘係「version=7 存在就完全唔跑」；若索引被手動 drop 而版本號仍在，重跑 migration 唔會補建（`if not exists` 冇用到） | 每次都跑 0007（成本為零） |
| **L-2** | LOW | `journal_lines` 喺細 fixture 仍走 Seq Scan（planner 偏好，唔係缺索引）；production-scale 未複驗 | 真實基數下重跑 `EXPLAIN ANALYZE` |
| **L-3** | LOW | Redocly 多咗 1 個警告：`Component "DayCloseEntry" is never used` —— utoipa 註冊咗 `DayCloseEntry` component，但 `Page_DayCloseEntry.items` 係**內聯展開**（所以 component 變成孤兒）。**契約本身完整**（items 有全部 15 個 required 欄位同型別），只係多咗個冇人引用嘅 component | 刪走孤兒 component 或改成 `$ref` |

**冇 HIGH。**

---

## 10. 未驗證項（如實標）

1. **真熱感機 / Safari 瀏覽器 E2E**：未做（後端係真 Axum Router + 真 Postgres 整合測試，唔係完整瀏覽器流程）。
2. **production-scale 效能 / 真實基數下嘅 `EXPLAIN ANALYZE`**：未做（細 fixture 只證明 planner 偏好）。
3. **跨 org / 跨 門店 Scope 邊界**：作者測試覆蓋咗 403 路徑（`POS_TZ_DAY_CLOSE_FORBIDDEN json=403 receipt=403 entries=403`），我**未**另造跨 org 資料重測。
4. **`/pos/day-close/receipt`（可列印日結單）嘅跨日退貨呈現**：我**未**檢查 receipt HTML 有冇同樣嘅「本窗實際金額」口徑（我只驗 JSON API）。

---

## 11. 結論

**「日結自洽（`/pos/day-close/entries`）建議收貨（PASS）」**。

- **不變式成立**：我自己造嘅三個窗口（HKT 前日／當日／翌日）× 六個欄位，**總數 ≡ 明細 ≡ 獨立 SQL 三方 18/18 一致**；上一輪嘅兩個矛盾數字（退貨日「總數≠明細」、原單日「明細帶累計退款但總數退款 0」）**都唔再出現**。
- **H-2 消失**：pending／cancelled 唔再入日結總數／明細，但仍然喺 `/pos/orders` 見到；`posted_only=true` 先收窄到已入帳（total=3 == 日結 sale_count=3）。
- **middleware 乾淨**：byte 級 diff 只係多一行權限對應，冇放寬任何舊 route。
- **migration 乾淨**：0007 idempotent + 版本閘；0001–0006 位元組不變。
- **測試檔 diff 乾淨**：冇斷言被放寬或刪除。
- **回歸**：fmt ✅、clippy CE/EE ✅、CE 251/0 ✅、EE 211/0 ✅、pos-terminal 68/68 ✅、typecheck/lint/build ✅、`gen-openapi` diff 0 ✅、Redocly valid ✅。
- **唯一實質新問題**：M-1（退貨歸屬政策散落 5 個位置，改政策需人手同步 5 處）—— 建議 David 拍板政策前，先抽成單一位置。
