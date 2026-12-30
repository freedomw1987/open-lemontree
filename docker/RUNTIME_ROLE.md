# Least-privilege runtime role（明確 opt-in）

`lt_app` 本身係由 operator 直接用作 `postgres://lt_app:…` 連線嘅 **LOGIN runtime role**，唔係只作授權承載嘅 NOLOGIN group。權威 provisioning 會確保佢存在、`LOGIN`、`NOSUPERUSER`、`NOCREATEDB`、`NOCREATEROLE`、`NOINHERIT`，並使用 operator 提供的密碼。

> **重跑條件（密碼）**：provisioning 每次都會執行 `ALTER ROLE … PASSWORD`。只有重跑所用嘅 `LT_APP_DB_PASSWORD` 與線上 server 現用密碼**完全相同**，先係 safe to rerun；如果用唔同值，已有連線會繼續，但線上 server 嘅**新連線會即刻被 PostgreSQL 拒絕**。要輪換密碼，必須將 provisioning 同 server 的 `DATABASE_URL` 密碼更新當成同一次受控變更，並喺更新後驗證新連線；唔好單獨重跑 provisioning。

## 預設：完全向後兼容

不加任何新變數時，`docker-compose.yml` 沿用修改前的 owner `DATABASE_URL`；`LT_APP_DB_PASSWORD` 不是必填，fresh volume 的 init script 亦會明確 `SKIP`，不會阻礙 `docker compose up -d`。

## D-2 授權策略：逐表／逐欄白名單

`docker/runtime-role-grants.sql` 不再向 `all tables in schema` 授權。每次執行都會：

1. 對目標 schema 的 runtime **撤走所有既有 table／sequence ACL**，清走舊版 blanket grant 殘留；
2. 只重新授予下列白名單；`REVOKE ALL` 係升級清理步驟，唔係授權策略；
3. 保留 migration 已逐項授予的受控 `SECURITY DEFINER` 函式，並由本檔明確補齊 M04／M05／M06／M07／M08／M09 EXECUTE；low-level、plugin insert/claim/complete 等 dispatcher-only 或危險入口不授予 runtime。

### Table ACL 白名單

| Privilege | Tables |
|---|---|
| `SELECT,INSERT,UPDATE,DELETE` | `roles`,`accounts` |
| `SELECT,INSERT,UPDATE` | `stores`,`warehouses`,`users`,`refresh_tokens`,`products`,`clients`,`custom_field_definitions`,`stock_transfers`,`stock_takes` |
| `SELECT,INSERT,DELETE` | `role_permissions`,`employee_roles`,`employee_store_scopes`,`employee_warehouse_scopes` |
| `SELECT,INSERT` | `organizations`,`outbox_events`,`stock_transfer_lines`,`stock_take_lines` |
| `SELECT,UPDATE` | `instance_state`,`warehouse_stock_balances`,`sales_orders`,`sales_order_lines`,`purchase_orders`,`purchase_order_lines` |
| `SELECT` | `stock_ledger`,`fifo_cost_layers`,`journal_entries`,`journal_lines`,`account_balances`,`party_balances`,`sales_payments`,`sales_returns`,`sales_return_lines`,`suppliers`,`purchase_returns`,`purchase_return_lines`,`inventory_movement_documents`,`event_schemas`,`webhook_deliveries`,`webhook_dispatch_skips`,`audit_logs` |
| 逐欄 `SELECT` | `plugins`、`plugin_api_tokens`、`webhook_delivery_attempts` 只授非機密 metadata 欄位 |
| 逐欄 `UPDATE`（只供 row-lock 資格） | `plugins(updated_at)`、`plugin_api_tokens(created_at)`、`webhook_deliveries(updated_at)`、`suppliers(updated_at)`；`name/status/revoked_at` 直接寫仍由 ACL 拒絕，guard trigger 再擋有列嘅篡改 |
| 唯讀 migration metadata | `_sqlx_migrations` 只授 `SELECT`，供 `/health`；`identity/catalog/inventory/accounting/pos/enterprise_schema_migrations` 只授 `SELECT`，供 `/enterprise/diagnostics`；全部拒絕寫入 |

