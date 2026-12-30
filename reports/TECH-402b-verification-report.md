# TECH-402b worker 交付與驗證報告

已新增 `guides/plugin-quickstart.md`、`guides/enterprise-support.md` 並更新 `guides/README.md`，完成 DoD-2／DoD-3 的文件交付及 README 入口建議。實跑發現現行 `lt-server` 沒有呼叫 `lt_plugins::dispatcher::spawn_worker`，所以原裝 Jewelry GIA 核心 E2E 在事件觸發後失敗；指南已如實記錄，沒有假報通過。直接以真 secret 簽名的接收端測試、Node／Python 驗簽、Scoped Token 讀寫及撤銷均通過；核心派送與成功死信重送仍待程式修復後驗證。

## 第 4.1 節：相對連結與 anchor 核實

自寫 `/tmp/tech402b-check-links.py` 抽取全部 `guides/**/*.md` inline 相對連結，逐個 resolve repo 內 target，並對 Markdown heading 做 GitHub-style anchor 核對。實際輸出：

```text
GUIDE_FILES=5
RELATIVE_LINKS_CHECKED=54
ANCHORS_CHECKED=5
BROKEN=0
```

另檢查 code fence：5 份 guides 全部 balanced；`plugin-quickstart.md` 為 48 個 fence markers。

## 第 4.2 節：指令真跑與實際輸出

沒有執行 root `docker compose`。使用現有 PostgreSQL container 的隔離 schema、當前 source build 的 `lt-server`、示範目錄 Node service；完成後 drop schema。`cargo build -p lt-api --bin lt-server` 實際在 37.27 秒完成，無指令超過 10 分鐘。原裝 `e2e.sh` 從 `/tmp` 隔離 mirror 執行（script 未修改，source 以 symlink 指向本工作區），避免在禁區 `reports/` 寫檔。

### 原裝核心 E2E：真實失敗

```text
CREATE SCHEMA
Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.27s
{"status":"ok","version":"0.1.0","database":{"status":"ok","latency_ms":0,"applied_migrations":1}}
{"status":"ok","plugin":"jewelry-gia"}
TRIGGER product.updated a953321d-3236-47cb-b3b4-cef07b563aa1
Plugin did not produce verified execution record
{"plugin":"jewelry-gia","listening":19100,"core_url":"http://127.0.0.1:18107","record_file":"/tmp/tech402b-stock-e2e/reports/M00-US-007-e2e-plugin-records.jsonl"}
Command exited with code 1
```

原因不是猜測：`crates/lt-plugins/src/dispatcher.rs:255` 定義 `spawn_worker`，但 `crates/lt-api/src/bin/server.rs:112-145` 直接建立 router／serve，整個 `crates/lt-api/src` 沒有 `spawn_worker` call site。因此指南第 6 節實跑輸出為：

```text
GIA Diamond Ring Updated
CORE_DISPATCH_BLOCKED: no verified record after 20s
```

### 示範啟動、測試、註冊及 token

```text
v22.23.1
# tests 2
# pass 2
# fail 0

health database=ok
gia_certificate
gia_status
PRODUCT_ID=dcb65a5d-faf0-424e-9d93-1896ca196f5a
PLUGIN_ID=<temporary isolated plugin UUID>
HMAC_SECRET=<saved; not printed>
SCOPES=catalog:read,catalog:custom_fields:write
API_TOKEN=<saved; not printed>
{"status":"ok","plugin":"jewelry-gia"}
```

直接 `node plugins/examples/jewelry-gia/server.mjs` 亦另行啟動／health／kill 成功，log 為：

```json
{"plugin":"jewelry-gia","listening":19100,"core_url":"http://127.0.0.1:8090","record_file":"/tmp/tech402b-direct-node-records.jsonl"}
```

### 真 secret HMAC＋直接 Webhook＋Scoped Token

使用註冊 API 產生的真 HMAC secret（未印出）及真 raw body／timestamp／signature；更新後帶 `sha256=` 格式檢查的 Node／Python 片段亦重跑通過：

```text
node_signature_verified=true
python_signature_verified=true
```

直接 POST 同一 raw body 到示範插件，實際回應：

```json
{"event_id":"00000000-0000-4000-8000-000000000402","product_id":"dcb65a5d-faf0-424e-9d93-1896ca196f5a","action":"verified","result":"valid","reason":"format_ok","signature_verified":true}
```

JSONL 證據：

```json
{"recorded_at":"2026-12-28T19:11:11.375Z","event_id":"00000000-0000-4000-8000-000000000402","product_id":"dcb65a5d-faf0-424e-9d93-1896ca196f5a","certificate":"GIA-24891022","signature_verified":true,"action":"verified","result":"valid","reason":"format_ok"}
```

