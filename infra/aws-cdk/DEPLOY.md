# AWS 部署、升級與銷毀手冊

本手冊係 AC-2 嘅實帳戶驗收路徑。所有 `aws`／`cdk bootstrap`／`cdk deploy` 指令都只應由 operator 喺已授權帳戶執行；本專案本機 CI 無 AWS 憑證，**live deploy 狀態必須另行記錄，唔可以由 synth 推斷**。

## 1. 前置條件

1. Node.js 22、npm、Docker、AWS CLI v2、AWS CDK CLI（本專案 `npx cdk` 使用 lockfile 版本）。
2. 目標帳戶 credentials 有 VPC／ECS／ECR／RDS／ALB／ACM／Secrets Manager／CloudWatch／Service Connect 權限；如用 Route53 一鍵 DNS，亦要 hosted zone 修改權。
3. 已準備一個 Route53 public hosted zone。以下用環境變數，避免帳戶／region 寫入 repo：
   ```bash
   export AWS_PROFILE=<your-profile>
   export AWS_REGION=<your-region>
   export STAGE=prod
   export RELEASE_TAG=<release-tag>
   export DOMAIN_NAME=erp.example.com
   export HOSTED_ZONE_NAME=example.com
   export HOSTED_ZONE_ID=<route53-hosted-zone-id>
   export AWS_ACCOUNT_ID="$(aws sts get-caller-identity --query Account --output text)"
   ```
4. 每個帳戶／region 只需一次：
   ```bash
   cd infra/aws-cdk
   npx cdk bootstrap "aws://${AWS_ACCOUNT_ID}/${AWS_REGION}"
   ```
5. 建立 ECR repositories（已存在可略過），然後用 **repo 原有 Dockerfile** 建置並推送：
   ```bash
   aws ecr create-repository --repository-name open-lemontree/api || true
   aws ecr create-repository --repository-name open-lemontree/web || true
   aws ecr get-login-password | docker login --username AWS --password-stdin \
     "${AWS_ACCOUNT_ID}.dkr.ecr.${AWS_REGION}.amazonaws.com"

   # 喺 repo 根目錄執行：
   docker build --platform linux/amd64 -f docker/api.Dockerfile \
     -t "${AWS_ACCOUNT_ID}.dkr.ecr.${AWS_REGION}.amazonaws.com/open-lemontree/api:${RELEASE_TAG}" .
   docker build --platform linux/amd64 -f web-admin/Dockerfile \
     -t "${AWS_ACCOUNT_ID}.dkr.ecr.${AWS_REGION}.amazonaws.com/open-lemontree/web:${RELEASE_TAG}" web-admin
   docker push "${AWS_ACCOUNT_ID}.dkr.ecr.${AWS_REGION}.amazonaws.com/open-lemontree/api:${RELEASE_TAG}"
   docker push "${AWS_ACCOUNT_ID}.dkr.ecr.${AWS_REGION}.amazonaws.com/open-lemontree/web:${RELEASE_TAG}"

   # Tag 可以被覆寫；部署一律使用真正 immutable 嘅 digest。
   export API_IMAGE_DIGEST="$(aws ecr describe-images --repository-name open-lemontree/api \
     --image-ids imageTag="${RELEASE_TAG}" --query 'imageDetails[0].imageDigest' --output text)"
   export WEB_IMAGE_DIGEST="$(aws ecr describe-images --repository-name open-lemontree/web \
     --image-ids imageTag="${RELEASE_TAG}" --query 'imageDetails[0].imageDigest' --output text)"
   export API_IMAGE_URI="${AWS_ACCOUNT_ID}.dkr.ecr.${AWS_REGION}.amazonaws.com/open-lemontree/api@${API_IMAGE_DIGEST}"
   export WEB_IMAGE_URI="${AWS_ACCOUNT_ID}.dkr.ecr.${AWS_REGION}.amazonaws.com/open-lemontree/web@${WEB_IMAGE_DIGEST}"
   ```

   CDK 會保留完整 registry host，所以跨帳戶／跨 region URI 唔會被改寫；跨帳戶 pull 時，對方 ECR repository resource policy 必須授權本 Stack execution role。緊急兼容情況亦可傳 `repository:tag`，但生產唔建議。

