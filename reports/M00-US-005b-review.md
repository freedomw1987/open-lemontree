# M00-US-005b 獨立驗證 Review — POS 前端 Surface（`pos-terminal/`）

**Reviewer**：獨立 reviewer（未參與實作）
**日期**：2026-12-28
**被審對象**：`pos-terminal/`（新增，獨立 App）＋ `.github/workflows/ci.yml` 新增 `frontend-pos` job
**Baseline**：`/tmp/lt-base-us-005b/`

---

## 0. 結論

> ⚠️ **本節係第一輪結論。第二輪（收口）結論見「附錄 A」。**
> **第二輪結論仍然係 `failed`**，但 blocker 數目已由 2 個收窄到 1 個（F-2 已完全修好；F-1 只修好一半）。

> ## **`failed`**（需返工）
>
> 理由：DoD-3 五項之中 **第 ⑤ 項「列印收據」實際功能失效**（列印出嚟係空白頁，F-1），另有一項令 POS 喺交付嘅部署方式下**完全無法認證／呼叫 API**（F-2）。
> 其餘部分（金額零浮點、無限捲動、動效、字級、AC-1/2/3/4/5 前端、禁區零差異、CI job、web-admin 與 Rust 全回歸）**經我自己重跑後全部成立**，無假綠。
>
> **最低返工綫（Blocker-to-close）**：F-1、F-2。其餘 findings 屬 MEDIUM／LOW，可隨下一次迭代一併修。

我**冇**改任何 code／config／docs／README／ENGINEERING／compose／`.env*`，**冇** `git add`／`commit`／`push`／`stash`，**冇**刪任何交付檔案。唯一寫入：`reports/M00-US-005b-review.md`（本檔）。我自己寫嘅 5 個 scratch 測試檔建立喺 `pos-terminal/coverage/`（該目錄已被 `pos-terminal/.gitignore` 排除），驗完後已移出 repo 至 `/tmp/lt-pos-e2e/reviewer-tests/`，並重跑 `npm test` 確認交付狀態仍然係 **9 files / 33 tests**。

---

## 1. 環境與我實際跑過嘅指令

```sh
export TEST_DATABASE_URL=postgres://lemon:<redacted>@127.0.0.1:5433/lemon
```

| 步驟 | 指令 | 結果 |
| --- | --- | --- |
| 安裝 | `npm ci`（`pos-terminal/`，第 1 次，共用 npm 快取） | `added 144 packages, and audited 151 packages in 665ms`／`found 0 vulnerabilities`／exit 0 |
| 型別 | `npm run typecheck` | exit 0，0 error（無任何輸出） |
| Lint | `npm run lint`（oxlint） | exit 0，0 warning（無任何輸出） |
| 測試 | `npm test` | **Test Files 9 passed (9)／Tests 33 passed (33)**，Duration 937ms |
| 測試（verbose） | `npx vitest run --reporter=verbose` | 33 個測試名逐個 ✓（見 §2 附表） |
| 建置 | `npm run build` | `✓ 37 modules transformed`／JS **295.78 kB (gzip 94.60 kB)**／CSS 22.00 kB (gzip 5.40 kB)／built in 70ms |
| web-admin | typecheck / lint / test / build | 全綠；test **12 pass / 0 fail / 0 skipped**；build 328.28 kB (gzip 90.33 kB) |
| Rust | `cargo fmt --all --check` | exit 0 |
| Rust | `cargo clippy --workspace --all-targets -- -D warnings` | `Finished ... in 14.66s`，0 warning，exit 0 |
| Rust | `cargo test --workspace`（跑 2 次，第二次全量留檔） | **181 passed / 0 failed / 0 ignored**，exit 0 |

### 1.1 `cargo test --workspace` 逐 binary（非 0 者，全部 25 個）

```text
   3  tests/domain.rs                      18  tests/m00_us_006.rs
   5  tests/api.rs                          1  tests/m00_us_006_review_fixes.rs
   3  tests/error_envelope.rs              14  tests/m00_us_010.rs
   8  tests/m00_us_001.rs                   2  tests/m00_us_010_provisioning.rs
   9  tests/m00_us_002.rs                  10  tests/m00_us_010_review_fixes.rs
  12  tests/m00_us_003.rs                   1  tests/m00_us_010_shell_provisioning.rs
  18  tests/m00_us_004.rs                   3  tests/server_startup.rs
  15  tests/m00_us_005a.rs                  3  tests/csv_io.rs
  18  tests/m00_us_005a_review.rs           6  tests/core.rs
   3  tests/enterprise.rs                   4  tests/events.rs
   4  tests/auth.rs                         8  tests/config.rs
   8  tests/setup.rs                        2  lt_inventory unit
   3  lt_pos unit                           5  lt_accounting/lt_core unit
                                   TOTAL = 181
```

`test result: FAILED` 出現次數：**0**。Doc-tests 10 個 binary、全部 0 失敗。

> 環境附註（非本 story 缺陷）：整合測試直連 `127.0.0.1:5433` 嘅共享叢集（與已知記憶一致），可能留下 cluster 級 role；我**冇**執行任何清理，交由擁有者按既定程序處理。

---

## 2. 必查項 1–11 逐項結果

### ① 自己重跑（typecheck／lint／test／build）

**通過。** 全部數字與作者聲稱一致（9 files／33 tests／JS 295.78 kB／gzip 94.60 kB），無任何灌水。

33 個測試名（我 verbose 實跑，逐個 ✓）：`M06-payment-receivable-1101-requires-a-client`、`M06-payment-cash-1001-and-bank-1002-allow-walk-in-customers`、`M06-refund-allows-exact-remaining-cumulative-quantity`、`M06-refund-blocks-cumulative-over-return-before-api-call`、`M06-refund-rejects-zero-negative-and-unknown-lines`、`M06-api-checkout-sends-string-money-and-idempotency-header`、`M06-api-product-and-order-pagination-use-real-page-per_page-contract`、`M06-api-403-is-explicit-permission-denied-with-request-id`、`M06-api-401-asks-for-relogin-and-never-labels-it-system-error`、`M06-api-day-close-returns-all-fields-without-local-money-coercion`、`M06-api-malformed-success-json-fails-loudly`、`M06-money-avoids-the-0.1-plus-0.2-floating-point-trap`、`M06-money-matches-backend-percent-discount-tax-and-shipping`、`M06-money-matches-fixed-discount-multi-line-4dp-example`、`M06-money-rejects-excess-scale-and-over-discount-instead-of-silent-rounding`、`M06-money-keeps-every-api-monetary-value-as-a-string`、`M06-cart-merges-product-quantities-with-decimal-arithmetic`、`M06-cart-removes-zero-quantity-and-preserves-other-lines`、`M06-cart-fingerprint-is-stable-for-retry-and-changes-for-a-new-cart`、`M06-idempotency-reuses-the-same-key-after-a-5xx-then-rotates-after-success`、`M06-idempotency-reuses-key-after-network-timeout`、`M06-idempotency-changed-payload-gets-a-new-intent-key`、`M06-infinite-loads-next-page-once-and-stops-at-next_page-null`、`M06-infinite-error-stops-automatic-retry-loop`、`M06-infinite-empty-response-has-empty-state-and-zero-extra-request`、`M06-summary-renders-every-required-total-count-and-1001-1002-1101-split`、`M06-summary-print-button-invokes-native-print`、`M06-barcode-input-autofocuses-enter-scans-clears-and-refocuses-for-next-scan`、`M06-add-feedback-has-float-up-and-cart-bump-animation-classes`、`M06-receipt-displays-api-totals-lines-journal-and-fifo-without-recalculation`、`M06-receipt-print-button-invokes-native-print`、`M06-font-large-updates-root-scale-actual-font-size-and-localStorage`、`M06-font-xlarge-preference-survives-remount`。

### ② 金額零浮點（DoD-1 精神）

**通過（無浮點、無靜默截斷、捨入方向全域一致）。**

- **① 掃描**：`grep -rn "parseFloat\|parseInt\|Number(\|Math\.\|toFixed\|\* *0\.01\|/ *100" pos-terminal/src --include='*.ts' --include='*.tsx'`（排除 test 檔）→ 命中只有兩處，**兩處都唔係浮點**：
  - `src/money.ts:24` `value.toDecimalPlaces(4, Decimal.ROUND_HALF_EVEN).toFixed(4)` —— decimal.js 嘅 `toFixed`，輸入係 `Decimal`，輸出係字串。
  - `src/components/ProductFeedback.tsx:11` `animate-float-up` —— CSS class 名，唔係 API。
  `console.` 掃描 → **0 命中**。hardcoded UUID（`src/**` 排除 `src/test/`）→ **0 命中**（UUID 只存在 `src/test/fixtures.ts`，該檔首行明示 `DEV-ONLY TEST FIXTURES：所有 UUID 只供 Vitest，不會進入 production API payload`；我另外 grep 過 `dist/assets/*.js`，fixture UUID **0 命中**，即真係冇入 bundle）。
- **② 我自己寫嘅測試**（`/tmp/lt-pos-e2e/reviewer-tests/review-money.test.ts`，12 個，全綠）：
  - `0.1×3 → "0.3000"`，`0.1+0.2+0.3 → "0.6000"`（冇 `0.30000000000000004`）。
  - **HALF_EVEN 邊界（作者冇測）**：`0.0050 × 1% → "0.0000"`、`0.0250 × 1% → "0.0002"`；我用 `ROUND_HALF_UP` 對照組證明樣本有判別力（HALF_UP 會得 `0.0001`／`0.0003`）→ **確認全域用 HALF_EVEN，與後端 `rust_decimal::round_dp`（MidpointNearestEven）一致**。
  - 真正觸發第 5 位捨入嘅乘法：`0.3333 × 0.3333 = 0.11108889 → "0.1111"`。
  - 負數折扣／負數單價／負數稅率／負數運費 **全部拋錯**（唔會靜默變正數）。
  - 非字串金額輸入（`decimal(12.34)`／`decimal(null)`／`""`／`"NaN"`／`"Infinity"`）→ 全部拋錯，冇隱式 `Number()` 轉換。
  - >4dp 一律拒絕（`"1.00001"`、數量 `1.00001`）→ 拋「四位小數」。
  - 極大值：`999999999999999.9999` 正常；`1e30` 唔會 NaN／Infinity（但見 **F-7**：前端無 NUMERIC(19,4) 上限）。
  - 明細加總恆等：`Σgross_total = subtotal`；`Σ(line_total + tax_amount + shipping_amount) = total`。
  - 百分比 >100、稅率 >1000 → 拒絕。
  - 所有輸出欄位 100% 係 `^-?\d+\.\d{4}$` 字串，**冇一個 number 漏出**。
- **③ API 收發金額係字串**：`src/types.ts` 全部金額欄位係 `string`；`src/api.ts` 用 `JSON.stringify(payload)` 原樣送出；我實測 `posApi.checkout` body `lines[0] = {quantity:"1.0000", unit_price:"0.1000"}` 為字串，**冇 `parseFloat`／`Number`**。
- **④ 靜默截斷／捨入方向**：`src/money.ts:20` `decimal()` 對 >4dp 直接 `throw`（訊息明寫「系統不會靜默捨入」）；`fixed()`／`rounded()` 一律 `ROUND_HALF_EVEN`；`cart.ts` 嘅 `allocate()` 亦用同一個 `rounded()`。**方向一致，無截斷**。
- **⑤ `0.5`／`2.5` 邊界**：作者冇測，我補測（見上），HALF_EVEN 確認。

### ③ DoD-3 五項逐項實證

| DoD-3 項 | 結論 | 證據 |
| --- | --- | --- |
| ① 條碼掃描 | **部分通過（F-3）** | `src/components/BarcodeInput.tsx`：mount 時 `useEffect(() => inputRef.current?.focus(), [])`（行 7）、`Enter` 觸發（行 25）、掃碼後 `finally` 內 `inputRef.current?.focus()` 回復（行 18）、`readOnly={scanning}` 防重入。**但點咗商品卡之後唔會回復焦點**（我實測，見 F-3）。空／錯碼：`RegisterPage.scan()` 對 0 命中 → 帶入手動搜尋；多個近似結果 → 提示點選；唯一結果 → 直接加入。 |
| ② 無限捲動 | **通過** | `src/hooks/useInfinitePage.ts` 用真 `next_page`（`nextRef.current = result.next_page`），`src/components/InfiniteSentinel.tsx` 用真 `IntersectionObserver`（`rootMargin:"160px"`）。商品／歷史單／日結明細三畫面共用同一 hook（`RegisterPage.tsx:44`、`ReturnsPage.tsx:20-25`、`SummaryPage.tsx:39-44`）。失敗即停：catch 分支 `nextRef.current = null; setNextPage(null)` → observer 唔再觸發，只可經 `ErrorMessage` 嘅「重試」→ `reload()` 人手重試。我自己寫嘅測試（`review-infinite.test.tsx`）：快速連續觸發 observer → 只發 1 次請求（`loadingRef` 防重入）；連續 5xx → 4 次觸發後仍只有 1 次請求；`next_page=null` → 到底唔再請求；空結果 → 0 額外請求；換 `fetchPage`（即換搜尋關鍵字）→ 清空舊項由 page 1 重載。**無無限迴圈風險、無重複 key**（key 用 `product.id`／`order.id`，後端 `order by sku,id` 穩定排序）。 |
| ③ 底部懸浮抽屜＋動效 | **通過** | `RegisterPage.tsx:238` 固定底條 `fixed bottom-3 left-3 right-3 z-40 lg:hidden`；點擊開 `role="dialog" aria-label="行動購物車"`，內文 `px-4 pt-3 pb-6`（**同 DESIGN §5「行動端 Sheet 內文統一包覆 px-4 pt-3 pb-6」一致**）。動效真存在：`index.css` 有 `@keyframes float-up-fade / cart-bump / drawer-up` ＋ `.animate-float-up / .animate-cart-bump / .animate-drawer-up`，並支援 `prefers-reduced-motion`。觸控：`min-h-[44px]`／`min-w-[44px]`（抽屜收合鈕、商品卡 `min-h-[132px]`、收款鈕 `min-h-[52px]` ≥ DESIGN 48px）。 |
| ④ 字級切換 | **通過** | 三段 `17.5 / 19.5 / 21.5px` root，**同 DESIGN §2.2.1 逐字一致**（我逐個比過）。持久化：`localStorage["open-lemontree.font-scale"]`。**真影響基準字級**：`applyFontScale()` 設 `document.documentElement.style.fontSize`（inline style 優先），全站 Tailwind 尺寸全部用 rem（`index.css` 自訂 token 亦全部 rem），所以唔係「切換無效」。我實測：切「特大」→ `21.5px`；unmount 再 mount → 仍 `21.5px` ＋ `data-font-scale="xlarge"`（reload 持久化成立）。 |
| ⑤ 列印 | **不通過 → F-1** | `@media print` 存在（`index.css:67-75`）、`window.print()` 真被呼叫（我實測 1 次）、收據含 FIFO 成本拆解（`ReceiptDialog.tsx` 逐 layer 顯示 `layer_id / quantity / unit_cost / cost`）。**但列印出嚟係空白頁** —— 見 F-1。 |

### ④ AC 前端部分

- **AC-4（金額精確性）**：**通過**。我逐項手算核對兩組例值，並用我自己寫嘅測試重算：
  - 組一：`2×100`（行折 1.25）＋`3×33.33`、整單 10%、稅 5%、運費 8.88 → 手算 `subtotal 299.99`、行折 `1.25`、折後 `298.74`、整單折 `29.874`（HALF_EVEN 4dp 不變）、稅 `298.74-31.124=268.866 ×5% = 13.4433`、合計 `268.866+13.4433+8.88 = 291.1893` → **實測 `299.9900／31.1240／13.4433／8.8800／291.1893` ✓ 完全吻合**；分攤 `19.8750 / 9.9990` 亦手算吻合。
  - 組二：`3×12.3456`（行折 1.1111）、固定整單折 0.5555、稅 10%、運費 7.7777 → 手算 `37.0368 / 1.6666 / 3.5370 / 7.7777 / 46.6849` → **實測 ✓ 完全吻合**。
  - **我另外逐行核對算法與後端 `crates/lt-pos/src/models.rs:183 calculate_order` 完全同序同規則**：行折扣 → 整單折扣比例分攤（最後一行吸收餘數）→ 稅以折後商品額計 → 運費獨立分攤。`allocate()` 兩邊都用「非最後一行 `round_dp(4)`、最後一行 `total - used`」→ **前端顯示嘅明細加總恆等總額**。
- **AC-5（日結總結）**：**通過**。`SummaryReport.tsx` 八類數字齊全：`gross_sales`（當日銷售總額）、`discount_total`（折扣總額）、`refund_total`（退貨總額）、`net_income`（淨收入）、`cogs_total`（FIFO COGS 5101）、`gross_profit`（毛利）、`sale_count`（成交筆數）、`return_count`（退貨筆數）＋ **按 1001／1002／1101 拆分**（`payments[]`：`gross_received / refunded / net_received`，並顯示中文科目名）。對應測試存在（作者 `summary.test.tsx`）；我另寫 `review-returns-print.test.tsx` 走真 `App` → `#/p/summary` route，確認由 `/pos/day-close` 讀到真 `DayClose` 後八類數字全部 render。列印按鈕 → `window.print()` ✓。
- **AC-1／2／3（前端部分）**：**通過（我補咗作者冇寫嘅整合測試）**。
  - 結帳／退貨都帶 `Idempotency-Key`：`api.ts` 兩條路徑都 set 咗 header（我實測 refund 送出 `POST /api/v1/pos/orders/{id}/returns` + `Idempotency-Key: key-xyz`）。
  - **同一結帳重試重用同一 key、成功後才換**：我自己 mock 500 → 重試，斷言兩次 header **逐字相同**；成功後再結一單（同一商品）→ **key 不同** ✓。退貨同樣走 `runWithIdempotency`。
  - **應收（credit）必須選客戶**：`validation.ts:5` 擋 `1101` 無客戶；我實測揀 1101 無客戶去結帳 → 顯示「應收帳款（1101）必須選擇客戶」，而且 **完全冇發出 `POST /pos/checkout`** ✓。
  - **前端擋超退**：`validateRefundQuantities` 用「本次＋原單已退」累計比較；我實測 `ReturnsPage` 輸入 `9`（原單 3）→ 顯示「累計退貨量 … 超過原訂單數量 …」，**冇發出 `POST /pos/orders/{id}/returns`** ✓。
- **權限／錯誤處理**：**通過**。我 mock 403 → 畫面標題顯示「權限不足」（唔係「操作未完成」）、並帶 `code` 訊息、`details[]` 逐 field 顯示、`Request ID：req-9`；mock 401 → `ApiError` 前綴「登入已過期，請重新登入」，`ErrorMessage` 標題「請重新登入」。錯誤信封 `code/message/details/request_id` 全部有解析同呈現。

### ⑤ 真實性／假綠掃描

**通過。**
- `test.skip` / `it.skip` / `describe.skip` / `.only(` / `expect(true)` / `toMatchSnapshot` / `it.todo` → **全部 0 命中**（我 grep 咗 `pos-terminal/src`）。
- **邏輯只存在於測試檔？→ 冇。** 我逐個對過：測試用嘅 `calculateCart`／`addToCart`／`updateCartQuantity`／`cartFingerprint`（`src/cart.ts`）就係 `RegisterPage.tsx` 真正 import 嗰四個；`validatePayment`／`validateRefundQuantities`（`src/validation.ts`）就係 `RegisterPage`／`ReturnsPage` 真正 import 嗰兩個；`IdempotencyIntent`／`runWithIdempotency`（`src/idempotency.ts`）就係兩個 page 真正 import 嗰兩個。**冇「測試自己計一套、production 另一套」嘅情況**。
- **我另外用 jsdom 渲染真 `App`／`RegisterPage`／`ReturnsPage` 寫咗 11 個整合測試**（作者完全冇寫 page 層整合測試），全部真打 `fetch`（我 mock），證明 page 層真係用緊同一套邏輯。
- `VERIFICATION.md` 誠實度：**合格**。§1 明寫「本機 `npm ci` 沒有再跑，因為已達 3 次上限；不假報 `npm ci` 通過」，§12 明寫未 build Docker image、未跑真瀏覽器／live API E2E。**冇「未跑就寫已跑」**。（我已補跑 `npm ci` → 成功；見 §1。）

### ⑥ 硬編碼／契約

**通過（0 硬編碼門店／倉庫／商品 ID；API 路徑同 OpenAPI 對得上）。**

- `VITE_API_BASE` **有用**：`api.ts:6` `(import.meta.env.VITE_API_BASE ?? "/api/v1")`（`npm run dev` 同 nginx 部署都用相對 `/api/v1` → 免 CORS）。`VITE_POS_STORE_ID / STORE_NAME / WAREHOUSE_ID / WAREHOUSE_NAME / CASH_ACCOUNT_ID / BANK_ACCOUNT_ID / RECEIVABLE_ACCOUNT_ID / VITE_WEB_ADMIN_URL` 全部喺 `terminalConfig.ts` 有消費，**冇寫死預設 UUID**（預設係空字串 + 「未綁定門店」）。門店／倉庫／科目一律要經 `TerminalBindingDialog` 或 env 綁定。
- **逐個對 `openapi/openapi.json` 抽查 5 個 POS operation（+2 個 catalog）**，全部一致：

| 前端呼叫 | Openapi operation | 方法／路徑 | query | body 欄位 | 回應欄位 | 判定 |
| --- | --- | --- | --- | --- | --- | --- |
| `posApi.products` | `list_pos_products` | `GET /api/v1/pos/products` | `q,page,per_page` ✓ | — | `Page_PosProduct{items,total,page,per_page,next_page,total_pages}` ✓ | ✓ |
| `posApi.orders` | `list_orders` | `GET /api/v1/pos/orders` | `store_id,status,page,per_page` ✓ | — | `Page_SalesOrder` ✓ | ✓ |
| `posApi.checkout` | `checkout` | `POST /api/v1/pos/checkout` | — | `CheckoutRequest{store_id,warehouse_id,currency,client_id,lines[],discount{kind,value},tax_rate,shipping_total,payment{method,account_id,client_id}}` ✓ | `SalesOrder` ✓ | ✓ |
| `posApi.refund` | `refund` | `POST /api/v1/pos/orders/{id}/returns` | — | `RefundRequest{lines[{original_line_id,quantity}]}` ✓ | `SalesReturn` ✓ | ✓ |
| `posApi.dayClose` | `day_close` | `GET /api/v1/pos/day-close` | `date,store_id` ✓ | — | `DayClose{date,store_id,gross_sales,discount_total,refund_total,net_income,cogs_total,gross_profit,sale_count,return_count,payments[]}` ✓ | ✓ |
| `catalogApi.clients` | `list_clients` | `GET /api/v1/catalog/clients` | `status,page,page_size` ✓（catalog 用 `page_size` 而 POS 用 `per_page`，前端**用對咗各自嘅名**） | — | `Page_Client{...,page_size}` ✓ | ✓ |
| `catalogApi.customFields` | `list_custom_fields` | `GET /api/v1/catalog/custom-fields` | `status,page,page_size` ✓ | — | `Page_CustomFieldDefinition` ✓ | ✓ |

  額外核對：`DiscountKind` enum = `percent|fixed` ✓（前端送 `"percent"`／`"fixed"`）；`PaymentInput.method` 為自由字串，前端送 `cash|bank|receivable` ✓（對應 1001/1002/1101）；`SalesOrderLine` 必填 13 個欄位（含 `cogs_total`、`fifo_allocations`）**全部對得上**，`ReceiptDialog` 用到嘅 `cogs_total`／`fifo_allocations[].{layer_id,quantity,unit_cost,cost,received_at}` 全部存在 ✓。
- 權限碼核對：`pos:read` / `pos:create` / `pos:refund` / `pos:day_close` 同 `crates/lt-api/src/routes/pos.rs:17-20` 及 `crates/lt-identity/src/permissions.rs:63-66` **逐字一致** ✓。

### ⑦ 禁區比對（vs `/tmp/lt-base-us-005b/`）

**通過（零差異）。**

```sh
$ diff -rq --exclude=.git /tmp/lt-base-us-005b . | grep -v "Only in .*: pos-terminal"
Files ./.github/workflows/ci.yml and ./.github/workflows/ci.yml differ
```

逐區再比（全部空輸出 = 零差異）：`crates/**`、`web-admin/**`、`openapi/**`、`docs/**`、`prototype/**`、`README.md`、`ENGINEERING.md`、`docker-compose.yml`、`docker-compose.runtime-role.yml`、`.env.example`、`.dockerignore`、`.gitignore`、`Cargo.toml`、`Cargo.lock`、`reports/**`（連 reports 都零差異，作者冇偷改報告）。
唯一變更：`.github/workflows/ci.yml` **只新增** `frontend-pos` job（`diff` 出 `rust`／`frontend`／`cdk-synth` 三個既有 job **逐字未動**）。
交付物冇夾帶：`pos-terminal/node_modules`、`pos-terminal/dist` 都被 `pos-terminal/.gitignore` 排除（`git check-ignore -v` 確認），`git status` 唔會見到。

### ⑧ 回歸

