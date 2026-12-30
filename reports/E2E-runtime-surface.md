# E2E Runtime Role — OpenAPI 全表面 least-privilege 掃描

日期：2026-12-30（本機 log 以 UTC 顯示 2026-12-29）  
範圍：以真 `lt_e2e_app` runtime DSN 實打 `openapi/openapi.json` 自動列舉嘅 **108 個 operation（48 GET＋60 write）**，修正 provisioning／code 不一致，唔改 `crates/**`。

## 0. 最終裁定

**PASS（修後 BUG=0）。**

- 最終 **108/108 executed**：`work=107`、`authz_normal=1`、`input_state=0`、`BUG=0`、`unexpected=0`。
- 唯一 403 係重複 `POST /api/v1/setup` 嘅初始化鎖；初次 setup 已喺同一 runtime role 實跑 201。**冇為綠燈而授權重設，亦冇發現需要額外 owner/operator 嘅 API operation。**
- 舊 provisioning 首個實測 BUG 係 supplier create 500；補第一批 purchasing functions 後，完整紅表再有 9 個 BUG。合共 **10 個 operation 有實際 HTTP 500 證據**；同 class 其他 direct call sites 由讀碼＋privilege mutation 補齊。
- 最終最小新增：**9 條 function EXECUTE、4 個單欄 UPDATE row-lock 資格、6 張 diagnostics migration metadata SELECT**。PUBLIC function EXECUTE 全 false；secret/hash 仍拒讀。
- Mutation A 撤本輪新 grants：19 項 ACL 全 false、supplier create 500；還原後全 true、201。Mutation B 回灌 blanket：secret 負面斷言紅；還原後再拒讀。兩者 SQL SHA-256 均還原為 `7f4dd33003e9ab6cdf1b2969e3eb0731eaba2b46268908e8bb0fd5ce9703118e`。
- 原八階段 E2E／S1–S7／W1–W4、runtime-role 金路、CE 256、EE 244、fmt／clippy／OpenAPI diff 全綠。

## 1. 方法與掃描器設計

採用 `runtime-role.mjs --surface` 而唔係另起 DB harness：直接重用一次性 `lemon_e2e_*`、owner migration、未修改嘅 `scripts/provision-runtime-role.sh`＋權威 SQL、真 `lt_e2e_app` server，以及最後 process／DB／role／Chrome 清理。新邏輯喺 `e2e/runtime-role-surface.mjs`，由原 runner dynamic import。

1. `operationList()` 由 OpenAPI paths＋methods 自動產生 operations，斷言 unique operationId、總數 108；唔存在手抄 endpoint 清單。
2. 真登入後，以 runtime API 造商品、庫存、client、identity、journal、supplier、PO、POS pending/completed、transfer、stock take、plugin/token；兩張真 outbox event 經 owner dispatcher 自然 retry 耗盡成 dead-letter，供單筆／批次 resend。
3. 每個 operation 用合法 body／path／query 實打；mutable actions 用獨立 fixture，避免 cancel/complete/delete 互相污染。Writes 附正確 idempotency key（包括 pending order completion 要沿用原 key）。
4. 分類：2xx＝work；401/403＝權限模型拒絕；400/409/422＝輸入／狀態；5xx、body 含 `permission denied`／`42501`／`insufficient privilege`＝BUG。
5. GET 內容斷言：指定 ID、非空分頁、非空 registry、day-close sale/entries、非空 receipt/export、trial balance、health migration count；唔接受「200 但靜默空列表」。
6. 每個 BUG 記錄 HTTP status、error body、優先含 DB privilege text 嘅 server log 一行。結果輸出 JSON＋Markdown 全表同統計。

主要證據：

- 首個 BUG：`/tmp/e2e-runtime-surface/red-3-console.log`
- 108-op 紅表：`/tmp/e2e-runtime-surface/red-7/surface-results-98335-16237a16d7fc.json`
- 最終綠表：`/tmp/e2e-runtime-surface/final-surface-3/surface-results-14918-85ea2b623957.json`
- 最終 runner：`/tmp/e2e-runtime-surface/final-surface-3-console.log`

