# POS 後續硬化交付報告 — POS-D1／POS-U1／POS-S2

日期：2026-12-29  
工作區：`/Users/apple/orca/workspaces/open-lemontree/pos-followup`  
測試 DB：`TEST_DATABASE_URL=postgres://lemon:***@127.0.0.1:5433/lemon`（每個整合測試使用獨立 `lt_test_*` schema）

## 0. 結果總覽

| 項目 | 結果 |
|---|---|
| POS-D1 | `GET /api/v1/pos/orders` 新增可選 `occurred_from`／`occurred_to`；POS 日結明細已改為真正伺服器端日期篩選；壞日期／反向範圍為 422 JSON，Scope／權限失敗為 403 且無訂單資料洩漏 |
| POS-U1 | 58mm／80mm／A4 三種紙寬已加入終端綁定並持久化；三種 `PAPER` 真 Chrome smoke 全部三份 PDF 各 1 頁、寬度達標、必要文字完整 |
| POS-S2 | 開工時 worktree SQL 已有 9 條 `pos_*` grant；今次補上獨立回歸探針及文檔白名單，證明撤走 migration grant 後可由 provisioning 恢復，secret 防線不變 |
| CE | **62 binaries／248 passed／0 failed**（baseline 246＋新 2） |
| EE | **30 binaries／208 passed／0 failed**（baseline 206＋新 2） |
| `pos-terminal` | typecheck／lint／build 通過；**16 files／67 tests passed**（baseline 63＋新 4） |
| `web-admin` | typecheck／lint 通過；**25/25 tests passed** |
| 禁區 | 開工前建立 202 檔 SHA-256 manifest，收尾 **202/202 OK**；既有 migration 逐位元組不變 |

## 1. POS-D1 — 日結明細＋日期篩選

### 1.1 實作及界線語意

採用方案①，在既有 `GET /api/v1/pos/orders` 加可選日期參數，沒有新增 endpoint：

- `occurred_from=YYYY-MM-DD`：UTC 當日 `00:00:00` 起，**包含**界線；
- `occurred_to=YYYY-MM-DD`：UTC 當日整日，實作為 `< 翌日 00:00:00`，所以**包含**當日最後一刻；
- 兩者不帶時沿用原查詢，向後兼容；只帶其中一個亦有效；
- `from > to`、不存在日期、非日期字串 → `422 VALIDATION_ERROR` 統一 JSON 信封；既有分頁／UUID 錯誤仍保留 400，沒有改變舊契約；
- `store_id` Scope 在路由及 repository 均保留檢查；OpenAPI 保留 `bearerAuth` 及 `x-permission=pos:read`。

前端 `posApi.orders` 新增可選 range；`SummaryPage` 以所選日期同時傳 `from`／`to`，已刪除 `occurred_at.startsWith(date)` client-side 過濾及「先撈全部歷史」限制文案。換日期仍由 page 1 載入，但只請求新日期範圍。

### 1.2 新測試

- `m06a_pos_d1_order_date_filters_match_db_boundaries_and_reject_bad_ranges`
- `m06a_pos_d1_date_filter_scope_denial_has_zero_order_leakage`
- `M06-summary-date-change-uses-server-occurred-range-without-client-history-filter`
- 擴充 `M06-api-product-and-order-pagination-use-real-page-per_page-contract`，逐字斷言日期 query。

TDD 先紅證據（實作前）：

```text
POS_D1_RANGE label=none ... api_total=4 db_total=4
from-only 必須同 DB 一致
left  = [全部 4 個 ID]
right = [日期範圍內 3 個 ID]
test result: FAILED. 1 passed; 1 failed
```

前端實作前：

```text
src/api.test.ts        occurred_from/to missing → 1 failed
src/summaryDate.test.tsx occurred_from missing → 1 failed
src/paperConfig.test.ts paperSize/rule missing → 3 failed
Tests 5 failed | 6 passed (11)
```

實作後，後端五種參數組合均逐個以獨立 SQL 查 DB 實況比對 ID 集合：

```text
POS_D1_RANGE label=none      api_total=4 db_total=4
POS_D1_RANGE label=from-only api_total=3 db_total=3
POS_D1_RANGE label=to-only   api_total=3 db_total=3
POS_D1_RANGE label=same-day  api_total=2 db_total=2
POS_D1_RANGE label=cross-day api_total=3 db_total=3
```

