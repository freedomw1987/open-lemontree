# M00-US-009 — 實跑驗證與需求對照

> **後續修正**：獨立 review F1–F6 已處理；最新 30 tests、四 stage `WARNING=0` 及逐項證據以 [REMEDIATION.md](REMEDIATION.md) 為準。本檔保留第一輪 24 tests 嘅歷史紀錄。

日期：2026-12-28。範圍只有 `infra/aws-cdk/**` 及 `.github/workflows/ci.yml` 既有 `cdk-synth` job 新增 test step；Rust／Web／OpenAPI／docs 零改動。

## Gate 1–3

- **Gate 1 先紅**：`CI=1 npm test` → 3 suites failed；`TS2307 Cannot find module '../lib/open-lemontree-stack' / '../config/environments' / '../bin/app'`。其後實作並轉綠。
- **Gate 1 後綠**：`CI=1 npm test -- --watchAll=false --verbose` → **3 suites passed、24 tests passed、0 failed**。
- **Gate 2**：`npx tsc --noEmit` 無輸出／exit 0；`shellcheck scripts/verify-deploy.sh` 無輸出／exit 0；`bash -n` exit 0。
- **Gate 3 baseline／final**：Rust 修改前 `cargo test --workspace` exit 0／145 passed；修改後第二次 exit 0／145 passed／0 failed／0 ignored，**diff 0**。CDK 安全探針全部有具體 resource property 斷言，fake-green pattern scan 0 hits。
- 預算：`infra/aws-cdk npm ci` **1/2**；全量 `cargo test --workspace` **2/2**；冇指令超過 10 分鐘。

## 第 9 節指定證據

### 1. `npm ci`

```text
$ cd infra/aws-cdk && npm ci --no-audit --no-fund
npm warn deprecated inflight@1.0.6 ...
npm warn deprecated glob@7.2.3 ...
added 301 packages in 2s
```

`package-lock.json` 存在、lockfileVersion=3；實際 locked versions 包括 `aws-cdk-lib=2.279.0`、`aws-cdk=2.1152.0`。

### 2. `cdk synth` 與產物

```text
final_synth_default_exit=0 stderr_warnings=1
final_synth_prod_exit=0 stderr_warnings=0
final_synth_dev_exit=0 stderr_warnings=1
```

`dev` 唯一 warning 係刻意 `StorageEncrypted=false` 嘅 CDK `W9008`，README 已明示；prod 無 warning。三個指令全部 exit 0。

```text
$ ls -1 cdk.out/
OpenLemontree-dev.assets.json
OpenLemontree-dev.metadata.json
OpenLemontree-dev.template.json
OpenLemontree-prod.assets.json
OpenLemontree-prod.metadata.json
OpenLemontree-prod.template.json
asset.6dba3da2af96b69a187d689b326e5272b9abc8671c0427845a8bed243e02877d
cdk.out
manifest.json
tree.json
validation-report.json
```

`cdk.out` 已 gitignore、冇 commit。Python 實讀 template 並斷言 required resources 存在，兩個 template 實際 resource type key 清單：

```text
AWS::CDK::Metadata
AWS::CertificateManager::Certificate
AWS::EC2::EIP
AWS::EC2::InternetGateway
AWS::EC2::NatGateway
AWS::EC2::Route
AWS::EC2::RouteTable
AWS::EC2::SecurityGroup
AWS::EC2::SecurityGroupIngress
AWS::EC2::Subnet
AWS::EC2::SubnetRouteTableAssociation
AWS::EC2::VPC
AWS::EC2::VPCGatewayAttachment
AWS::ECS::Cluster
AWS::ECS::Service
AWS::ECS::TaskDefinition
AWS::ElasticLoadBalancingV2::Listener
AWS::ElasticLoadBalancingV2::ListenerRule
AWS::ElasticLoadBalancingV2::LoadBalancer
AWS::ElasticLoadBalancingV2::TargetGroup
AWS::IAM::Policy
AWS::IAM::Role
AWS::Logs::LogGroup
AWS::RDS::DBInstance
AWS::RDS::DBSubnetGroup
AWS::SecretsManager::Secret
AWS::SecretsManager::SecretTargetAttachment
AWS::ServiceDiscovery::PrivateDnsNamespace
```

