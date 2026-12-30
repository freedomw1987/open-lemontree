# Open LemonTree — AWS CDK（M00-US-009）

TypeScript AWS CDK v2 單組織部署範本。一次 `cdk deploy` 建立 stage 獨立嘅 VPC、兩個 ECS Fargate 服務（Rust API ＋ nginx Web）、私有 RDS PostgreSQL、HTTPS ALB、Secrets Manager 同 CloudWatch Logs；**唔會修改 Rust 業務碼，亦唔需要 AWS 專屬業務環境變數**。

> 本 repo 嘅 CI／本機驗證只涵蓋 synth、型別、Assertions 安全基線。真 AWS `deploy → /health 200 → destroy` 必須喺有憑證嘅帳戶按 [DEPLOY.md](DEPLOY.md) 驗收；未做實帳戶部署前唔應宣稱已驗證 live AWS。

## 架構

- **網絡**：`Public` 子網只放 ALB／NAT；ECS 放 `Application` private-with-egress；RDS 放 `Database` private-isolated，`PubliclyAccessible=false`。
- **入口**：ALB 只聽 443（HTTPS）同 80（301 redirect）；預設 target 係 Web:80，`/api/*`、`/api-docs/*`、`/docs*` 直行 API:8080。兩個 target group 都檢查 `/health`。
- **服務發現**：每個 stage 有獨立 Service Connect namespace；Web 映像內 nginx 原有 `api:8080` upstream 可以原樣運作，無需改映像。
- **密鑰**：RDS master password 同 JWT 由 Secrets Manager 產生；`DATABASE_URL`／`LT_MIGRATE_DATABASE_URL` 以 CloudFormation dynamic references 組成另一份 secret。Template、context、日誌同碼都無明文密碼。
- **部署**：ECS 預設滾動更新，circuit breaker 開啟自動 rollback；prod 每個服務 2 tasks、`minimumHealthyPercent=100`、`maximumHealthyPercent=200`。
- **隔離**：Stack 名 `OpenLemontree-<stage>`；cluster、service、RDS、Security Group、log group、secret、Service Connect namespace 全含 stage。S3 用 AWS 全球唯一生成名，唔跨環境共用。

## Stage Presets

| 設定 | `dev`（低成本單節點） | `staging`（可銷毀預演） | `prod`（高可用／企業 SLA 推薦） |
|---|---:|---:|---:|
| AZ / NAT | 2 / 1 | 2 / 1 | 最多 3 / 3（見下方說明） |
| API / Web desired tasks | 1 / 1 | 1 / 1 | 2 / 2 |
| API CPU / memory | 512 / 1024 MiB | 512 / 1024 MiB | 1024 / 2048 MiB |
| RDS | db.t3.micro、單 AZ | db.t3.micro、單 AZ | db.r6g.large、Multi-AZ |
| RDS encryption | false（只放非敏感測試資料） | false | **true** |
| Automated backups | 0 日 | 1 日 | **7 日** |
| RDS DeletionProtection | false | false | **true** |
| ALB deletion protection | false | false | **true** |
| RDS／secrets／logs／backup bucket removal | **DESTROY** | **DESTROY** | **RETAIN** |
| Optional backup bucket | auto-empty on destroy | auto-empty on destroy | versioned + RETAIN |

`dev`／`staging` 刻意可完整銷毀；唔可以放不可遺失資料。`prod` 要 destroy 前必須先由 operator 處理 RDS 同 ALB deletion protection 同 retained data，避免誤刪。Stack 使用 `CDK_DEFAULT_ACCOUNT`／`CDK_DEFAULT_REGION`（冇硬編碼）；environment-agnostic CI synth 嘅預設 AZ 數係 2，所以會見到 prod 2 AZ／2 NAT，真帳戶部署則可用最多 3 AZ／3 NAT。兩者都係 Multi-AZ 高可用，Assertions 會驗證實際 synth 產物而非假定 3 AZ。

## Docker Compose 環境變數契約

唯一真相係 repo 根目錄 `docker-compose.yml`、`.env.example`、`docker/api.Dockerfile`、`web-admin/Dockerfile`／`nginx.conf`。API container 注入嘅 key **完全相同**：

| Compose key | CDK 注入方式 |
|---|---|
| `DATABASE_URL` | Secrets Manager JSON field |
| `LT_MIGRATE_DATABASE_URL` | Secrets Manager JSON field；base Compose 同樣沿用 owner URL |
| `LT_JWT_SECRET` | 獨立 generated secret |
| `LT_BIND_ADDR` | 固定容器設定 `0.0.0.0:8080`（同 Dockerfile） |
| `LT_LOG_FORMAT` | `json`（同 Compose 預設） |
| `RUST_LOG` | `info`（同 Compose 預設） |