`SELECT ... FOR UPDATE` 在 PostgreSQL 需要至少一欄 `UPDATE` ACL，所以庫存結餘、POS 單據及採購單據保留表級 `UPDATE` 作 row-lock；plugins／token／delivery／supplier 則只授上述**單欄**，唔開全表 UPDATE。既有 trigger 仍禁止直接篡改，實際寫入必須走受控函式。`outbox_events_sequence_seq` 係唯一授予 runtime 的 sequence，因為 runtime 會直接 append outbox；其他 identity sequence 由 definer 使用。

### Function ACL 白名單（POS-S2）

Provisioning 不再只依賴 migration 副作用，而係自己逐條 `REVOKE` 後再 `GRANT EXECUTE` 以下 **9 條 `pos_*`** 函數給 runtime：

| 用途 | 函數簽名 |
|---|---|
| 建單／完成／取消 | `pos_insert_order(jsonb,jsonb,jsonb)`、`pos_complete_sales_order(uuid,uuid)`、`pos_cancel_sales_order(uuid)` |
| FIFO 成本 | `pos_set_sale_line_cogs(uuid,numeric,jsonb)` |
| 退貨及回沖 | `pos_insert_sales_return(jsonb)`、`pos_insert_sales_return_line(jsonb)`、`pos_restore_sale_line_quantity(uuid,numeric)`、`pos_set_return_journal(uuid,uuid)`、`pos_update_order_refunded(uuid,text,numeric)` |

POS 正帳目機亦需要 `post_pos_sale_journal(...)` 及 `post_pos_return_journal(...)` 兩條分錄函式，已按既有簽名單獨授予。以上已包括 POS runtime 正路；**冇** 授予 plugin claim/complete，亦無因此新增 `plugin_secrets`、`audit_context_secrets` 或 credential hash 讀寫權。`PUBLIC` 不會取得這些函數權限。

### Function ACL 白名單（M07 runtime API）

Provisioning 另外逐條授予以下 **7 條**受控 definer 函式，令自訂 `LT_RUNTIME_ROLE` 同樣可以使用已文件的插件 API；唔再依賴 migration 寫死 `lt_app` 嘅副作用：

| 用途 | 函數簽名 |
|---|---|
| 註冊／更新／停用插件 | `plugin_create(uuid,uuid,text,text,text[],text,text,uuid)`、`plugin_update(uuid,text,text,text[],boolean,uuid)`、`plugin_deactivate(uuid,uuid)` |
| Scoped token | `plugin_create_token(uuid,text,text[],timestamptz,uuid)`、`plugin_revoke_token(uuid,uuid)`、`plugin_validate_token(text)` |
| 手動重送死信 | `plugin_resend_delivery(uuid,uuid)` |

呢 7 條對應 `routes/plugins.rs`、`lt-plugins/src/repository.rs` 及 `auth.rs` 嘅 runtime call sites。背景 dispatcher 依設計使用 owner migration pool，所以 `plugin_insert_delivery`、`plugin_claim_deliveries`、`plugin_complete_attempt`、`plugin_mark_delivered`、`plugin_schedule_retry` **唔授予 runtime**。`plugins` 直接 `INSERT`／`DELETE`、`plugin_secrets` 全表及 `plugins.api_key_hash` 欄位仍然零權限；`plugins(updated_at)` 嘅單欄 UPDATE 只供上述 row-lock，`name` 等其他欄位直接寫仍由 ACL 拒絕，guard trigger 會再拒絕有列嘅篡改。插件註冊只能經 `plugin_create` 由 definer 寫入，PUBLIC 亦冇呢啲函式嘅 EXECUTE。

### Function ACL 白名單（M09 Purchasing）

全表面掃描證實 purchasing repository 直接呼叫以下 **8 條**受控函式；provisioning 逐條 `REVOKE` 後再授予 runtime，PUBLIC 維持零 EXECUTE：

| 用途 | 函數簽名 |
|---|---|
| 供應商建立／更新／刪除 | `purchasing_create_supplier(jsonb)`、`purchasing_update_supplier(uuid,uuid,jsonb)`、`purchasing_delete_supplier(uuid,uuid)` |
| 採購收貨 | `purchasing_insert_receipt(jsonb,jsonb)`、`purchasing_complete_receipt(uuid,uuid)` |
| 採購退貨 | `purchasing_insert_return(jsonb,jsonb)`、`purchasing_set_return_allocations(uuid,uuid,jsonb)`、`purchasing_complete_return(uuid,uuid)` |

退貨 FIFO 亦需要 `append_purchase_return(uuid,uuid,uuid,uuid,numeric,uuid,uuid,jsonb)`；呢個高階入口會核對組織、原收貨單、FIFO layer 同數量，先單獨授予，唔開放任何 low-level guard／trigger function 或 purchasing table 直接寫入。

