-- M06 受控通道內容不變式：低階函式不再無條件信任 runtime caller。

create or replace function pos_insert_order(p_order jsonb,p_lines jsonb,p_payment jsonb) returns void
language plpgsql security definer as $$
declare
    v_line jsonb;
    v_gross_sum numeric := 0;
    v_line_sum numeric := 0;
    v_discount_sum numeric := 0;
    v_tax_sum numeric := 0;
    v_shipping_sum numeric := 0;
begin
    for v_line in select value from jsonb_array_elements(p_lines) loop
        if round((v_line->>'quantity')::numeric*(v_line->>'unit_price')::numeric,4)<>(v_line->>'gross_total')::numeric then
            raise exception 'POS line gross amount must equal quantity times unit price';
        end if;
        if (v_line->>'gross_total')::numeric-(v_line->>'discount_amount')::numeric-(v_line->>'order_discount_amount')::numeric<>(v_line->>'line_total')::numeric then
            raise exception 'POS line totals are inconsistent with line discounts';
        end if;
        v_gross_sum:=v_gross_sum+(v_line->>'gross_total')::numeric;
        v_line_sum:=v_line_sum+(v_line->>'line_total')::numeric;
        v_discount_sum:=v_discount_sum+(v_line->>'discount_amount')::numeric+(v_line->>'order_discount_amount')::numeric;
        v_tax_sum:=v_tax_sum+(v_line->>'tax_amount')::numeric;
        v_shipping_sum:=v_shipping_sum+(v_line->>'shipping_amount')::numeric;
    end loop;
    if v_gross_sum<>(p_order->>'subtotal')::numeric then
        raise exception 'POS order subtotal does not equal line gross totals';
    end if;
    if v_discount_sum<>(p_order->>'discount_total')::numeric then
        raise exception 'POS order discount total does not equal line discounts';
    end if;
    if v_tax_sum<>(p_order->>'tax_total')::numeric or v_shipping_sum<>(p_order->>'shipping_total')::numeric then
        raise exception 'POS order tax or shipping total does not equal line allocations';
    end if;
    if v_line_sum+(p_order->>'tax_total')::numeric+(p_order->>'shipping_total')::numeric<>(p_order->>'total')::numeric then
        raise exception 'POS order total does not equal discounted lines plus tax and shipping';
    end if;
    if (p_payment->>'amount')::numeric<>(p_order->>'total')::numeric then
        raise exception 'POS payment amount must equal order total';
    end if;

    insert into sales_orders(id,organization_id,order_no,store_id,warehouse_id,status,currency,
        subtotal,discount_total,tax_total,shipping_total,total,paid_total,client_id,cashier_id,idempotency_key,request_hash)
    values((p_order->>'id')::uuid,(p_order->>'organization_id')::uuid,p_order->>'order_no',
        (p_order->>'store_id')::uuid,(p_order->>'warehouse_id')::uuid,'pending',p_order->>'currency',
        (p_order->>'subtotal')::numeric,(p_order->>'discount_total')::numeric,(p_order->>'tax_total')::numeric,
        (p_order->>'shipping_total')::numeric,(p_order->>'total')::numeric,0,nullif(p_order->>'client_id','')::uuid,
        (p_order->>'cashier_id')::uuid,p_order->>'idempotency_key',p_order->>'request_hash');
    for v_line in select value from jsonb_array_elements(p_lines) loop
        insert into sales_order_lines(id,order_id,product_id,quantity,unit_price,discount_amount,
            order_discount_amount,gross_total,line_total,tax_amount,shipping_amount)
        values((v_line->>'id')::uuid,(p_order->>'id')::uuid,(v_line->>'product_id')::uuid,
            (v_line->>'quantity')::numeric,(v_line->>'unit_price')::numeric,(v_line->>'discount_amount')::numeric,
            (v_line->>'order_discount_amount')::numeric,(v_line->>'gross_total')::numeric,
            (v_line->>'line_total')::numeric,(v_line->>'tax_amount')::numeric,(v_line->>'shipping_amount')::numeric);
    end loop;
    insert into sales_payments(id,order_id,method,account_id,amount,client_id)
    values((p_payment->>'id')::uuid,(p_order->>'id')::uuid,p_payment->>'method',
        (p_payment->>'account_id')::uuid,(p_payment->>'amount')::numeric,nullif(p_payment->>'client_id','')::uuid);
end;
$$;

create or replace function pos_complete_sales_order(p_id uuid,p_journal_entry_id uuid) returns void
language plpgsql security definer as $$
declare
    v_org uuid;
    v_total numeric;
    v_discount numeric;
    v_tax numeric;
    v_shipping numeric;
    v_cogs numeric;
    v_line_quantity numeric;
    v_line_count integer;
    v_entry_id uuid;
    v_debit numeric;
    v_credit numeric;
    v_funds numeric;
    v_gross numeric;
    v_discount_debit numeric;
    v_cogs_debit numeric;
    v_inventory_credit numeric;
    v_tax_credit numeric;
    v_shipping_credit numeric;
    v_ledger_count integer;
    v_ledger_cost numeric;
    v_ledger_quantity numeric;
