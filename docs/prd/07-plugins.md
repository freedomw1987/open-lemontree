# PRD — M07-plugins（開放插件框架、示範行業插件與開源治理）

> 批次：批次 6（11 SP）｜ 對應 Surface：`web-admin`、`ops-cli`（DoD-Lite）
> 覆蓋項目：`M00-US-007`、`TECH-402` ｜ 術語基準：[docs/glossary_list.md](../glossary_list.md)

## 1. 模組目標與邊界

解決舊系統「行業差異大、複製客戶慢」的核心痛點：透過版本化 Event Webhook（非同步簽名、指數退避重試、死信重送）與細粒度 Scoped Plugin API，讓外部 SI 與開源開發者可用任意語言（Node.js／Python／Go／Rust）擴展行業邏輯而無須修改核心；並隨倉附帶 1 個可實際運行的參考行業示範插件（如「珠寶 GIA 證書檢核」）與開源社群治理文件套件。

## 2. 功能需求（FR 清單）

- **FR-01（外部插件註冊、事件訂閱與 Scoped API Token 管理）**：管理員於後台註冊外部插件、設定 Webhook Endpoint URL、選擇訂閱事件（`order.completed`、`product.updated`、`stock.negative_alert` 等）、簽發與撤銷細粒度 Scoped API Token（含可選 `accounting:post`、`catalog:custom_fields:write`）及 HMAC Signing Secret。
- **FR-02（非同步 HMAC Webhook 派送、重試與死信重送）**：背景 Worker 消費 Outbox 派送帶 `X-LT-Signature` 與 `X-LT-Timestamp` 之 JSON Payload，失敗按指數退避重試且不阻塞核心交易，耗盡後記錄至死信清單供後台一鍵重送。
- **FR-03（參考行業示範插件「零修改核心」E2E 驗證）**：隨倉提供獨立運行之參考示範插件（珠寶 GIA 證書檢核），接收 `order.completed` 事件、驗證 HMAC 簽名並透過 Plugin API 查詢／標記商品 Custom Fields 證書狀態。
- **FR-04（開源治理與開發者文件套件）**：補齊 Apache-2.0（CE）與 EE 邊界聲明、`CONTRIBUTING.md`、`SECURITY.md`、5 分鐘啟動／AWS CDK 部署／插件開發指南與企業支援服務介紹範本。

## 3. 驗收條件（AC）

- 詳見 [M00-US-007 AC](../ac/M00-US-007.md)（AC-1 至 AC-4 ＋ DoD）與 `TECH-402` DoD。

## 4. 依賴關係

- **前置依賴**：`M03-catalog`（Custom Fields）、`M05-accounting`（插件記帳 API）、`M06-pos`（訂單事件）。
- **下游依賴本模組**：`M08-enterprise`（官方認證企業行業插件與 Audit Log 記錄插件註冊）。

## 5. 強制追溯矩陣

| FR | User Story | Surface | 畫面路由 | Demo 步驟 | 狀態 |
| --- | --- | --- | --- | --- | --- |
| FR-01 插件註冊、訂閱與 Scoped Token | M00-US-007 | web-admin | /w/plugins | — | ✅ 已原型 |
| FR-02 Webhook 投遞日誌、重試與死信重送 | M00-US-007 | web-admin | /w/plugins | — | ✅ 已原型 |
| FR-03 參考行業示範插件（零改核心驗證） | M00-US-007 | ops-cli | /c/plugin-runner | step-7 | ✅ 已原型 |
| FR-04 開源治理與插件開發文件套件 | TECH-402 | web-admin | /w/plugins | — | ✅ 已原型 |
