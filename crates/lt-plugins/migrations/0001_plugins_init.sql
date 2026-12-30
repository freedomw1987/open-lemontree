-- M07 插件框架：版本化事件、DB 內部 HMAC、一次性 claim/complete、死信、Scoped Token。
-- Secret 與公開 plugin metadata 分表；lt_app 不可讀 secret，亦不可寫 plugins。

do $$
begin
    if not exists(select 1 from pg_extension where extname='pgcrypto') then
        execute 'create extension pgcrypto schema public';
    elsif not exists(select 1 from pg_extension where extname='pgcrypto' and extnamespace='public'::regnamespace) then
        execute 'alter extension pgcrypto set schema public';
    end if;
end;
$$;

do $$ begin
    if not exists(select 1 from pg_roles where rolname='lt_plugins_definer') then
        create role lt_plugins_definer nologin;
    end if;
end $$;
do $$ begin execute format('grant usage on schema %I to lt_plugins_definer',current_schema()); end $$;

create table event_schemas (
    event_type text not null,
    version text not null,
    schema jsonb not null,
    created_at timestamptz not null default now(),
    primary key(event_type,version)
);
insert into event_schemas(event_type,version,schema) values
('client.created','v1','{"type":"object","required":["id","code","name","custom_fields"]}'),
('client.updated','v1','{"type":"object","required":["id","code","name","custom_fields"]}'),
('client.deactivated','v1','{"type":"object","required":["id","code","name","custom_fields"]}'),
('custom_field.created','v1','{"type":"object","required":["id","entity","key","action"]}'),
('custom_field.updated','v1','{"type":"object","required":["id","entity","key","action"]}'),
('custom_field.disabled','v1','{"type":"object","required":["id","entity","key","action"]}'),
('journal.posted','v1','{"type":"object","required":["entry_id","entry_no"]}'),
('journal.reversed','v1','{"type":"object","required":["entry_id","entry_no"]}'),
('order.completed','v1','{"type":"object","required":["order_id","order_no","total","journal_entry_id"]}'),
('order.refunded','v1','{"type":"object","required":["order_id","return_id","refund_amount","journal_entry_id"]}'),
('product.created','v1','{"type":"object","required":["id","sku","name","custom_fields"]}'),
('product.updated','v1','{"type":"object","required":["id","sku","name","custom_fields"]}'),
('product.deactivated','v1','{"type":"object","required":["id","sku","name","custom_fields"]}'),
('stock.count.approved','v1','{"type":"object","required":["stock_take_id","warehouse_id"]}'),
('stock.ledger.created','v1','{"type":"object","required":["id","product_id","warehouse_id","quantity"]}'),
('stock.negative_alert','v1','{"type":"object","required":["product_id","warehouse_id","balance","ledger_id"]}'),
('stock.transfer.completed','v1','{"type":"object","required":["transfer_id","source_warehouse_id","destination_warehouse_id"]}');

create table plugins (
    id uuid primary key,
    organization_id uuid not null references organizations(id) on delete restrict,
    name text not null,
    endpoint_url text not null,
    subscribed_events text[] not null default '{}',
    api_key_hash text not null unique check(api_key_hash ~ '^[0-9a-f]{64}$'),
    is_active boolean not null default true,
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now(),
    unique(organization_id,name)
);
create table plugin_secrets (
    plugin_id uuid primary key references plugins(id) on delete restrict,
    hmac_secret text not null check(hmac_secret ~ '^[0-9a-f]{64}$'),
    created_at timestamptz not null default now()
);
create table plugin_api_tokens (
    id uuid primary key,
    plugin_id uuid not null references plugins(id) on delete restrict,
    token_hash text not null unique check(token_hash ~ '^[0-9a-f]{64}$'),
    scopes text[] not null,
    expires_at timestamptz not null,
    revoked_at timestamptz,
    created_by uuid not null references users(id) on delete restrict,
    created_at timestamptz not null default now()
);
create index plugin_api_tokens_active on plugin_api_tokens(token_hash,plugin_id) where revoked_at is null;

