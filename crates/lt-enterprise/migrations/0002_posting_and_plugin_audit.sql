-- M08 第三輪：會計過帳與 M07 插件生命週期 Audit；舊 migration 保持不變。

grant select on journal_entries,journal_lines,accounts,plugins,plugin_api_tokens to lt_enterprise_definer;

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
        'auth.login','identity.role.updated','catalog.product.price_changed',
        'inventory.stock_take.approved','pos.return.completed','accounting.journal.posted',
        'plugins.plugin.registered','plugins.token.created','plugins.token.revoked'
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
        or (v_action='identity.role.updated' and (v_entity_type<>'role' or not exists(select 1 from roles where id=v_entity and organization_id=(p_event->>'organization_id')::uuid)))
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

-- Internal DB-to-DB channel: no runtime EXECUTE and no caller-supplied IP/attestation.
create function append_journal_post_audit(p_entry_id uuid) returns uuid
language plpgsql security definer as $$
declare
    v_entry journal_entries%rowtype;
    v_email text;
    v_lines jsonb;
    v_id uuid := gen_random_uuid();
begin
    select * into v_entry from journal_entries where id=p_entry_id;
    if not found then raise exception 'journal audit entry not found'; end if;
    select email into v_email from users where id=v_entry.actor_id and organization_id=v_entry.organization_id and is_active;
    if not found then raise exception 'journal audit actor must be active'; end if;
    select coalesce(jsonb_agg(jsonb_build_object(
        'line_no',l.line_no,'account_code',a.code,'side',l.side,'amount',l.amount,
        'party_type',l.party_type,'party_id',l.party_id,'party_name',l.party_name
    ) order by l.line_no),'[]'::jsonb) into v_lines
    from journal_lines l join accounts a on a.id=l.account_id where l.entry_id=p_entry_id;
    insert into audit_logs(
        id,organization_id,actor_id,actor_email,source_ip,action,entity_type,entity_id,
        before_snapshot,after_snapshot,request_id,occurred_at)
    values(
        v_id,v_entry.organization_id,v_entry.actor_id,v_email,'database:journal',
        'accounting.journal.posted','journal_entry',v_entry.id::text,'{}'::jsonb,
        jsonb_build_object(
            'id',v_entry.id,'entry_no',v_entry.entry_no,'entry_date',v_entry.entry_date,
            'memo',v_entry.memo,'source_type',v_entry.source_type,'source_id',v_entry.source_id,
            'idempotency_key',v_entry.idempotency_key,'reversal_of_entry_id',v_entry.reversal_of_entry_id,
            'lines',v_lines
        ),v_entry.entry_no,v_entry.posted_at);
    return v_id;
end;
$$;
alter function append_journal_post_audit(uuid) owner to lt_enterprise_definer;
do $$ begin
    execute format('alter function append_journal_post_audit(uuid) set search_path = %I, pg_temp',current_schema());
end $$;
revoke all on function append_journal_post_audit(uuid) from public;
grant execute on function append_journal_post_audit(uuid) to lt_enterprise_definer;
grant execute on function append_journal_post_audit(uuid) to lt_accounting_definer;
