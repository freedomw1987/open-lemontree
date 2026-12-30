-- 已運行 PostgreSQL 的權威冪等 provisioning；可重複執行，不重建容器、不清資料。
-- 需要由 migration owner 執行；role／password／search_path 由正確的 PGOPTIONS -c 傳入。

do $$
declare
    v_role text := current_setting('lt.runtime_role', true);
    v_password text := current_setting('lt.runtime_password', true);
    v_table text;
begin
    if v_role is null or v_role = '' then
        raise exception 'lt.runtime_role is required for authoritative runtime role provisioning';
    end if;
    if v_password is null or v_password = '' then
        raise exception 'lt.runtime_password is required for authoritative runtime role provisioning';
    end if;
    if not exists (select 1 from pg_roles where rolname = v_role) then
        execute format('create role %I login nosuperuser nocreatedb nocreaterole noinherit password %L', v_role, v_password);
    end if;
    execute format('alter role %I login nosuperuser nocreatedb nocreaterole noinherit password %L', v_role, v_password);

    -- 舊 volume 可能仍有 blanket ACL；先清零，再只授下列白名單。REVOKE 唔係授權策略。
    execute format('revoke all on all tables in schema %I from %I', current_schema(), v_role);
    execute format('revoke all on all sequences in schema %I from %I', current_schema(), v_role);
    execute format('grant usage on schema %I to %I', current_schema(), v_role);

    -- M01/M02/M03/M05：需要直接 CRUD 的主檔；其餘內部帳本只准經 definer 函式寫。
    foreach v_table in array array['roles','accounts'] loop
        if to_regclass(format('%I.%I',current_schema(),v_table)) is not null then
            execute format('grant select,insert,update,delete on table %I.%I to %I',current_schema(),v_table,v_role);
        end if;
    end loop;
    foreach v_table in array array['stores','warehouses','users','refresh_tokens','products','clients','custom_field_definitions','stock_transfers','stock_takes'] loop
        if to_regclass(format('%I.%I',current_schema(),v_table)) is not null then
            execute format('grant select,insert,update on table %I.%I to %I',current_schema(),v_table,v_role);
        end if;
    end loop;
    foreach v_table in array array['role_permissions','employee_roles','employee_store_scopes','employee_warehouse_scopes'] loop
        if to_regclass(format('%I.%I',current_schema(),v_table)) is not null then
            execute format('grant select,insert,delete on table %I.%I to %I',current_schema(),v_table,v_role);
        end if;
    end loop;
    foreach v_table in array array['organizations','outbox_events','stock_transfer_lines','stock_take_lines'] loop
        if to_regclass(format('%I.%I',current_schema(),v_table)) is not null then
            execute format('grant select,insert on table %I.%I to %I',current_schema(),v_table,v_role);
        end if;
    end loop;
    if to_regclass(format('%I.instance_state',current_schema())) is not null then
        execute format('grant select,update on table %I.instance_state to %I',current_schema(),v_role);
    end if;

    -- /health 只讀成功 migration 數；ledger 只有版本、描述、checksum 等部署 metadata，無業務或認證 secret。
    -- 只授 SELECT；INSERT／UPDATE／DELETE 繼續全拒，避免 runtime 篡改 migration 狀態。
    if to_regclass(format('%I._sqlx_migrations',current_schema())) is not null then
        execute format('grant select on table %I._sqlx_migrations to %I',current_schema(),v_role);
    end if;

    -- SELECT ... FOR UPDATE 也需 UPDATE ACL；這些表的實際寫入仍由 trigger／definer 把關。
    foreach v_table in array array['warehouse_stock_balances','sales_orders','sales_order_lines','purchase_orders','purchase_order_lines'] loop
        if to_regclass(format('%I.%I',current_schema(),v_table)) is not null then
            execute format('grant select,update on table %I.%I to %I',current_schema(),v_table,v_role);
        end if;
    end loop;

    -- M04/M05/M06/M08/M09：查詢所需嘅唯讀表；寫入一律由 SECURITY DEFINER 把關。
    foreach v_table in array array[
        'stock_ledger','fifo_cost_layers',
        'journal_entries','journal_lines','account_balances','party_balances',
        'sales_payments','sales_returns','sales_return_lines',
        'suppliers','purchase_returns','purchase_return_lines',
        'inventory_movement_documents','event_schemas','webhook_deliveries','webhook_dispatch_skips','audit_logs'
    ] loop
        if to_regclass(format('%I.%I',current_schema(),v_table)) is not null then
            execute format('grant select on table %I.%I to %I',current_schema(),v_table,v_role);
        end if;
    end loop;

    -- M07 metadata 可讀，但 credential hash／一次性 claim capability 連 SELECT 都唔准。
    if to_regclass(format('%I.plugins',current_schema())) is not null then
        execute format('revoke select(api_key_hash) on table %I.plugins from %I',current_schema(),v_role);
        execute format('grant select(id,organization_id,name,endpoint_url,subscribed_events,is_active,created_at,updated_at) on table %I.plugins to %I',current_schema(),v_role);
    end if;
    if to_regclass(format('%I.plugin_api_tokens',current_schema())) is not null then
        execute format('revoke select(token_hash) on table %I.plugin_api_tokens from %I',current_schema(),v_role);
        execute format('grant select(id,plugin_id,scopes,expires_at,revoked_at,created_by,created_at) on table %I.plugin_api_tokens to %I',current_schema(),v_role);
    end if;
    if to_regclass(format('%I.webhook_delivery_attempts',current_schema())) is not null then
        execute format('revoke select(claim_token) on table %I.webhook_delivery_attempts from %I',current_schema(),v_role);
        execute format('grant select(id,delivery_id,attempt_no,signature,signed_at,status_code,error,manual,attempted_at,completed_at) on table %I.webhook_delivery_attempts to %I',current_schema(),v_role);
    end if;

    -- repository 喺受控 definer 呼叫之前會 SELECT ... FOR UPDATE；PostgreSQL 要求至少一欄 UPDATE。
    -- 只授一個 mutable metadata／狀態欄作 row-lock 資格，既有 guard trigger 仍拒絕 runtime 直接寫入。
    if to_regclass(format('%I.plugins',current_schema())) is not null then
        execute format('grant update(updated_at) on table %I.plugins to %I',current_schema(),v_role);
    end if;
    if to_regclass(format('%I.plugin_api_tokens',current_schema())) is not null then
        execute format('grant update(created_at) on table %I.plugin_api_tokens to %I',current_schema(),v_role);
    end if;
    if to_regclass(format('%I.webhook_deliveries',current_schema())) is not null then
        execute format('grant update(updated_at) on table %I.webhook_deliveries to %I',current_schema(),v_role);
    end if;
    if to_regclass(format('%I.suppliers',current_schema())) is not null then
        execute format('grant update(updated_at) on table %I.suppliers to %I',current_schema(),v_role);
    end if;

    -- /enterprise/diagnostics 只讀六張 module migration metadata；purchasing/plugins 唔喺 endpoint 嘅固定清單。
    foreach v_table in array array['identity_schema_migrations','catalog_schema_migrations','inventory_schema_migrations','accounting_schema_migrations','pos_schema_migrations','enterprise_schema_migrations'] loop
        if to_regclass(format('%I.%I',current_schema(),v_table)) is not null then
            execute format('grant select on table %I.%I to %I',current_schema(),v_table,v_role);
        end if;
    end loop;
    -- plugin_secrets、audit_context_secrets、accounting_entry_counters、未列出嘅 module *_schema_migrations：零 table grant。
    -- SQLx 自己的 _sqlx_migrations 只有上述 /health 所需 SELECT，唔准任何寫入。

    -- Runtime 唯一直接插入嘅 identity 表係 outbox_events；其他 identity sequence 由 definer 使用。
    if to_regclass(format('%I.outbox_events_sequence_seq',current_schema())) is not null then
        execute format('grant usage on sequence %I.outbox_events_sequence_seq to %I',current_schema(),v_role);
    end if;

    -- append_journal 係高階分派入口；append_journal_low_level 永遠唔授予 runtime。
    if to_regprocedure('append_journal_low_level(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid)') is not null then
        execute format('revoke all on function append_journal_low_level(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid) from %I', v_role);
    end if;
    if to_regprocedure('append_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid)') is not null then
        execute format('revoke all on function append_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid) from %I', v_role);
        execute format('grant execute on function append_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid) to %I', v_role);
    end if;
    if to_regprocedure('reverse_journal(uuid,uuid,uuid,text,text)') is not null then
        execute format('revoke all on function reverse_journal(uuid,uuid,uuid,text,text) from %I', v_role);
        execute format('grant execute on function reverse_journal(uuid,uuid,uuid,text,text) to %I', v_role);
    end if;
    if to_regprocedure('append_stock_ledger(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb)') is not null then
        execute format('revoke all on function append_stock_ledger(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb) from %I', v_role);
        execute format('grant execute on function append_stock_ledger(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb) to %I', v_role);
    end if;
    -- Purchasing return repository 直接呼叫嘅高階 FIFO 入口；函式內核對原 PO、org、layer 與數量。
    if to_regprocedure('append_purchase_return(uuid,uuid,uuid,uuid,numeric,uuid,uuid,jsonb)') is not null then
        execute format('revoke all on function append_purchase_return(uuid,uuid,uuid,uuid,numeric,uuid,uuid,jsonb) from %I', v_role);
        execute format('grant execute on function append_purchase_return(uuid,uuid,uuid,uuid,numeric,uuid,uuid,jsonb) to %I', v_role);
    end if;
    if to_regprocedure('set_stock_transfer_status(uuid,text)') is not null then
        execute format('revoke all on function set_stock_transfer_status(uuid,text) from %I', v_role);
        execute format('grant execute on function set_stock_transfer_status(uuid,text) to %I', v_role);
    end if;
    if to_regprocedure('set_stock_take_status(uuid,text)') is not null then
        execute format('revoke all on function set_stock_take_status(uuid,text) from %I', v_role);
        execute format('grant execute on function set_stock_take_status(uuid,text) to %I', v_role);
    end if;

    -- M06 POS 受控函式：只授 runtime 正路所需 9 條 pos_* 及兩條 post_pos_*；與 migration 0002/0003 簽名逐項對照。
    if to_regprocedure('pos_insert_order(jsonb,jsonb,jsonb)') is not null then
        execute format('revoke all on function pos_insert_order(jsonb,jsonb,jsonb) from %I', v_role);
        execute format('grant execute on function pos_insert_order(jsonb,jsonb,jsonb) to %I', v_role);
    end if;
    if to_regprocedure('pos_set_sale_line_cogs(uuid,numeric,jsonb)') is not null then
        execute format('revoke all on function pos_set_sale_line_cogs(uuid,numeric,jsonb) from %I', v_role);
        execute format('grant execute on function pos_set_sale_line_cogs(uuid,numeric,jsonb) to %I', v_role);
    end if;
    if to_regprocedure('pos_complete_sales_order(uuid,uuid)') is not null then
        execute format('revoke all on function pos_complete_sales_order(uuid,uuid) from %I', v_role);
        execute format('grant execute on function pos_complete_sales_order(uuid,uuid) to %I', v_role);
    end if;
    if to_regprocedure('post_pos_sale_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid)') is not null then
        execute format('revoke all on function post_pos_sale_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid) from %I', v_role);
        execute format('grant execute on function post_pos_sale_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid) to %I', v_role);
    end if;
    if to_regprocedure('post_pos_return_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid)') is not null then
        execute format('revoke all on function post_pos_return_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid) from %I', v_role);
        execute format('grant execute on function post_pos_return_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid) to %I', v_role);
    end if;
    if to_regprocedure('pos_cancel_sales_order(uuid)') is not null then
        execute format('revoke all on function pos_cancel_sales_order(uuid) from %I', v_role);
        execute format('grant execute on function pos_cancel_sales_order(uuid) to %I', v_role);
    end if;
    if to_regprocedure('pos_insert_sales_return(jsonb)') is not null then
        execute format('revoke all on function pos_insert_sales_return(jsonb) from %I', v_role);
        execute format('grant execute on function pos_insert_sales_return(jsonb) to %I', v_role);
    end if;
    if to_regprocedure('pos_insert_sales_return_line(jsonb)') is not null then
        execute format('revoke all on function pos_insert_sales_return_line(jsonb) from %I', v_role);
        execute format('grant execute on function pos_insert_sales_return_line(jsonb) to %I', v_role);
    end if;
    if to_regprocedure('pos_restore_sale_line_quantity(uuid,numeric)') is not null then
        execute format('revoke all on function pos_restore_sale_line_quantity(uuid,numeric) from %I', v_role);
        execute format('grant execute on function pos_restore_sale_line_quantity(uuid,numeric) to %I', v_role);
    end if;
    if to_regprocedure('pos_set_return_journal(uuid,uuid)') is not null then
        execute format('revoke all on function pos_set_return_journal(uuid,uuid) from %I', v_role);
        execute format('grant execute on function pos_set_return_journal(uuid,uuid) to %I', v_role);
    end if;
    if to_regprocedure('pos_update_order_refunded(uuid,text,numeric)') is not null then
        execute format('revoke all on function pos_update_order_refunded(uuid,text,numeric) from %I', v_role);
        execute format('grant execute on function pos_update_order_refunded(uuid,text,numeric) to %I', v_role);
    end if;

    -- M07 runtime API 所需嘅 7 條受控函式；背景 dispatcher 仍用 owner pool，所以唔授 insert/claim/complete/mark/schedule。
    -- 呢個清單對應 routes/plugins.rs、repository.rs 同 auth.rs 實際 call sites；唔開放 plugins 直接 DML 或任何 secret table。
    if to_regprocedure('plugin_create(uuid,uuid,text,text,text[],text,text,uuid)') is not null then
        execute format('revoke all on function plugin_create(uuid,uuid,text,text,text[],text,text,uuid) from %I', v_role);
        execute format('grant execute on function plugin_create(uuid,uuid,text,text,text[],text,text,uuid) to %I', v_role);
    end if;
    if to_regprocedure('plugin_update(uuid,text,text,text[],boolean,uuid)') is not null then
        execute format('revoke all on function plugin_update(uuid,text,text,text[],boolean,uuid) from %I', v_role);
        execute format('grant execute on function plugin_update(uuid,text,text,text[],boolean,uuid) to %I', v_role);
    end if;
    if to_regprocedure('plugin_deactivate(uuid,uuid)') is not null then
        execute format('revoke all on function plugin_deactivate(uuid,uuid) from %I', v_role);
        execute format('grant execute on function plugin_deactivate(uuid,uuid) to %I', v_role);
    end if;
    if to_regprocedure('plugin_create_token(uuid,text,text[],timestamptz,uuid)') is not null then
        execute format('revoke all on function plugin_create_token(uuid,text,text[],timestamptz,uuid) from %I', v_role);
        execute format('grant execute on function plugin_create_token(uuid,text,text[],timestamptz,uuid) to %I', v_role);
    end if;
    if to_regprocedure('plugin_revoke_token(uuid,uuid)') is not null then
        execute format('revoke all on function plugin_revoke_token(uuid,uuid) from %I', v_role);
        execute format('grant execute on function plugin_revoke_token(uuid,uuid) to %I', v_role);
    end if;
    if to_regprocedure('plugin_validate_token(text)') is not null then
        execute format('revoke all on function plugin_validate_token(text) from %I', v_role);
        execute format('grant execute on function plugin_validate_token(text) to %I', v_role);
    end if;
    if to_regprocedure('plugin_resend_delivery(uuid,uuid)') is not null then
        execute format('revoke all on function plugin_resend_delivery(uuid,uuid) from %I', v_role);
        execute format('grant execute on function plugin_resend_delivery(uuid,uuid) to %I', v_role);
    end if;

    -- M09 Purchasing runtime API 直接呼叫嘅 8 條受控函式；供應商、收貨及退貨仍由 definer 做 org／狀態／FIFO 檢查。
    -- 唔授 purchasing guard／trigger 或任何 table 直接寫入；呢啲只係 routes/purchasing.rs → repository.rs 嘅實際 call sites。
    if to_regprocedure('purchasing_create_supplier(jsonb)') is not null then
        execute format('revoke all on function purchasing_create_supplier(jsonb) from %I', v_role);
        execute format('grant execute on function purchasing_create_supplier(jsonb) to %I', v_role);
    end if;
    if to_regprocedure('purchasing_update_supplier(uuid,uuid,jsonb)') is not null then
        execute format('revoke all on function purchasing_update_supplier(uuid,uuid,jsonb) from %I', v_role);
        execute format('grant execute on function purchasing_update_supplier(uuid,uuid,jsonb) to %I', v_role);
    end if;
    if to_regprocedure('purchasing_delete_supplier(uuid,uuid)') is not null then
        execute format('revoke all on function purchasing_delete_supplier(uuid,uuid) from %I', v_role);
        execute format('grant execute on function purchasing_delete_supplier(uuid,uuid) to %I', v_role);
    end if;
    if to_regprocedure('purchasing_insert_receipt(jsonb,jsonb)') is not null then
        execute format('revoke all on function purchasing_insert_receipt(jsonb,jsonb) from %I', v_role);
        execute format('grant execute on function purchasing_insert_receipt(jsonb,jsonb) to %I', v_role);
    end if;
    if to_regprocedure('purchasing_complete_receipt(uuid,uuid)') is not null then
        execute format('revoke all on function purchasing_complete_receipt(uuid,uuid) from %I', v_role);
        execute format('grant execute on function purchasing_complete_receipt(uuid,uuid) to %I', v_role);
    end if;
    if to_regprocedure('purchasing_insert_return(jsonb,jsonb)') is not null then
        execute format('revoke all on function purchasing_insert_return(jsonb,jsonb) from %I', v_role);
        execute format('grant execute on function purchasing_insert_return(jsonb,jsonb) to %I', v_role);
    end if;
    if to_regprocedure('purchasing_set_return_allocations(uuid,uuid,jsonb)') is not null then
        execute format('revoke all on function purchasing_set_return_allocations(uuid,uuid,jsonb) from %I', v_role);
        execute format('grant execute on function purchasing_set_return_allocations(uuid,uuid,jsonb) to %I', v_role);
    end if;
    if to_regprocedure('purchasing_complete_return(uuid,uuid)') is not null then
        execute format('revoke all on function purchasing_complete_return(uuid,uuid) from %I', v_role);
        execute format('grant execute on function purchasing_complete_return(uuid,uuid) to %I', v_role);
    end if;

    -- M08 Audit Log 唯一 append 通道；不授予直接 INSERT/UPDATE/DELETE 穿越 trigger 的能力。
    if to_regprocedure('append_audit_log(jsonb)') is not null then
        execute format('revoke all on function append_audit_log(jsonb) from %I', v_role);
        execute format('grant execute on function append_audit_log(jsonb) to %I', v_role);
    end if;
end;
$$;
