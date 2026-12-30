-- M08 review HIGH-2／MEDIUM-3：文件型 POS 過帳與 FIFO allocation 形狀不變式。

grant select on users,fifo_cost_layers to lt_pos_definer;

create function post_pos_sale_journal(
    p_organization_id uuid,p_actor_id uuid,p_entry_date date,p_memo text,p_source_type text,p_source_id text,
    p_base_currency text,p_orig_currency text,p_exchange_rate numeric,p_idempotency_key text,p_request_hash text,
    p_lines jsonb,p_reversal_of_entry_id uuid default null
) returns uuid language plpgsql security definer as $$
declare
    v_order_id uuid;
    v_method text;
    v_payment_account uuid;
    v_payment_client uuid;
    v_order_client uuid;
    v_expected_code text;
    v_actual_code text;
    v_expected_client uuid;
    v_total numeric;
    v_expected_amount numeric;
    v_other_amount numeric;
    v_party_ok boolean;
begin
    if not exists(select 1 from users where id=p_actor_id and organization_id=p_organization_id and is_active) then
        raise exception 'journal actor must be an active user in the organization';
    end if;
    if session_user='lt_app' then
        v_order_id:=p_source_id::uuid;
        if not exists(select 1 from sales_orders where id=v_order_id and organization_id=p_organization_id and status='pending') then
            raise exception 'POS sale journal requires a pending sales order in the organization';
        end if;
        select p.method,p.account_id,p.client_id,o.client_id,o.total
          into v_method,v_payment_account,v_payment_client,v_order_client,v_total
          from sales_payments p join sales_orders o on o.id=p.order_id where p.order_id=v_order_id;
        if not found then raise exception 'POS sale journal requires a payment binding'; end if;
        v_expected_code:=case v_method when 'cash' then '1001' when 'bank' then '1002' when 'credit' then '1101' end;
        select code into v_actual_code from accounts where id=v_payment_account;
        if v_actual_code is distinct from v_expected_code then
            raise exception 'POS payment account must match method %',v_method;
        end if;
        select
            coalesce(sum((l.value->>'amount')::numeric) filter(where l.value->>'account_code'=v_expected_code and l.value->>'side'='debit'),0),
            coalesce(sum((l.value->>'amount')::numeric) filter(where l.value->>'account_code' in('1001','1002','1101') and l.value->>'account_code'<>v_expected_code and l.value->>'side'='debit'),0),
            coalesce(bool_and(nullif(l.value->>'party_id','')::uuid=coalesce(v_payment_client,v_order_client)) filter(where l.value->>'account_code'='1101' and l.value->>'side'='debit'),true)
          into v_expected_amount,v_other_amount,v_party_ok from jsonb_array_elements(p_lines) l;
        if v_expected_amount<>v_total or v_other_amount<>0 then
            raise exception 'POS funding debit must use only payment account % for total %',v_expected_code,v_total;
        end if;
        if v_method='credit' and (coalesce(v_payment_client,v_order_client) is null or not v_party_ok) then
            raise exception 'POS credit funding party must equal payment client';
        end if;
    end if;
    return append_journal_low_level(p_organization_id,p_actor_id,p_entry_date,p_memo,p_source_type,p_source_id,
        p_base_currency,p_orig_currency,p_exchange_rate,p_idempotency_key,p_request_hash,p_lines,p_reversal_of_entry_id);
end;
$$;

create function post_pos_return_journal(
    p_organization_id uuid,p_actor_id uuid,p_entry_date date,p_memo text,p_source_type text,p_source_id text,
    p_base_currency text,p_orig_currency text,p_exchange_rate numeric,p_idempotency_key text,p_request_hash text,
    p_lines jsonb,p_reversal_of_entry_id uuid default null
) returns uuid language plpgsql security definer as $$
declare
    v_return_id uuid;
    v_method text;
    v_payment_account uuid;
    v_payment_client uuid;
    v_order_client uuid;
    v_expected_code text;
    v_actual_code text;
    v_expected_client uuid;
    v_total numeric;
    v_expected_amount numeric;
    v_other_amount numeric;
    v_party_ok boolean;
