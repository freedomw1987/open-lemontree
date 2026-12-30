# D-2 — Runtime role 逐表 least-privilege 修復報告

## 1. 問題與修復範圍

舊 `docker/runtime-role-grants.sql` 以一句 `grant select,insert,update,delete on all tables in schema ...` 覆蓋 migration 的表級最小權限。A/B 已重現：migration-only 的 `lt_app` 讀 `plugin_secrets` 被拒，但跑完舊 provisioning 後變成可讀，可取得 webhook HMAC secret。

今次只改權威 provisioning SQL、其文檔及測試／本報告；`scripts/provision-runtime-role.sh` **零改動**，`docker/**` 其他檔零改動，既有 migration 零改動。新策略是：先撤走舊 volume 的 runtime table／sequence ACL，再按表、按欄白名單授權；機密表不授權，業務寫入盡量只走 SECURITY DEFINER。

修改檔：

- `docker/runtime-role-grants.sql`
- `docker/RUNTIME_ROLE.md`
- `crates/lt-api/tests/d2_least_privilege.rs`（新增）
- `crates/lt-api/tests/m00_us_008_hardening.rs`（接受更窄 ACL 的 `permission denied`）
- `crates/lt-api/tests/m00_us_010_shell_provisioning.rs`（不再要求 `table_count * 4` blanket grants）
- `reports/D-2-least-privilege-grants.md`

## 2. 新授權策略

| Privilege | Tables |
|---|---|
| `SELECT,INSERT,UPDATE,DELETE` | `roles`,`accounts` |
| `SELECT,INSERT,UPDATE` | `stores`,`warehouses`,`users`,`refresh_tokens`,`products`,`clients`,`custom_field_definitions`,`stock_transfers`,`stock_takes` |
| `SELECT,INSERT,DELETE` | `role_permissions`,`employee_roles`,`employee_store_scopes`,`employee_warehouse_scopes` |
| `SELECT,INSERT` | `organizations`,`outbox_events`,`stock_transfer_lines`,`stock_take_lines` |
| `SELECT,UPDATE` | `instance_state`,`warehouse_stock_balances`,`sales_orders`,`sales_order_lines`,`purchase_orders`,`purchase_order_lines` |
| `SELECT` | `stock_ledger`,`fifo_cost_layers`,`journal_entries`,`journal_lines`,`account_balances`,`party_balances`,`sales_payments`,`sales_returns`,`sales_return_lines`,`suppliers`,`purchase_returns`,`purchase_return_lines`,`inventory_movement_documents`,`event_schemas`,`webhook_deliveries`,`webhook_dispatch_skips`,`audit_logs` |
| 逐欄 `SELECT` | `plugins`,`plugin_api_tokens`,`webhook_delivery_attempts` 只授非機密 metadata |

`SELECT ... FOR UPDATE` 需要 `UPDATE` ACL，因此庫存結餘、POS 及採購單據保留 `UPDATE` 作 row-lock；既有 trigger 仍禁止直接篡改。只有 `outbox_events_sequence_seq` 獲 sequence usage，因 runtime 會直接 append outbox。

### 全部機密／hash／token 欄位判定

| Table／欄位 | 判定 |
|---|---|
| `plugin_secrets.hmac_secret` | 原始 webhook HMAC secret；整表零權限 |
| `audit_context_secrets.secret` | 原始 audit HMAC secret；整表零權限 |
| `plugins.api_key_hash` | credential hash 欄位零權限；metadata 欄位可讀 |
| `plugin_api_tokens.token_hash` | credential hash 欄位零權限；metadata 欄位可讀 |
| `webhook_delivery_attempts.claim_token` | 一次性 capability 欄位零權限；metadata 欄位可讀 |
| `users.password_hash` | **保留**：Argon2id 認證及員工密碼管理所需，屬未消除的設計例外 |
| `refresh_tokens.token_hash` | **保留**：高熵 refresh token rotation／revoke 所需，屬殘留風險 |
| `journal_entries.request_hash` | 冪等 fingerprint，非認證 secret；查詢需要 |
| `sales_orders.request_hash`,`sales_returns.request_hash` | 冪等 fingerprint，非認證 secret；查詢需要 |
| `purchase_orders.request_hash`,`purchase_returns.request_hash` | 冪等 fingerprint，非認證 secret；查詢需要 |
| `webhook_deliveries.signature`,`webhook_delivery_attempts.signature` | HMAC 輸出，非 secret；審計可讀，raw secret 與 claim capability 已封鎖 |

