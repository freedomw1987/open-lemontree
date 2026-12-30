-- M08 append-only Audit Log：唯一 INSERT 通道為 SECURITY DEFINER append_audit_log(jsonb)。
-- current_user 防線不接受任何 client 可設定的 GUC；owner／runtime 直寫同樣被拒。
create extension if not exists pgcrypto;

do $$ begin
    if not exists(select 1 from pg_roles where rolname='lt_enterprise_definer') then
        create role lt_enterprise_definer nologin;
    end if;
end $$;
do $$ begin execute format('grant usage on schema %I to lt_enterprise_definer',current_schema()); end $$;

-- 只有 definer 可讀取 attestation key；設定募式拒絕 runtime，不依賴 client GUC 寫入後門。
create table audit_context_secrets (
    id smallint primary key check(id=1),
    secret text not null
);
revoke all on audit_context_secrets from public;
alter table audit_context_secrets owner to lt_enterprise_definer;
grant select on audit_context_secrets to lt_enterprise_definer;

create function configure_audit_context_secret(p_secret text) returns void
language plpgsql security definer as $$
begin
    if session_user='lt_app' then
        raise exception 'runtime cannot configure audit attestation secret';
    end if;
    if p_secret is null or length(p_secret)<32 then
        raise exception 'audit attestation secret must contain at least 32 characters';
    end if;
    insert into audit_context_secrets(id,secret) values(1,p_secret)
      on conflict(id) do update set secret=excluded.secret;
end;
$$;
alter function configure_audit_context_secret(text) owner to lt_enterprise_definer;
revoke all on function configure_audit_context_secret(text) from public;
grant execute on function configure_audit_context_secret(text) to lt_enterprise_definer;
do $$ begin
    execute format('grant execute on function configure_audit_context_secret(text) to %I',current_user);
end $$;

create table audit_logs (
    id uuid primary key default gen_random_uuid(),
    organization_id uuid not null references organizations(id) on delete restrict,
    actor_id uuid,
    actor_email text,
    source_ip text not null,
    action text not null,
    entity_type text not null,
    entity_id text not null,
    before_snapshot jsonb not null default '{}'::jsonb,
    after_snapshot jsonb not null default '{}'::jsonb,
    request_id text,
    occurred_at timestamptz not null default now()
);
create index audit_logs_occurred on audit_logs(organization_id,occurred_at desc,id);
create index audit_logs_actor on audit_logs(organization_id,actor_id,occurred_at desc);
create index audit_logs_entity on audit_logs(organization_id,entity_type,entity_id,occurred_at desc);

grant select,insert on audit_logs to lt_enterprise_definer;
grant select on users,roles,products,stock_takes,sales_returns to lt_enterprise_definer;
revoke insert,update,delete,truncate on audit_logs from public;

create function audit_logs_insert_channel() returns trigger language plpgsql as $$
begin
    if current_user <> 'lt_enterprise_definer' then
        raise exception 'direct audit log writes are forbidden; use append_audit_log(jsonb)';
    end if;
    return new;
end;
$$;
create trigger audit_logs_insert_guard before insert on audit_logs
for each row execute function audit_logs_insert_channel();

create function audit_logs_append_only() returns trigger language plpgsql as $$
begin
    raise exception 'audit_logs are append-only; UPDATE and DELETE are forbidden';
end;
$$;
create trigger audit_logs_update_guard before update on audit_logs
for each row execute function audit_logs_append_only();
create trigger audit_logs_delete_guard before delete on audit_logs
for each row execute function audit_logs_append_only();

create function audit_logs_no_truncate() returns trigger language plpgsql as $$
begin
    raise exception 'audit_logs are append-only; TRUNCATE is forbidden';
end;
$$;
create trigger audit_logs_truncate_guard before truncate on audit_logs
for each statement execute function audit_logs_no_truncate();

create function append_audit_log(p_event jsonb) returns uuid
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
    if v_action not in('auth.login','identity.role.updated','catalog.product.price_changed','inventory.stock_take.approved','pos.return.completed') then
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
        or (v_action='identity.role.updated' and (v_entity_type<>'role' or not exists(select 1 from roles where id=v_entity and organization_id=(p_event->>'organization_id')::uuid)))
        or (v_action='catalog.product.price_changed' and (v_entity_type<>'product' or not exists(select 1 from products where id=v_entity and organization_id=(p_event->>'organization_id')::uuid)))
        or (v_action='inventory.stock_take.approved' and (v_entity_type<>'stock_take' or not exists(select 1 from stock_takes where id=v_entity and organization_id=(p_event->>'organization_id')::uuid)))
        or (v_action='pos.return.completed' and (v_entity_type<>'sales_return' or not exists(select 1 from sales_returns where id=v_entity and organization_id=(p_event->>'organization_id')::uuid))) then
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
        v_id,
        (p_event->>'organization_id')::uuid,
        nullif(p_event->>'actor_id','')::uuid,
        nullif(p_event->>'actor_email',''),
        coalesce(nullif(p_event->>'source_ip',''),'unknown'),
        p_event->>'action',p_event->>'entity_type',p_event->>'entity_id',
        coalesce(p_event->'before_snapshot','{}'::jsonb),
        coalesce(p_event->'after_snapshot','{}'::jsonb),
        nullif(p_event->>'request_id',''),now());
    return v_id;
end;
$$;

-- search_path 在 function 執行時綁定目前 migration schema，避免安全 definer 搜尋路徑劫持。
do $$ begin
    execute format('alter function append_audit_log(jsonb) set search_path = %I, pg_temp',current_schema());
    execute format('alter function append_audit_log(jsonb) owner to lt_enterprise_definer');
end $$;
revoke all on function append_audit_log(jsonb) from public;
grant execute on function append_audit_log(jsonb) to lt_enterprise_definer;
do $$ begin
    if exists(select 1 from pg_roles where rolname='lt_app') then
        grant select on audit_logs to lt_app;
        grant execute on function append_audit_log(jsonb) to lt_app;
    end if;
end $$;
