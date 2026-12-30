-- M08 第三輪：手動／期初／插件分錄治理；每次新增分錄在 commit 前寫 Audit。

create or replace function append_journal(
    p_organization_id uuid,
    p_actor_id uuid,
    p_entry_date date,
    p_memo text,
    p_source_type text,
    p_source_id text,
    p_base_currency text,
    p_orig_currency text,
    p_exchange_rate numeric,
    p_idempotency_key text,
    p_request_hash text,
    p_lines jsonb,
    p_reversal_of_entry_id uuid default null
) returns uuid language plpgsql security definer as $$
begin
    if not exists(select 1 from users where id=p_actor_id and organization_id=p_organization_id and is_active) then
        raise exception 'journal actor must be an active user in the organization';
    end if;
    if p_source_type='pos_sale' then
        return post_pos_sale_journal(p_organization_id,p_actor_id,p_entry_date,p_memo,p_source_type,p_source_id,
            p_base_currency,p_orig_currency,p_exchange_rate,p_idempotency_key,p_request_hash,p_lines,p_reversal_of_entry_id);
    end if;
    if p_source_type='pos_return' then
        return post_pos_return_journal(p_organization_id,p_actor_id,p_entry_date,p_memo,p_source_type,p_source_id,
            p_base_currency,p_orig_currency,p_exchange_rate,p_idempotency_key,p_request_hash,p_lines,p_reversal_of_entry_id);
    end if;
    if p_source_type in('manual','opening','plugin') and nullif(btrim(p_memo),'') is null then
        raise exception 'manual/opening/plugin journal requires an operator reason in memo';
    end if;
    if p_source_type='plugin' and nullif(btrim(p_source_id),'') is null then
        raise exception 'plugin journal requires a source document id';
    end if;
    if p_source_type not in('opening','purchase_receipt','purchase_return','manual','plugin','reversal') then
        raise exception 'journal source type requires a document-controlled posting function';
    end if;
    return append_journal_low_level(p_organization_id,p_actor_id,p_entry_date,p_memo,p_source_type,p_source_id,
        p_base_currency,p_orig_currency,p_exchange_rate,p_idempotency_key,p_request_hash,p_lines,p_reversal_of_entry_id);
end;
$$;
alter function append_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid) owner to lt_accounting_definer;

-- Deferred trigger sees the complete entry and lines, and rolls back with the outer M06/M09 transaction.
create function journal_posting_audit_trigger() returns trigger
language plpgsql security definer set search_path = public, pg_temp as $$
begin
    perform append_journal_post_audit(new.id);
    return null;
end;
$$;
alter function journal_posting_audit_trigger() owner to lt_accounting_definer;
do $$ begin
    execute format('alter function journal_posting_audit_trigger() set search_path = %I, pg_temp',current_schema());
end $$;
create constraint trigger journal_entries_posting_audit
after insert on journal_entries deferrable initially deferred
for each row execute function journal_posting_audit_trigger();