`plugin_secrets`、`audit_context_secrets`、`accounting_entry_counters`、全部 `*_schema_migrations` 都沒有 runtime table grant。三個逐欄授權表的 `has_table_privilege(...,'SELECT')` 是 false，但 metadata 欄的 `has_column_privilege(...,'SELECT')` 是 true，屬刻意收窄。

### `users.password_hash` 例外（沒有假稱已修）

現有 `LocalAuthProvider` 直接執行 `SELECT password_hash`，員工建立／改密亦直接寫入，所以只用 grant 檔或 view 不能在維持功能下移除這項權限。Runtime 仍可讀寫 `users.password_hash`；這是 pre-existing 且今次**未消除**的風險，由 Argon2id、密碼政策、登入速率限制及 DB 存取控制承擔。進一步收窄需要另做「認證移至受控函式」改造。

## 3. Migration `grant ... to lt_app` 全掃描

掃描指令：

```sh
rg -n -i 'grant\s+.*\bto\s+lt_app\b' crates/*/migrations/*.sql
```

實際輸出 51 行：

```text
crates/lt-accounting/migrations/0004_high_level_runtime_posting.sql:65: grant execute on function append_journal(...) to lt_app;
crates/lt-enterprise/migrations/0001_audit_logs.sql:174: grant select on audit_logs to lt_app;
crates/lt-enterprise/migrations/0001_audit_logs.sql:175: grant execute on function append_audit_log(jsonb) to lt_app;
crates/lt-accounting/migrations/0003_runtime_role_grants.sql:10: grant usage on schema ... to lt_app
crates/lt-accounting/migrations/0003_runtime_role_grants.sql:11: grant select,insert,update,delete on all tables in schema ... to lt_app
crates/lt-accounting/migrations/0003_runtime_role_grants.sql:12: grant usage on all sequences in schema ... to lt_app
crates/lt-accounting/migrations/0003_runtime_role_grants.sql:13: grant execute on function append_journal(...) to lt_app;
crates/lt-accounting/migrations/0003_runtime_role_grants.sql:14: grant execute on function reverse_journal(uuid,uuid,uuid,text,text) to lt_app;
crates/lt-pos/migrations/0005_documented_posting_and_fifo_shape.sql:120: grant execute on function post_pos_sale_journal(...) to lt_app;
crates/lt-pos/migrations/0005_documented_posting_and_fifo_shape.sql:121: grant execute on function post_pos_return_journal(...) to lt_app;
crates/lt-pos/migrations/0005_documented_posting_and_fifo_shape.sql:166: grant execute on function pos_set_sale_line_cogs(uuid,numeric,jsonb) to lt_app;
crates/lt-pos/migrations/0003_pos_write_invariants.sql:143: grant execute on function pos_insert_order(jsonb,jsonb,jsonb) to lt_app;
crates/lt-pos/migrations/0003_pos_write_invariants.sql:144: grant execute on function pos_complete_sales_order(uuid,uuid) to lt_app;
crates/lt-inventory/migrations/0003_runtime_function_grants.sql:10: grant execute on function append_stock_ledger(...) to lt_app;
crates/lt-inventory/migrations/0003_runtime_function_grants.sql:11: grant execute on function set_stock_transfer_status(uuid,text) to lt_app;
crates/lt-inventory/migrations/0003_runtime_function_grants.sql:12: grant execute on function set_stock_take_status(uuid,text) to lt_app;
crates/lt-inventory/migrations/0004_runtime_function_grants_completion.sql:16: grant execute on function append_stock_ledger(...) to lt_app;
crates/lt-inventory/migrations/0004_runtime_function_grants_completion.sql:17: grant execute on function set_stock_transfer_status(uuid,text) to lt_app;
crates/lt-inventory/migrations/0004_runtime_function_grants_completion.sql:18: grant execute on function set_stock_take_status(uuid,text) to lt_app;
crates/lt-inventory/migrations/0005_pos_fifo.sql:159: grant execute on function append_stock_ledger(...) to lt_app;
crates/lt-pos/migrations/0002_pos_hardening.sql:134: grant execute on function pos_insert_order(jsonb,jsonb,jsonb) to lt_app;
crates/lt-pos/migrations/0002_pos_hardening.sql:135: grant execute on function pos_set_sale_line_cogs(uuid,numeric,jsonb) to lt_app;
crates/lt-pos/migrations/0002_pos_hardening.sql:136: grant execute on function pos_complete_sales_order(uuid,uuid) to lt_app;
crates/lt-pos/migrations/0002_pos_hardening.sql:137: grant execute on function pos_cancel_sales_order(uuid) to lt_app;
crates/lt-pos/migrations/0002_pos_hardening.sql:138: grant execute on function pos_insert_sales_return(jsonb) to lt_app;
crates/lt-pos/migrations/0002_pos_hardening.sql:139: grant execute on function pos_insert_sales_return_line(jsonb) to lt_app;
crates/lt-pos/migrations/0002_pos_hardening.sql:140: grant execute on function pos_restore_sale_line_quantity(uuid,numeric) to lt_app;
crates/lt-pos/migrations/0002_pos_hardening.sql:141: grant execute on function pos_set_return_journal(uuid,uuid) to lt_app;
crates/lt-pos/migrations/0002_pos_hardening.sql:142: grant execute on function pos_update_order_refunded(uuid,text,numeric) to lt_app;
crates/lt-pos/migrations/0001_pos_init.sql:214: grant usage on schema ... to lt_app
crates/lt-pos/migrations/0001_pos_init.sql:215: grant select,insert,update on sales_orders,sales_order_lines,sales_payments,sales_returns,sales_return_lines to lt_app;
crates/lt-inventory/migrations/0006_purchase_fifo.sql:68: grant execute on function append_purchase_return(...) to lt_app;
crates/lt-plugins/migrations/0001_plugins_init.sql:517: grant select on event_schemas,plugins,plugin_api_tokens,webhook_deliveries,webhook_delivery_attempts,webhook_dispatch_skips to lt_app;
crates/lt-plugins/migrations/0001_plugins_init.sql:518: grant insert,update,delete on plugin_api_tokens,webhook_deliveries to lt_app;
crates/lt-plugins/migrations/0001_plugins_init.sql:519: grant insert,update,delete on webhook_delivery_attempts to lt_app;
crates/lt-plugins/migrations/0001_plugins_init.sql:534: dynamic grant execute on function ... to lt_app
crates/lt-purchasing/migrations/0001_purchasing_init.sql:486: grant usage on schema ... to lt_app
crates/lt-purchasing/migrations/0001_purchasing_init.sql:487: grant select on suppliers,purchase_orders,purchase_order_lines,purchase_returns,purchase_return_lines to lt_app;
crates/lt-purchasing/migrations/0001_purchasing_init.sql:488: grant execute on function purchasing_create_supplier(jsonb) to lt_app;
crates/lt-purchasing/migrations/0001_purchasing_init.sql:489: grant execute on function purchasing_update_supplier(uuid,uuid,jsonb) to lt_app;
crates/lt-purchasing/migrations/0001_purchasing_init.sql:490: grant execute on function purchasing_delete_supplier(uuid,uuid) to lt_app;
crates/lt-purchasing/migrations/0001_purchasing_init.sql:491: grant execute on function purchasing_insert_receipt(jsonb,jsonb) to lt_app;
crates/lt-purchasing/migrations/0001_purchasing_init.sql:492: grant execute on function purchasing_complete_receipt(uuid,uuid) to lt_app;
crates/lt-purchasing/migrations/0001_purchasing_init.sql:493: grant execute on function purchasing_insert_return(jsonb,jsonb) to lt_app;
crates/lt-purchasing/migrations/0001_purchasing_init.sql:494: grant execute on function purchasing_set_return_allocations(uuid,jsonb) to lt_app;
crates/lt-purchasing/migrations/0001_purchasing_init.sql:495: grant execute on function purchasing_complete_return(uuid,uuid) to lt_app;
crates/lt-purchasing/migrations/0002_dual_write_invariants.sql:54: grant select on inventory_movement_documents to lt_app;
crates/lt-purchasing/migrations/0002_dual_write_invariants.sql:130: grant execute on function append_stock_ledger(...) to lt_app;
crates/lt-purchasing/migrations/0002_dual_write_invariants.sql:311: grant execute on function purchasing_set_return_allocations(uuid,uuid,jsonb) to lt_app;
crates/lt-purchasing/migrations/0002_dual_write_invariants.sql:386: grant execute on function append_purchase_return(...) to lt_app;
crates/lt-purchasing/migrations/0002_dual_write_invariants.sql:446: grant execute on function purchasing_insert_return(jsonb,jsonb) to lt_app;
```