## 2. 修復前原始 BUG 證據

### 2.1 首個 fixture BUG（舊 provisioning）

`POST /api/v1/purchasing/suppliers`：HTTP **500**，body code `INTERNAL_ERROR`；server log：

`error returned from database: permission denied for function purchasing_create_supplier`

呢一步證明舊 provisioning 唔單止漏 plugin；purchasing 嘅 documented runtime 部署亦唔可用。讀碼見 `lt-purchasing/src/repository.rs` 直接呼叫 8 條 purchasing definer functions，所以先補呢批再完成全表。

### 2.2 第一批修復後嘅完整紅表

紅表統計：`work=91 / authz_normal=1 / input_state=7 / BUG=9 / unexpected=0`。7 個 input_state 全係掃描器 fixture payload／state 問題（科目 code 太長、倉 code 重複、日結時間窗、pending completion key、delivery status filter），已逐個修正，唔係當成產品 BUG 或 DB privilege 正常化。

| Operation | HTTP／body code | 缺咩 grant／證據 | Server log 一行 |
|---|---:|---|---|
| GET /api/v1/enterprise/diagnostics | 500／INTERNAL_ERROR | `identity_schema_migrations` 唯讀 SELECT（其後固定清單另五張同 class） | 2026-12-29T19:13:00.430960Z ERROR http_request{request_id=ff792346-4aef-4f51-b33b-4f4e585cbdb2 method=GET path=/api/v1/enterprise/diagnostics}: lt_api::routes::enterprise: enterprise 資料庫操作失敗 error=error returned from database: permission denied for table identity_schema_migrations at line 2812 |
| PUT /api/v1/plugins/{id} | 500／INTERNAL_ERROR | `plugins` 的 `SELECT … FOR UPDATE` 缺單欄 UPDATE 資格 | 2026-12-29T19:13:00.995552Z ERROR http_request{request_id=46a9cebc-ceeb-433c-85aa-355b3af00a6b method=PUT path=/api/v1/plugins/735788c7-b15a-4890-892a-629a2b14a8b0}: lt_plugins::repository: plugins 資料庫操作失敗 error=error returned from database: permission denied for table plugins at line 2812 |
| DELETE /api/v1/plugins/{id} | 500／INTERNAL_ERROR | `plugins` 的 `SELECT … FOR UPDATE` 缺單欄 UPDATE 資格 | 2026-12-29T19:13:01.001413Z ERROR http_request{request_id=311b3674-57d1-492b-8e42-2aaaa181f4a3 method=DELETE path=/api/v1/plugins/881e9627-b3b9-4ce5-b69b-81e9bbe91ac7}: lt_plugins::repository: plugins 資料庫操作失敗 error=error returned from database: permission denied for table plugins at line 2812 |
| DELETE /api/v1/plugins/{id}/tokens/{token_id} | 500／INTERNAL_ERROR | `plugin_api_tokens` 的 `SELECT … FOR UPDATE` 缺單欄 UPDATE 資格 | 2026-12-29T19:13:01.021014Z ERROR http_request{request_id=92de0969-e741-492d-923e-d41515d9f9f5 method=DELETE path=/api/v1/plugins/735788c7-b15a-4890-892a-629a2b14a8b0/tokens/362044b2-cd81-4b0f-8a88-c1c4bf5a45f2}: lt_plugins::repository: plugins 資料庫操作失敗 error=error returned from database: permission denied for table plugin_api_tokens at line 2812 |
| POST /api/v1/purchasing/purchase-orders/{id}/returns | 500／INTERNAL_ERROR | `append_purchase_return(uuid,uuid,uuid,uuid,numeric,uuid,uuid,jsonb)` EXECUTE | 2026-12-29T19:13:01.217591Z ERROR http_request{request_id=a6006fee-0198-4554-8395-f6a7ed114501 method=POST path=/api/v1/purchasing/purchase-orders/58cf756f-80d1-49c1-8f8c-ef84f00e907f/returns}: lt_inventory::repository: inventory 資料庫操作失敗 error=error returned from database: permission denied for function append_purchase_return at line 2812 |
| PUT /api/v1/purchasing/suppliers/{id} | 500／INTERNAL_ERROR | `suppliers` 的 `SELECT … FOR UPDATE` 缺單欄 UPDATE 資格 | 2026-12-29T19:13:01.243599Z ERROR http_request{request_id=bfe512a1-7521-4ce0-a54c-1bf90cc5ab7d method=PUT path=/api/v1/purchasing/suppliers/60658ca4-7f66-4a3b-a67d-b72432b46101}: lt_purchasing::repository: purchasing 資料庫操作失敗 error=error returned from database: permission denied for table suppliers at line 2812 |
| DELETE /api/v1/purchasing/suppliers/{id} | 500／INTERNAL_ERROR | `suppliers` 的 `SELECT … FOR UPDATE` 缺單欄 UPDATE 資格 | 2026-12-29T19:13:01.249450Z ERROR http_request{request_id=7c45a9fd-b128-41dd-b4a9-6cc2ea0d89a4 method=DELETE path=/api/v1/purchasing/suppliers/7bedb872-0486-4ee8-a27f-6813b06ce43b}: lt_purchasing::repository: purchasing 資料庫操作失敗 error=error returned from database: permission denied for table suppliers at line 2812 |
| POST /api/v1/webhooks/deliveries/resend-batch | 500／INTERNAL_ERROR | `webhook_deliveries` 的 `SELECT … FOR UPDATE` 缺單欄 UPDATE 資格 | 2026-12-29T19:13:01.504943Z ERROR http_request{request_id=cb0fb382-15c8-4742-be72-da1267fa3e12 method=POST path=/api/v1/webhooks/deliveries/resend-batch}: lt_plugins::repository: plugins 資料庫操作失敗 error=error returned from database: permission denied for table webhook_deliveries at line 2812 |
| POST /api/v1/webhooks/deliveries/{id}/resend | 500／INTERNAL_ERROR | `webhook_deliveries` 的 `SELECT … FOR UPDATE` 缺單欄 UPDATE 資格 | 2026-12-29T19:13:01.511038Z ERROR http_request{request_id=e3e140a2-91e3-4588-abbd-30e884e9065b method=POST path=/api/v1/webhooks/deliveries/083c8848-8e55-4af3-b9f0-4c0dac1b19eb/resend}: lt_plugins::repository: plugins 資料庫操作失敗 error=error returned from database: permission denied for table webhook_deliveries at line 2812 |

