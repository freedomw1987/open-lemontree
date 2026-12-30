# M00-US-005b 驗證（真 Chromium print smoke＋N-7／N-8）

日期：2026-12-28。今輪只改 `pos-terminal/**` 與在既有 `frontend-pos` job **新增** print smoke step。沒有 Rust／Web Admin source 改動，沒有 git add／commit／push／stash，沒有 Compose 或 stack 變更。

## 1. 最終實跑結果

```text
npm run typecheck → tsc --noEmit，exit 0
npm run lint      → oxlint，exit 0，0 error / 0 warning
npm test          → Test Files 15 passed (15)，Tests 63 passed (63)
npm run build     → 41 modules transformed，exit 0

dist/index.html                   0.57 kB │ gzip:  0.37 kB
dist/assets/index-DOrku9Ns.css   20.53 kB │ gzip:  5.12 kB
dist/assets/index-Bzr4_8uq.js   308.24 kB │ gzip: 97.87 kB
✓ built in 93ms
```

今輪 `npm install` 共 2 次（上限 4）：加入 `puppeteer-core` 及 `pdf-parse@1.1.1`，全部 devDependencies，沒有下載完整 Puppeteer／瀏覽器；其後第 3 次用 `npm ci` 驗證 lockfile，實得 `added 171 packages ... found 0 vulnerabilities`，再跑 typecheck／lint／63 tests 全綠。假綠掃描、raw 色階、`bg-white`／`text-white`（production src）全部 **0 命中**。

## 2. F-1：以真 Chrome PDF 證明，不再靠 jsdom 推論分頁

### 2.1 先紅（未修 CSS 前）

`npm run test:print` 對 production build 實跑系統 Chrome：

```text
receipt pages=2 bytes=208259 contains=POS-BROWSER-0001:true
summary pages=2 bytes=443004 contains=700.0000:true
drawer-open pages=1 bytes=64447 contains=POS-BROWSER-0001:false
PRINT_SMOKE_FAILED
```

這與 reviewer 的根因一致：portal 只解決「收據被 main 食埋」，但 shell wrapper 仍佔據第一頁。

### 2.2 修正與最終綠

`index.css` 改用精準 selector，收據出現時整個 app shell 退出 print layout：

```css
body:has([role="dialog"] [data-print-area]) > #root { display: none !important; }
```

它必須含 `[role="dialog"]`，所以 `SummaryReport` 自己的 `data-print-area` 不會誤觸發。另將日結明細互動區及 sentinel 設為 `no-print`，保留 AC-5 彙總單頁；成功單號提示在抽屜情境可列印。

最終連續實跑（最新一次）：

```text
FOCUS_SMOKE payment-method scanner=focused nextScan=added
PRINT_SMOKE receipt pages=1 bytes=138122 contains=POS-BROWSER-0001:true file=/tmp/pos-print-smoke/receipt.pdf
PRINT_SMOKE summary pages=1 bytes=309866 contains=700.0000:true file=/tmp/pos-print-smoke/summary.pdf
PRINT_SMOKE drawer-open pages=1 bytes=183865 contains=POS-BROWSER-0001:true file=/tmp/pos-print-smoke/drawer-open.pdf
PRINT_SMOKE_PASS receipt=1 page, summary=1 page, drawer-open=1 page; all required text present on page 1
```

測試使用 `puppeteer-core` → 系統 Chrome → CDP `Page.printToPDF` → `pdf-parse` 驗頁數及文字。PDF 在 `/tmp/pos-print-smoke/`。Chrome 搜尋順序為 `CHROME_PATH`／`PUPPETEER_EXECUTABLE_PATH`／macOS Chrome／Linux `google-chrome`／Chromium；全部缺失會 `PRINT_SMOKE_FATAL` **硬失敗，不會 skip**。

`frontend-pos` 新增 step：

```sh
CHROME_PATH="$(command -v google-chrome)" npm run test:print
```

CI 假設是 GitHub `ubuntu-latest` 預載 Chrome（任務指明）；若 runner 改為無 Chrome 的 self-hosted image，step 會明確紅，不會假綠。PDF 解析全走 npm，無需 poppler。

### 2.3 對上一輪過度聲稱的更正

