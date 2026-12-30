# PRD — M05-accounting（會計複式分錄記帳基礎引擎）

> 批次：批次 3b（8 SP，與 M03 可平行）｜ 對應 Surface：`web-admin`（DoD-Lite）
> 覆蓋項目：`M00-US-010` ｜ 術語基準：[docs/glossary_list.md](../glossary_list.md)

## 1. 模組目標與邊界

承傳舊版 `~/www/lemontree` 以複式分錄帳維持長期帳務穩健的核心設計，建立與 Stock Ledger 並列之「金流」唯一事實來源（**Double-Entry Journal**），納入開源社群版（CE）核心：提供預設與自訂 **Chart of Accounts**、強制借貸平衡之不可變分錄過帳、**Reversing Entry** 紅沖更正、**Trial Balance** 試算表核對，以及受權限保護的插件記帳 API。法定報稅、固定資產折舊與複雜多期月結報表列為後期／EE，不屬本模組範圍。

## 2. 功能需求（FR 清單）

- **FR-01（Chart of Accounts 預設與自訂科目管理）**：初始化預置五大類基礎科目（資產：`1001` 現金、`1002` 銀行／電子支付、`1101` 應收帳款、`1201` 存貨資產；負債：`2001` 應付帳款；權益：`3001` 業主權益；收入：`4001` 銷售收入、`4002` 銷售退貨與折讓；費用：`5001` 營運費用、`5101` 銷貨成本 COGS），支援新增唯一代碼子科目，已過帳科目僅可停用不可物理刪除。
- **FR-02（不可變複式分錄過帳、強制借貸平衡與往來對象標注）**：接收內部模組（POS、採購）、手工記帳或插件 API（具 `accounting:post` Scope）提交之分錄（附 `Idempotency-Key`、基準幣種與預留 `orig_currency`/`exchange_rate` 欄位）；凡涉及 `1101 應收帳款` 必標注客戶、`2001 應付帳款` 必標注供應商；驗證至少 2 行且定點十進位 `Σ Debit == Σ Credit`，單一交易原子寫入不可變 `Posted` 分錄；借貸不平或缺往來對象回傳 HTTP 422。
- **FR-03（已過帳禁改與 Reversing Entry 紅沖）**：嚴禁修改或刪除已過帳分錄（回傳 HTTP 405／409）；提供一鍵發起紅沖／反分錄，自動生成借貸方向互換且保留原往來對象之新分錄，並防止重複紅沖。
- **FR-04（科目明細帳與 Trial Balance 試算表 — AR／AP 按客戶與供應商分拆）**：支援按日期區間檢視各科目借貸發生額與期末餘額，其中 `1101 應收帳款` 依個別客戶、`2001 應付帳款` 依個別供應商分別列示往來餘額（Sub-ledger），且全帳總借方必等於總貸方。

## 3. 驗收條件（AC）

- 詳見 [M00-US-010 AC](../ac/M00-US-010.md)（AC-1 至 AC-4 ＋ DoD）。

## 4. 依賴關係

- **前置依賴**：`M02-identity`（`M00-US-002`）。
- **下游依賴本模組**：`M06-pos`（銷售與退貨自動過帳收入、AR 客戶往來與 FIFO COGS）、`M09-purchasing`（採購收退自動過帳 `1201`/`2001` 供應商往來）、`M07-plugins`（行業插件透過 Scoped Posting API 記帳）。

## 5. 強制追溯矩陣

| FR | User Story | Surface | 畫面路由 | Demo 步驟 | 狀態 |
| --- | --- | --- | --- | --- | --- |
| FR-01 Chart of Accounts 科目表管理 | M00-US-010 | web-admin | /w/accounting | step-6 | ✅ 已原型 |
| FR-02 不可變複式分錄過帳與借貸平衡檢查 | M00-US-010 | web-admin | /w/accounting | step-6 | ✅ 已原型 |
| FR-03 Reversing Entry 紅沖反分錄 | M00-US-010 | web-admin | /w/accounting | — | ✅ 已原型 |
| FR-04 Trial Balance 試算表總平衡核對 | M00-US-010 | web-admin | /w/accounting | step-6 | ✅ 已原型 |
