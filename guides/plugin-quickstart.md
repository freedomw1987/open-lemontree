# 非 Rust 開發者插件快速上手（Node.js／Python）

目標是在約 5 分鐘內啟動隨附的 **Jewelry GIA** Node.js 示範插件，理解 Webhook 訂閱、HMAC-SHA256 驗簽、Scoped Token 讀寫 Custom Fields，以及死信重送。你不需要修改 Rust；技術契約以 [plugins/QUICKSTART.md](../plugins/QUICKSTART.md)、[17 類 v1 事件 Schema](../plugins/EVENTS.md) 及[示範插件原始碼](../plugins/examples/jewelry-gia/)為準，本文只提供操作路線。

> **核心派送已接通（2026-12-28 實測）**：現行 [lt-server](../crates/lt-api/src/bin/server.rs) 與出貨啟動測試都使用 `lt_api::dispatcher::start_dispatcher`，由背景 worker 消費 outbox。原裝 `e2e.sh` 已真跑至 EXIT 0，得到 `signature_verified=true`、`gia_status=valid` 及 `delivered|attempt_count=1`；壞簽名會回 HTTP 401。第 6 節是核心 E2E 驗收，第 7 節則用「直接送出帶真簽名的 Webhook」獨立驗證接收端、HMAC 與 Scoped Token；兩者用途不同，不要把接收端自測當成核心 E2E 的替代品。

## 1. 前置需求

- 已初始化且可連線的 Open LemonTree API／PostgreSQL；自託管見 [5 分鐘 Docker 指南](self-host-5min.md)。
- 管理員 JWT，帳號須有 `plugin:manage`、`plugin:read` 及商品／Custom Field 管理權限。
- Node.js 22+；Python 3 只在其後的等價驗簽示例使用。示範插件沒有第三方 npm 依賴。
- API 與插件網絡可互通。以下假設兩者都在本機；若 API 在 Docker Desktop 容器而插件在 host，把 `WEBHOOK_URL` 改為 `http://host.docker.internal:${PLUGIN_PORT}/webhook`，不要讓容器內 API 呼叫它自己的 `127.0.0.1`。

先跑隨附單元測試：

```bash
node --version
cd plugins/examples/jewelry-gia
npm test
cd ../../..
```

本次實測輸出（節錄）：

```text
v22.23.1
# tests 2
# pass 2
# fail 0
```

## 2. 設定連線與檢查 API

從 repo 根目錄執行。把管理員 token 換成自己的值；不要將 token、secret 寫入會提交的檔案或公開日誌。

```bash
export LT_CORE='http://127.0.0.1:8090'
export ADMIN_TOKEN='<從管理員登入取得的 JWT>'
export PLUGIN_PORT=9100
export WEBHOOK_URL="http://127.0.0.1:${PLUGIN_PORT}/webhook"
export RECORD_FILE="${TMPDIR:-/tmp}/jewelry-gia-records.jsonl"
: > "$RECORD_FILE"
json_value() { node -pe "JSON.parse(require('fs').readFileSync(0,'utf8'))$1"; }
curl -fsS "$LT_CORE/health" | json_value '.database.status'
```

實測輸出：

```text
ok
```

## 3. 建立 Custom Fields 與測試商品

`gia_certificate` 保存證書號，`gia_status` 保存插件檢核結果。兩個 schema 都先設為 optional string；重複在同一實例執行時，已存在的 schema／SKU 會衝突，應換用乾淨測試實例或新的 key／SKU。

```bash
for key in gia_certificate gia_status; do
  curl -fsS -X POST "$LT_CORE/api/v1/catalog/custom-fields" \
    -H "Authorization: Bearer $ADMIN_TOKEN" -H 'Content-Type: application/json' \
    -d "{\"entity\":\"product\",\"key\":\"$key\",\"label\":\"$key\",\"field_type\":\"string\",\"enum_options\":[],\"required\":false,\"filterable\":false,\"showInPos\":true,\"enabled\":true,\"sort_order\":0}" \
    | json_value '.key'
done

PRODUCT=$(curl -fsS -X POST "$LT_CORE/api/v1/catalog/products" \
  -H "Authorization: Bearer $ADMIN_TOKEN" -H 'Content-Type: application/json' \
  -d '{"sku":"GIA-RING-1","barcode":"GIA-RING-1-BAR","name":"GIA Diamond Ring","price":"12800.00","currency":"HKD","unit":"件","custom_fields":{"gia_certificate":"GIA-24891022"}}')
export PRODUCT_ID=$(printf '%s' "$PRODUCT" | json_value '.id')
printf 'PRODUCT_ID=%s\n' "$PRODUCT_ID"
```