上一輪 `getComputedStyle(...).display !== "none"` 在 jsdom 不會套用 `@media print`，**不能作為分頁證據**；這兩條無意義斷言已從 `printPortal.test.tsx` 移除。jsdom 現在只保留 portal DOM 結構測試；「1 頁且第 1 頁有單號」只以上述真 Chromium PDF 結果作證，不再聲稱 jsdom 能封住空白頁。

## 3. F-3／F-10／N-1…N-6 對照

| 項目 | 修正 | 新測試與實測 |
| --- | --- | --- |
| F-3／N-1 付款按鈕搶焦點 | 三個付款按鈕同商品卡一樣 `onPointerDown.preventDefault()`，不妨礙 click | `M06-barcode-payment-method-click-preserves-scanner-focus-and-next-scan-adds-product` ✓；真 Chrome `FOCUS_SMOKE payment-method scanner=focused nextScan=added` ✓ |
| F-10 日結明細契約限制 | UI 加「只顯示已載入頁面範圍，不是完整當日記錄」；換日期仍由 page 1 重載；README 寫明限制與 `occurred_from`／`occurred_to` 或 `GET /pos/day-close/orders` 建議 | `M06-summary-date-change-reloads-orders-from-page-one-and-discloses-client-filter` ✓。**後端限制仍在，沒有聲稱已做 server-side 日期篩選** |
| N-2 抽屜開住全白 | print selector 收窄到「dialog 內有 data-print-area」；抽屜沒有，所以 app main 不再被誤隱藏，抽屜本身仍 `no-print` | 真 PDF `drawer-open pages=1 bytes=183865 contains=POS-BROWSER-0001:true` ✓ |
| N-3 硬編碼白色 | 34 處 `bg-white`／`text-white` 全改 `var(--color-bg-surface)` 等 token；print CSS 亦用 token | `M06-design-no-bg-white-text-white-and-no-legacy-token-copy` ✓；CLI production scan = **0** |
| N-4 綁定文案矛盾 | 改為「POS 原生登入獨立管理，不依賴 Web Admin localStorage」 | 同上測試斷言舊句不存在 ✓ |
| N-5 日結多一頁 | sentinel 及互動日結明細區 `no-print`，AC-5 日結彙總保留單頁 | 真 PDF `summary pages=1 bytes=309866 contains=700.0000:true` ✓ |
| N-6 遲到 401 第二次 refresh | `fetchWithAuth` 記錄實際送出的 `requestToken`；若回應到達時 token 已被其他請求輪換，舊 401 不再 refresh／replay，亦不清新 token | `M06-auth-stale-401-after-token-rotation-does-not-refresh-or-replay` ✓：先紅 refresh=2；修後 refresh=1、總 calls=4、新 token 保留 |

## 4. DoD-3 與 AC 前端回歸

| 項目 | 回歸結果 |
| --- | --- |
| DoD-3 ① 掃碼 | ✓ autofocus、連續掃碼、商品卡及付款按鈕 click 後下一碼仍成功（unit＋真 Chrome） |
| DoD-3 ② 三畫面無限捲動 | ✓ 真 `next_page`、到底停、空狀態、5xx 停止自動重試；換日期由 page 1 |
| DoD-3 ③ 手機抽屜＋動效 | ✓ float-up／cart-bump／44px；抽屜開住 print 仍 1 頁含單號 |
| DoD-3 ④ 高齡字級 | ✓ 17.5／19.5／21.5px、localStorage remount 持久化 |
| DoD-3 ⑤ 列印 | ✓ 真 PDF：收據 1 頁含單號／FIFO／金額；日結 1 頁；抽屜情境 1 頁 |
| AC-1 結帳 | ✓ 1001／1002／1101、1101 必選客戶、字串金額 |
| AC-2 冪等 | ✓ 5xx／timeout 同 key，成功才換 key；token 輪換後舊 401 不多 refresh |
| AC-3 退貨 | ✓ 累計超退先擋；二次確認前零 POST；危險鈕 token |
| AC-4 精確金額＋收據 | ✓ decimal.js HALF_EVEN、NUMERIC 上限、兩組 AC 例值、收據 API 值一致 |
| AC-5 日結 | ✓ 八類總數及 1001／1002／1101 拆分、單頁 print |

## 5. 其他回歸與禁區

