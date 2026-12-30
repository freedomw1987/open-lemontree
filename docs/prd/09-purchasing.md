# PRD — M09-purchasing（供應商、入貨單與入貨退貨）

> 批次：批次 5b（8 SP，依賴 M04 + M05，與 M06 可平行）｜ 對應 Surface：`web-admin`（DoD-Lite）
> 覆蓋項目：`M00-US-011` ｜ 術語基準：[docs/glossary_list.md](../glossary_list.md)

## 1. 模組目標與邊界

承傳舊版 `~/www/lemontree` 的採購與成本入帳閉環，為 `web-admin` 提供完整的供應商（Supplier）主檔管理、入貨單（Purchase Order）收貨與入貨退貨（Purchase Return）流程；每次入貨收貨與退貨皆於單一原子交易內同步編排 `M04-inventory`（寫入 Stock Ledger ＋ 建立／扣減 FIFO Cost Layer）與 `M05-accounting`（自動過帳 `1201 存貨資產` 與 `2001 應付帳款`／資金科目），確保「存貨總估值」與會計帳面 100% 吻合。

## 2. 功能需求（FR 清單）

- **FR-01（供應商主數據 CRUD）**：提供供應商新增、編輯、軟刪除停用／恢復，附關鍵字與狀態 Filter 及 Pagination；已關聯入貨單之供應商禁止物理刪除。
- **FR-02（多商品入貨單收貨：原子入庫 ＋ FIFO 批次層 ＋ 複式過帳）**：選擇供應商、目標倉庫、付款方式（應付帳款 `2001`／銀行 `1002`／現金 `1001`）並於同一張入貨單動態新增／移除多項商品與各自數量及單位入貨成本 `unit_cost`，附 `Idempotency-Key` 確認收貨；原子寫入各商品 Stock Ledger（`+qty`）、建立對應倉庫之 FIFO 成本層，並合併過帳 `Debit 1201 存貨資產` / `Credit 2001 應付帳款`（強制標注供應商往來對象 Sub-ledger）或對應資金科目。
- **FR-03（入貨退貨單：防超退 ＋ FIFO 扣減 ＋ 會計沖回）**：對已收貨之入貨單發起退貨並二次確認，檢查倉庫庫存足夠且未重複退貨，原子寫入 Stock Ledger（`-qty`）、扣減 FIFO 成本層並過帳 `Debit 2001 應付帳款`（保留原供應商往來對象）或資金科目 / `Credit 1201 存貨資產`。
- **FR-04（入貨單列表篩選、分頁與雙帳本追溯）**：支援依單號、供應商、付款方式與狀態（`received`／`returned`）篩選與分頁，清楚展示每單總成本與關聯流水／分錄編號。

## 3. 驗收條件（AC）

- 詳見 [M00-US-011 AC](../ac/M00-US-011.md)（AC-1 至 AC-4 ＋ DoD）。

## 4. 依賴關係

- **前置依賴**：`M03-catalog`（商品）、`M04-inventory`（Stock Ledger ＋ FIFO Cost Layers）、`M05-accounting`（`1201`、`2001` 科目與記帳引擎）。
- **下游依賴本模組**：`M07-plugins`（可訂閱 `purchase.received`／`purchase.returned`）、`M08-enterprise`（Audit Log 留痕）。

## 5. 強制追溯矩陣

| FR | User Story | Surface | 畫面路由 | Demo 步驟 | 狀態 |
| --- | --- | --- | --- | --- | --- |
| FR-01 供應商主數據 CRUD | M00-US-011 | web-admin | /w/purchasing | — | ✅ 已原型 |
| FR-02 入貨單收貨（FIFO＋雙帳本過帳） | M00-US-011 | web-admin | /w/purchasing | — | ✅ 已原型 |
| FR-03 入貨退貨與 FIFO／會計沖回 | M00-US-011 | web-admin | /w/purchasing | — | ✅ 已原型 |
| FR-04 入貨單篩選、分頁與對帳追溯 | M00-US-011 | web-admin | /w/purchasing | — | ✅ 已原型 |