本次隔離 schema 實測輸出：

```text
gia_certificate
gia_status
PRODUCT_ID=5030cfff-adde-4da3-ba55-6213cc036472
```

## 4. 訂閱 `product.updated` 並建立 Scoped Token

註冊回應的 `api_key`、`hmac_secret` 只顯示一次；之後 GET 不會回讀。示範只需要 HMAC secret 與 API token，但仍應把一次性註冊憑證放入秘密管理工具。

```bash
CREATED=$(curl -fsS -X POST "$LT_CORE/api/v1/plugins" \
  -H "Authorization: Bearer $ADMIN_TOKEN" -H 'Content-Type: application/json' \
  -d "{\"name\":\"Jewelry GIA Quickstart\",\"endpoint_url\":\"$WEBHOOK_URL\",\"subscribed_events\":[\"product.updated\"]}")
export PLUGIN_ID=$(printf '%s' "$CREATED" | json_value '.plugin.id')
export SECRET=$(printf '%s' "$CREATED" | json_value '.hmac_secret')
printf 'PLUGIN_ID=%s\nHMAC_SECRET=<saved; not printed>\n' "$PLUGIN_ID"

TOKEN_CREATED=$(curl -fsS -X POST "$LT_CORE/api/v1/plugins/$PLUGIN_ID/tokens" \
  -H "Authorization: Bearer $ADMIN_TOKEN" -H 'Content-Type: application/json' \
  -d '{"scopes":["catalog:read","catalog:custom_fields:write"],"expires_at":"2099-01-01T00:00:00Z"}')
export PLUGIN_TOKEN=$(printf '%s' "$TOKEN_CREATED" | json_value '.api_token')
export TOKEN_ID=$(printf '%s' "$TOKEN_CREATED" | json_value '.token.id')
printf 'TOKEN_ID=%s\nSCOPES=%s\nAPI_TOKEN=<saved; not printed>\n' \
  "$TOKEN_ID" "$(printf '%s' "$TOKEN_CREATED" | json_value '.token.scopes.join(",")')"
```

實測輸出（secret／token 刻意不印出）：

```text
PLUGIN_ID=51fec3b4-7170-47f8-a6cb-5e04a26de4fa
HMAC_SECRET=<saved; not printed>
TOKEN_ID=fb43fb23-1415-4805-a426-013035ac7e21
SCOPES=catalog:read,catalog:custom_fields:write
API_TOKEN=<saved; not printed>
```

完整 scope 白名單必須與 [scopes.rs](../crates/lt-plugins/src/scopes.rs) 完全一致：

| Scope | 能力邊界 |
| --- | --- |
| `catalog:read` | 讀商品、客戶及 Custom Field schema。 |
| `catalog:custom_fields:write` | **只可**經插件 merge-patch 端點改商品／客戶 Custom Fields；不能藉此建立商品或改價。 |
| `orders:read` | 讀 POS 銷售訂單。 |
| `accounting:post` | 經標準會計過帳端點提交分錄。 |

## 5. 啟動示範插件

直接以 Node 啟動，不需要 Rust 或 root Docker Compose。紀錄與 log 放暫存目錄，避免污染 repo。

```bash
LT_CORE_URL="$LT_CORE" LT_HMAC_SECRET="$SECRET" \
LT_PLUGIN_API_TOKEN="$PLUGIN_TOKEN" PORT="$PLUGIN_PORT" \
RECORD_FILE="$RECORD_FILE" \
  node plugins/examples/jewelry-gia/server.mjs \
  >"${TMPDIR:-/tmp}/jewelry-gia.log" 2>&1 &
PLUGIN_PID=$!
for _ in $(seq 1 40); do
  if curl -fsS "http://127.0.0.1:$PLUGIN_PORT/health" >/dev/null 2>&1; then break; fi
  sleep 0.25
done
curl -fsS "http://127.0.0.1:$PLUGIN_PORT/health"
```

實測輸出：

```json
{"status":"ok","plugin":"jewelry-gia"}
```

需要容器部署時，可直接使用示範目錄自己的 [Dockerfile](../plugins/examples/jewelry-gia/Dockerfile) 與 [docker-compose.yml](../plugins/examples/jewelry-gia/docker-compose.yml)；它不是 root Compose 的一部分，並仍需正確設定 Core URL、secret 與 token。