begin
    if not exists(select 1 from users where id=p_actor_id and organization_id=p_organization_id and is_active) then
        raise exception 'journal actor must be an active user in the organization';
    end if;
    if session_user='lt_app' then
        v_return_id:=p_source_id::uuid;
        if not exists(select 1 from sales_returns where id=v_return_id and organization_id=p_organization_id) then
            raise exception 'POS return journal requires a sales return in the organization';
        end if;
        select p.method,p.account_id,p.client_id,o.client_id,r.refund_amount
          into v_method,v_payment_account,v_payment_client,v_order_client,v_total
          from sales_returns r join sales_orders o on o.id=r.original_order_id join sales_payments p on p.order_id=o.id
          where r.id=v_return_id;
        if not found then raise exception 'POS return journal requires original payment binding'; end if;
        v_expected_code:=case v_method when 'cash' then '1001' when 'bank' then '1002' when 'credit' then '1101' end;
        select code into v_actual_code from accounts where id=v_payment_account;
        if v_actual_code is distinct from v_expected_code then
            raise exception 'POS payment account must match method %',v_method;
        end if;
        select
            coalesce(sum((l.value->>'amount')::numeric) filter(where l.value->>'account_code'=v_expected_code and l.value->>'side'='credit'),0),
            coalesce(sum((l.value->>'amount')::numeric) filter(where l.value->>'account_code' in('1001','1002','1101') and l.value->>'account_code'<>v_expected_code and l.value->>'side'='credit'),0),
            coalesce(bool_and(nullif(l.value->>'party_id','')::uuid=coalesce(v_payment_client,v_order_client)) filter(where l.value->>'account_code'='1101' and l.value->>'side'='credit'),true)
          into v_expected_amount,v_other_amount,v_party_ok from jsonb_array_elements(p_lines) l;
        if v_expected_amount<>v_total or v_other_amount<>0 then
            raise exception 'POS return funding credit must use only payment account % for total %',v_expected_code,v_total;
        end if;
        if v_method='credit' and (coalesce(v_payment_client,v_order_client) is null or not v_party_ok) then
            raise exception 'POS return credit funding party must equal payment client';
        end if;
    end if;
    return append_journal_low_level(p_organization_id,p_actor_id,p_entry_date,p_memo,p_source_type,p_source_id,
        p_base_currency,p_orig_currency,p_exchange_rate,p_idempotency_key,p_request_hash,p_lines,p_reversal_of_entry_id);
end;
$$;

alter function post_pos_sale_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid) owner to lt_pos_definer;
alter function post_pos_return_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid) owner to lt_pos_definer;
revoke all on function post_pos_sale_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid) from public;
revoke all on function post_pos_return_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid) from public;
grant execute on function post_pos_sale_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid) to lt_pos_definer,lt_accounting_definer;
grant execute on function post_pos_return_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid) to lt_pos_definer,lt_accounting_definer;
do $$ begin
    if exists(select 1 from pg_roles where rolname='lt_app') then
        grant execute on function post_pos_sale_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid) to lt_app;
        grant execute on function post_pos_return_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid) to lt_app;
    end if;
end $$;

create or replace function pos_set_sale_line_cogs(p_id uuid,p_cogs numeric,p_allocations jsonb) returns void
language plpgsql security definer as $$
declare
    v_line jsonb;
    v_layer record;
    v_sum numeric := 0;
begin
    if p_allocations is null or jsonb_typeof(p_allocations)<>'array' then
        raise exception 'fifo_allocations must be a JSON array with layer_id, quantity, unit_cost, cost and received_at';
    end if;
    for v_line in select value from jsonb_array_elements(p_allocations) loop
        if jsonb_typeof(v_line)<>'object'
            or nullif(v_line->>'layer_id','') is null
            or nullif(v_line->>'quantity','') is null
            or nullif(v_line->>'unit_cost','') is null
            or nullif(v_line->>'cost','') is null
            or nullif(v_line->>'received_at','') is null then
            raise exception 'fifo_allocations requires layer_id, quantity, unit_cost, cost and received_at';
        end if;
        select id,unit_cost,received_at into v_layer from fifo_cost_layers where id=(v_line->>'layer_id')::uuid;
        if not found then raise exception 'fifo_allocations layer does not exist'; end if;
        if (v_line->>'quantity')::numeric<=0
            or (v_line->>'unit_cost')::numeric<0
            or (v_line->>'cost')::numeric<>round((v_line->>'quantity')::numeric*(v_line->>'unit_cost')::numeric,4)
            or (v_line->>'unit_cost')::numeric<>v_layer.unit_cost
            or (v_line->>'received_at')::timestamptz<>v_layer.received_at then
            raise exception 'fifo_allocations values are inconsistent with the FIFO layer';
        end if;
        v_sum:=v_sum+(v_line->>'cost')::numeric;
    end loop;
    if v_sum<>p_cogs then
        raise exception 'fifo_allocations cost sum must equal cogs_total';
    end if;
    update sales_order_lines set cogs_total=p_cogs,fifo_allocations=p_allocations where id=p_id;
end;
$$;
alter function pos_set_sale_line_cogs(uuid,numeric,jsonb) owner to lt_pos_definer;
revoke all on function pos_set_sale_line_cogs(uuid,numeric,jsonb) from public;
grant execute on function pos_set_sale_line_cogs(uuid,numeric,jsonb) to lt_pos_definer;
do $$ begin
    if exists(select 1 from pg_roles where rolname='lt_app') then
        grant execute on function pos_set_sale_line_cogs(uuid,numeric,jsonb) to lt_app;
    end if;
end $$;