樣本包含 `2026-01-02T00:00:00Z`、`2026-01-02T23:59:59.999Z` 及翌日 `2026-01-03T00:00:00Z`，證明時間界線正確。壞參數實測：

```text
occurred_from=2026-01-03&occurred_to=2026-01-02
  status=422 code=VALIDATION_ERROR field=occurred_from
occurred_from=2026-02-30
  status=422 code=VALIDATION_ERROR field=query
occurred_to=not-a-date
  status=422 code=VALIDATION_ERROR field=query
```

權限／Scope：

```text
POS_D1_FORBIDDEN scope=403 permission=403 zero_items_zero_total=true
```

403 response 另有斷言不含目標 order ID、order number、`items` 或 `total`。既有分頁測試 `page=abc → 400` 亦在 22/22 全套中保持通過。

前端測試會：

1. 逐次讀取真 request URL，斷言每張 `/pos/orders` request 都有 `occurred_from`、`occurred_to`、`page=1`；
2. 改日期後只多一個帶新範圍的 page 1 request，沒有任何無日期歷史請求；
3. mock server 故意回一張非當日單，UI 仍顯示它，證明前端不再自己做日期 filter。

範圍回歸：

```text
cargo test -p lt-api --test m00_us_005a --no-fail-fast
test result: ok. 22 passed; 0 failed
```

## 2. POS-U1 — 熱感紙寬與真 Chrome PDF

### 2.1 設定及持久化

- `TerminalConfig.paperSize` 支援 `58mm | 80mm | A4`，存於既有 `open-lemontree.pos.terminal`；
- 預設 **80mm**：常見 POS 熱感紙規格，較 58mm 少斷行風險；
- 綁定 Dialog 可切換；舊設定沒有 `paperSize` 或值被改成非法字串時回落 80mm；
- 新測試 `paperConfig.test.ts` 4 條：預設、save/reload、非法 persisted value、三種 `@page` rule。

熱感紙輸出保留 `@page { size: <寬> auto; margin: 3mm; }`。真 Chromium probe 證明 `<寬> auto` 會被瀏覽器丟棄並回落 letter，因此再加 `<寬> 320mm` 長紙卷 rule 作 PDF fallback；報告不將它假稱為實體打印機自動切紙驗證。58/80mm print layout 會縮小字級、取消 KPI 網格、移除表格 680px 最小寬，並把日結付款表改為逐款明細，避免裁切。

### 2.2 真儀器輸出

指令分別為 `PAPER=58mm npm run test:print`、`PAPER=80mm npm run test:print`、`PAPER=A4 npm run test:print`。每次均重建 production bundle，以真 Google Chrome `puppeteer-core` 產生 PDF；`pdf-parse` 驗頁數／文字，PDF.js 讀真 `MediaBox` 寬高。原本收據／日結／開抽屜三份 PDF 各 1 頁及必要文字斷言全部保留，並新增寬度斷言（±1pt）。

| PAPER | PDF | 頁數 | 每頁寬高（pts） | 必要文字 |
|---|---|---:|---|---|
| 58mm | receipt | 1 | **163.92×906.96** | `POS-BROWSER-0001:true` |
| 58mm | summary | 1 | **163.92×906.96** | `700.0000:true` |
| 58mm | drawer-open | 1 | **163.92×906.96** | `POS-BROWSER-0001:true` |
| 80mm | receipt | 1 | **227.04×906.96** | `POS-BROWSER-0001:true` |
| 80mm | summary | 1 | **227.04×906.96** | `700.0000:true` |
| 80mm | drawer-open | 1 | **227.04×906.96** | `POS-BROWSER-0001:true` |
| A4 | receipt | 1 | **594.96×841.92** | `POS-BROWSER-0001:true` |
| A4 | summary | 1 | **594.96×841.92** | `700.0000:true` |
| A4 | drawer-open | 1 | **594.96×841.92** | `POS-BROWSER-0001:true` |

三次最終行：