## 3. 最小修復與 privilege 前後對照

### 3.1 Function ACL（9 條）

- Purchasing：**8 條**——`purchasing_create_supplier(jsonb)`、`purchasing_update_supplier(uuid,uuid,jsonb)`、`purchasing_delete_supplier(uuid,uuid)`、`purchasing_insert_receipt(jsonb,jsonb)`、`purchasing_complete_receipt(uuid,uuid)`、`purchasing_insert_return(jsonb,jsonb)`、`purchasing_set_return_allocations(uuid,uuid,jsonb)`、`purchasing_complete_return(uuid,uuid)`。
- FIFO return：**1 條**——`append_purchase_return(uuid,uuid,uuid,uuid,numeric,uuid,uuid,jsonb)`，由高階 purchasing return repository 直接呼叫；函式本身核對 org／原 PO／layer／數量。
- 每條都係 `REVOKE` 後逐條 `GRANT EXECUTE TO <runtime>`；冇 `PUBLIC`、冇 blanket、冇 purchasing guard／trigger 或直接 table DML。

### 3.2 Row-lock ACL（4 個單欄）

Repository 喺受控函式之前用 `SELECT … FOR UPDATE`，PostgreSQL 要求至少一欄 UPDATE。最終只授：

| Table．column | Privilege | 直接寫其他欄位 |
|---|---|---|
| `plugins.updated_at` | UPDATE | `name` 等仍 ACL denied |
| `plugin_api_tokens.created_at` | UPDATE | `revoked_at` 等仍 ACL denied |
| `webhook_deliveries.updated_at` | UPDATE | `status` 等仍 ACL denied |
| `suppliers.updated_at` | UPDATE | `name` 等仍 ACL denied |