`_sqlx_migrations` 含版本、描述、checksum、執行時間及成功狀態等部署 metadata；diagnostics 嘅六張 module migration table 只含版本號與套用時間。兩者都冇業務資料或認證 secret；`SELECT` 唔會令 runtime 可以執行、跳過或刪改 migration。呢個窄例外避免健康檢查／去敏診斷喺 least-privilege 模式下噴 `permission denied`，寫入仍由 ACL 拒絕。未列明嘅 `purchasing_schema_migrations`／`plugins_schema_migrations` 維持零 table grant。

### 機密／雜湊／token 掃描結果

| Table／欄位 | 性質 | Runtime 判定 |
|---|---|---|
| `plugin_secrets.hmac_secret` | 原始 webhook HMAC secret | **整表零權限**；只有 plugin definer 可讀及 write-once |
| `audit_context_secrets.secret` | 原始 audit attestation HMAC secret | **整表零權限**；owner 設定、enterprise definer 內部使用 |
| `plugins.api_key_hash` | Plugin API key SHA-256 | **欄位零權限**；只授 `id,organization_id,name,endpoint_url,subscribed_events,is_active,created_at,updated_at` |
| `plugin_api_tokens.token_hash` | Scoped token SHA-256 | **欄位零權限**；只授 `id,plugin_id,scopes,expires_at,revoked_at,created_by,created_at` |
| `webhook_delivery_attempts.claim_token` | 一次性 delivery claim capability | **欄位零權限**；只授非 capability metadata；claim/complete 由 owner worker 執行 |
| `users.password_hash` | Argon2id password hash | **保留，屬設計例外**，見下節 |
| `refresh_tokens.token_hash` | 高熵 refresh token SHA-256 | **保留**：登入、rotation、撤銷要直接查／插／更新；外洩雜湊唔等於可還原高熵 token，但仍是殘留風險 |
| `journal_entries.request_hash`、`sales_orders.request_hash`、`sales_returns.request_hash`、`purchase_orders.request_hash`、`purchase_returns.request_hash` | 冪等 request fingerprint，唔係認證 secret | 查詢所需；相關單據寫入仍受 definer／immutable trigger 限制 |
| `webhook_deliveries.signature`、`webhook_delivery_attempts.signature` | HMAC 輸出，唔係 secret | 可供派送審計；冇 raw secret 不能產生新簽名，attempt claim token 另已封鎖 |

因此 `has_table_privilege(lt_app,'plugins','SELECT')`、`plugin_api_tokens` 及 `webhook_delivery_attempts` 會係 **false**（冇 table-level SELECT），但各自 metadata 欄位的 `has_column_privilege(...,'SELECT')` 係 true；呢個係刻意的欄位級收窄，唔係功能缺失。

### `users.password_hash` 例外（未消除，唔假稱已修）

Password 認證必須讀取 Argon2id hash，員工建立／改密亦要寫入，所以 runtime 讀寫 `users.password_hash` 屬**設計所需**。呢個 pre-existing 曝露**沒有在今次修復中消失**：風險由 Argon2id 嘅計算成本、密碼政策、登入速率限制及 database 存取控制承擔。欄位級 grant 或 view 都唔可以喺不改變現有 `LocalAuthProvider` 直接 `SELECT password_hash` 嘅前提下移除呢項權限；要再收窄須另做「認證移至受控函式」改造，唔屬本檔可獨立完成嘅範圍。

`plugin_secrets`、`audit_context_secrets`、`accounting_entry_counters` 以及未列明嘅 module `*_schema_migrations` 都冇 runtime table grant；SQLx 自己嘅 `_sqlx_migrations` 只有上述 `/health` 所需 `SELECT`，六張 diagnostics metadata table 亦只有 `SELECT`。

### Runtime 直接寫入面（保留風險）

身份／權限模型需要 runtime 直接寫 `users`（包括 `role`、`is_super_admin`、`password_hash`）、`employee_roles` 同 `role_permissions`；所以呢個 role 一旦被攻破，可以改密或提權，風險同 `users.password_hash` 可讀同級，由 M02 權限模型及 database 存取控制承擔。各模組亦需要直接 append `outbox_events`，即 runtime 有能力偽造事件並觸發 webhook 派送；呢兩項都係 pre-existing 設計取捨，D-2 冇令佢哋擴大，要再收窄須另做受控函式／事件驗證改造。

