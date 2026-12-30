# M00-US-009 需求錨點

> US: M00-US-009 | 建立: 2026-12-27 | 來源: 規劃階段需求訪談（dav-planner）

## 用戶原話（唯讀）

- R1: 「我想您部署方面，也支援在aws 部署的cdk」
- R2: 「雖然是項目是開源，但我可以做企業的支援服務，所以您在計劃中幫我考量這個部份」

## 澄清後驗收句

- R1: 提供標準化 AWS CDK（TypeScript v2）基礎架構程式碼（`infra/aws-cdk`），支援 `cdk synth` 與一鍵 `cdk deploy` 部署 Rust API、Web 前端、RDS PostgreSQL、ALB/HTTPS 與 Secrets Manager，且通過安全基線單元測試。
- R2: AWS CDK 範本支援 `dev` 與 `prod` 參數化配置（含私網資料庫加密、自動備份、可選 EE License Secret 與備份 S3 Bucket），直接強化企業自託管與企業支援服務交付效率。

## 變更歷史

| 日期 | 變更 | 原因 |
|------|------|------|
| 2026-12-27 | 初版建立（R1–R2） | 用戶補充 AWS CDK 雲端部署需求 |
