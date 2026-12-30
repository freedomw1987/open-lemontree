# M00-US-007 — M07 開放插件框架交付與實測證據

- Task：`task_8981d57cd4a1` / Dispatch：`ctx_4cca0e791707`
- 範圍：版本化事件、非同步 HMAC Webhook、重試／死信／重送、Scoped Token、GIA 示範插件、`/w/plugins`
- 結論：**AC-1…AC-4、DoD-1…DoD-5 全部有實作與真測試證據**；無已知未達項。
- 全量測試額度：`cargo test --workspace` 2/2；`npm ci` 1/2；示範插件 `npm install` 0/2（零外部依賴）。

## 1. Gate 1–3 證據

### Gate 1（先紅後綠）

- 指令：`cargo test -p lt-plugins --test m07_unit`。
  - 紅：`reports/M00-US-007-gate1-red-unit.txt`，exit 101，`events/retry/scopes/signature` 尚未實作，4 個 unresolved import。
  - 綠：`reports/M00-US-007-gate1-green-unit.txt`，**4 passed / 0 failed**。
- 指令：`cd web-admin && npm test`。
  - 紅：`reports/M00-US-007-gate1-red-web.txt`，既有 12 綠，M07 因 `plugins.ts` 不存在而 1 fail。
  - 綠：`reports/M00-US-007-gate1-green-web.txt`，**16 passed / 0 failed**。
- 指令：`cd plugins/examples/jewelry-gia && npm test`。
  - 紅：`reports/M00-US-007-gate1-red-demo.txt`，`lib.mjs` 不存在。
  - 綠：`reports/M00-US-007-gate1-green-demo.txt`，**2 passed / 0 failed**。
- DELETE 護欄追加探針：`reports/M00-US-007-delete-guard-red.txt` 先證明 runtime 可刪 1 row；補觸發器後 `...-green.txt` **1 passed**。

### Gate 2（lint / syntax）

- `cargo fmt --all --check`：exit 0，無 diff。
- `cargo clippy --workspace --all-targets -- -D warnings`：`reports/M00-US-007-clippy.txt`，最終 `Finished`，0 error / 0 warning。
- 前端：`reports/M00-US-007-web-final.txt`：typecheck exit 0、oxlint 0 warning、16 tests、build exit 0（31 modules）。
- Redocly：`reports/M00-US-007-redocly.txt`，`Woohoo! Your API description is valid.`，**0 error / 0 warning**。

### Gate 3（baseline → regression）

- 全量原始輸出：`reports/M00-US-007-workspace-test.txt`。
- 第一次全量發現 M03 route 數由 16 合理增至 18；只更新數目斷言，原逐條權限集合斷言不變。
- 最新全量：**209 passed / 0 failed / 0 ignored（50 binaries）= 前次 baseline 206 + 第二輪 3 個新測試**（`reports/M00-US-007-new-workspace-test.txt`）。
- 最後追加 DELETE／TRUNCATE 護欄後，遵守最多兩次全量限制，沒有跑第三次；改動範圍 `m00_us_007` 最終再跑 **9/9 綠**（`reports/M00-US-007-integration-final.txt`），fmt／clippy 亦再過。

| Binary | passed | Binary | passed |
| --- | ---: | --- | ---: |
| accounting domain | 3 | api | 5 |
| error_envelope | 3 | M00-US-001 | 8 |
| M00-US-002 | 9 | M00-US-003 | 12 |
| M00-US-004 | 18 | M00-US-005a | 20 |
| M00-US-005a-review | 18 | M00-US-006 | 18 |
| M00-US-006-review-fixes | 1 | **M00-US-007** | **17** |
| M00-US-010 | 14 | M00-US-010-provisioning | 2 |
| M00-US-010-review-fixes | 10 | M00-US-010-shell | 1 |
| server_startup | 3 | csv_io | 3 |
| core | 6 | enterprise | 3 |
| events | 4 | foundation unit | 2 |
| foundation auth | 4 | foundation config | 8 |
| foundation setup | 8 | inventory unit | 2 |
| **plugins M07 unit** | **4** | POS unit | 3 |
| 其餘 lib/bin/doc targets | 0 | **TOTAL** | **209** |