M07 動態函式白名單實際是 `plugin_create`,`plugin_update`,`plugin_deactivate`,`plugin_create_token`,`plugin_revoke_token`,`plugin_validate_token`,`plugin_insert_delivery`,`plugin_resend_delivery`；claim/complete 不在名單。所有 migration 函式 grant 保留，provisioning 主要修正 table／sequence ACL。

**殘留事實**：`lt-accounting/0003_runtime_role_grants.sql` 自己仍有舊 blanket grant，但依題意 migration 必須逐位元組不變。它只影響執行到 M05 當時已存在的表；M07/M08 較後建立的 raw secret 表在 migration-only A/B 中仍被拒。權威 provisioning 現在會撤走這個舊 ACL，所以舊 volume 必須重跑 provisioning。

## 4. SQL diff 與文檔更新

### `docker/runtime-role-grants.sql` diff

```diff
@@ -5,6 +5,7 @@
 declare
     v_role text := current_setting('lt.runtime_role', true);
     v_password text := current_setting('lt.runtime_password', true);
+    v_table text;
 begin
@@ -17,10 +18,76 @@
-    execute format('grant select, insert, update, delete on all tables in schema %I to %I', current_schema(), v_role);
-    execute format('grant usage on all sequences in schema %I to %I', current_schema(), v_role);
+    -- 舊 volume 可能仍有 blanket ACL；先清零，再只授下列白名單。REVOKE 唔係授權策略。
+    execute format('revoke all on all tables in schema %I from %I', current_schema(), v_role);
+    execute format('revoke all on all sequences in schema %I from %I', current_schema(), v_role);
     execute format('grant usage on schema %I to %I', current_schema(), v_role);
+
+    -- M01/M02/M03/M05：需要直接 CRUD 的主檔；其餘內部帳本只准經 definer 函式寫。
+    foreach v_table in array array['roles','accounts'] loop
+        if to_regclass(format('%I.%I',current_schema(),v_table)) is not null then
+            execute format('grant select,insert,update,delete on table %I.%I to %I',current_schema(),v_table,v_role);
+        end if;
+    end loop;
+    foreach v_table in array array['stores','warehouses','users','refresh_tokens','products','clients','custom_field_definitions','stock_transfers','stock_takes'] loop
+        if to_regclass(format('%I.%I',current_schema(),v_table)) is not null then
+            execute format('grant select,insert,update on table %I.%I to %I',current_schema(),v_table,v_role);
+        end if;
+    end loop;
+    foreach v_table in array array['role_permissions','employee_roles','employee_store_scopes','employee_warehouse_scopes'] loop
+        if to_regclass(format('%I.%I',current_schema(),v_table)) is not null then
+            execute format('grant select,insert,delete on table %I.%I to %I',current_schema(),v_table,v_role);
+        end if;
+    end loop;
+    foreach v_table in array array['organizations','outbox_events','stock_transfer_lines','stock_take_lines'] loop
+        if to_regclass(format('%I.%I',current_schema(),v_table)) is not null then
+            execute format('grant select,insert on table %I.%I to %I',current_schema(),v_table,v_role);
+        end if;
+    end loop;
+    if to_regclass(format('%I.instance_state',current_schema())) is not null then
+        execute format('grant select,update on table %I.instance_state to %I',current_schema(),v_role);
+    end if;
+
+    -- SELECT ... FOR UPDATE 也需 UPDATE ACL；這些表的實際寫入仍由 trigger／definer 把關。
+    foreach v_table in array array['warehouse_stock_balances','sales_orders','sales_order_lines','purchase_orders','purchase_order_lines'] loop
+        if to_regclass(format('%I.%I',current_schema(),v_table)) is not null then
+            execute format('grant select,update on table %I.%I to %I',current_schema(),v_table,v_role);
+        end if;
+    end loop;
+
+    -- M04/M05/M06/M08/M09：查詢所需嘅唯讀表；寫入一律由 SECURITY DEFINER 把關。
+    foreach v_table in array array[
+        'stock_ledger','fifo_cost_layers',
+        'journal_entries','journal_lines','account_balances','party_balances',
+        'sales_payments','sales_returns','sales_return_lines',
+        'suppliers','purchase_returns','purchase_return_lines',
+        'inventory_movement_documents','event_schemas','webhook_deliveries','webhook_dispatch_skips','audit_logs'
+    ] loop
+        if to_regclass(format('%I.%I',current_schema(),v_table)) is not null then
+            execute format('grant select on table %I.%I to %I',current_schema(),v_table,v_role);
+        end if;
+    end loop;
+
+    -- M07 metadata 可讀，但 credential hash／一次性 claim capability 連 SELECT 都唔准。
+    if to_regclass(format('%I.plugins',current_schema())) is not null then
+        execute format('revoke select(api_key_hash) on table %I.plugins from %I',current_schema(),v_role);
+        execute format('grant select(id,organization_id,name,endpoint_url,subscribed_events,is_active,created_at,updated_at) on table %I.plugins to %I',current_schema(),v_role);
+    end if;
+    if to_regclass(format('%I.plugin_api_tokens',current_schema())) is not null then
+        execute format('revoke select(token_hash) on table %I.plugin_api_tokens from %I',current_schema(),v_role);
+        execute format('grant select(id,plugin_id,scopes,expires_at,revoked_at,created_by,created_at) on table %I.plugin_api_tokens to %I',current_schema(),v_role);
+    end if;
+    if to_regclass(format('%I.webhook_delivery_attempts',current_schema())) is not null then
+        execute format('revoke select(claim_token) on table %I.webhook_delivery_attempts from %I',current_schema(),v_role);
+        execute format('grant select(id,delivery_id,attempt_no,signature,signed_at,status_code,error,manual,attempted_at,completed_at) on table %I.webhook_delivery_attempts to %I',current_schema(),v_role);
+    end if;
+    -- plugin_secrets、audit_context_secrets、accounting_entry_counters、*_schema_migrations：零 table grant。
+
+    -- Runtime 唯一直接插入嘅 identity 表係 outbox_events；其他 identity sequence 由 definer 使用。
+    if to_regclass(format('%I.outbox_events_sequence_seq',current_schema())) is not null then
+        execute format('grant usage on sequence %I.outbox_events_sequence_seq to %I',current_schema(),v_role);
+    end if;
```