Scoped Token 實際 API 呼叫：

```text
scoped_read_gia_status=valid
scoped_merge_patch_gia_status=valid
revoke_http=204
scoped_read_after_revoke_http=403
```

事件／scope runtime catalog 實際輸出：

```text
catalog:read
catalog:custom_fields:write
orders:read
accounting:post

client.created
client.updated
client.deactivated
custom_field.created
custom_field.updated
custom_field.disabled
journal.posted
journal.reversed
order.completed
order.refunded
product.created
product.updated
product.deactivated
stock.count.approved
stock.ledger.created
stock.negative_alert
stock.transfer.completed
```

死信查詢與條件式重送指令已跑；由於核心根本沒有 delivery，實際輸出如下，成功 resend 沒有被冒充為已驗證：

```text
dead_letter_total=0
RESEND_NOT_RUN: no dead_letter; successful resend requires dispatcher fix
```

完整 raw command log 保存於 `/tmp/tech402b-guide-actual-output.txt`，重跑 console 為 `/tmp/tech402b-rerun-console.txt`。

## 第 4.3 節：scope／endpoint／事件一致性核對表

自寫 `/tmp/tech402b-consistency.py` 將文件字串與實際 source 逐項比對；結果 `SCOPES_MATCHED=4/4`、`EVENTS_MATCHED=17/17`、`ENDPOINTS_MATCHED=24/24`、`CONSISTENCY_BROKEN=0`。

### Scopes

```text
OK | catalog:read | crates/lt-plugins/src/scopes.rs:6
OK | catalog:custom_fields:write | crates/lt-plugins/src/scopes.rs:7
OK | orders:read | crates/lt-plugins/src/scopes.rs:8
OK | accounting:post | crates/lt-plugins/src/scopes.rs:9
SCOPES_MATCHED=4/4
```

### 17 類事件

```text
OK | client.created | plugins/EVENTS.md:27
OK | client.updated | plugins/EVENTS.md:27
OK | client.deactivated | plugins/EVENTS.md:27
OK | custom_field.created | plugins/EVENTS.md:28
OK | custom_field.updated | plugins/EVENTS.md:28
OK | custom_field.disabled | plugins/EVENTS.md:28
OK | journal.posted | plugins/EVENTS.md:33
OK | journal.reversed | plugins/EVENTS.md:33
OK | order.completed | plugins/EVENTS.md:24
OK | order.refunded | plugins/EVENTS.md:25
OK | product.created | plugins/EVENTS.md:26
OK | product.updated | plugins/EVENTS.md:26
OK | product.deactivated | plugins/EVENTS.md:26
OK | stock.count.approved | plugins/EVENTS.md:32
OK | stock.ledger.created | plugins/EVENTS.md:29
OK | stock.negative_alert | plugins/EVENTS.md:30
OK | stock.transfer.completed | plugins/EVENTS.md:31
EVENTS_MATCHED=17/17
```

### 文件提及的 endpoints

```text
OK | GET /health | crates/lt-api/src/routes/health.rs:31
OK | POST /api/v1/catalog/custom-fields | crates/lt-api/src/routes/catalog.rs:221
OK | POST /api/v1/catalog/products | crates/lt-api/src/routes/catalog.rs:203
OK | GET /api/v1/catalog/products/{id} | crates/lt-api/src/routes/catalog.rs:125
OK | PUT /api/v1/catalog/products/{id} | crates/lt-api/src/routes/catalog.rs:262
OK | POST /api/v1/plugins | crates/lt-api/src/routes/plugins.rs:65
OK | POST /api/v1/plugins/{id}/tokens | crates/lt-api/src/routes/plugins.rs:170
OK | DELETE /api/v1/plugins/{id}/tokens/{token_id} | crates/lt-api/src/routes/plugins.rs:221
OK | GET /api/v1/plugins/scopes | crates/lt-api/src/routes/plugins.rs:155
OK | GET /api/v1/plugins/events | crates/lt-api/src/routes/plugins.rs:145
OK | PATCH /api/v1/catalog/products/custom-fields/{id} | crates/lt-api/src/routes/plugins.rs:320
OK | PATCH /api/v1/catalog/clients/{id}/custom-fields | crates/lt-api/src/routes/plugins.rs:369
OK | GET /api/v1/pos/orders | crates/lt-api/src/routes/pos.rs:326
OK | POST /api/v1/accounting/journals | crates/lt-api/src/routes/accounting.rs:243
OK | GET /api/v1/webhooks/deliveries | crates/lt-api/src/routes/plugins.rs:250
OK | POST /api/v1/webhooks/deliveries/{id}/resend | crates/lt-api/src/routes/plugins.rs:270
OK | POST /api/v1/webhooks/deliveries/resend-batch | crates/lt-api/src/routes/plugins.rs:295
OK | GET /api/v1/enterprise/status | crates/lt-api/src/routes/enterprise.rs:96
OK | GET /api/v1/enterprise/features | crates/lt-api/src/routes/enterprise.rs:111
OK | POST /api/v1/enterprise/license | crates/lt-api/src/routes/enterprise.rs:154
OK | GET /api/v1/enterprise/diagnostics | crates/lt-api/src/routes/enterprise.rs:442
OK | GET /api/v1/enterprise/backup-guide | crates/lt-api/src/routes/enterprise.rs:532
OK | GET /api/v1/enterprise/audit-logs | crates/lt-api/src/routes/enterprise.rs:270
OK | GET /api/v1/enterprise/audit-logs/export | crates/lt-api/src/routes/enterprise.rs:327
ENDPOINTS_MATCHED=24/24
CONSISTENCY_BROKEN=0
```

