# Open LemonTree — UX/UI 設計與 Design System（DESIGN.md）

> 專案：Open LemonTree（Rust 開源通用 ERP 核心 ＋ Open Core 企業支援服務）
> 設計範圍：3 個 Surface（`web-admin`、`pos-terminal`、`ops-cli`）共用同一套 Design Tokens 與單一 Mock Store；DoD 深度：全部 `DoD-Lite`（主流程清晰無死路，異常與空狀態規格於本檔明載供開發期依循）。
> 術語基準：嚴格遵循 [docs/glossary_list.md](glossary_list.md)。

---

## 1. 品牌視覺語言與設計原則

- **視覺調性**：「清晰帳本、極速收銀、工程可信」—— 結合檸檬樹清新的品牌綠（Lemon Emerald）與嚴謹財務／開發者工具的高對比中性灰（Slate），突出數字可讀性（等寬數字 `tabular-nums`）與操作邊界（CE 綠／EE 琥珀／警示紅）。
- **核心設計原則**：
  1. **帳實一眼可核對**：庫存數量（Stock Ledger）、借貸金額（Double-Entry Journal）與試算表合計全部採用 `tabular-nums` 右對齊顯示，正負／借貸方向以色標＋符號明確區分。
  2. **跨 Surface 同一套語言**：無論桌面後台（`web-admin`）、平板收銀（`pos-terminal`）或運維終端（`ops-cli`），皆引用同一份 CSS Design Tokens，確保品牌一致。
  3. **觸控與鍵盤雙優化**：`pos-terminal` 按鈕最小點擊高度 `44px` 並支援條碼槍焦點快捷輸入；`web-admin` 列表與表單支援桌面高資訊密度瀏覽。
  4. **Open Core 邊界透明**：EE 功能（如 Audit Log 匯出、SSO 設定、企業備份）以清晰的 `EE` Badge 標示，授權過期時只鎖 EE 入口、絕不干擾 CE 核心操作。

---

## 2. Design Tokens（唯一視覺真相源，Step 5 寫入 `src/index.css`）

### 2.1 色彩 Tokens（Colors）
| Token 名稱 | 實際色值 | 用途說明 |
| --- | --- | --- |
| `--color-bg-canvas` | `#F4F7F6` | 頁面主背景（護眼低眩光淺灰綠白） |
| `--color-bg-surface` | `#FFFFFF` | 卡片、表格、對話框表面背景 |
| `--color-bg-subtle` | `#EDF2F0` | 次要區塊、表頭、輸入底色 |
| `--color-bg-terminal` | `#0F172A` | `ops-cli` 終端視窗背景 |
| `--color-text-primary` | `#0F172A` | 主要標題與內文（對比度 > 15:1） |
| `--color-text-secondary` | `#334155` | 次要說明文字、表頭欄位（WCAG AA ≥ 7:1，高齡友善高對比） |
| `--color-text-muted` | `#64748B` | 佔位符與輔助標記（仍維持清晰可辨） |
| `--color-text-terminal` | `#E2E8F0` | 終端主輸出文字 |
| `--color-border-default` | `#DCE4E1` | 卡片與表格分隔線 |
| `--color-brand-primary` | `#059669` | 品牌主色（Lemon Emerald，主 CTA、CE 狀態） |
| `--color-brand-primary-hover` | `#047857` | 主 CTA Hover 狀態 |
| `--color-brand-soft` | `#ECFDF5` | 主色淺底（選中導航、成功強調） |
| `--color-brand-ring` | `rgba(5, 150, 105, 0.22)` | 聚焦環與互動高亮光暈 |
| `--color-accent-ee` | `#B45309` | EE 企業版識別色（高對比 Amber） |
| `--color-accent-ee-soft` | `#FEF3C7` | EE 徽章淺底 |
| `--color-semantic-success` | `#15803D` | 成功、入庫 `+`、借貸平衡、`/health` 200 |
| `--color-semantic-warning` | `#C2410C` | 負庫存告警、授權即將到期、重試中 |
| `--color-semantic-danger` | `#DC2626` | 錯誤、出庫 `-`、紅沖、借貸不平、越權拒絕 |
| `--color-semantic-info` | `#1D4ED8` | 資訊提示、Webhook 派送中、Debit 借方標記 |