其餘 M04／M05／M06／M08 函式段落逐字保留。`grant ... on all tables` 已不存在；`revoke ... on all tables` 只用來清理舊 volume。

### `docker/RUNTIME_ROLE.md` 更新段落

新增「D-2 授權策略：逐表／逐欄白名單」、「Table ACL 白名單」、「機密／雜湊／token 掃描結果」及「`users.password_hash` 例外（未消除，唔假稱已修）」。升級段明確寫明：

> 舊 volume 必須重跑呢一步：只更新 SQL 檔會影響之後執行，唔會自動撤走数据库入面已存在的 blanket ACL。重跑會先撤走目標 schema 的 runtime table／sequence ACL，再套用上述白名單；業務資料不變。

文檔亦說明逐欄 SELECT 的 `has_table_privilege=false` 語義、row-lock 所需 UPDATE、唯一 sequence、owner webhook worker，以及回滾只涉及角色／ACL，不刪業務資料。

## 5. 新集成測試與 A/B 實際輸出

測試：`crates/lt-api/tests/d2_least_privilege.rs`  
名稱：`d2_provisioning_revokes_blanket_grants_and_preserves_six_module_paths`  
使用每測試獨立 schema，真正建立並連接非 superuser `lt_app`，另用本地 HTTP receiver 做真 webhook 派送。