## 既有安裝嘅升級步驟

1. 在本地 `.env`（gitignored）新增獨立密碼，不要與 owner 共用：

   ```sh
   LT_APP_DB_PASSWORD=<由 openssl rand -base64 24 產生的獨立密碼>
   ```

2. 在 repo 根目錄，對**正在運行**的 postgres 執行冪等 provisioning；不用停止或重建容器，也不會刪除 volume：

   ```sh
   export LT_APP_DB_PASSWORD
   ./scripts/provision-runtime-role.sh
   ```

   預期輸出：

   ```text
   RUNTIME_ROLE_PROVISION=START mode=COMPOSE role=lt_app schema=public (existing volume, no restart)
   RUNTIME_ROLE_PROVISION=PASS role=lt_app schema=public (role + schema DML + M04/M05 EXECUTE grants applied; safe to rerun)
   NEXT: docker compose -f docker-compose.yml -f docker-compose.runtime-role.yml up -d
   ```

   **舊 volume 必須重跑呢一步**：只更新 SQL 檔會影響之後執行，唔會自動撤走数据库入面已存在的 blanket ACL。重跑會先撤走目標 schema 的 runtime table／sequence ACL，再套用上述白名單；業務資料不變。

   **呢度嘅「safe to rerun」只適用於沿用同一個 `LT_APP_DB_PASSWORD`**。Provisioning 會重設 role 密碼，即使 role 已存在都一樣；如填入新值，必須同步更新並重啟使用該 role 嘅 server，否則新連線會出現 `password authentication failed`。輸出尾段嘅 `safe to rerun` 亦要按呢個密碼條件理解。

   無 compose stack 嘅 CI／遠端 DB 可改用直連模式；未設 `LT_PROVISION_PG_TARGET` 時，上述 compose 流程完全唔變：

   ```sh
   LT_PROVISION_PG_TARGET=localhost:5432 \
   POSTGRES_USER=lemon POSTGRES_DB=lemon POSTGRES_PASSWORD=<owner-password> \
   LT_APP_DB_PASSWORD=<runtime-password> \
     ./scripts/provision-runtime-role.sh
   ```

   直連需要 owner 嘅 SCRAM 密碼；可用 `LT_PROVISION_PSQL` 指定 psql executable。本機無 psql 時，`scripts/psql-direct-docker.sh` 以獨立 ephemeral client container 直連，唔經 compose exec。

3. 明確使用 override 啟動安全模式：

   ```sh
   docker compose -f docker-compose.yml -f docker-compose.runtime-role.yml up -d
   ```

   只有這個 override 會把 API 的 runtime `DATABASE_URL` 改為 `lt_app`；migration 仍由 owner URL 執行，背景 webhook worker 亦依設計使用 migration／dispatcher owner pool，而唔係受限 HTTP runtime pool。

4. 驗證：

   ```sh
   docker compose ps
   docker compose logs --tail=100 api
   ```

   預期 API 正常啟動，能登入、庫存收發、採購收貨／退貨、POS 結帳、過帳、插件派送及 audit append。`plugin_secrets`、`audit_context_secrets` 及上述 credential hash／claim token 直讀應為 `permission denied`。若 provisioning 未跑或密碼不一致，API 會連線失敗；不要刪除 volume。

   OpenAPI 全表面掃描涵蓋 108 個 operation；冇發現需要額外 owner／operator 先可以用嘅 API。重複 `POST /api/v1/setup` 回 403 係初始化鎖定（初次 setup 已由 runtime 實跑 201），唔應為咗綠燈而開放重設。背景 dispatcher 仍屬上述 owner-only 設計界線。

## 失敗回滾

無論 provisioning 或 override 啟動失敗，直接用**不含 override** 的原始指令即可回復修改前的 owner runtime 行為：

```sh
docker compose up -d
```

Provisioning 只建立／更新角色及 ACL，不刪改業務資料；預設 Compose 不使用該角色，所以回滾不需要刪角色或清資料。若只想取消安全模式，移除本地 `.env` 的 `LT_APP_DB_PASSWORD` 亦可，但密碼是否存在不影響預設啟動。

## 本機狀態聲明

本機運行中嘅 stack 未經重建，所以而家仍然用 superuser；要生效須按上述步驟執行。測試使用獨立 schema／role，不要求停止現有服務。