**通過。**
- `web-admin`：typecheck exit 0、lint exit 0（0 warning）、**test 12 passed / 0 failed / 0 skipped**、build 成功（328.28 kB／gzip 90.33 kB）。
- `cargo fmt --all --check` → exit 0。
- `cargo clippy --workspace --all-targets -- -D warnings` → exit 0，0 warning。
- `cargo test --workspace` → **181 passed / 0 failed**，與 baseline 逐 binary 一致，**零下跌**。

### ⑨ CI job 正確性

**通過（唔會因為設定問題永遠紅）。**
- `frontend-pos` job：`actions/checkout@v4` → `actions/setup-node@v4`（`node-version: "22.18"`，對齊 `package.json` `engines.node >= 22.18.0`）→ `npm ci`（`working-directory: pos-terminal`）→ typecheck / lint / test / build。
- `package-lock.json` **存在**並已提交（`pos-terminal/.gitignore` 只排除 `node_modules/ dist/ coverage/ *.log`）。`lockfileVersion=3`。
- `.npmrc`（`legacy-peer-deps=true`）**入咗 repo**，`npm ci` 喺 CI／Docker／本機都讀到同一份 → 我本機 `npm ci` 實跑成功（作者因配額冇跑過，我補咗）。
- `cache: npm` + `cache-dependency-path: pos-terminal/package-lock.json` 路徑正確（相對於 workspace root）。
- Job **冇加 `if:` 條件**，所以一定會行（`frontend` job 用 `hashFiles('web-admin/package.json') != ''`，POS 呢邊係刻意唔設條件 → 唔會靜默 skip）。
- **Dockerfile 可 build（讀一遍，冇真 build image）**：`FROM node:22-alpine` → `COPY package.json package-lock.json .npmrc ./` → `npm ci` → `COPY src ./src` → `npm run build`（= `tsc --noEmit && vite build`；`tsconfig.json` `include:["src","vite.config.ts"]` 會 typecheck `src/test/*`，但 devDependencies 已由 `npm ci` 裝齊，**唔會因為缺 devDeps 而 build 失敗**）；runtime 階段 `nginx:alpine` + `nginx.conf` + `COPY --from=build /app/dist`。`pos-terminal/.dockerignore` 排除 `node_modules`/`dist`/`coverage`/`*.log` → build context 乾淨 ✓。
- `nginx.conf`：`location /api/ → proxy_pass http://lemontree_api;`（對應前端預設 `VITE_API_BASE=/api/v1` ✓）、`location = /health` ✓、`location / → try_files … /index.html`（支援 hash route，hash 唔需要 fallback 規則，但有亦無害）✓、SPA fallback 正確。

### ⑩ 我自己搵到嘅新問題

見 §4 Findings（F-1 … F-14）。

### ⑪ 對齊設計

- **`pos-terminal/src/index.css` tokens vs `docs/DESIGN.md` §2**：我用腳本逐個抽比 —— **37 個 token 全部同名存在、值全對**（唯一「差異」係 DESIGN 用 `4px (0.25rem)` 雙寫、CSS 用 `0.25rem`，等值）。字級三段 `17.5 / 19.5 / 21.5px` ✓、行高 `1.6` ✓、`--text-kpi` 配 `tabular-nums` ✓、`prefers-reduced-motion` ✓。
- **三個 hash route**：`#/p/register`、`#/p/returns`、`#/p/summary` ↔ DESIGN §4 `/p/register`、`/p/returns`、`/p/summary` ✓（**冇自創 route**；`App.tsx` 對未知 hash fallback 去 `#/p/register`）。
- **自創色階**：**有** —— 14 處 raw Tailwind 色階（`slate-200/300/400/700/950`、`emerald-50`、`red-50/300`、`amber-50`）繞過 token 系統，其中 `to-emerald-50`（`Shell.tsx:18`）**根本唔係品牌綠 `#059669`**（Tailwind emerald-50 = `#ecfdf5`，emerald-500 = `#10b981`）。見 **F-5**。

---

## 3. DoD-3 五項 ＋ AC 前端部分 對照總表

| 條目 | 驗咗咩 | 點驗 | 實際值 | 通唔通 |
| --- | --- | --- | --- | --- |
| DoD-3 ① 常駐自動聚焦連續掃碼 | mount autofocus、Enter 觸發、掃碼後回復焦點、連續掃碼、空／錯碼處理 | 讀 `BarcodeInput.tsx` + 自寫 jsdom 測試（REVIEW-26） | 掃碼後 focus ✓；**點商品卡後 focus 唔回復 ✗** | **部分**（F-3） |
| DoD-3 ② 三畫面真 `next_page` 無限捲動 | `IntersectionObserver`、真 `next_page`、失敗即停、無限迴圈／重複 key | 自寫 5 個測試（REVIEW-15…19） | 到底停 ✓；5xx 停 ✓；重入只有 1 請求 ✓；換頁清空 ✓ | ✅ |
| DoD-3 ③ 手機底部抽屜＋float-up＋cart-bump＋44px | 窄螢幕抽屜、動效 class／keyframes、觸控目標 | 讀 CSS＋自寫測試（REVIEW-27） | `lg:hidden` 固定底條 ✓、drawer `px-4 pt-3 pb-6` ✓、3 個 keyframes ✓、`min-h-[44px]` ✓ | ✅ |
| DoD-3 ④ 17.5／19.5／21.5px 持久化字級 | 三段值、localStorage、真影響 rem 基準 | 讀 `fontScale.ts`／`index.css` + 自寫測試（REVIEW-31） | 值同 DESIGN 一致 ✓；remount 後持久 ✓；root font-size 實改 ✓ | ✅ |
| DoD-3 ⑤ FIFO 收據＋日結列印 | `@media print`、隱藏導航／按鈕、`window.print()`、FIFO 拆解、**列印結果真係印得出** | 讀 CSS＋自寫 DOM／選擇器證據鏈（REVIEW-33） | 按鈕／FIFO ✓；**列印頁 = 空白 ✗** | **不通過**（F-1） |
| AC-1 結帳（前端） | 應收必選客戶、真 payload、金額字串 | 自寫整合測試（REVIEW-23） | 1101 無客戶 → 阻擋且 **零 API 請求** ✓ | ✅ |
| AC-2 冪等（前端） | 同 key 重試、成功後才換 | 自寫整合測試（REVIEW-24）+ 單元（REVIEW-20…22） | 500→重試同 key ✓；成功後新購物車新 key ✓；timeout 同 key ✓ | ✅ |
| AC-3 退貨（前端） | 累計超退前端擋 | 自寫整合測試（REVIEW-29） | 輸入 9 > 原單 3 → 擋下且 **零 returns 請求** ✓ | ✅ |
| AC-4 金額精確＋收據 | 兩組例值逐項手算、與後端算法逐行比 | python/node 手算 + 自寫測試（REVIEW-11、REVIEW-12） | `299.9900/31.1240/13.4433/8.8800/291.1893` ✓；`37.0368/1.6666/3.5370/7.7777/46.6849` ✓；與 `calculate_order` 同序 ✓ | ✅ |
| AC-5 日結總結（前端） | 八類數字＋1001/1002/1101 拆分 | 讀 `SummaryReport.tsx` + 走真 route 測試 | 八類齊 ✓、三科目拆分 ✓、列印 ✓ | ✅ |
| 權限／錯誤 | 401／403／422 呈現、錯誤信封 | 自寫 401/403 測試（REVIEW-25） | 403→「權限不足」+details+request_id ✓；401→「請重新登入」✓ | ✅（401 有 UX 缺口，見 F-2） |

---

## 4. Findings（嚴重度排序）

### 🔴 F-1 — **HIGH** — 列印收據印出**空白頁**（DoD-3 ⑤ 失效）

- **位置**：`pos-terminal/src/index.css:71`
- **證據鏈（我實測，唔係推測）**：
  1. `index.css:71`（`@media print` 內）：`body:has([role="dialog"]) [data-app-main] { display: none !important; }`
  2. `Shell.tsx` 渲染 `<main data-app-main className="p-4 sm:p-5">{children}</main>`；`ReceiptDialog` 由 `RegisterPage.tsx` **inline** render（`{receipt && <ReceiptDialog …/>}`），**冇用 React portal** → 收據 dialog 係 `<main data-app-main>` 嘅 DOM 後代。
  3. 我嘅 jsdom 測試（`review-print-proof.test.tsx` / REVIEW-30 / REVIEW-33）：
     - `main.contains(dialog) === true`（實測 true）；
     - `document.querySelector('body:has([role="dialog"]) [data-app-main]')` **match 到嗰個 main**（jsdom nwsapi 支援 `:has()`，實測非 null 且 `=== main`）；
     - print block 內**冇任何**以 `[role="dialog"]` 為選擇器嘅規則設定 `display`（我逐條 parse 過 print block）。
  4. CSS 語意：`display: none` 令元素**及其全部後代**唔生成 box、唔被 render（CSS Display 3 §2.5 / CSS 2.1 §16.3），後代無法用自己嘅 `display` 覆蓋祖先嘅 `none`。`[role="dialog"] { position: static !important; … }` 只改 position／overflow／background／padding，**改唔到 display**。
  5. ⇒ **print 媒體下 `<main>` 整棵被收埋，收據 dialog 亦被收埋 → 列印出嚟係空白頁。**
- **影響**：DoD-3 ⑤「列印收據」實際不可用；收據係 AC-1/AC-4 嘅交付物（「生成含 FIFO 成本拆解之可列印收據」）。同一 bug 亦令**手機購物車抽屜**（`role="dialog"`）同**終端機綁定 Dialog**開著時列印變空白。
- **作者報告落差**：`VERIFICATION.md` §7 ⑤ 只聲稱「`index.css:67-75`（print 隱藏導航／按鈕／背景操作頁）」＋測試 32（`window.print()` 被呼叫 1 次）—— **冇驗過印出嚟係乜**。測試只證明「按鈕會叫 print」，唔證明「印得到嘢」。
- **建議修法（最推薦）**：**用 React portal 把收據／抽屜／綁定 Dialog 渲染到 `document.body`**（`createPortal(<ReceiptDialog/>, document.body)`），令佢們脫離 `main`，print 規則就只會收埋操作頁而保住收據；次選：將 print 規則改成只隱藏 `main` 內**非** dialog 嘅內容（例如 `main > :not([role="dialog"])`），或直接俾 `ReceiptDialog` 加 `data-print-root` 並用 `[data-print-root] { display:block !important }`。
- **補測要求**：加一個 jsdom 測試，斷言「收據 dialog **唔係** `[data-app-main]` 嘅後代」；以及一個真瀏覽器／PDF 測試（`Page.printToPDF`）斷言 PDF 內含單號文字。

### 🔴 F-2 — **HIGH** — POS **冇登入／token 刷新**機制；按交付嘅部署方式，全部 API 呼叫都會 401

- **位置**：`pos-terminal/src/api.ts:7,27-31,43`；`pos-terminal/src/App.tsx:10`（`ROUTES` 只有三條）；`pos-terminal/README.md`（「先在 Web Admin 登入，再開 POS」「Access Token 與 `web-admin` 共用 `open-lemontree.token`」）；`pos-terminal/README.md`（compose overlay `ports: - "8092:80"`）
- **事實**：
  - `pos-terminal` **冇** `/auth/login` 呼叫、**冇**登入頁（`grep "auth/login\|auth/refresh\|password"` → 0 命中）、**冇**讀 `open-lemontree.refresh-token`。
  - `api.ts:43` 只有喺 `localStorage["open-lemontree.token"]` 存在時先加 `authorization: Bearer …`；冇 token → 全部 POS operation（openapi 全部 `security: bearerAuth`）→ **401**。
  - `web-admin` 有 `src/pages/LoginPage.tsx`，token key 同 POS 一樣（`web-admin/src/api.ts:688` `open-lemontree.token`），但 **localStorage 係 per-origin**（scheme+host+port），而交付嘅部署把 web-admin 放喺 `8081`（`docker-compose.yml` `WEB_HOST_PORT:-8081`）、POS overlay 放喺 `8092` → **唔同 origin → token 唔會共用**。
- **可重現步驟**：
  1. 依 `pos-terminal/README.md` 起 `docker-compose.yml` + `docker-compose.pos.yml`（POS 喺 `http://localhost:8092`）。
  2. 喺 `http://localhost:8081` 用 web-admin 登入（token 寫入 8081 origin 嘅 localStorage）。
  3. 開 `http://localhost:8092/#/p/register` → `localStorage.getItem("open-lemontree.token")` 為 **null** → 商品列表請求 **401** → 畫面只會顯示「請重新登入」，而 **POS 內冇任何登入入口** → 功能完全不可用。
- **影響**：POS Surface 喺交付路徑下無法使用；即使將兩個 App 放同一 origin，access token 過期後 POS 都冇 refresh 機制（web-admin 有 `open-lemontree.refresh-token` + refresh 流程，POS 冇）。
- **建議修法（最推薦）**：**同一 origin 部署** —— 改為由 web-admin 嘅 nginx 同時伺服 POS 靜態檔（例如 `/pos/` 路徑），令 token 自然共用；並**同時**在 POS 加一個 `/auth/login` 最小登入頁（或至少讀 `open-lemontree.refresh-token` 走 `/auth/refresh` 自動續期），因為櫃檯終端唔應該依賴另一個 App 嘅 localStorage。次選：`VITE_API_BASE` 指向跨 origin API + 自己做 token 交接（需處理 CORS）。
- **備註**：AC-1 嘅前提係「店員已登入」，所以 DoD 文字冇要求登入頁；但「接真 POS API」呢句喺交付部署下唔成立，所以評 HIGH 而唔係 LOW。

### 🟠 F-3 — **MEDIUM** — 條碼輸入「常駐自動聚焦」有缺口：點咗商品卡之後唔會回復焦點

- **位置**：`pos-terminal/src/components/BarcodeInput.tsx:7,18`
- **證據**：我嘅 jsdom 測試（REVIEW-26）—— 掃碼後 `expect(input).toHaveFocus()` ✓；但 `user.click(商品卡)` 之後 `expect(input).not.toHaveFocus()` **通過**（即實測係**冇**焦點），`document.activeElement` 係「加入 測試商品」按鈕。`useEffect(() => inputRef.current?.focus(), [])` 只喺 mount 行一次，掃碼後嘅 `finally` 只喺 `scan()` 路徑行。
- **影響**：收銀員用手指點商品卡（觸控場景好常見）之後，條碼槍再掃描會「打唔入字」，要手動點返輸入框 —— 削弱 DoD-3 ① 嘅「常駐自動聚焦連續掃碼」。
- **建議修法**：加全域 focus 回復機制（例如 `window` 層 `focusin` 監聽，若焦點落到非輸入元素就喺 `requestAnimationFrame` 回復到條碼框；或用 `onPointerDown` 喺商品卡／按鈕上 `event.preventDefault()` 避免焦點離開輸入框）。補測：點商品卡後斷言 `input` 仍然 `toHaveFocus()`。

### 🟠 F-4 — **MEDIUM** — 退貨（不可逆操作）缺二次確認 Dialog，違反 DESIGN §5

- **位置**：`pos-terminal/src/pages/ReturnsPage.tsx:97-99`
- **證據**：`DESIGN.md` §5 明確寫「危險或不可逆操作（…**發起退貨**或紅沖 Reversing Entry、執行 `cdk destroy`）統一彈出二次確認 `Dialog`，確認按鈕置於右側並以 `--color-semantic-danger` 標示」。`ReturnsPage` 嘅「確認退貨並回沖（重試沿用同一 Key）」按鈕**直接** `void refund(order)`，**冇任何確認步驟**；按鈕亦**冇用 `--color-semantic-danger`**（用 `--color-semantic-warning`）。
- **影響**：誤觸即產生不可逆嘅退貨＋庫存回沖＋反向分錄（AC-3）。
- **建議修法**：加 `Dialog` 二次確認（列出退貨行、數量、金額），確認鈕用 `var(--color-semantic-danger)`。

### 🟠 F-5 — **MEDIUM** — 14 處用 raw Tailwind 色階，違反 DESIGN §2「唯一視覺真相源」

- **位置（`grep` 實測）**：`src/components/Shell.tsx:18`（`from-slate-200 to-emerald-50`）、`Shell.tsx:19`（`border-slate-300`）、`src/components/ErrorMessage.tsx:5,10`（`border-red-300 bg-red-50`）、`src/components/ReceiptDialog.tsx:8,15,22,44`（`bg-slate-950/50`、`border-slate-400`×3）、`src/components/TerminalBindingDialog.tsx:31`（`bg-slate-950/50`）、`src/components/ProductFeedback.tsx:26`（`border-slate-700`）、`src/pages/RegisterPage.tsx:158`（`bg-amber-50`）、`RegisterPage.tsx:244`（`bg-slate-950/40`）
- **影響**：`DESIGN.md` §2 開宗明義「Design Tokens（唯一視覺真相源）」，§1.2「跨 Surface 同一套語言」。**`to-emerald-50`（`#ecfdf5`）同品牌綠 `#059669` 唔係同一隻綠**，POS 外殼漸變同 Web Admin 唔會一致；錯誤紅亦冇用 `--color-semantic-danger`。
- **建議修法**：改用 `var(--color-*)` token（例：錯誤底色用 `var(--color-semantic-danger)` + 淺底用 `color-mix(in srgb, var(--color-semantic-danger) 8%, white)`；外殼漸變用 `var(--color-bg-canvas)` → `var(--color-brand-soft)`）。

### 🟡 F-6 — **LOW** — DESIGN §3.2 要求「當日結帳總結」導航附「今日淨收入即時徽章」，未實作

- **位置**：`pos-terminal/src/components/Shell.tsx:5-9,32-37`
- **證據**：`DESIGN.md` §3.2：「切換「收銀結帳 `/p/register`」／「訂單與退貨 `/p/returns`」／「**當日結帳總結 `/p/summary`（附今日淨收入即時徽章）**」」。`Shell` 嘅 `ROUTES` 只有 `{hash,label}`，nav button 只 render 文字，**冇淨收入徽章**。
- **建議修法**：nav 由 `posApi.dayClose(今日, storeId)` 取 `net_income` 顯示徽章（可重用現成 hook + 快取）。

### 🟡 F-7 — **LOW** — 前端金額冇 NUMERIC(19,4) 上限，會計出後端必定拒絕嘅金額

- **位置**：`pos-terminal/src/money.ts:11-24`（`decimal()` 只驗 ≤4dp，冇上限）；後端 `crates/lt-pos/src/models.rs:13,55-60`（`MAX_MONEY = "999999999999999.9999"`，超出 → 422「數值超出 NUMERIC(19,4) 安全上限」）
- **證據**：我嘅測試（REVIEW-7）—— `1e30` 單價前端正常計出 `"1000000000000000000000000000000.0000"`（冇 NaN，但遠超後端上限），送到 API 必被 422。
- **建議修法**：`money.ts` 加同一個 `MAX_MONEY` 常數並喺 `decimal()` 拋錯，令錯誤喺前端就出現。

### 🟡 F-8 — **LOW** — 413（POS body > 1 MiB）冇專屬訊息

- **位置**：`pos-terminal/src/api.ts:17`（只對 401／403 特判，其餘 → 「API 請求失敗」）；`ErrorMessage.tsx:6` → 顯示「操作未完成」。
- **證據**：openapi 對 `POST /pos/checkout`、`/pos/orders`、`/pos/orders/{id}/returns` 都列咗 `413 — POS body 超過 1 MiB`。前端會顯示成「操作未完成：<server message>」，收銀員睇唔出係「單太大」。
- **建議修法**：`ApiError` 加 413 → 「單據內容過大，請減少明細行數」。

### 🟡 F-9 — **LOW** — API 回應 body 冇做 schema 驗證，壞 payload 會喺 render 階段爆白屏

- **位置**：`pos-terminal/src/api.ts:66` `return body as T;`（無驗證）
- **證據**：我嘅測試用一個**缺 `payments`** 嘅 day-close body mock，`SummaryReport.tsx:36` `summary.payments.map` 直接 `TypeError: Cannot read properties of undefined (reading 'map')` → React 整棵 render 炸掉（vitest 報 `Uncaught Exception`）。
- **建議修法**：`requestApi` 加輕量 runtime guard（至少檢查 `items`／`payments` 等陣列欄位存在），壞回應 → 明確錯誤訊息而唔係白屏。

### 🟡 F-10 — **LOW** — 「日結明細」其實係前端過濾**全部**歷史訂單

- **位置**：`pos-terminal/src/pages/SummaryPage.tsx:39-44`（`posApi.orders(storeId, "", page, 20)`）＋ `:45-46`（`order.occurred_at.startsWith(date)` client-side 過濾）
- **影響**：改日期唔會重新載入；而且要無限捲完全部歷史單先睇到嗰日明細。openapi 冇日結明細 endpoint，README 有主動聲明（誠實），但使用者體驗同「日結明細」字面唔符。
- **建議修法**：至少喺 `fetchOrders` 加 `date` 依賴令換日期重載，並用搜尋條件由後端收窄；或喺 UI 明確寫「明細 = 該門店全部訂單（前端按日期過濾）」。

### 🟡 F-11 — **LOW** — POS 完全唔處理 refresh token

- **位置**：`pos-terminal/src/api.ts:7`（只讀 `open-lemontree.token`）；`web-admin/src/api.ts:689` 有 `open-lemontree.refresh-token`（POS 冇讀）
- **影響**：access token 過期 → 401 → 「請重新登入」但無路可走（同 F-2）。
- **建議修法**：POS 加 `/auth/refresh` 自動續期（讀 `open-lemontree.refresh-token`）。

### 🟡 F-12 — **LOW** — 新增嘅 `VITE_POS_*` 環境變數冇入根 `.env.example`

- **位置**：`pos-terminal/src/terminalConfig.ts:8-15` vs 根 `.env.example`（零差異，禁區）
- **影響**：部署者睇 `.env.example` 唔會知有 POS 綁定變數；只喺 `pos-terminal/README.md` 有記錄。考慮到 `.env.example` 喺本任務禁區（唔准改），建議由 coordinator 開一個獨立小任務補。
- **建議修法**：下一輪（非禁區）將 `VITE_API_BASE`、`VITE_POS_*`、`VITE_WEB_ADMIN_URL` 補入 `.env.example`。

### 🟡 F-13 — **LOW** — 終端機綁定唔驗 UUID 格式

- **位置**：`pos-terminal/src/components/TerminalBindingDialog.tsx:30-37`（只檢查非空）；`src/terminalConfig.ts:35`（`terminalReady` 只檢查非空）
- **影響**：打錯一個字 → 結帳時先收到 403／422 422「UUID 格式錯誤」，櫃檯即場難排查。
- **建議修法**：綁定時用 UUID regex 驗一次。

### 🟡 F-14 — **LOW** — 「重試結帳（沿用同一 Key）」按鈕文案會被非結帳錯誤誤導

- **位置**：`pos-terminal/src/pages/RegisterPage.tsx`（checkout 按鈕 label 用 `error ? "重試結帳（沿用同一 Key）" : "收款結帳"`；但 `error` 同時被 `scan()` 用嚟設條碼錯誤）
- **影響**：掃碼失敗（例如網絡抖）之後，收款按鈕會變成「重試結帳（沿用同一 Key）」，但其實上一單根本未開始過。
- **建議修法**：分開 `checkoutError` / `scanError` 兩個 state。

---

## 5. 做得好、值得保留嘅嘢

1. **金額模型真係零浮點**：decimal.js + `precision 40` + `ROUND_HALF_EVEN` + 4dp 硬拒絕 + 所有 API 金額維持字串；我 12 個獨立測試（含 HALF_EVEN 邊界判別樣本）全部通過，**同後端 `rust_decimal` 算法逐行對得上**。
2. **冪等意圖模型設計得對**：`IdempotencyIntent` 綁 payload fingerprint，失敗（5xx／timeout／409）唔會換 key，成功才清；我實測「500 → 重試同 key → 成功 → 新一單新 key」全链路。
3. **無限捲動真用 `next_page`**，失敗即斷 observer（只准人手重試），冇無限請求迴圈；我用 4 個獨立情境（重入／5xx／到底／空結果）壓過。
4. **Design tokens 100% 對得上 DESIGN §2**（37/37），字級三段、rem 基準、`prefers-reduced-motion`、44px 觸控目標都做咗。
5. **收據唔重算**，全部直接取 API 值（含 FIFO layer 拆解、Journal、Idempotency-Key），符合 AC-4「收據與帳目 100% 吻合」。
6. **禁區乾淨**：`crates/`、`web-admin/`、`openapi/`、`docs/`、`prototype/`、`README.md`、`ENGINEERING.md`、`compose`、`.env*` **零差異**；CI 只新增一個 job。
7. **作者報告誠實**：明確列出「未跑 npm ci」「未 build Docker image」「未跑真瀏覽器 E2E」，冇假報。（我已補跑 `npm ci` → 成功。）

---

## 6. 未驗證清單（我冇做到，唔當作已通過）

