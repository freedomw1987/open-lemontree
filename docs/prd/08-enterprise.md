# PRD — M08-enterprise（Open Core 企業版邊界與 AWS CDK 雲端部署）

> 批次：批次 7（16 SP）｜ 對應 Surface：`web-admin`、`ops-cli`（DoD-Lite）
> 覆蓋項目：`M00-US-008`、`M00-US-009` ｜ 術語基準：[docs/glossary_list.md](../glossary_list.md)

## 1. 模組目標與邊界

落實 **Open Core（CE ＋ EE）** 商業與企業支援服務交付基礎：以 Ed25519 離線簽名 License 與 Feature Flag 劃清開源與企業能力邊界（過期優雅降級絕不鎖死 CE 核心），提供不可篡改 **Audit Log** 與去敏化運維診斷協助企業 SLA 交付，並提供 TypeScript **AWS CDK v2** 生產級雲端部署範本（`infra/aws-cdk`）。

## 2. 功能需求（FR 清單）

- **FR-01（CE／EE 離線 License 驗證與優雅降級）**：支援於私網無外網環境匯入 Ed25519 離線簽名 License Key 解鎖 EE 功能；無授權或授權過期時 EE 端點回傳 HTTP 402／403 並顯示續約提醒，而 CE 核心（商品、Stock Ledger、Double-Entry Journal、POS、標準插件框架）與歷史資料 100% 正常運作。
- **FR-02（不可篡改 Audit Log 查詢與合規匯出）**：EE 啟用時自動以 append-only 記錄關鍵操作（登入、權限變更、調價、盤點、POS 退貨、紅沖、插件註冊）前後快照，支援按操作人／時間／實體篩選與匯出，禁止任何 API 修改或刪除日誌。
- **FR-03（去敏化運維診斷與安全備份匯出）**：提供 `ops:read` 專用診斷介面（系統版本、授權狀態、DB 與 Outbox 佇列健康度、Webhook 失敗率、雙帳本核對摘要）與結構化備份觸發，嚴格過濾所有密碼與密鑰。
- **FR-04（AWS CDK v2 生產級雲端部署範本）**：於 `infra/aws-cdk` 定義 VPC（公私網分離）、ECS Fargate（Rust API ＋ Web 前端）、私網加密 RDS PostgreSQL、ALB／HTTPS、Secrets Manager、CloudWatch 及可選 EE License Secret 與備份 S3 Bucket；提供 `dev`／`prod` 參數預設、`cdk synth` 安全基線單元測試與 `cdk destroy` 清理能力。

## 3. 驗收條件（AC）

- 詳見 [M00-US-008 AC](../ac/M00-US-008.md) 與 [M00-US-009 AC](../ac/M00-US-009.md)（AC-1 至 AC-4 ＋ DoD）。

## 4. 依賴關係

- **前置依賴**：`M01-foundation`（共用容器映像與 `/health` 契約）、`M02-identity`（RBAC 與 SSO 抽象介面）、`M07-plugins`（插件事件與企業插件掛載）。
- **下游依賴本模組**：無（v1.0 最終企業交付收口批次）。

## 5. 強制追溯矩陣

| FR | User Story | Surface | 畫面路由 | Demo 步驟 | 狀態 |
| --- | --- | --- | --- | --- | --- |
| FR-01 Open Core CE／EE 授權與優雅降級 | M00-US-008 | web-admin | /w/enterprise | step-8 | ✅ 已原型 |
| FR-02 不可篡改 Audit Log 查詢與匯出 | M00-US-008 | web-admin | /w/enterprise | step-8 | ✅ 已原型 |
| FR-03 去敏化運維診斷與備份摘要 | M00-US-008 | web-admin | /w/enterprise | step-8 | ✅ 已原型 |
| FR-04 AWS CDK 雲端部署（synth/deploy/destroy） | M00-US-009 | ops-cli | /c/deploy | — | ✅ 已原型 |