create table webhook_deliveries (
    id uuid primary key,
    plugin_id uuid not null references plugins(id) on delete restrict,
    event_id uuid not null references outbox_events(event_id) on delete restrict,
    event_type text not null,
    payload jsonb not null,
    raw_body text not null check(raw_body::jsonb = payload),
    attempt_count integer not null default 0 check(attempt_count >= 0),
    next_attempt_at timestamptz not null default now(),
    status text not null default 'pending' check(status in('pending','delivered','failed','dead_letter')),
    last_status_code integer,
    last_error text,
    signature text not null check(signature ~ '^sha256=[0-9a-f]{64}$'),
    signed_at timestamptz not null,
    resend_count integer not null default 0 check(resend_count >= 0),
    last_resent_at timestamptz,
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now(),
    unique(plugin_id,event_id)
);
create index webhook_deliveries_due on webhook_deliveries(status,next_attempt_at);
create index webhook_deliveries_dead_letter on webhook_deliveries(created_at,event_type) where status='dead_letter';

create table webhook_delivery_attempts (
    id uuid primary key default gen_random_uuid(),
    delivery_id uuid not null references webhook_deliveries(id) on delete restrict,
    attempt_no integer not null check(attempt_no > 0),
    claim_token uuid not null unique,
    signature text not null check(signature ~ '^sha256=[0-9a-f]{64}$'),
    signed_at timestamptz not null,
    status_code integer,
    error text,
    manual boolean not null default false,
    attempted_at timestamptz not null default now(),
    completed_at timestamptz
);
create index webhook_delivery_attempts_log on webhook_delivery_attempts(delivery_id,attempted_at);
create index webhook_delivery_attempts_open on webhook_delivery_attempts(claim_token) where completed_at is null;

create table webhook_dispatch_skips (
    event_id uuid primary key references outbox_events(event_id) on delete restrict,
    event_type text not null,
    reason text not null check(reason in('unsupported_event_type','organization_unresolved','no_subscribers')),
    created_at timestamptz not null default now()
);

create function plugin_validate_registration() returns trigger language plpgsql as $$
begin
    if new.endpoint_url !~ '^https?://' or length(new.endpoint_url)>2048 or new.name !~ '\S' then
        raise exception 'plugin name or endpoint URL is invalid';
    end if;
    if exists(select 1 from unnest(new.subscribed_events) e
      left join event_schemas s on s.event_type=e and s.version='v1' where s.event_type is null) then
        raise exception 'plugin subscription contains an undefined event type';
    end if;
    new.updated_at=now();
    return new;
end;
$$;
create trigger plugins_registration_guard before insert or update on plugins for each row execute function plugin_validate_registration();

create function plugin_guard_plugin_write() returns trigger language plpgsql as $$
begin
    if current_user<>'lt_plugins_definer' then
        raise exception 'direct plugin writes are forbidden; use SECURITY DEFINER plugin functions';
    end if;
    if tg_op in('DELETE','TRUNCATE') then raise exception 'plugins are deactivate-only'; end if;
    return new;
end;
$$;
create trigger plugins_write_guard before insert or update or delete on plugins for each row execute function plugin_guard_plugin_write();
create trigger plugins_truncate_guard before truncate on plugins for each statement execute function plugin_guard_plugin_write();
create function plugin_guard_secret_write() returns trigger language plpgsql as $$
begin
    raise exception 'direct plugin secret writes are forbidden; secrets are write-once';
end;
$$;
create trigger plugin_secrets_update_guard before update or delete on plugin_secrets for each row execute function plugin_guard_secret_write();
create trigger plugin_secrets_truncate_guard before truncate on plugin_secrets for each statement execute function plugin_guard_secret_write();
create function plugin_guard_secret_insert() returns trigger language plpgsql as $$
begin
    if current_user<>'lt_plugins_definer' then raise exception 'direct plugin secret writes are forbidden'; end if;
    return new;
end;
$$;
create trigger plugin_secrets_insert_guard before insert on plugin_secrets for each row execute function plugin_guard_secret_insert();

create function plugin_guard_token_write() returns trigger language plpgsql as $$
begin
    if current_user<>'lt_plugins_definer' then
        raise exception 'direct plugin token writes are forbidden; use SECURITY DEFINER plugin functions';
    end if;
    if tg_op in('DELETE','TRUNCATE') then
        raise exception 'direct plugin token writes are forbidden; tokens are revoke-only';
    end if;
    if tg_op='UPDATE' then
        if new.plugin_id is distinct from old.plugin_id or new.token_hash is distinct from old.token_hash
           or new.scopes is distinct from old.scopes or new.expires_at is distinct from old.expires_at
           or new.created_by is distinct from old.created_by then
            raise exception 'plugin token identity and scope are immutable';
        end if;
        if old.revoked_at is not null then raise exception 'plugin token revocation is irreversible'; end if;
    end if;
    return new;