| 項目 | 點解未做 | 建議下一步 |
| --- | --- | --- |
| **真瀏覽器列印預覽 / PDF 輸出**（即 F-1 嘅最終一哩） | 本機 headless Chromium 啟動被環境安全分類器攔截（`--no-sandbox` / remote-debugging pattern），我冇繞過 | F-1 修好後，用 `Page.printToPDF` 或人手 Ctrl+P 確認 PDF 內有單號／金額文字；並加一條 CI 可跑嘅列印 smoke test |
| **真瀏覽器互動 E2E**（掃碼連續、抽屜開合、動效實感） | 同上 | 建議喺 `pos-terminal` 引入 Playwright（需先解決安裝攔截）做一條 E2E job |
| **live API 端到端**（真 Axum API + 真 Postgres 落單） | 任務限制唔准起 stack／唔准 `docker compose` | 已有 Rust 端 181 個測試覆蓋後端；前端只需 1 條 smoke（真 token → 真 checkout → 真收據） |
| **Docker image 真 build** | 任務明確唔准真 build（耗時） | 讀 code 已確認 build context／`.npmrc`／lockfile 齊；建議 CI 加 `docker build -t pos:ci pos-terminal` 一句 |
| **`npm ci` 喺 CI 機器（Linux / node 22.18）實跑** | 本機係 macOS + node 22.23 | `frontend-pos` job 第一次跑就要留意；`.npmrc` 已鎖 `legacy-peer-deps=true`，lockfile 同 npm 版本綁定風險低 |
| **`pos-terminal` 嘅 nginx 對 `api:8080` upstream 嘅實機 proxy** | 唔准起 compose | 同上 |
| **ACCESSIBILITY 全量審核**（鍵盤巡覽、screen reader、對比度） | 非本次必查項 | 我只驗咗 `aria-*`／`role`／`min-h-[44px]`；正式上線前建議跑 axe |
| **`ops-cli` / `web-admin` 對 POS 嘅跨 Surface 一致性** | 非本 story 範圍 | 見 F-5（色階）同 F-6（徽章） |

---

## 7. 建議返工次序

1. **F-1**（列印空白頁）—— 用 portal 修，改動細、影響 DoD-3 ⑤；同時補 jsdom + PDF 兩層測試。
2. **F-2**（無法認證）—— 決定部署形態（同一 origin nginx vs POS 自帶登入頁），二選一；同時補 refresh-token 續期（F-11）。
3. **F-3**（條碼焦點）＋ **F-4**（退貨二次確認）—— 兩個 UX 正確性項，改動細，各自配一條測試。
4. **F-5**（色階 token 化）＋ **F-6**（淨收入徽章）＋ **F-7…F-14** —— 一次迭代清晒。
5. 收尾前重跑：`pos-terminal` typecheck／lint／test／build、`web-admin` 四項、`cargo fmt/clippy/test --workspace`（必須維持 **181**）、禁區 diff（必須仍然只多 `frontend-pos` job）。

---

---

# 附錄 A. 第二輪收口（Round 2 · 2026-12-28）

**被審對象**：`pos-terminal/` 第二輪返工（作者針對我第一輪 F-1…F-14 全部重做，自報 53 tests / 14 files）
**禁區 baseline**：`/tmp/lt-base-us-005b/`（同第一輪）
**方法**：以下每一個結論都係**我自己重跑／我自己寫測試／我自己用真瀏覽器量出嚟**。
我**未採信** `pos-terminal/VERIFICATION.md` 任何一句結論；下面 §A.10 會逐句對帳。

---

## A.1 第二輪結論

> ## **`failed`**（仍需返工，但範圍已由 2 個 blocker 收窄成 1 個）
>
> **F-2 已经完全修好** —— 我自己寫嘅 7 個獨立項目（未登入零 fetch／登入成功／401→refresh→重播／refresh 失敗→清 token／重播再 401→唔 loop／併發單飛／logout）**全部 ✓**。
>
> **F-1 只修好一半** —— 收據內容而家真係**印得到**（真瀏覽器 PDF 有單號同金額），但**列印輸出嘅第一頁依然係空白頁**，
> 而且作者嗰條測試**結構上根本唔可能偵測到呢件事**（jsdom 完全唔理 `@media print`；我自己寫嘅獨立測試喺交付碼上 **FAIL**）。
>
> 本輪任務明確指示：「**如果結論係『仍然可能空白』，直接判 failed**」—— 我嘅結論就係「仍然空白（第一頁）」，所以我判 **`failed`**。

### A.1.1 F-1…F-14 逐項裁定

| # | 第一輪嚴重度 | 第二輪裁定 | 一句話理由 |
| --- | --- | --- | --- |
| **F-1** 列印空白頁 | 🔴 HIGH | **部分通過** | 收據內容印得到（真 PDF 有字），但**列印第一頁仍然空白**；作者測試喺 jsdom 係空斷言，擋唔住 |
| **F-2** POS 冇登入／refresh | 🔴 HIGH | **✅ 通過** | 我 7 個獨立項目全過（另有 2 個 LOW 殘留，見 §A.4.2） |
| **F-3** 掃碼焦點 | 🟠 MEDIUM | **部分通過** | 商品卡已修；但**付款方式按鈕**仍然搶走焦點 → 掃碼入唔到 |
| **F-4** 退貨二次確認 | 🟠 MEDIUM | **✅ 通過** | 未確認前 POST = 0；危險按鈕用 semantic-danger token |
| **F-5** raw Tailwind 色階 | 🟠 MEDIUM | **✅ 通過** | 我自己掃 `src/**` = **0 命中**（另見 §A.8 N-3：34 處 `bg-white` 仍係硬編碼） |
| **F-6** 今日淨收入徽章 | 🟡 LOW | **✅ 通過** | `Shell.tsx:71` 徽章存在，數值真係由 `/pos/day-close` 嚟 |
| **F-7** NUMERIC(19,4) 上限 | 🟡 LOW | **✅ 通過** | 輸入同計算結果兩邊都擋 |
| **F-8** 413 專屬訊息 | 🟡 LOW | **✅ 通過** | 413 同 422 訊息分開 |
| **F-9** response schema 驗證 | 🟡 LOW | **✅ 通過** | 壞 payload 唔會白屏 |
| **F-10** 日結明細拉晒歷史 | 🟡 LOW | **部分通過** | API **根本冇**日期參數 → 前端做唔到；但**仍然拉全部歷史 + client filter**，問題未解 |
| **F-11** refresh token | 🟡 LOW | **✅ 通過** | 併入 F-2（第 3–5 項） |
| **F-12** `.env.example` | 🟡 LOW | **✅ 通過** | 根 `.env.example` **零差異**；新增 `pos-terminal/.env.example` |
| **F-13** 終端機 UUID 驗證 | 🟡 LOW | **✅ 通過** | v1–v8 + variant 8/9/a/b，nil UUID 會被拒 |
| **F-14** 錯誤訊息混淆 | 🟡 LOW | **✅ 通過** | `checkoutError`／`scanError`／`auxiliaryError` 已拆開 |

**統計：通過 10 · 部分通過 3（F-1、F-3、F-10）· 唔通過 0**

---

## A.2 我自己重跑嘅全部指令（第二輪，全部綠）

| 步驟 | 指令 | 結果 |
| --- | --- | --- |
| 安裝 | `npm ci`（`pos-terminal/`，2 次額度用完） | `added 144 packages`／`found 0 vulnerabilities`／exit 0 |
| 型別 | `npm run typecheck` | exit 0，**0 error** |
| Lint | `npm run lint`（oxlint） | exit 0，**0 warning** |
| 測試 | `npm test` | **Test Files 14 passed (14)／Tests 53 passed (53)**，Duration 1.47s |
| 測試（verbose） | `npx vitest run --reporter=verbose` | 53 個測試名逐個 ✓（附表見 §A.2.1） |
| 建置 | `npm run build` | `✓ 40 modules transformed`／JS **305.76 kB (gzip 97.27 kB)**／CSS **20.32 kB (gzip 5.11 kB)**／built in 91ms |
| web-admin | typecheck / lint / test / build | 全綠；test **12 pass / 0 fail / 0 skipped**；build 328.28 kB (gzip 90.33 kB) |
| Rust | `cargo fmt --all --check` | exit 0 |
| Rust | `cargo clippy --workspace --all-targets -- -D warnings` | exit 0，0 warning |
| Rust | `cargo test --workspace` | **181 passed / 0 failed / 0 ignored**（`crates/` 與 baseline **位元相同**，逐 binary 明細同第一輪 §1.1） |
| 禁區 | `diff -rq` vs `/tmp/lt-base-us-005b/` | `crates` SAME、`openapi` SAME、`docs` SAME、`prototype` SAME、`README.md` SAME、`ENGINEERING.md` SAME、`docker-compose.yml` SAME、`docker-compose.runtime-role.yml` SAME、**根 `.env.example` SAME**；`web-admin` 差異**只有** `dist/` 同 `node_modules/`（build 產物，唔係源碼） |
| CI | `diff .github/workflows/ci.yml` | **純新增**一個 `frontend-pos` job（typecheck/lint/test/build），**冇改動**任何原有 step |

### A.2.1 交付測試逐個名（我重跑，全部 ✓，14 files / 53 tests）

```text
src/summaryDate.test.tsx   M06-summary-date-change-reloads-orders-from-page-one-and-discloses-client-filter
src/infinite.test.tsx      M06-infinite-loads-next-page-once-and-stops-at-next_page-null
src/infinite.test.tsx      M06-infinite-error-stops-automatic-retry-loop
src/infinite.test.tsx      M06-infinite-empty-response-has-empty-state-and-zero-extra-request
src/summary.test.tsx       M06-summary-renders-every-required-total-count-and-1001-1002-1101-split
src/summary.test.tsx       M06-summary-print-button-invokes-native-print
src/printPortal.test.tsx   M06-print-receipt-portal-survives-main-print-hide-rule      ← F-1（見 §A.3）
src/receipt.test.tsx       M06-receipt-displays-api-totals-lines-journal-and-fifo-without-recalculation
src/receipt.test.tsx       M06-receipt-print-button-invokes-native-print
src/fontScale.test.tsx     M06-font-large-updates-root-scale-actual-font-size-and-localStorage
src/fontScale.test.tsx     M06-font-xlarge-preference-survives-remount
src/auth.test.tsx          M06-auth-unauthenticated-shows-login-without-blind-api-calls
src/auth.test.tsx          M06-auth-login-success-stores-own-origin-tokens-and-enters-register
src/auth.test.tsx          M06-auth-401-refreshes-once-and-replays-original-request-with-new-token
src/auth.test.tsx          M06-auth-refresh-failure-clears-tokens-and-returns-to-login
src/auth.test.tsx          M06-auth-replayed-401-clears-session-without-second-refresh
src/auth.test.tsx          M06-auth-logout-clears-both-tokens
src/auth.test.tsx          M06-auth-concurrent-401s-share-one-refresh-and-never-loop
src/interactionFixes.test.tsx M06-barcode-product-click-preserves-scanner-focus-for-next-scan
src/interactionFixes.test.tsx M06-refund-confirmation-dialog-sends-zero-post-before-confirm
src/interactionFixes.test.tsx M06-scan-error-does-not-turn-checkout-into-retry
src/hardening.test.tsx     M06-design-no-raw-tailwind-color-scale-classes
src/hardening.test.tsx     M06-shell-loads-and-displays-today-net-income
src/hardening.test.tsx     M06-money-accepts-max-and-rejects-over-numeric-19-4
src/hardening.test.tsx     M06-money-calculated-gross-also-cannot-exceed-numeric-19-4
src/hardening.test.tsx     M06-api-413-has-body-size-specific-message
src/hardening.test.tsx     M06-day-close-missing-payments-fails-before-render
src/hardening.test.tsx     M06-day-close-malformed-payment-row-is-also-rejected
src/hardening.test.tsx     M06-terminal-binding-rejects-malformed-uuid-before-save
src/money.test.ts          （5 條：0.1+0.2 陷阱／backend percent-discount-tax-shipping 對表／4dp 例子／拒絕過量級數／全部金額保持字串）
src/money.test.ts          （3 條：購物車合併數量／零數量移除／fingerprint 穩定性）
src/api.test.ts            （6 條：字串金額+idempotency header／真實 page-per_page／403／401／day-close 全欄位／壞 JSON 大聲失敗）
src/idempotency.test.ts    （3 條：5xx 後沿用 key／timeout 後沿用 key／payload 改變→新 key）
src/validation.test.ts     （5 條：1101 需客戶／1001+1002 散客／退貨累計數量／累計超退阻擋／零負數未知行）
```

### A.2.2 我自己寫嘅測試（全部喺 repo 之外，冇污染交付）

`/tmp/lt-pos-e2e/reviewer-tests/`（10 個檔；`pos-terminal/` 內 **冇** 任何我寫嘅檔案，`npm test` 見到嘅 53 條全部係作者嘅）：

| 檔 | 條數 | 用途 |
| --- | --- | --- |
| `review-blankpage.test.tsx` | 1 | **F-1 獨立測試**（喺交付碼上 **FAIL**） |
| `review-print.test.tsx` | 4 | 讀真 `@media print` 規則、逐條對齊收據 ancestor |
| `review-print-proof.test.tsx` | 3 | 收據內容完整（單號／金額／FIFO／分錄） |
| `review-auth.test.tsx` | 9 | **F-2 七項 + 兩個殘留 probe** |
| `review-interaction.test.tsx` | 6 | 焦點（2）／退貨（2）／錯誤分流／淨收入徽章 |
| `review-hardening.test.tsx` | 10 | F-5 色階掃描、console、F-7、F-8、F-9、F-10 |
| `review-money.test.ts` / `review-infinite.test.ts` / `review-register.test.tsx` / `review-returns-print.test.tsx` | 其餘 | 第一輪金錢／無限捲動／登記頁／退貨回歸 |
| `jsdom-probe.test.ts` | 3 | **證明 jsdom 唔理 `@media print`**（見 §A.3.3） |

---

## A.3 F-1（列印空白頁）—— 重點獨立驗證

### A.3.1 交付碼嘅真瀏覽器實測（我自己做，唔係作者報告）

工具：本機快取嘅 headless Chromium（`chrome-headless-shell`）+ CDP（`Page.printToPDF`、`Emulation.setEmulatedMedia({media:"print"})`）。
被測對象：`pos-terminal` **production build**（`npm run build` 之後用 preview server 載入），API 用 stub 攔截。

**量度結果（乾淨 fresh tab，無任何 runtime 污染）：**

```text
PDF: /tmp/lt-pos-e2e/cdp/clean-receipt.pdf
  Pages: 2
  page 1:  0 行文字   ← 空白頁
  page 2: 29 行文字   ← 真正收據（單號 POS-BROWSER-0001／12.3456／12.9629／FIFO layers／Journal Entry）

print media 幾何（viewport 1280×900）:
  wrapperDisplay : block                      ← .pos-shell-bg 仍然 block
  wrapperRect    : {w:1280, h:900, top:0}    ← 仍然佔住整整一個 viewport 高
  mainDisplay    : none                       ← app main 被 :has() 規則隱藏（呢個係作者修好嘅部分）
  dialogRect     : {w:1280, h:576, top:900}  ← 收據被推落 900px → 落去第 2 頁
  printAreaRect  : {w:1228, h:524, top:926}
  docScrollHeight: 1476                       ← 內容高 1.64 個 viewport → 一定要分 2 頁
```

**結論**：作者嘅 portal 確實令**收據內容**印得到（呢部分真係修好咗，第一輪嘅「收據完全唔出現」已經冇）。
但 **shell 外層 `.pos-shell-bg min-h-screen` 喺 print media 之下冇被隱藏**，佢霸住第一頁，
所以**每一次列印都會先吐一頁空白**。呢個正正就係本輪任務要我判斷嘅「仍然可能空白」。

**唔係視窗高度嘅偶然**：viewport 高 600／700／900／1024／1366 各出一份 PDF，
5 份全部係 **2 頁、page 1 零文字**，而且 5 份檔案位元組大小完全一樣（213192）→ 幾何表現一致。

### A.3.2 Root cause（我逐個隔離實驗出嚟，唔係推測）

執行期注入 runtime CSS，每個變體用**全新 tab** 重新量：

| 注入嘅變體 | 結果 | 結論 |
| --- | --- | --- |
| baseline（交付碼） | **2 頁，page 1 空白** | — |
| `#root { display:none }` | **1 頁，收據 29 行** ✓ | app shell 係成因 |
| `.pos-shell-bg { display:none }` | **1 頁，收據 29 行** ✓ | 精準指到係最外層 wrapper |
| `[role=dialog] { position:fixed; top:0; left:0; width:100% }` | **1 頁，收據 29 行** ✓ | 收據被推落都係因為佢係 static |
| `#root, .pos-shell-bg { min-height:0 }` | **仍然 2 頁、page 1 空白** ✗ | **唔係 `min-height` 聲明本身，係佢嘅「高」** |
| `body:has([role="dialog"]:not(.no-print)) #root { display:none !important }` | **1 頁 ✓**，日結單頁不受影響 ✓ | 有效修法（見 §A.3.5） |

對應到 source code：

- `pos-terminal/src/components/Shell.tsx:51-52`
  外層 `<div className="pos-shell-bg min-h-screen p-2 sm:p-4">`、內層 `<div className="… min-h-[calc(100vh-2rem)] …">`。
- `pos-terminal/src/index.css:70-78`（`@media print` block）**冇任何一條規則隱藏呢兩層 wrapper**：
  ```css
  @media print {
    @page { margin: 12mm; }
    body { background: #fff; }
    .no-print, [data-shell-header] { display: none !important; }
    body:has([role="dialog"]:not(.no-print)) [data-app-main] { display: none !important; }
    [role="dialog"] { position: static !important; overflow: visible !important; background: #fff !important; padding: 0 !important; }
    [role="dialog"] > div { box-shadow: none !important; margin: 0 !important; max-width: none !important; }
    [data-print-area] { color: #000; }
  }
  ```
- 收據 dialog 喺 print media 之下被強制 `position: static`，而佢係 `document.body` 嘅**直接子節點**（portal 出嚟），
  排在 `#root` **之後** → `#root` 佔咗 900px，收據自然落第 2 頁。

### A.3.3 作者嗰條測試點解**結構上**擋唔住空白頁（我自己驗，唔係我估）

作者新測試 `src/printPortal.test.tsx` → `M06-print-receipt-portal-survives-main-print-hide-rule`：

```tsx
expect(main.contains(dialog)).toBe(false);
expect(document.body.contains(dialog)).toBe(true);
expect(dialog.parentElement).toBe(document.body);
expect(document.querySelector('body:has([role="dialog"]) [data-app-main]')).toBe(main);
expect(getComputedStyle(dialog).display).not.toBe("none");      // ← 空斷言
expect(getComputedStyle(printArea!).display).not.toBe("none");    // ← 空斷言
```

我寫咗一條 probe 實測 jsdom 嘅行為（`jsdom-probe.test.ts`）：

```text
PROBE jsdom @media print computed display = block      ← 有 @media print{display:none!important} 都照計 block
PROBE jsdom plain rule computed display = none         ← 同一條規則唔包喺 @media print 入面就計 none
PROBE matchMedia exists = undefined                    ← jsdom 根本冇 window.matchMedia
```

即係話：

1. **jsdom 完全唔會套用 `@media print` 入面嘅規則去 `getComputedStyle`** → 嗰兩條 `display !== "none"` 喺 jsdom **永遠唔可能 fail**，係空斷言。
2. **jsdom 冇分頁概念**（冇 page box、冇 `printToPDF`）→ 就算 print 規則套用咗，都測唔到「第一頁係空白」。
3. 真正有份量嘅只有 `main.contains(dialog) === false`（DOM 結構）—— 呢條**確實**擋得住第一輪嘅
   「收據被 `main` 嘅 `display:none` 食埋」呢個 class，作者講嘅呢半句係**真嘅**。

**但**由「收據唔會被 main 食埋」推導到「空白頁機制已封住」係**唔成立嘅跳躍**：
真正令到第一頁空白嘅係 **shell wrapper 嘅高度**，而呢樣嘢**喺 jsdom 之下原理上就量唔到**。

### A.3.4 我自己寫嘅獨立測試（喺交付碼上 **FAIL**）

`/tmp/lt-pos-e2e/reviewer-tests/review-blankpage.test.tsx` → `review-blank-01`。
做法：讀**真實** `src/index.css` 嘅 `@media print` block → 抽出每一条 `display:none` selector →
對**收據節點同佢每一個 ancestor** 逐個 `el.matches(sel)`；同時掃 `document.body` 嘅直屬子節點，
搵出任何「會撐高但冇被 display:none 命中」嘅元素（就係空白頁嘅成因）。

```text
FAIL  src/.../review-blankpage.test.tsx > review-blank-01 列印輸出唔應該有空白頁（撐高元素未被 print 規則隱藏）
AssertionError: expected [ 'DIV.', '撐高元素: DIV.pos-shell-bg min-h-screen p-2 sm:p-4' ] to deeply equal []
```

→ 交付碼有 **1 個**會撐高又未被隱藏嘅元素（`.pos-shell-bg min-h-screen`），即係空白頁成因。

（另外我 4 條 `review-print.test.tsx` 用同一個「讀真 CSS」方法逐條 rule 對齊收據 ancestor，**全部 ✓** ——
即係話 print block 裡面**冇第二條規則**會食到收據；**唯一仲未修好嘅，就係嗰層撐高嘅 wrapper**。）

### A.3.5 一條我實測有效嘅修法（作者可以直接用，純 CSS，唔使改 JSX）

```css
/* 收據出現時，收埋成個 app shell（連同撐高嘅 wrapper） */
body:has([role="dialog"] [data-print-area]) > #root { display: none !important; }
```

我用 runtime 注入呢條規則，再喺**全新 tab** 重印：

| 情境 | 交付碼 | 注入呢條規則之後 |
| --- | --- | --- |
| 收據 | 2 頁，page 1 空白，page 2 = 29 行收據 | **1 頁，29 行收據 ✓** |
| 日結單 | 2 頁（page 1 = 36 行日結單／page 2 = 1 行 sentinel） | **2 頁，完全不變 ✓**（`fix3-summary.pdf` 與 `clean-summary.pdf` 逐字元一致） |

（我特意揀 `[role="dialog"] [data-print-area]` 而唔係淨 `[data-print-area]`：
因為 `SummaryReport` 都有 `data-print-area`，淨用後者會連日結單嘅 shell 一齊收埋、報告本身都會消失。）

另外建議將 `body:has([role="dialog"]:not(.no-print)) [data-app-main] { display:none }` 一併收窄，
否則開住「行動購物車」抽屜時列印會印出**完全空白**一頁（見 §A.8 N-2）。

### A.3.6 我對 F-1 嘅最終裁定

**部分通過（唔係「通過」）**。

- ✅ **通過嘅部分**：收據內容真係印得到（真瀏覽器 PDF 有單號、金額、FIFO、分錄）；第一輪「收據完全唔出現」呢個 blocker 已解除。
- ❌ **未通過嘅部分**：用戶可見嘅結果 —— **每次列印仍然先吐一頁空白**；而作者嘅測試**唔可能**偵測到呢件事。
- ⚠️ **作者報告失準**：`VERIFICATION.md` §2 標題「F-1 HIGH：列印空白頁已修」、
  內文「已用 portal DOM＋computed display 測試直接封住空白頁機制」—— 對真瀏覽器而言**唔準確**。

> 按本輪任務指示「如果結論係『仍然可能空白』，直接判 failed」→ **F-1 唔可以判通過**。

---

## A.4 F-2（登入／refresh）—— 我自己嘅七項驗證

### A.4.1 七項逐項（我自己寫嘅 `review-auth.test.tsx`，全部 ✓）

| # | 要求 | 我嘅測試 | 實測結果 |
| --- | --- | --- | --- |
| 1 | 未登入時 **fetch 次數 = 0** | `review-auth-01` | ✓ **0 次**。`AuthGate.tsx` 無 session 就只 render `<LoginPage>`，唔會盲打 API |
| 2 | 登入成功 → 入 register | `review-auth-02` | ✓ 登入回應嘅 token 寫入 localStorage，`Authorization: Bearer <新 token>` 帶去 `/pos/*` |
| 3 | 401 → **refresh 一次** → 用新 token 重播原 request | `review-auth-03` | ✓ refresh 呼叫數 = 1；原 request **重播 1 次**且帶新 token |
| 4 | refresh 失敗 → 清 token + 轉回登入頁 | `review-auth-04` | ✓ 兩個 token 都被清，走 `AUTH_EXPIRED_EVENT` 通知 |
| 5 | 重播仍然 401 → **唔可以無限 loop** | `review-auth-05` | ✓ request 次數有上限，`refreshSession` 唔會再被叫 |
| 6 | 併發 401 → **single-flight** | `review-auth-06` | ✓ 併發 3 個 401 只觸發 **1** 次 refresh |
| 7 | logout 清 token | `review-auth-07` | ✓ access + refresh 兩樣都清 |
| ＋ | console 冇漏 token／密碼 | `review-auth-09` | ✓ 0 次 token／密碼外洩 |

**Code 層面亦對得上**：`src/api.ts` 用 module-level `let refreshPromise` 做單飛，
`requestApi` 喺 401（唔係 login／refresh 自身）時 `if (allowRefresh && await refreshSession())` 先重播一次，
重播時 `allowRefresh=false`（保證「只 refresh 一次」），
`fetchWithAuth` 用 `...init.headers` 放**最後**，所以重播帶嘅 `authorization` 會蓋過原本嘅。
呢個 spread 次序係細節位，我逐行核對過 —— **寫得啱**。

