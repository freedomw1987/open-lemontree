# Open LemonTree POS Terminal

M06 `pos-terminal` 平板／手機觸控收銀 Surface。三條 hash route：`#/p/register`、`#/p/returns`、`#/p/summary`，直接對接 Rust POS API，不經 prototype mock store。

## 本機開發

需求：Node.js `>=22.18.0`。

```sh
npm ci
API_PROXY_TARGET=http://localhost:8090 npm run dev
```

預設 Vite 埠是 `5174`，API proxy 目標是 `http://localhost:8080`；不要指定正在使用的 8090／8091 作為 Vite 埠。若 API 在別處，可設 `VITE_API_BASE=https://host/api/v1 npm run dev`（這種情況由伺服器處理 CORS）。

```sh
npm run typecheck
npm run lint
npm test
npm run build
npm run preview
```

> npm 10.9.8 對目前的 Vite／Vitest optional peer tree 有 `edgesOut` 例外；`.npmrc` 已設定 `legacy-peer-deps=true`，所以本地、CI、Docker 都統一用標準 `npm ci`。這不會略過測試或型別檢查。

## 終端機綁定與登入

POS 在 `8092`、Web Admin 在 `8081` 時屬不同 origin，localStorage **不會共用**。因此 POS 自帶「POS 店員登入」頁：未登入不會盲打 POS API；`POST /auth/login` 成功後才進收銀頁，並以 `GET /auth/me` 顯示店員名稱／角色。Access Token 或工作階段過期時，遇 401 會用 single-flight `POST /auth/refresh` 續期一次並重放原請求；重放仍 401 或 refresh 失敗會清除工作階段回登入頁，不會無限重試；如果 401 係舊 token 請求喺其他請求已輪換 token 後先遲到，會直接用新 token 重試一次（不再 refresh），仍 401 才清除工作階段。登出會同時清除 access／refresh token。

Token 沿用 `web-admin` 的 localStorage 做法，key 為 `open-lemontree.token` 和 `open-lemontree.refresh-token`，但只存在 POS 自己 origin。這與現有 Web Admin 的 XSS 風險模型一致，沒有改用自訂隱藏儲存或把 token 寫入 URL。

POS 首次使用時點頂部「門店 · 倉庫」完成非敏感綁定：門店 UUID、倉庫 UUID，以及現金 `1001`、銀行 `1002`、應收 `1101` 的會計科目 UUID。五個 ID 都會在保存前驗 UUID 格式，沒有預設寫死 ID。頂部亦會顯示今日淨收入徽章，結帳／退貨成功後即時刷新。

可用 Vite 環境變數提供部署預設值（完整範本見 **`pos-terminal/.env.example`**；根 `.env.example` 是凍結檔，本任務沒有修改）：

- `VITE_API_BASE`（預設 `/api/v1`）
- `VITE_POS_STORE_ID`、`VITE_POS_STORE_NAME`
- `VITE_POS_WAREHOUSE_ID`、`VITE_POS_WAREHOUSE_NAME`
- `VITE_POS_CASH_ACCOUNT_ID`、`VITE_POS_BANK_ACCOUNT_ID`、`VITE_POS_RECEIVABLE_ACCOUNT_ID`
- `VITE_WEB_ADMIN_URL`（Surface 快速切換連結）

綁定會保存在 `open-lemontree.pos.terminal`；字級偏好保存在 `open-lemontree.font-scale`。不保存密碼、客戶資料、購物車或 API 回應。權限需求依後端：商品／訂單 `pos:read`，結帳 `pos:create`，退貨 `pos:refund`，日結 `pos:day_close`；客戶與 Custom Field 中文標籤另需相應 catalog read 權限，403 會明確顯示，不會假裝是系統錯誤。

## 掃碼焦點守衛

`BarcodeInput` 以單一 scheduler 在 `focusin`／`focusout`／`pointerup`／`click`／`keyup` 後檢查焦點，不再逐粒按鈕貼 `onPointerDown`：即使第一個 `requestAnimationFrame` 在 mouseup 前發生，之後的完成事件仍會再排檢查；`BodyPortal` unmount 時亦明確 `focusBarcode()`，所以 DOM 卸載不再依賴 16ms 窗口。`body`／`null`／已卸載元素在 modal 關閉後還焦；`Tab`／`Shift+Tab`、`input`／`textarea`／`select`／`contenteditable` 及 modal 未關時全部放行。沒有 `setInterval`，切頁會移除 listener 並取消 frame。真 Chrome 以 `mouse.down → 0/16/32/64/128/200ms → mouse.up` 覆蓋收據及抽屜，另驗 Enter／Space、Tab 及 Dialog 文字輸入。