初版曾用 `name/status/revoked_at`，CE D-2 即紅：對 0 列直接 UPDATE 會成功 0 rows。最終改用上述 timestamp 欄，**冇放寬原斷言**；`d2_least_privilege` 回原 matcher 仍全綠，有列時 guard trigger 亦係第二道防線。

### 3.3 Diagnostics 唯讀 metadata（6 張）

`identity_schema_migrations`、`catalog_schema_migrations`、`inventory_schema_migrations`、`accounting_schema_migrations`、`pos_schema_migrations`、`enterprise_schema_migrations` 只授 SELECT。`purchasing_schema_migrations`／`plugins_schema_migrations` 唔喺 endpoint 固定清單，維持零 grant。

### 3.4 `has_function_privilege`／`has_column_privilege`／`has_table_privilege`

Mutation A 先撤走本輪全部 19 項新 ACL 重現 before，再以權威 provisioning 還原；每項都有實際 false→true log。9 條 function 嘅 PUBLIC EXECUTE 兩次均 false。

| ACL | Before（撤走） | After（權威還原） |
|---|---:|---:|
| 9 條 function EXECUTE | 全部 **false** | 全部 **true** |
| 4 個 column UPDATE（見 §3.2） | 全部 **false** | 全部 **true** |
| 6 張 diagnostics table SELECT | 全部 **false** | 全部 **true** |
| 9 條 function PUBLIC EXECUTE | false | false |

原始對照喺 `mutation-a-final-2-console.log` 嘅 `SURFACE_FUNCTION_PRIVILEGE`／`SURFACE_COLUMN_PRIVILEGE`／`SURFACE_TABLE_PRIVILEGE`，並存於 evidence `steps.surface_grants_before`／`steps.surface_grants_restored`（各 19 項）。

## 4. Mutation 證明

### Mutation A — 撤本輪新 grant

`node e2e/runtime-role.mjs --surface-mutation=A`

- 撤 9 function＋4 column＋6 table grants 後，19 項 privilege 全 false。
- `POST /api/v1/purchasing/suppliers`：**500／INTERNAL_ERROR**；server log `permission denied for function purchasing_create_supplier`。
- 重跑權威 provisioning：19 項全 true；同 operation **201**。
- `plugin_secrets`、`api_key_hash`、直接 plugin/token/delivery/supplier 寫入仍拒。
- 還原 SHA-256：`7f4dd33003e9ab6cdf1b2969e3eb0731eaba2b46268908e8bb0fd5ce9703118e`。

證據：`/tmp/e2e-runtime-surface/mutation-a-final-2-console.log`，exit 0。

### Mutation B — 回灌 blanket

`node e2e/runtime-role.mjs --surface-mutation=B`

- 先證明 baseline `select * from plugin_secrets` denied。
- 加 `GRANT SELECT,INSERT,UPDATE,DELETE ON ALL TABLES IN SCHEMA public TO lt_e2e_app` 後，負面斷言如預期紅：`query unexpectedly succeeded`。
- 重跑權威 provisioning 後 secret 再 denied、19 項新 ACL 仍 true，SHA-256 同為 `7f4dd33003e9ab6cdf1b2969e3eb0731eaba2b46268908e8bb0fd5ce9703118e`。

證據：`/tmp/e2e-runtime-surface/mutation-b-final-2-console.log`，exit 0。

## 5. 修後 108-operation 掃描表

統計：**108/108；work 107、authz_normal 1、input_state 0、BUG 0、unexpected 0。**「work」包括相應 GET 內容斷言；唯一 403 係初始化鎖。