## 2. Synth／diff 先行

```bash
cd infra/aws-cdk
npm ci
npx cdk synth -c stage="${STAGE}" -c domainName="${DOMAIN_NAME}" \
  -c apiImageUri="${API_IMAGE_URI}" -c webImageUri="${WEB_IMAGE_URI}" \
  -c hostedZoneId="${HOSTED_ZONE_ID}" -c hostedZoneName="${HOSTED_ZONE_NAME}" --quiet

npx cdk diff -c stage="${STAGE}" -c domainName="${DOMAIN_NAME}" \
  -c apiImageUri="${API_IMAGE_URI}" -c webImageUri="${WEB_IMAGE_URI}" \
  -c hostedZoneId="${HOSTED_ZONE_ID}" -c hostedZoneName="${HOSTED_ZONE_NAME}"
```

檢查 diff 冇意外 replacement，尤其 RDS、Secrets、ALB listener 同 public subnets。`prod` 必須見到 RDS encryption、backup retention 7、deletion protection、Multi-AZ、每服務 2 tasks。

## 3. 一鍵部署

以下係**同一條 deploy 命令**同時建立基礎架構、自動 DNS validate ACM、建立 Route53 alias：

```bash
npx cdk deploy --require-approval never \
  -c stage="${STAGE}" -c domainName="${DOMAIN_NAME}" \
  -c apiImageUri="${API_IMAGE_URI}" -c webImageUri="${WEB_IMAGE_URI}" \
  -c hostedZoneId="${HOSTED_ZONE_ID}" -c hostedZoneName="${HOSTED_ZONE_NAME}"
```

如企業已有 ACM cert，加 `-c certificateArn="${CERTIFICATE_ARN}"`；咁樣 CDK 唔會另建 cert。如唔提供 hosted zone，就要手動完成 ACM DNS validation 同將 `domainName` 指到 Stack 輸出嘅 ALB DNS；呢個情況唔算全自動一鍵。

完成後 Stack outputs：

- `HttpsUrl`：對外 Web 入口；
- `HealthUrl`：健康檢查；
- `LoadBalancerDnsName`：自管 DNS 時使用；
- `DatabaseSecretArn`：密鑰位置（只係 ARN，唔係秘密值）。

## 4. `/health` 200 與首次初始化驗收

```bash
./scripts/verify-deploy.sh "${STAGE}"
# 或不查 CloudFormation、直接驗指定 URL：
./scripts/verify-deploy.sh "${STAGE}" "https://${DOMAIN_NAME}"
```

成功輸出格式：`VERIFY_DEPLOY=PASS stage=prod attempt=N status=200`。Script 最多等約 10 分鐘，非 200 會 fail（exit 1），唔會將連線失敗當通過。

健康後用瀏覽器開 `https://${DOMAIN_NAME}/#/w/setup`，按 **M00-US-001 同一首次初始化流程**建立首位 admin、門店同倉庫。Web／API 映像、routes 同環境變數都同 Compose 相同，所以無 AWS 專屬初始化步驟；已初始化後再次 setup 應沿用既有鎖定行為。

## 5. 可選 EE License 與企業備份 Bucket

先由安全負責人喺 Secrets Manager 建立 license secret（值唔入 CDK context），再部署時加：

```bash
-c eeLicenseSecretArn="${EE_LICENSE_SECRET_ARN}" -c createBackupBucket=true
```

- EE secret 以 `LT_EE_LICENSE` 注入 API，**待 M00-US-008 對齊應用 key**；未提供 ARN 時零注入。
- backup bucket 預設唔建立；開啟後 S3 Block Public Access、SSE-S3、enforce SSL。prod versioned＋RETAIN，dev／staging autoDeleteObjects＋DESTROY。
- Bucket name 見 `EnterpriseBackupBucketName` output。應用實際備份排程／格式屬後續企業功能，呢度只交付安全基礎設施掛載點。

## 6. Rolling Update／升級

