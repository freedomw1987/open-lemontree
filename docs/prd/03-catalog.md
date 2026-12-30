# PRD — M03-catalog（商品、客戶、Custom Fields 與匯入匯出）

> 批次：批次 3a（16 SP，與 M05 可平行）｜ 對應 Surface：`web-admin`（DoD-Lite）
> 覆蓋項目：`M00-US-003`、`M00-US-006`、`SPIKE-502` ｜ 術語基準：[docs/glossary_list.md](../glossary_list.md)

## 1. 模組目標與邊界

管理商品目錄、SKU／條碼與客戶主檔，並以動態 **Custom Fields（Schema ＋ PostgreSQL JSONB）**承載不同行業差異化屬性（如珠寶 GIA 證書、診所過敏史），免改核心資料表即可快速複製行業客戶；同時提供標準 CSV／JSON Dry-Run 驗證匯入與匯出。期初庫存匯入必須透過 `M04-inventory` 介面寫入 Stock Ledger。

## 2. 功能需求（FR 清單）

- **FR-01（商品、SKU、定價與條碼 CRUD）**：管理員建立與編輯商品（SKU、售價、基準幣種、單位、唯一條碼），支援 < 200ms 條碼精準檢索與重複 SKU／條碼衝突攔截（HTTP 409）。
- **FR-02（動態 Custom Fields Schema 註冊、CRUD 與動態渲染驗證）**：管理員可為商品或客戶新增／編輯／停用自定義欄位定義（掛載實體 `product`/`client`、5 種型別 `string`/`number`/`boolean`/`date`/`enum`＋枚舉選項、是否必填、預設值、可篩選 `filterable` 與 POS 顯示 `showInPos` 開關）；商品與客戶表單即時動態渲染並嚴格驗證，所有列表與 POS 畫面一律以人類可讀之「**欄位中文名稱: 值**」（`label: value`）格式顯示，勾選 `showInPos` 之欄位同步顯示於 POS Terminal。
- **FR-03（客戶主檔與軟刪除保護）**：管理客戶資料與行業自定義欄位；已關聯歷史訂單之商品或客戶僅允許軟刪除／停用，不可物理刪除。
- **FR-04（CSV／JSON 乾跑預覽與批次匯入匯出）**：上傳商品、客戶或期初庫存檔時先執行 Dry-Run 產出逐行錯誤清單；確認後批次寫入（期初庫存呼叫 `M04` 建立 `opening_balance` 流水），並支援 UTF-8 雙向匯出。
- **FR-05（舊版 `lemontree` MySQL 遷移評估 Spike）**：盤點舊版核心資料表（含 `product`、`client`、`stock_entry`、`account`、`general_ledger`）與新 Schema 映射，產出企業付費遷移服務評估報告。

## 3. 驗收條件（AC）

- 詳見 [M00-US-003 AC](../ac/M00-US-003.md)、[M00-US-006 AC](../ac/M00-US-006.md) 與 `SPIKE-502` DoD。

## 4. 依賴關係

- **前置依賴**：`M02-identity`（`M00-US-002`）；註：`M00-US-006` 期初庫存寫入於 `M04-inventory` 完成後整合閉環。
- **下游依賴本模組**：`M04-inventory`、`M06-pos`、`M07-plugins`。

## 5. 強制追溯矩陣

| FR | User Story | Surface | 畫面路由 | Demo 步驟 | 狀態 |
| --- | --- | --- | --- | --- | --- |
| FR-01 商品、SKU 與條碼管理 | M00-US-003 | web-admin | /w/catalog | step-3 | ✅ 已原型 |
| FR-02 動態 Custom Fields Schema 引擎 | M00-US-003 | web-admin | /w/catalog | step-3 | ✅ 已原型 |
| FR-03 客戶主檔與軟刪除保護 | M00-US-003 | web-admin | /w/catalog | — | ✅ 已原型 |
| FR-04 標準 CSV／JSON Dry-Run 匯入匯出 | M00-US-006 | web-admin | /w/import-export | — | ✅ 已原型 |
| FR-05 舊版 MySQL 映射評估報告 | SPIKE-502 | web-admin | /w/import-export | — | ✅ 已原型 |