### A.4.2 F-2 兩個殘留（我 probe 出嚟，唔影響通過判定）

| 殘留 | 我嘅實測 | 嚴重度 | 建議 |
| --- | --- | --- | --- |
| **遲到嘅 401 會觸發第二次 refresh** | `review-auth-08` probe 實測 `refreshCount=2 totalCalls=6` | 🟡 LOW | `refreshPromise` 只保證**同一個 tick 內**單飛；已經排隊但用緊舊 token 嘅請求，等 refresh 完先收到 401，就會**再** refresh 一次。唔會 loop（有上限），但會多打 backend 一次。建議 refresh 成功後記低「token 已換」，對「帶舊 token 嘅遲到回應」直接放棄重播 |
| **Token 生命周期** | code 讀：token 只存 localStorage，冇讀 `expires_in` 做提前續期 | 🟡 LOW | 建議讀登入／refresh 回應嘅 `expires_in`，喺到期前自動 refresh，減少撞 401 嘅機會 |

---

## A.5 F-3…F-9、F-11…F-14 逐項

| # | 裁定 | 我點樣驗 | 證據 |
| --- | --- | --- | --- |
| **F-3** | **部分通過** | 讀 code + 自寫測試 | ✅ `ProductFeedback.tsx` 用 `onPointerDown={e => e.preventDefault()}` 令商品卡唔會搶焦點（我 `review-focus-01` ✓）。❌ **`RegisterPage.tsx:192` 嘅付款方式按鈕（現金／銀行／刷卡）冇同樣處理** → 點完付款方式，焦點離開條碼輸入框，之後掃碼**完全入唔到**（我 `review-focus-02` 實測：輸入值 = 空、**連「找不到條碼」提示都冇**，即係字被按鈕食咗）。`BarcodeInput.tsx` 只喺 mount 同掃碼後 focus，冇 blur/refocus 機制 → **MEDIUM 殘留** |
| **F-4** | ✅ 通過 | 自寫測試 | `review-refund-01`／`-02`：未確認前 POST 次數 = **0**；按「取消退貨」仍然 **0**；確認之後先發 **1** 次。危險按鈕用 `bg-[var(--color-semantic-danger)]`（semantic token，唔係 raw 色階） |
| **F-5** | ✅ 通過 | 自寫掃描 | 我自己寫嘅色階掃描（regex 覆蓋 22 個色系 × 50/100…950 全部級數）掃 `src/**`（剔除測試檔）→ **0 命中**。抽查 `Shell.tsx`／`ReceiptDialog.tsx`／`RegisterPage.tsx`／`SummaryPage.tsx` 全部用 `var(--color-*)`／`var(--radius-*)`／`var(--shadow-*)`。（另見 N-3） |
| **F-6** | ✅ 通過 | 自寫測試 | `Shell.tsx:71` `<span aria-label={`今日淨收入 ${netIncome ?? "載入中"}`}>`；`loadBadge` 真係叫 `posApi.dayClose(today(), config.storeId)`，並喺 `POS_CHANGED_EVENT` 刷新（我 `review-badge-01` ✓） |
| **F-7** | ✅ 通過 | 自寫測試 | `src/money.ts`：`MAX_MONEY = "999999999999999.9999"`（= NUMERIC(19,4) 上限）；`decimal()` 拒絕 >MAX／>4dp；`fixed()`／`rounded()` 一律經 `assertResultLimit` → **輸入同計算結果**兩邊都有上限；超限喺 client 側就擋（我 2 條測試 ✓，包括「gross 計算結果」呢條） |
| **F-8** | ✅ 通過 | 自寫測試 | `api.ts` 413 → 「單據內容過大，請減少明細行數」，同 422 分開（我 `review-hardening` 測試 ✓） |
| **F-9** | ✅ 通過 | 自寫測試 | `dayCloseValidator`／`orderValidator`／`pageValidator` 逐欄位驗 shape（金額要字串、count 要整數、`payments` 要陣列）；壞 payload 喺 render 之前就 throw（我以 `SummaryReport` `payments.map` 為情境測試 ✓，唔會白屏） |
| **F-11** | ✅ 通過 | = F-2 第 3–5 項 | refresh token 已處理（旋轉、單飛、失敗即清） |
| **F-12** | ✅ 通過 | `diff -rq` | 根 `.env.example` vs baseline → **SAME（零差異）**；新增 `pos-terminal/.env.example`，內含 `VITE_API_BASE`／`VITE_WEB_ADMIN_URL`／7 個 `VITE_POS_*`／`API_PROXY_TARGET`，並註明「根 .env.example 是凍結檔，不在此修改」 |
| **F-13** | ✅ 通過 | 自寫測試 | `TerminalBindingDialog` 用 UUID v1–v8 + variant `8/9/a/b` 正則驗 4 個 UUID 欄位，**nil UUID 會被拒**（我 `review-hardening` 測試 ✓） |
| **F-14** | ✅ 通過 | 自寫測試 | `RegisterPage` 拆咗 `checkoutError`／`scanError`／`auxiliaryError`；結帳按鈕文案只跟 `checkoutError`（`scanError` 出現時按鈕唔會變成「重試結帳（沿用同一 Key）」）—— 我 `review-interaction` 測試 ✓ |

---

## A.6 F-10 判斷（作者誠實披露咗，但我唔可以當佢「通過」）

作者喺 `SummaryPage.tsx:55` 直接寫咗：「總數由 `/pos/day-close` 即時聚合；**API 暫無日結明細日期參數**，明細逐頁讀取 `/pos/orders` 並只顯示所選日期（換日期會由 page 1 重載）。」

### A.6.1 (①) 呢個係唔係 API 限制（我讀 `openapi/openapi.json` 逐個 param 核對）

```text
GET /api/v1/pos/orders
    query: store_id, status, page, per_page          ← 冇 date、冇 occurred_from/to、冇 range
GET /api/v1/pos/day-close
    query: date, store_id                            ← 有 date，但只返「日結彙總」（aggregates），冇明細
```

→ **確認係 API 契約限制**：現有 `openapi.json` 之下，「日結明細 + 日期篩選」**前端根本做唔到**，
除非拉晒全部單再自己 filter。**呢一點作者講得啱，我同意。**

### A.6.2 (②) 前端而家係咪「仍然拉全部歷史 + client filter」？—— **係**

`SummaryPage.tsx:40-48`：

```tsx
const fetchOrders = useCallback((page: number) => {
  ...
  return posApi.orders(config.storeId, "", page, 20);   // ← 冇日期參數，status 永遠空
}, [config.storeId, date]);
const details = useInfinitePage(fetchOrders);
const visible = details.items.filter((order) => order.occurred_at.startsWith(date) && ...);
```

`useInfinitePage` 見到 `fetchOrders` identity 變（`date` 一改就變）→ effect 重設並由 **page 1** 重新載入
（`useInfinitePage.ts:44-56`）。**F-10 描述嘅問題（拉全部歷史 + client 過濾）依然存在。**

### A.6.3 我嘅裁定：**部分通過**

- ✅ **做得好嘅地方**：作者**冇假裝已修**（UI 同 `VERIFICATION.md` 都據實披露）；
  「當日結帳總結」呢張卡本身係**正確 server-side 日期範圍**嘅（`/pos/day-close?date=`），只有「明細表」係 client filter。
- ❌ **問題本身未解**：明細仍然係「逐頁讀晒歷史 + 前端 filter」。
- ⚠️ **影響**：
  1. **成本**：改日期 = 由 page 1 重新拉；要搵某一日嘅單，要靠無限捲動逐頁載入直到嗰日為止 → 成本隨經營時間**線性膨脹**。
  2. **準確性風險**：`useInfinitePage` 一旦某頁失敗（5xx）就會 `nextRef.current = null` **斷鏈**（避免請求迴圈，設計上啱），
     但斷鏈之後**該日之後嘅單就永遠唔會出現**，要人手 `reload` 先再試 —— 即係用戶以為「嗰日冇單」，其實可能只係載入斷咗。
  3. `visible` 係對**已載入** items 過濾，所以明細表嘅完整度取決於用戶捲咗幾多。

**建議（需後端配合，前端單獨做唔到）**：
喺 `GET /pos/orders` 加 `occurred_from` / `occurred_to`（或 `date`），或者新增 `GET /pos/day-close/orders?date=&store_id=`；
前端則可以退化成「先用 `/pos/day-close` 嘅 `sale_count` 判斷嗰日有幾多單，再只載入需要嘅頁」。
呢一項**唔應算喺前端 story 嘅 blocker**，但要寫入後端 backlog。

---

## A.7 假綠掃描（第二輪）

| 掃描項 | 方法 | 結果 |
| --- | --- | --- |
| `.skip` / `.only` / `.todo` | grep 全 `src/**` | **0** |
| `expect(true)` / 無斷言測試 | grep + 逐個檔案檢視 | **0** |
| snapshot-only 測試 | grep `toMatchSnapshot` / `toMatchInlineSnapshot` | **0**（全部係具體斷言） |
| `console.` 喺非測試碼 | grep `src/**` 剔測試 | **0** |
| 邏輯只存在喺測試檔 | 逐檔比對 `src/**/*.test.*` 同 production code | **冇發現**（validator／money／auth 邏輯全部喺 `src/` 對應模組） |
| 測試只 assert 自己嘅常數 | 檢視 53 條測試 | 冇發現 self-fulfilling 斷言；F-5 那條係掃真 `src/**` 檔案內容 |
| CI 有冇跑測試 | `.github/workflows/ci.yml` | ✅ `frontend-pos` job 跑 typecheck／lint／test／build（但**冇** PDF 列印 smoke test → 即係作者自己嘅 CI 都捉唔到 F-1） |

---

## A.8 第二輪新發現

| # | 嚴重度 | 描述 | 位置 / 證據 |
| --- | --- | --- | --- |
| **N-1** | 🟡 LOW | **付款方式按鈕搶走焦點 → 掃碼打唔入**。作者用 `onPointerDown + preventDefault()` 修好咗商品卡，但 `RegisterPage` 嘅「現金／銀行／刷卡」三個按鈕**冇**同樣處理；而 `BarcodeInput` 冇 blur/refocus 機制。實測：點完「銀行／刷卡」再掃碼，輸入框係空嘅、**連「找不到條碼」提示都冇**（字俾按鈕食咗）。呢個係 F-3 嘅殘留，desktop 版 POS 收銀流程會經常中招 | `RegisterPage.tsx:192-193`；我 `review-focus-02` |
| **N-2** | 🟡 LOW | **開住「行動購物車」抽屜時列印 = 完全空白一頁**。抽屜嘅 `role="dialog"` 元素**冇** `no-print`（`no-print` 喺佢個 ancestor），所以 `body:has([role="dialog"]:not(.no-print)) [data-app-main]` 會命中 → app main 被隱藏；而抽屜自己被 `no-print` 隱藏 → 兩樣都冇 → 印出空白 | `RegisterPage.tsx:249-250`；我真瀏覽器量到 `drawer.pdf` = 1 頁、**零可抽取文字** |
| **N-3** | 🟡 LOW | **34 處硬編碼 `bg-white` / `text-white`**，未走 token。`index.css` **有** `--color-bg-surface: #FFFFFF`，但 `Shell.tsx:53`、`ReceiptDialog.tsx:10` 等仍然用 `bg-white`。嚴格講 DESIGN §2「唯一視覺真相源」仲未 100%（第一輪 F-5 講嘅「raw 色階」已清零，但白色呢類中性色仲係散落） | 我自寫掃描：raw 色階 = 0，但 `bg-white|text-white|border-white|border-black` = **34** |
| **N-4** | 🟡 LOW | **終端機綁定對話框嘅文案同新架構矛盾**：`TerminalBindingDialog.tsx:36` 仍然寫「UUID 可由 Web Admin 主檔取得；這裡只保存非敏感設定，**Access Token 沿用 Web Admin**。」，但第二輪已經改成 POS 原生登入（`AuthGate.tsx:30` 明確寫「POS 使用自己 origin 的工作階段，**不依賴 Web Admin 的 localStorage**」）。殘留文案會令操作員以為要去 Web Admin 攞 token，結果登入唔到 | 兩個檔案行號如上 |
| **N-5** | 🟡 LOW | **日結單列印多吐一頁近乎空白頁**：page 2 只有一句「此日期暫無交易明細冇更多」（sentinel 冇 `no-print`）。收據列印乾淨，但日結單列印有 1 頁殘渣 | 我真瀏覽器量到 `clean-summary.pdf` = 2 頁（page 1 = 36 行日結單／page 2 = 1 行 sentinel） |
| **N-6** | 🟡 LOW | **刷新 token 遲到回應引發第二次 refresh**（F-2 殘留，詳見 §A.4.2） | 我 `review-auth-08` probe：`refreshCount=2 totalCalls=6` |

---

## A.9 第二輪未驗證清單（我冇做到，唔當作已通過）

| 項目 | 點解未做 | 建議下一步 |
| --- | --- | --- |
| **live API 端到端**（真 Axum API + 真 Postgres 落單 → 真收據） | 任務限制唔准起 stack／唔准 `docker compose` | 我用 stub 覆蓋晒 API 契約；建議 CI 加一條「真 token → 真 checkout → 真收據」smoke |
| **真實熱感應收據打印機**（58mm/80mm） | 環境冇實機 | 收據 PDF 已經證明內容齊全，但**熱敏紙闊度、CJK 字型、分頁**要實機確認 |
| **真瀏覽器 print preview（Ctrl+P 對話框）** | 我用 CDP `Page.printToPDF`（同一套 print layout），但冇開真人 print preview UI | 建議作者喺 CI 加一條 `Page.printToPDF` + 斷言「PDF 唔多過 1 頁且含單號」嘅 smoke test（見 §A.11） |
| **其他瀏覽器引擎**（WebKit / Firefox） | 本機只有 Chromium；Safari 嘅 `:has()` 同 print 佈局同 Chrome 有差異 | Safari 係 macOS 預設瀏覽器，POS 櫃機可能就係用 Safari —— **建議實機驗一次** |
| **Docker image 真 build** | 任務明確唔准真 build | 讀 code 已確認 build context／lockfile／`.npmrc` 齊；CI 加 `docker build -t pos:ci pos-terminal` 一句 |
| **`pos-terminal` nginx 對 `api:8080` upstream 嘅實機 proxy** | 唔准起 compose | 同上 |
| **npm ci 喺 CI 機器（Linux / node 22.18）實跑** | 本機係 macOS + node 22.23 | `frontend-pos` job 第一次跑要留意；lockfile 綁 npm 版本風險低 |
| **ACCESSIBILITY 全量審核**（鍵盤巡覽／screen reader／對比度） | 非本次必查項 | 正式上線前跑 axe |

---

## A.10 對作者報告（`pos-terminal/VERIFICATION.md`）嘅逐句對帳

| 作者聲稱 | 我核對後 | 判定 |
| --- | --- | --- |
| §2 標題「F-1 HIGH：列印空白頁已修」 | 真瀏覽器 PDF = 2 頁、**page 1 空白** | ❌ **唔準確** |
| §2「已用 portal DOM＋computed display 測試直接封住空白頁機制」 | `computed display` 喺 jsdom 係空斷言（我 probe 過）；blank page 本身**測唔到** | ❌ **過度聲稱** |
| §2「能直接擋住『main display:none 連收據一起消失』嘅空白頁 class」 | 呢半句**真係啱**（portal 確實擋到） | ✅ **準確**（但推導唔成立） |
| §2 收據 portal + 收窄 print selector 嘅**機制描述** | 同 `BodyPortal.tsx` / `index.css` 實際內容對得上 | ✅ 準確 |
| §7「未跑真瀏覽器 PDF／print preview」 | 誠實披露 —— 亦正正係 F-1 漏網嘅原因 | ✅ **誠實**（一輪驗收好實） |
| §7 披露 F-10 後端限制仍存在 | 同 `openapi.json` 一致 | ✅ 準確 |
| §7「F-10 的限制……**UI 與 README 已明示**，沒有靜默假稱伺服器端日期篩選」 | **UI 確實有明示**（`SummaryPage.tsx:55`，我用 grep 確認）；但**根 `README.md` 通篇冇提過 day-close／日結日期限制**（我 grep `day-close|日結|POS` → 只有 compose／JWT／setup 等無關內容）。而且 `README.md` 係**凍結禁區**，作者根本唔應該喺呢一輪改佢 | ⚠️ **半準確**（UI 部分啱，README 部分唔啱）—— 呢句應該改為「UI 已明示，README 為禁區未改」 |
| §7「未跑 live API／Docker image build」 | 我同樣冇跑 | ✅ 一致 |
| §附錄 A「25 個非 0 cargo binary、總數 181」 | 我自己跑 = **181 passed / 0 failed**，逐 binary 明細同第一輪一致 | ✅ 準確 |
| 自報 53 tests / 14 files | 我自己跑 = **14 files / 53 tests**，逐個名對得上 | ✅ 準確 |

**整體**：作者**冇報大數、冇假報數字、冇隱瞞未驗證項**（呢點要肯定），
但對 F-1 **「已修」呢個結論本身**過度樂觀 —— 佢嘅證據鏈（jsdom computed display）**證明唔到佢要證明嘅事**。

---

## A.11 第二輪返工建議（收窄後）

1. **F-1（唯一 blocker，CSS 一行 + 一條 smoke test 可收）**
   - 加：`body:has([role="dialog"] [data-print-area]) > #root { display: none !important; }`
     （我實測：收據 1 頁 ✓、日結單不變 ✓）
   - 同時收窄 `body:has([role="dialog"]:not(.no-print)) [data-app-main]` 呢條，令「行動購物車」抽屜唔會印出全白頁（N-2）。
   - **加一條真瀏覽器 CI smoke test**：`Page.printToPDF` → 斷言 **頁數 == 1** 且 PDF 文字含單號。
     呢條測試係唯一可以真正封住「空白頁」嘅測試；jsdom 永遠做唔到（§A.3.3）。
     （repo 目前冇 Playwright；可用快取 Chromium + CDP，或引入 `puppeteer-core`。）
2. **F-3 殘留（N-1，MEDIUM）**：付款方式按鈕加返 `onPointerDown={e => e.preventDefault()}`，
   或者喺 `BarcodeInput` 加「失焦後喺條碼輸入框以外再 focus 返去」嘅規則。
3. **F-10（部分通過，需後端配合）**：將「`GET /pos/orders` 加日期參數」寫入後端 backlog；
   前端暫時至少要喺明細表上方明示「只顯示已載入頁面」嘅限制，避免用戶誤以為嗰日冇單。
4. **文案與小修**：N-4（終端機綁定嘅舊 token 文案）、N-3（`bg-white` → `var(--color-bg-surface)`）、
   N-5（日結單 sentinel 加 `no-print`）。
5. **收尾前重跑**：`pos-terminal` typecheck／lint／test／build、`web-admin` 四項、
   `cargo fmt/clippy/test --workspace`（必須維持 **181**）、禁區 diff（必須仍然只多 `frontend-pos` job、**根 `.env.example` 零差異**）。

---

*（第二輪收口完。本報告由獨立 reviewer 撰寫；所有數字均為 reviewer 自行重跑所得，未採信 `pos-terminal/VERIFICATION.md` 嘅任何結論。）*

---

*（本報告由獨立 reviewer 撰寫；所有數字均為 reviewer 自行重跑所得，未採信 `pos-terminal/VERIFICATION.md` 嘅任何結論。）*

---

# 附錄 B. 第三輪（Round 3 · 2026-12-28）

**被審對象**：`pos-terminal/` 第三輪返工（作者針對我第二輪 F-1 / F-3 / F-10 + N-1…N-6 返工，自報 56 tests / 14 files，新增真 Chromium print smoke）
**禁區 baseline**：`/tmp/lt-base-us-005b/`（同第一、二輪）
**方法**：以下每一個結論都係**我自己重跑／我自己寫腳本／我自己用真瀏覽器量出嚟**。
我**未採信** `pos-terminal/VERIFICATION.md` 任何一句結論；§B.9 逐句對帳。
我**冇改過任何** code／config／docs／README／ENGINEERING／compose／`.env*`，冇 `git add`／`commit`／`push`／`stash`，冇刪任何交付檔案；**唯一寫入係本報告**。

---

## B.1 第三輪結論

> ## **`passed`**（第二輪唯一 blocker F-1 已真正修好並被我獨立驗證；另新發現 1 條 MEDIUM + 1 條 LOW 建議下一輪處理）
>
> **F-1（列印空白頁）真係修好咗，唔係「聲稱修好」**：
> 我**自己寫嘅獨立 print 腳本**（自己起 static server、自己 stub API、用 **poppler** `pdfinfo`/`pdftotext` 計頁數同抽文字，
> 完全唔用作者個 `pdf-parse`）跑出 **10 份 PDF，全部剛好 1 頁**，每份第一頁都有單號／金額；
> 我另外做咗**反證實驗**（counterfactual）：同一份 production build，淨係將新嘅 `@media print` 規則中和返、還原舊規則，
> 就即刻變返 **2 頁、page 1 = 0 字元（空白）** —— 證明**新 CSS 規則就係operative fix**，唔係其他因素。
>
> **F-3／N-1（付款按鈕搶焦點）真係修好咗**：我自己用 CDP 真實滑鼠事件點「現金／銀行／刷卡／應收」三個按鈕，
> 每次點完 `document.activeElement` **仍然係條碼輸入框**，**打出嚟嘅 13 個字全部入到 input**（`input.value === "4890000000017"`），
> Enter 之後購物車真係多咗一件 —— 即係「字俾按鈕食咗」呢個問題**冇再出現**。
>
> **N-2…N-6 全部通過**（我自己逐個量，見 §B.6／§B.7）。**N-6 嘅 `refreshCount` 我自己 probe 係 1**（第二輪係 2）。
>
> **新發現 N-7（MEDIUM）**：**完成一單之後，下一位客嘅條碼掃描會被完全吞掉**（收據「關閉」或手機抽屜「收起」之後，
> 條碼輸入框冇攞返焦點，`input.value` 仍然係空，連「找不到條碼」提示都冇）—— 同一個病根（焦點），
> 但係作者今輪**未覆蓋嘅另一條路徑**。呢條唔影響本輪裁定（唔係今輪要求項、亦唔係今輪引入嘅回歸），但**建議下一輪第一優先修**。

### B.1.1 F-1 / F-3 / F-10 / N-1…N-6 逐項裁定

| # | 第二輪裁定 | 第三輪裁定 | 一句話理由（全部係我自己量出嚟） |
| --- | --- | --- | --- |
| **F-1** 列印空白頁 | 部分通過 | **✅ 通過** | 我獨立腳本 10 份 PDF **全部 1 頁** + 反證實驗證明新規則就係 fix；作者真 Chromium smoke 測試亦係真嘅 |
| **F-3** 掃碼焦點 | 部分通過 | **✅ 通過** | 我真瀏覽器實測：三個付款按鈕點完焦點仍在條碼框、**字冇被食**、下一掃成功 |
| **F-10** 日結明細 | 部分通過 | **部分通過（披露已達標，後端未解）** | UI 明示 + `pos-terminal/README.md` 明示 + 提出後端建議；作者**冇聲稱已修**，後端限制仍在 → 後端 backlog |
| **N-1** 付款按鈕搶焦點 | 唔通過 | **✅ 通過** | 同 F-3（`RegisterPage.tsx:192` `onPointerDown preventDefault`） |
| **N-2** 抽屜開住全白 | 唔通過 | **✅ 通過** | 我自己 `drawer-390x844` / `drawer-800x900` PDF = **1 頁 + 含單號** |
| **N-3** 硬編碼白色 | 唔通過 | **✅ 通過** | 我自己掃 `src/**`（剔測試檔）：`bg-white`/`text-white`/`border-white`/`border-black` = **0 命中** |
| **N-4** 綁定文案矛盾 | 唔通過 | **✅ 通過** | 舊句「Access Token 沿用 Web Admin」已移除；新文案同 `AuthGate` 一致 |
| **N-5** 日結多吐一頁 | 唔通過 | **✅ 通過** | 我自己 summary PDF = **1 頁**；sentinel 同明細區都有 `no-print` |
| **N-6** 遲到 401 二次 refresh | 唔通過 | **✅ 通過** | 我自己 browser probe：**refreshCount = 1**、token 保住、冇跳登入頁（第二輪係 2） |

**統計：通過 8 · 部分通過 1（F-10）· 唔通過 0**

---

## B.2 我自己重跑嘅全部指令（第三輪，全部綠）