end;
$$;
create trigger plugin_api_tokens_write_guard before insert or update on plugin_api_tokens for each row execute function plugin_guard_token_write();
create trigger plugin_api_tokens_delete_guard before delete on plugin_api_tokens for each row execute function plugin_guard_token_write();
create trigger plugin_api_tokens_truncate_guard before truncate on plugin_api_tokens for each statement execute function plugin_guard_token_write();

create function plugin_guard_delivery_write() returns trigger language plpgsql as $$
begin
    if tg_op='UPDATE' then
        if new.plugin_id is distinct from old.plugin_id or new.event_id is distinct from old.event_id
           or new.event_type is distinct from old.event_type or new.payload is distinct from old.payload
           or new.raw_body is distinct from old.raw_body or new.signature is distinct from old.signature
           or new.signed_at is distinct from old.signed_at then
            raise exception 'signed webhook payload is immutable';
        end if;
        if old.status='delivered' then raise exception 'delivered webhook log is immutable'; end if;
    end if;
    if current_user<>'lt_plugins_definer' then
        raise exception 'direct webhook delivery writes are forbidden; use SECURITY DEFINER plugin functions';
    end if;
    if tg_op in('DELETE','TRUNCATE') then
        raise exception 'direct webhook delivery writes are forbidden; delivery logs are append-only';
    end if;
    if tg_op='UPDATE' then new.updated_at=now(); end if;
    return new;
end;
$$;
create trigger webhook_deliveries_write_guard before insert or update on webhook_deliveries for each row execute function plugin_guard_delivery_write();
create trigger webhook_deliveries_delete_guard before delete on webhook_deliveries for each row execute function plugin_guard_delivery_write();
create trigger webhook_deliveries_truncate_guard before truncate on webhook_deliveries for each statement execute function plugin_guard_delivery_write();

create function plugin_guard_attempt_log() returns trigger language plpgsql as $$
begin
    if tg_op in('DELETE','TRUNCATE') then raise exception 'webhook delivery attempt log is immutable'; end if;
    if current_user<>'lt_plugins_definer' then
        raise exception 'direct webhook attempt writes are forbidden; use SECURITY DEFINER plugin functions';
    end if;
    if tg_op='UPDATE' then
        if new.delivery_id is distinct from old.delivery_id or new.attempt_no is distinct from old.attempt_no
           or new.claim_token is distinct from old.claim_token or new.signature is distinct from old.signature
           or new.signed_at is distinct from old.signed_at or new.manual is distinct from old.manual
           or new.attempted_at is distinct from old.attempted_at then
            raise exception 'webhook attempt identity and wire signature are immutable';
        end if;
        if old.completed_at is not null then raise exception 'webhook attempt result is immutable'; end if;
    end if;
    return new;
end;
$$;
create trigger webhook_attempts_insert_guard before insert on webhook_delivery_attempts for each row execute function plugin_guard_attempt_log();
create trigger webhook_attempts_mutation_guard before update or delete on webhook_delivery_attempts for each row execute function plugin_guard_attempt_log();
create trigger webhook_attempts_truncate_guard before truncate on webhook_delivery_attempts for each statement execute function plugin_guard_attempt_log();

create function plugin_assert_manager(p_actor_id uuid,p_organization_id uuid) returns void language plpgsql as $$
begin
    if not exists(
        select 1 from users u where u.id=p_actor_id and u.organization_id=p_organization_id and u.is_active
          and (u.is_super_admin or exists(
            select 1 from employee_roles er join roles r on r.id=er.role_id and r.is_active
            join role_permissions rp on rp.role_id=r.id and rp.permission_code='plugin:manage'
            where er.user_id=u.id))) then
        raise exception 'plugin:manage actor is required in the same organization';
    end if;
end;
$$;

