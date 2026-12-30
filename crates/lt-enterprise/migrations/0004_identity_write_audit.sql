-- TD-A1：identity 四大主檔 create/update/delete 全部進入受控 Audit 通道。
-- 既有 migration 不改；硬刪 role 以 before_snapshot.id 證明被刪實體。

grant select on stores,warehouses to lt_enterprise_definer;

create or replace function append_audit_log(p_event jsonb) returns uuid
language plpgsql security definer
set search_path = public, pg_temp
as $$
declare
    v_id uuid := gen_random_uuid();
    v_actor uuid := nullif(p_event->>'actor_id','')::uuid;
    v_entity uuid := nullif(p_event->>'entity_id','')::uuid;
    v_action text := p_event->>'action';
    v_entity_type text := p_event->>'entity_type';
    v_user_email text;
    v_secret text;
    v_attested text;
begin
    if p_event is null
        or nullif(p_event->>'organization_id','') is null
        or nullif(v_action,'') is null
        or nullif(v_entity_type,'') is null
        or nullif(p_event->>'entity_id','') is null then
        raise exception 'audit event requires organization_id, action, entity_type and entity_id';
    end if;
    if v_action not in(
        'auth.login',
        'identity.role.created','identity.role.updated','identity.role.deleted',
        'identity.employee.created','identity.employee.updated','identity.employee.deleted',
        'identity.store.created','identity.store.updated','identity.store.deleted',
        'identity.warehouse.created','identity.warehouse.updated','identity.warehouse.deleted',
        'catalog.product.price_changed','inventory.stock_take.approved','pos.return.completed',
        'accounting.journal.posted','plugins.plugin.registered','plugins.token.created','plugins.token.revoked'
    ) then
        raise exception 'unsupported audit action: %',v_action;
    end if;
    if v_actor is null or v_entity is null or nullif(p_event->>'source_ip','') is null then
        raise exception 'audit event requires actor, source_ip and UUID entity_id';
    end if;
    select email into v_user_email from users
      where id=v_actor and organization_id=(p_event->>'organization_id')::uuid and is_active;
    if not found then
        raise exception 'audit actor must be an active user in the event organization';
    end if;
    if nullif(p_event->>'actor_email','') is not null and lower(p_event->>'actor_email')<>lower(v_user_email) then
        raise exception 'audit actor_email does not match actor_id';
    end if;
    if (v_action='auth.login' and (v_entity_type<>'user' or v_entity<>v_actor))
        or (v_action in('identity.role.created','identity.role.updated') and (v_entity_type<>'role' or not exists(select 1 from roles where id=v_entity and organization_id=(p_event->>'organization_id')::uuid)))
        or (v_action='identity.role.deleted' and (v_entity_type<>'role' or coalesce(p_event->'before_snapshot'->>'id','')<>v_entity::text))
        or (v_action in('identity.employee.created','identity.employee.updated','identity.employee.deleted') and (v_entity_type<>'employee' or not exists(select 1 from users where id=v_entity and organization_id=(p_event->>'organization_id')::uuid)))
        or (v_action in('identity.store.created','identity.store.updated','identity.store.deleted') and (v_entity_type<>'store' or not exists(select 1 from stores where id=v_entity and organization_id=(p_event->>'organization_id')::uuid)))
        or (v_action in('identity.warehouse.created','identity.warehouse.updated','identity.warehouse.deleted') and (v_entity_type<>'warehouse' or not exists(select 1 from warehouses w join stores s on s.id=w.store_id where w.id=v_entity and s.organization_id=(p_event->>'organization_id')::uuid)))
        or (v_action='catalog.product.price_changed' and (v_entity_type<>'product' or not exists(select 1 from products where id=v_entity and organization_id=(p_event->>'organization_id')::uuid)))
        or (v_action='inventory.stock_take.approved' and (v_entity_type<>'stock_take' or not exists(select 1 from stock_takes where id=v_entity and organization_id=(p_event->>'organization_id')::uuid)))
        or (v_action='pos.return.completed' and (v_entity_type<>'sales_return' or not exists(select 1 from sales_returns where id=v_entity and organization_id=(p_event->>'organization_id')::uuid)))
        or (v_action='accounting.journal.posted' and (v_entity_type<>'journal_entry' or not exists(select 1 from journal_entries where id=v_entity and organization_id=(p_event->>'organization_id')::uuid)))
        or (v_action='plugins.plugin.registered' and (v_entity_type<>'plugin' or not exists(select 1 from plugins where id=v_entity and organization_id=(p_event->>'organization_id')::uuid)))
        or (v_action in('plugins.token.created','plugins.token.revoked') and (v_entity_type<>'plugin_token' or not exists(
            select 1 from plugin_api_tokens t join plugins p on p.id=t.plugin_id
            where t.id=v_entity and p.organization_id=(p_event->>'organization_id')::uuid
        ))) then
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
        (p_event->>'organization_id')||'|'||v_actor::text||'|'||v_action||'|'||v_entity_type||'|'||v_entity::text||'|'||(p_event->>'source_ip'),
        v_secret,'sha256'),'hex');
    if nullif(p_event->>'attestation','') is distinct from v_attested then
        raise exception 'audit attestation missing or invalid';
    end if;
    insert into audit_logs(
        id,organization_id,actor_id,actor_email,source_ip,action,entity_type,entity_id,
        before_snapshot,after_snapshot,request_id,occurred_at)
    values(
        v_id,(p_event->>'organization_id')::uuid,v_actor,nullif(p_event->>'actor_email',''),
        p_event->>'source_ip',v_action,v_entity_type,p_event->>'entity_id',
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