- `web-admin`：typecheck／lint／test／build 全綠，**12 passed／0 failed／0 skipped**，build 328.28 kB（gzip 90.33 kB）。
- `cargo test --workspace` 實跑：**181 passed／0 failed／0 ignored**，與此 worktree 的 baseline 相同，沒有下跌。逐 binary 非零同上一輪：domain 3、api 5、error_envelope 3、001=8、002=9、003=12、004=18、005a=15、005a_review=18、006=18、006_review_fixes=1、010=14、010_provisioning=2、010_review_fixes=10、010_shell=1、server_startup=3、csv_io=3、core=6、enterprise=3、events=4、auth=4、config=8、setup=8、inventory unit=2、pos unit=3。
- **數字差異披露**：任務文字預期 186，但此 worktree 實際只有上述 181 個測試；本任務禁止改 `crates/**`，所以我沒有為追數字改後端，亦不會把 181 寫成 186。需要 coordinator 對齊 main 的 186 baseline。
- Baseline 全樹 diff（排除 `.git`、POS、node_modules、dist、target）只有 `.github/workflows/ci.yml` 及 reviewer 的 `reports/M00-US-005b-review.md`。CI diff 只有原 `frontend-pos` job＋今輪 print step；其他 job 沒有改。根 `.env*`、`crates/**`、`web-admin/**` source、`openapi/**`、`docs/**`、`prototype/**`、根 README／ENGINEERING／compose 零差異。

## 6. 未驗證限制

- 未跑 live API／真實熱感應打印機／Safari／Firefox／Docker image build；真 Chromium PDF 已覆蓋本輪要求的 Chromium print layout。
- F-10 仍受後端契約限制：明細只涵蓋已載入頁面，不是完整歷史保證；需後端加日期範圍或 day-close orders endpoint 才可真正解決。
- GitHub Actions 未實際觸發；CI Chrome 可達性依據任務提供的 `ubuntu-latest` 預載假設，缺失時 script 會明確失敗。

## 7. N-7：統一掃碼焦點守衛（唔再逐粒按鈕補）

`BarcodeInput` 以單一 scheduler 在 `focusin`、`focusout`、`pointerdown`／`pointerup`、`click`、`keyup` 後檢查焦點；即使第一個 rAF 在 mouseup 前發生（modal 未關而 bail），之後的 click／focusout 仍會再排一次檢查，所以唔再依賴 16ms 窗口。`body`／`null`／已卸載元素在 modal 關閉後一律還焦；`BodyPortal` unmount cleanup 另以 `focusBarcode()` 明確還焦作雙保險。`Tab`／`Shift+Tab` 保留目的地，Enter／Space 當一般啟動處理；文字輸入元素及 modal 未關時全部放行。沒有 `setInterval`，切頁時移除 listener 並 cancel frame。商品卡及付款按鈕原有的逐粒 `onPointerDown` 已移除，避免兩套機制並存。

### 7.1 全頁互動元素審計表

「修正前」係 code audit／reviewer 指定實測；「最終行為」按統一規則，標明有邊啟用真 Chrome 或 DOM 測試。Returns／Summary 冇 `BarcodeInput`，所以守衛唔會介入。

