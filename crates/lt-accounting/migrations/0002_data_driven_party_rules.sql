-- M05 round-2：AR／AP party 要求由科目資料驅動，支援自訂 AR／AP 科目。

alter table accounts add column if not exists requires_party_type text;
alter table accounts drop constraint if exists accounts_requires_party_type_check;
alter table accounts add constraint accounts_requires_party_type_check
    check (requires_party_type is null or requires_party_type in ('client','supplier'));
update accounts set requires_party_type = 'client' where code = '1101' and is_system;
update accounts set requires_party_type = 'supplier' where code = '2001' and is_system;

create or replace function guard_account_update() returns trigger language plpgsql as $$
begin
    if (old.is_system or exists (select 1 from journal_lines where account_id = old.id)) and (
        new.code is distinct from old.code or new.name is distinct from old.name or
        new.account_type is distinct from old.account_type or new.parent_id is distinct from old.parent_id or
        new.requires_party_type is distinct from old.requires_party_type
    ) then
        raise exception 'system or posted account only allows activation state changes';
    end if;
    return new;
end;
$$;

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
declare
    v_existing_id uuid;
    v_existing_hash text;
    v_entry_id uuid;
    v_entry_number bigint;
    v_line jsonb;
    v_line_no integer := 0;
    v_account accounts%rowtype;
    v_debit numeric(30,4) := 0;
    v_credit numeric(30,4) := 0;
    v_amount numeric(19,4);
    v_side text;
    v_party_type text;
    v_party_id uuid;
    v_party_name text;
    v_org_currency text;
    v_balance record;