### 2.2 字體與排版 Tokens（Typography）
| Token 名稱 | 實際數值 | 用途 |
| --- | --- | --- |
| `--font-sans` | `"Inter", "PingFang TC", "Noto Sans TC", "Microsoft JhengHei", system-ui, sans-serif` | 全站 UI 預設字體 |
| `--font-mono` | `"JetBrains Mono", "SFMono-Regular", Menlo, monospace` | SKU、條碼、金額、`Idempotency-Key`、`ops-cli` 輸出 |
| `--text-page-title` | `1.5rem` (24px) / `line-height: 2rem` / `font-weight: 700` | 頁面主標題 |
| `--text-section-title` | `1.125rem` (18px) / `line-height: 1.75rem` / `font-weight: 600` | 區塊與卡片標題 |
| `--text-body` | `0.875rem` (14px) / `line-height: 1.5rem` / `font-weight: 400` | 標準表單與表格內容 |
| `--text-caption` | `0.75rem` (12px) / `line-height: 1rem` / `font-weight: 500` | Badge、時間戳、輔助提示 |
| `--text-kpi` | `1.75rem` (28px) / `line-height: 2.25rem` / `font-weight: 700` | KPI 數字（強制 `font-variant-numeric: tabular-nums`） |

#### 2.2.1 可調字體級距（企業與高齡友善閱讀控制）
- 頂欄常駐一鍵字級切換器（`標準` / `大字` / `特大`），透過根節點 `html[data-font-scale]` 等比縮放全站 `rem` 字體與間距並持久化於使用者偏好：
  - **標準（`normal`，⭐ 預設）**：`17.5px` root（高可讀性舒適基準，兼顧一般與熟齡員工長時間閱讀不費力）
  - **大字（`large`）**：`19.5px` root（清晰大字模式，適合 POS 櫃檯與熟齡使用者）
  - **特大（`xlarge`）**：`21.5px` root（高齡友善極致放大閱讀）
- 行高統一採 `1.6`，表格儲存格具舒適內距（表頭 `0.75rem`、內容 `0.85rem`）與淺綠 Hover 導引，相鄰可點按按鈕間距 ≥ `8px`（`gap-2`），表單輸入框與主要按鈕最小高度 `40px–48px`（POS ≥ `44px–48px`），並尊重 `prefers-reduced-motion`。

### 2.3 間距、圓角與陰影 Tokens（Spacing / Radius / Shadow）
| Token 名稱 | 實際數值 | 用途 |
| --- | --- | --- |
| `--space-xs` | `4px` (`0.25rem`) | 圖標與文字間距 |
| `--space-sm` | `8px` (`0.5rem`) | 緊湊元件間距 |
| `--space-md` | `16px` (`1rem`) | 卡片內邊距、表單欄距 |
| `--space-lg` | `24px` (`1.5rem`) | 頁面主區段間距 |
| `--space-xl` | `32px` (`2rem`) | 頁面外框留白 |
| `--radius-sm` | `8px` | 輸入框、按鈕、小標籤 |
| `--radius-md` | `12px` | 卡片、表格容器 |
| `--radius-lg` | `16px` | 對話框、平板 POS 外框、終端框 |
| `--shadow-card` | `0 2px 8px rgba(15, 23, 42, 0.045), 0 1px 2px rgba(15, 23, 42, 0.03)` | 一般卡片陰影 |
| `--shadow-card-hover` | `0 8px 20px rgba(15, 23, 42, 0.07), 0 2px 6px rgba(15, 23, 42, 0.04)` | 可互動卡片懸停陰影 |
| `--shadow-popover` | `0 12px 30px rgba(15, 23, 42, 0.14)` | 下拉選單、Dialog、Demo 路線面板 |

---

## 3. 系統 Surface Shell 規格與 RWD 策略

### 3.1 `web-admin`（桌面寬版管理後台）
- **結構**：
  - **左側 Sidebar（寬 `264px`，平板／手機 `< 1024px` 透過頂欄「選單」按鈕滑出 `Sheet` Drawer，確保行動端可達全部模組）**：Open LemonTree 品牌漸層標頭 ＋ 分組導航（基礎與權限／主數據、採購與倉存／會計帳本／插件與企業運維）。
  - **頂部 Topbar（高 `64px`）**：行動端選單鈕、字級切換器（`標準／大字／特大`）、角色快速切換器、CE／EE 授權徽章、**Surface 快速切換器**（`Web Admin`｜`POS`｜`CLI`）、Demo 路線按鈕。
  - **主內容區（Max-Width `1320px`，Padding `24px`）**：Bento 柔和陰影卡片、頁面標題＋動作列、高對比 KPI 摘要卡、寬鬆行高資料表。

