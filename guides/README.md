# Open LemonTree Guides

部署、插件與企業服務入口：

- [5 分鐘 Docker 自託管](self-host-5min.md)：以現有 Docker Compose 啟動 PostgreSQL、Rust API 與 Web Admin，完成首次初始化。
- [AWS CDK 部署](aws-cdk-deploy.md)：由本機 synth 到真 AWS 部署、健康驗證、升級與銷毀的入口指南。
- [非 Rust 開發者插件快速上手](plugin-quickstart.md)：Node.js 示範插件、Webhook HMAC、Scoped Token、死信重送與部署安全限制。
- [企業支援服務說明頁模板](enterprise-support.md)：SLA 佔位模板、CE／EE 邊界、官方插件定義、遷移服務與部署選項。

## TECH-402 範圍聲明

**TECH-402 全部完成**；交付分為 **TECH-402a** 與 **TECH-402b**：

- **TECH-402a（已交付）**：DoD-1 的 `LICENSE`／`CONTRIBUTING.md`／`SECURITY.md`／`CODE_OF_CONDUCT.md`，以及 DoD-2 的 **5 分鐘 Docker 自託管指南**與 **AWS CDK 部署指南**。
- **TECH-402b（已交付）**：DoD-2 的**非 Rust 開發者插件快速上手指南**，以及 DoD-3 的**企業支援服務說明頁模板**（SLA／官方行業插件／舊系統遷移／CE vs EE／企業部署）。

現行 `lt-server` 已啟動插件 dispatcher，核心 Webhook E2E 已真跑綠：原裝 `e2e.sh` EXIT 0，得到 `signature_verified=true`、`gia_status=valid` 及 `delivered|attempt_count=1`。插件指南保留核心驗收與可獨立驗證的 HMAC／Scoped Token 步驟，並如實記錄非同步派送、secret 權限與其他已知限制。

參與開發請先讀 [CONTRIBUTING.md](../CONTRIBUTING.md)。安全問題請依 [SECURITY.md](../SECURITY.md) 私下通報，不要放入公開部署 issue。
