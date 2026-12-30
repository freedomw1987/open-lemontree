-- Audit rollout：全模組寫入事件共用受控 append 通道；舊 migration 保持不變。
-- 硬刪除的 role／supplier／account 以 snapshot 內 id + organization_id 驗證被刪實體歸屬。

grant select on clients,custom_field_definitions,stock_ledger,stock_transfers,sales_orders,
    suppliers,purchase_orders,purchase_returns,webhook_deliveries,organizations
    to lt_enterprise_definer;

create or replace function append_audit_log(p_event jsonb) returns uuid
language plpgsql security definer
set search_path = public, pg_temp
as $$
declare
    v_id uuid := gen_random_uuid();
    v_actor uuid := nullif(p_event->>'actor_id','')::uuid;
    v_entity uuid := nullif(p_event->>'entity_id','')::uuid;
    v_org uuid := nullif(p_event->>'organization_id','')::uuid;
    v_action text := p_event->>'action';
    v_entity_type text := p_event->>'entity_type';
    v_user_email text;
    v_secret text;
    v_attested text;
    v_entity_valid boolean := false;
begin
    if p_event is null or v_org is null or nullif(v_action,'') is null
        or nullif(v_entity_type,'') is null or nullif(p_event->>'entity_id','') is null then
        raise exception 'audit event requires organization_id, action, entity_type and entity_id';
    end if;
    if v_action not in(
        'auth.login','auth.refreshed',
        'identity.role.created','identity.role.updated','identity.role.deleted',
        'identity.employee.created','identity.employee.updated','identity.employee.deleted',
        'identity.store.created','identity.store.updated','identity.store.deleted',
        'identity.warehouse.created','identity.warehouse.updated','identity.warehouse.deleted',
        'catalog.product.created','catalog.product.updated','catalog.product.deleted','catalog.product.price_changed',
        'catalog.client.created','catalog.client.updated','catalog.client.deleted',
        'catalog.custom_field.created','catalog.custom_field.updated','catalog.custom_field.deleted',
        'inventory.receipt.created','inventory.issue.created',
        'inventory.transfer.created','inventory.transfer.completed','inventory.transfer.cancelled',
        'inventory.stock_take.created','inventory.stock_take.submitted','inventory.stock_take.approved','inventory.stock_take.cancelled',
        'pos.checkout.completed','pos.order.created','pos.order.completed','pos.order.cancelled','pos.return.completed',
        'purchasing.supplier.created','purchasing.supplier.updated','purchasing.supplier.deleted',
        'purchase.received','purchase.returned',
        'accounting.account.created','accounting.account.updated','accounting.account.deleted','accounting.journal.posted',
        'plugins.plugin.registered','plugins.plugin.updated','plugins.plugin.deleted',
        'plugins.token.created','plugins.token.revoked','plugins.delivery.resent',
        'catalog.import.completed','catalog.export.completed','setup.initialized','enterprise.license.imported'
    ) then
        raise exception 'unsupported audit action: %',v_action;
    end if;
    if v_actor is null or v_entity is null or nullif(p_event->>'source_ip','') is null then
        raise exception 'audit event requires actor, source_ip and UUID entity_id';
    end if;
    select email into v_user_email from users where id=v_actor and organization_id=v_org and is_active;
    if not found then
        raise exception 'audit actor must be an active user in the event organization';
    end if;
    if nullif(p_event->>'actor_email','') is not null and lower(p_event->>'actor_email')<>lower(v_user_email) then
        raise exception 'audit actor_email does not match actor_id';
    end if;

    v_entity_valid := case
        when v_action in('auth.login','auth.refreshed') then v_entity_type='user' and v_entity=v_actor
        when v_action in('identity.role.created','identity.role.updated') then v_entity_type='role'
            and exists(select 1 from roles where id=v_entity and organization_id=v_org)
        when v_action='identity.role.deleted' then v_entity_type='role'
            and p_event->'before_snapshot'->>'id'=v_entity::text
            and p_event->'before_snapshot'->>'organization_id'=v_org::text
        when v_action in('identity.employee.created','identity.employee.updated','identity.employee.deleted') then v_entity_type='employee'
            and exists(select 1 from users where id=v_entity and organization_id=v_org)
        when v_action in('identity.store.created','identity.store.updated','identity.store.deleted') then v_entity_type='store'
            and exists(select 1 from stores where id=v_entity and organization_id=v_org)
        when v_action in('identity.warehouse.created','identity.warehouse.updated','identity.warehouse.deleted') then v_entity_type='warehouse'
            and exists(select 1 from warehouses w join stores s on s.id=w.store_id where w.id=v_entity and s.organization_id=v_org)
        when v_action in('catalog.product.created','catalog.product.updated','catalog.product.deleted','catalog.product.price_changed') then v_entity_type='product'
            and exists(select 1 from products where id=v_entity and organization_id=v_org)
        when v_action in('catalog.client.created','catalog.client.updated','catalog.client.deleted') then v_entity_type='client'
            and exists(select 1 from clients where id=v_entity and organization_id=v_org)
        when v_action in('catalog.custom_field.created','catalog.custom_field.updated','catalog.custom_field.deleted') then v_entity_type='custom_field'
            and exists(select 1 from custom_field_definitions where id=v_entity and organization_id=v_org)
        when v_action in('inventory.receipt.created','inventory.issue.created') then v_entity_type='stock_ledger'
            and exists(select 1 from stock_ledger where id=v_entity and organization_id=v_org)
        when v_action in('inventory.transfer.created','inventory.transfer.completed','inventory.transfer.cancelled') then v_entity_type='stock_transfer'
            and exists(select 1 from stock_transfers where id=v_entity and organization_id=v_org)
        when v_action in('inventory.stock_take.created','inventory.stock_take.submitted','inventory.stock_take.approved','inventory.stock_take.cancelled') then v_entity_type='stock_take'
            and exists(select 1 from stock_takes where id=v_entity and organization_id=v_org)
        when v_action in('pos.checkout.completed','pos.order.created','pos.order.completed','pos.order.cancelled') then v_entity_type='sales_order'
            and exists(select 1 from sales_orders where id=v_entity and organization_id=v_org)
        when v_action='pos.return.completed' then v_entity_type='sales_return'
            and exists(select 1 from sales_returns where id=v_entity and organization_id=v_org)
        when v_action in('purchasing.supplier.created','purchasing.supplier.updated') then v_entity_type='supplier'
            and exists(select 1 from suppliers where id=v_entity and organization_id=v_org)
        when v_action='purchasing.supplier.deleted' then v_entity_type='supplier'
            and p_event->'before_snapshot'->>'id'=v_entity::text
            and p_event->'before_snapshot'->>'organization_id'=v_org::text
        when v_action='purchase.received' then v_entity_type='purchase_order'
            and exists(select 1 from purchase_orders where id=v_entity and organization_id=v_org)
        when v_action='purchase.returned' then v_entity_type='purchase_return'
            and exists(select 1 from purchase_returns where id=v_entity and organization_id=v_org)
        when v_action in('accounting.account.created','accounting.account.updated') then v_entity_type='account'
            and exists(select 1 from accounts where id=v_entity and organization_id=v_org)
        when v_action='accounting.account.deleted' then v_entity_type='account'
            and p_event->'before_snapshot'->>'id'=v_entity::text
            and p_event->'before_snapshot'->>'organization_id'=v_org::text
        when v_action='accounting.journal.posted' then v_entity_type='journal_entry'
            and exists(select 1 from journal_entries where id=v_entity and organization_id=v_org)
        when v_action in('plugins.plugin.registered','plugins.plugin.updated','plugins.plugin.deleted') then v_entity_type='plugin'
            and exists(select 1 from plugins where id=v_entity and organization_id=v_org)
        when v_action in('plugins.token.created','plugins.token.revoked') then v_entity_type='plugin_token'
            and exists(select 1 from plugin_api_tokens t join plugins p on p.id=t.plugin_id where t.id=v_entity and p.organization_id=v_org)
        when v_action='plugins.delivery.resent' then v_entity_type='webhook_delivery'
            and exists(select 1 from webhook_deliveries d join plugins p on p.id=d.plugin_id where d.id=v_entity and p.organization_id=v_org)
        when v_action in('catalog.import.completed','catalog.export.completed','setup.initialized','enterprise.license.imported') then v_entity_type='organization'
            and v_entity=v_org and exists(select 1 from organizations where id=v_org)
        else false
    end;
    if not v_entity_valid then
        raise exception 'audit entity does not match action and organization';
    end if;
    if jsonb_typeof(coalesce(p_event->'before_snapshot','{}'::jsonb))<>'object'
        or jsonb_typeof(coalesce(p_event->'after_snapshot','{}'::jsonb))<>'object' then
        raise exception 'audit snapshots must be JSON objects';
    end if;
    select secret into v_secret from audit_context_secrets where id=1;
    if v_secret is null then
        raise exception 'audit attestation secret is not configured';
    end if;
    v_attested:=encode(public.hmac(
        v_org::text||'|'||v_actor::text||'|'||v_action||'|'||v_entity_type||'|'||v_entity::text||'|'||(p_event->>'source_ip'),
        v_secret,'sha256'),'hex');
    if nullif(p_event->>'attestation','') is distinct from v_attested then
        raise exception 'audit attestation missing or invalid';
    end if;
    insert into audit_logs(
        id,organization_id,actor_id,actor_email,source_ip,action,entity_type,entity_id,
        before_snapshot,after_snapshot,request_id,occurred_at)
    values(
        v_id,v_org,v_actor,nullif(p_event->>'actor_email',''),p_event->>'source_ip',
        v_action,v_entity_type,p_event->>'entity_id',
        coalesce(p_event->'before_snapshot','{}'::jsonb),coalesce(p_event->'after_snapshot','{}'::jsonb),
        nullif(p_event->>'request_id',''),now());
    return v_id;
end;
$$;
do $$ begin
    execute format('alter function append_audit_log(jsonb) set search_path = %I, pg_temp',current_schema());
    execute format('alter function append_audit_log(jsonb) owner to lt_enterprise_definer');
end $$;
revoke all on function append_audit_log(jsonb) from public;
grant execute on function append_audit_log(jsonb) to lt_enterprise_definer;
do $$ begin
    if exists(select 1 from pg_roles where rolname='lt_app') then
        grant execute on function append_audit_log(jsonb) to lt_app;
    end if;
end $$;