差異只有基礎設施表達方式，唔係第二套應用契約：

- Compose Postgres service 嘅 `POSTGRES_USER`／`POSTGRES_PASSWORD`／`POSTGRES_DB` → RDS username `lemon`、generated secret、`databaseName=lemon`；冇 PostgreSQL container，所以唔會假裝注入 API。
- `LT_APP_DB_PASSWORD` 只屬 Compose 明確 opt-in runtime-role override。CDK 對齊 **base Compose** owner runtime／migration URL，未自動 provision `lt_app`；因此唔會注入一個未經 provisioning 嘅角色而令首次啟動失敗。
- `API_HOST_PORT`／`WEB_HOST_PORT`／`POSTGRES_HOST_PORT` 係本機 port mapping，唔屬容器業務設定；AWS 分別由 ALB 443／8080／80 同私有 RDS 5432 表達。
- `TEST_DATABASE_URL` 只供本機測試，絕不注入部署。
- 可選 EE secret 以 `LT_EE_LICENSE` 注入；**此 key 待 M00-US-008 對齊**，而家只建立基礎設施掛載點，唔假稱 Rust 已消費佢。

## 專案結構

```text
infra/aws-cdk/
├── bin/app.ts                    # stage/context 入口
├── config/{dev,staging,prod}.ts  # 明確 presets
├── config/{environments,types}.ts
├── lib/open-lemontree-stack.ts
├── test/*.test.ts                # Jest + aws-cdk-lib/assertions
├── scripts/verify-deploy.sh      # 真 AWS Stack output → /health 200
├── cdk.context.example.json      # 無秘密嘅 context 範例
├── DEPLOY.md                     # bootstrap／deploy／diff／rolling／destroy
├── package.json + package-lock.json
└── cdk.json / tsconfig.json
```

## 本機／CI 驗證（無需 AWS 憑證）

```bash
cd infra/aws-cdk
npm ci
npx tsc --noEmit
npx cdk synth --quiet                 # 預設 dev
npx cdk synth -c stage=staging --quiet
npx cdk synth -c stage=prod --quiet
CI=1 npm test -- --watchAll=false
shellcheck scripts/verify-deploy.sh
```

`cdk.out/` 同 `node_modules/` 已 gitignore。Assertions 會親自驗私網 DB subnet、`PubliclyAccessible=false`、所有 SG ingress 無 public 5432、prod/dev 安全與刪除差異、443＋80 redirect、secret 無明文、Compose key 完全相等、stage 隔離、EE／S3 opt-in 同 Service Connect／日誌契約。

CDK CLI `2.1152.0` 同 `aws-cdk-lib` `2.279.0` 已精確鎖定，`cdk.json` 明確配置 109 個 feature-flag context keys（包括新版 secret usage／validation rules），避免升級時靜默改行為。非 prod 刻意唔加密嘅 RDS 會用 `aws:cdk:acknowledged-rules` 記錄 `W9008` 嘅豁免理由；呢個只豁免該已知低成本差異，Assertions 仍強制 prod encryption=true、dev／staging=false。default／dev／staging／prod synth 全部 **WARNING=0、unconfigured feature flags=0**。

## Context

可以複製範例做本地 `cdk.context.json`（已 gitignore），或者全部用 `-c key=value`：

| Key | 必填性 | 意思 |
|---|---|---|
| `stage` | 選填，預設 `dev` | `dev`／`staging`／`prod` |
| `domainName` | 真部署必填 | 對外 HTTPS FQDN；預設 `.example.invalid` 只供 synth |
| `databaseName` | 選填，預設 `lemon` | RDS database 名；同時用於應用 URL path，唔係由 secret JSON key 假裝提供 |
| `apiImageUri`／`webImageUri` | 真部署必填 | Full ECR URI 會保留原 account／region；支援 `repository:tag` 同 `repository@sha256:<digest>`，**digest 最推薦**；跨帳戶 pull 仍須對方 repo resource policy 授權 |
| `certificateArn` | 選填 | 匯入現有 ACM cert；未填就由 CDK 建立 DNS-validated cert |
| `hostedZoneId`＋`hostedZoneName` | 一鍵 DNS 必填（建議） | 同時自動完成 ACM DNS validation 同 ALB alias |
| `eeLicenseSecretArn` | 選填 | 匯入現有完整 Secret ARN；未填唔建立／唔注入 |
| `createBackupBucket` | 選填，預設 false | `true` 先建立企業備份 S3 並授權 API task role |

唔好將 license、密碼或 JWT 值寫入 context。部署命令、首次初始化同 rolling 手冊見 **[DEPLOY.md](DEPLOY.md)**。