## 6. 觸發核心事件：核心派送驗收

```bash
curl -fsS -X PUT "$LT_CORE/api/v1/catalog/products/$PRODUCT_ID" \
  -H "Authorization: Bearer $ADMIN_TOKEN" -H 'Content-Type: application/json' \
  -d '{"sku":"GIA-RING-1","barcode":"GIA-RING-1-BAR","name":"GIA Diamond Ring Updated","price":"12800.00","currency":"HKD","unit":"件","custom_fields":{"gia_certificate":"GIA-24891022"},"is_active":true}' \
  | json_value '.name'

FOUND=0
for _ in $(seq 1 80); do
  if grep -q '"action":"verified"' "$RECORD_FILE" 2>/dev/null; then FOUND=1; break; fi
  sleep 0.25
done
if [ "$FOUND" -eq 1 ]; then
  grep '"action":"verified"' "$RECORD_FILE"
else
  printf 'CORE_DISPATCH_BLOCKED: no verified record after 20s\n'
fi
```

核心 dispatcher 啟動後的實測輸出是：

```text
GIA Diamond Ring Updated
{"recorded_at":"2026-12-28T19:16:38.998Z","event_id":"1ff2a7cf-a329-48fc-bce1-4e5ddb577cf6","product_id":"4ae03e05-df32-4227-b55b-02971f2ee7f4","certificate":"GIA-24891022","signature_verified":true,"action":"verified","result":"valid","reason":"format_ok"}
```

原裝 [e2e.sh](../plugins/examples/jewelry-gia/e2e.sh) 亦已獨立跑至 EXIT 0：`signature_verified=true`、商品 `gia_status=valid`，delivery log 為 `product.updated | delivered | 1`，壞簽名回 HTTP 401。核心更新仍是非同步，HTTP 更新成功不代表 Webhook 已送達；若 20 秒內未見紀錄，應保留 `CORE_DISPATCH_BLOCKED` 輸出並檢查 worker 與 delivery log。

## 7. 用真 secret 驗 HMAC，並自測接收端

Webhook 的簽名輸入是 **`X-LT-Timestamp` 原字串 + `.` + 未修改 raw body**，演算法是 HMAC-SHA256；標頭格式為 `sha256=<64 個小寫 hex>`，並拒絕超過 ±300 秒的時間戳。重試與手動重送保留 event ID／payload，但使用新 timestamp／signature。

以下從第 4 節的真 `SECRET` 產生真簽名，再由獨立 Node.js 程式碼驗證：

```bash
export EVENT_ID='00000000-0000-4000-8000-000000000402'
export BODY=$(node -e 'console.log(JSON.stringify({id:process.env.EVENT_ID,type:"product.updated",version:"v1",occurred_at:new Date().toISOString(),organization_id:"00000000-0000-4000-8000-000000000001",store_id:null,actor_id:null,payload:{id:process.env.PRODUCT_ID}}))')
export TIMESTAMP=$(date +%s)
export SIGNATURE=$(node -e 'const {createHmac}=require("node:crypto");process.stdout.write("sha256="+createHmac("sha256",process.env.SECRET).update(`${process.env.TIMESTAMP}.${process.env.BODY}`,"utf8").digest("hex"))')

node --input-type=module <<'NODE'
import { createHmac, timingSafeEqual } from "node:crypto";
const timestamp = process.env.TIMESTAMP;
const body = process.env.BODY; // 必須是原始 bytes 對應的字串，不能重新 stringify。
const signature = process.env.SIGNATURE;
const validFormat = /^sha256=[0-9a-f]{64}$/.test(signature);
const presented = Buffer.from(signature.replace(/^sha256=/, ""), "hex");
const expected = createHmac("sha256", process.env.SECRET)
  .update(`${timestamp}.${body}`, "utf8").digest();
const now = Math.floor(Date.now() / 1000);
const verified = validFormat && /^\d+$/.test(timestamp) &&
  Math.abs(Number(timestamp) - now) <= 300 &&
  expected.length === presented.length && timingSafeEqual(expected, presented);
console.log(`node_signature_verified=${verified}`);
if (!verified) process.exit(1);
NODE
```

Python 開發者可用標準 library 做相同驗證：

