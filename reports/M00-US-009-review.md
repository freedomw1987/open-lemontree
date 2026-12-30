# M00-US-009 AWS CDK 部署範本 — 獨立驗證 Review

**結論：`failed`**

- **Reviewer**：獨立 reviewer（未參與實作）
- **日期**：2026-12-28
- **被審分支**：`freedomw1987/us-009-aws-cdk`（worktree `review-us-009`）
- **Baseline**：`/tmp/lt-base-us-009/`
- **Review 嚴格度基準**：`reports/M00-US-004-review-round2.md`、`reports/M00-US-010-review-round5.md`

**判定理由（一句話）**：合成、型別、24 個 CDK assertions、Rust 145/145、禁區零改動全部經我獨立重跑並通過，但模板有一個**已證實會令 `cdk deploy` 失敗**嘅缺陷 —— `ApplicationUrlsSecret` 以 CloudFormation dynamic reference 引用 RDS master secret 內**根本不存在**嘅 JSON key（`host`／`port`／`dbname`），令 AC-2「一鍵部署 → `/health` 200」無法達成。

**作者有冇假稱已部署？** **冇。** `infra/aws-cdk/VERIFICATION.md` §「未驗證聲明」明確寫「真 AWS deploy、`/health` 200、首次初始化、rolling、dev／staging destroy、GitHub Actions 實跑全部未驗證」。呢點**唔構成**假綠指控；FAIL 嘅唯一原因係下面 F1 呢個模板缺陷。

---

## 0. 我做過嘅驗證（全部自己重跑，唔係轉述作者報告）

| # | 指令 | 結果 |
|---|---|---|
| 1 | `cd infra/aws-cdk && npm ci` | `added 301 packages, and audited 324 packages in 2s` ／ `found 0 vulnerabilities` ／ **exit 0** |
| 2 | `npx tsc --noEmit` | 無輸出 ／ **exit 0** |
| 3 | `npx jest --ci --runInBand --verbose` | **Test Suites: 3 passed／Tests: 24 passed／0 failed**（逐 test 名見 §3.1） |
| 4 | `CI=1 npm test -- --watchAll=false`（CI 原文指令） | **24 passed** ／ exit 0 |
| 5 | `npx cdk synth --quiet`（default） | **exit 0**（stderr：`AI agent detected` + `87 feature flags are not configured`） |
| 6 | `npx cdk synth -c stage=dev --quiet` | **exit 0**（stderr 多一條刻意嘅 `W9008 StorageEncrypted` warning） |
| 7 | `npx cdk synth -c stage=staging --quiet` | **exit 0** |
| 8 | `npx cdk synth -c stage=prod --quiet` | **exit 0**（stderr **無** `W9008`） |
| 9 | `cargo fmt --all --check` | **exit 0**，無輸出 |
| 10 | `cargo clippy --workspace --all-targets -- -D warnings` | **exit 0**，`grep -cE '^(warning\|error)'` = **0** |
| 11 | `cargo test --workspace` | **145 passed / 0 failed / 0 ignored**（= baseline 145，逐 binary 合計見 §3.4） |
| 12 | `shellcheck scripts/verify-deploy.sh` | **exit 0**，無輸出 |
| 13 | `bash -n scripts/verify-deploy.sh` | **exit 0** |
| 14 | `verify-deploy.sh` 五個分支（見 §3.5） | 全部符合預期 |
| 15 | 三個 stage template 獨立 Python 掃描（見 §3.2／§3.3） | 見下 |

> 預算遵守：`npm ci` **1/2** 次；`cargo test --workspace` **1/2** 次；`npx cdk synth` 多次（快）。
> **冇呼叫任何 AWS API**：synth 嘅 AZ lookup 直接由 `cdk.context.json` 快取命中（synth 前後該檔 mtime 皆為 `Dec 28 16:57:05`，未被 CDK 改寫）；無 `aws`／`cdk deploy`／`cdk bootstrap`／`cdk destroy`；無 `docker compose`。

---

## 1. AC / DoD 對照表

### 1.1 驗收條件（AC）

| 條目 | 驗咗咩 | 點驗 | 實際值 | 判定 |
|---|---|---|---|---|
| **AC-1** CDK 範本合成與基礎架構定義完整 | VPC 三層子網、2 個 Fargate 服務（Rust API＋nginx Web）、私有 RDS、ALB、Secrets Manager、CloudWatch Logs | 自己 synth 三個 stage ＋ 逐個 template 讀 JSON | default/dev/staging/prod 全部 **exit 0**；dev 62 個 resource、prod 77 個（3 AZ）；resource type 齊全（`AWS::EC2::VPC`／`AWS::ECS::Service`×2／`AWS::ECS::TaskDefinition`×2／`AWS::RDS::DBInstance`×1／`AWS::ElasticLoadBalancingV2::LoadBalancer`×1／`AWS::SecretsManager::Secret`×3／`AWS::Logs::LogGroup`×2） | ✅ **PASS**（synth 層） |
| **AC-2** 單組織一鍵部署與首次初始化一致 | Stack output 取 URL、`/health` 200、首次初始化 | 讀 `HttpsUrl`／`HealthUrl` output；實跑 `verify-deploy.sh` 五個分支；讀 `DEPLOY.md` | Output 齊全；`verify-deploy.sh` 200→exit 0／非 200→exit 1／stack-output 分支經 stub 證實真讀 `HttpsUrl`；**但 `cdk deploy` 會喺 `ApplicationUrlsSecret` 失敗（F1）** | ❌ **FAIL**（模板缺陷，已證實；真 AWS 亦未驗證） |
| **AC-3** 安全預設與企業級參數化 | prod 加密／備份／刪除保護、私網 DB、EE License＋備份 S3 opt-in | 自己讀 `AWS::RDS::DBInstance` properties；自己讀 secret／bucket 資源 | prod：`StorageEncrypted=true`、`BackupRetentionPeriod=7`、`DeletionProtection=true`、`MultiAZ=true`、`PubliclyAccessible=false`；`DBSubnetGroup` 3 個子網；`EE License`／`S3` 預設零建立、opt-in 後先有 | ✅ **PASS**（template 層）；live 未驗證 |
| **AC-4** 多環境參數隔離與乾淨銷毀 | 三 stage 資源名／物理名逐個比對；dev/staging 可完整釋放 | **自己寫 Python 逐個 resource logical id／物理名比對**（42 個具名資源） | **跨 stage 物理名碰撞 = 0**；dev/staging：`DeletionPolicy=Delete`、`DeleteAutomatedBackups=true`、S3 `autoDeleteObjects`；prod：`Retain` | ⚠️ **PASS（template 層）**；真 `cdk destroy` 未驗證；**有 2 個殘留點（F2 MEDIUM／F4 LOW）** |

### 1.2 Definition of Done（DoD）

| 條目 | 驗咗咩 | 點驗 | 實際值 | 判定 |
|---|---|---|---|---|
| **DoD-1** 標準化 `infra/aws-cdk` 專案結構＋環境設定檔範例＋部署 README | 檔案結構、context 範例、README | 逐檔列出 | `bin/ config/ lib/ test/ scripts/`＋`cdk.context.example.json`＋`README.md`（100 行）＋`DEPLOY.md`（144 行）＋`package.json`/`package-lock.json`（lockfileVersion=3） | ✅ **PASS** |
| **DoD-2** CI 自動執行 `cdk synth` ＋ CDK Snapshot／Assertions 單元測試 | `cdk-synth` job 四個條件全查 | `diff -u` baseline `ci.yml`；自己抽 job 內容；喺乾淨環境重跑 CI 原文指令 | ①**有** `npm test` 步驟（`CI=1 npm test -- --watchAll=false`，**新增**）；②條件 `hashFiles('infra/aws-cdk/package.json') != ''` **已滿足**（檔案存在）；③`package-lock.json` **存在**（`npm ci` 不會硬失敗）；④**其他 job 零改動**（diff 只有 3 行新增） | ✅ **PASS**（本機同指令已跑通；GitHub hosted runner 未實跑） |
| **DoD-3** 同 Docker Compose 共用同一套環境變數契約、零 AWS 業務硬編碼 | 兩邊 key 集合逐個對比 | **我自己用 PyYAML parse `docker-compose.yml`**（唔用作者個 regex test） | compose `api` 6 key ＝ CDK `api` 6 key，**雙向差異皆空**；compose `web` ＝ CDK `web` ＝ 0 key | ✅ **PASS** |
| **DoD-4** 明確標示 `dev`（低成本單節點）與 `prod`（高可用／備份／SLA）兩組 Preset | 三個 preset 逐欄比對 | 讀 `config/{dev,staging,prod}.ts` ＋ 讀 template 實際值 | dev：1 task／單 AZ／t3.micro／backup 0／無加密／Delete；prod：2 tasks／Multi-AZ／r6g.large／backup 7／加密／Retain | ✅ **PASS** |
| **DoD-5** `cdk diff` ＋ Rolling Update 操作手冊 | 手冊有冇實質步驟 | 逐段讀 `DEPLOY.md` | §2 有 `cdk synth`＋`cdk diff` 具體命令＋「檢查 diff 冇意外 replacement」清單；§6 有 6 步 rolling（immutable tag → diff → deploy → min/max healthy → circuit breaker 觀察命令 → 驗證＋回退） | ✅ **PASS**（文件層；真 rolling 未驗證） |

---

## 2. Findings（按嚴重度排序）

### F1 — **BLOCKER** — `ApplicationUrlsSecret` 引用 RDS secret 內不存在嘅 JSON key，`cdk deploy` 必定失敗