begin
    if p_idempotency_key is null or btrim(p_idempotency_key) = '' then
        raise exception 'Idempotency-Key is required';
    end if;
    perform pg_advisory_xact_lock(hashtext(p_organization_id::text || ':journal:' || p_idempotency_key));
    select id, request_hash into v_existing_id, v_existing_hash from journal_entries
        where organization_id = p_organization_id and idempotency_key = p_idempotency_key;
    if found then
        if v_existing_hash <> p_request_hash then
            raise exception 'same idempotency key used for different journal payload';
        end if;
        return v_existing_id;
    end if;

    select base_currency into v_org_currency from organizations where id = p_organization_id;
    if not found then raise exception 'organization not found'; end if;
    if v_org_currency <> p_base_currency then
        raise exception 'journal base currency must equal the organization base currency';
    end if;
    if p_source_type not in ('opening','purchase_receipt','purchase_return','pos_sale','pos_return','manual','reversal','plugin') then
        raise exception 'invalid journal source type';
    end if;
    if (p_source_type = 'reversal') <> (p_reversal_of_entry_id is not null) then
        raise exception 'reversal source and reversal_of_entry_id must be provided together';
    end if;
    if p_reversal_of_entry_id is not null then
        if not exists (select 1 from journal_entries where id = p_reversal_of_entry_id and organization_id = p_organization_id) then
            raise exception 'original journal not found';
        end if;
        if exists (select 1 from journal_entries where reversal_of_entry_id = p_reversal_of_entry_id) then
            raise exception 'journal has already been reversed';
        end if;
    end if;
    if p_exchange_rate is not null and p_exchange_rate <= 0 then
        raise exception 'exchange rate must be positive';
    end if;
    if jsonb_typeof(p_lines) <> 'array' or jsonb_array_length(p_lines) < 2 or jsonb_array_length(p_lines) > 1000 then
        raise exception 'journal requires between 2 and 1000 lines';
    end if;

    for v_line in select value from jsonb_array_elements(p_lines) loop
        v_line_no := v_line_no + 1;
        v_side := v_line->>'side';
        v_amount := (v_line->>'amount')::numeric;
        if v_side not in ('debit','credit') then raise exception 'invalid journal line side'; end if;
        if v_amount <= 0 then raise exception 'journal line amounts must be positive'; end if;
        if v_amount <> round(v_amount, 4) then raise exception 'journal line amounts support at most 4 decimal places'; end if;
        if v_amount > 999999999999999.9999 then raise exception 'journal line amount exceeds NUMERIC(19,4)'; end if;
        select * into v_account from accounts where organization_id = p_organization_id and code = v_line->>'account_code'
          and (p_reversal_of_entry_id is not null or is_active);
        if not found then raise exception 'account % not found or inactive', v_line->>'account_code'; end if;
        v_party_type := nullif(v_line->>'party_type', '');
        v_party_id := nullif(v_line->>'party_id', '')::uuid;
        v_party_name := nullif(v_line->>'party_name', '');
        if (v_party_type is null) <> (v_party_id is null) or (v_party_type is null) <> (v_party_name is null) then
            raise exception 'party type, id and name must be supplied together';
        end if;
        if v_party_type is not null and v_party_type not in ('client','supplier') then
            raise exception 'invalid party type';
        end if;
        if v_account.requires_party_type is not null and v_party_type is distinct from v_account.requires_party_type then
            raise exception 'account % requires a % party', v_account.code, v_account.requires_party_type;
        end if;
        if v_side = 'debit' then v_debit := v_debit + v_amount; else v_credit := v_credit + v_amount; end if;
    end loop;
    if v_debit <> v_credit then
        raise exception 'unbalanced journal: debit % credit %', v_debit, v_credit;
    end if;

    insert into accounting_entry_counters (organization_id, next_number) values (p_organization_id, 1002)
        on conflict (organization_id) do update set next_number = accounting_entry_counters.next_number + 1
        returning next_number - 1 into v_entry_number;
    v_entry_id := gen_random_uuid();
    insert into journal_entries (
        id, organization_id, entry_no, entry_date, memo, source_type, source_id,
        base_currency, orig_currency, exchange_rate, idempotency_key, request_hash,
        status, reversal_of_entry_id, actor_id
    ) values (
        v_entry_id, p_organization_id, 'JE-' || v_entry_number, p_entry_date, coalesce(p_memo, ''), p_source_type, p_source_id,
        p_base_currency, p_orig_currency, p_exchange_rate, p_idempotency_key, p_request_hash,
        'posted', p_reversal_of_entry_id, p_actor_id
    );

    v_line_no := 0;
    for v_line in select value from jsonb_array_elements(p_lines) loop
        v_line_no := v_line_no + 1;
        select * into v_account from accounts where organization_id = p_organization_id and code = v_line->>'account_code';
        insert into journal_lines (id, entry_id, line_no, account_id, side, amount, party_type, party_id, party_name)
        values (
            gen_random_uuid(), v_entry_id, v_line_no, v_account.id, v_line->>'side', (v_line->>'amount')::numeric,
            nullif(v_line->>'party_type', ''), nullif(v_line->>'party_id', '')::uuid, nullif(v_line->>'party_name', '')
        );
    end loop;

    for v_balance in select distinct account_id from journal_lines where entry_id = v_entry_id order by account_id loop
        insert into account_balances (organization_id, account_id) values (p_organization_id, v_balance.account_id) on conflict (account_id) do nothing;
    end loop;
    for v_balance in select b.account_id from account_balances b
        where b.account_id in (select account_id from journal_lines where entry_id = v_entry_id)
        order by b.account_id for update loop
        perform 1;
    end loop;
    update account_balances b set debit_total = b.debit_total + x.debit,
        credit_total = b.credit_total + x.credit, balance = b.balance + x.debit - x.credit, updated_at = now()
    from (select account_id, sum(case when side = 'debit' then amount else 0 end) debit,
        sum(case when side = 'credit' then amount else 0 end) credit
        from journal_lines where entry_id = v_entry_id group by account_id) x
    where b.account_id = x.account_id;

    for v_balance in select distinct account_id, party_type, party_id, party_name from journal_lines
        where entry_id = v_entry_id and party_id is not null order by account_id, party_type, party_id loop
        insert into party_balances (organization_id, account_id, party_type, party_id, party_name)
        values (p_organization_id, v_balance.account_id, v_balance.party_type, v_balance.party_id, v_balance.party_name)
        on conflict (account_id, party_type, party_id) do nothing;
    end loop;
    for v_balance in select b.account_id, b.party_type, b.party_id from party_balances b
        where (b.account_id, b.party_type, b.party_id) in (select account_id, party_type, party_id from journal_lines where entry_id = v_entry_id and party_id is not null)
        order by b.account_id, b.party_type, b.party_id for update loop
        perform 1;
    end loop;
    update party_balances b set debit_total = b.debit_total + x.debit,
        credit_total = b.credit_total + x.credit, balance = b.balance + x.debit - x.credit, updated_at = now()
    from (select account_id, party_type, party_id, sum(case when side = 'debit' then amount else 0 end) debit,
        sum(case when side = 'credit' then amount else 0 end) credit
        from journal_lines where entry_id = v_entry_id and party_id is not null group by account_id, party_type, party_id) x
    where b.account_id = x.account_id and b.party_type = x.party_type and b.party_id = x.party_id;

    insert into outbox_events (event_id, event_type, schema_version, occurred_at, store_id, actor_id, payload)
    values (gen_random_uuid(), case when p_reversal_of_entry_id is null then 'journal.posted' else 'journal.reversed' end,
        '1.0', now(), null, p_actor_id,
        jsonb_build_object('entry_id', v_entry_id, 'entry_no', 'JE-' || v_entry_number,
            'reversal_of_entry_id', p_reversal_of_entry_id, 'organization_id', p_organization_id));
    return v_entry_id;
end;
$$;

alter function append_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid) owner to lt_accounting_definer;
revoke all on function append_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid) from public;