### 3.2 `pos-terminal`（平板／觸控收銀終端 — `tablet-app` 外殼）
- **結構**：
  - **平板寬幅外殼（鎖定 `max-width: 1220px` 居中呈現收銀機質感；RWD `< 1024px` 手機／直屏模式改為單欄商品列表 ＋ 底部常駐懸浮購物車條，點擊後以 `Sheet` 抽屜滑出完整結帳購物車且內文採 `px-4 pt-3 pb-6` 舒適留白，避免購物車藏在頁面最底而不被察覺）**。
  - **頂部收銀狀態列與高對比觸控導航列（按鈕 `min-height: 44px`）**：門店名＋綁定倉庫名、切換「收銀結帳 `/p/register`」／「訂單與退貨 `/p/returns`」／「當日結帳總結 `/p/summary`（附今日淨收入即時徽章）」、Surface 快速切換器。
  - **主操作區（桌面／平板橫屏：左 `60%` 商品掃碼、顯示 `showInPos` 自定義欄位標籤與無限捲動網格 ＋ 右 `40%` 常駐購物車、客戶選擇與客戶 `showInPos` 備註提示、折扣、付款方式與大按鈕「收款結帳」`min-height: 48px`）**。
  - **加入購物車回饋動效**：點擊商品加入購物車時，商品卡浮現 `+1 加入購物車` 飛升提示（`animate-float-up`）並短暫高亮，同時購物車徽章／手機底部懸浮購物車條觸發彈跳（`animate-cart-bump`）動畫與件數總額即時刷新。
  - **結帳成功收據 Dialog**：展示訂單號、商品明細、定點金額、FIFO 銷貨成本（COGS）拆解、關聯出庫單與分錄編號，支援列印預覽樣式。

### 3.3 `ops-cli`（部署與插件運維終端 — `cli-terminal` 外殼）
- **結構**：
  - **頂部模式切換欄**：`Docker / AWS CDK 部署 (/c/deploy)` ｜ `示範插件 Webhook 監聽 (/c/plugin-runner)` ＋ Surface 切換器。
  - **左側快捷情境按鈕列（寬 `260px`）**：一鍵模擬 `docker compose up -d`、`cdk synth`、`cdk deploy --stage=prod`、`cdk destroy --stage=dev`、驗證最近一筆 POS Webhook HMAC 簽名。
  - **右側暗色終端輸出區（`--color-bg-terminal`）**：帶時間戳、Prompt（`open-lemontree$`）、彩色狀態碼（綠 `200 OK`／黃 `RETRY`／藍 `EVENT`）與可捲動日誌緩衝區。

---

## 4. 畫面地圖（Screen Map：Route → Module → Surface）

| 畫面路由（Hash Route） | 畫面名稱 | 歸屬 Module | 所屬 Surface | Demo 步驟 |
| --- | --- | --- | --- | --- |
| `/w/setup` | 系統初始化精靈與健康總覽 | M01-foundation | `web-admin` | — |
| `/w/identity` | 用戶、角色 RBAC 權限矩陣與門店／倉庫管理（4 分頁 CRUD） | M02-identity | `web-admin` | step-2 |
| `/w/catalog` | 商品目錄、條碼、客戶與動態 Custom Fields Schema 管理 | M03-catalog | `web-admin` | step-3 |
| `/w/import-export` | 標準 CSV／JSON 乾跑預覽與匯入匯出 | M03-catalog | `web-admin` | — |
| `/w/inventory` | 多倉庫存總覽、Stock Ledger、FIFO 成本層與跨倉調貨／盤點 | M04-inventory | `web-admin` | step-4 |
| `/w/purchasing` | 供應商 CRUD、多商品入貨單收貨（FIFO＋入帳）與入貨退貨 | M09-purchasing | `web-admin` | — |
| `/w/accounting` | Chart of Accounts、Double-Entry Journal（含往來對象）與 Trial Balance（AR/AP 分拆） | M05-accounting | `web-admin` | step-6 |
| `/w/plugins` | 插件 CRUD、Webhook 訂閱與死信重送 | M07-plugins | `web-admin` | — |
| `/w/enterprise` | Open Core（CE／EE）授權、Audit Log 與運維診斷 | M08-enterprise | `web-admin` | step-8 |
| `/p/register` | 門店 POS 掃碼開單、收款結帳（FIFO COGS）與列印收據 | M06-pos | `pos-terminal` | step-5 |
| `/p/returns` | POS 歷史銷售單與全額／部分退貨回沖 | M06-pos | `pos-terminal` | — |
| `/p/summary` | POS 當日結帳總結（銷售額、退貨、FIFO COGS、毛利與付款方式彙總） | M06-pos | `pos-terminal` | — |
| `/c/deploy` | Docker Compose 5 分鐘啟動與 AWS CDK 部署終端 | M01-foundation, M08-enterprise | `ops-cli` | step-1 |
| `/c/plugin-runner` | 參考行業示範插件（珠寶 GIA 檢核）Webhook 監聽終端 | M07-plugins | `ops-cli` | step-7 |