### TDD 紅燈（舊 SQL）

```text
D2_AB_MIGRATION_ONLY plugin_secrets=ERROR: error returned from database: permission denied for table plugin_secrets at line 2812
thread ... panicked ...: plugin_secrets SELECT must be false after provisioning
test result: FAILED. 0 passed; 1 failed
```

### 新 SQL 的 A/B 核心證據

```text
D2_AB_MIGRATION_ONLY plugin_secrets=ERROR: error returned from database: permission denied for table plugin_secrets at line 2812
D2_AB_AFTER_NEW_PROVISION plugin_secrets=ERROR: error returned from database: permission denied for table plugin_secrets at line 2812
```

### `has_table_privilege`／`has_column_privilege` 對照表

```text
D2_TABLE_PRIV table=plugin_secrets SELECT=false
D2_TABLE_PRIV table=audit_context_secrets SELECT=false
D2_TABLE_PRIV table=plugins SELECT=false
D2_TABLE_PRIV table=plugin_api_tokens SELECT=false
D2_TABLE_PRIV table=webhook_delivery_attempts SELECT=false
D2_TABLE_PRIV table=instance_state SELECT=true
D2_TABLE_PRIV table=organizations SELECT=true
D2_TABLE_PRIV table=stores SELECT=true
D2_TABLE_PRIV table=warehouses SELECT=true
D2_TABLE_PRIV table=users SELECT=true
D2_TABLE_PRIV table=roles SELECT=true
D2_TABLE_PRIV table=role_permissions SELECT=true
D2_TABLE_PRIV table=employee_roles SELECT=true
D2_TABLE_PRIV table=employee_store_scopes SELECT=true
D2_TABLE_PRIV table=employee_warehouse_scopes SELECT=true
D2_TABLE_PRIV table=refresh_tokens SELECT=true
D2_TABLE_PRIV table=products SELECT=true
D2_TABLE_PRIV table=clients SELECT=true
D2_TABLE_PRIV table=custom_field_definitions SELECT=true
D2_TABLE_PRIV table=outbox_events SELECT=true
D2_TABLE_PRIV table=warehouse_stock_balances SELECT=true
D2_TABLE_PRIV table=stock_ledger SELECT=true
D2_TABLE_PRIV table=fifo_cost_layers SELECT=true
D2_TABLE_PRIV table=stock_transfers SELECT=true
D2_TABLE_PRIV table=stock_transfer_lines SELECT=true
D2_TABLE_PRIV table=stock_takes SELECT=true
D2_TABLE_PRIV table=stock_take_lines SELECT=true
D2_TABLE_PRIV table=accounts SELECT=true
D2_TABLE_PRIV table=journal_entries SELECT=true
D2_TABLE_PRIV table=journal_lines SELECT=true
D2_TABLE_PRIV table=account_balances SELECT=true
D2_TABLE_PRIV table=party_balances SELECT=true
D2_TABLE_PRIV table=sales_orders SELECT=true
D2_TABLE_PRIV table=sales_order_lines SELECT=true
D2_TABLE_PRIV table=sales_payments SELECT=true
D2_TABLE_PRIV table=sales_returns SELECT=true
D2_TABLE_PRIV table=sales_return_lines SELECT=true
D2_TABLE_PRIV table=suppliers SELECT=true
D2_TABLE_PRIV table=purchase_orders SELECT=true
D2_TABLE_PRIV table=purchase_order_lines SELECT=true
D2_TABLE_PRIV table=purchase_returns SELECT=true
D2_TABLE_PRIV table=purchase_return_lines SELECT=true
D2_TABLE_PRIV table=inventory_movement_documents SELECT=true
D2_TABLE_PRIV table=event_schemas SELECT=true
D2_TABLE_PRIV table=webhook_deliveries SELECT=true
D2_TABLE_PRIV table=webhook_dispatch_skips SELECT=true
D2_TABLE_PRIV table=audit_logs SELECT=true
D2_METADATA_COLUMN plugins.id SELECT=true
D2_METADATA_COLUMN plugin_api_tokens.id SELECT=true
D2_METADATA_COLUMN webhook_delivery_attempts.id SELECT=true
D2_COLUMN_PRIV plugins.api_key_hash SELECT=false
D2_COLUMN_PRIV plugin_api_tokens.token_hash SELECT=false
D2_COLUMN_PRIV webhook_delivery_attempts.claim_token SELECT=false
D2_AUTH_EXCEPTION users.password_hash SELECT=true
D2_AUTH_EXCEPTION refresh_tokens.token_hash SELECT=true
```

