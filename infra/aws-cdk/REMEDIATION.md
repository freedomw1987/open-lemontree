# M00-US-009 獨立 Review 修復證據（F1–F6）

日期：2026-12-28。呢份係 `VERIFICATION.md` 之後嘅第二輪修復紀錄；真 AWS 操作仍然全部未驗證，冇呼叫 `aws`／`cdk deploy`／`bootstrap`／`destroy`。

## 總結果

- TDD 紅：新增 30 tests 後，F1、cross-account、cross-region、digest、final-snapshot 共 **5 個預期失敗**。
- 修復後：`CI=1 npm test -- --watchAll=false --verbose` → **3 suites passed、30 tests passed、0 failed**。
- `npx tsc --noEmit`／`shellcheck scripts/verify-deploy.sh`／`bash -n` 全部 exit 0、無警告。
- `npm ci` → `added 301 packages in 2s`；精確鎖定 `aws-cdk=2.1152.0`、`aws-cdk-lib=2.279.0`。
- default／dev／staging／prod synth 全部 **exit 0、WARNING=0、unconfigured_feature_flags=0**。
- Rust：`cargo fmt --all --check` exit 0；clippy `-D warnings` exit 0；`cargo test --workspace` → **145 passed、0 failed、0 ignored**（同 baseline 145）。

## F1 — BLOCKER：RDS secret 唔存在嘅 JSON keys

### 改動

- 唔再讀 `host`／`port`／`dbname` secret JSON keys。
- `username`／`password` 仍然以 Secrets Manager dynamic reference 注入。
- host 改用 `database.dbInstanceEndpointAddress`（`Fn::GetAtt Endpoint.Address`）；port 改用 `database.dbInstanceEndpointPort`（`Fn::GetAtt Endpoint.Port`）。
- database name 由 `databaseName` context（預設 `lemon`）提供，唔再假裝由 master secret 提供。
- `ApplicationUrlsSecret` 改用 L1 `CfnSecret`，dynamic reference 字串直接由 secret ARN 組成，避免新版 `checkSecretUsage` 將 `SecretValue.unsafePlainText` 視為部署錯誤。

### 新測試名

`references only real RDS secret keys and builds host port and dbname outside secrets`

測試由 master secret `SecretStringTemplate`＋`GenerateStringKey` 反解實際 key 集合，斷言 referenced keys 係其子集，並檢查 ApplicationUrlsSecret／TaskDefinition 冇 `SecretString:host|port|dbname`，host／port 用 `Fn::GetAtt`／`Fn::Join`。

### 獨立 template 實測

```text
available_secret_keys= ['password', 'username']
referenced_secret_keys= ['password', 'username']
missing_secret_keys= []
endpoint_tokens= ['Endpoint.Address', 'Endpoint.Port']
task_dynamic_host_port_dbname_refs=0
F1_F4_TEMPLATE_ASSERTIONS=PASS
```

## F2 — Secrets Manager 刪除文件同實際行為不一致

### 改動

- 移除 DEPLOY.md「CloudFormation 自動 force-delete-without-recovery」聲稱。
- 文件而家明確寫：Secrets Manager 預設 **30 日排程刪除**，可能令同名重建撞名。
- §7 加入非 prod 重建前可選手動清理：
  `aws secretsmanager delete-secret --secret-id open-lemontree/<stage>/<name> --force-delete-without-recovery`。
- 文件明確呢個係人手步驟，template 冇假裝提供 `ForceDelete`。

判定：文件同 template 一致；真 destroy 未驗證。

## F3 — placebo 測試、registry 改寫、digest

### 改動

- 刪除只比對固定 `'123456789012'`／`'us-east-1'` 嘅 placebo 斷言。
- 預設 template 改用結構性斷言：任何 12 位帳戶 literal／具體 region literal 都係 0，並必須出現 `AWS::AccountId`／`AWS::Region` pseudo references。
- `imageFromEcrUri` 保留完整 registry account／region，以 `fromRepositoryAttributes` 建立正確 repository ARN，唔再剝走 host 後用當前 Stack account 重建。
- 支援 `repository@sha256:<64 hex>`，由 `repositoryUriForTagOrDigest` 保留 `@digest`。
- DEPLOY.md 改用 `aws ecr describe-images` 攞 digest；唔再將 tag 稱為 immutable。跨帳戶 resource policy 要求已書面化。

### 新測試名

- `keeps default image account and region as CloudFormation pseudo references`
- `preserves a cross-account ECR registry instead of rewriting it to the stack account`
- `preserves a cross-region ECR registry instead of rewriting it to the stack region`
- `supports an ECR digest URI without converting it to a mutable tag`

三種輸入都實測通過；image template 保留 `999999999999...eu-west-1`、`111111111111...ap-southeast-2` 同完整 `@sha256:<64 chars>`，URL suffix 用 `AWS::URLSuffix`。

## F4 — 非生產 final snapshot

### 改動同技術修正

第一版按照建議加入 `SkipFinalSnapshot` 後，完整 CloudFormation Validate 實測報：

