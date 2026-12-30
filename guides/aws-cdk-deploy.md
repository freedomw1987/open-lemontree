# AWS CDK 部署指南

這是 `infra/aws-cdk` 的入口指南；完整參數、映像 digest、DNS、EE／備份、升級及銷毀細節以 [infra/aws-cdk/DEPLOY.md](../infra/aws-cdk/DEPLOY.md) 為準，架構與安全基線見 [infra/aws-cdk/README.md](../infra/aws-cdk/README.md)。

> **已知驗證限制**：本指南交付時沒有可用 AWS 憑證，**未執行真 AWS `deploy → /health 200 → destroy`**。本機 typecheck、synth 與 CDK Assertions 可驗證 template／安全契約，但不能證明 live AWS 部署成功。以下需要 AWS、ECR、DNS 或 Docker push 的步驟必須由 operator 在已授權帳戶執行並記錄結果。

## 1. 架構與前置

一次 deployment 建立 stage 獨立的 VPC、兩個 ECS Fargate services（API／Web）、私有 RDS PostgreSQL、HTTPS ALB、Secrets Manager 與 CloudWatch Logs。RDS 不開公網；ALB 只對外提供 80 redirect 與 443 HTTPS。

需要：

- Node.js 22、npm、Docker、AWS CLI v2。
- AWS CDK CLI：不用另裝全域版本；`npm ci` 後以 `npx cdk` 使用 lockfile 鎖定的 CLI。
- 目標帳戶 credentials，以及 VPC／ECS／ECR／RDS／ALB／ACM／Secrets Manager／CloudWatch／Service Connect 權限。
- 真部署使用 HTTPS FQDN；建議準備 Route53 public hosted zone，讓 CDK 同時完成 ACM DNS validation 與 ALB alias。

先做不需要 AWS 憑證的本機檢查：

```bash
cd infra/aws-cdk
npm ci
npx cdk --version
npx tsc --noEmit
npx cdk synth --quiet
CI=1 npm test -- --watchAll=false
shellcheck scripts/verify-deploy.sh
```

## 2. 設定帳戶、Stage 與 Release

以下佔位值要換成你自己的設定；不要寫入會提交的檔案：

```bash
export AWS_PROFILE='<your-profile>'
export AWS_REGION='<your-region>'
export STAGE=prod
export RELEASE_TAG='<release-tag>'
export DOMAIN_NAME=erp.example.com
export HOSTED_ZONE_NAME=example.com
export HOSTED_ZONE_ID='<route53-hosted-zone-id>'
export AWS_ACCOUNT_ID="$(aws sts get-caller-identity --query Account --output text)"
```

每個 AWS account／region 只需 bootstrap 一次：

```bash
cd infra/aws-cdk
npx cdk bootstrap "aws://${AWS_ACCOUNT_ID}/${AWS_REGION}"
```

## 3. 建置並推送 ECR 映像

CDK 不會替你 build 應用映像。建立 `open-lemontree/api` 與 `open-lemontree/web` ECR repositories（已存在可略過），登入後從 **repo 根目錄** build：

```bash
aws ecr create-repository --repository-name open-lemontree/api || true
aws ecr create-repository --repository-name open-lemontree/web || true
aws ecr get-login-password | docker login --username AWS --password-stdin \
  "${AWS_ACCOUNT_ID}.dkr.ecr.${AWS_REGION}.amazonaws.com"

docker build --platform linux/amd64 -f docker/api.Dockerfile \
  -t "${AWS_ACCOUNT_ID}.dkr.ecr.${AWS_REGION}.amazonaws.com/open-lemontree/api:${RELEASE_TAG}" .
docker build --platform linux/amd64 -f web-admin/Dockerfile \
  -t "${AWS_ACCOUNT_ID}.dkr.ecr.${AWS_REGION}.amazonaws.com/open-lemontree/web:${RELEASE_TAG}" web-admin
docker push "${AWS_ACCOUNT_ID}.dkr.ecr.${AWS_REGION}.amazonaws.com/open-lemontree/api:${RELEASE_TAG}"
docker push "${AWS_ACCOUNT_ID}.dkr.ecr.${AWS_REGION}.amazonaws.com/open-lemontree/web:${RELEASE_TAG}"
```

生產部署應以 `aws ecr describe-images` 取得兩個映像的 immutable digest，再把完整 URI 設為：

```text
<account>.dkr.ecr.<region>.amazonaws.com/open-lemontree/api@sha256:<digest>
<account>.dkr.ecr.<region>.amazonaws.com/open-lemontree/web@sha256:<digest>
```