## 2. AC／DoD 逐條對帳

| 條目 | 測試／檔案 | 實測結果 | 判定 |
| --- | --- | --- | --- |
| **AC-1** 註冊、訂閱、一次性 Key/Secret、非同步簽名派送 | `m07_ac1_registration_hash_version_signature_and_only_subscribed_delivery` | 同事件 2 訂閱者各 1 次、未訂閱 0 次；envelope 六欄齊、`version=v1`；HMAC 驗證通過；DB API Key 為 64 hex SHA-256，列表無明文 | PASS |
| **AC-2** 非阻塞、指數退避、死信、手動重送 | `m07_ac2_exponential...`、`...resend_failure...`、`...pos_checkout_latency...` | **生產預設**：4 attempts、60/120/240s（cap 3600s）、HTTP timeout 5s；**測試配置**：base 1s，實測 0.996/1.998/3.997s、timeout <1s。dead_letter；重送保留 event_id、`resend_count=1`、再失敗回死信；POS 無掛 104ms／有掛 109ms（測試當次） | PASS |
| **AC-3** Scoped Token、custom fields、403／撤銷／跨域 | `m07_ac3_scoped...`、`...expired_and_cross...` | read/write 正路成功；建立商品、未授權記帳、read-only patch 全 403 零變更；`accounting:post` 明示 scope 才 201；撤銷即 403；跨組織 DB validation 無列 | PASS |
| **AC-4** 零修改核心示範插件 | `plugins/examples/jewelry-gia/**` + 真 E2E | 目錄零 Rust；Node 獨立服務完成 HMAC→讀→檢核→寫→JSONL；DB `gia_status=valid`；Docker build 成功 | PASS |
| **DoD-1** v1 schema、HMAC＋timestamp | `m07_dod1_*`、`plugins/EVENTS.md` | 17 類事件 schema；正確簽名過、錯簽名／prefix／舊／未來 timestamp 拒；Node 獨立驗證 | PASS |
| **DoD-2** 非同步 queue、retry、log、resend | `dispatcher.rs`、migration、AC-2 測試 | outbox 同事務；claim `FOR UPDATE SKIP LOCKED`；有界 timeout／attempt；attempt JSONL/DB log；單筆及批次重送 | PASS |
| **DoD-3** 細粒度 scope、撤銷、安全整合 | AC-3 + `m07_db_guards...` | 4 scopes；DB 只存 token hash；revoked/expired/cross-org 由 `plugin_validate_token` 過濾；越權 403 | PASS |
| **DoD-4** 可運行示範＋Docker＋E2E | `e2e.sh`、`reports/M00-US-007-e2e-*` | 真核心＋真 Node，非 mock；Docker image build 成功 | PASS |
| **DoD-5** 非 Rust 快速指南 | `plugins/QUICKSTART.md` | Node 22 無 npm dependency 的逐步指令、Docker 與可重跑 E2E；本次即按同一路徑真跑 | PASS |

### v1 事件清單（17）

`client.created`、`client.updated`、`client.deactivated`、`custom_field.created`、`custom_field.updated`、`custom_field.disabled`、`journal.posted`、`journal.reversed`、`order.completed`、`order.refunded`、`product.created`、`product.updated`、`product.deactivated`、`stock.count.approved`、`stock.ledger.created`、`stock.negative_alert`、`stock.transfer.completed`。

既有 outbox 事件名、`schema_version=1.0` 與 payload 均未改；對外 webhook envelope 是邊界轉換後的 `id/type/version/occurred_at/organization_id/payload`（另含 store/actor）。