## 金額與冪等設計

- 使用 **decimal.js**：接受十進位字串、40 位精度、`ROUND_HALF_EVEN`、所有 API 金額輸出固定 4dp。不用 JavaScript `number` 做金額或數量運算。輸入與計算結果都受 `NUMERIC(19,4)` 上限 `999999999999999.9999` 保護。
- 計算次序與後端一致：行折扣 → 整單百分比／定額折扣分攤 → 稅 → 獨立運費；最後一行承接分攤餘數，保證明細加總與總額一致。
- `IdempotencyIntent` 將 key 綁定完整結帳／退貨 payload fingerprint。5xx、timeout、409 後重試沿用同 key；只有成功才清除，下一個新意圖才用 `crypto.randomUUID()` 產生新 key。
- 收據金額與 FIFO 拆解直接來自結帳 API，不在收據元件重算；日結總數直接來自 `/pos/day-close`。

## Docker image

```sh
docker build -t open-lemontree/pos:local pos-terminal
```

映像以 nginx 提供靜態 App，並把 `/api/*`、`/health` 反代到 compose 網絡內的 `api:8080`。

### 加入自託管 Compose（手工步驟）

主倉 `docker-compose.yml` 是凍結檔，本任務沒有修改它。部署者可在自己的 overlay（例如 `docker-compose.pos.yml`）加入：

```yaml
services:
  pos:
    build:
      context: ./pos-terminal
    image: open-lemontree/pos:local
    restart: unless-stopped
    depends_on:
      - api
    ports:
      - "8092:80"
```

然後在**有完整 `.env` 的部署目錄**執行：

```sh
docker compose -f docker-compose.yml -f docker-compose.pos.yml up -d --build pos
```

瀏覽 `http://localhost:8092/#/p/register`。如果現有 API service 名不是 `api`，請同步修改 `pos-terminal/nginx.conf` 的 upstream 再建映像。不要在沒有 `.env` 的 worktree 直接跑 Compose。

## 無限捲動與列印

真瀏覽器 PDF smoke test（需要先 `npm ci` 安裝 devDependencies；使用系統 Chrome，不會下載瀏覽器）：

```sh
npm run test:print
# 或指定 Chrome
CHROME_PATH="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" npm run test:print
```

測試會重建 production bundle，再透過 `puppeteer-core` + CDP `Page.printToPDF` 驗證收據、日結單、開住手機抽屜三個情境都是 1 頁且含必要文字，PDF 寫到 `/tmp/pos-print-smoke/<紙張>/`。Chrome 缺失會**明確失敗，不會靜默 skip**；PDF 頁數與文字由 devDependency `pdf-parse` 解析，頁面 `MediaBox` 寬高由同套 PDF.js 讀取，不需系統 poppler。CI 以 GitHub `ubuntu-latest` 預載的 `google-chrome` 執行同一指令。

```sh
PAPER=58mm npm run test:print   # 第一頁寬約 164pt
PAPER=80mm npm run test:print   # 第一頁寬約 226pt
PAPER=A4 npm run test:print     # 第一頁寬約 595pt
```

紙張可喺綁定 Dialog 選 58mm／80mm／A4，並保存於 `open-lemontree.pos.terminal`；預設 80mm 係常見 POS 熱感紙規格，比 58mm 少斷行風險。設定會輸出對應 `@page` 紙寬。Chromium 實測會丟棄 `<寬> auto` 規則，因此熱感紙模式保留半自動長紙卷規則之餘，以 320mm 長紙卷 rule 作為 PDF fallback；真 Chrome 會驗證呢個實際輸出，不以 jsdom 充當分頁證據。**尚未驗證實體熱感機、驅動程式切紙及 Safari／Firefox。**

商品、歷史訂單、日結明細都用 `IntersectionObserver` 和後端 `page/per_page/next_page`；`next_page=null` 或請求失敗後 observer 不再自動發請求，只能人手重試。日結總數來自 day-close endpoint；日結明細由 `GET /pos/orders` 的 `occurred_from`／`occurred_to` 做**伺服器端日期篩選**（ISO 日期、UTC、兩個日期都含整日），不會先撈取全部歷史單再於瀏覽器過濾。兩個參數均為可選，不帶時保持原有歷史訂單行為；`from > to`、非法日期會返回 422 統一錯誤信封。

收據與日結單都有 `window.print()` 按鈕和 `@media print`。收據經 React portal 移到 `document.body`，列印時只隱藏背後操作頁，不會把收據自身所在的 `main` 一起 `display:none`；手機抽屜及綁定 dialog 亦有 `no-print`，不會造成空白頁。動效支援 `prefers-reduced-motion`，主要觸控目標至少 44px。