### 直讀機密、直插／直改 plugin／delivery 的真錯誤

```text
select secret from audit_context_secrets
  ERROR: permission denied for table audit_context_secrets
select api_key_hash from plugins
  ERROR: permission denied for table plugins
select token_hash from plugin_api_tokens
  ERROR: permission denied for table plugin_api_tokens
select claim_token from webhook_delivery_attempts
  ERROR: permission denied for table webhook_delivery_attempts
insert into plugins(...)                       ERROR: permission denied for table plugins
update plugins set name='attacker'             ERROR: permission denied for table plugins
insert into webhook_deliveries(...)            ERROR: permission denied for table webhook_deliveries
update webhook_deliveries set status='pending' ERROR: permission denied for table webhook_deliveries
insert into plugin_api_tokens(...)             ERROR: permission denied for table plugin_api_tokens
insert into webhook_delivery_attempts(...)     ERROR: permission denied for table webhook_delivery_attempts
```

### 六個模組正路成功

```text
D2_NORMAL M04_receipts=201
D2_NORMAL M04_issues=201
D2_NORMAL M09_supplier=201 M09_receipt=201
D2_NORMAL M05_post_journal=201
D2_NORMAL M06_checkout=201 M07_plugin_create=201
D2_NORMAL M07_http_dispatch=delivered:1 receiver=1 owner_worker_by_design=true
D2_NORMAL M08_append_audit_log=OK
test result: ok. 1 passed; 0 failed
```