```bash
python3 - <<'PY'
import hashlib, hmac, os, re, time

timestamp = os.environ["TIMESTAMP"]
body = os.environ["BODY"].encode("utf-8")
signature = os.environ["SIGNATURE"]
valid_format = re.fullmatch(r"sha256=[0-9a-f]{64}", signature) is not None
presented = signature.removeprefix("sha256=")
expected = hmac.new(
    os.environ["SECRET"].encode("utf-8"),
    f"{timestamp}.".encode("utf-8") + body,
    hashlib.sha256,
).hexdigest()
verified = valid_format and timestamp.isdigit() \
    and abs(int(timestamp) - int(time.time())) <= 300 \
    and hmac.compare_digest(expected, presented)
print(f"python_signature_verified={str(verified).lower()}")
raise SystemExit(0 if verified else 1)
PY
```

兩次實測均為：

```text
node_signature_verified=true
python_signature_verified=true
```

再把同一份 raw body 與真簽名直接送到示範接收端。插件會以 Scoped Token 讀商品；若照順序已完成第 6 節，商品已有 `gia_status=valid`，所以這次是**重複檢核**，回 `already_checked`，不會再寫一次 `verified`。若獨立跳到本節、商品尚未有 `gia_status`，才會判斷 `GIA-` 加八位數字、寫回狀態並記 `verified`：

```bash
curl -fsS -X POST "http://127.0.0.1:$PLUGIN_PORT/webhook" \
  -H 'Content-Type: application/json' \
  -H "X-LT-Timestamp: $TIMESTAMP" -H "X-LT-Signature: $SIGNATURE" \
  --data-binary "$BODY"
grep '"action":"already_checked"' "$RECORD_FILE"
```

照第 6 → 7 節順序執行時，實際回應及紀錄如下（`recorded_at` 會是本次執行時間）：

```json
{"event_id":"00000000-0000-4000-8000-000000000402","product_id":"5030cfff-adde-4da3-ba55-6213cc036472","action":"already_checked","signature_verified":true}
{"recorded_at":"<本次執行時間>","event_id":"00000000-0000-4000-8000-000000000402","product_id":"5030cfff-adde-4da3-ba55-6213cc036472","signature_verified":true,"action":"already_checked","result":"valid"}
```

生產接收端應在解析 JSON **之前**保留 raw body、驗時間戳與簽名，並以 constant-time comparison 比較 digest；不要只檢查 `X-LT-Signature` 是否存在。

## 8. 直接用 Scoped Token 讀寫 Custom Fields

```bash
# 讀：catalog:read
curl -fsS "$LT_CORE/api/v1/catalog/products/$PRODUCT_ID" \
  -H "Authorization: Bearer $PLUGIN_TOKEN" | json_value '.custom_fields.gia_status'

# 寫：catalog:custom_fields:write；只 merge 指定 CF，不是完整商品 PUT。
curl -fsS -X PATCH "$LT_CORE/api/v1/catalog/products/custom-fields/$PRODUCT_ID" \
  -H "Authorization: Bearer $PLUGIN_TOKEN" -H 'Content-Type: application/json' \
  -d '{"custom_fields":{"gia_status":"valid"}}' \
  | json_value '.custom_fields.gia_status'

# 管理員查看精確 scope 白名單。
curl -fsS "$LT_CORE/api/v1/plugins/scopes" \
  -H "Authorization: Bearer $ADMIN_TOKEN" | json_value '.join("\n")'
```

實測輸出：

```text
valid
valid
catalog:read
catalog:custom_fields:write
orders:read
accounting:post
```

商品的插件寫入路徑是 `PATCH /api/v1/catalog/products/custom-fields/{id}`；客戶則是 `PATCH /api/v1/catalog/clients/{id}/custom-fields`，兩者 body 均為 `{"custom_fields":{...}}`。其他 scope 的標準入口是 `GET /api/v1/pos/orders`（`orders:read`）及 `POST /api/v1/accounting/journals`（`accounting:post`）；超出授權或 token 被撤銷會回 HTTP 403。

運行時事件 catalog 也可實查：

```bash
curl -fsS "$LT_CORE/api/v1/plugins/events" \
  -H "Authorization: Bearer $ADMIN_TOKEN" | json_value '.map(x=>x.event_type).join("\n")'
```

實測依序列出 17 類：