- **檔案／行號**：`infra/aws-cdk/lib/open-lemontree-stack.ts:136-137`（組 URL）、`:138-146`（建立 `ApplicationUrlsSecret`）；根因為 `:110-112`（`rds.Credentials.fromGeneratedSecret('lemon', …)`）
- **問題**
  `rds.Credentials.fromGeneratedSecret` 產生嘅 RDS master secret，其 `SecretString` JSON **只含 `username` 同 `password` 兩個 key**（`SecretStringTemplate = {"username":"lemon"}` ＋ `GenerateStringKey = "password"`）。
  但 `databaseField()` 對同一個 secret 取 **`host`、`port`、`dbname`** 三個 key，並且 **5 個 dynamic reference（DATABASE_URL ×2、LT_MIGRATE_DATABASE_URL ×2 各自重複）全部寫死喺 `ApplicationUrlsSecret.SecretString`**。
  呢 3 個 key **喺 secret 內永遠唔存在** → CloudFormation 解析 dynamic reference 時會失敗（`Secrets Manager can't find the specified secret value for key: host`）→ `AWS::SecretsManager::Secret` `ApplicationUrlsSecret` 建立失敗 → **stack 建立失敗並回滾**。

  AWS 官方 dynamic reference 語法（已核對 CloudFormation Template Reference）：
  `{{resolve:secretsmanager:{{secret-id}}:{{secret-string}}:{{json-key}}:{{version-stage}}:{{version-id}}}}`
  → 第 4 段就係 json-key。AWS 官方同一個 `GenerateSecretString` 範例亦證實 secret JSON 形如 `{"username": "test-user", "password": "…"}`，即係得兩個 key。

- **可重現指令**
  ```bash
  cd infra/aws-cdk && npx cdk synth -c stage=dev --quiet
  python3 - <<'PY'
  import json, re
  t = json.load(open('cdk.out/OpenLemontree-dev.template.json'))
  lid, r = [x for x in t['Resources'].items()
            if x[1]['Type']=='AWS::SecretsManager::Secret'
            and 'GenerateSecretString' in x[1]['Properties']][0]
  g = r['Properties']['GenerateSecretString']
  avail = set(json.loads(g['SecretStringTemplate']).keys()) | {g['GenerateStringKey']}
  url = [x for x in t['Resources'].values()
         if x['Type']=='AWS::SecretsManager::Secret' and 'SecretString' in x['Properties']][0]
  refs = sorted(set(re.findall(r'SecretString:([A-Za-z0-9_]+)', json.dumps(url['Properties']))))
  print("secret JSON keys AT RUNTIME:", sorted(avail))
  print("json-keys REFERENCED        :", refs)
  print("MISSING                     :", sorted(set(refs)-avail))
  PY
  ```
- **實際輸出**
  ```
  RDS master secret logical id : OpenLemontreedevDatabaseSecretF3F3C3303fdaad7efa858a3daf9490cf0a702aeb
  SecretStringTemplate         : "{\"username\":\"lemon\"}"
  GenerateStringKey            : password
  => secret JSON keys AT RUNTIME: ['password', 'username']
  => json-keys REFERENCED by ApplicationUrlsSecret: ['dbname', 'host', 'password', 'port', 'username']
  => MISSING (referenced but never exist): ['dbname', 'host', 'port']
  ```
  模板內實際字串（`Fn::Join`）：
  ```
  "{{resolve:secretsmanager:", {Ref: DatabaseSecretAttachmentE5D1B020}, ":SecretString:host::}}"
  "{{resolve:secretsmanager:", {Ref: DatabaseSecretAttachmentE5D1B020}, ":SecretString:port::}}"
  "{{resolve:secretsmanager:", {Ref: DatabaseSecretAttachmentE5D1B020}, ":SecretString:dbname::}}"
  ```
- **影響**
  - AC-2 直接失敗：`cdk deploy` 唔會完成 → 冇 HTTPS URL → `/health` 唔可能 200 → 首次初始化亦無法進行。
  - 連帶 DoD-2 只喺 synth 層成立；真實部署驗收完全做唔到。
  - **作者嘅測試點解捉唔到**：`test/infrastructure.test.ts:117-132` 只斷言 template 內**冇明文**，但**從來冇驗過被引用嘅 json-key 真係存在**。`VERIFICATION.md` §6 亦只講「DB URLs 係 CloudFormation `{{resolve:secretsmanager:...}}` dynamic references」，冇做 key 存在性驗證 —— 呢個正係漏洞所在。