M07 背景 worker 按既有設計使用 owner pool；HTTP runtime 註冊插件成功，真 HTTP receiver 收到一次派送。M08 attestation 由 owner/server 計算，runtime 只經 `append_audit_log` append。

Shell wrapper 亦實跑兩輪（新 role／既有 NOLOGIN role）：

```text
M05_SHELL_GRANTS existing_nologin=false rolcanlogin=true definer_execute=5/5 table_dml_grants=84 below_blanket=228 secret_table_grants=0 stock_ledger_select=true api_key_hash_select=false
M05_SHELL_GRANTS existing_nologin=true  rolcanlogin=true definer_execute=5/5 table_dml_grants=84 below_blanket=228 secret_table_grants=0 stock_ledger_select=true api_key_hash_select=false
M05_SHELL_ROLE_COUNT before=36 after=36
test result: ok. 1 passed; 0 failed
```

## 6. 全量驗證證據

### 6.1 Format／clippy

```text
$ cargo fmt --all --check
(exit 0, no output)

$ cargo clippy --workspace --all-targets -- -D warnings
Checking lt-core ...
Checking lt-api ...
Finished `dev` profile ... (0 failed warnings)
```

### 6.2 CE workspace（逐 binary）

指令：`cargo test --workspace -- --test-threads=1`。Serial 是為避免既有 cluster-role 測試互相影響；全量只跑這一次。結果 **60 個 test binaries／doc-test groups，232 passed，0 failed**（baseline 231＋新測試 1）。

```text
lt-accounting lib                                      0/0
lt-accounting tests/domain.rs                          3/3
lt-api lib/bin/gen-openapi/bin/server                  0/0 each
lt-api tests/api.rs                                    5/5
lt-api tests/d2_least_privilege.rs                     1/1
lt-api tests/error_envelope.rs                         3/3
lt-api tests/m00_us_001.rs                             8/8
lt-api tests/m00_us_002.rs                             9/9
lt-api tests/m00_us_003.rs                            12/12
lt-api tests/m00_us_004.rs                            18/18
lt-api tests/m00_us_005a.rs                           20/20
lt-api tests/m00_us_005a_review.rs                    18/18
lt-api tests/m00_us_006.rs                            18/18
lt-api tests/m00_us_006_review_fixes.rs                1/1
lt-api tests/m00_us_007.rs                            17/17
lt-api tests/m00_us_007_dispatcher_startup.rs          1/1
lt-api tests/m00_us_008.rs (CE)                        0/0
lt-api tests/m00_us_008_ce.rs                          1/1
lt-api tests/m00_us_008_hardening.rs                   6/6
lt-api tests/m00_us_010.rs                            14/14
lt-api tests/m00_us_010_provisioning.rs                2/2
lt-api tests/m00_us_010_review_fixes.rs               10/10
lt-api tests/m00_us_010_shell_provisioning.rs          1/1
lt-api tests/m00_us_011.rs                             8/8
lt-api tests/m00_us_011_review_fixes.rs                4/4
lt-api tests/role_guard.rs                             0/0
lt-api tests/server_startup.rs                         3/3
lt-catalog lib                                         0/0
lt-catalog tests/csv_io.rs                             3/3
lt-core lib                                            0/0
lt-core tests/core.rs                                  6/6
lt-enterprise lib                                      0/0
lt-enterprise tests/enterprise.rs                      3/3
lt-enterprise tests/license_ee.rs (CE)                 0/0
lt-events lib                                          0/0
lt-events tests/events.rs                              4/4
lt-foundation lib                                      2/2
lt-foundation tests/auth.rs                            4/4
lt-foundation tests/config.rs                          8/8
lt-foundation tests/setup.rs                           8/8
lt-identity lib                                        0/0
lt-inventory lib                                       2/2
lt-plugins lib                                         0/0
lt-plugins tests/m07_unit.rs                           4/4
lt-pos lib                                             3/3
lt-purchasing lib                                      2/2
12 crate doc-test groups                               0/0 each
TOTAL                                                232/232
```

### 6.3 EE lt-api（逐 binary）

指令：`cargo test -p lt-api --features ee -- --test-threads=1`。結果 **28 個 test binaries／doc-test groups，187 passed，0 failed**（baseline 186＋新測試 1）。