create function plugin_create(
    p_id uuid,p_organization_id uuid,p_name text,p_endpoint_url text,p_subscribed_events text[],
    p_api_key_hash text,p_hmac_secret text,p_actor_id uuid
) returns void language plpgsql security definer as $$
begin
    perform plugin_assert_manager(p_actor_id,p_organization_id);
    if p_api_key_hash !~ '^[0-9a-f]{64}$' or p_hmac_secret !~ '^[0-9a-f]{64}$' then
        raise exception 'plugin credential hashes and secret must be 64 lowercase hex characters';
    end if;
    insert into plugins(id,organization_id,name,endpoint_url,subscribed_events,api_key_hash)
    values(p_id,p_organization_id,p_name,p_endpoint_url,p_subscribed_events,p_api_key_hash);
    insert into plugin_secrets(plugin_id,hmac_secret) values(p_id,p_hmac_secret);
end;
$$;

create function plugin_update(
    p_id uuid,p_name text,p_endpoint_url text,p_subscribed_events text[],p_is_active boolean,p_actor_id uuid
) returns void language plpgsql security definer as $$
declare v_org uuid;
begin
    select organization_id into v_org from plugins where id=p_id for update;
    if not found then raise exception 'plugin not found'; end if;
    perform plugin_assert_manager(p_actor_id,v_org);
    update plugins set name=p_name,endpoint_url=p_endpoint_url,subscribed_events=p_subscribed_events,is_active=p_is_active where id=p_id;
end;
$$;

create function plugin_deactivate(p_id uuid,p_actor_id uuid) returns void language plpgsql security definer as $$
declare v_org uuid;
begin
    select organization_id into v_org from plugins where id=p_id for update;
    if not found then raise exception 'plugin not found'; end if;
    perform plugin_assert_manager(p_actor_id,v_org);
    update plugins set is_active=false where id=p_id;
end;
$$;

create function plugin_create_token(
    p_plugin_id uuid,p_token_hash text,p_scopes text[],p_expires_at timestamptz,p_created_by uuid
) returns uuid language plpgsql security definer as $$
declare v_id uuid:=gen_random_uuid(); v_org uuid;
begin
    if p_token_hash !~ '^[0-9a-f]{64}$' then raise exception 'plugin token must be a SHA-256 hash'; end if;
    if p_expires_at is null or p_expires_at<=now() then raise exception 'plugin token expiry must be in the future'; end if;
    if cardinality(p_scopes)=0 or not(p_scopes <@ array['catalog:read','catalog:custom_fields:write','orders:read','accounting:post']::text[])
       or cardinality(p_scopes)<>(select count(distinct s) from unnest(p_scopes) s) then
        raise exception 'plugin token scopes are empty, duplicated or undefined';
    end if;
    select p.organization_id into v_org from plugins p where p.id=p_plugin_id and p.is_active;
    if not found then raise exception 'plugin is missing or inactive'; end if;
    perform plugin_assert_manager(p_created_by,v_org);
    insert into plugin_api_tokens(id,plugin_id,token_hash,scopes,expires_at,created_by)
    values(v_id,p_plugin_id,p_token_hash,p_scopes,p_expires_at,p_created_by);
    return v_id;
end;
$$;

create function plugin_revoke_token(p_id uuid,p_actor_id uuid) returns void language plpgsql security definer as $$
declare v_org uuid;
begin
    select p.organization_id into v_org from plugin_api_tokens t join plugins p on p.id=t.plugin_id where t.id=p_id and t.revoked_at is null;
    if not found then raise exception 'plugin token is missing or already revoked'; end if;
    perform plugin_assert_manager(p_actor_id,v_org);
    update plugin_api_tokens set revoked_at=now() where id=p_id;
end;
$$;

create function plugin_validate_token(p_token_hash text)
returns table(plugin_id uuid,organization_id uuid,scopes text[],created_by uuid)
language sql security definer stable as $$
    select t.plugin_id,p.organization_id,t.scopes,t.created_by
    from plugin_api_tokens t join plugins p on p.id=t.plugin_id
    where t.token_hash=p_token_hash and t.revoked_at is null and t.expires_at>now() and p.is_active
      and p.organization_id=(select id from organizations order by created_at limit 1);
$$;