```text
PRINT_SMOKE_PASS paper=58mm receipt=1 page, summary=1 page, drawer-open=1 page; widths and required page-1 text verified
PRINT_SMOKE_PASS paper=80mm receipt=1 page, summary=1 page, drawer-open=1 page; widths and required page-1 text verified
PRINT_SMOKE_PASS paper=A4 receipt=1 page, summary=1 page, drawer-open=1 page; widths and required page-1 text verified
```

首頁文字樣本（實際輸出）：

```text
58mm receipt: Open LemonTree POS 收據 單號： POS-BROWSER-0001 訂單 ID：30000000-...
58mm summary: 當日結帳總結（日結單） 2026-12-28 · 門店 ... 淨收入 700.0000 ...
A4 receipt:   Open LemonTree POS 收據 單號：POS-BROWSER-0001 訂單 ID：30000000-...
```

PDF 位於 `/tmp/pos-print-smoke/{58mm,80mm,A4}/{receipt,summary,drawer-open}.pdf`。

## 3. POS-S2 — `pos_*` grants 與 secret 防線

### 3.1 基線事實與改動

開工時 `docker/runtime-role-grants.sql` 已存在全部 9 條 `pos_*` `REVOKE`＋`GRANT EXECUTE`，所以今次沒有假稱重寫授權，也沒有擴大權限。SQL 只補白名單註解；`docker/RUNTIME_ROLE.md` 新增函式白名單，明確列出：

- 建單／完成／取消：`pos_insert_order`、`pos_complete_sales_order`、`pos_cancel_sales_order`；
- FIFO：`pos_set_sale_line_cogs`；
- 退貨：`pos_insert_sales_return`、`pos_insert_sales_return_line`、`pos_restore_sale_line_quantity`、`pos_set_return_journal`、`pos_update_order_refunded`。

`crates/lt-api/tests/d2_least_privilege.rs` 在套用 provisioning **之前先撤走 9 條 migration grant**，其後只執行權威 SQL：

```text
POS_S2_BEFORE_PROVISION revoked_migration_grants=9 executable=0
POS_S2_FUNCTION pos_insert_order(jsonb,jsonb,jsonb) runtime_execute=true public_execute=false
POS_S2_FUNCTION pos_set_sale_line_cogs(uuid,numeric,jsonb) runtime_execute=true public_execute=false
POS_S2_FUNCTION pos_complete_sales_order(uuid,uuid) runtime_execute=true public_execute=false
POS_S2_FUNCTION pos_cancel_sales_order(uuid) runtime_execute=true public_execute=false
POS_S2_FUNCTION pos_insert_sales_return(jsonb) runtime_execute=true public_execute=false
POS_S2_FUNCTION pos_insert_sales_return_line(jsonb) runtime_execute=true public_execute=false
POS_S2_FUNCTION pos_restore_sale_line_quantity(uuid,numeric) runtime_execute=true public_execute=false
POS_S2_FUNCTION pos_set_return_journal(uuid,uuid) runtime_execute=true public_execute=false
POS_S2_FUNCTION pos_update_order_refunded(uuid,text,numeric) runtime_execute=true public_execute=false
test result: ok. 1 passed; 0 failed
```

同一隔離 DB 測試亦實跑 M04／M05／M06／M07／M08／M09 正路，新增實際 POS refund：

```text
D2_NORMAL M04_receipts=201
D2_NORMAL M04_issues=201
D2_NORMAL M09_supplier=201 M09_receipt=201
D2_NORMAL M05_post_journal=201
D2_NORMAL M06_checkout=201 M06_refund=201 M07_plugin_create=201
D2_NORMAL M07_http_dispatch=delivered:1 receiver=1 owner_worker_by_design=true
D2_NORMAL M08_append_audit_log=OK
```

48 業務表關鍵路徑由原 D-2 測試保持，secret／credential 欄均維持拒讀：

```text
D2_TABLE_PRIV table=plugin_secrets SELECT=false
D2_TABLE_PRIV table=audit_context_secrets SELECT=false
D2_COLUMN_PRIV plugins.api_key_hash SELECT=false
D2_COLUMN_PRIV plugin_api_tokens.token_hash SELECT=false
D2_COLUMN_PRIV webhook_delivery_attempts.claim_token SELECT=false
```