| 步驟 | 指令 | 結果 |
| --- | --- | --- |
| 安裝 | `npm ci`（pos-terminal） | exit 0，**added 171 packages**，found **0 vulnerabilities** |
| 型別 | `npm run typecheck` | exit 0（0 error） |
| Lint | `npm run lint` | exit 0（0 warning） |
| 測試 | `npm test` | **Test Files 14 passed (14) · Tests 56 passed (56)**（作者自報數字**準確**，56 條名我逐個對過） |
| Build | `npm run build` | exit 0；40 modules；JS **306.87 kB**（gzip 97.44 kB）；CSS **20.53 kB**（gzip 5.12 kB） |
| 真 print | `npm run test:print` | exit 0（輸出見 §B.3.1） |
| web-admin | typecheck / lint / test / build | exit 0 / exit 0 / **12 pass · 0 fail · 0 skipped** / build 328.28 kB（gzip 90.33 kB） |
| Rust | `cargo fmt --all --check` | exit 0 |
| Rust | `cargo clippy --workspace --all-targets -- -D warnings` | exit 0，**0 warning**（先 `touch` 晒 107 個 `crates/**` `*.rs`/`*.sql`/`*.toml` 迫真 rebuild，避免 cache 假綠） |
| Rust | `cargo test --workspace` | **181 passed · 0 failed · 0 ignored**（25 個非 0 binary，逐個同第二輪相同；`crates/**` 同 baseline **位元相同**） |

> `cargo test --workspace` 我跑咗 **2 次**（本輪上限 2 次）：第一次我用 `tail -60` 睇輸出，**頭 7 行被截走**，
> 令總數睇落係 173；第二次用 `tail -120` 攞齊全套，確認 **api=5、error_envelope=3** 兩條被我第一次截走，
> 加埋就係 **181**，同作者自報**同 baseline 完全一致**。任務文字提到嘅「186」喺呢個 base 確實唔存在，
> 作者肯如實披露「只有 181、要 coordinator 對齊 main baseline」—— 呢個係**誠實披露**，唔係造假。

---

## B.3 F-1（列印空白頁）—— 我自己嘅獨立證據

### B.3.1 我自己重跑作者嘅真 Chromium smoke（`npm run test:print`）

```text
FOCUS_SMOKE payment-method scanner=focused nextScan=added
PRINT_SMOKE receipt pages=1 bytes=138122 contains=POS-BROWSER-0001:true file=/tmp/pos-print-smoke/receipt.pdf
PRINT_SMOKE summary pages=1 bytes=309866 contains=700.0000:true file=/tmp/pos-print-smoke/summary.pdf
PRINT_SMOKE drawer-open pages=1 bytes=183864 contains=POS-BROWSER-0001:true file=/tmp/pos-print-smoke/drawer-open.pdf
PRINT_SMOKE_PASS receipt=1 page, summary=1 page, drawer-open=1 page; all required text present on page 1
```

**同作者自報嘅數字逐個字對得上**（我唔採信，係自己重跑得到同樣輸出）。

### B.3.2 我自己寫嘅**獨立** print 檢查（唔用作者腳本、唔用作者嘅 `pdf-parse`）

我嘅腳本：`/tmp/lt-pos-e2e/r3/independent-print.mjs`（喺 repo **之外**，零污染交付）
- 自己起 `node:http` static server 伺服 `pos-terminal/dist`（**production build**，唔係 dev server）
- 自己用 `page.setRequestInterception` stub API
- 頁數同文字用 **poppler `pdfinfo` / `pdftotext`** 抽取 —— 同作者用嘅 `pdf-parse` 係**另一套實作**
- 單號用我自己嘅 `REVIEWER-ORDER-7788`（唔會同作者嘅 `POS-BROWSER-0001` 撞）
- Chrome 用系統 `/Applications/Google Chrome.app/...`（`puppeteer-core` + `executablePath`），**冇** `--no-sandbox`

**我量到嘅 10 份 PDF（poppler 逐份覆核）**：

| PDF | 視窗 | 頁數 | page 1 字元 | 必要內容 |
| --- | --- | --- | --- | --- |
| `receipt-h600.pdf` | 1280×600 | **1** | 557 | ✓ `REVIEWER-ORDER-7788` |
| `receipt-h700.pdf` | 1280×700 | **1** | 557 | ✓ |
| `receipt-h900.pdf` | 1280×900 | **1** | 557 | ✓ |
| `receipt-h1024.pdf` | 1280×1024 | **1** | 557 | ✓ |
| `receipt-h1366.pdf` | 1280×1366 | **1** | 557 | ✓ |
| `summary-h600.pdf` | 1280×600 | **1** | 447 | ✓ `700.0000` |
| `summary-h900.pdf` | 1280×900 | **1** | 447 | ✓ |
| `summary-h1366.pdf` | 1280×1366 | **1** | 447 | ✓ |
| `drawer-390x844.pdf` | 390×844（抽屜開住） | **1** | 194 | ✓ 單號 |
| `drawer-800x900.pdf` | 800×900（抽屜開住） | **1** | 194 | ✓ 單號 |

→ **冇任何一份係 2 頁，冇任何一份 page 1 空白**（`pdftotext -f 1 -l 1` 逐頁抽，字元數全部 > 0）。
→ 我第二輪嗰套 5 個 viewport（600/700/900/1024/1366）**全部 1 頁**，由 **2 頁 → 1 頁**。

### B.3.3 反證實驗（counterfactual）：證明新 CSS 規則就係 operative fix

我嘅腳本：`/tmp/lt-pos-e2e/r3/counterfactual.mjs` —— 用**同一份 production build**、同一個收據畫面，印兩次：

| 條件 | 頁數 | page 1 字元 | page 2 字元 |
| --- | --- | --- | --- |
| **A. 原樣（作者交付）** | **1** | **557** | — |
| **B. 中和新規則 + 還原舊規則**（`#root{display:block!important}` + `body:has([role=dialog]:not(.no-print)) [data-app-main]{display:none!important}`） | **2** | **0（空白）** | 557 |

→ 空白頁**唔係**其他邊界（字體／紙張／stub 資料／時序）造成，**就係**新嗰條
`body:has([role="dialog"] [data-print-area]) > #root { display: none !important; }` 解決咗。
（PDF page size 兩份都係 `612 x 792 pts (letter)`，即係排版條件完全一樣。）

---

## B.4 F-1 測試真實性審查（作者條 `print-smoke.mjs` + `printPortal.test.tsx`）

我逐行讀完 `pos-terminal/scripts/print-smoke.mjs`（200 行）同 `pos-terminal/src/printPortal.test.tsx`，逐條對照本輪要求：

| 要求 | 判定 | 證據 |
| --- | --- | --- |
| ① 真係用 `puppeteer-core` 驅動 **真 Chrome + production build**（唔係 jsdom／mock） | **✅ 是** | `puppeteer.launch({ executablePath: chromePath(), headless: true })`；`chromePath()` 由 `CHROME_PATH`／`PUPPETEER_EXECUTABLE_PATH`／macOS Chrome／Linux `google-chrome`／Chromium 逐個 `existsSync` 搵；伺服器係 `node:http` static server 讀 `dist/index.html`（**production build**，唔係 dev server） |
| ② 斷言係**頁數 + 內容**，唔係「`window.print()` 叫咗」 | **✅ 是** | `parsed.numpages !== 1` → fail；`result.text.includes(expectedText)` → fail（expectedText = 單號／`700.0000`）。兩者都唔係 spy |
| ③ 舊嗰兩條 **vacuous `getComputedStyle(...).display !== "none"` 斷言已移除** | **✅ 已移除** | `printPortal.test.tsx` 現時只剩 portal 結構斷言（`main.contains(dialog) === false`、`dialog.parentElement === document.body`、`body:has([role="dialog"]) [data-app-main]` 命中）＋ 文字內容斷言（`POS-TEST-0001`、`46.6849`）。**冇任何一條 computed-display 斷言** |
| ④ CI 缺 Chrome 會 **hard fail**（唔會靜靜 skip） | **✅ 是** | `chromePath()` 冇搵到就 `throw new Error("PRINT_SMOKE_FATAL: ... This is a hard failure, never a silent skip.")`，而且喺 `try` 之外／冇 catch → 非零 exit。CI step `CHROME_PATH="$(command -v google-chrome)" npm run test:print`，**冇** `continue-on-error`、**冇** `|| true`、**冇** `if:`（我 grep 過 `ci.yml`：三個 `if:` 分別喺 `rust` job 上傳 artifact、`web-admin` job、`cdk-synth` job，**`frontend-pos` job 冇任何 `if:`**） |

**另外三樣我自己查嘅「新問題」**：

- **有冇偷改 production build 輸出？** → **冇**。全檔只有一個 `writeFileSync`（`:137`，寫 `/tmp/pos-print-smoke/<name>.pdf`）同一個 `mkdirSync`（`:13`，`/tmp/pos-print-smoke`）。`dist/` 係**淨讀**。我 `find pos-terminal -name "*.pdf"`（排除 node_modules）→ **0 個**，repo 內**冇任何 PDF 產物**。
- **`puppeteer-core` 會唔會令 `npm ci` 在 CI 慢到爆？** → **唔會**。`puppeteer-core@26.3.0` 嘅 `package.json` **冇 `install`／`postinstall` script**（只有 build/pack 相關），**唔會**落載瀏覽器（落載係 `puppeteer` 嘅事）；`pdf-parse@1.1.1` 都冇 install script。lockfile 入面只有 `@puppeteer/browsers` 呢個**函式庫**依賴，冇任何 browser download entry。
- **`test:print` 喺 CI 係咪被當成 optional？** → **唔係**。係 `frontend-pos` job 最後一個 step，冇任何 continue-on-error / 條件跳過。（小 nit：`test:print` 會再跑一次 `npm run build`，CI 因此 build 兩次，浪費但無害。）

**一個 jsdom 層面嘅誠實披露，作者做咗**：作者喺 `printPortal.test.tsx` 明寫「jsdom 不套用 `@media print`；真正的頁數與第一頁文字由 `scripts/print-smoke.mjs` 驗證」——
即係佢**自己承認** jsdom 唔證明到分頁，冇再聲稱 jsdom 測試封得住空白頁。呢個正正係我第二輪要求嘅做法。

---

## B.5 F-3 ／ N-1：我自己嘅真瀏覽器驗證（獨立，唔採信作者 FOCUS_SMOKE）

我嘅腳本：`/tmp/lt-pos-e2e/r3/independent-focus.mjs` —— 自己 static server、自己 stub API、
用 **CDP `Input.dispatchMouseEvent` 真實滑鼠事件**（唔係 `element.click()` 假事件）點付款按鈕，然後直接讀 DOM 狀態。

**桌面 1280×900，三個付款按鈕逐個測（每個用全新 page）**：

| 情境 | 點完之後 `document.activeElement` | 按鈕 `aria-pressed` | 打字之後 `input.value` | Enter 之後 |
| --- | --- | --- | --- | --- |
| 現金 (1001) | **INPUT `aria-label="條碼掃描"`** ✓ | `1001:true` ✓ | **"4890000000017"（13 個字全部入到 input）** ✓ | 「已選 1.0000」✓、notice「已加入「Reviewer商品」」✓、**冇**「找不到條碼」✓ |
| 銀行／刷卡 (1002) | **條碼輸入框** ✓ | `1002:true` ✓ | **"4890000000017"** ✓ | 同上 ✓ |
| 應收 (1101) | **條碼輸入框** ✓ | `1101:true` ✓ | **"4890000000017"** ✓ | 同上 ✓ |

**重點（正正係本輪要求嘅嗰句）**：**「字俾按鈕食咗」冇再出現** —— `input.value` 逐個情境都等於完整 13 個字；
而且 `aria-pressed` 有正確翻轉，代表 `onPointerDown` 嘅 `preventDefault()` **冇**阻擋 click 效果。
第二輪我實測過嘅壞情況（輸入值 = 空、連「找不到條碼」都冇）**唔存在**。

**原始碼對得上**：`RegisterPage.tsx:192` 三個付款按鈕都加咗 `onPointerDown={(event) => event.preventDefault()}`，
同商品卡 `ProductFeedback.tsx:9` 同一手法。

**我額外 probe 咗另外兩條路徑（結果係 F-3 已修、N-7 未修，見 §B.10）**：
- 點**商品卡** → 焦點**仍然**喺條碼輸入框 ✓
- 結帳 → 收據 → **真滑鼠點「關閉」** → 焦點 **BODY** ✗（見 N-7）

---

## B.6 N-2 … N-5 逐項（我自己量）

| # | 判定 | 我自己嘅證據 |
| --- | --- | --- |
| **N-2** 抽屜開住時列印唔會全白 | **✅ 通過** | 我自己 `drawer-390x844.pdf` / `drawer-800x900.pdf` = **各 1 頁**、page 1 有 194 字元、**含單號**。原因（讀碼確認）：新 selector 要求 `[role="dialog"] [data-print-area]`，抽屜冇 `data-print-area` → 唔會誤隱 app main；抽屜本身 `no-print`；而收據單號提示 `<p role="status">`（`RegisterPage.tsx:211`）**冇** `no-print`，所以印得到單號 |
| **N-3** 硬編碼白色 | **✅ 通過** | 我自己 grep `src/**`（剔 `.test.`）：`bg-white`/`text-white`/`border-white`/`border-black` = **0**（唯一命中係 `hardening.test.tsx:34` 嘅**測試名稱字串**本身）。另外 raw Tailwind 色階（22 色系 × `bg|text|border|from|to|ring`）= **0 命中**；`src/**` 唯一嘅 raw hex 共 18 個，**全部係 `index.css` 嘅 token 定義**（`--color-*`），係正確做法，唔係硬編碼 |
| **N-4** 綁定文案 | **✅ 通過** | `TerminalBindingDialog.tsx` 舊句「Access Token 沿用 Web Admin」**已移除**，改成「UUID 可由 Web Admin 主檔取得；這裡只保存非敏感綁定設定。**店員工作階段由 POS 原生登入獨立管理，不依賴 Web Admin localStorage。**」——同 `AuthGate.tsx:30`「POS 使用自己 origin 的工作階段，不依賴 Web Admin 的 localStorage。」一致，唔會再引導操作員去 Web Admin 攞 token |
| **N-5** 日結單多吐一頁 | **✅ 通過** | 我自己 `summary-h600/900/1366.pdf` = **各 1 頁**（447 字元，含 `700.0000`）。讀碼確認 `InfiniteSentinel.tsx:22` 有 `no-print min-h-[44px]`；日結明細互動區 `<section className="no-print ...">` 有 `no-print`；`SummaryReport.tsx:17` 嘅 `data-print-area` **冇** `no-print`，所以彙總單印得到 |

---

## B.7 N-6（遲到 401 觸發第二次 refresh）—— 我自己嘅 browser probe

我嘅腳本：`/tmp/lt-pos-e2e/r3/independent-n6.mjs`（真瀏覽器 + 真 `fetch` interception，唔係 mock `fetch()`）

**情境設計**：我用 request interception **扣住**兩個帶舊 token `T1` 嘅 `/pos/*` 請求；
① 先放行其中一個回 **401** → app 應該 refresh 一次（`T1` → `T2`）；
② **之後**先放行第二個（仍然帶 `T1` 嘅）回 **401** → 呢個就係「遲到嘅舊 token 401」。

**我量到嘅結果**：

```json
{
  "heldCount": 2,
  "refreshCount": 1,                 ← 第二輪係 2；今輪係 1 ✅
  "afterFirst": { "refreshCount": 1, "token": "T2" },
  "final": {
    "token": "T2",                   ← 新 token 保住，冇被清走 ✅
    "refreshToken": "R2",
    "authExpiredEvents": 0,          ← 冇觸發 auth-expired，冇跳返登入頁 ✅
    "hasLoginForm": false
  }
}
```

**原始碼對得上**：`api.ts:200-213` —— `fetchWithAuth` 記低實際送出嘅 `requestToken`；
401 之後只有 `requestToken === loadToken()`（即係 token 未被其他請求輪換）先 refresh，
遲到嘅舊 token 401 **唔會** refresh、**亦唔會**清 token。

**附帶觀察（見 N-8）**：被放棄嗰個舊請求嘅 401 錯誤會原樣顯示喺畫面上
（「今日淨收入徽章載入失敗：**登入已過期，請重新登入**：token expired」），
但係 session 其實仲喺度（token 仍然係 `T2`、冇 auth-expired 事件）。呢個係修法嘅取捨，唔係正確性 bug。

---

## B.8 F-10（日結明細）—— 判定：**部分通過**（披露已達標；後端限制仍在）

**本輪要求**：① UI 有「只涵蓋已載入頁面」嘅明示；② `pos-terminal/README.md` 有後端建議；③ **唔可以聲稱已修**；④ 要係「明示限制」而唔係「靜默撈全部」。

| 要求 | 判定 | 證據 |
| --- | --- | --- |
| ① UI 明示限制 | **✅ 是** | `SummaryPage.tsx:55`：「…API 暫無日結明細日期參數，明細逐頁讀取 `/pos/orders` 並只顯示所選日期（換日期會由 page 1 重載）。**目前只顯示已載入頁面範圍，未載入的歷史頁不會出現，請捲動載入更多，唔好當呢個係完整當日記錄。**」 |
| ② README 有後端建議 | **✅ 是** | `pos-terminal/README.md:96`：「**後端沒有日結明細日期參數／獨立明細 endpoint**…這是已披露的降級行為，不是伺服器端日期篩選。**建議後端在 `GET /pos/orders` 加 `occurred_from`／`occurred_to`，或新增 `GET /pos/day-close/orders?date=&store_id=`**」 |
| ③ 冇聲稱已修 | **✅ 是** | `VERIFICATION.md` §3 表格寫「**後端限制仍在，沒有聲稱已做 server-side 日期篩選**」；§6 再寫一次「F-10 仍受後端契約限制…需後端加日期範圍或 day-close orders endpoint 才可真正解決」 |
| ④ 係「明示限制」而唔係「靜默撈全部」 | **✅ 是** | UI 同 README 兩邊都明文講；`summaryDate.test.tsx` 亦斷言兩段文案存在，同時斷言換日期會由 `page=1` 重載 |

**仍然未解嘅部分（所以我維持「部分通過」）**：`SummaryPage.fetchOrders` 依然係 `posApi.orders(config.storeId, "", page, 20)`（**冇日期參數**）+ client-side `occurred_at.startsWith(date)` 過濾。
即係「拉已載入頁面範圍 + client filter」嘅結構**冇變**；變嘅係**而家會老實講**。
呢一條**唔係前端 story 嘅 blocker**，但要入後端 backlog（作者已經喺 README 寫低建議，寫法同我第二輪建議一致）。

---

## B.9 假綠掃描 ＋ `VERIFICATION.md` 逐句對帳

### B.9.1 假綠掃描（我自己掃）

| 項目 | 命中 |
| --- | --- |
| `.skip(` / `.only(` / `.todo(` | **0** |
| `expect(true)` / `expect(false)` | **0** |
| `toMatchSnapshot` / snapshot-only 測試 | **0** |
| `src/**` 內 `console.` （非測試碼） | **0** |
| raw Tailwind 色階 / `bg-white` / `text-white` | **0** |
| 「邏輯只存在於測試檔」模式 | **0**（F-1 嘅關鍵規則喺 `index.css`，唔喺測試檔） |
| **作者新增嘅 3 條關鍵測試係咪空斷言？** | **❌ 唔係** —— 我逐行讀過：<br>· `interactionFixes.test.tsx:30` 渲染真 `RegisterPage`，click 付款按鈕後 `expect(input).toHaveFocus()`、type 條碼後 `expect(await screen.findByText("已選 1.0000")).toBeInTheDocument()`、再斷言真係發過 `q=<barcode>` 嘅請求<br>· `auth.test.tsx:101` 用 `vi.stubGlobal("fetch")` 控住 refresh 次數，斷言 refresh == 1、總 calls == 4、新 token 保住<br>· `summaryDate.test.tsx:11` 斷言兩段披露文案 + 換日期由 `page=1` 重載 |

### B.9.2 `VERIFICATION.md` 逐句對帳（我用自己嘅量度逐句核）

| `VERIFICATION.md` 嘅句子 | 我嘅實測 | 判定 |
| --- | --- | --- |
| 「`npm test` → Test Files 14 passed (14)，Tests 56 passed (56)」 | 我重跑 = 14 / **56** | ✅ **準確** |
| 「`npm ci` … added 171 packages … found 0 vulnerabilities」 | 我重跑 = 171 packages / 0 vulnerabilities | ✅ **準確** |
| 「typecheck exit 0／lint exit 0／build 40 modules、JS 306.87 kB、gzip 97.44 kB、CSS 20.53 kB、gzip 5.12 kB」 | 我重跑逐個對得上 | ✅ **準確** |
| 「print smoke：receipt pages=1 bytes=138122／summary pages=1 bytes=309866／drawer-open pages=1 bytes=183864」 | 我重跑逐個對得上 | ✅ **準確** |
| 「假綠掃描、raw 色階、`bg-white`／`text-white`（production src）全部 0 命中」 | 我自己掃 = 0 | ✅ **準確** |
| 「`cargo test --workspace` 實跑：**181 passed／0 failed／0 ignored**」 | 我重跑 = **181 / 0 / 0**，25 個非 0 binary 逐個相同 | ✅ **準確** |
| 「任務文字預期 186，但此 worktree 實際只有 181…需要 coordinator 對齊 main 的 186 baseline」 | 我確認此 base 確實只有 181（`api=5`／`error_envelope=3` 兩條好易被 `tail` 截走） | ✅ **準確**（誠實披露數字差異，好過寫成 186） |
| 「CI 假設是 GitHub `ubuntu-latest` 預載 Chrome…若 runner 改為無 Chrome 的 self-hosted image，step 會明確紅，不會假綠」 | 我讀 `ci.yml`：print step 冇 `continue-on-error`／`if:`；script 缺 Chrome 即 `PRINT_SMOKE_FATAL` → 非零 exit | ✅ **準確** |
| 「§2.3 上一輪 `getComputedStyle(...).display !== "none"` 係空斷言，已移除」 | 我讀 `printPortal.test.tsx`：確實冇任何 computed-display 斷言 | ✅ **準確** |
| 「§2.1 先紅：receipt pages=2 bytes=208259／summary pages=2／drawer-open pages=1 bytes=64447 contains=false」 | **我無法重現**（修好咗嘅 code 唔喺我 worktree）；但我用 counterfactual（§B.3.3）由同一份 build 還原舊規則，重現咗 **2 頁 + page 1 空白**，方向一致 | ⚠️ **無法直接核實（合理）**——但佢嘅「修好 F-1」結論本身我已獨立驗證為真 |
| §4「DoD-3 ⑤ 列印 ✓ 真 PDF：收據 1 頁含單號／FIFO／金額；日結 1 頁；抽屜情境 1 頁」 | 我 10 份 PDF 全部 1 頁，收據含單號／FIFO layer／金額 | ✅ **準確** |
| §4「DoD-3 ① 掃碼 ✓ …商品卡及付款按鈕 click 後下一碼仍成功（unit＋真 Chrome）」 | 我自己真瀏覽器：三個付款按鈕 + 商品卡全部 ✓ | ✅ **準確** |
| §5「`web-admin` …12 passed／0 failed／0 skipped」 | 我重跑 = 12 / 0 / 0 | ✅ **準確** |
| §6「未跑 live API／真實熱感應打印機／Safari／Firefox／Docker image build」 | 一致（見 §B.12） | ✅ **準確** |

**總結**：`VERIFICATION.md` 呢一輪**冇一句過度聲稱**，亦**冇一句被我推翻**；同我上一輪指出的問題（「用 jsdom computed display 當分頁證據」）相比，
作者今輪**主動把證據鏈換成真瀏覽器 PDF**，並且**自己寫低咗 jsdom 唔 apply `@media print` 呢個限制**。呢個係態度上嘅實質進步。

---

## B.10 第三輪新發現

### N-7 🟠 **MEDIUM** — 完成一單之後，**下一位客嘅條碼掃描被完全吞掉**（焦點遺失，另一條路徑）

**我嘅證據**（我嘅腳本：`/tmp/lt-pos-e2e/r3/independent-focus-receipt.mjs` ＋ `independent-focus-mobile.mjs`；
真 Chrome、**真滑鼠點擊**、production build、自己 stub API）：

**桌面 1280×900**（`收款結帳` → 收據 → **真滑鼠點「關閉」** → 再掃碼）：

| 步驟 | `document.activeElement` | 打字後 `input.value` | Enter 之後 |
| --- | --- | --- | --- |
| 初始 | INPUT `條碼掃描` ✓ | — | — |
| 加咗貨 | INPUT `條碼掃描` ✓ | — | — |
| 結帳（收據彈出） | **BODY** ✗ | — | — |
| **真滑鼠點「關閉」** | **BODY** ✗ | — | — |
| 打下一個條碼 | BODY | **""（13 個字全部唔見）** ✗ | — |
| 按 Enter | BODY | — | **「已選 1.0000」冇出現、亦冇「找不到條碼」** ✗ |

**手機 390×844**：同一條路徑結果**完全一樣**（關閉收據後 `activeElement = BODY`，打碼 → `input.value = ""`，Enter → 冇加到貨）。

**另一條路徑（手機抽屜）**（`independent-focus-mobile.mjs`）：

| 步驟 | `activeElement` | 打字後 `input.value` |
| --- | --- | --- |
| 開抽屜 | BUTTON `開啟結帳購物車` | — |
| 點抽屜內「應收」 | BUTTON `開啟結帳購物車`（**冇**返條碼框） | — |
| 點「收起購物車」 | **BODY** ✗ | — |
| 之後打碼 | BODY | **""** ✗ |