```text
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

每類事件的必填 payload 欄位不要靠記憶，請查 [EVENTS.md](../plugins/EVENTS.md)。

## 9. 重試、死信與手動重送運維

| 項目 | 目前實作 |
| --- | --- |
| 派送 | **非同步** transactional outbox；主業務交易不等待插件 HTTP。 |
| 預設嘗試 | 共 4 次；失敗後 base backoff 60s、120s、240s，上限 3600s。 |
| HTTP timeout | 5 秒。測試注入的 1 秒 backoff 不是生產承諾。 |
| 狀態 | `pending`／`failed`（仍會重試）／`dead_letter`（耗盡）／`delivered`。 |
| 證據 | 每次實際 wire timestamp、signature、HTTP status／error 與 attempt count 會留投遞日誌。 |

管理員可查死信，再單筆或批次重送。批次只收 1–100 個不重複 ID；任何項目不能重送要如實處理 409，不可假報整批成功。

```bash
DEAD=$(curl -fsS \
  "$LT_CORE/api/v1/webhooks/deliveries?status=dead_letter&page=1&page_size=20" \
  -H "Authorization: Bearer $ADMIN_TOKEN")
printf 'dead_letter_total='; printf '%s' "$DEAD" | json_value '.total'
export DELIVERY_ID=$(printf '%s' "$DEAD" | json_value '.items[0]?.id ?? ""')

if [ -n "$DELIVERY_ID" ]; then
  curl -fsS -X POST "$LT_CORE/api/v1/webhooks/deliveries/$DELIVERY_ID/resend" \
    -H "Authorization: Bearer $ADMIN_TOKEN" | json_value '.status'
  curl -fsS -X POST "$LT_CORE/api/v1/webhooks/deliveries/resend-batch" \
    -H "Authorization: Bearer $ADMIN_TOKEN" -H 'Content-Type: application/json' \
    -d "{\"ids\":[\"$DELIVERY_ID\"]}" | json_value '.items[0].status'
else
  printf 'RESEND_NOT_RUN: no dead_letter\n'
fi
```

核心真 server 已完成端到端驗證：endpoint 連續四次回 500 後，delivery 經有界退避進入 `dead_letter`；恢復 endpoint 並手動重送，第 5 次得到 HTTP 200，最終為 `delivered`，且保留原 `event_id`。自行演練時亦應先令 endpoint 回 500 或離線，確認 retries→dead letter，再恢復 endpoint 並重送；不要直接改資料庫狀態冒充運維演練。

撤銷 token 會即時生效；本段會令之後的插件 API 呼叫回 403，因此放在最後：

```bash
curl -sS -o /dev/null -w 'revoke_http=%{http_code}\n' -X DELETE \
  "$LT_CORE/api/v1/plugins/$PLUGIN_ID/tokens/$TOKEN_ID" \
  -H "Authorization: Bearer $ADMIN_TOKEN"
curl -sS -o /dev/null -w 'scoped_read_after_revoke_http=%{http_code}\n' \
  "$LT_CORE/api/v1/catalog/products/$PRODUCT_ID" \
  -H "Authorization: Bearer $PLUGIN_TOKEN"
kill "$PLUGIN_PID"
```

實測輸出：

```text
revoke_http=204
scoped_read_after_revoke_http=403
```

## 10. 部署前必讀的安全與一致性限制

1. **D-2 least-privilege 已落地，但舊 volume 必須重跑 provisioning**：現行 [docker/runtime-role-grants.sql](../docker/runtime-role-grants.sql) 會先撤走舊 blanket table ACL，再按表／欄授權；`plugin_secrets` 對 `lt_app` 是零 table grant，`plugins.api_key_hash`、token hash 與一次性 claim token 也不可讀。只更新 SQL 檔不會撤走舊資料庫已存在的 ACL，因此未完成重跑的舊部署不可視為已硬化。
2. **HMAC secret at rest 不是應用層加密**：[plugins migration](../crates/lt-plugins/migrations/0001_plugins_init.sql) 將 64 位小寫 hex secret 以 text 存在獨立 `plugin_secrets` 表。API 只在建立時回一次、後續不讀回，與 token 只存 SHA-256 hash 是兩回事；資料庫擁有者、尚未完成 D-2 權限撤收的舊 runtime 身份及可讀備份的人都可能接觸明文。上生產前仍須完成舊 volume provisioning、備份加密／存取控制與 secret rotation 設計。
3. **非同步不是即時保證**：主交易只追加 outbox，不等 Webhook 成功；server 雖已啟動 dispatcher，仍須監察 worker、outbox／delivery、退避與死信，不可將「非同步」誤當成有即時送達 SLA。
4. **診斷不可把 `null` 當零**：企業診斷已接入 Webhook failure rate（只計**已完成**嘅嘗試；未有完成嘗試時回 `null`，唔代表零失敗）；請同時查投遞日誌及核心 worker 狀態，詳見 [企業支援說明](enterprise-support.md)。