1. 用新 `RELEASE_TAG` 建置並推兩個映像，再按第 1 節 `describe-images` 取得新 digest；唔好覆蓋生產 `latest`，亦唔好將 tag 當 immutable。
2. 跑第 2 節 `cdk diff`，確認只有預期 task definition／service 變更。
3. 用第 3 節同一 deploy 命令換新 image URI。
4. ECS 使用預設 **ECS rolling deployment**：prod 每服務 `minimumHealthyPercent=100`、`maximumHealthyPercent=200`，先起新 tasks、通過 `/health` 先停舊 tasks；dev／staging 係 50／200。
5. Deployment circuit breaker 開啟 rollback。觀察：
   ```bash
   aws ecs describe-services --cluster "open-lemontree-${STAGE}" \
     --services "open-lemontree-${STAGE}-api" "open-lemontree-${STAGE}-web" \
     --query 'services[].{service:serviceName,status:status,desired:desiredCount,running:runningCount,rollout:deployments[].rolloutState}'
   ./scripts/verify-deploy.sh "${STAGE}"
   ```
6. 完成後檢查 CloudWatch log groups `/open-lemontree/<stage>/api` 同 `/web`，再做一次關鍵登入／讀取 smoke test。如需回退，用上一個已知良好 image digest 重跑 diff＋deploy；資料庫 migration 回退唔可以靠舊映像自動 undo，必須先做備份／兼容性評估。

## 7. Destroy（只建議 dev／staging）

```bash
npx cdk destroy -c stage=dev
# 或 npx cdk destroy -c stage=staging
```

如部署時用咗自訂 domain／images／EE／bucket，destroy 應帶同一批 `-c` 值。非 prod RDS 係 `DeletionPolicy=Delete`＋`deleteAutomatedBackups=true`，即唔係 `Snapshot`，所以唔會由 CloudFormation 建立 final snapshot；`AWS::RDS::DBInstance` 唔支援 `SkipFinalSnapshot` property，模板刻意唔加無效 override。Secrets／log groups 係 `Delete`，optional S3 會先 auto-empty。

**Secrets Manager 實際係排程刪除（預設 30 日 recovery window），唔係即時 force-delete。** 呢啲 scheduled-deletion secrets 唔收費，但會令同名 stack 重建撞名。確認只係非 prod 而且唔需要復原後，先可以喺重建前手動強制清理：

```bash
for name in postgres application-urls jwt; do
  aws secretsmanager delete-secret \
    --secret-id "open-lemontree/${STAGE}/${name}" \
    --force-delete-without-recovery
done
```

呢個手動步驟係可選嘅重建前清理，唔會由 template 假稱自動執行。ECR repositories 係部署前置外部資源，**唔屬 Stack，所以唔會被誤刪**；如唔再需要請獨立清理舊 images。

驗證同帳戶其他 stage 無受影響：Stack／cluster／service／secret／namespace 名都含 stage，destroy 只指定 `OpenLemontree-dev` 或 `OpenLemontree-staging`。可再執行：

```bash
aws cloudformation describe-stacks --stack-name "OpenLemontree-${STAGE}"
```

預期係 stack 不存在。`prod` 資料資源帶 RETAIN／RDS deletionProtection，**ALB 亦有 `deletion_protection.enabled=true`**；如確實要銷毀 prod，必須先由兩人覆核、處理 retained data，再停用 RDS protection，以及：

```bash
aws elbv2 modify-load-balancer-attributes \
  --load-balancer-arn "${LOAD_BALANCER_ARN}" \
  --attributes Key=deletion_protection.enabled,Value=false
```

唔好用呢段非 prod 指引直接刪 prod。

## 8. 實帳戶驗收紀錄（部署後填）

- AWS account／region（另存受控紀錄，唔好寫入 repo）：
- `cdk deploy` 時間／operator／release tag：
- `verify-deploy.sh` 實際輸出：
- 首次初始化結果：
- dev／staging destroy 同其他 stage 隔離結果：

未完成呢段時，正確狀態係：**「真 AWS deploy 未驗證」**。