create function plugin_event_organization(p_outbox_id uuid) returns uuid language plpgsql security definer stable as $$
declare v_store_org uuid; v_actor_org uuid; v_payload_org uuid;
begin
    select s.organization_id,u.organization_id,
      case when o.payload->>'organization_id' ~ '^[0-9a-fA-F-]{36}$' then (o.payload->>'organization_id')::uuid end
      into v_store_org,v_actor_org,v_payload_org
      from outbox_events o left join stores s on s.id=o.store_id left join users u on u.id=o.actor_id
      where o.event_id=p_outbox_id;
    if not found then raise exception 'outbox event not found'; end if;
    if (v_store_org is not null and v_actor_org is not null and v_store_org<>v_actor_org)
       or (v_store_org is not null and v_payload_org is not null and v_store_org<>v_payload_org)
       or (v_actor_org is not null and v_payload_org is not null and v_actor_org<>v_payload_org) then
        raise exception 'outbox event organization sources conflict';
    end if;
    return coalesce(v_store_org,v_actor_org,v_payload_org);
end;
$$;

create function plugin_insert_delivery(
    p_outbox_id uuid,p_plugin_id uuid,p_raw_body text,p_signature text,p_signed_at timestamptz
) returns uuid language plpgsql security definer as $$
declare
    v_outbox outbox_events%rowtype;
    v_org uuid;
    v_expected jsonb;
    v_id uuid;
    v_secret text;
    v_computed text;