| 頁面／元素（位置） | 修正前 `document.activeElement` 風險 | 最終行為（測試） |
| --- | --- | --- |
| Shell 門店／倉庫綁定鈕（`Shell.tsx:55`） | 按後進入 Dialog，背景掃碼唔應搶焦點 | Dialog 內輸入保留；真 Chrome `dialog-input focused=門店顯示名稱 edited=true` |
| Shell 登出（`:61`） | 按鈕聚焦，工作階段切換 | click 後登入頁自然聚焦；Tab 不受守衛限制 |
| Shell Web Admin link（`:62`） | 外部導航 | 離開 POS，守衛隨頁面卸載清理 |
| Shell 標準／大字／特大（`FontScaleControl.tsx:11-18`） | 按鈕聚焦，之後掃碼可能失效 | 指針操作後回掃碼框；Tab 留在所選按鈕 |
| Shell 收銀／退貨／日結導航（`Shell.tsx:68-74`） | route 改變 | 守衛 cleanup；新頁自然焦點，冇盲搶 |
| Register 手動搜尋 input（`RegisterPage.tsx:219`） | 需要打字 | 焦點保留喺輸入框（文字元素豁免） |
| Register 搜尋／清除篩選（`:221-222`） | 按鈕聚焦 | click 執行後回掃碼框；Tab 放行（真 Chrome Tab 到「搜尋」） |
| Register 商品卡（`:229`） | 按鈕聚焦（舊個案） | click 加入後回掃碼框；DOM `M06-barcode-product-click-preserves-scanner-focus-for-next-scan` ✓ |
| Register 客戶 select（`:156`） | 需要選客 | 焦點保留 select，唔搶 |
| Register 減／增／移除（`:173-176`） | 按鈕聚焦 | click 執行數量操作後回掃碼框；Tab 放行 |
| Register 行折扣／折扣值／稅率／運費 input（`:179,187-189`） | 需要輸入金額 | 焦點保留欄位，唔搶 |
| Register 折扣類型 select（`:186`） | 需要選擇 | 焦點保留 select |
| Register 現金／銀行／應收（`:192`） | 按鈕聚焦，舊 N-1 | click 後回掃碼框；unit＋真 Chrome `payment-method scanner=focused nextScan=added` ✓ |
| Register 收款結帳（`:204`） | 按鈕聚焦，隨後開收據 | 收據 modal 內操作放行；關閉後回掃碼框 |
| Register 手機購物車 launcher（`:247`） | 按鈕聚焦，抽屜開啟 | modal 內操作放行；之後收起先回復 |
| Register 抽屜「收起購物車」（`:253`） | 按後焦點落 body（reviewer 實測） | 真 Chrome `drawer-close hold=0/16/32/64/128/200ms` 全部 `scanner=focused nextScan=added` ✓ |
| Register 收據「關閉」（`ReceiptDialog.tsx:13`） | 按後焦點落 body（reviewer 實測） | 真 Chrome `receipt-close hold=0/16/32/64/128/200ms`＋Enter／Space 全部 `scanner=focused nextScan=added` ✓ |
| Register 收據「列印收據」（`:52`） | modal 仍在 | 焦點留列印鈕，唔跳去背景；關閉後才回掃碼框 |
| 綁定 Dialog 全部文字欄位（`TerminalBindingDialog.tsx:39`） | 需要編輯 UUID | 焦點保留欄位；真 Chrome 實際輸入「（已編輯）」成功 |
| 綁定 Dialog 取消／儲存（`:45-46`） | modal 內按鈕 | modal 未關時焦點留控件；關閉後回掃碼框 |
| ErrorMessage 重試（`ErrorMessage.tsx:10`） | 按鈕聚焦 | Register 執行 retry 後回掃碼框；其他頁自然焦點 |
| Returns 搜尋／狀態（`ReturnsPage.tsx:75-77`） | 需要輸入／選擇 | 本頁冇掃碼守衛，焦點自然保留 |
| Returns 清除篩選（`:80`） | 按鈕 | 本頁冇掃碼守衛，按後留按鈕，符合一般鍵盤操作 |
| Returns 全額／部分退貨（`:95`） | 按鈕展開明細 | 本頁冇掃碼守衛，展開後可 Tab 到退貨數量 |
| Returns 填入全部（`:101`） | 按鈕 | 本頁自然焦點，唔受 Register 守衛影響 |
| Returns 退貨數量 input（`:108`） | 需要輸入數量 | 焦點保留欄位；無背景掃碼框可搶 |
| Returns 發起退貨確認（`:113`） | 開確認 Dialog | Dialog 內操作放行 |
| Returns 取消／確認退貨（`:129-130`） | 確認／取消 | modal 未關時焦點留控件；關閉後回本頁自然焦點 |
| Summary 列印日結單（`SummaryReport.tsx:20`） | 按鈕 | 本頁冇掃碼守衛，列印後焦點自然 |
| Summary 日期／搜尋 input（`SummaryPage.tsx:57-58`） | 需要輸入 | 本頁自然焦點，換日期仍 page 1 重載 |
| Summary 清除搜尋並刷新（`:59`） | 按鈕 | 本頁自然焦點，唔受 Register 守衛影響 |

### 7.2 真 Chrome＋DOM 證據