| Operation | Method | Path | HTTP | Verdict |
|---|---|---|---:|---|
| list_accounts | GET | /api/v1/accounting/accounts | 200 | work |
| create_account | POST | /api/v1/accounting/accounts | 201 | work |
| update_account | PUT | /api/v1/accounting/accounts/{id} | 200 | work |
| delete_account | DELETE | /api/v1/accounting/accounts/{id} | 204 | work |
| account_ledger | GET | /api/v1/accounting/accounts/{id}/ledger | 200 | work |
| list_journals | GET | /api/v1/accounting/journals | 200 | work |
| post_journal | POST | /api/v1/accounting/journals | 201 | work |
| get_journal | GET | /api/v1/accounting/journals/{id} | 200 | work |
| reverse_journal | POST | /api/v1/accounting/journals/{id}/reverse | 201 | work |
| trial_balance | GET | /api/v1/accounting/trial-balance | 200 | work |
| login | POST | /api/v1/auth/login | 200 | work |
| me | GET | /api/v1/auth/me | 200 | work |
| refresh | POST | /api/v1/auth/refresh | 200 | work |
| list_clients | GET | /api/v1/catalog/clients | 200 | work |
| create_client | POST | /api/v1/catalog/clients | 201 | work |
| get_client | GET | /api/v1/catalog/clients/{id} | 200 | work |
| update_client | PUT | /api/v1/catalog/clients/{id} | 200 | work |
| delete_client | DELETE | /api/v1/catalog/clients/{id} | 204 | work |
| patch_client_fields | PATCH | /api/v1/catalog/clients/{id}/custom-fields | 200 | work |
| list_custom_fields | GET | /api/v1/catalog/custom-fields | 200 | work |
| create_custom_field | POST | /api/v1/catalog/custom-fields | 201 | work |
| get_custom_field | GET | /api/v1/catalog/custom-fields/{id} | 200 | work |
| update_custom_field | PUT | /api/v1/catalog/custom-fields/{id} | 200 | work |
| delete_custom_field | DELETE | /api/v1/catalog/custom-fields/{id} | 204 | work |
| list_products | GET | /api/v1/catalog/products | 200 | work |
| create_product | POST | /api/v1/catalog/products | 201 | work |
| product_by_barcode | GET | /api/v1/catalog/products/barcode/{barcode} | 200 | work |
| patch_product_fields | PATCH | /api/v1/catalog/products/custom-fields/{id} | 200 | work |
| get_product | GET | /api/v1/catalog/products/{id} | 200 | work |
| update_product | PUT | /api/v1/catalog/products/{id} | 200 | work |
| delete_product | DELETE | /api/v1/catalog/products/{id} | 204 | work |
| list_audit_logs | GET | /api/v1/enterprise/audit-logs | 200 | work |
| export_audit_logs | GET | /api/v1/enterprise/audit-logs/export | 200 | work |
| backup_guide | GET | /api/v1/enterprise/backup-guide | 200 | work |
| diagnostics | GET | /api/v1/enterprise/diagnostics | 200 | work |
| features | GET | /api/v1/enterprise/features | 200 | work |
| import_license | POST | /api/v1/enterprise/license | 200 | work |
| enterprise_status | GET | /api/v1/enterprise/status | 200 | work |
| list_employees | GET | /api/v1/identity/employees | 200 | work |
| create_employee | POST | /api/v1/identity/employees | 201 | work |
| update_employee | PUT | /api/v1/identity/employees/{id} | 200 | work |
| delete_employee | DELETE | /api/v1/identity/employees/{id} | 204 | work |
| permission_catalog | GET | /api/v1/identity/permissions | 200 | work |
| list_roles | GET | /api/v1/identity/roles | 200 | work |
| create_role | POST | /api/v1/identity/roles | 201 | work |
| update_role | PUT | /api/v1/identity/roles/{id} | 200 | work |
| delete_role | DELETE | /api/v1/identity/roles/{id} | 204 | work |
| list_stores | GET | /api/v1/identity/stores | 200 | work |
| create_store | POST | /api/v1/identity/stores | 201 | work |
| update_store | PUT | /api/v1/identity/stores/{id} | 200 | work |
| delete_store | DELETE | /api/v1/identity/stores/{id} | 204 | work |
| list_warehouses | GET | /api/v1/identity/warehouses | 200 | work |
| create_warehouse | POST | /api/v1/identity/warehouses | 201 | work |
| update_warehouse | PUT | /api/v1/identity/warehouses/{id} | 200 | work |
| delete_warehouse | DELETE | /api/v1/identity/warehouses/{id} | 204 | work |
| commit | POST | /api/v1/import-export/{dataset}/commit | 200 | work |
| dry_run | POST | /api/v1/import-export/{dataset}/dry-run | 200 | work |
| export | GET | /api/v1/import-export/{dataset}/export | 200 | work |
| download_template | GET | /api/v1/import-export/{dataset}/template | 200 | work |
| create_issue | POST | /api/v1/inventory/issues | 201 | work |
| list_layers | GET | /api/v1/inventory/products/{product_id}/layers | 200 | work |
| list_ledger | GET | /api/v1/inventory/products/{product_id}/ledger | 200 | work |
| create_receipt | POST | /api/v1/inventory/receipts | 201 | work |
| list_stock | GET | /api/v1/inventory/stock | 200 | work |
| create_stock_take | POST | /api/v1/inventory/stock-takes | 201 | work |
| approve_stock_take | POST | /api/v1/inventory/stock-takes/{id}/approve | 200 | work |
| cancel_stock_take | POST | /api/v1/inventory/stock-takes/{id}/cancel | 200 | work |
| submit_stock_take | POST | /api/v1/inventory/stock-takes/{id}/submit | 200 | work |
| create_transfer | POST | /api/v1/inventory/transfers | 201 | work |
| cancel_transfer | POST | /api/v1/inventory/transfers/{id}/cancel | 200 | work |
| complete_transfer | POST | /api/v1/inventory/transfers/{id}/complete | 200 | work |
| meta | GET | /api/v1/meta | 200 | work |
| list_plugins | GET | /api/v1/plugins | 200 | work |
| create_plugin | POST | /api/v1/plugins | 201 | work |
| event_schemas | GET | /api/v1/plugins/events | 200 | work |
| token_scopes | GET | /api/v1/plugins/scopes | 200 | work |
| update_plugin | PUT | /api/v1/plugins/{id} | 200 | work |
| deactivate_plugin | DELETE | /api/v1/plugins/{id} | 204 | work |
| list_tokens | GET | /api/v1/plugins/{id}/tokens | 200 | work |
| create_token | POST | /api/v1/plugins/{id}/tokens | 201 | work |
| revoke_token | DELETE | /api/v1/plugins/{id}/tokens/{token_id} | 204 | work |
| checkout | POST | /api/v1/pos/checkout | 201 | work |
| day_close | GET | /api/v1/pos/day-close | 200 | work |
| day_close_entries | GET | /api/v1/pos/day-close/entries | 200 | work |
| day_close_receipt | GET | /api/v1/pos/day-close/receipt | 200 | work |
| list_orders | GET | /api/v1/pos/orders | 200 | work |
| create_order | POST | /api/v1/pos/orders | 201 | work |
| get_order | GET | /api/v1/pos/orders/{id} | 200 | work |
| cancel_order | POST | /api/v1/pos/orders/{id}/cancel | 200 | work |
| complete_order | POST | /api/v1/pos/orders/{id}/checkout | 201 | work |
| receipt | GET | /api/v1/pos/orders/{id}/receipt | 200 | work |
| refund | POST | /api/v1/pos/orders/{id}/returns | 201 | work |
| list_pos_products | GET | /api/v1/pos/products | 200 | work |
| list_purchase_orders | GET | /api/v1/purchasing/purchase-orders | 200 | work |
| receive_purchase | POST | /api/v1/purchasing/purchase-orders | 201 | work |
| get_purchase_order | GET | /api/v1/purchasing/purchase-orders/{id} | 200 | work |
| return_purchase | POST | /api/v1/purchasing/purchase-orders/{id}/returns | 201 | work |
| list_suppliers | GET | /api/v1/purchasing/suppliers | 200 | work |
| create_supplier | POST | /api/v1/purchasing/suppliers | 201 | work |
| get_supplier | GET | /api/v1/purchasing/suppliers/{id} | 200 | work |
| update_supplier | PUT | /api/v1/purchasing/suppliers/{id} | 200 | work |
| delete_supplier | DELETE | /api/v1/purchasing/suppliers/{id} | 204 | work |
| create | POST | /api/v1/setup | 403 | authz_normal |
| status | GET | /api/v1/setup/status | 200 | work |
| list_deliveries | GET | /api/v1/webhooks/deliveries | 200 | work |
| resend_batch | POST | /api/v1/webhooks/deliveries/resend-batch | 200 | work |
| resend_delivery | POST | /api/v1/webhooks/deliveries/{id}/resend | 200 | work |
| health | GET | /health | 200 | work |