### 3.2 真 psql 實測

對允許使用的 `open-lemontree-postgres-1` 執行 psql，9/9 `runtime_execute=t`；以 `lt_app` 實際呼叫不存在 UUID 的 `pos_cancel_sales_order` 成功（no-op、無業務資料改變）：

```text
pos_cancel_sales_order(uuid)                 | t
pos_complete_sales_order(uuid,uuid)          | t
pos_insert_order(jsonb,jsonb,jsonb)          | t
pos_insert_sales_return(jsonb)               | t
pos_insert_sales_return_line(jsonb)          | t
pos_restore_sale_line_quantity(uuid,numeric) | t
pos_set_return_journal(uuid,uuid)            | t
pos_set_sale_line_cogs(uuid,numeric,jsonb)   | t
pos_update_order_refunded(uuid,text,numeric) | t
(9 rows)

 pos_cancel_callable_noop
--------------------------

(1 row)

NOTICE: POS_S2_PLUGIN_SECRETS_READ=DENIED (expected)
NOTICE: POS_S2_AUDIT_SECRETS_READ=DENIED (expected)
 plugin_secrets_select | audit_secrets_select
-----------------------+----------------------
 f                     | f
```

**如實披露 live public 狀態**：該 shared public schema 的 `plugins.api_key_hash`／`plugin_api_tokens.token_hash` `has_column_privilege(lt_app,...) = t`，這是開工前既有、未跑 D-2 provisioning 的狀態（亦與 `RUNTIME_ROLE.md`「本機 stack 未重建／仍用 superuser」一致）；本任務沒有對 live public 執行 grant 或改 ACL。上述 D-2 隔離 provisioning 測試才是新白名單下兩欄均為 `false` 的證據。這個既有 live 狀態應由 operator 按 D-2 升級程序處理，不能當成本次已收窄。

### 3.3 `RUNTIME_ROLE.md` diff 摘要

```diff
+### Function ACL 白名單（POS-S2）
+Provisioning 不再只依賴 migration 副作用，而係自己逐條 REVOKE 後再 GRANT EXECUTE 以下 9 條 pos_*：
+| 建單／完成／取消 | pos_insert_order、pos_complete_sales_order、pos_cancel_sales_order |
+| FIFO 成本 | pos_set_sale_line_cogs |
+| 退貨及回沖 | pos_insert_sales_return、pos_insert_sales_return_line、pos_restore_sale_line_quantity、pos_set_return_journal、pos_update_order_refunded |
+冇授予 plugin claim/complete，亦無新增 secret/credential hash 讀寫權；PUBLIC 不會取得這些函式權限。
```

## 4. Format／lint／typecheck

```text
cargo fmt --all --check
(exit 0，無輸出)

cargo clippy --workspace --all-targets -- -D warnings
Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.02s

cargo clippy -p lt-api --features ee --all-targets -- -D warnings
Finished `dev` profile [unoptimized + debuginfo] target(s) in 4.26s
```

兩個 clippy 均 exit 0、零 warning。`pos-terminal` `tsc --noEmit` 與 `oxlint` 均 exit 0；`web-admin` 同樣 exit 0。

## 5. 全量測試（各只跑一次）

```text
cargo test --workspace --no-fail-fast
CE_BINARIES=62 CE_PASSED=248 CE_FAILED=0 FAILED_MARKERS=0

cargo test -p lt-api --features ee --no-fail-fast
EE_BINARIES=30 EE_PASSED=208 EE_FAILED=0 FAILED_MARKERS=0
```

對照 baseline：CE 246 → **248**、EE 206 → **208**，增加的是兩條 POS-D1 測試；沒有既有測試轉紅或刪減。Shell provisioning 測試按既有設計明確印出 `SKIPPED: no provisioning target`，仍以 passed 計，沒有 `#[ignore]`，亦沒有碰 live compose。

## 6. OpenAPI

`GET /api/v1/pos/orders` 實際生成內容：

```text
occurred_from: in=query required=false type=string format=date
occurred_to:   in=query required=false type=string format=date
security:      [{"bearerAuth":[]}]
x-permission:  "pos:read"
responses:     200,400,401,403,422
```

執行兩次 `cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json`，保存第一次結果後與第二次比較：

