# PRD — M06-pos（門店 POS 銷售、原子雙帳本與退貨閉環）

> 批次：批次 5a（8 SP，與 M09 可平行）｜ 對應 Surface：`pos-terminal`（DoD-Lite）
> 覆蓋項目：`M00-US-005` ｜ 術語基準：[docs/glossary_list.md](../glossary_list.md)

## 1. 模組目標與邊界

為門店前線店員提供高速觸控／掃碼收銀體驗（`pos-terminal` 平板外殼），作為交易編排者於單一資料庫原子交易內同步驅動 `M04-inventory`（Stock Ledger 扣減／回沖）與 `M05-accounting`（Double-Entry Journal 自動借貸過帳），並以 `Idempotency-Key` 徹底杜絕網路重試導致的重複開單、重複扣庫存與重複記帳。

## 2. 功能需求（FR 清單）

- **FR-01（掃碼加購、動態 POS 屬性呈現、行動端購物車與定點十進位計價）**：店員可掃描條碼或於無限捲動（Infinite-Scrolling）商品網格快速加入商品（即時呈現 `showInPos` 自定義欄位標籤與加入購物車回饋動效；手機版採底部懸浮購物車條＋抽屜展開）、選擇客戶（顯示客戶 `showInPos` 屬性備註）、調整數量與套用定額／百分比折扣，所有小計、折扣與總額全程使用精確十進位運算（零浮點誤差）。
- **FR-02（原子性結帳：訂單 ＋ FIFO 扣庫存 ＋ 收入＆COGS 複式過帳 ＋ 收據）**：選擇付款方式並附帶 `Idempotency-Key` 提交結帳，單一原子交易同步建立銷售單、依 FIFO 扣減出庫 Stock Ledger、於同一借貸平衡分錄寫入收入（Debit 現金 `1001`／銀行 `1002`／應收 `1101` 並強制標注客戶往來對象，Credit `4001`）與銷貨成本（Debit `5101 COGS`、Credit `1201 存貨資產`），並輸出含 FIFO 成本拆解之可列印收據；重送相同 `Idempotency-Key` 必回傳原訂單。
- **FR-03（歷史銷售單查詢與全額／部分退貨回沖）**：具退貨權限人員可於無限捲動歷史訂單列表選擇已完成訂單執行全額或部分數量退貨（禁超退），單一原子交易寫入退貨單、還原 FIFO 批次入庫流水與同步沖回收入及 COGS 分錄（保留原客戶 AR 往來對象）。
- **FR-04（領域事件發布）**：結帳與退貨交易提交同時透過 Transactional Outbox 寫入 `order.completed` 與 `order.refunded` 事件供插件系統非同步派送。
- **FR-05（當日結帳總結：收入、FIFO COGS 與毛利彙總）**：於 POS Terminal 提供當日結帳總結頁（`/p/summary`），即時以定點十進位彙總當日總銷售額、折扣額、退貨額、淨收入、當日 FIFO 銷貨成本（COGS）、當日毛利、成交／退貨筆數與按付款方式（現金 1001／銀行刷卡 1002／應收 1101）實收拆分，與當日 Double-Entry Journal 100% 吻合並支援列印日結單（明細表採無限捲動分頁）。

## 3. 驗收條件（AC）

- 詳見 [M00-US-005 AC](../ac/M00-US-005.md)（AC-1 至 AC-5 ＋ DoD）。

## 4. 依賴關係

- **前置依賴**：`M03-catalog`、`M04-inventory`（`M00-US-004`）、`M05-accounting`（`M00-US-010`）。
- **下游依賴本模組**：`M07-plugins`（訂閱 `order.completed`／`order.refunded`）。

## 5. 強制追溯矩陣

| FR | User Story | Surface | 畫面路由 | Demo 步驟 | 狀態 |
| --- | --- | --- | --- | --- | --- |
| FR-01 掃碼加購與定點十進位計價 | M00-US-005 | pos-terminal | /p/register | step-5 | ✅ 已原型 |
| FR-02 冪等原子結帳（雙帳本＋收據列印） | M00-US-005 | pos-terminal | /p/register | step-5 | ✅ 已原型 |
| FR-03 銷售退貨與雙帳本回沖 | M00-US-005 | pos-terminal | /p/returns | — | ✅ 已原型 |
| FR-04 結帳／退貨事件寫入 Outbox | M00-US-005 | pos-terminal | /p/register | step-5 | ✅ 已原型 |
| FR-05 當日結帳總結（收入、COGS 與毛利彙總） | M00-US-005 | pos-terminal | /p/summary | — | ✅ 已原型 |