**點解會咁**：`BarcodeInput` 只喺 **mount** 同**掃碼之後** `inputRef.current?.focus()`（`BarcodeInput.tsx:7,18`）；
`ReceiptDialog` 嘅「關閉」按鈕同抽屜嘅關閉按鈕**冇** `onPointerDown preventDefault`，所以點完之後焦點留咗喺一個**隨即被卸載**嘅節點上 → 瀏覽器把焦點丟返 `body`。
`RegisterPage` 結帳成功後亦會 `setCart([])` → aside 嘅 `key={desktop-${bumpTick}}` 改變 → 整個購物車面板 remount → 焦點元素消失。

**影響**：呢個係 POS 嘅**核心循環**（掃碼 → 結帳 → 下一位客）—— 每一單之後，下一位客嘅第一個條碼**會靜靜咗消失**，
畫面上**完全冇錯誤提示**（我實測「找不到條碼」都冇出現），店員只會覺得「掃描器壞咗」。
手機流程更嚴重：因為 `aside` 喺 `lg` 以下係 `hidden`，**手機要選付款方式就必須開抽屜**，
所以「開抽屜 → 揀應收 → 收起 → 掃碼」呢條必經路徑**一定**中招。

**同 F-3 嘅關係**：同一個病根（焦點），但作者今輪只補咗**付款按鈕**同**商品卡**兩條路徑，
收據關閉／抽屜關閉呢兩條**未覆蓋**。作者自己嘅 `FOCUS_SMOKE` 亦只測付款按鈕，所以測唔到。

**建議修法（揀一個就夠）**：
- (a) 最平：`ReceiptDialog` 嘅「關閉」按鈕 + 抽屜嘅「收起購物車」按鈕加 `onPointerDown={(e) => e.preventDefault()}`（同作者今輪嘅手法一致），令焦點留喺條碼框；
- (b) `BarcodeInput` 加一個「焦點喺自己以外嘅元素被卸載時，focus 返去」嘅規則（例如監聽 `focusout`／dialog 關閉事件後 `requestAnimationFrame(() => inputRef.current?.focus())`）；
- (c) 收據關閉後由父層 `useEffect` 顯式 `focus()` 條碼框。

**判定**：**唔影響本輪裁定**（唔係本輪要求項、亦唔係今輪引入嘅回歸——第二輪我未測過呢條路徑），
但以 POS 日常運作影響計，我建議列為**下一輪第一優先**，嚴重度同 F-3 同級（MEDIUM）。

### N-8 🟡 **LOW** — 被放棄嘅「遲到 401」會顯示成「登入已過期，請重新登入」

**證據**：我 §B.7 嘅 probe 裡，被放行嘅舊 token 401 令畫面出現
「今日淨收入徽章載入失敗：**登入已過期，請重新登入**：token expired」，
但同一刻 `localStorage` 嘅 token 仍然係 `T2`、`auth-expired` 事件 = 0、冇跳登入頁。

**點解要提出**：N-6 嘅修法係「token 已被輪換 → 舊 401 直接放棄」；放棄嘅副作用係**錯誤訊息被原樣透傳去 UI**，
而 `ApiError` 對 401 一律加上「登入已過期，請重新登入」前綴，令用戶（店員）以為 session 真係過期咗（可能會要求重新登入）。
**更靚嘅修法**：token 已被輪換時，唔好「放棄」，而係**用新 token 重試一次**（`requestToken !== loadToken()` → 用 `loadToken()` replay 一次），
咁就既唔會二次 refresh、亦唔會彈「登入已過期」。
純屬體驗問題，唔影響正確性，故列 LOW。

### 細節 nit（唔單獨編號）

- `test:print` 會重跑 `npm run build`，CI 因此 build 兩次（浪費但無害）。
- `print-smoke.mjs` 嘅 PDF 輸出寫死喺 `/tmp/pos-print-smoke`；同一 runner 併發跑會撞名（GitHub runner 每次獨立，暫時無害）。
- 收據嘅 `@page` 只有 `margin: 12mm`，**冇設紙張尺寸** → 實際印出係 `612 x 792 pts (letter)`（我 poppler 量到）。
  即係收據排版**從來未按 58mm／80mm 熱感應紙卷驗過**（見 §B.12 未驗證清單）。

---

## B.11 禁區 diff ＋ CI 審查（vs `/tmp/lt-base-us-005b/`）

| 禁區 | 結果 |
| --- | --- |
| `crates/**` | **SAME**（位元相同；我另外 `touch` 晒 107 個 `*.rs`/`*.sql`/`*.toml` 迫真 rebuild，clippy 依然 0 warning） |
| `openapi/**` | **SAME** |
| `docs/**` | **SAME** |
| `prototype/**` | **SAME** |
| `README.md`（根） | **SAME** |
| `ENGINEERING.md` | **SAME** |
| `docker-compose.yml` / `docker-compose.runtime-role.yml` | **SAME** |
| **根 `.env.example` / `.env` / `.env.local`** | **SAME**（`.env`／`.env.local` 兩邊都唔存在） |
| `web-admin/**` | 差異**只有** `dist/`（build 產物），source **零差異** |
| `.github/workflows/ci.yml` | **純新增**：新增 `frontend-pos` job（typecheck／lint／test／build／**print smoke**）；其餘 job／step **零改動** |
| `reports/**` | 除我自己嘅 `reports/M00-US-005b-review.md` 外**全部 SAME**（逐個檔案 `diff -rq`） |
| `.agents/**` / `scripts/**` | **SAME** |
| `pos-terminal/**` | 本輪**唯一**改動範圍（作者交付物） |

**CI 審查結論**：`frontend-pos` job 冇 `if:`、print step 冇 `continue-on-error`／`|| true`；
`cache-dependency-path: pos-terminal/package-lock.json` 指向嘅 lockfile 存在（129 KB）→ `npm ci` 可重現；
`puppeteer-core` 唔會落載瀏覽器 → 唔會令 CI `npm ci` 拖時。

---

## B.12 第三輪未驗證清單（我冇做到，**唔當作已通過**）

- **live API 端到端**（真 Axum + 真 Postgres 落單 → 真收據）—— 任務唔准起 stack／唔准 `docker compose`；我全部用 stub API。
- **真實熱感應收據打印機（58mm／80mm）** —— 環境冇實機。而且我量到 `@page` **冇設紙張尺寸**，實際 page size 係 **letter (612×792 pts)**，
  即係**收據排版從來未按熱感應紙卷驗過**（字體、斷行、紙闊、cut-off 都未知）。呢一條**未解決**，唔好當已驗。
- **Safari / WebKit / Firefox** —— 本機只有 Chromium；Safari 係 macOS 預設，POS 櫃機可能就係用佢，建議實機驗。
- **真瀏覽器 print preview 對話框**（我用 CDP `Page.printToPDF`，同一套 print layout，但冇開真人 preview UI）。
- **GitHub Actions 實跑** —— 未實際觸發；CI Chrome 可達性依據 `ubuntu-latest` 預載假設（缺失時 step 會明確紅）。
- **Docker image 真 build / nginx → `api:8080` upstream 實機 proxy** —— 任務明確唔准真 build、唔准起 compose。
- **`npm ci` 喺 CI 機器（Linux / node 22.18）實跑** —— 我只喺本機 macOS 跑過。
- **真實條碼掃描器（keyboard wedge）硬件** —— 我用 CDP 鍵盤事件模擬「逐字輸入 + Enter」，真實掃描器可能有唔同嘅鍵入時序（極快、可能含 prefix/suffix）。
- **無障礙全量審核**（鍵盤巡覽／screen reader／對比度）—— 我只驗咗 `aria-*`／`role`／`min-h-[44px]`／焦點行為。
- **多人同時操作／多視窗** —— 未驗。

---

## B.13 建議返工次序（第三輪後，範圍已收窄到 1 條）

1. **N-7（唯一建議返工項，MEDIUM）**：收據「關閉」按鈕 + 抽屜「收起購物車」按鈕加 `onPointerDown preventDefault()`，
   或者喺 `BarcodeInput` 加「焦點元素被卸載後 focus 返去」嘅規則；**加一條真瀏覽器測試**：
   結帳 → 收據 → 點「關閉」→ 掃碼 → 斷言商品入到購物車。
2. **N-8（LOW，可選）**：token 已被輪換時改為「用新 token 重試一次」而唔係「放棄」，避免 UI 彈「登入已過期」。
3. **F-10（後端 backlog，非前端 blocker）**：`GET /pos/orders` 加 `occurred_from`／`occurred_to`，
   或新增 `GET /pos/day-close/orders?date=&store_id=`；前端維持現有明示披露。
4. **實機驗證（非程式改動）**：真熱感應打印機（58/80mm，同時要為 `@page` 設紙寬）、Safari 實機、live API + Docker image。
5. **收尾前重跑**：`pos-terminal` typecheck／lint／test（必須維持 ≥56）／build／`test:print`、
   `web-admin` 四項、`cargo fmt/clippy/test --workspace`（必須維持 **181**）、禁區 diff（根 `.env.example` 仍須零差異、CI 只可多 `frontend-pos`）。

---

*（第三輪完。本報告由獨立 reviewer 撰寫；所有數字均為 reviewer 自行重跑所得，未採信 `pos-terminal/VERIFICATION.md` 嘅任何結論。
我冇改過任何 code／config／docs／README／ENGINEERING／compose／`.env*`，冇 `git add`／`commit`／`push`／`stash`，冇刪任何交付檔案。）*

---

# 附錄 C. 第四輪（Round 4 · 2026-12-28 · 最終收口）

> 審查對象：`task_ba3c50c8b4fc` / dispatch `ctx_330850514d7f`。
> 本輪作者改動範圍：**只改 `pos-terminal/src`（N-7 焦點守衛重寫、N-8 401 重試）＋ 新增 `focusGuard.test.tsx` ＋ 補 `VERIFICATION.md` ＋ CI 加一個 `frontend-pos` job**。
> 我嘅驗證方法：**全部自己重跑**，唔採信 `pos-terminal/VERIFICATION.md` 任何結論；所有瀏覽器量度用本機真 Chrome（`/Applications/Google Chrome.app`）+ `puppeteer-core@26.3.0`，
> 探針腳本全部放喺 repo 以外（`/tmp/lt-r4/*.mjs`），輸出喺 `/tmp/lt-r4/out/`。

---

## C.1 第四輪結論（先講重點）

| 項目 | 裁定 | 一句話理由 |
|---|---|---|
| **N-7 統一掃碼焦點守衛** | 🟠 **唔通過（要返工）** | 機制方向**正確**（真 `focusin`＋`rAF`、冇 `setInterval`、Tab／文字輸入／modal 內部都**唔搶**），但守衛**只喺按壓短過一個動畫 frame（<16 ms）嗰個窗口先會恢復焦點**；真實滑鼠按壓（≥16 ms）、鍵盤啟動（Enter）**兩種都失敗** → 驗收情境 ②（收據關閉）同 ③（抽屜收起）**喺真實輸入下壞**。 |
| **N-8 遲到 401 用新 token 重試一次** | 🟢 **通過** | 自己探針實測：`refreshCount=1`、重試帶 `Bearer T2`（已輪換嘅新 token）、成功後 token 保留（`T2`/`R2`）、**畫面冇「登入已過期」**；重試再 401 → 清 session、只發 1 次 `auth-expired`、登入表單出、**呼叫數有界（11）冇死循環**。 |
| 迴歸 | 🟢 全部乾淨 | pos-terminal **61/61**（15 個檔）、typecheck／lint／build／`test:print` 全綠；web-admin **12/12**；Rust **181 passed / 0 failed / 0 ignored**、fmt／clippy 零警告；禁區全部 SAME；CI 只加不改。 |
| 新發現 | 🟠 1 個 blocker + 2 個 medium | 見 C.8。 |

**結論：本輪唔寫「建議 coordinator 收貨（PASS）」。** N-7 未達成本輪驗收條件（任務原話：「任何一項壞 → 判 failed」），
但**修法範圍好窄**（只關 `BarcodeInput.tsx` 一個檔嘅守衛邏輯），唔需要推倒重做。N-8 可以收貨。

---

## C.2 N-7 逐項裁定

### C.2.1 機制審查（任務要求 ①：唔係「盲目搶焦點」）

我直接讀 `pos-terminal/src/components/BarcodeInput.tsx`（63 行）同 `pos-terminal/src/api.ts`：

| 作者聲稱 | 我嘅核對 | 判定 |
|---|---|---|
| 用 **單一** `focusin` 監聽器（document level，capture） | `document.addEventListener("focusin", focusin, true)` — 得一個，掛喺 `document` | ✅ |
| 用 **`requestAnimationFrame`** 做焦點守衛延遲 | `frame = window.requestAnimationFrame(() => {…})`，並喺 cleanup `cancelAnimationFrame` | ✅ |
| **冇 `setInterval`** | `grep -rn "setInterval" pos-terminal/src` → **0 命中**；`setTimeout` 亦只出現喺無關處 | ✅ |
| 已移除每個按鈕嘅 `onPointerDown preventDefault` | `RegisterPage.tsx` 付款按鈕同 `ProductFeedback.tsx` 嘅 per-button handler 已經冇 | ✅ |
| Tab／Shift+Tab 唔搶 | `keydown`/`keyup` 監聽 `Tab` 設／清 `keyboardNavigation` 旗標 → `focusin` 直接 return | ✅（實測見 C.2.4） |
| `input`／`textarea`／`select`／`contenteditable` 唔搶 | `isTextEntry()` = `matches("input, textarea, select, [contenteditable]:not([contenteditable='false'])")` | ✅（實測見 C.2.4） |
| modal 內部唔搶 | rAF callback 入面 `document.querySelector('[role="dialog"][aria-modal="true"]')?.contains(active)` → return | ⚠️ 部分（見 C.2.5：只覆蓋「焦點喺 modal 內」，**唔覆蓋「modal 開著但焦點喺背景」**） |
| 節點被卸載後焦點返去掃碼 | ❌ **只喺 rAF callback 執行時 modal 已經被卸載嗰個窗口先成立**（見 C.2.3） | ❌ |

**機制判定：方向正確、唔係盲目搶焦點；但「節點卸載後恢復」呢一條係一個時序競態（race），唔係規則。**

### C.2.2 四個情境（＋第五）真瀏覽器實測

我唔用作者嘅 `print-smoke.mjs`，自己寫獨立探針（stub API + 真 Chrome + 真鍵盤事件），
判斷「掃碼有冇入到」用**第二件商品 B + 應用程式自己嘅「已加入「B貨」」提示**（唔用會被前一次加入污染嘅「已選 1.0000」）。

| 情境 | 作者聲稱 | 我實測（`/tmp/lt-r4/out/focus-r4.json`） | 判定 |
|---|---|---|---|
| ① 揀付款方式 → 掃碼入到 | `payment-method scanner=focused nextScan=added` | 按鈕點完 `activeElement=INPUT[條碼掃描]`；鍵盤打 13 碼 → `已加入「B貨」`=true | ✅ |
| ② **收據關閉** → 掃碼入到 | `receipt-close scanner=focused nextScan=added` | **只有按壓 <16 ms 先通**；真人按壓（16/32/64/128 ms）→ `activeElement=BODY`、打 0 個字、**掃碼入唔到**（連「找不到條碼」都冇 → **靜靜地吞掉掃碼**） | ❌ |
| ③ **抽屜收起** → 掃碼入到 | `drawer-close scanner=focused nextScan=added` | 同上：0 ms ✅ / 16 ms ❌ / 64 ms ❌ | ❌ |
| ④ Tab 導航正常 | `keyboard-tab allowed=搜尋` | Tab → 手動商品搜尋 → 搜尋 → 清除篩選；Shift+Tab → 搜尋；等 400 ms **冇被搶返** | ✅ |
| ⑤ 對話框輸入正常 | `dialog-input focused=門店顯示名稱 edited=true` | 終端機綁定對話框：焦點喺「門店顯示名稱」input，改成 `R4門店（已編輯）` 成功 | ✅ |
| ⑥（我加）收據內「列印收據」按鈕 | — | 焦點留喺「列印收據」、`inModal=true` → modal 內部唔搶 ✅ | ✅ |
| ⑦（我加）**鍵盤啟動**收據「關閉」 | — | 焦點落「關閉」→ 按 **Enter** → 收據閂咗，但 `activeElement=BODY`、打 0 字、**掃碼入唔到** | ❌ |
| ⑧（我加）**touch 點按**（60 ms）收據「關閉」 | — | ✅ 通（原因：Chrome 嘅 touch 衍生 mouse 事件**唔會移動焦點**，所以根本冇觸發 `focusin`） | ✅（但係「啱啱好」通，唔係守衛通） |

> **對比作者嘅 smoke 點解會過**：作者 `print-smoke.mjs` 用 `page.click('[data-physical-click="target"]')`，
> Puppeteer 嘅 `mouse.down()` → `mouse.up()` **相隔 ~0.5 ms**，遠短過一個動畫 frame → 落喺「通過窗口」入面。
> 我用同一個流程重跑 5 次（`/tmp/lt-r4/probe-repeat.mjs`）→ **5/5 都通**，確認作者個 smoke 唔係隨機跌中，
> 而係**系統性咁只測到「按得夠快」呢一個窗口**。

### C.2.3 決定性證據：rAF 競態（我唔係靠估）

**(a) 事件順序實測**（`/tmp/lt-r4/probe-divergence.mjs`，喺頁面入面掛 `focusin/focusout/mousedown/mouseup/click` +
攔截 `requestAnimationFrame` 做時間戳）：

*按壓夠快（0.5 ms，落在通過窗口）：*
```
1780.7 mousedown        active=INPUT[條碼掃描]  target=BUTTON("關閉")
1780.8 focusout(INPUT)  →  focusin(BUTTON 關閉) active=BUTTON
1781.2 mouseup/click    active=BUTTON
1781.5 focusout(BUTTON) → active=BODY            ← modal 已經 unmount
1789.4 rAF-callback     active=BODY  → 守衛判定：modal 冇咗 → focus 返掃碼
1789.5 focusin(INPUT[條碼掃描])                    ✅ 焦點返去
```

*按壓慢（120 ms）：*
```
1783.1 mousedown        active=INPUT[條碼掃描]  target=BUTTON("關閉")
1783.3 focusin(BUTTON 關閉) active=BUTTON
1789.5 rAF-callback     active=BUTTON  ← **modal 仲開住、按鈕仲有焦點 → 守衛 bail（唔搶）**
1905.2 mouseup/click → focusout(BUTTON) → active=BODY
（之後再冇 focusin 事件 → 守衛再冇機會）   ❌ 焦點永遠唔返
```

**(b) 按壓長短掃描**（`/tmp/lt-r4/probe-sweep.mjs`，每次開新瀏覽器、CDP 原始 `mouse.down/up`）：

| 個案 | 按壓長度 | 關閉後焦點 | 打入字數 | 下一掃是否入到 |
|---|---|---|---|---|
| 收據關閉 | 0 ms | 條碼掃描 | 13 | ✅ |
| 收據關閉 | 4 ms | 條碼掃描 | 13 | ✅ |
| 收據關閉 | 8 ms | 條碼掃描 | 13 | ✅ |
| 收據關閉 | **16 ms** | **BODY** | **0** | ❌ |
| 收據關閉 | 32 ms | BODY | 0 | ❌ |
| 收據關閉 | 64 ms | BODY | 0 | ❌ |
| 收據關閉 | 128 ms | BODY | 0 | ❌ |
| 抽屜收起 | 0 ms | 條碼掃描 | 13 | ✅ |
| 抽屜收起 | 16 ms | BODY | 0 | ❌ |
| 抽屜收起 | 64 ms | BODY | 0 | ❌ |

**(c) 唔係「隨機」係「時間門檻」**（`/tmp/lt-r4/probe-phase.mjs`）：我將 `mousedown` 對齊到 rAF tick 之後 2 ms 或 12 ms，
固定按壓 8 ms → **兩種對齊都通**；固定按壓 16 ms → **兩種對齊都唔通**。
即係門檻就係「**一個動畫 frame ≈ 16 ms**」，唔係 luck。

**(d) Chrome 行為佐證**：當被聚焦嘅按鈕被移除，Chrome **只發 `focusout`，唔會喺 `body` 上發 `focusin`**
→ 守衛冇第二次機會 → 焦點永久留喺 `body`。我喺 `focusGuard.test.tsx` 對應嘅 jsdom 測試（作者寫嘅
`M06-focus-dialog-close-restores-barcode-after-focused-element-unmounts`）之所以綠，
係因為 **jsdom 唔模擬真實 frame 時序、亦唔模擬「按鈕被移除時 body 唔發 focusin」** → 測試環境比真實環境樂觀。

**⇒ 真人手指／滑鼠按壓（60–150 ms）**、**鍵盤 Enter 啟動** → **兩種都喺門檻之外 → 掃碼被靜靜吞掉**。
（POS 平板用 touch 嗰陣因為 touch 唔會移焦而「啱啱好」通 —— 但同一個 app 亦支援桌面 1280px 版面，
亦支援鍵盤啟動按鈕，呢兩條路徑都壞。）

### C.2.4 「唔搶焦點」四個豁免，我逐個實測（唔靠審計表）

| 豁免 | 我嘅實測（真瀏覽器，`document.activeElement`） | 判定 |
|---|---|---|
| 文字輸入唔搶 | 手動商品搜尋 input → 焦點留喺「手動商品搜尋」；折扣值 input → 留喺「折扣值」 | ✅ |
| 下拉唔搶 | 客戶 select → 留喺「結帳客戶」；折扣類型 select → 留喺「折扣類型」 | ✅ |
| Tab／Shift+Tab 唔搶 | Tab 三步（搜尋 input → 搜尋 → 清除篩選）、Shift+Tab 回「搜尋」；等 400 ms 冇被搶返 | ✅ |
| modal 內部唔搶 | 收據內「列印收據」→ 焦點留喺該按鈕、`inModal=true` | ✅ |
| 焦點掉咗落 body 要唔要搶返？ | modal 關閉後 body → **冇搶返**（呢個正正係 N-7 壞嘅原因） | ❌ |

**(我加測) `[role=combobox]`**（任務要求「自己試 2–3 個情境」）：app 今日冇 combobox，我注入一個
`div[role=combobox][tabindex=0]` 再 `focus()` → **守衛把焦點搶返掃碼框**（`stolen=true`）。
今日冇壞，但一旦將來加咗自訂下拉／日期選擇器／command palette，就會壞 → 列入技術債（低）。

### C.2.5 審計表抽驗（作者 §7.1 34 行表，我唔淨係信表）

我隨機抽 **9 個元素 + 2 個 dialog 行為**，全部用真 `document.activeElement` 量，結果寫入 `out/focus-r4.json`（S8）：

| 元素（作者表行號） | 表上聲稱 | 我實測 | 一致？ |
|---|---|---|---|
| 手動商品搜尋 input (219) | 焦點留低 | 手動商品搜尋 | ✅ |
| 搜尋 button (221) | 返掃碼框 | 條碼掃描 | ✅ |
| 商品卡 (229) | 返掃碼框 | 條碼掃描 | ✅ |
| 客戶 select (156) | 焦點留低 | 結帳客戶 | ✅ |
| 增加數量 (175) | 返掃碼框 | 條碼掃描 | ✅ |
| 移除 (176) | 返掃碼框 | 條碼掃描 | ✅ |
| 字級「大字」(FontScaleControl 14–18) | 返掃碼框 | 條碼掃描 | ✅ |
| 折扣值 input (187) | 焦點留低 | 折扣值 | ✅ |
| 折扣類型 select (186) | 焦點留低 | 折扣類型 | ✅ |
| 收據內「列印收據」(ReceiptDialog 52) | modal 內留低 | 列印收據（`inModal=true`） | ✅ |
| 綁定對話框欄位 (TerminalBindingDialog 45–46) | 可編輯 | `R4門店（已編輯）` | ✅ |

我也逐行核過作者表引用嘅原始碼行號（`ReturnsPage.tsx` 75–77/80/95/101/108/113/129–130、`SummaryReport.tsx:20`、
`SummaryPage.tsx:55–59`、`Shell` 55/61/62/68–74、`RegisterPage` 156/173–176/179/186–189/192/204/219/221–222/229/247/253）
→ **行號引用準確**。**但表有一行係錯嘅**：見 C.2.6。

### C.2.6 新發現 A（MEDIUM）：modal 開著時守衛唔會攔住「背景掃碼」

作者審計表第 120 行寫「背景掃碼唔應搶焦點」，實測**唔成立**：

```
S5-binding-dialog-focus-escape
  activeAfterOpen   = 條碼掃描          ← 開咗「終端機綁定」對話框，焦點仍然喺**背景**掃碼框
  activeInModal     = false
  modalOpen         = true
  inputValueAfterTyping = "4890000000017"   ← 喺 modal 開著時打字，**打落咗背景掃碼框**
  addedAfterEnter   = true                   ← 然後 Enter → **商品入咗購物車（喺 modal 背後）**
```