---

## 5. shadcn/ui 元件清單與互動規範

- **選用元件**：`Button`、`Card`、`Input`、`Table`、`Dialog`、`Tabs`、`Sheet`（Demo 路線面板與手機 Drawer）、`DropdownMenu`（門店／Surface 切換）、`Badge`（CE／EE／狀態碼）、`Avatar`。
- **一致性互動規則**：
  - **Dialog 與 Sheet 寬度／留白規範**：一般表單 `DialogContent` 基礎寬度 `sm:max-w-lg` ＋ 內距 `p-6`；複雜表單（商品／客戶含動態 Custom Fields、角色 RBAC 權限矩陣）採用 `sm:max-w-2xl`；多商品入貨單（Multi-item PO）採用 `sm:max-w-3xl` 確保多欄明細不擠壓。行動端 `SheetContent`（手機購物車抽屜、Demo 路線面板 `w-[92vw] sm:w-[440px]`）內文統一包覆 `px-4 pt-3 pb-6` 留白。
  - **Custom Fields 顯示規範**：商品、客戶列表與 POS Terminal 顯示自定義欄位一律採用「**欄位中文名稱: 值**」（`label: value`，如 `GIA 證書編號: GIA-24891022`），不直接裸露英文 `key`；空值自動隱藏不佔位。
  - 所有建立／修改表單提交前皆執行前端必填與格式檢查，並顯示明確中文提示（不可僅顯示「錯誤」）。
  - 危險或不可逆操作（停用商品／客戶／供應商／門店／倉庫、刪除角色、發起入貨退貨或紅沖 Reversing Entry、執行 `cdk destroy`）統一彈出二次確認 `Dialog`，確認按鈕置於右側並以 `--color-semantic-danger` 標示。
  - 所有操作完成一律顯示即時狀態回饋（頁頂橫幅／Toast 訊息並附可點選前往驗證的連結）。
- **空狀態與異常態規格（供開發期依循；DoD-Lite 原型保留主流程清晰，核心異常可於規則驗證點示範）**：
  - 零資料列表均顯示圖示＋一句引導語＋主建立 CTA（如「尚無商品，立即建立或匯入 CSV」）。
  - 業務規則攔截（負庫存、借貸不平、越權 403、EE 未授權 402）皆回傳具體原因與修正建議。

### 5.1 全站 DataTable 統一規範（`web-admin` ＋ `pos-terminal`）
- **必備篩選列（Filter Bar）**：所有資料表頂部統一配備「關鍵字即時搜尋框」＋「領域相關下拉 Filter」（例如角色、狀態、倉庫、方向、付款方式、會計五大類、Webhook 狀態等）＋「清除篩選」按鈕，篩選變更時自動重設載入區間。
- **分頁模式依載體適配**：
  - **`web-admin`（桌面後台）**：底部統一配備經典頁碼分頁（「顯示區間／總筆數」、「每頁 `5 / 10 / 20` 筆」、「上一頁／頁碼／下一頁」），方便財務與倉管精準查帳跳頁。
  - **`pos-terminal`（平板／手機收銀終端）**：商品列表、歷史訂單與退貨表、當日結帳明細一律採用 **Infinite-Scrolling Pagination（無限捲動分頁，透過 `IntersectionObserver` 捲動到底自動載入下一批）**，減少收銀員與手機端額外點擊翻頁按鈕。

### 5.2 `web-admin` 全模組 CRUD 呈現規範
- 每個管理實體（**員工帳號、角色 RBAC 權限矩陣、門店、倉庫、商品、客戶、Custom Field Schema、供應商、會計科目、外部插件**）列表均明確提供 **新增（Create）** 頂部主按鈕、每列右側 **編輯（Update）** 與 **停用／刪除（Soft Delete / Revoke，帶二次確認 Dialog）** 動作按鈕，確保管理員一眼感知完整後台管理能力；交易單據（多商品入貨單、跨倉調貨單）提供開單與沖銷／退貨流程；不可變帳本（Stock Ledger、FIFO Cost Layers、Double-Entry Journal、Audit Log）則明確標示「唯讀不可改」並僅提供「新增流水／發起紅沖」等合規入口。
