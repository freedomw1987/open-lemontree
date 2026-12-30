# Contributing to Open LemonTree

歡迎修正錯誤、改善文件、補測試及提出新功能。參與前請閱讀 [Code of Conduct](CODE_OF_CONDUCT.md)；CE 貢獻的授權邊界見 [LICENSE](LICENSE)。

## 1. 先對齊需求

- 功能或跨模組改動：先開 issue 說明問題、建議方案、驗收條件與相容性影響，避免重複工作。
- 小型錯誤修正、測試及文件：可直接建立 PR。
- 需求、模組與 Surface 邊界以 [docs/backlog.md](docs/backlog.md) 及 [docs/system-design.md](docs/system-design.md) 為準。
- **安全漏洞不要開公開 issue**：請依 [SECURITY.md](SECURITY.md) 私下通報。

## 2. 開發環境

| 工具 | 要求 | 依據 |
| --- | --- | --- |
| Rust | stable；MSRV **1.80**，另需 `rustfmt` 與 `clippy` | `Cargo.toml`、CI 使用 stable |
| Node.js / npm | **Node.js 22.18+** | `web-admin/package.json` engines、CI `22.18` |
| PostgreSQL | **16+** | CI 使用 `postgres:16-alpine`；整合測試需要真資料庫 |
| Docker（可選） | Docker 24+ 與 Compose v2 | 本機資料庫及自託管驗證 |

```bash
git clone https://github.com/freedomw1987/open-lemontree.git
cd open-lemontree
rustup component add rustfmt clippy
cargo build --workspace
(cd web-admin && npm ci)
(cd infra/aws-cdk && npm ci)
```

不要提交 `.env`、秘密、Build artifacts 或 dependency 目錄。自託管設定見 [5 分鐘 Docker 指南](guides/self-host-5min.md)。

## 3. 測試資料庫

`cargo test --workspace` 的整合測試需要真 PostgreSQL，並讀取 `TEST_DATABASE_URL`。CI 的資料庫帳號／密碼／庫名均為 `lemon`；本機請使用你可安全重建的測試庫，不要指向生產資料庫。

```bash
export TEST_DATABASE_URL='postgres://lemon:lemon@127.0.0.1:5432/lemon'
```

如本機 port 或密碼不同，請相應修改 URL。資料庫準備及 port 對應可參考 `.env.example` 與 [Docker 自託管指南](guides/self-host-5min.md)。

其中 shell provisioning 測試在未設 `CI`／`LT_PROVISION_PG_TARGET` 時會使用 Compose。若測試庫是獨立 PostgreSQL，請設定 `LT_PROVISION_PG_TARGET=host:port`，並確保 `psql` 可用；本機沒有 `psql` 時可用 repo 的 `scripts/psql-direct-docker.sh` 作為 `LT_PROVISION_PSQL`。Docker Desktop 的 client container 要用 `host.docker.internal:<port>` 連到 host-published port，而不是 container 內的 `127.0.0.1`。CI 已提供 `CI=1` 與 PostgreSQL service。

## 4. PR 前檢查

以下 Rust 三項、Web `typecheck`／`lint`／`test`，以及 CDK `synth`／`test` 與 [.github/workflows/ci.yml](.github/workflows/ci.yml) 對齊。`npm run build`、CDK 的 `npx tsc --noEmit` 及 `shellcheck` 是額外建議的本機檢查，目前 CI 沒有執行這三項。請在 repo 根目錄執行 Rust 檢查：

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Web Admin：

```bash
cd web-admin
npm run typecheck
npm run lint
npm test
npm run build
cd ..
```

如改動 `infra/aws-cdk/`，另跑：

```bash
cd infra/aws-cdk
npx tsc --noEmit
npx cdk synth --quiet
CI=1 npm test -- --watchAll=false
shellcheck scripts/verify-deploy.sh
cd ../..
```

若修改 API 路由或型別，亦須重新生成並驗證 OpenAPI：

```bash
cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json
npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json
```

不要以關閉 lint、刪測試或跳過失敗整合測試換取「綠燈」。本機環境限制或既有失敗應在 PR 如實列出。

## 5. 分支、Commit 與 PR

1. 從最新 `main` 建立小型主題分支，建議 `fix/<topic>`、`feat/<topic>` 或 `docs/<topic>`。
2. 每個 commit 保持可審查；commit subject 用簡短祈使句，建議 `<area>: <change>`，例如 `docs: add self-hosting guide`，並在內文連結相關 story／issue。這是本指南建議格式，並非宣稱舊歷史已有統一規範。
3. 每個 commit 必須帶 DCO sign-off（下一節）。
4. 推送前同步最新 `main`，解決衝突並重跑相關檢查。
5. PR 說明包括：改動目的、需求連結、測試證據、資料庫 migration／API 相容性、部署或文件影響，以及未驗證項目。
6. 保持 PR 聚焦；回應 review 時追加修正並說明處理位置。合并前必須通過 CI 與維護者審核。

## 6. Developer Certificate of Origin（DCO）

本專案採用 **Developer Certificate of Origin 1.1**，不使用額外 CLA。每個 commit 都以 `git commit -s` 加上 `Signed-off-by`，表示你有權提交該貢獻並同意按專案授權提供：

```bash
git add <files>
git commit -s -m "docs: describe your change"
```

請先在 Git 設定真實或可合理識別你的名稱及電郵：

```bash
git config user.name "Your Name"
git config user.email "you@example.com"
```

`-s` 只加 sign-off，不是 GPG 簽章，也不代表 maintainer approval。DCO 1.1 原文見 <https://developercertificate.org/>。貢獻中的 CE 內容依 [LICENSE](LICENSE) 的 Apache-2.0 條款提交；個別檔案另有授權聲明時以該聲明為準。

## 7. 代碼與文件約定

- 遵循現有模組邊界；業務交易不可繞過庫存／會計介面直接改帳。
- 新行為先補可重現測試；整合測試使用獨立、可清理的測試資料。
- Rust 遵守 `unsafe_code = "forbid"`，Clippy warnings 視為失敗。
- 文件中的相對連結、環境變數、port 與指令必須對照實際檔案；需要 AWS 或外部服務而未實測的步驟要明確標示。
- 不要提交秘密。誤提交時立即輪換，並依 [SECURITY.md](SECURITY.md) 聯絡維護者處理可能的安全影響。