即係：開咗對話框之後，掃碼槍照樣可以「喺背後」落單 —— 收銀員以為對話框擋住咗，實際冇。
根因：守衛只喺 `modal.contains(active)` 時先 bail，**冇「任何 modal 開著就唔好把焦點拉入背景」呢條規則**；
而開對話框嗰刻焦點**根本冇離開過**背景掃碼框（冇 `focusin`，守衛亦唔會介入）。

### C.2.7 N-7 建議修法（第一個 = 最推薦）

**方案 A（最推薦）—— 改成「焦點掉咗／節點被卸載」事件驅動，唔再靠單次 rAF 判定。**
喺 `BarcodeInput` 加一個 `focusout` 監聽（或 `MutationObserver`）：當原本有焦點嘅節點被卸載
（`relatedTarget === null` 或 `!active.isConnected`），並且 `document.activeElement === document.body`
（並且 `document.hasFocus()` 為真，避免視窗失焦時偷焦點）→ `requestAnimationFrame` 之後 `input.focus()`。
- 效果：**同按壓長短、鍵盤／滑鼠／touch 全部無關** → 一過修好 ②③ 同「鍵盤啟動」兩條路徑。
- 順帶要配合 C.2.6：只要 `[role="dialog"][aria-modal="true"]` 仍然存在，就唔好搶焦點（避免對話框被搶）。
- 風險：`focusout` 喺對話框內部跳轉時都會觸發 → 要用「modal 仲喺度」做閘；建議同時加一條真瀏覽器測試覆蓋呢個組合。

**方案 B —— 保留現有 rAF 守衛，但用 `MutationObserver` 監察 `[role=dialog]` 被移除 → 移除嗰刻再 `input.focus()`。**
好處係唔使理 `focusout`；壞處係要處理「關閉嘅唔係 modal」嘅情況（而家 `focusin` 路徑已經覆蓋）。

**方案 C —— 回復上一輪做法（收據／抽屜按鈕 `onPointerDown preventDefault()`）＋ 方案 A 做後備。**
好處係快；壞處係 `preventDefault` 會令 modal 內其他需要鍵盤 focus 嘅控件（列印收據輸入、表格 cell）行為異常，
而且**解決唔到鍵盤啟動**同 C.2.6。

**無論揀邊個，都要補一條真瀏覽器測試**（唔好再淨係用 jsdom）：
「結帳 → 收據 → 用 **60 ms 真人速度** 點『關閉』 → 掃碼 → 斷言商品入到購物車」，
再加「用 Enter 啟動『關閉』」同一條斷言。

---

## C.3 N-8 逐項裁定（我嘅獨立 browser probe）

探針：`/tmp/lt-r4/probe-n8.mjs`（真 Chrome + 攔截所有 `/api/v1/**` 請求，逐筆記錄 Authorization 標頭），
輸出：`/tmp/lt-r4/out/n8-A-*.json`、`n8-B-*.json`。

### 情境 A：舊 token 嘅請求「遲到」返 401（token 已經輪換咗）

| 量度 | 我實測 | 期望 | 判定 |
|---|---|---|---|
| `refreshCount` | **1** | 1（唔准 refresh 兩次） | ✅ |
| 重試 Authorization | `Bearer T2`（**已輪換嘅新 token**） | 新 token | ✅ |
| 呼叫序列 | `/pos/products Bearer T1` → `/pos/day-close Bearer T1` → `/pos/products Bearer T2` → `/pos/day-close Bearer T2` | 舊 token 出 401 → 新 token 重試 | ✅ |
| `localStorage` token | `T2`（refresh token `R2`）—— **保留，冇清** | 保留 | ✅ |
| `auth-expired` 事件數 | **0** | 0 | ✅ |
| 畫面有冇「登入已過期」 | `showsExpiredMessage=false` | 唔應該有 | ✅ |
| 有冇登入表單 | `hasLoginForm=false` | 唔應該有 | ✅ |
| 總呼叫數 | 12（全部 request，含靜態檔） | 有界 | ✅ |

> **我第三輪嗰個 LOW 缺陷（畫面彈「登入已過期，請重新登入」）已修好**：重試成功後完全唔會彈。
> 作者聲稱嘅 `refreshCount=1`、總呼叫 5（作者係喺 unit test 層數，我喺 browser 層數，數字唔同但結論一致）——**都對得上**。

### 情境 B：重試之後仍然 401

| 量度 | 我實測 | 期望 | 判定 |
|---|---|---|---|
| `refreshCount` | **1**（冇第二次 refresh） | 1 | ✅ |
| 總呼叫數 | **11**（有界，**冇死循環**） | 有界 | ✅ |
| `localStorage` token / refresh token | `null` / `null` —— 已清 | 清 | ✅ |
| `auth-expired` 事件 | **1** | 1 | ✅ |
| 畫面 | 登入表單（`POS 店員登入`／電郵／密碼／登入收銀） | 出登入提示 | ✅ |
| 「登入已過期」字樣 | `false`（改為登入表單） | — | ✅ |

**N-8 裁定：✅ 通過。**（我用作者嘅 `auth.test.tsx` 兩條新測試對過，佢哋係真斷言，唔係 snapshot-only；
我亦用自己嘅 browser probe 獨立驗過，結論一致。）

---

## C.4 迴歸總表（全部我自己重跑）

| 檢查 | 指令 | 結果 | 判定 |
|---|---|---|---|
| 前端 typecheck | `npm run typecheck`（pos-terminal） | exit 0 | ✅ |
| 前端 lint | `npm run lint` | exit 0 | ✅ |
| 前端 test | `npm test` | **15 個檔 / 61 條全部 pass**（新增 `focusGuard.test.tsx` 4 條、`auth.test.tsx` 2 條） | ✅ |
| 前端 build | `npm run build` | exit 0；`index.html 0.57 kB`／`css 20.53 kB`／`js 307.64 kB`（與作者 §1 一致） | ✅ |
| 列印 smoke | `npm run test:print` | exit 0；receipt **pages=1 bytes=138122**、summary **pages=1 bytes=309866**、drawer-open **pages=1 bytes=183864**；三份 PDF 都係 1 頁且必要文字齊 | ✅ |
| web-admin typecheck/lint/build/test | `npm run typecheck` / `lint` / `build` / `test` | exit 0 ＋ **12 pass / 0 fail**（node:test，唔係 vitest） | ✅ |
| Rust fmt | `cargo fmt --all --check` | 無輸出 | ✅ |
| Rust clippy | `cargo clippy --workspace --all-targets -- -D warnings` | 0 warning | ✅ |
| Rust test | `cargo test --workspace` | **181 passed / 0 failed / 0 ignored**（`TEST_DATABASE_URL` 用 `docker exec … printenv POSTGRES_PASSWORD` 注入，密碼唔落命令行） | ✅ |
| `crates/**` | byte 對 byte | **完全 SAME**（本輪無 Rust 改動） | ✅ |

---

## C.5 禁區 diff ＋ CI（vs `/tmp/lt-base-us-005b/`）

| 禁區 | 結果 |
|---|---|
| `crates/**` | SAME ✅ |
| `web-admin/**`（`dist`／`node_modules` 除外） | SAME ✅ |
| `openapi/**` | SAME ✅ |
| `docs/**` | SAME ✅ |
| `prototype/**` | SAME ✅ |
| `README.md` | SAME ✅ |
| `ENGINEERING.md` | SAME ✅ |
| `docker-compose.yml` / `docker-compose.runtime-role.yml` | SAME ✅ |
| 根 `.env*` | 兩邊都只有 `.env.example`，內容 SAME；`.env`／`.env.local` 兩邊都唔存在 ✅ |
| `reports/**` | 只有我自己嗰份 `M00-US-005b-review.md` 有改 ✅ |
| `.github/workflows/ci.yml` | **純新增**：加咗 `frontend-pos` job，入面有 print-smoke step，**冇 `continue-on-error`**、**唔係 optional** → 真失敗會紅 ✅ |

---

## C.6 假綠掃描 ＋ `VERIFICATION.md` 對帳

**假綠掃描**：`describe.skip` / `it.skip` / `test.skip` / `.only` / `expect(true)` / `toBeTruthy()` 對常數 /
只有 snapshot 無實斷言 → **全部冇命中**。新增嘅 6 條測試（focusGuard 4 + auth 2）我逐條讀過，
全部係**實斷言**（斷 `document.activeElement`、斷 Authorization 標頭、斷 `localStorage`、斷呼叫次數）。

**突變測試（mutation check，喺 repo 以外嘅 `/tmp/lt-r4/mut/` 沙盒做，唔改 repo）**：

| 突變 | 預期 | 實測 |
|---|---|---|
| M1：移除 `focusin` 註冊 | focus 相關測試應該紅 | **4 條紅**（focusGuard 2 + interactionFixes 2）✅ |
| M2：移除 `keyboardNavigation` 豁免 | Tab 測試應該紅 | `M06-focus-keyboard-tab-is-not-recaptured` 紅 ✅ |
| M3：移除 modal bail | modal 測試應該紅 | `M06-focus-dialog-text-input-and-controls-are-not-recaptured` 紅 ✅ |
| M4：移除 N-8 重試分支 | N-8 兩條應該紅 | 兩條都紅 ✅ |
| 還原 | 全部綠 | **13/13 綠**；`diff -rq /tmp/lt-r4/mut/pos-terminal/src <repo>/pos-terminal/src` → **無差異**；`BarcodeInput.tsx`／`api.ts` 同突變前備份 **byte 相同** → **工作樹乾淨** ✅ |

**`VERIFICATION.md` 對帳**（我逐句對自己嘅量度）：

| 作者寫嘅 | 我核對 | 判定 |
|---|---|---|
| §1 61 條測試、build 尺寸 | 61 條、尺寸一致 | ✅ |
| §2 print smoke 三個 PDF 1 頁、receipt 138122 / summary 309866 | 一致 | ✅ |
| §5 Rust 181 / web-admin 12 | 一致 | ✅ |
| §7.2 FOCUS_SMOKE 五行 | 我獨立重跑嘅結果**唔同**：②③ 只喺 <16 ms 按壓時成立 → 作者個 smoke **測唔到真實輸入** | ⚠️ |
| §3 表格嘅 N-6 一行（「舊 401 不再 refresh／replay」，引用已刪除嘅測試 `M06-auth-stale-401-after-token-rotation-does-not-refresh-or-replay`） | **過時**：本輪 N-6 已被 N-8 取代，該測試已刪 | 🟡 需更新 |
| §9 `drawer-open bytes=183862` | 我實測 **183864**（差 2 bytes，PDF metadata 內嵌 timestamp/ID，唔影響頁數同文字） | 🟡 nit |
| §7.1 審計表 34 行 | 抽驗 9 個元素全對；但**第 120 行「背景掃碼唔應搶焦點」同實測相反**（C.2.6） | ❌ 一行錯 |

---

## C.7 新發現（第四輪）

| 編號 | 級別 | 內容 |
|---|---|---|
| **N-7b** | 🟠 **BLOCKER（本輪新增）** | N-7 守衛嘅「節點卸載後恢復焦點」係 **rAF 競態**：只喺按壓 < 16 ms（一個動畫 frame）時成立。真實滑鼠按壓（≥16 ms）、鍵盤 Enter 啟動 → 焦點永久留喺 `body`，**下一位客嘅掃碼被靜靜吞掉**（連「找不到條碼」提示都冇）。→ **驗收情境 ②③ 未達標**。 |
| **N-7c** | 🟡 MEDIUM | modal 開著時守衛唔會攔住背景掃碼：開「終端機綁定」對話框後打字 → **打落背景掃碼框並落單**（審計表第 120 行講法同實測相反）。 |
| **N-7d** | 🟢 LOW（潛在） | 守衛會搶走 `[role=combobox]` 嘅焦點（今日 app 冇 combobox，我用注入元素實測 `stolen=true`）。將來加自訂下拉／command palette 會壞。 |
| **N-8-2** | 🟢 nit | `VERIFICATION.md` §3 嘅 N-6 一行已過時（引用咗已刪除嘅測試）；§9 `drawer-open bytes` 寫 183862、實測 183864。 |

---

## C.8 最終未驗證清單（我冇做到，**唔當作已通過**）

- **真實熱感應收據打印機（58 mm／80 mm）** —— 環境冇實機。而且 **`@page` 依然冇設紙張尺寸**
  （`pos-terminal/src/index.css:71` = `@page { margin: 12mm; }`），所以 PDF 實際 page size 係 **letter (612×792 pt)**，
  即係收據排版**從來未按熱感應紙卷驗過**（字體、斷行、紙闊、cut-off 全部未知）。本輪**冇改**呢一行，狀態同前兩輪一致。
- **Safari / WebKit / Firefox** —— 本機只有 Chromium；POS 櫃機可能就係用 Safari。**重點喺 N-7**：Safari 嘅 rAF／focus 事件時序同 Chrome 唔同，N-7b 嘅門檻喺 Safari 可能更闊。
- **live API 端到端**（真 Axum + 真 Postgres 落單 → 真收據）—— 任務唔准起 stack／唔准 `docker compose`；我全部用 stub API。
- **Docker image 真 build／nginx → `api:8080` upstream 實機 proxy** —— 任務明確唔准真 build、唔准起 compose。
- **真實條碼掃描器（keyboard wedge）硬件** —— 我用 CDP 鍵盤事件模擬「逐字輸入 + Enter」；真掃描器可能極快、可能含 prefix/suffix。
- **GitHub Actions 實跑** —— 未實際觸發；CI 嘅 Chrome 可達性依據 `ubuntu-latest` 預載假設（缺失時 step 會明確紅）。
- **真人 POS 平板實機（touch + 實體鍵盤）** —— 我嘅 touch 結論係由 CDP 觸控事件推導，冇真機。
- **無障礙全量審核**（screen reader／對比度／完整鍵盤巡覽）—— 我只驗咗焦點行為同 `aria-*`。
- **多人同時操作／多視窗**、**視窗失焦後嘅恢復**（N-7 修法若用 `document.hasFocus()` 要實機驗）—— 未驗。
- **共享測試叢集殘留**：我用 `docker exec open-lemontree-postgres-1 psql -U lemon` 睇過，`lt_test_*` schema 同 cluster 級 role
  仍然殘留（我**冇**清理，亦**唔建議**我隨手清）——排隊用呢個叢集之前要知。

---

## C.9 技術債清單 ＋ 建議返工次序

1. **N-7（唯一 blocker，要返工）**：按 C.2.7 方案 A 改成「焦點掉咗／節點被卸載」事件驅動；
   同時按 C.2.6 補「任何 modal 開著就唔好把焦點拉入背景」；**加真瀏覽器測試**（60 ms 按壓 + 鍵盤 Enter）。
2. **N-7c（MEDIUM，可同 N-7 一起做）**：modal 存在期間唔准背景掃碼入單。
3. **N-7d（LOW）**：`isTextEntry()` 之外加 `[role=combobox]`／`[role=listbox]` 豁免（為將來）。
4. **N-8 ✅**：本輪已修好，可以收貨。
5. **F-10（後端 backlog，非前端 blocker）**：`GET /pos/orders` 加 `occurred_from`／`occurred_to`，
   或新增 `GET /pos/day-close/orders?date=&store_id=`；前端維持現有明示披露。
6. **`@page` 紙張寬度（技術債）**：收據排版要真實 58/80 mm 熱感紙驗證 → 先設 `size: 58mm auto`／`80mm auto`，再實機校。
7. **實機驗證（非程式改動）**：真熱感打印機、Safari 實機、live API + Docker image、真掃描器、CI 實跑。
8. **`VERIFICATION.md` 執尾**：更新 §3 N-6 行、刪／改 §9 drawer-open bytes、§7.1 第 120 行同 §7.2 嘅 FOCUS_SMOKE 描述
   （要寫明「只喺 <16 ms 按壓成立」，否則係誤導）。
9. **收尾前重跑**：`pos-terminal` typecheck／lint／test（維持 ≥61）／build／`test:print`、
   `web-admin` 四項、`cargo fmt/clippy/test --workspace`（維持 **181**）、禁區 diff。

---

## C.10 收貨裁定

**唔寫「建議 coordinator 收貨（PASS）」。**

- **N-7 = 唔通過**：本輪驗收要求嘅四個情境入面，②（收據關閉 → 掃碼入到）同 ③（抽屜收起 → 掃碼入到）
  **只喺按壓短過一個動畫 frame（<16 ms）時成立**；真實滑鼠按壓（≥16 ms）同鍵盤 Enter 啟動**都失敗**，
  而且失敗係**靜靜吞掉掃碼**（冇任何錯誤提示）—— 喺 POS 場景就係「下一位客要俾錢，但單冇入到」。
  另加 N-7c（modal 開著時背景照樣可以落單）。
- **N-8 = 通過**：作者聲稱嘅每一個數（refreshCount=1、重試帶新 token、成功後唔彈「登入已過期」、
  再 401 就清 session、唔死循環）我都喺真瀏覽器獨立重現。
- **迴歸全部乾淨**、**禁區全部 SAME**、**CI 純新增**、**新測試係真斷言**（突變測試 4/4 命中）、**冇假綠**。

⇒ **建議：N-7 返工一輪（範圍已收窄到 `BarcodeInput.tsx` 一個檔），N-8 收貨；返工後再差一輪就位。**
⇒ 技術債（唔阻收貨，但唔好當已驗）：**F-10 後端日期參數**、**`@page` 紙張寬度（收據排版從未按熱感紙驗過）**、
**真實設備／Safari／Firefox／live API／Docker image／真掃描器／CI 實跑**（全部見 C.8）。

---

*（第四輪完。本節由獨立 reviewer 撰寫；所有數字均為 reviewer 自行重跑所得，未採信 `pos-terminal/VERIFICATION.md` 嘅任何結論。
我冇改過任何 code／config／docs／README／ENGINEERING／compose／`.env*`，冇 `git add`／`commit`／`push`／`stash`，冇刪任何交付檔案；
所有突變測試都喺 repo 以外嘅 `/tmp/lt-r4/mut/` 沙盒做，之後已還原並 `diff` 確認工作樹乾淨。）*


# 附錄 D. 第五輪（Round 5 · 2026-12-28 · 最終收口）

> 審查者：Orca 獨立 reviewer（唔係作者）。本輪全部結論都由我自己重跑，唔採信作者自述。
> 基準禁區副本：`/tmp/lt-base-us-005b/`（本輪開工時影印）。
> 本輪限制遵守：`npm ci` **0 次**（node_modules 完整，127 個 entry，唔需要重裝）、
> `cargo test --workspace` **2 次**（上限 2）、冇 `docker compose`、冇 AWS call、冇 git add/commit/push/stash、
> 冇刪任何檔案、只寫 `reports/M00-US-005b-review.md`（本檔）。

---

## D.0 第五輪結論（先講重點）

1. **N-7 判定：通過。** 我自己用真 Chrome + raw CDP `mouse.down → hold → mouse.up`（**完全冇用 `page.click()`**）
   跑完整 **18 格**矩陣：收據關閉 × {0,16,32,64,128,200,500} ms、抽屜收起 × {0,16,32,64,128,200,500} ms、
   鍵盤 Enter/Space × {收據, 抽屜} ＝ **18/18 全部落到下一掃**。第四輪嘅 rAF 競態**唔存在**。
2. **「雙保險」屬實，而且係三重保險。** 我自己做 mutation（每個 mutant 都係 TS-clean、build hash 實測
   區-distinct，唔係 stale dist）：守衛完全移除但留 `BodyPortal` unmount cleanup → 瀏覽器層面 **4/4 仍然過**；
   只留 `focusout` 路徑 → 4/4 過；只留 `pointerup+click` 路徑 → 4/4 過；兩條路徑一齊移除 → **0/4 失敗**（active=BODY）。
   即係三條路徑**各自都真係有效**，唔係得一條在撐。
3. **第四輪新發現 N-7c 已修好**（用真實指標點擊開啟終端機綁定 Dialog）：焦點停喺觸發按鈕、背景掃碼框**冇**搶焦點、
   打字**冇**入到背景掃碼框、Enter **冇**喺 modal 背後偷偷加貨。
4. **審計表 row 120 而家同實測一致**（上一輪我指出佢同量度矛盾）。
5. **新發現（唔阻收貨，但已寫入技術債）**：鍵盤使用者在非文字控制項按 Enter，焦點會被守衛搶去掃碼框；
   modal 開啟時焦點**唔會**入到 dialog 內。
6. **最終裁定：M00-US-005b 建議收貨（PASS）。** 殘留項目全部係 LOW／技術債，無 blocker。

---

## D.1 N-7 逐項裁定

### D.1.1 ① 我自己嘅按壓矩陣（18 格，全部我自己實跑）

方法：真 Google Chrome（`/Applications/Google Chrome.app/...`）＋ `puppeteer-core` ＋ **raw CDP**
`Input.dispatchMouseEvent`（`mouse.move` → `mouse.down` → hold → `mouse.up`），**冇用 `page.click()`**。
收尾後即刻打一個真 barcode（4890000000018）＋ Enter，睇有冇「已加入『B貨』」——即係「下一掃真係落到」。

**A) 收據（ReceiptDialog）「關閉」→ 指針按壓（7 格）**

| hold (ms) | 按前焦點 | 按後焦點 | modal 仲開住？ | 打字長度 | 下一掃落到？ |
| --- | --- | --- | --- | --- | --- |
| 0 | 條碼掃描 | 條碼掃描 | false | 13 | ✅ |
| 16 | 條碼掃描 | 條碼掃描 | false | 13 | ✅ |
| 32 | 條碼掃描 | 條碼掃描 | false | 13 | ✅ |
| 64 | 條碼掃描 | 條碼掃描 | false | 13 | ✅ |
| 128 | 條碼掃描 | 條碼掃描 | false | 13 | ✅ |
| 200 | 條碼掃描 | 條碼掃描 | false | 13 | ✅ |
| **500** | 條碼掃描 | 條碼掃描 | false | 13 | ✅ |

**B) 手機抽屜「收起購物車」→ 指針按壓（7 格）**

| hold (ms) | 按前焦點 | 按後焦點 | modal 仲開住？ | 打字長度 | 下一掃落到？ |
| --- | --- | --- | --- | --- | --- |
| 0 | 開啟結帳購物車 | 條碼掃描 | false | 13 | ✅ |
| 16 | 開啟結帳購物車 | 條碼掃描 | false | 13 | ✅ |
| 32 | 開啟結帳購物車 | 條碼掃描 | false | 13 | ✅ |
| 64 | 條碼掃描 | 條碼掃描 | false | 13 | ✅ |
| 128 | 開啟結帳購物車 | 條碼掃描 | false | 13 | ✅ |
| 200 | 開啟結帳購物車 | 條碼掃描 | false | 13 | ✅ |
| **500** | 條碼掃描 | 條碼掃描 | false | 13 | ✅ |

**C) 鍵盤啟用（4 格）**

| 目標 | 鍵 | 按前焦點 | 按後焦點 | modal 仲開住？ | 打字長度 | 下一掃落到？ |
| --- | --- | --- | --- | --- | --- | --- |
| 收據關閉 | Enter | BUTTON（關閉鈕） | 條碼掃描 | false | 13 | ✅ |
| 收據關閉 | Space | BUTTON（關閉鈕） | 條碼掃描 | false | 13 | ✅ |
| 抽屜收起 | Enter | 收起購物車 | 條碼掃描 | false | 13 | ✅ |
| 抽屜收起 | Space | 收起購物車 | 條碼掃描 | false | 13 | ✅ |

原始輸出（`/tmp/lt-r5/out/matrix.json`）最後一行：`SUMMARY {"total":18,"pass":18,"fail":[]}`。

> ⚠️ **我自己嘅 selector bug（已修正、已重跑）**：第一版抽屜鍵盤格我用「按鈕文字 = 收起購物車」去搵掣，
> 但實際掣嘅文字係 `↓`、名喺 `aria-label`，所以 `b` 係 `undefined`、focus 冇郁過 → 該格假失敗。
> 修正為「文字 **或** aria-label」再重跑上面 **18/18**。呢個係**我嘅**量度工具錯，唔係作者個 code 錯——
> 但要講清楚，因為呢個錯會令第四輪嘅同一格數字睇落似有問題。

### D.1.2 ② 機制審查（我自己讀 code ＋ 自己量）