## 第 4.4 節：禁區零差異

工作開始前對整個 repo（`.git/`、`guides/`、`target/` 除外）共 924 個檔案建立 SHA-256 manifest，完成後用同一方法重建並 diff。這覆蓋 `docs/**`、`prototype/**`、`README.md`、`ENGINEERING.md`、`crates/**`、`web-admin/**`、`pos-terminal/**`、`infra/**`、`plugins/**`、`docker/**`、`.github/**`、root compose、`.env*`，亦覆蓋 `reports/**` 等其餘非 guides 檔案。結果：

```text
FORBIDDEN_HASH_DIFF=0 (924 files checked; guides/ and target/ excluded)
README_PREEXISTING_DIFF_UNCHANGED=true
```

`README.md` 的 modified 狀態是工作開始前已存在；before／after `git diff -- README.md` byte-identical，本 worker 沒有改它。`target/` 只是 37 秒 cargo build 的 ignored build artifacts，不在交付清單；沒有 `git add`／`commit`／`push`／`stash`、沒有刪檔、沒有跑 root Compose。

## 第 4.5 節：git status 級別交付清單

guides 整個目錄在工作開始前已是 untracked，所以 porcelain 顯示 `?? guides/`；root status before／after 完全相同。按本 worker 實際檔案操作，交付為：

```text
A guides/plugin-quickstart.md
A guides/enterprise-support.md
M guides/README.md

$ git status --short -- guides
?? guides/

ROOT_STATUS_UNCHANGED_FROM_BASELINE=true
```

既有 `guides/self-host-5min.md`、`guides/aws-cdk-deploy.md` 未修改。

## 第 4.6 節：--files-modified

```text
guides/plugin-quickstart.md,guides/enterprise-support.md,guides/README.md
```

## DoD 對照與未驗證項

- **DoD-2 插件指南：文件已交付。** 包含 Node 主線／Python 驗簽、訂閱、真 secret HMAC、精確 scopes、Custom Fields 讀寫、retry／dead letter／resend、blanket grant／secret at rest／非同步限制及有效相對連結。**核心 5 分鐘完整 E2E 未綠**：server 未啟動 dispatcher；接收端直接簽名測試不等價核心 E2E。
- **DoD-3 企業支援頁：已交付。** SLA 全部使用明確佔位、無編造承諾；目前無官方企業插件且 GIA 屬 CE 示例；SPIKE-502 13 表／479 欄／清洗／手冊／人天只做入口連結；CE／EE、授權續約、診斷、部署選項均齊。
- **TECH-402 範圍頁：已更新為全部完成**，並明確區分文件交付與新發現 runtime 缺陷。
- **尚未驗證**：核心 outbox→dispatcher→Webhook、retries→dead letter，以及成功單筆／批次 resend。需要先在 `lt-server` 接回 worker，再跑指南第 6／9 節；本文件任務沒有越權修改 `crates/**`。

## 建議 David 加入 README 的 6 條入口連結（只建議，未修改）

1. `[5 分鐘 Docker 自託管](guides/self-host-5min.md)` — 首次安裝與初始化。
2. `[AWS CDK 部署指南](guides/aws-cdk-deploy.md)` — cloud／prod 部署入口。
3. `[非 Rust 開發者插件快速上手](guides/plugin-quickstart.md)` — Node／Python、Webhook 與 Scoped Token。
4. `[企業支援服務說明](guides/enterprise-support.md)` — SLA 模板、CE／EE、遷移與企業部署。
5. `[參與開發](CONTRIBUTING.md)` — 貢獻流程。
6. `[安全通報政策](SECURITY.md)` — 私下回報安全問題。