**真紅（舊守衛）**：新增 `M06-focus-slow-200ms-dialog-close-does-not-depend-on-frame-window` 在舊碼實跑失敗，activeElement=BODY；舊真 Chrome 按壓矩陣亦 timeout，證明唔係只係快 click 碰巧通過。

**修正後完整按壓矩陣（全部實跑輸出）**：

```text
FOCUS_SMOKE payment-method scanner=focused nextScan=added
FOCUS_MATRIX receipt-close hold=0ms scanner=focused nextScan=added
FOCUS_MATRIX receipt-close hold=16ms scanner=focused nextScan=added
FOCUS_MATRIX receipt-close hold=32ms scanner=focused nextScan=added
FOCUS_MATRIX receipt-close hold=64ms scanner=focused nextScan=added
FOCUS_MATRIX receipt-close hold=128ms scanner=focused nextScan=added
FOCUS_MATRIX receipt-close hold=200ms scanner=focused nextScan=added
FOCUS_MATRIX drawer-close hold=0ms scanner=focused nextScan=added
FOCUS_MATRIX drawer-close hold=16ms scanner=focused nextScan=added
FOCUS_MATRIX drawer-close hold=32ms scanner=focused nextScan=added
FOCUS_MATRIX drawer-close hold=64ms scanner=focused nextScan=added
FOCUS_MATRIX drawer-close hold=128ms scanner=focused nextScan=added
FOCUS_MATRIX drawer-close hold=200ms scanner=focused nextScan=added
FOCUS_MATRIX receipt-close key=Enter scanner=focused nextScan=added
FOCUS_MATRIX receipt-close key=Space scanner=focused nextScan=added
FOCUS_SMOKE keyboard-tab allowed=搜尋
FOCUS_SMOKE dialog-input focused=門店顯示名稱 edited=true
```

`print-smoke.mjs` 所有 `page.click()` 已移除，互動統一 `mouse.down → hold → mouse.up`；抽屜先等 220ms CSS 動畫定位再按，唔會把動畫中漂移誤當守衛失敗。

六個 DOM tests 全綠：`M06-focus-pointer-outside-button-restores-barcode-focus`、`M06-focus-dialog-close-restores-barcode-after-focused-element-unmounts`、`M06-focus-slow-200ms-dialog-close-does-not-depend-on-frame-window`、`M06-focus-keyboard-enter-close-restores-barcode`、`M06-focus-keyboard-tab-is-not-recaptured`、`M06-focus-dialog-text-input-and-controls-are-not-recaptured`。商品卡／付款鈕原有測試亦在移除 per-button handler 後仍全綠。

## 8. N-8：舊 token 遲到 401 用新 token 重試一次

`requestApi` 保留每個請求實際送出的 `requestToken`：若 401 到達時 token 已被其他請求輪換，直接用目前新 token 重放該請求一次，**不再 refresh**；重放仍 401 才清 session。`allowRefresh=false` 保證冇第二次 refresh／無限迴圈。

- `M06-auth-stale-401-after-token-rotation-retries-once-with-new-token` ✓：`refreshCount=1`、總 calls=5、第 5 次 `/pos/stale` 帶 `Bearer new-access`、成功回應、保留新 token。
- `M06-auth-stale-retry-401-stops-after-one-retry-and-clears-session` ✓：新 token 重試仍 401，`refreshCount=1`、總 calls=5、access／refresh token 都清空、彈重新登入。

既有「同 token 401 → refresh → replay」及「並發 401 single-flight」測試全部仍綠。

## 9. 最終 print／回歸輸出（N-7 加入後）

```text
PRINT_SMOKE receipt pages=1 bytes=138122 contains=POS-BROWSER-0001:true
PRINT_SMOKE summary pages=1 bytes=309866 contains=700.0000:true
PRINT_SMOKE drawer-open pages=1 bytes=183865 contains=POS-BROWSER-0001:true
PRINT_SMOKE_PASS receipt=1 page, summary=1 page, drawer-open=1 page; all required text present on page 1
```

`web-admin` 四項再跑全綠，12/12；`cargo test --workspace` 再跑 **181 passed／0 failed／0 ignored**，與本 worktree base 一致。F-10 後端日期參數、58／80mm 實機紙張、Safari／Firefox／live API／Docker image／真掃描器硬件仍是已披露技術債；今輪冇改 `@page`，待實機驗。