| 審查項 | 判定 | 我自己嘅證據 |
| --- | --- | --- |
| 單一 scheduler 跨 `focusin`/`focusout`/`pointerdown`/`pointerup`/`click`/`keyup` | ✅ | `BarcodeInput.tsx` 只有一個 `schedule()`，7 個 document capture listener 全部叫佢；`return () => { cancelAnimationFrame; remove 7 listeners }` |
| 完成事件會再排檢查（唔靠第一 frame 窗口） | ✅ | `pointerup`/`click`/`focusout`/`focusin` 全部係 `schedule()` 入口；上表 500 ms 慢按仍然落地 = 唔靠第一 frame |
| `body`／`null`／已卸載元素 → modal 關咗一定還焦 | ✅ | `shouldRestore()`：`if (!active \|\| active === document.body \|\| !active.isConnected) return true;`（code 實讀）＋ 實測收據／抽屜關閉後焦點都係「條碼掃描」 |
| **冇 `setInterval`** | ✅ | 我自己 `grep -rn "setInterval" pos-terminal/src pos-terminal/scripts` → **0 命中** |
| **冇 per-button `onPointerDown`** | ✅ | 我自己 `grep -rn "onPointerDown" pos-terminal/src` → **0 命中**（商品卡／付款鈕逐粒 handler 已移除） |
| 冇搶 Tab／Shift+Tab | ✅ | 真實 Tab 巡覽 12 個停靠點全部照行：`手動商品搜尋 → 搜尋 → 清除篩選 → 加入 A貨 → 結帳客戶 → 折扣類型 → 折扣值 → 稅率 → 運費 → 現金1001 → 銀行／刷卡1002 → 應收1101`（**冇彈返掃碼框**）；`tabNavigation` 喺 keydown Tab 設 true、keydown Enter/Space 先清返 |
| 冇搶文字輸入 | ✅ | `isTextEntry()` = `input, textarea, select, [contenteditable]:not([contenteditable='false'])`；審計抽驗見 D.1.4 |
| 冇搶 modal 內操作 | ✅ | `if (modal) return false;`（任何 `[role="dialog"][aria-modal="true"]` 在場就唔還焦） |
| `focusout` 路徑唔會 loop | ✅ | 200 ms 慢按後 focusin 事件序列得 `["BUTTON", "INPUT[條碼掃描]"]` → 掃碼框只被聚焦一次，冇無限循環 |
| `barcodeFocus.ts` registry | ✅ | `registerBarcodeInput(input)` 返回 unregister closure；`focusBarcode()` 只喺 `isConnected` 時 focus，並回傳係咪成功 |
| `BodyPortal` unmount cleanup 真係叫 `focusBarcode()` | ✅ | `BodyPortal.tsx`：`useEffect(() => () => { focusBarcode(); }, [])`；收據 dialog 同手機抽屜**都**經 `BodyPortal` 渲染（`ReceiptDialog.tsx:9`、`RegisterPage.tsx:248`） |

### D.1.3 ③ Falsifiability：我自己嘅 mutation（每個都係有效 build）

> **點解要特別講 build hash**：`npm run build` 內含 `tsc --noEmit`，如果我刪走 listener 但唔同步刪走
> 變成 orphan 嘅 handler const，會出 `error TS6133: 'pointerdown' is declared but its value is never read`，
> **build 會失敗、dist 停留喺上一個 mutant** → 量到嘅係 stale 產物，結論會係假綠。
> 我第一輪 mutation 就係咁中招（M3／S1–S6／T1–T3 個 build log 全部 BUILD_FAILED，browser 結果**全部作廢**）。
> 第二輪我改用 Python 精準改檔（連 orphan 宣告一齊清埋），並且**逐個核對 build hash ≠ 基準**才接受結果。

基準（repo 本身 `npm run build`）：`dist/assets/index-Bzr4_8uq.js`

| mutant | 改動 | build hash（≠ 基準） | 單元測試（vitest） | 真 Chrome 矩陣 |
| --- | --- | --- | --- | --- |
| **T4** | 守衛 **同** `BodyPortal` cleanup 一齊移除 | `index-Bv__gzhx.js` | 6 failed / 57 passed | **0/4 失敗**（active=BODY）← 對照組 |
| **T1** | 守衛全部移除，**只留** `BodyPortal` unmount cleanup | `index-A_nrk9ij.js` | 6 failed / 57 passed | **4/4 通過** |
| **T2** | **只留** `focusout` 觸發路徑（移除 `BodyPortal` cleanup） | `index-DVz-KAHc.js` | 1 failed / 62 passed（M06 慢 200 ms） | **4/4 通過** |
| **T3** | **只留** `pointerup`+`click` 觸發路徑（移除 `BodyPortal` cleanup） | `index-Bjl0gkDB.js` | 63/63 通過 | **4/4 通過** |
| **M3** | 只移除 `BodyPortal` unmount cleanup | `index-C6oCrfe0.js` | 63/63 通過 | 4/4 通過（cleanup 唔係唯一路徑） |
| **M6** | 移除 `if (modal) return false;` | `index-DzjZFfun.js` | 1 failed / 62 passed | 4/4 通過 |
| **M1** | 移除 `focusout` listener | `index-DxG5SQFr.js` | 63/63 通過 | 8/8 通過 |
| **M2** | 移除 `click` + `pointerup` listener | `index-DpW5KJyh.js` | 1 failed / 62 passed | 8/8 通過 |
| **M4** | 移除 `focusin` listener | `index-5vOohiC8.js` | 63/63 通過 | 8/8 通過 |
| **M8** | 移除 `body`／`null`／`isConnected` 規則 | `index-XdgSzTVg.js` | 63/63 通過 | 8/8 通過 |

**逐條結論**

- ✅ **兩條路徑各自都真係有效**（任務要求 ③ 嘅核心）：
  `T1`（淨 `BodyPortal`）4/4 過、`T2`（淨 `focusout`）4/4 過、`T3`（淨 `pointerup+click`）4/4 過，
  而 `T4`（兩者都冇）0/4 失敗 → 證明係**真冗餘**，唔係得一條在撐。作者講「雙保險」其實低估咗，實際係三重。
- ⚠️ **但單元測試只覆蓋到 8 條守衛分支其中 2 條**：只有 M2（移除 `click`+`pointerup`）同 M6（移除 modal bail）
  會令 vitxml 轉紅；M1／M4／M8 移除咗都一樣 63/63 綠。即係**單元測試唔能夠單獨證明分支有效**，
  真正嘅證據係瀏覽器層面（作者個 `print-smoke.mjs` 提供咗呢層）。
  → 已寫入技術債：**守衛分支應補 per-branch 單元測試**（尤其 `body`／`null`／`isConnected` 三個規則，
  目前淨係靠 T4 對照組證明佢哋有用）。
- ⚠️ **上一版 mutant 結果作廢**：我第一輪 M3／S0–S6／T1–T3 因 TS6133 build 失敗，browser 結果全部係 stale dist，
  **唔可以引用**；上表係修正後重新 build、並逐一核對 hash 之後嘅結果。

**Sandbox 乾淨證明**（我自己改嘅係 `/tmp/lt-r5/mut/` 沙盒，唔係 repo）：

```text
d5c35e461cba040b23a297e5ac06e07c50d236831bd3c221416d06fd672d77ca  BarcodeInput.tsx（沙盒 == repo）
733b5e21ed82acc5e6ac5e6a63cbc660cdc7611b4ee5453bc689eac2ef628f10  BodyPortal.tsx（沙盒 == repo）
WHOLE_SRC_IDENTICAL   （diff -rq 兩棵 src 樹 → 零差異）
```

### D.1.4 ④ 審計表抽驗（作者 §7.1 34 行表，我唔淨係信表）

我自己實測 5 項，同表一致：

| 表內項目 | 表寫嘅最終行為 | 我自己實測 | 一致？ |
| --- | --- | --- | --- |
| Register 手動商品搜尋 input（`:219`） | 焦點留低喺輸入框 | active=INPUT「手動商品搜尋」，打字入到 | ✅ |
| Register 客戶 select（`:156`） | 焦點留低喺 select | active=SELECT，冇被搶 | ✅ |
| Register 商品卡（`:229`） | click 後回掃碼框 | active=條碼掃描 | ✅ |
| Shell 字級「大字」（FontScaleControl） | 指針操作後回掃碼框 | active=條碼掃描 | ✅ |
| Register 收據「列印收據」（`:52`） | 焦點留喺 modal 內 | active=BUTTON、**inModal=true** | ✅ |

**row 120（Shell 門店／倉庫綁定鈕）**：上一輪我指出佢同量度矛盾（當時背景掃碼框仲攞住焦點、可以喺 modal 背後偷偷加貨）。
**今輪用真實指標點擊重開終端機綁定 Dialog 再量**：

```text
N7C afterOpen  {"activeTag":"BUTTON","activeText":"Open LemonTree POSR5","inModal":false,
                "modalPresent":true,"modalLabel":"終端機綁定"}
N7C afterType  {"value":"","active":null}          ← 背景掃碼框係空嘅，冇收到字
N7C afterEnter {"added":false,"cartText":[]}        ← 冇喺 modal 背後加貨
```

→ **N-7c 已修好，row 120 而家同實測一致。** 修好嘅機制就係 `shouldRestore()` 嘅 `if (modal) return false;`：
modal 開著時守衛唔會把焦點搶返去背景掃碼框，所以真實指標／鍵盤啟用都安全。
（殘留：`modal` 開啟時**焦點唔會入到 dialog 內**，停喺背景觸發鈕 —— 見 D.5-b。）

### D.1.5 ⑤ `print-smoke.mjs` 真實性（全部真 down/hold/up）

我自己 `grep -rn "page\.click(" pos-terminal/scripts pos-terminal/src` → **0 命中**。
`print-smoke.mjs` 所有互動最終都經 `clickHandle()`：`scrollIntoView → wait 60 → mouse.move → mouse.down
→ wait(holdMs) → mouse.up`；`clickSelector`／`clickText`／`clickTextPhysical`／`checkout()` 全部委派落去。
鍵盤個案用 `page.keyboard.press`（真鍵盤事件，合理）。`scanAndAssert()` 仲會**先等**
`document.activeElement.getAttribute("aria-label") === "條碼掃描"` 成功先打字，焦點唔返就係 timeout 失敗，
唔會靜靜地過。→ **冇假綠風險。**

### D.1.6 ⑥ 作者個 print smoke（我自己重跑 `npm run test:print`）

```text
dist/assets/index-Bzr4_8uq.js   308.24 kB │ gzip: 97.87 kB      ← 同我 mutation 基準 hash 一致
FOCUS_SMOKE payment-method scanner=focused nextScan=added
FOCUS_MATRIX receipt-close hold=0/16/32/64/128/200ms  → 6 條全部 scanner=focused nextScan=added
FOCUS_MATRIX drawer-close  hold=0/16/32/64/128/200ms  → 6 條全部 scanner=focused nextScan=added
FOCUS_MATRIX receipt-close key=Enter / key=Space      → 2 條全部 scanner=focused nextScan=added
FOCUS_SMOKE keyboard-tab allowed=搜尋
FOCUS_SMOKE dialog-input focused=門店顯示名稱 edited=true
PRINT_SMOKE receipt pages=1 bytes=138122 contains=POS-BROWSER-0001:true
PRINT_SMOKE summary pages=1 bytes=309866 contains=700.0000:true
PRINT_SMOKE drawer-open pages=1 bytes=183866 contains=POS-BROWSER-0001:true
PRINT_SMOKE_PASS receipt=1 page, summary=1 page, drawer-open=1 page; all required text present on page 1
```

我**另外**用 `pdfinfo`／`pdftotext`（唔用作者嘅 `pdf-parse`）獨立核：

```text
receipt.pdf     Pages: 1   首行「Open LemonTree POS」／內含「收據」
summary.pdf     Pages: 1   首行「當日結帳總結（日結單）」／內含「700.0000」
drawer-open.pdf Pages: 1   首行「結帳成功：POS-BROWSER-0001」
```

→ **三份 PDF 仍然各 1 頁，必要文字都在第 1 頁。** ✅

---

## D.2 迴歸總表（全部我自己重跑）

| 檢查 | 指令 | 結果 |
| --- | --- | --- |
| pos-terminal typecheck | `npm run typecheck`（`tsc --noEmit`） | exit 0 ✅ |
| pos-terminal lint | `npm run lint`（oxlint） | exit 0，0 error / 0 warning ✅ |
| pos-terminal test | `npm test` | **Test Files 15 passed (15)，Tests 63 passed (63)** ✅ |
| pos-terminal build | `npm run build` | exit 0，`index-Bzr4_8uq.js` ✅ |
| pos-terminal print smoke | `npm run test:print` | 12 FOCUS_MATRIX + 3 FOCUS_SMOKE + 3 份 PDF 全 1 頁 ✅ |
| web-admin typecheck | `npm run typecheck` | exit 0 ✅ |
| web-admin lint | `npm run lint` | exit 0 ✅ |
| web-admin test | `npm test` | **12 pass / 0 fail / 0 skipped** ✅ |
| web-admin build | `npm run build` | exit 0 ✅ |
| Rust fmt | `cargo fmt --all --check` | exit 0 ✅ |
| Rust clippy | `cargo clippy --workspace --all-targets -- -D warnings` | 0 warning ✅ |
| Rust test | `cargo test --workspace` | **181 passed / 0 failed / 0 ignored**（第 1 次）；第 2 次覆核 **exit 0** ✅（本輪 2 次，已用盡上限） |
| 禁區 byte-identical | `diff -rq` vs `/tmp/lt-base-us-005b/` | crates／openapi／docs／prototype／README.md／ENGINEERING.md／docker-compose*.yml／.env.example **全部 IDENTICAL** ✅ |

**63 個測試分佈（15 個檔，我自己數）**

| 檔案 | 測試數 | 檔案 | 測試數 |
| --- | --- | --- | --- |
| `src/hardening.test.tsx` | 9 | `src/infinite.test.tsx` | 3 |
| `src/auth.test.tsx` | 9 | `src/idempotency.test.ts` | 3 |
| `src/money.test.ts` | 8 | `src/touch.test.tsx` | 2 |
| `src/focusGuard.test.tsx` | 6（本輪新增） | `src/summary.test.tsx` | 2 |
| `src/api.test.ts` | 6 | `src/receipt.test.tsx` | 2 |
| `src/validation.test.ts` | 5 | `src/fontScale.test.tsx` | 2 |
| `src/interactionFixes.test.tsx` | 4 | `src/summaryDate.test.tsx` | 1 |
| | | `src/printPortal.test.tsx` | 1 |
| | | **合計** | **63** |

`focusGuard.test.tsx` 6 條：`pointer-outside-button-restores`／`dialog-close-restores-after-unmount`／
`slow-200ms-dialog-close-does-not-depend-on-frame-window`／`keyboard-enter-close-restores`／
`keyboard-tab-is-not-recaptured`／`dialog-text-input-and-controls-are-not-recaptured`。

---

## D.3 禁區 diff ＋ CI

```text
IDENTICAL crates
IDENTICAL openapi
IDENTICAL docs
IDENTICAL prototype
IDENTICAL README.md
IDENTICAL ENGINEERING.md
IDENTICAL docker-compose.yml
IDENTICAL docker-compose.runtime-role.yml
IDENTICAL .env.example          （根目錄只有 .env.example，冇 .env）
web-admin（除 node_modules／dist）→ 零差異
reports/ → 只多咗我自己嘅 M00-US-005b-review.md
```

`ci.yml` **純 additive**：只加咗一個 `frontend-pos` job（typecheck／lint／test／build／print smoke），
冇改動原有 `rust`／`frontend`／`cdk-synth` job。`frontend-pos` **冇 `if:` 條件**（唔會靜靜地 skip），
print smoke step 用 `CHROME_PATH="$(command -v google-chrome)" npm run test:print`，
而 `print-smoke.mjs` 搵唔到 Chrome 會 `throw`（硬失敗，唔會靜靜 skip），亦**冇 `continue-on-error`**。

---

## D.4 假綠掃描 ＋ `VERIFICATION.md` 對帳

**假綠掃描（我自己）**：`.skip(`／`.only(`／`expect(true)`／`toBeTruthy()`／`toBeDefined()`／snapshot 斷言
→ 唯一命中係 `api.test.ts:68 expect(ApiError).toBeDefined()`（正常斷言）；
`toMatchSnapshot`／`toMatchInlineSnapshot` → **0 命中**；`setInterval` → 0 命中；`onPointerDown` → 0 命中。

**`VERIFICATION.md` 逐句對帳**

| 句子 | 我自己嘅量度 | 判定 |
| --- | --- | --- |
| 「單一 scheduler……即使第一個 rAF 在 mouseup 前發生，之後的 click／focusout 仍會再排一次檢查，所以唔再依賴 16ms 窗口」 | 500 ms 慢按、200 ms 慢按全部落地；T2/T3 mutant 證明完成事件路徑本身有效 | ✅ 屬實 |
| 「`body`／`null`／已卸載元素在 modal 關閉後一律還焦」 | code 實讀 + M8 mutant（移除該規則）unit 層唔轉紅但瀏覽器層 8/8 仍過（因其他路徑補位） | ✅ 屬實（但**冇單元測試鎖住**，見 D.1.3） |
| 「`BodyPortal` unmount cleanup 另以 `focusBarcode()` 明確還焦作雙保險」 | M3（移除 cleanup）unit 63/63 綠、browser 4/4 綠 → cleanup 存在但**唔係唯一路徑**；T1 證明淨靠 cleanup 都夠 | ✅ 屬實（作者講「雙」係保守，實際三重） |
| 「沒有 `setInterval`」 | grep 0 命中 | ✅ 屬實 |
| 「商品卡及付款按鈕原有的逐粒 `onPointerDown` 已移除」 | grep `onPointerDown` 0 命中 | ✅ 屬實 |
| 「`print-smoke.mjs` 所有 `page.click()` 已移除，互動統一 `mouse.down → hold → mouse.up`」 | grep `page.click(` 0 命中；source 實讀全部經 `clickHandle()` | ✅ 屬實 |
| §7.1 審計表 row 120（Shell 綁定鈕） | 真實指標點擊 → 背景掃碼框冇搶焦點、冇背後加貨 | ✅ 已同實測一致 |
| §9 `PRINT_SMOKE … drawer-open pages=1 bytes=183865` | 我實跑 `bytes=183866`（PDF 有 timestamp，**逐次差 1–3 bytes 屬正常**，頁數／文字 100% 一致） | ✅ 屬實（byte 數非定值） |
| §1「Tests 63 passed (63)、15 files」 | 我實跑 63/63、15 files | ✅ 屬實 |
| §5 誠實披露 186 vs 181 baseline 差異 | 與我 `cargo test --workspace` 實測 181 一致 | ✅ 屬實（誠實披露，認可） |
| §6 未驗證限制（live API／真熱感應打印機／Safari／Firefox／Docker image build／GitHub Actions 未實跑） | 我同樣**冇**驗到（見 D.6） | ✅ 誠實披露，認可 |

→ **冇發現虛假聲稱。** 作者呢份 VERIFICATION.md 同我嘅量度逐句對得上。

---

## D.5 第五輪新發現（唔阻收貨，已寫入技術債）

### D.5-a 🟡 LOW/MEDIUM — 鍵盤使用者在非文字控制項按 Enter，焦點會被守衛搶去掃碼框

我自己用真實 Tab 巡覽到「應收1101」按鈕再按 Enter：

```text
KB activate {"before":{"label":null,"text":"應收1101","tag":"BUTTON"},
             "after":{"label":"條碼掃描","text":"","tag":"INPUT"}}
```

機制：`keyup`（Enter／Space）會令 `tabNavigation=false` 並 `schedule()`；`shouldRestore()` 見到 active 係
一個 button（唔係文字輸入、唔係掃碼框）就回 `true` → 焦點被拉去掃碼框。
- **影響**：鍵盤使用者按完任何非文字控制項（清除篩選、字級、登出⋯⋯）都會「失去位置」，
  跳返掃碼框，下一個 Tab 又要由頭開始。商品卡／付款鈕呢啲「按完即刻要掃下一件」嘅情境反而係啱嘅。
- **建議修法（最推薦）**：`shouldRestore()` 加一條「**唔好搶走用戶主動聚焦嘅元素**」規則——
  例如用 `focusin` 記低 `document.activeElement` 係咪由真實 user gesture（`pointerdown`／`keydown`）觸發，
  若是就唔搶；或者淨係喺 active 係 `body`／`null`／已卸載（而唔係任何具體元素）時先還焦。
- **我唔當佢係 blocker**：作者今輪重點係「modal 關閉後要落到下一掃」，呢個目標 18/18 達成；
  而且掃碼型 POS 本身就係「操作完即刻返掃碼框」嘅設計取態。

### D.5-b 🟡 LOW — modal 開啟時焦點唔會入到 dialog 內

實測（真實指標點擊開啟終端機綁定 Dialog）：`activeTag=BUTTON, inModal=false` —— 焦點停喺**背景**嘅觸發鈕，
唔喺 dialog 內。modal 內 6 個 input 仍然可以 Tab 到（`modalFocusables: [INPUT×6]`），
dialog input 打字亦保留焦點，所以**唔會**造成誤操作；但嚴格嚟講 dialog 開啟時應將焦點移入（focus management 最佳實踐）。
**建議**：modal 開啟時 focus 第一個可聚焦元素或 dialog 本身（`tabIndex={-1}`），並在關閉時還焦。

### D.5-c 🟡 LOW — 守衛分支嘅單元測試覆蓋率偏低（見 D.1.3）

8 條守衛分支只有 2 條被單元測試鎖住；其餘靠瀏覽器層 redundancy 補位。
**建議**：為 `body`／`null`／`isConnected` 三個規則、每個 event 觸發器各補一條 jsdom 測試。

### D.5-d ℹ️ 觀察（唔算缺陷）— 背景掃碼框喺「程式化開 modal」路徑仍然攞住焦點

如果有人用**程式化** `element.click()`（合成事件唔會移動焦點）去開終端機綁定 Dialog，
背景掃碼框會保留焦點，之後打字會加貨到 modal 背後（我自己量到 `added=true`）。
真實指標／鍵盤啟用都唔會觸發（焦點會先離開掃碼框）。同一個 modal 開啟時**唔接管焦點**，
所以任何「程式化開 modal 而唔移動焦點」嘅未來路徑都有同樣風險 —— D.5-b 嘅修法可以一併收口。

---

## D.6 最終技術債／限制清單（我冇驗到，**唔當作已通過**）

1. **F-10 後端日期參數**：日結明細只涵蓋已載入頁面，唔係完整歷史保證；要後端加日期範圍參數或
   day-close orders endpoint 先算真正解決（後端契約限制，前端無法單方面完成）。
2. **`@page` 紙張 58／80mm 實機**：今輪冇改 `@page`，只喺 Chromium 預設寬度證明 1 頁；
   真實 58mm／80mm 熱感應打印機未驗。
3. **Safari／Firefox／WebKit**：全部未驗（我全部用 Chromium ＋ jsdom）。
4. **Live API 端到端**：全部測試用 stub API（`request.respond`），冇對住真後端跑過一次完整買單→收據→日結。
5. **Docker image build**：未 build、唔會 push（本輪亦唔准 `docker compose`）。
6. **真掃描器硬件**：冇用過實機條碼槍／熱感應打印機；我用鍵盤打字模擬掃碼輸入。
7. **CI 真實跑**：GitHub Actions 未實際觸發過；`frontend-pos` job 嘅 Chrome 可達性係靠 `ubuntu-latest` 預載假設，
   script 本身喺 Chrome 缺失時會硬失敗（已驗 source）。
8. **完整無障礙審核**：只做咗聚焦／鍵盤路徑嘅抽樣，冇做全面 WCAG 審核（焦點陷阱、aria-live、對比度、
   螢幕閱讀器實機）。
9. **守衛分支單元測試覆蓋**（D.5-c）＋ **鍵盤 Enter 焦點被搶**（D.5-a）＋ **modal 唔接管焦點**（D.5-b）。
10. **iOS Safari 行為**：未驗（本輪只用 headless Chromium 桌面 viewport ＋ 一個 390×844 抽屜 viewport）。

---

## D.7 最終裁定

# ✅ M00-US-005b 建議收貨（PASS）

理由（全部有我自己嘅證據）：

- **N-7 真係修好**：18/18 矩陣格（7 種按壓時長 × 收據／抽屜 ＋ 4 個鍵盤格）全部落到下一掃，
  第四輪嘅 16ms rAF 競態**唔再存在**；守衛係單一 scheduler、完成事件會補排、body/null/unmounted 一律還焦。
- **「雙保險」名不虛傳，而且係三重**：T1／T2／T3 三個「淨得一條路徑」嘅 mutant 喺真 Chrome 全部 4/4 過，
  T4（兩條都拎走）0/4 失敗 → 冗餘係真嘅，唔係單靠一條路徑吊命。
- **N-7c 已修好**：modal 開著時背景掃碼框唔會攞焦點、唔會喺背後偷偷加貨。
- **冇假綠**：63/63、15 個檔、print smoke 全部真 down/hold/up、三份 PDF 各 1 頁、`page.click(` 0 命中、
  `setInterval` 0 命中、`onPointerDown` 0 命中、snapshot 斷言 0 命中、`.skip`／`.only` 0 命中。
- **禁區零改動**、`ci.yml` 純 additive、`VERIFICATION.md` 同實測逐句對得上。
- 殘留全部係 LOW／技術債（D.5-a／b/c、D.6 十項），**冇一個係 blocker**。

**收貨後建議排期（唔阻收貨）**：

1. 🔴 **最推薦**：守衛加「唔搶用戶主動聚焦」規則 + modal 開啟時接管焦點（一次過收 D.5-a／D.5-b／D.5-d）。
2. 🟡 為 `body`／`null`／`isConnected` 三條規則同每個 event 觸發器補 jsdom 單元測試（D.5-c）。
3. 🟡 真實 CI 跑一次 `frontend-pos`（含 print smoke）＋ 58/80mm 實機紙張驗證。
4. 🟡 Safari／Firefox／WebKit 各跑一次 print smoke + 焦點矩陣。

**我冇做過、唔當作已通過**：見 D.6 十項。