- **建議修法**
  `host`／`port`／`dbname` **唔應該**用 dynamic reference（佢哋根本唔係 secret）。改用 DB instance 嘅 endpoint token：
  ```ts
  const endpoint = database.dbInstanceEndpointAddress;   // Fn::GetAtt Endpoint.Address
  const port     = database.dbInstanceEndpointPort;      // Fn::GetAtt Endpoint.Port
  const url = `postgres://${databaseField('username')}:${databaseField('password')}@${endpoint}:${port}/lemon`;
  ```
  再以 `cdk.Fn.join`／token 拼入 `secretStringValue`（dynamic reference 只留 `username`／`password`）。
  **並補一個 regression test**：由 template 反解「被引用嘅 json-key 集合 ⊆ 該 secret `SecretStringTemplate` + `GenerateStringKey` 嘅 key 集合」，否則同類 bug 會再嚟。

---

### F2 — **MEDIUM** — `DEPLOY.md` §7 聲稱 Secrets Manager 以 force-delete-without-recovery 銷毀，但模板同 CFN schema 都冇 `ForceDelete`

- **檔案／行號**：`infra/aws-cdk/DEPLOY.md:126`
- **原文**：「…CloudFormation 對 Secrets Manager stack deletion 使用 force-delete-without-recovery。」
- **實際**
  ```bash
  for s in dev prod; do grep -o '"ForceDelete":[^,}]*' /tmp/cdkout-$s/OpenLemontree-$s.template.json; done
  # → (無輸出：template 完全冇 ForceDelete)
  ```
  而且 **CDK 根本冇 expose 呢個 property**：`CfnSecretProps` 只有 `description`／`generateSecretString`／`kmsKeyId`／`name`／`replicaRegions`／`secretString`；`SecretProps`（L2）亦冇。而現行 AWS CloudFormation Template Reference 嘅 `AWS::SecretsManager::Secret` 屬性清單（Description／GenerateSecretString／KmsKeyId／Name／ReplicaRegions／SecretString／Tags／Type）**已經冇 `ForceDelete`**。
- **影響**
  用 `GenerateSecretString` 產生嘅 secret 預設有 **30 日 recovery window**。stack destroy 時 CFN 呼叫 `DeleteSecret` 只會**排程刪除**，secret 會以「Scheduled for deletion」狀態留低 30 日。呢個唔會阻擋 destroy、亦唔產生費用，但：
  1. operator 見到嘅實際狀態同手冊描述**相反**；
  2. 同一帳戶內若日後要重建同名 secret（`open-lemontree/dev/postgres` 等）會撞名 —— 而 dev/staging 正正係「可完整銷毀、可重複部署」嘅環境，呢個係 AC-4 實際營運風險。
- **建議修法**：改文為實情（「secret 會被排程刪除並保留 30 日 recovery window；重建同名 stack 前需先 `aws secretsmanager delete-secret --force-delete-without-recovery` 或改用不同 secret 名」）。若要真正即時清除，需喺 `DEPLOY.md` §7 加人手清理指令。

---

### F3 — **MEDIUM** —「零硬編碼帳戶／region」測試係** placebo**；`imageFromEcrUri` 會靜靜改寫跨帳戶／跨 region ECR URI；同時拒絕咗唯一真正 immutable 嘅 digest reference

- **檔案／行號**
  - `infra/aws-cdk/test/infrastructure.test.ts:61-69`（假綠斷言）
  - `infra/aws-cdk/lib/open-lemontree-stack.ts:31-46`（`imageFromEcrUri`；`:32-34` 擲 digest 錯；`:35` 剝走 registry host）
  - `infra/aws-cdk/DEPLOY.md:106`（「用新 immutable `RELEASE_TAG`」）
- **問題 A：斷言點解捉唔到嘢**
  ```ts
  expect(serialized).not.toContain('123456789012');
  expect(serialized).not.toContain('us-east-1');
  expect(serialized).not.toContain('us-west-2');
  ```
  呢 3 個係**永遠唔會出現嘅佔位字面值**，所以呢個 test **結構上冇可能失敗**。實際情況：
  ```bash
  # 本機（有 AWS 憑據）synth：帳戶 ID 係寫死喺 template
  grep -c "<aws-account-id>" /tmp/cdkout-dev/OpenLemontree-dev.template.json   # → 4
  # CI 環境（無憑據）synth：改用 token
  grep -c '"Ref": "AWS::AccountId"' /tmp/cdk-ci-sim/cdk.out/OpenLemontree-dev.template.json  # → 4
  grep -c "<aws-account-id>" /tmp/cdk-ci-sim/cdk.out/OpenLemontree-dev.template.json             # → 0
  ```
  即係同一段 code 喺「有憑據」環境會把**真實帳戶 ID 與 region 寫死入 template**（喺 IAM policy 嘅 ECR repository ARN 入面），而個 test 照樣綠。呢個係假綠，會令 reviewer／企業客戶以為「零帳戶硬編碼」已獲保證。
- **問題 B：`imageFromEcrUri` 剝走 registry（`:35`）**
  ```ts
  const withoutRegistry = imageUri.replace(/^[^/]+\.dkr\.ecr\.[^/]+\.amazonaws\.com\//, '');
  ...
  const repository = ecr.Repository.fromRepositoryName(scope, `${id}Repository`, repositoryName);
  ```
  `fromRepositoryName` 會用 **stack 自身**嘅 account／region 重建 ECR ARN。所以 operator 如果傳入**跨帳戶或跨 region** 嘅完整 ECR URI（例如 `999999999999.dkr.ecr.eu-west-1.amazonaws.com/open-lemontree/api:v1`），host 會被靜靜丟棄 → IAM policy 授權錯嘅 repository → **image pull 403**，而且**冇任何警告**。
- **問題 C：immutable 邏輯自相矛盾**
  `:32-34` 明確**拒絕** `@sha256:` digest（唯一真正 immutable 嘅 reference），但接受**可被覆寫**嘅 tag；同時 `DEPLOY.md:106` 叫 operator 用「immutable `RELEASE_TAG`」—— tag 唔 immutable，code 亦唔阻止覆蓋。錯誤訊息甚至寫「pass an immutable `<repository>:<tag>` release」，語意相反。
- **建議修法**
  1. 將 account／region 斷言改為**結構性**：斷言 template 內所有 account／region 出現位置都係 `{"Ref": "AWS::AccountId"}`／`{"Ref": "AWS::Region"}`（CI 環境 synth 結果），而唔係比對字面值。
  2. `imageFromEcrUri` 改為保留完整 registry：用 `ecs.ContainerImage.fromRegistry(imageUri)`（由 template 直接帶完整 URI），或者至少喺 URI 嘅 account／region 同 stack env **唔一致時擲錯**。
  3. 允許 `@sha256:` digest（`ecs.ContainerImage.fromRegistry('<repo>@sha256:…')`），移除對 tag immutability 嘅空口承諾；DEPLOY.md 改為要求 digest。

---

### F4 — **LOW** — RDS 未設 `SkipFinalSnapshot`，`cdk destroy` 會留低 final snapshot

- **檔案／行號**：`infra/aws-cdk/lib/open-lemontree-stack.ts:106-127`
- **實際**
  ```bash
  python3 -c "... r['Properties'].get('SkipFinalSnapshot','<UNSET>') ..."
  # → SkipFinalSnapshot= <UNSET>   DeletionPolicy= Delete   UpdateReplacePolicy= Delete
  ```
  `DeletionPolicy=Delete` 會刪 instance，但因為 `SkipFinalSnapshot` 未設（CFN 預設 false），CFN 會**先做一個 final snapshot 再刪**。即係 dev／staging 每次 destroy 都會殘留一個 RDS snapshot（持續計費）。
- **影響**：AC-4 明文要求「非生產環境資源可完整釋放**避免殘留雲端費用**」—— final snapshot 正是殘留費用來源之一。
- **建議修法**：`DatabaseInstance` 冇 expose `skipFinalSnapshot`，可用 `cdk.Fn`／L1 escape hatch 或 `defaultChild as rds.CfnDBInstance` 設 `skipFinalSnapshot: config.retainData`（prod 保持 snapshot，dev/staging 唔留）。另外 `DEPLOY.md` §7 應補「destroy 後手動清理 RDS final snapshot」。

---

### F5 — **LOW** — ALB `deletionProtection` 只喺 code，文件完全冇提

- **檔案／行號**：`infra/aws-cdk/lib/open-lemontree-stack.ts:300`（`deletionProtection: isProd`）；`infra/aws-cdk/README.md` Stage Preset 表；`infra/aws-cdk/DEPLOY.md` §7
- **問題**：prod ALB 開咗 deletion protection，但 README 嘅 Preset 表同 DEPLOY.md §7 只提「RDS deletion protection 同 retained data」，**完全冇提 ALB**。operator 對 prod 跑 `cdk destroy` 會喺 ALB 撞 deletion protection 而失敗（error message 亦唔會指向文件）。
- **建議修法**：README Preset 表加一行「ALB deletion protection：dev／staging false、**prod true**」；DEPLOY.md §7 加一句「prod 銷毀前需先 `aws elbv2 modify-load-balancer-attributes --load-balancer-arn … --attributes Key=deletion_protection.enabled,Value=false`」。

---

### F6 — **LOW** — `aws-cdk-lib` 2.279.0 對 `aws-cdk` CLI 2.1152.0 落差過大，每次 synth 都噴 feature-flag 警告

- **檔案／行號**：`infra/aws-cdk/package.json:12-20`（`aws-cdk-lib: ^2.180.0`、`aws-cdk: ^2.1000.0`）；lockfile 實際鎖 `aws-cdk-lib=2.279.0`、`aws-cdk=2.1152.0`（相差 873 個 minor）
- **實際**：每次 `npx cdk synth` stderr 都印 `87 feature flags are not configured. Run 'cdk flags --unstable=flags' to learn more.`
- **影響**：唔會今日就壞，但 (a) 新版 `aws-cdk-lib` 嘅功能全部被 flag 閘住；(b) 呢條噪音會**掩蓋真正嘅 synth warning**（例如 `W9008`），令驗收時容易睇漏。
- **建議修法**：喺 `cdk.json` 補 `context` 開啟所需 feature flags，或將 `aws-cdk` CLI 版本同 `aws-cdk-lib` 對齊（例如同 minor 系列），並喺 README 記錄點解配對。

---

## 3. 必查項逐項結果

### 3.1 必查項 1 — 自己重跑（npm ci / synth / tsc / npm test）

- `npm ci` → **exit 0**，`added 301 packages, and audited 324 packages in 2s`，`found 0 vulnerabilities`；`package-lock.json` 存在、`lockfileVersion = 3`。**符合作者聲稱**。
- `npx tsc --noEmit` → **exit 0**，無輸出。**符合**。
- `npx cdk synth --quiet` → default / `-c stage=dev` / `-c stage=staging` / `-c stage=prod` 全部 **exit 0**。**符合**（注意作者只列 default/dev/prod，我額外跑咗 staging，一樣 exit 0）。
- `npm test` → **24 passed / 24 total，3 suites passed**。**數量 ≥ 作者聲稱嘅 24，等於 24。**

逐 test 名（我 `--verbose` 實跑輸出）：

```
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
PASS test/app.test.ts
  ✓ synthesizes the default dev application without AWS credentials or account context
```

### 3.2 必查項 2 — 多環境隔離（我自己 diff，唔信作者個 test）

我逐個 resource type 抽「具名物理屬性」，三個 stage 互相比對：

| Resource type | 具名屬性 | dev | staging | prod | 碰撞 |
|---|---|---|---|---|---|
| `AWS::EC2::SecurityGroup` | `GroupName` | `open-lemontree-dev-{alb,api,database,web}` | `-staging-…` | `-prod-…` | **0** |
| `AWS::RDS::DBInstance` | `DBInstanceIdentifier` | `open-lemontree-dev` | `-staging` | `-prod` | **0** |
| `AWS::SecretsManager::Secret` | `Name` | `open-lemontree/{dev}/{postgres,jwt,application-urls}` | `/staging/` | `/prod/` | **0** |
| `AWS::Logs::LogGroup` | `LogGroupName` | `/open-lemontree/dev/{api,web}` | `/staging/` | `/prod/` | **0** |
| `AWS::ECS::Cluster` | `ClusterName` | `open-lemontree-dev` | `-staging` | `-prod` | **0** |
| `AWS::ECS::Service` | `ServiceName` | `open-lemontree-dev-{api,web}` | `-staging-…` | `-prod-…` | **0** |
| `AWS::ECS::TaskDefinition` | `Family` | 同上 | 同上 | 同上 | **0** |
| `AWS::ElasticLoadBalancingV2::LoadBalancer` | `Name` | `open-lemontree-dev` | `-staging` | `-prod` | **0** |
| `AWS::ServiceDiscovery::PrivateDnsNamespace` | `Name` | `open-lemontree-dev.internal` | `-staging.internal` | `-prod.internal` | **0** |
| `AWS::S3::Bucket` | `BucketName` | 預設唔建立（CDK 全域唯一生成名） | 同左 | 同左 | **0** |

**結論：跨 stage 物理名碰撞 = 0；42 個具名資源全部 stage-scoped。AC-4「零碰撞」在 template 層成立。**（呢個結論係我自己用 Python 逐個 logical id／物理名比對得出，冇只信作者個 `isolates stage stack names…` test。）

RDS 安全屬性逐 stage（自己讀）：

| stage | PubliclyAccessible | StorageEncrypted | BackupRetentionPeriod | DeletionProtection | MultiAZ | DeleteAutomatedBackups | DeletionPolicy | UpdateReplacePolicy |
|---|---|---|---|---|---|---|---|---|
| dev | **False** | False | 0 | False | False | True | Delete | Delete |
| staging | **False** | False | 1 | False | False | True | Delete | Delete |
| prod | **False** | **True** | **7** | **True** | **True** | False | **Retain** | **Retain** |

### 3.3 必查項 3 — 安全基線（我自己寫斷言，直接掃 `cdk.out/*.template.json`）

**(a) 5432 開公網掃描（我自己寫，唔係作者個 test）**

```python
# 對 AWS::EC2::SecurityGroup 的 inline ingress + AWS::EC2::SecurityGroup.Ingress
pub   = CidrIp == '0.0.0.0/0' or CidrIpv6 == '::/0'
covers= IpProtocol == '-1' or (FromPort <= 5432 <= ToPort)
```
實際輸出：
```
TOTAL 5432-public hits = 0  (expected 0)
```
全部 SG ingress（dev／staging／prod 三個 template 都一樣）：
```
AlbSecurityGroup : 0.0.0.0/0 tcp 80-80  "HTTP redirect to HTTPS"
                    0.0.0.0/0 tcp 443-443 "Public HTTPS"
ApiSecurityGroup : （無 inline ingress；用 AWS::EC2::SecurityGroup.Ingress，source = ApiSecurityGroup）
WebSecurityGroup : （同上，source = AlbSecurityGroup）
DatabaseSecurityGroup: （source = ApiSecurityGroup, tcp 5432-5432）＋ egress 只留 ICMP 252-86 封鎖
```
→ **5432 只有 SG-to-SG 一條規則，來源係 API SG，冇任何 public CIDR。0 hit。符合作者聲稱。**

**(b) `PubliclyAccessible`**：三個 stage 都係 `PubliclyAccessible: false`（**明確寫咗**，唔係「未設靠 default」）。三個 stage 都顯式設定，符合 AC-3「資料庫唔暴露公網」。

**(c) RDS 在真正私有子網（唔靠 tag）**
我唔止睇 `aws-cdk:subnet-name` tag，仲解析 `AWS::EC2::SubnetRouteTableAssociation` → `AWS::EC2::Route` 資源，逐個 route table 列出實際 route：

| Tier | Route table | Route | 結論 |
|---|---|---|---|
| Public | `VpcPublicSubnet1RouteTable…` | `0.0.0.0/0 → VpcIGWD7BA715C` | 公網出口（ALB/NAT 用） |
| Application | `VpcApplicationSubnet1RouteTable…` | `0.0.0.0/0 → VpcPublicSubnet1NATGateway4D7517AA` | private-with-egress（ECS 用） |
| **Database** | `VpcDatabaseSubnet1RouteTable…` / `VpcDatabaseSubnet2RouteTable…` | **完全冇任何 route** | **真 isolated，零路由** |

`DBSubnetGroup.SubnetIds` = 全部 Database tier 嘅 subnet ref（dev 2 個、prod 3 個），且該 subnet `MapPublicIpOnLaunch: false`。→ **RDS 確實喺零路由嘅 isolated 子網，唔係只靠 tag 聲稱。**

**(d) prod / dev 資料保護**：見 §3.2 表格。prod 三項全開；dev/staging 相反且 `DeletionPolicy=Delete`。**符合。**

**(e) ALB listener**：只有 2 個 listener —
```
port=80  proto=HTTP   default=[{"RedirectConfig":{"Port":"443","Protocol":"HTTPS","StatusCode":"HTTP_301"},"Type":"redirect"}]
port=443 proto=HTTPS  default=[{"TargetGroupArn":{"Ref":"WebTargetGroup…"},"Type":"forward"}]
```
→ 80 **只做 301 redirect，冇任何 80 直轉**；443 係 HTTPS（cert 已掛）。另有 priority 10 嘅 rule 將 `/api/*`、`/api-docs/*`、`/docs*` forward 去 `ApiTargetGroup`。我核對過 Rust 側實際路徑係 `/api/v1/...`（`crates/lt-api/src/routes/*`）、Swagger UI 掛 `/docs` + `/api-docs/openapi.json`，所以 rule 同後端一致。**符合。**

**(f) 明文密碼／context 掃描**：我掃 template 原始 JSON 嘅 `replace-with-a-strong-database-password`、`replace-with-a-random-32-byte-secret`、`POSTGRES_PASSWORD`、`LT_JWT_SECRET=`、`lemon:lemon@`、`password=` → **全部 0 hit**。template 內唯一嘅 password 相關字串係 dynamic reference `{{resolve:secretsmanager:…:SecretString:password::}}`（**無明文值**）。JWT 用 `GenerateSecretString`（64 字元、`excludePunctuation`）。**符合作者聲稱。**

**(g) Secrets Manager 引用方式**：3 個 secret 資源（postgres / application-urls / jwt），容器端：
```
api: Environment=[LT_BIND_ADDR, LT_LOG_FORMAT, RUST_LOG]        ← 全部非敏感
    Secrets =[DATABASE_URL → {Ref: ApplicationUrlsSecret}:DATABASE_URL::,
              LT_MIGRATE_DATABASE_URL → …,
              LT_JWT_SECRET → {Ref: JwtSecret}]
web: Environment=null, Secrets=null
```
→ **敏感值全部經 `Secrets`/`ValueFrom`，零明文入 `Environment`。符合。**（但請留意 F1：`ValueFrom` 指向嘅 secret 內容本身建錯。）

### 3.4 必查項 4 — 環境變數契約一致（DoD-3 核心，我自己抽兩邊 key）

**我嘅抽取方法**：用 PyYAML `safe_load` 直接 parse `docker-compose.yml`（**唔用**作者個 regex test），再對 `cdk.out` template 抽 container `Environment` + `Secrets`。

| | docker-compose.yml（我 parse） | CDK task definition（我讀 template） | 差異 |
|---|---|---|---|
| **api** | `DATABASE_URL`, `LT_BIND_ADDR`, `LT_JWT_SECRET`, `LT_LOG_FORMAT`, `LT_MIGRATE_DATABASE_URL`, `RUST_LOG`（6） | Environment(3) `LT_BIND_ADDR`,`LT_LOG_FORMAT`,`RUST_LOG` ＋ Secrets(3) `DATABASE_URL`,`LT_JWT_SECRET`,`LT_MIGRATE_DATABASE_URL`（6） | **∅（雙向皆空）** |
| **web** | `[]`（compose 完全冇 `environment:` 段） | `Environment=null`, `Secrets=null`（0） | **∅** |
| **postgres** | `POSTGRES_USER`, `POSTGRES_PASSWORD`, `POSTGRES_DB`（3） | 不適用（AWS 冇 postgres container） | 由 RDS `lemon`／generated secret／`lemon` DB 取代 → **合理，唔算 API env 差異** |

`docker-compose.runtime-role.yml`（明確 opt-in override）：`postgres` 加 `LT_APP_DB_PASSWORD`；`api` 改寫 `DATABASE_URL`／`LT_MIGRATE_DATABASE_URL`。
→ CDK **對齊 base Compose owner runtime**（兩個 URL 同一個 generated secret），**唔注入 `LT_APP_DB_PASSWORD`**。作者喺 `VERIFICATION.md` §「Compose 對應與明示差異」同 `README.md` §「Docker Compose 環境變數契約」**有書面明示理由**（CDK 未 provision `lt_app` 角色，注入咗反而會令首次啟動失敗）→ **屬「作者書面明示理由且合理」，不列為差異。**

**結論：DoD-3 環境變數契約 PASS，key 差異清單為空。**（`LT_EE_LICENSE` 屬 opt-in 額外掛載點，作者已明示「待 M00-US-008 對齊」，不算違約。）

### 3.5 必查項 5 — 零 AWS 業務硬編碼

```bash
grep -rnE "[0-9]{12}|us-east-1|us-west-2|ap-southeast|eu-west|\.com/|\.invalid" lib/ config/ bin/
# → bin/app.ts:26:  domainName: optionalString(app,'domainName') ?? `${stage}.open-lemontree.example.invalid`
```
只有一處：`.example.invalid` 預設網域 —— 係 RFC 2606 保留域名，且**可經 `-c domainName=` 覆寫**，屬 synth 用預設值而非業務硬編碼。`Stack` 用 `process.env.CDK_DEFAULT_ACCOUNT`／`CDK_DEFAULT_REGION`，**無帳戶／region 字面值**。ECR 映像 URI 經 context `apiImageUri`／`webImageUri` 傳入（預設 `open-lemontree/api:latest`）。

**`stage` 非法值處理（我自己實跑，唔止讀 code）**：
```
stage='production' -> EXIT=1  Error(`Unsupported stage "production"; expected dev, staging, or prod.`)
stage='PROD'       -> EXIT=1  Error(`Unsupported stage "PROD"; expected dev, staging, or prod.`)
stage='qa'         -> EXIT=1  Error(`Unsupported stage "qa"; expected dev, staging, or prod.`)
stage=''           -> EXIT=1  Error(`Unsupported stage ""; expected dev, staging, or prod.`)
```
→ **唔會靜默 fallback 到 prod（亦唔會 fallback 到 dev），fail loud 且訊息清晰。符合要求。**

（但見 F3：`imageFromEcrUri` 剝 registry 係另一種隱形硬編碼 —— 佢硬編碼咗「ECR URI 一定同 stack 同帳戶同 region」。）

### 3.6 必查項 6 — CI（`.github/workflows/ci.yml`）

```bash
diff -u /tmp/lt-base-us-009/.github/workflows/ci.yml .github/workflows/ci.yml
```
```diff
@@ -117,3 +117,6 @@
       - name: cdk synth
         run: npx cdk synth --quiet
         working-directory: infra/aws-cdk
+      - name: CDK Assertions security baseline
+        run: CI=1 npm test -- --watchAll=false
+        working-directory: infra/aws-cdk
```

| 檢查 | 結果 |
|---|---|
| ① 有冇 `npm test` 步驟 | ✅ 有（`CI=1 npm test -- --watchAll=false`） |
| ② 真會唔會跑 | ✅ `if: ${{ hashFiles('infra/aws-cdk/package.json') != '' }}` — `infra/aws-cdk/package.json` 存在 → 條件成立 → job 會行（`needs: rust` 需 rust job 綠） |
| ③ `package-lock.json` | ✅ 存在（`lockfileVersion=3`），`npm ci` 不會硬失敗 |
| ④ 有冇改動其他 job | ❌ **零改動**（diff 只有上述 3 行新增，`rust`／`frontend` job 完全不變） |

**額外驗證**：我喺**乾淨環境**（冇 `cdk.context.json`、冇 AWS 憑據、`AWS_CONFIG_FILE=/dev/null`）重跑 CI 嘅 synth：
```
env -u AWS_PROFILE AWS_CONFIG_FILE=/dev/null AWS_SHARED_CREDENTIALS_FILE=/dev/null \
    AWS_EC2_METADATA_DISABLED=true npx cdk synth --quiet
EXIT=0
→ literal 帳戶 ID 出現次數 = 0 ；"Ref": "AWS::AccountId" 出現次數 = 4
```
→ **CI 路徑真係跑得通**，而且證實 F3 所述：有憑據同無憑據嘅 template 唔同。

### 3.7 必查項 7 — `scripts/verify-deploy.sh`（我真讀 + 真跑，唔係只 echo）

`shellcheck` → exit 0、無輸出；`bash -n` → exit 0。

五個分支實跑結果：

| # | 情境 | 實際輸出 | Exit |
|---|---|---|---|
| a | 顯式 URL，本機 HTTP server 對 `/health` 回 **200** | `VERIFY_DEPLOY=START stage=dev url=http://127.0.0.1:8181/health` →（前兩次連線超時）→ `VERIFY_DEPLOY=PASS stage=dev attempt=3 status=200` | **0** ✅ |
| b | **唔傳 URL** → 必須由 Stack output 取（用 stub `aws` 代替真 CLI，**無任何 AWS 呼叫**） | stub log：`STUB_AWS_CALLED: cloudformation describe-stacks --stack-name OpenLemontree-staging --query Stacks[0].Outputs[?OutputKey==\`HttpsUrl\`].OutputValue --output text` → 腳本組出 `https://127.0.0.1:8181/health` 並真的 curl 佢 | ✅ **確認讀 Stack output** |
| c | 冇參數 | 印 usage + `Uses the OpenLemontree-<stage> HttpsUrl stack output when URL is omitted.` | **2** ✅ |
| d | 非法 stage `bogus` | 同上 usage | **2** ✅ |
| e | 本機 server 對 `/health` 回 **404** | 30 次 `VERIFY_DEPLOY=WAIT attempt=N status=404` → `VERIFY_DEPLOY=FAIL stage=dev expected=200 last_status=404` | **1** ✅ |

逐條對應要求：① 係（b 證實）；② 係（a／b 證實真打 `/health`）；③ 係（c／d／e 全部非零 exit）；④ 係（`--connect-timeout 5 --max-time 10`，加 30 次 × `sleep 10` ≈ 上限 10 分鐘，與 `DEPLOY.md:88` 描述一致）。
→ **腳本係真嘅，唔係假 echo。PASS。**

### 3.8 必查項 8 — Rust 零回歸

| 指令 | Exit | 結果 |
|---|---|---|
| `cargo fmt --all --check` | **0** | 無輸出 |
| `cargo clippy --workspace --all-targets -- -D warnings` | **0** | `grep -cE '^(warning\|error)'` = **0** |
| `cargo test --workspace` | **0** | **145 passed / 0 failed / 0 ignored** |

逐 binary 合計（我由 `cargo test` 輸出自行加總，非引用作者表格）：
```
0,3,0,0,0,5,3,8,9,12,18,18,1,14,2,10,1,0,3,0,3,0,6,0,3,0,4,0,4,8,8,0,2,0,0,0,0,0,0,0,0,0,0,0
→ TOTAL passed = 145
```
**= baseline 145，零回歸、零下跌。符合作者聲稱。**
（crates/ 相對 baseline 係零 diff，worktree 亦無 stale target 目錄問題；本次亦冇 rsync 任何嘢入嚟。）

### 3.9 必查項 9 — 禁區比對（vs `/tmp/lt-base-us-009/`）

```bash
diff -rq /tmp/lt-base-us-009/crates      crates      # → 無輸出
diff -rq /tmp/lt-base-us-009/web-admin  web-admin  # → 無輸出
diff -rq /tmp/lt-base-us-009/prototype  prototype  # → 無輸出
diff -rq /tmp/lt-base-us-009/openapi    openapi    # → 無輸出
diff -rq /tmp/lt-base-us-009/docker     docker     # → 無輸出
diff -rq /tmp/lt-base-us-009/scripts    scripts    # → 無輸出
diff -rq /tmp/lt-base-us-009/spikes     spikes     # → 無輸出
diff -rq /tmp/lt-base-us-009/docs       docs       # → 無輸出
diff /tmp/lt-base-us-009/README.md            README.md            # → identical
diff /tmp/lt-base-us-009/ENGINEERING.md       ENGINEERING.md       # → identical
diff /tmp/lt-base-us-009/docker-compose.yml   docker-compose.yml   # → identical
diff /tmp/lt-base-us-009/docker-compose.runtime-role.yml docker-compose.runtime-role.yml # → identical
diff /tmp/lt-base-us-009/.env.example         .env.example         # → identical
diff /tmp/lt-base-us-009/.dockerignore        .dockerignore        # → identical
diff /tmp/lt-base-us-009/.gitignore           .gitignore           # → identical
```
→ **禁區全部零差異**（含 `docs/**`，並無 coordinator 帳檔被改動）。`ci.yml` **只有 3 行新增**（見 §3.6）。

**不應入庫嘅檔案**：
```bash
git status --short --ignored infra/
?? infra/                                  ← 全部新檔，待 commit
!! infra/aws-cdk/cdk.context.json         ← 已 gitignore ✅（內含真實 account ID + AZ）
!! infra/aws-cdk/cdk.out/                  ← 已 gitignore ✅
!! infra/aws-cdk/node_modules/             ← 已 gitignore ✅
git check-ignore -v → infra/aws-cdk/.gitignore:1 node_modules/ / :2 cdk.out/ / :3 cdk.context.json
```
→ **無 `*.log`、無 `cdk.out`、無 `node_modules` 漏網**；`cdk.context.json`（含 `<aws-account-id>`）已被 gitignore，唔會入庫。根目錄亦**冇**殘留 `package-lock.json`（`VERIFICATION.md:253` 嘅聲稱屬實）。
唯一注意：`infra/aws-cdk/.gitignore` 有 `*.js` ＋ `!jest.config.js`——`jest.config.js` 靠 negation 保留，正確。

### 3.10 必查項 10 — 假綠掃描

```bash
grep -rnE "\.skip|\.only|xit\(|xtest|expect\(true\)|toBeTruthy\(\)|TODO|FIXME" infra/aws-cdk/{test,lib,bin,config}/
# → 唯一命中係 test/infrastructure.test.ts:117 嘅 test 名稱字串 "…never compose placeholder plaintext"（唔係 skip/only）
```
- **冇 `test.skip` / `xit` / `.only` / `expect(true)` / 空 test / 只有 snapshot 唔斷言語意。**
- `it(` / `it.each(` 宣告 22 處，`expect(` 出現 3+60+20 = 83 處 → 每個 test 都有實質斷言。
- **假綠風險唔係「冇斷言」，而係「斷言錯嘢」**：F3 所述 `not.toContain('123456789012')` 係結構性無法失敗嘅 placebo 斷言。
- **`VERIFICATION.md` 逐句對照我實測**：

| VERIFICATION.md 聲稱 | 我實測 | 結論 |
|---|---|---|
| `npm ci` → `added 301 packages in 2s` | `added 301 packages, and audited 324 packages in 2s` | ✅ 相符 |
| `package-lock.json` 存在、lockfileVersion=3 | 一致 | ✅ |
| `aws-cdk-lib=2.279.0`、`aws-cdk=2.1152.0` | 完全一致 | ✅ |
| default/dev/prod synth exit 0 | 一致（staging 亦 exit 0） | ✅ |
| prod synth 無 warning | prod stderr 只有 CLI 雜訊，無 `W9008` | ✅ |
| `npx tsc --noEmit` 無輸出／exit 0 | 一致 | ✅ |
| `shellcheck scripts/verify-deploy.sh` 無輸出／exit 0 | 一致 | ✅ |
| `bash -n` exit 0 | 一致 | ✅ |
| `verify-deploy.sh` usage_guard_exit=2 | 一致（我另外測咗 5 個分支） | ✅ |
| `24 tests passed`、3 suites | 一致 | ✅ |
| Rust 145 → 145、diff 0 | 一致 | ✅ |
| 5432 public hits = 0、明文 hits = 0 | 一致 | ✅ |
| **冇假稱已部署** | VERIFICATION.md §「未驗證聲明」明確列明真 AWS deploy／`/health` 200／首次初始化／rolling／destroy／GitHub runner 全部未驗證 | ✅ **誠實，唔構成假綠** |
| **（遺漏）** | **冇任何一項驗過 dynamic reference 嘅 json-key 存在性 → 漏咗 F1** | ❌ **缺口** |

### 3.11 必查項 11 — DoD 逐條

見 §1.2。補充 DoD-5 細節：`DEPLOY.md` §2 嘅 `cdk diff` 有實際命令（連 5 個 `-c` 參數）同檢查重點清單；§6 有 6 步 rolling，含 `aws ecs describe-services` 觀察命令、circuit breaker 行為、CloudWatch log group 路徑、以及「migration 回退唔可以靠舊映像自動 undo」嘅提醒。→ **有實質步驟，唔係空頭支票。**

### 3.12 必查項 12 — 自己搵新問題

F1–F6 全部係我自己發現（唔係轉述作者報告）。其中 F1、F2、F4、F5、F6 喺作者嘅 `VERIFICATION.md` 完全冇提及。

### 3.13 必查項 13 — AC-2 真 AWS deploy

按 coordinator 既定政策，**唔准單憑「冇 AWS 憑證」判 FAIL**。但我確認咗：
- 作者**冇假稱**已 deploy（VERIFICATION.md §「未驗證聲明」明確否認）→ **唔構成 BLOCKER**。
- **然而** AC-2 嘅 FAIL 係基於 **F1 呢個 template 缺陷**（我已用 synth 產物證實），**唔係**基於冇憑證。即使有憑證，`cdk deploy` 都會失敗。

---

## 4. 未驗證清單（真 AWS 部分）

以下項目**本 review 無法驗證**，全部因為環境冇 AWS 憑證（我亦主動唔呼叫 AWS）：

| # | 未驗證項 | 對應 AC/DoD | 狀態 |
|---|---|---|---|
| 1 | `cdk bootstrap` | AC-2 | 未驗證 |
| 2 | 真實 `cdk deploy`（含 `ApplicationUrlsSecret` 建立時 dynamic reference 解析） | AC-2 | 未驗證 —— **但 F1 已證明會失敗** |
| 3 | Stack outputs 喺真實帳戶嘅 `HttpsUrl` 值 | AC-2 | 未驗證 |
| 4 | `/health` 回 HTTP 200（真 ALB → ECS → nginx → API → RDS 全鏈路） | AC-2 | 未驗證（`verify-deploy.sh` 已證明腳本邏輯正確） |
| 5 | 首次初始化流程（`/#/w/setup` 建首位 admin／門店／倉庫） | AC-2 | 未驗證（`DEPLOY.md` §4 有步驟） |
| 6 | `cdk destroy` 真實執行（dev／staging） | AC-4 | 未驗證（F2／F4 指出口徑問題） |
| 7 | 真實 `cdk diff` 輸出（AC-3 嘅 encryption／backup／deletion protection／2 tasks 有冇真係出現喺 diff） | AC-3 | 未驗證 |
| 8 | ECS rolling update 實跑（circuit breaker 自動 rollback） | DoD-5 | 未驗證（template 層 DeploymentConfiguration 已驗） |
| 9 | GitHub Actions hosted runner 真實執行 `cdk-synth` job | DoD-2 | 未驗證（乾淨環境 synth + CI 原文 test 指令已本地跑通） |
| 10 | ACM DNS validation ＋ Route53 alias 自動建立（真 DNS） | AC-2 | 未驗證 |
| 11 | ECR image pull 真實權限（execution role 對 ECR repo 嘅 ARN 授權） | AC-2 | 未驗證（見 F3 問題 B） |
| 12 | 真實 prod `maxAzs=3`／3 NAT（CI env-agnostic synth 只得 2 AZ） | AC-3 | 未驗證 |

---

## 5. 建議修復次序

1. **F1（BLOCKER）** — 改用 `database.dbInstanceEndpointAddress` / `dbInstanceEndpointPort` 組 URL，只留 `username`／`password` 做 dynamic reference；**並加一個「dynamic reference json-key ⊆ secret 實際 key 集合」嘅 regression test**（呢個 test 先係今次漏咗 F1 嘅直接原因）。
2. **F3（MEDIUM）** — 修正 account／region 斷言（結構性、唔比對字面值）；`imageFromEcrUri` 保留完整 registry 或喺 account／region 不一致時擲錯；允許 `@sha256:` digest。
3. **F2（MEDIUM）** — 改正 `DEPLOY.md` §7 嘅 force-delete 描述，並補「重建同名 secret 前要手動清理」指引。
4. **F4／F5／F6（LOW）** — `SkipFinalSnapshot`、ALB deletion protection 文档化、CDK lib/CLI 版本對齊。

---

## 6. 覆核聲明

- 本 review **冇**改動任何 code／infra／測試／`docs/**`／`docker-compose*.yml`／`.env*`／`README.md`／`ENGINEERING.md`；**冇** `git add`／`commit`／`push`／`stash`；**冇**刪檔。
- 本次唯一寫入 repo 嘅檔案係 `reports/M00-US-009-review.md`（本檔）。分析用嘅臨時 script／synth 產物全部放喺 repo 之外（`/private/tmp/...` 及 `/tmp/cdkout-*`）。
- 所有數字（24 tests、145 Rust tests、5432 hits=0、碰撞=0、env key 差異=∅、禁區 diff=0）均為**我自己重跑**嘅輸出，唔係引用作者報告。

---
---

# 第二輪收口驗證（Round 2 — closing verification）

日期：2026-12-28　驗證者：review worker（`orca_session_id:6778216b-a309-44a1-9b8d-b82003b33be8`）
被驗版本：`infra/aws-cdk/**` ＋ `.github/workflows/ci.yml`（rsync 入嚟嘅修復版）
方法：**F1–F6 每條結論全部由我自己重跑／自己抽 template 得出**，唔引用作者 `REMEDIATION.md`／`VERIFICATION.md` 內任何數字；作者報告只用嚟做對照同「有冇漏咗聲明」嘅檢查。

---

## 0. 執行摘要

| # | 首輪 finding | 第二輪判定 | 一句理由 |
|---|---|---|---|
| **F1** | BLOCKER — RDS secret 讀唔存在嘅 JSON key | **通過** | 3 個 stage 實抽：master secret 可用 key = `['password','username']`，被引用 key = `['password','username']`，**missing = `[]`**；host/port 來自 `Fn::GetAtt Endpoint.Address/Port`，dbname 係字面 `/lemon` |
| **F2** | MEDIUM — DEPLOY.md 錯稱 Secrets 會自動 force-delete | **通過** | 3 個 template **冇** `ForceDelete` property；DEPLOY.md §7 已改寫成「排程刪除（預設 30 日 recovery window）＋ 可選手動 `--force-delete-without-recovery` 清理」 |
| **F3** | MEDIUM — placebo 斷言／registry 被改寫／唔支援 digest | **通過** | placebo 斷言已換成結構性斷言；我自己 4 種 image 輸入實測（default／跨帳戶／跨 region／digest）全部保留原 host 同 `@sha256:` |
| **F4** | LOW — 非 prod 應無 final snapshot | **通過（template 層）／ live `cdk destroy` 未能獨立確認** | 作者「CFN 拒絕 `SkipFinalSnapshot`」嘅講法**我獨立重現咗**；非 prod 實測 `DeletionPolicy=Delete`＋`DeleteAutomatedBackups=true`；但真實 destroy 行為無 AWS 憑證無法實跑 |
| **F5** | LOW — prod ALB deletion protection | **通過** | 實測 `LoadBalancerAttributes.deletion_protection.enabled` = dev/staging `false`、prod `true`；README Preset 表＋DEPLOY.md §7 已寫；測試存在 |
| **F6** | LOW — 版本對齊／feature flags／警告 | **通過** | `aws-cdk-lib=2.279.0`、`aws-cdk=2.1152.0` 精確鎖定；`cdk.json` 109 個 context key 全列；我重跑 4 個 stage synth **exit 0、warning = 0、unconfigured feature flags = 0** |

**新 finding：N1（LOW）、N2（LOW）、N3（INFO）——冇新嘅 BLOCKER／MEDIUM。**（詳見 §7）

---

## 1. F1 — RDS secret JSON key 契約　**通過**

### 1.1 我自己由 `cdk.out` template 抽取（唔係睇測試）

```text
dev      available_keys=['password','username']  referenced_keys=['password','username']  MISSING=[]
staging  available_keys=['password','username']  referenced_keys=['password','username']  MISSING=[]
prod     available_keys=['password','username']  referenced_keys=['password','username']  MISSING=[]
         GetAtt used in ApplicationUrlsSecret=[('DatabaseB269D8BB','Endpoint.Address'),('DatabaseB269D8BB','Endpoint.Port')]
         literal '/lemon' present = True
         whole-template SecretString refs = ['password','username']
```

- master secret：`GenerateSecretString.SecretStringTemplate = {"username":"lemon"}` ＋ `GenerateStringKey = "password"` → 可用 key **只有** `password`／`username`。
- `ApplicationUrlsSecret`（L1 `CfnSecret`）嘅 `SecretString` 係 `Fn::Join` 出嚟嘅字串，dynamic reference 指向 `{"Ref": "DatabaseSecretAttachmentE5D1B020"}`（即 master secret 嘅 SecretId），key 只有 `username`／`password`。
- host = `Fn::GetAtt [DatabaseB269D8BB, Endpoint.Address]`、port = `Fn::GetAtt [DatabaseB269D8BB, Endpoint.Port]`、dbname = 字面 `/lemon` → **完全唔喺 secret 裡面**。
- **全 template 掃描**：任何 `SecretString:<key>` 只剩 `password`／`username`（3 個 stage 都係）。

### 1.2 新測試係真斷言（mutation test 證明）

我喺 repo 外嘅一份 `infra/aws-cdk` 副本（`/tmp/rt2/mut/wt/infra/aws-cdk`）**故意重新引入首輪個 bug**（host/port/dbname 改回 secret JSON key）：

```text
mutation = 重新引入 SecretString:host|port|dbname
  → ✕ references only real RDS secret keys and builds host port and dbname outside secrets
  → Tests: 1 failed, 29 passed, 30 total
```

即係話：**呢條測試真係捉得到 F1 個缺陷，唔係 placebo。**（未改動嘅 baseline 副本：30/30 通過。）

### 1.3 我自己核對 runtime 語意（避免「template 啱但 deploy 錯」）

- ECS 側 `ValueFrom = {"Ref":"ApplicationUrlsSecret"}:DATABASE_URL::` — 呢個形狀同 CDK 自己 `ecs.Secret.fromSecretsManager(secret, 'jsonKey')` 產生嘅完全一致；CDK L2 `Secret.secretArn = getResourceArnAttribute(resource.ref, …)`，即 **CDK 本身假設 `Ref(AWS::SecretsManager::Secret)` 就係 secret ARN**（AWS 對 `AWS::SecretsManager::Secret` 嘅 `Ref` 回傳值）。
- IAM：`ApiTaskDefinitionExecutionRole` 只授權 `secretsmanager:GetSecretValue/DescribeSecret` on `{"Ref":"ApplicationUrlsSecret"}` 同 `{"Ref":"JwtSecretB8834B39"}` → task 只需 application-urls ＋ jwt，**唔需要** master secret（master secret 由 CFN service 角色喺部署時解析 dynamic reference）→ 權限最小化，冇回歸。

**判定：通過。**（live 部署後 secret 內容仍未驗證，見 §8。）

---

## 2. F2 — Secrets Manager 刪除口徑　**通過**

```text
template 出現 "ForceDelete" 次數：dev=0  staging=0  prod=0
DEPLOY.md:135 「Secrets Manager 實際係排程刪除（預設 30 日 recovery window），唔係即時 force-delete。」
DEPLOY.md:138-143 手動清理命令 aws secretsmanager delete-secret --force-delete-without-recovery
```

- 冇任何「CloudFormation 會自動 force-delete」嘅殘留聲稱（只有 `REMEDIATION.md` 記錄「已移除該聲稱」）。
- 手動清理被明確標示為**可選嘅重建前人工步驟**，唔會令人誤以為 template 自動做。
- 對象 secret 名（`postgres` / `application-urls` / `jwt`）同 template 實際名稱一致。

**判定：通過。**（真實 destroy 後 secret 嘅 30 日狀態仍未能實測。）

---

## 3. F3 — registry 保留／digest／真斷言　**通過**

### 3.1 我自己 4 種 image 輸入實測（直接 build stack 抽 `Image`）

```text
default      → {"Fn::Join":["",[{"Ref":"AWS::AccountId"},".dkr.ecr.",{"Ref":"AWS::Region"},".",{"Ref":"AWS::URLSuffix"},"/open-lemontree/api:latest"]]}
cross-account→ {"Fn::Join":["",["999999999999.dkr.ecr.eu-west-1.",{"Ref":"AWS::URLSuffix"},"/open-lemontree/api:v1"]]}
cross-region → {"Fn::Join":["",["111111111111.dkr.ecr.ap-southeast-2.",{"Ref":"AWS::URLSuffix"},"/open-lemontree/api:v2"]]}
digest       → {"Fn::Join":["",["111111111111.dkr.ecr.eu-west-1.",{"Ref":"AWS::URLSuffix"},"/open-lemontree/api@sha256:aaaa…(64 hex)"]]}
```

- 預設 URI：**零** 12 位帳戶 literal、**零** 具體 region literal，全部係 `AWS::AccountId`／`AWS::Region`／`AWS::URLSuffix` pseudo reference。
- 跨帳戶 `999999999999`、跨 region `ap-southeast-2` **原樣保留**（`fromRepositoryAttributes` 用 URI 自己嘅 account/region 砌 ARN），冇被改寫成 stack 帳戶／region。
- digest 用 `@sha256:`（唔係 `:sha256:`）—— CDK 2.279.0 嘅 `repositoryUriForTagOrDigest` 對 `sha256:` 前綴會轉成 `@` 形式。

### 3.2 無憑證（CI 式）synth 實測

用**完全冇 AWS 憑證**嘅環境（`AWS_CONFIG_FILE=/dev/null AWS_SHARED_CREDENTIALS_FILE=/dev/null AWS_PROFILE=nonexistent AWS_EC2_METADATA_DISABLED=true`）跑 synth：

```text
literal 12-digit accounts = []
"Ref": "AWS::AccountId"  出現 6 次
"Ref": "AWS::Region"     出現 38 次
exit = 0
```

### 3.3 placebo 斷言已換成真結構性斷言

`test/infrastructure.test.ts:61-70` 由「比對固定 `123456789012`／`us-east-1`」改成：12 位帳戶 literal = 0、具體 region literal = 0、必須出現 `"Ref":"AWS::AccountId"` 同 `"Ref":"AWS::Region"`。

### 3.4 mutation test 證明 3 條 image 測試係真斷言

```text
mutation = 令 imageFromEcrUri 唔再保留 registry host（退回用 stack 帳戶／region）
  → ✕ preserves a cross-account ECR registry instead of rewriting it to the stack account
  → ✕ preserves a cross-region ECR registry instead of rewriting it to the stack region
  → ✕ supports an ECR digest URI without converting it to a mutable tag
  → Tests: 3 failed, 27 passed, 30 total
```

**判定：通過。**（跨帳戶 ECR pull 真實授權仍需真帳戶驗證。）

---

## 4. F4 — 非 prod 唔留 final snapshot　**通過（template 層）／ live destroy 未能獨立確認**

### 4.1 作者「CFN 拒絕 `SkipFinalSnapshot`」嘅講法：我獨立重現咗

我自己做咗一個獨立 probe（repo 外 `/tmp/rt2/f4test/app.js`）：`rds.DatabaseInstance` ＋ `removalPolicy: DESTROY` ＋ `cfn.addPropertyOverride('SkipFinalSnapshot', true)`，然後 synth：

```text
validation-report.json → CloudFormation Validate 1.17.1
  ruleName: F3002
  description: "SkipFinalSnapshot: Additional properties are not allowed ('SkipFinalSnapshot' was unexpected)"
  severity: warning
  violatingConstructs: F4Probe/Db/Resource (aws-cdk-lib.aws_rds.CfnDBInstance)  propertyPaths: ["Properties.SkipFinalSnapshot"]
```

**同時**用兩個 AWS 官方 schema 來源（離線下載，無任何 AWS API 呼叫）交叉核對：

```text
registry schema  aws-rds-dbinstance.json → 101 個 properties，冇 SkipFinalSnapshot
classic spec     AWS::RDS::DBInstance     →  81 個 properties，冇 SkipFinalSnapshot
classic spec     全 2186 個 resource type →  0 個有 SkipFinalSnapshot property
```

→ **`SkipFinalSnapshot` 根本唔係 `AWS::RDS::DBInstance` 嘅合法 CFN property**（呢個係 `cdk` CLI / `aws rds` CLI 層面嘅參數，唔係 template property）。作者嘅技術判斷**正確**，唔加呢個 override 係啱嘅。

### 4.2 而家實際用嘅做法：`DeletionPolicy`

CDK 對 `RemovalPolicy` 嘅映射（`aws-cdk-lib` 內 `core` 嘅 removal policy 對照表）：`DESTROY → DeletionPolicy: Delete`、`RETAIN → Retain`、`SNAPSHOT → Snapshot`；而 `AWS::RDS::DBInstance` 喺 CDK 嘅 SNAPSHOT 支援清單入面。CFN 語意：`DeletionPolicy: Delete` = 刪資源同內容、**唔**做 final snapshot；`Snapshot` = 先做 snapshot 再刪。

我逐 stage 實測（自己讀 template）：

```text
dev      DeletionPolicy=Delete  UpdateReplacePolicy=Delete  SkipFinalSnapshot=<UNSET>  DeleteAutomatedBackups=True   DeletionProtection=False  StorageEncrypted=False  BackupRetention=0     MultiAZ=False
staging  DeletionPolicy=Delete  UpdateReplacePolicy=Delete  SkipFinalSnapshot=<UNSET>  DeleteAutomatedBackups=True   DeletionProtection=False  StorageEncrypted=False  BackupRetention=1     MultiAZ=False
prod     DeletionPolicy=Retain  UpdateReplacePolicy=Retain  SkipFinalSnapshot=<UNSET>  DeleteAutomatedBackups=False  DeletionProtection=True   StorageEncrypted=True   BackupRetention=7     MultiAZ=True
ALB deletion_protection.enabled：dev=false  staging=false  prod=true
```

→ 非 prod：**冇** final snapshot、**冇** automated backup 殘留（`deleteAutomatedBackups=true`）、`DeletionProtection=false`（唔阻手動刪）。
→ prod：`Retain` ＋ `DeletionProtection=true` ＋ backup 7 日，資料唔會被 `destroy` 誤刪。

### 4.3 mutation test

```text
mutation = 加返 SkipFinalSnapshot override
  → ✕ avoids non-production final snapshots with Delete instead of an invalid SkipFinalSnapshot override
  → Tests: 1 failed, 29 passed, 30 total
```

### 4.4 我嘅判定同理由

- **模板層：通過。**「非 prod destroy 唔留 final snapshot」呢個目標，用 `DeletionPolicy=Delete`（而非無效嘅 `SkipFinalSnapshot`）達成，語意同 CFN 官方一致，而且有對應 regression test。
- **Live 層：未能獨立確認。** 真實 `cdk destroy` 會唔會因為 RDS service 端行為（例如 automated backup 嘅最後一份、或 `DeletionProtection` 殘留）而留下嘢，**必須有 AWS 憑證先驗得到**；本 review 無 AWS 憑證，亦唔會呼叫 AWS。
- 另外提醒（唔算缺陷、只係 operator 須知）：非 prod 銷毀後 Secrets Manager 係**排程刪除（30 日）**，唔係即時消失，所以「重建同名 stack」前要手動清理（DEPLOY.md §7 已寫）。

---

## 5. F5 — prod ALB deletion protection　**通過**

```text
dev      LoadBalancerAttributes: deletion_protection.enabled = "false"
staging  LoadBalancerAttributes: deletion_protection.enabled = "false"
prod     LoadBalancerAttributes: deletion_protection.enabled = "true"
```

- 實作：`lib/open-lemontree-stack.ts` `new elbv2.ApplicationLoadBalancer(..., deletionProtection: isProd)`。
- 文件：`README.md` Stage Preset 表有「ALB deletion protection｜false｜false｜**true**」一行；`DEPLOY.md` §7 明寫 prod 有 `deletion_protection.enabled=true` ＋ 停用命令 `aws elbv2 modify-load-balancer-attributes --attributes Key=deletion_protection.enabled,Value=false`。
- 測試：`test/infrastructure.test.ts:138-146`（三 stage 斷言）。
- mutation test：把 `deletionProtection` 改成 `isProd && !MUT` → 只有 `✕ enables ALB deletion protection only in prod` 失敗（1 failed / 29 passed）→ 測試真係守得住 prod。

**判定：通過。**

---

## 6. F6 — 版本／feature flags／警告　**通過**

### 6.1 版本

```text
package.json: "aws-cdk-lib": "2.279.0"   "aws-cdk": "2.1152.0"    （精確版本，冇 ^）
```

### 6.2 Feature flags

`cdk.json` context **109 個 key**（我自己 `python json.load` 數：109），全部 boolean 除兩個非 boolean：

```text
'@aws-cdk/core:defaultCrossStackReferences': 'weak'
'@aws-cdk/core:target-partitions': 'aws,aws-cn'      ← 見新 finding N1
```

### 6.3 我自己重跑 4 個 stage synth（警告數）

```text
stage=default exit=0 warnings=0 unconfigured_feature_flags=0
stage=dev     exit=0 warnings=0 unconfigured_feature_flags=0
stage=staging exit=0 warnings=0 unconfigured_feature_flags=0
stage=prod    exit=0 warnings=0 unconfigured_feature_flags=0
```

（每次都係**獨立 `-o` 目錄**，template 名逐個核對：`default→OpenLemontree-dev`、`dev→OpenLemontree-dev`、`staging→OpenLemontree-staging`、`prod→OpenLemontree-prod`，避免 Stage 其實冇切換嘅假綠。）

### 6.4 CloudFormation Validate 報告

```text
dev     : violations=0  suppressed=1  ['CloudFormation-Validate::W9008']（dev 刻意唔加密，已用 aws:cdk:acknowledged-rules 記錄理由）
staging : violations=0  suppressed=1  ['CloudFormation-Validate::W9008']（constructPath = OpenLemontree-staging/...）
prod    : pluginReports = []（零 violations、零 suppressed —— prod 加密，W9008 唔成立）
default : violations=0  suppressed=1  ['CloudFormation-Validate::W9008']（default = dev stage）
```

→ 用嘅係 CloudFormation Validate 真正識得嘅 acknowledged-rule 機制，唔係無效 `cdk acknowledge`，亦冇關掉整個 validation。

**判定：通過**（N1 係另一條、獨立的 LOW 事項，見 §7.1）。

---

## 7. 新 finding

### 7.1 N1（LOW）— `cdk.json` 嘅 `@aws-cdk/core:target-partitions` 寫成**字串**，CDK 要求係**陣列**

**事實**：`cdk.json` 寫 `"@aws-cdk/core:target-partitions": "aws,aws-cn"`（逗號分隔字串）。CDK 嘅 `Stack.regionalFact()` 有硬性檢查（`aws-cdk-lib/core/lib/stack.js`）：

```js
if (partitions !== undefined && !Array.isArray(partitions))
  throw new ValidationError(`TargetPartitionsContextValueInvalid`,
    `Context value '@aws-cdk/core:target-partitions' should be a list of strings, got: ${JSON.stringify(partitions)}`);
```

**我嘅實測（誠實交代，包括一開始嘅誤判）**：

- 我最初懷疑呢個會令 CI 嘅 `npx cdk synth --quiet`（GitHub runner 冇 AWS 憑證）直接爆，所以做咗**完全冇憑證**嘅 CI 模擬：
  `AWS_CONFIG_FILE=/dev/null AWS_SHARED_CREDENTIALS_FILE=/dev/null AWS_PROFILE=nonexistent AWS_EC2_METADATA_DISABLED=true npx cdk synth --quiet` → **exit 0，冇 error**。
- 原因（實測確認）：CDK CLI 就算冇憑證都會提供 `CDK_DEFAULT_REGION`（回落 `us-east-1`），而 `bin/app.ts` 永遠傳 `env.region = process.env.CDK_DEFAULT_REGION` → `Stack.partition` 有 resolved region，**唔會**去查 `target-partitions` → 呢個 flag 現時係**完全 inert**。
- 但只要 stack 變成**真正 env-agnostic**（例如將來 `bin/app.ts` 唔傳 `env.region`，或任何工具／測試將 `cdk.json` 嘅 context 載入 App 而又 build 一個冇 env 嘅 stack），就會**硬失敗**。我實測重現咗：

```text
scratch app（stack 冇 env）＋ repo cdk.json context
  → exit 1
  → «TargetPartitionsContextValueInvalid» Context value '@aws-cdk/core:target-partitions' should be a list of strings, got: "aws,aws-cn"
同一個 app，但 context 改成 JSON 陣列 ["aws","aws-cn"] → exit 0
```

- 順帶一提：Jest 目前**唔讀** `cdk.json`（`cdk.App()` 冇 context），所以 30 條測試唔會爆；但 `test/helpers.ts` 嘅 `synthStage` **正正就係**建一個冇 `env` 嘅 stack —— 即係話，只要有人為咗「令測試同 CI 一致」而把 `cdk.json` context 載入測試 App，全部測試會即刻紅。

**建議修法（一行）**：`cdk.json` 改成 `"@aws-cdk/core:target-partitions": ["aws", "aws-cn"]`（JSON 陣列）。我已驗證：改完之後**完全冇憑證**嘅 synth 由 exit 1 變 exit 0。

**嚴重度：LOW** —— 唔影響現時 CI／本機 synth（同現時交付嘅 template 語意），但係一條「型別錯、靠環境繞過」嘅地雷，同 `REMEDIATION.md:113` 聲稱嘅「明確配置 109 個 context keys」亦唔完全相符。

### 7.2 N2（LOW）— `package.json` 其餘依賴仍然係 `^` range

`"constructs": "^10.4.2"`、`"jest": "^29.7.0"`、`"ts-jest": "^29.2.5"`、`"typescript": "^5.7.2"`、`"@types/*": "^…"`。`aws-cdk-lib`／`aws-cdk` 已精確鎖定（F6 通過），但「全部精確鎖定」嘅講法只適用於嗰兩個。`package-lock.json` 有 lockfile，所以實際安裝版本仍然固定 → 影響有限。**LOW（文件口徑），唔阻收口。**

### 7.3 N3（INFO）— 本機生成嘅 `infra/aws-cdk/cdk.context.json` 帶住真實帳戶號

`infra/aws-cdk/cdk.context.json` 內容係 `{"availability-zones:account=<aws-account-id>:region=ap-southeast-1": [...]}`。該檔已喺 `infra/aws-cdk/.gitignore`（`cdk.context.json`）內，**唔屬交付內容**，所以唔算缺陷；但如果有人 `git add -f` 佢，就會違反 `DEPLOY.md` §1 自己寫嘅「避免帳戶／region 寫入 repo」。建議保持 gitignore，唔好提交。

---

## 8. 總量回歸（本輪全部由我自己重跑）

| 項目 | 指令 | 結果 |
|---|---|---|
| CDK 測試 | `CI=1 npm test -- --watchAll=false --verbose` | **3 suites / 30 passed / 0 failed** |
| 型別 | `npx tsc --noEmit` | exit 0，零輸出 |
| Rust 格式 | `cargo fmt --all --check` | exit 0，零輸出 |
| Rust lint | `cargo clippy --workspace --all-targets -- -D warnings` | exit 0，0 warning / 0 error |
| Rust 測試 | `cargo test --workspace` | exit 0 → **145 passed / 0 failed / 0 ignored**（42 個 binary；baseline 145 **冇跌**） |
| 依賴安裝 | `npm ci`（`infra/aws-cdk`） | 2/2 預算用完；301 packages、0 vulnerability |

---

## 9. 禁區比對（第二輪重做）

| 路徑 | 結果 |
|---|---|
| `docs/**` | IDENTICAL |
| `crates/**` | IDENTICAL |
| `web-admin/**` | IDENTICAL |
| `prototype/**` | IDENTICAL |
| `openapi/**` | IDENTICAL |
| `README.md` | IDENTICAL |
| `ENGINEERING.md` | IDENTICAL |
| `docker-compose.yml`／`docker-compose.runtime-role.yml` | IDENTICAL |
| `.env.example` | IDENTICAL（`.env` 唔存在） |
| `scripts/**`、`docker/**`、`spikes/**` | IDENTICAL（額外自查） |
| `.github/workflows/ci.yml` | **只加 3 行**（`CI=1 npm test -- --watchAll=false`，`working-directory: infra/aws-cdk`），零刪除零修改 |
| `reports/**` | 只有我自己嘅 `M00-US-009-review.md`（本檔） |

---

## 10. 未驗證清單（第二輪更新）

以下仍然**無法**喺本 review 驗證（全部因為無 AWS 憑證；本 review 亦主動唔呼叫 `aws`／`cdk deploy`／`bootstrap`／`destroy`）：

| # | 未驗證項 | 狀態 |
|---|---|---|
| 1 | 真實 `cdk deploy`（dynamic reference 喺部署時解析、`ApplicationUrlsSecret` 內容） | 未驗證（template 層已證 F1 正確） |
| 2 | 真實 `cdk destroy`（dev／staging）後**有冇真係零 final snapshot／零 automated backup 殘留** | **未能獨立確認**（F4 嘅唯一缺口） |
| 3 | Secrets Manager 30 日排程刪除嘅真實狀態／重建撞名 | 未驗證 |
| 4 | ALB `deletion_protection.enabled=true` 喺真帳戶嘅阻擋效果 | 未驗證（template 層已證） |
| 5 | `/health` 200、首次初始化、rolling update、ACM DNS validation、Route53 alias | 未驗證 |
| 6 | 跨帳戶 ECR pull（對方 repo resource policy 授權） | 未驗證（URI 保留已證） |
| 7 | GitHub Actions hosted runner 真實跑 `cdk-synth` job | 未驗證（**但我已用完全冇憑證嘅環境模擬，exit 0**，見 §7.1） |
| 8 | prod 真實 3 AZ／3 NAT | 未驗證（CI 式 env-agnostic synth 只得 2 AZ，README 已寫明） |

---

## 11. 第二輪覆核聲明

- 本輪**冇**改動任何 code／infra／測試／`docs/**`／`crates/**`／`web-admin/**`／`prototype/**`／`openapi/**`／`README.md`／`ENGINEERING.md`／`docker-compose*.yml`／`.env*`；**冇** `git add`／`commit`／`push`／`stash`；**冇**刪檔。
- 唯一寫入 repo 嘅檔案係 `reports/M00-US-009-review.md`（本檔）。所有 scratch（mutation 副本、schema 解壓、probe app、synth 產物）全部放喺 repo 外（`/tmp/rt2/**`）。
- 預算：`infra/aws-cdk npm ci` 2/2；`cargo test --workspace` 2/2；`npx cdk synth` 無上限（本次跑咗 10+ 次）。
- 判定準則：**template 層可以獨立驗證嘅，我全部驗咗並畀出實測輸出**；**只有真 AWS 可以證明嘅，誠實標「未能獨立確認」**，唔會因為作者聲稱已修好就當通過。
- 本輪**新發現嘅問題只有 N1／N2／N3，冇一條足以推翻 F1–F6 嘅收口結論**；F1–F6 六條全部收口。