Python 結尾：`TEMPLATE_ASSERTIONS=PASS`。

### 3. TypeScript／Shell syntax

```text
$ npx tsc --noEmit
(no output; exit 0)
$ shellcheck scripts/verify-deploy.sh
(no output; exit 0)
$ ./scripts/verify-deploy.sh
Usage: ./scripts/verify-deploy.sh <dev|staging|prod> [https-url]
Uses the OpenLemontree-<stage> HttpsUrl stack output when URL is omitted.
usage_guard_exit=2 (expected)
```

### 4. `npm test` 逐個 test

```text
PASS test/environment-contract.test.ts
✓ injects exactly the base Compose API environment keys, with secrets kept out of Environment
✓ keeps web free of invented AWS business configuration
✓ uses CloudWatch awslogs for both application containers
✓ keeps the nginx api:8080 upstream working through stage-isolated Service Connect
✓ uses ECS rolling updates with circuit-breaker rollback
✓ defines the dev topology and data-safety preset
✓ defines the staging topology and data-safety preset
✓ defines the prod topology and data-safety preset
✓ rejects an unknown stage instead of silently deploying dev settings

PASS test/infrastructure.test.ts
✓ creates VPC, two Fargate services, private RDS, ALB, secrets and CloudWatch logs
✓ places every RDS subnet in the non-public Database subnet tier
✓ allows no public ingress rule covering PostgreSQL port 5432
✓ uses an ECR image context without baking an AWS account or region into the template
✓ enables RDS encryption, backups, deletion protection and multi-AZ in prod
✓ disables dev backup and deletion protection and permits clean destruction
✓ runs two API and web tasks in prod and one low-cost task in dev
✓ serves only HTTPS plus an HTTP redirect and health-checks API and web
✓ contains generated or dynamically resolved secrets, never compose placeholder plaintext
✓ isolates stage stack names and every explicitly named shared-resource class
✓ marks non-production data resources Delete and production data resources Retain
✓ creates no EE license injection or backup bucket unless explicitly enabled
✓ injects an existing EE license secret and creates a hardened auto-emptying dev backup bucket when enabled
✓ uses an imported ACM certificate ARN without creating a replacement certificate

PASS test/app.test.ts
✓ synthesizes the default dev application without AWS credentials or account context

Test Suites: 3 passed, 3 total
Tests:       24 passed, 24 total
Snapshots:   0 total
npm_test_exit=0
```

### 5. prod／dev synth 差異

最終 `npx cdk synth -c stage=prod --quiet` 同 `-c stage=dev --quiet` 後，以 Python 直接讀取產物：

```text
dev:  StorageEncrypted=false, BackupRetentionPeriod=0,
      DeletionProtection=false, DeleteAutomatedBackups=true,
      MultiAZ=false, PubliclyAccessible=false,
      DeletionPolicy=Delete, UpdateReplacePolicy=Delete,
      ECS desired counts=[1,1], NAT=1
prod: StorageEncrypted=true, BackupRetentionPeriod=7,
      DeletionProtection=true, DeleteAutomatedBackups=false,
      MultiAZ=true, PubliclyAccessible=false,
      DeletionPolicy=Retain, UpdateReplacePolicy=Retain,
      ECS desired counts=[2,2], NAT=3
```

Stack 使用 `CDK_DEFAULT_ACCOUNT`／`CDK_DEFAULT_REGION`，無硬編碼帳戶／region；environment-agnostic synth 可能只呈現 2 AZ，真帳戶最終 synth 如上為 prod 3 NAT。兩者都 Multi-AZ。

### 6. 安全 SQL／JSON 掃描