## 6. 回歸與清理

| 指令 | 最終結果 |
|---|---|
| `node e2e/run.mjs` | **E2E_PASS**；8 階段＋S1–S7＋W1–W4，17,794ms |
| `node e2e/runtime-role.mjs` | **E2E_RUNTIME_ROLE_PASS mode=full**；真 Chrome／PDF／HMAC／負面保證 |
| `node e2e/runtime-role.mjs --surface` | **E2E_RUNTIME_SURFACE_PASS total=108 bug=0** |
| `node --test e2e/hardening.test.mjs` | baseline 12/12 → 最終 12/12 |
| `cargo fmt --all --check` | PASS，零輸出 |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASS，0 warning |
| `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | PASS，0 warning |
| `cargo test --workspace --no-fail-fast -- --test-threads=1` | **65 binaries／256 passed／0 failed／0 ignored** |
| `cargo test -p lt-api --features ee --no-fail-fast -- --test-threads=1` | **33 binaries／244 passed／0 failed／0 ignored** |
| `gen-openapi`＋`cmp` | **diff 0**；SHA-256 `0eeacde815e002852681bcbad06238922794648210f5edacd2aa8f605a158648` |

測試紀律備註：第一次全量 CE 調用漏帶 `TEST_DATABASE_URL`，屬無效環境調用；第一次有效 CE 跑出初版 row-lock column 嘅 D-2 紅，修正後先取得上述最終 CE／EE 綠證。呢個過程多咗一次無效全量調用，已如實記錄，唔當佢係通過證據。

最終禁區對帳見 §7；所有 E2E run 各自輸出 `CLEANUP_ASSERT`，`lemon_e2e_dbs=0`、`runtime_roles=0`、`idle_in_transaction=0`、`ORPHAN_ASSERT remaining=0`。冇跑根 `docker compose`、冇用 live `lemon` 做業務流量、冇 kill 非本次 process、冇 git add/commit/push/stash、冇刪檔。

## 7. 禁區與殘留風險

- `crates/**` 零改動；既有 migration 逐位元組相同。`docs/**`、`prototype/**`、根 `README.md`／`ENGINEERING.md`、根 compose、`.env*`、`guides/**`、`web-admin/**`、`pos-terminal/**` source、`infra/**`、`.github/**`、`scripts/**` 零差異。npm 只安裝 `pos-terminal/node_modules` 依賴，唔改 source／lockfile。
- 本機長期 stack 仍係 superuser；呢個 class 唔會喺本機日常開發出現，所以必須保留 documented runtime-role E2E。
- 背景 dispatcher 依設計仍用 owner migration pool；HTTP runtime 全部用 `lt_e2e_app`，冇 owner fallback。
- `users.password_hash`／`refresh_tokens.token_hash` 仍係上輪已披露設計例外；今次冇擴大或假稱消除。
- 掃描以 super-admin 驗 DB provisioning；唔代替每個 business role 嘅 RBAC matrix。每個 OpenAPI operation 各打一個合法代表參數集；import/export 以 `products` 為代表，未展開 clients／opening_balances 參數變體。
- 本輪新增 timestamp 單欄 UPDATE 只供 row-lock；其他欄直接寫仍由 ACL 拒絕，有列篡改由 guard trigger 拒絕。其他既有 runtime 直接寫入面（identity／outbox 等）仍屬上輪披露風險。