```text
lt-api lib/bin/gen-openapi/bin/server                  0/0 each
tests/api.rs                                           5/5
tests/d2_least_privilege.rs                            1/1
tests/error_envelope.rs                                3/3
tests/m00_us_001.rs                                    8/8
tests/m00_us_002.rs                                    9/9
tests/m00_us_003.rs                                   12/12
tests/m00_us_004.rs                                   18/18
tests/m00_us_005a.rs                                  20/20
tests/m00_us_005a_review.rs                           18/18
tests/m00_us_006.rs                                   18/18
tests/m00_us_006_review_fixes.rs                       1/1
tests/m00_us_007.rs                                   17/17
tests/m00_us_007_dispatcher_startup.rs                 1/1
tests/m00_us_008.rs (EE)                               7/7
tests/m00_us_008_ce.rs                                 1/1
tests/m00_us_008_hardening.rs                          6/6
tests/m00_us_010.rs                                   14/14
tests/m00_us_010_provisioning.rs                       2/2
tests/m00_us_010_review_fixes.rs                      10/10
tests/m00_us_010_shell_provisioning.rs                 1/1
tests/m00_us_011.rs                                    8/8
tests/m00_us_011_review_fixes.rs                       4/4
tests/role_guard.rs                                    0/0
tests/server_startup.rs                                3/3
doc-tests lt-api                                       0/0
TOTAL                                                187/187
```

### 6.4 OpenAPI／Redocly

```text
$ cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json
wrote openapi/openapi.json
$ cargo run -q -p lt-api --bin gen-openapi -- /tmp/d2-least-privilege/openapi.json
wrote /tmp/d2-least-privilege/openapi.json
$ diff -u openapi/openapi.json /tmp/d2-least-privilege/openapi.json
OPENAPI_DIFF_LINES=0
$ npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json
openapi/openapi.json: validated in 69ms
Woohoo! Your API description is valid.
```

### 6.5 前端四項

```text
web-admin npm test:       tests 25, pass 25, fail 0
web-admin npm run typecheck: tsc --noEmit, exit 0
web-admin npm run lint:      oxlint, exit 0
web-admin npm run build:     35 modules transformed; built in 85ms; exit 0
```

`pos-terminal` 沒有觸碰。

## 7. 禁區與 byte-identity

修改前對禁區及 migration 建 SHA-256 manifest，完成後 `shasum -a 256 -c` 全過：

```text
PROTECTED_FILES_OK=188
  docs/**, prototype/**, guides/**, pos-terminal/**, infra/**, .github/**
ROOT_PROTECTED_OK=4
  README.md, ENGINEERING.md, docker-compose.yml, .env.example
MIGRATIONS_BYTE_IDENTICAL=22
Any failures: (none)
```

沒有 `git add`／`commit`／`push`／`stash`，沒有跑根 `docker compose`，沒有刪 repo 檔。Shell 測試的 ephemeral postgres client 使用 `docker run --rm`；D-2 失敗迭代留下的 4 個獨立測試 schema 已清理，成功測試自行 teardown：

```text
DROPPED_D2_SCHEMA=lt_test_577b7db407534aeeb33fc7168fb7f39d
DROPPED_D2_SCHEMA=lt_test_5074e807cf614efe8d23378ca1d3a85d
DROPPED_D2_SCHEMA=lt_test_6a333e492eb94f6d9b3ea9d3fd3dca39
DROPPED_D2_SCHEMA=lt_test_fde5474ad0f24ccb8a7acf6999d3f605
D2_SCHEMAS_LEFT=0
```

## 8. 未做／殘留風險

1. **`users.password_hash` 仍可被 runtime 讀寫**：這是現行本地 Argon2id 認證及員工密碼管理所需，今次沒有消除，也沒有聲稱已修。要真正移走，需要新認證 definer API 及應用改造。
2. **`refresh_tokens.token_hash` 仍可被 runtime 讀寫**：refresh rotation／revoke 直接依賴它；SHA-256 對高熵隨機 token 提供一定保護，但仍是應記錄的殘留曝露。
3. **舊 accounting migration 的 blanket grant 未改**：因既有 migration 必須 byte-identical，不能回寫。新權威 provisioning 會撤走其 ACL；未跑 provisioning 的安裝不應被視為已完成 D-2 安全模式。升級文檔已把重跑列為必要步驟。
4. **部分單據保留 UPDATE ACL**：只為 PostgreSQL `SELECT ... FOR UPDATE` row-lock；實際篡改仍由既有 trigger 拒絕。整合測試確認 plugin／delivery 直寫是 ACL `permission denied`，M04／M06／M09 正路仍成功。
5. **沒有重建或重啟現有 compose stack**：依禁區只以獨立 schema 做真 PostgreSQL 測試；生產舊 volume 要由 operator 按 `docker/RUNTIME_ROLE.md` 重跑 provisioning 才生效。