對所有 `AWS::EC2::SecurityGroup` inline ingress 及 `AWS::EC2::SecurityGroup.Ingress` 逐一檢查 public CIDR ＋ port range：

```text
dev public_database_ingress_hits=[]
prod public_database_ingress_hits=[]
dev plaintext_hits=[]
prod plaintext_hits=[]
database_source_sg_rules: dev=1, prod=1
public ingress ports: [80,443] only (not database)
```

明文掃描目標：`replace-with-a-strong-database-password`、`replace-with-a-random-32-byte-secret`、`lemon:lemon@`、`POSTGRES_PASSWORD=`、`LT_JWT_SECRET=`，全部 0。RDS password 係 generated secret；DB URLs 係 CloudFormation `{{resolve:secretsmanager:...}}` dynamic references，JWT 係 64-char generated secret。

### 7. Rust 零回歸

```text
cargo fmt --all --check                  exit 0, no output
cargo clippy --workspace --all-targets -- -D warnings
Finished dev profile; 0 warnings/errors
cargo test --workspace                   exit 0
```

逐 non-empty binary（baseline → final，全部 0 failed／0 ignored）：

| Binary | Baseline | Final |
|---|---:|---:|
| lt-accounting `tests/domain.rs` | 3 | 3 |
| lt-api `tests/api.rs` | 5 | 5 |
| lt-api `tests/error_envelope.rs` | 3 | 3 |
| lt-api `tests/m00_us_001.rs` | 8 | 8 |
| lt-api `tests/m00_us_002.rs` | 9 | 9 |
| lt-api `tests/m00_us_003.rs` | 12 | 12 |
| lt-api `tests/m00_us_004.rs` | 18 | 18 |
| lt-api `tests/m00_us_006.rs` | 18 | 18 |
| lt-api `tests/m00_us_006_review_fixes.rs` | 1 | 1 |
| lt-api `tests/m00_us_010.rs` | 14 | 14 |
| lt-api `tests/m00_us_010_provisioning.rs` | 2 | 2 |
| lt-api `tests/m00_us_010_review_fixes.rs` | 10 | 10 |
| lt-api `tests/m00_us_010_shell_provisioning.rs` | 1 | 1 |
| lt-api `tests/server_startup.rs` | 3 | 3 |
| lt-catalog `tests/csv_io.rs` | 3 | 3 |
| lt-core `tests/core.rs` | 6 | 6 |
| lt-enterprise `tests/enterprise.rs` | 3 | 3 |
| lt-events `tests/events.rs` | 4 | 4 |
| lt-foundation `tests/auth.rs` | 4 | 4 |
| lt-foundation `tests/config.rs` | 8 | 8 |
| lt-foundation `tests/setup.rs` | 8 | 8 |
| lt-inventory unit | 2 | 2 |
| **TOTAL** | **145** | **145** |

`RUST_REGRESSION_DIFF=PASS`。其他 empty unit／doc-test targets 全部 exit 0。

### 8. AC／DoD 對照

