# PRD — M02-identity（認證與門店／倉庫 RBAC）

> 批次：批次 2（8 SP）｜ 對應 Surface：`web-admin`（DoD-Lite）
> 覆蓋項目：`M00-US-002` ｜ 術語基準：[docs/glossary_list.md](../glossary_list.md)

## 1. 模組目標與邊界

提供 Open LemonTree 開源核心（CE）的員工帳號認證、基於角色的存取控制（RBAC）與門店／倉庫資料範圍隔離，並在認證層預留抽象介面供 EE 企業版 SSO（OIDC／LDAP）免改核心接入。

## 2. 功能需求（FR 清單）

- **FR-01（員工帳密認證與工作階段管理）**：支援 Argon2id 雜湊驗證登入、簽發帶過期時間與刷新機制之 Access Token；錯誤密碼或停用帳號回傳 HTTP 401。
- **FR-02（角色 RBAC 權限矩陣 CRUD 與中介層攔截）**：管理員可新增、編輯、刪除角色並透過分組權限矩陣勾選模組動作權限碼（涵蓋商品、倉存、採購、會計、POS、插件與運維）；系統內建保護超級管理員且未授權請求於統一中介層回傳 HTTP 403。
- **FR-03（門店與倉庫主檔 CRUD 及資料 Scope 隔離）**：提供門店（含預設綁定倉庫）與倉庫（含按倉負庫存政策）完整 CRUD；每個員工帳號可透過勾選方式指派授權門店與倉庫 Scope，列表查詢自動過濾僅顯示授權範圍資料，跨範圍寫入一律拒絕（HTTP 403）。
- **FR-04（EE SSO 外部認證提供者抽象掛載點）**：於身份層定義外部 Auth Provider Trait／設定檢視，支援 CE 預設本機認證與 EE 掛載 OIDC／LDAP Provider 映射本機角色。

## 3. 驗收條件（AC）

- 詳見 [M00-US-002 AC](../ac/M00-US-002.md)（AC-1 至 AC-5 ＋ DoD）。

## 4. 依賴關係

- **前置依賴**：`M01-foundation`（`M00-US-001`）。
- **下游依賴本模組**：`M03-catalog`、`M05-accounting`、`M08-enterprise`。

## 5. 強制追溯矩陣

| FR | User Story | Surface | 畫面路由 | Demo 步驟 | 狀態 |
| --- | --- | --- | --- | --- | --- |
| FR-01 員工登入與工作階段管理 | M00-US-002 | web-admin | /w/identity | step-2 | ✅ 已原型 |
| FR-02 角色 RBAC 權限碼控管 | M00-US-002 | web-admin | /w/identity | step-2 | ✅ 已原型 |
| FR-03 門店／倉庫 Scope 隔離 | M00-US-002 | web-admin | /w/identity | step-2 | ✅ 已原型 |
| FR-04 EE SSO 認證掛載設定檢視 | M00-US-002 | web-admin | /w/identity | — | ✅ 已原型 |