```text
OPENAPI_REPEAT_DIFF_EXIT=0
0 /tmp/pos-followup-evidence/openapi-repeat.diff

openapi/openapi.json: validated in 63ms
Woohoo! Your API description is valid.
```

## 7. 前端全部檢查

`pos-terminal`：

```text
npm ci
added 171 packages ... found 0 vulnerabilities
npm run typecheck  → exit 0
npm run lint       → exit 0，0 warning
npm test           → Test Files 16 passed (16), Tests 67 passed (67)
npm run build      → 41 modules transformed, built in 89ms
                     JS 309.50 kB (gzip 98.21 kB), CSS 23.81 kB (gzip 5.54 kB)
```

`web-admin`（源碼零差異）：

```text
npm ci             → added 48 packages ... found 0 vulnerabilities
npm run typecheck  → exit 0
npm run lint       → exit 0，0 warning
npm test           → tests 25, pass 25, fail 0, skipped 0
```

## 8. 禁區與改動集

開工前對 202 個禁區／migration 檔建立 SHA-256，收尾 `shasum -a 256 -c`：

```text
PROTECTED_CHECK_EXIT=0
202/202 OK（無 FAILED）
```

包括 `docs/**`、`prototype/**`、根 `README.md`／`ENGINEERING.md`、根 compose、`.env*`、`guides/**`、`web-admin/**`、`infra/**`、`.github/**`、其他 `docker/**` 及全部既有 migration。

今次實際修改／新增：

- `crates/lt-api/src/routes/mod.rs`
- `crates/lt-api/src/routes/pos.rs`
- `crates/lt-api/tests/d2_least_privilege.rs`
- `crates/lt-api/tests/m00_us_005a.rs`
- `crates/lt-pos/src/models.rs`
- `crates/lt-pos/src/repository.rs`
- `docker/RUNTIME_ROLE.md`
- `docker/runtime-role-grants.sql`（只補白名單註解；9 條 grant 開工時已存在）
- `openapi/openapi.json`
- `pos-terminal/README.md`
- `pos-terminal/scripts/print-smoke.mjs`
- `pos-terminal/src/App.tsx`
- `pos-terminal/src/api.test.ts`
- `pos-terminal/src/api.ts`
- `pos-terminal/src/components/SummaryReport.tsx`
- `pos-terminal/src/components/TerminalBindingDialog.tsx`
- `pos-terminal/src/index.css`
- `pos-terminal/src/pages/RegisterPage.tsx`
- `pos-terminal/src/pages/SummaryPage.tsx`
- `pos-terminal/src/paperConfig.test.ts`（新增）
- `pos-terminal/src/summaryDate.test.tsx`
- `pos-terminal/src/terminalConfig.ts`
- `pos-terminal/src/test/fixtures.ts`
- `pos-terminal/src/types.ts`
- `reports/POS-followup.md`（本報告）

沒有 `git add`／`commit`／`push`／`stash`，沒有刪檔，沒有跑根 `docker compose`，沒有指令超過 10 分鐘；全量 workspace test 只跑 1 次。

## 9. 未做／殘留風險（不當已驗）

1. **實體 58／80mm 熱感打印機仍未驗**：今次證據是真 Chrome PDF，不包括實體字體、驅動、切紙、打印濃度及紙卷自動長度。
2. Chromium 不支援 `<寬> auto`；PDF 使用 320mm 長紙卷 fallback。不同瀏覽器／打印 pipeline 可能不同，Safari／Firefox／WebKit 未驗。
3. 沒有啟動 live Axum HTTP server 做完整登入→結帳→列印 E2E；後端以真 Postgres＋真 Router 整合測試覆蓋，前端 print smoke 使用 API stub。
4. Shared live public schema 的 credential hash 權限屬既有未 provisioned 狀態，見 §3.2；必須由 operator 按 D-2 程序升級，不在本任務偷偷改 live ACL。
5. 既有測試叢集的 shell wrapper 情境需要明確 `LT_PROVISION_PG_TARGET` 才真跑；今次未設，故沿用既有明確 skip。POS-S2 的核心 provisioning 已由獨立 schema 真實執行及 psql 覆核，不是只靠靜態 SQL 檢查。