完整的 `describe-images` 與 `API_IMAGE_URI`／`WEB_IMAGE_URI` export 指令見 [DEPLOY.md §1](../infra/aws-cdk/DEPLOY.md#1-前置條件)。Tag 可被覆寫，不要把 `latest` 當 immutable release。

## 4. 建立本地 CDK Context

```bash
cd infra/aws-cdk
cp cdk.context.example.json cdk.context.json
```

`cdk.context.json` 已 gitignore。以編輯器把 [cdk.context.example.json](../infra/aws-cdk/cdk.context.example.json) 的 synth 佔位值改為本 release 的實值，例如：

```json
{
  "stage": "prod",
  "domainName": "erp.example.com",
  "databaseName": "lemon",
  "apiImageUri": "<full-api-ecr-uri>@sha256:<digest>",
  "webImageUri": "<full-web-ecr-uri>@sha256:<digest>",
  "hostedZoneId": "<route53-hosted-zone-id>",
  "hostedZoneName": "example.com",
  "createBackupBucket": false
}
```

範例原本的 `.example.invalid` domain 與 `latest` images **只供 synth，不足以做生產部署**。不要把 password、JWT、license secret value 或其他秘密寫進 context。已有 ACM certificate 可填 `certificateArn`；不使用 Route53 自動流程時的額外 DNS 步驟見 DEPLOY.md。

## 5. Diff、Deploy 與健康驗證

先檢查預計變更，尤其 RDS replacement、Secrets、ALB listener 與 public subnets：

```bash
cd infra/aws-cdk
npx cdk diff
npx cdk deploy
```

`cdk deploy` 會要求確認安全相關變更；自動化流程如需 `--require-approval never`，應先按 DEPLOY.md 審核 diff。完成後記下 `HttpsUrl`、`HealthUrl` 與 `LoadBalancerDnsName` outputs。

用 repo 自帶的 [verify-deploy.sh](../infra/aws-cdk/scripts/verify-deploy.sh) 驗證真 `/health`；script 最多等待約 10 分鐘，非 HTTP 200 會失敗：

```bash
./scripts/verify-deploy.sh "${STAGE}"
# 已知道 HTTPS URL 時，可不查 CloudFormation output：
./scripts/verify-deploy.sh "${STAGE}" "https://${DOMAIN_NAME}"
```

成功輸出含 `VERIFY_DEPLOY=PASS ... status=200`。健康後開啟 `https://${DOMAIN_NAME}`；Web 會按 `/api/v1/setup/status` 自動顯示初始化精靈或登入頁。按 [Docker 指南的首次初始化流程](self-host-5min.md#4-開啟介面與首次初始化) 建立首位管理員、門店與倉庫；AWS 沒有另一套初始化契約。

## 6. Stage 安全預設

| 設定 | `dev` | `staging` | `prod` |
| --- | --- | --- | --- |
| API／Web desired tasks | 1／1 | 1／1 | 2／2 |
| RDS | db.t3.micro、單 AZ | db.t3.micro、單 AZ | db.r6g.large、Multi-AZ |
| RDS encryption | false，只放非敏感測試資料 | false | **true** |
| Automated backups | 0 日 | 1 日 | **7 日** |
| RDS／ALB deletion protection | false | false | **true** |
| RDS／secrets／logs／backup bucket removal | DESTROY | DESTROY | **RETAIN** |
| ECS rolling | 50% healthy／200% max | 50% healthy／200% max | **100% healthy／200% max** |

`dev`／`staging` 刻意可完整銷毀，不可放不可遺失資料。各 stage 都啟用 deployment circuit breaker rollback；完整 AZ／NAT、CPU／memory 與 S3 差異見 [README.md 的 Stage Presets](../infra/aws-cdk/README.md#stage-presets)。

## 7. Rolling Update

1. 用新 `RELEASE_TAG` build／push 兩個映像，取得新 digest；不要覆寫生產 `latest`。
2. 更新本地 `cdk.context.json` 的兩個 image URI。
3. 先 `npx cdk diff`，確認只有預期 task definition／service 變更，再 `npx cdk deploy`。
4. ECS 先起新 tasks、通過 `/health` 才停舊 tasks；完成後跑 `./scripts/verify-deploy.sh "${STAGE}"` 並檢查 CloudWatch logs。
5. 回退應使用上一個已知良好 image digest 重跑 diff／deploy。**舊映像不會自動 undo 資料庫 migration**，必須先做備份與相容性評估。

觀察 ECS rollout 的完整指令見 [DEPLOY.md §6](../infra/aws-cdk/DEPLOY.md#6-rolling-update升級)。

## 8. Destroy 與保留資源

只建議銷毀 `dev`／`staging`：

```bash
cd infra/aws-cdk
npx cdk destroy -c stage=dev
# 或：npx cdk destroy -c stage=staging
```

如部署時用過自訂 domain／images／EE／bucket，destroy 應帶同一批 context。Secrets Manager 預設是排程刪除而非即時 force-delete；ECR repositories 是 Stack 外資源，不會隨 `cdk destroy` 刪除。

**不要把上述指令直接用於 prod。** prod 的 RDS／secrets／logs／backup bucket 為 RETAIN，RDS 與 ALB 有 deletion protection；必須先由兩人覆核、處理 retained data 並按 [DEPLOY.md §7](../infra/aws-cdk/DEPLOY.md#7-destroy只建議-devstaging) 解除保護。非 prod 重建撞名、secret 清理及隔離驗證也在該節。