begin
    select * into v_outbox from outbox_events where event_id=p_outbox_id;
    if not found then raise exception 'outbox event not found'; end if;
    v_org=plugin_event_organization(p_outbox_id);
    if v_org is null then raise exception 'outbox event organization is unresolved'; end if;
    if not exists(select 1 from plugins where id=p_plugin_id and is_active and organization_id=v_org
      and v_outbox.event_type=any(subscribed_events)) then
        raise exception 'plugin is inactive, cross-organization or not subscribed';
    end if;
    select hmac_secret into v_secret from plugin_secrets where plugin_id=p_plugin_id;
    if not found then raise exception 'plugin signing secret is missing'; end if;
    if not exists(select 1 from event_schemas where event_type=v_outbox.event_type and version='v1') then
        raise exception 'outbox event has no registered v1 schema';
    end if;
    v_expected=jsonb_build_object(
        'id',v_outbox.event_id,'type',v_outbox.event_type,'version','v1',
        'occurred_at',to_char(v_outbox.occurred_at at time zone 'UTC','YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
        'organization_id',v_org,'store_id',v_outbox.store_id,'actor_id',v_outbox.actor_id,'payload',v_outbox.payload);
    if p_raw_body is null or p_raw_body::jsonb is distinct from v_expected then
        raise exception 'webhook raw body does not match outbox and v1 envelope';
    end if;
    if p_signed_at is null or abs(extract(epoch from(now()-p_signed_at)))>300 then
        raise exception 'webhook signing timestamp is outside replay window';
    end if;
    v_computed='sha256='||encode(hmac((floor(extract(epoch from p_signed_at))::bigint::text||'.'||p_raw_body)::bytea,v_secret::bytea,'sha256'),'hex');
    if p_signature is not null and p_signature<>'' and p_signature is distinct from v_computed then
        raise exception 'invalid webhook HMAC signature';
    end if;
    select id into v_id from webhook_deliveries where plugin_id=p_plugin_id and event_id=p_outbox_id;
    if found then return v_id; end if;
    v_id=gen_random_uuid();
    insert into webhook_deliveries(id,plugin_id,event_id,event_type,payload,raw_body,signature,signed_at)
    values(v_id,p_plugin_id,p_outbox_id,v_outbox.event_type,p_raw_body::jsonb,p_raw_body,v_computed,p_signed_at)
    on conflict(plugin_id,event_id) do nothing returning id into v_id;
    if v_id is null then
        select id into v_id from webhook_deliveries where plugin_id=p_plugin_id and event_id=p_outbox_id;
    end if;
    return v_id;
end;
$$;

create function plugin_mark_event_skipped(p_event_id uuid,p_reason text) returns void language plpgsql security definer as $$
declare v_type text;
begin
    if p_reason not in('unsupported_event_type','organization_unresolved','no_subscribers') then
        raise exception 'invalid webhook skip reason';
    end if;
    select event_type into v_type from outbox_events where event_id=p_event_id;
    if not found then raise exception 'outbox event not found'; end if;
    insert into webhook_dispatch_skips(event_id,event_type,reason) values(p_event_id,v_type,p_reason)
      on conflict(event_id) do nothing;
    update outbox_events set published_at=now() where event_id=p_event_id and published_at is null;
end;
$$;

create type plugin_delivery_claim as (
    id uuid,plugin_id uuid,event_type text,raw_body text,attempt_count integer,
    endpoint_url text,signed_at timestamptz,signature text,claim_token uuid
);
create function plugin_claim_deliveries(p_limit integer)
returns setof plugin_delivery_claim language plpgsql security definer as $$
declare
    v_delivery webhook_deliveries%rowtype;
    v_claim plugin_delivery_claim%rowtype;
    v_target record;
begin
    if p_limit<1 or p_limit>100 then raise exception 'delivery claim limit must be 1..100'; end if;
    for v_delivery in
        select * from webhook_deliveries
        where status in('pending','failed') and next_attempt_at<=now()
        order by next_attempt_at,id for update skip locked limit p_limit
    loop
        select p.endpoint_url,s.hmac_secret into v_target from plugins p
          join plugin_secrets s on s.plugin_id=p.id where p.id=v_delivery.plugin_id and p.is_active;
        if not found then
            -- 單筆停用／缺 secret 唔可以 raise 作廢成個 claim batch；唔發 HTTP，直接結算該筆。
            update webhook_deliveries set status='dead_letter',
                last_status_code=null,last_error='plugin is inactive or signing secret is missing',
                next_attempt_at=now(),updated_at=now()
            where id=v_delivery.id;
            continue;
        end if;
        v_claim.id=v_delivery.id;
        v_claim.plugin_id=v_delivery.plugin_id;
        v_claim.event_type=v_delivery.event_type;
        v_claim.raw_body=v_delivery.raw_body;
        v_claim.attempt_count=v_delivery.attempt_count;
        v_claim.endpoint_url=v_target.endpoint_url;
        v_claim.signed_at=now();
        v_claim.signature='sha256='||encode(hmac((floor(extract(epoch from v_claim.signed_at))::bigint::text||'.'||v_delivery.raw_body)::bytea,v_target.hmac_secret::bytea,'sha256'),'hex');
        v_claim.claim_token=gen_random_uuid();
        insert into webhook_delivery_attempts(delivery_id,attempt_no,claim_token,signature,signed_at,manual)
        values(v_delivery.id,v_delivery.attempt_count+1,v_claim.claim_token,v_claim.signature,v_claim.signed_at,v_delivery.resend_count>0);
        update webhook_deliveries set next_attempt_at=now()+interval '5 minutes' where id=v_delivery.id;
        return next v_claim;
    end loop;
end;
$$;

create function plugin_complete_attempt(
    p_claim_token uuid,p_status_code integer,p_error text,
    p_base_delay_seconds integer,p_max_delay_seconds integer,p_max_attempts integer
) returns void language plpgsql security definer as $$
declare
    v_attempt webhook_delivery_attempts%rowtype;
    v_delay integer;
    v_status text;
begin
    if p_max_attempts<3 or p_max_attempts>20 or p_base_delay_seconds<1 or p_max_delay_seconds<p_base_delay_seconds then
        raise exception 'invalid bounded retry policy';
    end if;
    if p_status_code is not null and (p_status_code<100 or p_status_code>599) then
        raise exception 'invalid HTTP status code';
    end if;
    select a.* into v_attempt from webhook_delivery_attempts a
      join webhook_deliveries d on d.id=a.delivery_id
      where a.claim_token=p_claim_token and a.completed_at is null and d.status in('pending','failed')
      for update of a;
    if not found then raise exception 'claimed webhook attempt is missing, complete or not pending'; end if;
    v_status=case when p_status_code between 200 and 299 then 'delivered'
      when v_attempt.attempt_no>=p_max_attempts then 'dead_letter' else 'pending' end;
    if v_status='delivered' and p_error is not null then raise exception 'successful attempt cannot carry an error'; end if;
    update webhook_delivery_attempts set status_code=p_status_code,
      error=case when v_status='delivered' then null else left(coalesce(p_error,'unknown delivery error'),4000) end,
      completed_at=now() where id=v_attempt.id;
    v_delay=least(p_max_delay_seconds,(p_base_delay_seconds::numeric*power(2,greatest(v_attempt.attempt_no-1,0)))::integer);
    update webhook_deliveries set status=v_status,attempt_count=v_attempt.attempt_no,
      last_status_code=p_status_code,
      last_error=case when v_status='delivered' then null else left(coalesce(p_error,'unknown delivery error'),4000) end,
      next_attempt_at=case when v_status='pending' then now()+make_interval(secs=>v_delay) else next_attempt_at end
    where id=v_attempt.delivery_id;
end;
$$;

-- 舊「caller 自報結果」原語明確停用，且永不 grant 俾 lt_app。
create function plugin_mark_delivered(p_id uuid,p_status_code integer) returns void language plpgsql security definer as $$
begin raise exception 'plugin_mark_delivered is disabled; use claimed plugin_complete_attempt'; end;
$$;
create function plugin_record_failure(p_id uuid,p_status_code integer,p_error text,p_base_delay_seconds integer,p_max_delay_seconds integer,p_max_attempts integer)
returns void language plpgsql security definer as $$
begin raise exception 'plugin_record_failure is disabled; use claimed plugin_complete_attempt'; end;
$$;

create function plugin_schedule_retry(p_id uuid,p_next_attempt_at timestamptz) returns void language plpgsql security definer as $$
begin
    if p_next_attempt_at is null or p_next_attempt_at<now()-interval '1 day' or p_next_attempt_at>now()+interval '1 day' then
        raise exception 'retry schedule must be within one day of now';
    end if;
    update webhook_deliveries set next_attempt_at=p_next_attempt_at where id=p_id and status in('pending','failed');
    if not found then raise exception 'pending webhook delivery not found'; end if;
end;
$$;

create function plugin_resend_delivery(p_id uuid,p_actor_id uuid) returns void language plpgsql security definer as $$
declare v_org uuid;
begin
    select p.organization_id into v_org from webhook_deliveries d join plugins p on p.id=d.plugin_id
      where d.id=p_id and d.status in('dead_letter','failed');
    if not found then raise exception 'only failed or dead-letter deliveries can be resent'; end if;
    perform plugin_assert_manager(p_actor_id,v_org);
    update webhook_deliveries set status='pending',attempt_count=0,next_attempt_at=now(),last_status_code=null,
        last_error=null,resend_count=resend_count+1,last_resent_at=now() where id=p_id;
end;
$$;

grant select on event_schemas,plugins,plugin_secrets,plugin_api_tokens,webhook_deliveries,webhook_delivery_attempts,webhook_dispatch_skips to lt_plugins_definer;
grant insert,update,delete on plugins to lt_plugins_definer;
grant insert on plugin_secrets to lt_plugins_definer;
grant select,insert,update,delete on plugin_api_tokens,webhook_deliveries to lt_plugins_definer;
grant insert,update on webhook_delivery_attempts to lt_plugins_definer;
grant insert on webhook_dispatch_skips to lt_plugins_definer;
grant select on outbox_events,organizations,users,stores,roles,role_permissions,employee_roles to lt_plugins_definer;
grant update(published_at) on outbox_events to lt_plugins_definer;

grant select on event_schemas,plugins,plugin_api_tokens,webhook_deliveries,webhook_delivery_attempts,webhook_dispatch_skips to lt_app;
grant insert,update,delete on plugin_api_tokens,webhook_deliveries to lt_app;
grant insert,update,delete on webhook_delivery_attempts to lt_app;

-- Pin schema + pg_catalog；runtime grant 只限 API 必要函式，claim/complete 與舊自報原語不授予 lt_app。
do $$
declare f record; v_name text;
begin
    for f in select p.oid,p.proname from pg_proc p join pg_namespace n on n.oid=p.pronamespace
      where n.nspname=current_schema() and p.proname like 'plugin\_%' escape '\' loop
        execute format('alter function %s owner to lt_plugins_definer',f.oid::regprocedure);
        execute format('alter function %s set search_path = %I,public,pg_catalog',f.oid::regprocedure,current_schema());
        execute format('revoke all on function %s from public',f.oid::regprocedure);
        execute format('grant execute on function %s to lt_plugins_definer',f.oid::regprocedure);
        if f.proname in('plugin_create','plugin_update','plugin_deactivate','plugin_create_token',
                        'plugin_revoke_token','plugin_validate_token','plugin_insert_delivery',
                        'plugin_resend_delivery') then
            execute format('grant execute on function %s to lt_app',f.oid::regprocedure);
        end if;
    end loop;
end;
$$;