## 3. 真 E2E 與 Docker 證據

執行：

```sh
TEST_DATABASE_URL='postgres://lemon:***@127.0.0.1:5433/lemon' \
  bash plugins/examples/jewelry-gia/e2e.sh
```

- 建立隔離 schema、起真 `lt-server`（127.0.0.1:18107）與 Node 插件（19100），沒有起根 Compose。
- `reports/M00-US-007-e2e-run.txt`：API/DB `gia_status=valid`。
- `reports/M00-US-007-e2e-plugin-records.jsonl`：`signature_verified:true`、`action:verified`、`result:valid`、`reason:format_ok`，附 event_id/product_id。
- raw DB：`{"gia_status":"valid","gia_certificate":"GIA-24891022"}`；delivery `product.updated/delivered/attempt_count=1`。
- 錯簽名＋舊 timestamp：真 HTTP **401** `invalid_signature_or_replay`。
- Docker：`docker build -t open-lemontree-jewelry-gia:m07 plugins/examples/jewelry-gia` 成功，見 `reports/M00-US-007-docker-build.txt`。
- GIA 選型理由：證書欄位、格式規則與檢核結果可形成最小但完整的行業閉環，且不改 POS／會計行為。

## 4. 安全與 DB 護欄實測

- `SET SESSION AUTHORIZATION lt_app` 後 `current_user=session_user=lt_app`、`rolsuper=false`。
- 直插／直改／撤銷繞過／DELETE token：真 `ERROR direct plugin token writes are forbidden`。
- 直插／DELETE／TRUNCATE delivery：真 `ERROR direct webhook delivery writes are forbidden`；payload/raw_body/signature 改寫：`signed webhook payload is immutable`。
- attempt log 亦有 UPDATE／DELETE／TRUNCATE 護欄。
- 最新 ACL：`lt_app` 只保留 API 必要函式（`plugin_create/update/deactivate/create_token/revoke_token/validate_token/insert_delivery/resend_delivery`）；`plugin_schedule_retry`、`plugin_claim_deliveries`、`plugin_complete_attempt`、舊 `plugin_mark_delivered`／`plugin_record_failure` 全部無 EXECUTE，PUBLIC 亦全撤。`plugin:read` HTTP GET=200、寫入=403，`plugin:manage` POST=201 已由 `m07_permission_plugin_read_is_read_only_and_manage_can_write` 自動化守住。
- `pgcrypto` 由 migration 明確裝喺 `public`；若已存在於其他 schema，會 `ALTER EXTENSION ... SET SCHEMA public`。fresh DB 兩情境均實測 `extension_schema=public`；`lt_plugins_definer` 已 drop，未來 migrate 會按需要重建。
- 20 個獨立事件、4 workers：20 delivered／20 distinct event_id／20 HTTP，0 漏、0 重複、0 deadlock。
- Secret 取捨：`api_key` 與 token 只存 SHA-256；HMAC secret 因背景 worker 必須簽名而保存可用密鑰（明文 at rest），**只在建立回應顯示一次，API/UI 永無讀回端點**。風險是 DB owner／備份可讀 secret；部署應保護 DB／備份，後續可改 KMS envelope encryption。修正版已把 secret 分離到 `plugin_secrets`，**migration 層 HTTP runtime `lt_app` 無 SELECT／DML 權限**，dispatcher 只在 definer 內使用 secret，較初版「runtime 可直接 SELECT」進一步收窄。**部署已知限制（未修）**：`docker/runtime-role-grants.sql` 會對全 schema 表 blanket grant，故文件化 provisioning 跑完後 `lt_app` 仍可讀 `plugin_secrets`；需另案 least-privilege 硬化，唔可以當呢點已修好。
- 每次 attempt 用新 timestamp 對同一 raw body 重新簽名，避免合法重試被 ±5 分鐘窗口誤殺；實際 wire timestamp/signature 存於 `webhook_delivery_attempts`，DB 首次簽名與 payload 不可改，手動重送不創新 event。
- 生產 retry 預設為 60/120/240 秒（cap 3600 秒）、HTTP timeout 5 秒；報告中的 1/2/4 秒只係注入嘅測試配置，唔係生產承諾。

