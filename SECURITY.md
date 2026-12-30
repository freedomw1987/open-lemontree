# Security Policy

Open LemonTree 處理認證資料、庫存與會計帳本。請不要以公開 issue、討論區、螢幕截圖或概念驗證倉庫披露未修復漏洞，也不要在回報中放入真實客戶資料、密碼、JWT、私鑰或資料庫 dump。

## Supported Versions

專案目前仍是 `0.1.x` 開發階段，尚未承諾為歷史穩定 release 提供 backport。

| Version / branch | Security fixes |
| --- | --- |
| `main`（目前 `0.1.x` 開發線） | ✅ 接受回報並以修正為目標 |
| 較舊 commit、fork 與自行修改版本 | ❌ 不保證支援；請先確認問題可在最新 `main` 重現 |

## Private Reporting

首選渠道是 GitHub 的 **private vulnerability reporting / Security Advisory**：

1. 開啟本專案 GitHub repository 的 **Security → Advisories → Report a vulnerability**。
2. 提供受影響 commit、重現步驟、影響、建議修復，以及安全聯絡方式。
3. 等候私人 acknowledgement 後再交換概念驗證或敏感細節。

**聯絡佔位與限制**：維護者尚未公布安全電郵；請不要向任何未經此文件確認的地址寄送漏洞資料。如 repository 未啟用私人 Security Advisory 功能，維護者需要先啟用或在此文件補上另一條私人渠道；在此之前，公開 issue 只可用於請求建立私人聯絡，**不可包含漏洞細節**。

## Response Targets

以下是社群專案的回應目標，不是付費 SLA：

- **3 個工作天內**：確認收到回報。
- **7 個工作天內**：完成初步嚴重度與範圍判斷，或要求欠缺的資料。
- **確認漏洞後**：與回報者協調修復及披露時間；目標是不遲於確認後 90 日發布修復或可行的緩解措施。若需要更長時間，會在私人 advisory 說明原因與進度。

請給予維護者合理時間修復。公開披露應與維護者協調，並避免令使用者面對未有緩解措施的攻擊。

## Security-Sensitive Scope

以下範圍尤其需要審慎評估：

- **認證與 session**：Argon2id 密碼雜湊、JWT 簽名與時效、refresh token、登入及首次初始化鎖定。
- **授權與隔離**：RBAC、plugin scope、門店／倉庫 scope、跨組織資料邊界；目前架構是單組織獨立實例，若未來加入共享多租戶部署，多租戶隔離亦屬核心安全邊界。
- **帳本不變式**：Stock Ledger、FIFO cost layers、Double-Entry Journal 的借貸平衡、append-only 約束、紅沖、交易原子性與 `Idempotency-Key`。
- **秘密與部署**：`.env`、Secrets Manager、RDS 網絡隔離、least-privilege runtime role、TLS、日誌去敏化及備份存取。
- **插件與 Webhook**：現有 HMAC-SHA256／timestamp 簽名欄位與 Outbox；**計劃中（M00-US-007，尚未實作）**的指數退避重試、死信處理、Scoped Plugin API Token 與插件外部輸入驗證，落地後同屬安全審核範圍。

## Research Rules

- 只測試你擁有或獲明確授權的實例；使用合成資料。
- 不要進行阻斷服務、破壞資料、大量自動化掃描、社交工程或存取他人帳號／資料。
- 不要要求付款或禮物作為披露條件。本文件沒有承諾漏洞獎金。

## Configuration Issues and Questions

一般設定錯誤、依賴升級建議或不具可重現影響的最佳實踐問題，可使用一般貢獻流程。只有涉及可利用風險的問題才走上述私人渠道。