```text
F3002 Additional properties are not allowed ('SkipFinalSnapshot' was unexpected)
E3001 invalid property 'SkipFinalSnapshot' (root override attempt)
```

因此冇保留會令 template 無效嘅 override。`AWS::RDS::DBInstance` 唔支援呢個 property；非 prod 使用受支援嘅 **`DeletionPolicy=Delete`（唔係 `Snapshot`）**，所以 CloudFormation 唔會建立 final snapshot。prod 繼續 `Retain`。DEPLOY.md 已解釋，避免日後再加無效屬性。

### 新測試名

`avoids non-production final snapshots with Delete instead of an invalid SkipFinalSnapshot override`

獨立輸出：

```text
dev_deletion_policy= Delete invalid_SkipFinalSnapshot_present= False
F1_F4_TEMPLATE_ASSERTIONS=PASS
```

## F5 — ALB deletion protection 文件與測試

### 改動

實作本來已經 `prod=true`；今輪補 README Preset 表、DEPLOY.md prod 銷毀前警示及 `modify-load-balancer-attributes ... Value=false` 指引，並加三 stage assertions。

### 新測試名

`enables ALB deletion protection only in prod`

實測：dev=`false`、prod=`true`（staging 亦由 Jest 驗證 `false`）。

## F6 — CDK 版本／feature flags／警告

### 改動

- `aws-cdk=2.1152.0` 同 `aws-cdk-lib=2.279.0` 改為精確版本，package-lock 同步。
- `cdk.json` 明確配置 **109 個 context keys**，包括 `checkSecretUsage`、`validateAgainstDefaultRules` 及兩個非 boolean flags（`defaultCrossStackReferences=weak`、`target-partitions=aws,aws-cn`）。
- 非 prod 刻意唔加密嘅 `W9008` 使用 CloudFormation Validate 真正識別嘅 `aws:cdk:acknowledged-rules` metadata 記錄豁免理由；唔係用無效 `cdk acknowledge`，亦冇關閉整個 validation。

### 最終實測（警告數 = 0）

```text
stage=default exit=0 warnings=0 unconfigured_feature_flags=0
stage=dev exit=0 warnings=0 unconfigured_feature_flags=0
stage=staging exit=0 warnings=0 unconfigured_feature_flags=0
stage=prod exit=0 warnings=0 unconfigured_feature_flags=0
```

## 最終 30 tests 中新加／改寫項目

```text
✓ keeps default image account and region as CloudFormation pseudo references
✓ preserves a cross-account ECR registry instead of rewriting it to the stack account
✓ preserves a cross-region ECR registry instead of rewriting it to the stack region
✓ supports an ECR digest URI without converting it to a mutable tag
✓ avoids non-production final snapshots with Delete instead of an invalid SkipFinalSnapshot override
✓ enables ALB deletion protection only in prod
✓ references only real RDS secret keys and builds host port and dbname outside secrets
```

其餘 23 個既有契約／安全／stage／Service Connect／rolling tests 全部維持通過。fake-green scan 無 `test.skip`／`.only`／`expect(true)`／空測試。

## 第三輪收尾（N1／N2）

### N1 — target-partitions 型別

實際一行 diff：

```diff
-    "@aws-cdk/core:target-partitions": "aws,aws-cn"
+    "@aws-cdk/core:target-partitions": ["aws", "aws-cn"]
```

新測試：`declares target-partitions as an array accepted by Stack.regionalFact`（`test/cdk-config.test.ts`）。先紅：`Expected: true / Received: false`；改後 `PASS test/cdk-config.test.ts`。

三次 synth 實測：

```text
N1_before_default_synth_exit=0 warnings=0
N1_after_default_synth_exit=0 warnings=0
N1_after_prod_synth_exit=0 warnings=0
```

### N2 — 其餘工具版本釘死（已完成）

按實際安裝版本修改 package.json，再用 `npm install` 更新 package-lock，並以 `npm ci` 驗證：

```text
constructs=10.8.1
jest=29.7.0
ts-jest=29.4.16
typescript=5.9.3
npm install: up to date in 166ms
npm ci: added 301 packages in 2s
```

最終 `npx tsc --noEmit` exit 0；`npm test` → **4 suites passed、31 tests passed、0 failed**。Rust 再跑 `cargo fmt --all --check`、clippy `-D warnings`、`cargo test --workspace` → exit 0、**145 passed／0 failed／0 ignored**。N3 所述 gitignored `cdk.context.json` 完全冇觸碰，冇 `git add -f`，亦冇刪除。

## 未驗證

真 AWS deploy、`ApplicationUrlsSecret` 實際建立、`/health` 200、首次初始化、ECR cross-account pull、rolling、destroy、Secrets Manager 30 日狀態、GitHub hosted runner 全部仍然**未驗證（無 AWS 憑證）**。本輪證據全部係本機真實 synth、CloudFormation Validate、Jest assertions、template JSON 掃描及 Rust 回歸。