## 5. API／前端

- 新端點全部在中央 `PROTECTED_ROUTES`，OpenAPI 全部有 `security` 與 `x-permission`。
- 權限碼：`plugin:manage` 實用於 CUD／Token／resend；`plugin:read` 實用於列表／schema／delivery，非死碼。
- OpenAPI：生成兩次 `diff=0`（`reports/M00-US-007-openapi-diff.txt` 空檔），Redocly 0/0。
- `/w/plugins`：CRUD、事件白名單、一次性密鑰警告、Token 建立／撤銷、死信篩選／分頁／單筆／批次重送、二次確認、Design Tokens。
- `catalog:custom_fields:write` 只允許 merge-patch custom fields；完整商品建立／價格修改不會因 RBAC 映射而被暗授。

## 6. 禁區、限制與未驗項

- 對 `/tmp/lt-base-us-007`：`docs/**`、`prototype/**`、`README.md`、`ENGINEERING.md`、根 `docker-compose*.yml`、`.env.example`、`guides/**`、`infra/**`、治理檔全部相同；既有 migration 逐檔 `cmp` 無差異；未改 `lt-pos`／`lt-purchasing`。
- 沒有 `git add/commit/push/stash`，沒有刪既有檔，沒有起根 Compose，沒有動主工作區。
- 真瀏覽器點擊型 UI E2E **未做**：前端證據為實際接線、型別／lint／16 helper 測試／production build；未以 jsdom 假稱真實瀏覽器行為。
- GitHub Actions 遠端 run **未做**（禁止 push）；本地已跑同等 fmt/clippy/test/OpenAPI/Redocly/frontend gate。
- 最新全量 209 綠已包含 DELETE／TRUNCATE 護欄、nonce claim/complete、跨 org 防線、fresh DB pgcrypto 處理、`plugin_schedule_retry` ACL 與 `plugin:read/manage` HTTP 測試；本輪全量使用 1/2 次。

## 7. 交付檔案

核心／契約／前端：

- `Cargo.toml`、`Cargo.lock`
- `crates/lt-plugins/Cargo.toml`
- `crates/lt-plugins/migrations/0001_plugins_init.sql`
- `crates/lt-plugins/src/{lib,auth,dispatcher,events,models,repository,retry,scopes,signature}.rs`
- `crates/lt-plugins/tests/m07_unit.rs`
- `crates/lt-api/Cargo.toml`
- `crates/lt-api/src/bin/server.rs`
- `crates/lt-api/src/middleware.rs`
- `crates/lt-api/src/openapi.rs`
- `crates/lt-api/src/routes/mod.rs`
- `crates/lt-api/src/routes/plugins.rs`
- `crates/lt-api/tests/common/mod.rs`
- `crates/lt-api/tests/m00_us_003.rs`（只擴充 route 數 16→18）
- `crates/lt-api/tests/m00_us_007.rs`
- `crates/lt-identity/src/permissions.rs`
- `openapi/openapi.json`
- `web-admin/src/App.tsx`
- `web-admin/src/api.ts`
- `web-admin/src/pages/Dashboard.tsx`
- `web-admin/src/pages/PluginsPage.tsx`
- `web-admin/src/plugins.ts`
- `web-admin/src/plugins.test.ts`

插件／文件：

- `plugins/EVENTS.md`
- `plugins/QUICKSTART.md`
- `plugins/examples/jewelry-gia/{Dockerfile,docker-compose.yml,e2e.sh,lib.mjs,package.json,server.mjs,test.mjs}`

證據：本檔及以上提及的所有 `reports/M00-US-007-*` 原始輸出。