| 條目 | 驗咗咩／點驗／實際輸出 | 判定／未驗證 |
|---|---|---|
| **AC-1** | default／prod／dev synth 全 exit 0；template Python required keys；2 Fargate services、VPC 三 subnet tiers、private RDS、HTTPS ALB、3 secrets、2 app log groups | **PASS（synth 層）** |
| **AC-2** | `DEPLOY.md` 有一條 `cdk deploy` 命令、ECR／bootstrap／Route53 prerequisites；Stack `HttpsUrl` output；`verify-deploy.sh` 查 output 並只接受 `/health` 200；首次初始化沿用 `#/w/setup` M00-US-001 | **實作齊；真 AWS deploy／200／首次初始化未驗證（無 AWS 憑證）** |
| **AC-3** | Assertions＋Python：prod encryption=true、backup=7、deletionProtection=true、private DB、public 5432=0；EE／S3 opt-in tests | **PASS（template 層）；live 未驗證** |
| **AC-4** | dev／staging DB Delete＋deleteAutomatedBackups、S3 autoDeleteObjects、secrets/logs Delete；prod Retain；stage 名隔離 tests | **PASS（template 層）；真 cdk destroy／其他 stage 隔離未驗證** |
| **DoD-1** | 標準 bin/lib/test/config、lockfile、context example、README、DEPLOY | **PASS** |
| **DoD-2** | 既有 `cdk-synth` job 新增 `CI=1 npm test -- --watchAll=false`；本機實跑 synth＋24 Assertions | **PASS（本機同指令）；GitHub hosted runner 未真跑** |
| **DoD-3** | Jest 直接 parse `docker-compose.yml`，API Environment＋Secrets key 集合完全相等；無 AWS 業務 env；敏感值全 Secrets Manager | **PASS** |
| **DoD-4** | dev／staging／prod 獨立 presets；低成本 1 task 對 prod 2 tasks／Multi-AZ／backup／RETAIN | **PASS** |
| **DoD-5** | `DEPLOY.md` §2 diff、§6 immutable image rolling upgrade、minHealthy／maxHealthy、circuit breaker、驗證及回退 | **PASS（文件＋rolling config Assertions）；真 rolling 未驗證** |

### 9. 修改檔案

```text
.github/workflows/ci.yml
infra/aws-cdk/.gitignore
infra/aws-cdk/DEPLOY.md
infra/aws-cdk/README.md
infra/aws-cdk/VERIFICATION.md
infra/aws-cdk/bin/app.ts
infra/aws-cdk/cdk.context.example.json
infra/aws-cdk/cdk.json
infra/aws-cdk/config/dev.ts
infra/aws-cdk/config/environments.ts
infra/aws-cdk/config/prod.ts
infra/aws-cdk/config/staging.ts
infra/aws-cdk/config/types.ts
infra/aws-cdk/jest.config.js
infra/aws-cdk/lib/open-lemontree-stack.ts
infra/aws-cdk/package-lock.json
infra/aws-cdk/package.json
infra/aws-cdk/scripts/verify-deploy.sh
infra/aws-cdk/test/app.test.ts
infra/aws-cdk/test/environment-contract.test.ts
infra/aws-cdk/test/helpers.ts
infra/aws-cdk/test/infrastructure.test.ts
infra/aws-cdk/tsconfig.json
```

無 `git add`／commit／push／stash；無改禁區。初次錯 cwd 產生嘅空 root `package-lock.json` 已即時刪除，最終唔存在；root 其他既有改動係工作前已有，冇被本任務觸碰。

## Compose 對應與明示差異

- API keys 完全相等：`DATABASE_URL`、`LT_MIGRATE_DATABASE_URL`、`LT_JWT_SECRET`、`LT_BIND_ADDR`、`LT_LOG_FORMAT`、`RUST_LOG`。
- `POSTGRES_USER`／`POSTGRES_PASSWORD`／`POSTGRES_DB` 對應 RDS `lemon`／generated secret／`lemon` DB，唔係額外 API env。
- `LT_APP_DB_PASSWORD` 屬 Compose opt-in runtime-role override；CDK 對齊 base Compose owner runtime，未自動 provision `lt_app`，所以唔注入。
- host port／`TEST_DATABASE_URL` 係本機設施／測試，唔注入。
- `LT_EE_LICENSE` 只喺 `eeLicenseSecretArn` 開啟時注入，**待 M00-US-008 對齊**；未開零建立／零注入。

## 未驗證聲明

本機冇 AWS 憑證，全程冇 `cdk bootstrap`／`cdk deploy`／`cdk destroy`／AWS API 呼叫，亦冇假稱已部署。**真 AWS deploy、`/health` 200、首次初始化、rolling、dev／staging destroy、GitHub Actions 實跑全部未驗證**；替代證據係實際 synth 產物、24 Assertions、部署手冊同只接受 200 嘅驗證腳本。