begin
    if p_journal_entry_id is null then
        raise exception 'POS completion requires non-null journal_entry_id';
    end if;
    select organization_id,total,discount_total,tax_total,shipping_total
      into v_org,v_total,v_discount,v_tax,v_shipping from sales_orders where id=p_id for update;
    if not found then raise exception 'POS completion order not found'; end if;
    select id into v_entry_id from journal_entries
      where id=p_journal_entry_id and source_id=p_id::text and source_type='pos_sale' and organization_id=v_org;
    if not found then
        raise exception 'POS completion journal must belong to order and organization';
    end if;

    select coalesce(sum(cogs_total),0),coalesce(sum(quantity),0),count(*)
      into v_cogs,v_line_quantity,v_line_count from sales_order_lines where order_id=p_id;
    select
      coalesce(sum(l.amount) filter(where l.side='debit'),0),
      coalesce(sum(l.amount) filter(where l.side='credit'),0),
      coalesce(sum(l.amount) filter(where l.side='debit' and a.code in('1001','1002','1101')),0),
      coalesce(sum(l.amount) filter(where l.side='credit' and a.code='4001'),0),
      coalesce(sum(l.amount) filter(where l.side='debit' and a.code='4002'),0),
      coalesce(sum(l.amount) filter(where l.side='debit' and a.code='5101'),0),
      coalesce(sum(l.amount) filter(where l.side='credit' and a.code='1201'),0),
      coalesce(sum(l.amount) filter(where l.side='credit' and a.code='2002'),0),
      coalesce(sum(l.amount) filter(where l.side='credit' and a.code='4003'),0)
      into v_debit,v_credit,v_funds,v_gross,v_discount_debit,v_cogs_debit,v_inventory_credit,v_tax_credit,v_shipping_credit
      from journal_lines l join accounts a on a.id=l.account_id where l.entry_id=p_journal_entry_id;

    if v_debit<>v_credit then raise exception 'POS completion journal is not balanced'; end if;
    if v_funds<>v_total then raise exception 'POS completion funding debit does not equal order total'; end if;
    if v_gross<>v_total+v_discount-v_tax-v_shipping then raise exception 'POS completion 4001 gross revenue does not equal net plus discount'; end if;
    if v_discount_debit<>v_discount then raise exception 'POS completion 4002 discount does not equal order discount'; end if;
    if v_cogs_debit<>v_cogs then raise exception 'POS completion COGS does not match order lines'; end if;
    if v_inventory_credit<>v_cogs then raise exception 'POS completion 1201 inventory credit does not match COGS'; end if;
    if v_tax_credit<>v_tax then raise exception 'POS completion 2002 tax credit does not match order tax'; end if;
    if v_shipping_credit<>v_shipping then raise exception 'POS completion 4003 shipping credit does not match order shipping'; end if;
    if v_debit<>v_total+v_discount+v_cogs then raise exception 'POS completion aggregate debit does not match order totals'; end if;

    select count(*),coalesce(sum(total_cost),0),coalesce(sum(quantity),0)
      into v_ledger_count,v_ledger_cost,v_ledger_quantity from stock_ledger
      where organization_id=v_org and movement_type='pos_sale' and reference_type='pos_sale' and reference_id=p_id;
    if v_ledger_count<>v_line_count or v_ledger_cost<>v_cogs or v_ledger_quantity<>-v_line_quantity then
        raise exception 'POS completion FIFO ledger does not match order lines';
    end if;
    update sales_orders set status='completed',paid_total=total,journal_entry_id=p_journal_entry_id where id=p_id;
end;
$$;

alter function pos_insert_order(jsonb,jsonb,jsonb) owner to lt_pos_definer;
alter function pos_complete_sales_order(uuid,uuid) owner to lt_pos_definer;
revoke all on function pos_insert_order(jsonb,jsonb,jsonb) from public;
revoke all on function pos_complete_sales_order(uuid,uuid) from public;
grant execute on function pos_insert_order(jsonb,jsonb,jsonb) to lt_pos_definer;
grant execute on function pos_complete_sales_order(uuid,uuid) to lt_pos_definer;
do $$ begin
    if exists(select 1 from pg_roles where rolname='lt_app') then
        grant execute on function pos_insert_order(jsonb,jsonb,jsonb) to lt_app;
        grant execute on function pos_complete_sales_order(uuid,uuid) to lt_app;
    end if;
end $$;
grant select on journal_lines,accounts to lt_pos_definer;
