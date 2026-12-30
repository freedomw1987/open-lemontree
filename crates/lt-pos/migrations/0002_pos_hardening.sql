-- M06 受控單據寫入通道：current_user 防線，無 client 可設定的 GUC 後門。

do $$ begin
    if not exists(select 1 from pg_roles where rolname='lt_pos_definer') then
        create role lt_pos_definer nologin;
    end if;
end $$;
do $$ begin execute format('grant usage on schema %I to lt_pos_definer',current_schema()); end $$;
grant select,insert,update,delete on sales_orders,sales_order_lines,sales_payments,sales_returns,sales_return_lines to lt_pos_definer;
grant select on stock_ledger,journal_entries to lt_pos_definer;

create function pos_assert_controlled_write(p_entity text) returns void language plpgsql as $$
begin
    if current_user<>'lt_pos_definer' then
        if p_entity='order' then
            raise exception 'direct POS order writes are forbidden; use SECURITY DEFINER POS functions';
        else
            raise exception 'direct POS return writes are forbidden; use SECURITY DEFINER POS functions';
        end if;
    end if;
end;
$$;

create function pos_insert_order(p_order jsonb,p_lines jsonb,p_payment jsonb) returns void
language plpgsql security definer as $$
declare v_line jsonb;
begin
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

create function pos_set_sale_line_cogs(p_id uuid,p_cogs numeric,p_allocations jsonb) returns void
language plpgsql security definer as $$
begin update sales_order_lines set cogs_total=p_cogs,fifo_allocations=p_allocations where id=p_id; end;
$$;

create function pos_complete_sales_order(p_id uuid,p_journal_entry_id uuid) returns void
language plpgsql security definer as $$
begin update sales_orders set status='completed',paid_total=total,journal_entry_id=p_journal_entry_id where id=p_id; end;
$$;

create function pos_cancel_sales_order(p_id uuid) returns void
language plpgsql security definer as $$
begin update sales_orders set status='cancelled' where id=p_id; end;
$$;

create function pos_insert_sales_return(p_return jsonb) returns void
language plpgsql security definer as $$
begin
    insert into sales_returns(id,organization_id,return_no,original_order_id,status,idempotency_key,
        request_hash,refund_amount,cogs_amount,actor_id,occurred_at)
    values((p_return->>'id')::uuid,(p_return->>'organization_id')::uuid,p_return->>'return_no',
        (p_return->>'original_order_id')::uuid,'completed',p_return->>'idempotency_key',p_return->>'request_hash',
        (p_return->>'refund_amount')::numeric,(p_return->>'cogs_amount')::numeric,
        (p_return->>'actor_id')::uuid,coalesce((p_return->>'occurred_at')::timestamptz,now()));
end;
$$;

create function pos_insert_sales_return_line(p_line jsonb) returns void
language plpgsql security definer as $$
begin
    insert into sales_return_lines(id,return_id,original_line_id,product_id,quantity,refund_amount,
        cogs_amount,gross_refund_amount,discount_reversal_amount,tax_refund_amount,shipping_refund_amount,fifo_allocations)
    values((p_line->>'id')::uuid,(p_line->>'return_id')::uuid,(p_line->>'original_line_id')::uuid,
        (p_line->>'product_id')::uuid,(p_line->>'quantity')::numeric,(p_line->>'refund_amount')::numeric,
        (p_line->>'cogs_amount')::numeric,(p_line->>'gross_refund_amount')::numeric,
        (p_line->>'discount_reversal_amount')::numeric,(p_line->>'tax_refund_amount')::numeric,
        (p_line->>'shipping_refund_amount')::numeric,p_line->'fifo_allocations');
end;
$$;

create function pos_restore_sale_line_quantity(p_id uuid,p_quantity numeric) returns void
language plpgsql security definer as $$
begin update sales_order_lines set refunded_quantity=refunded_quantity+p_quantity where id=p_id; end;
$$;

create function pos_set_return_journal(p_id uuid,p_journal_entry_id uuid) returns void
language plpgsql security definer as $$
begin update sales_returns set journal_entry_id=p_journal_entry_id where id=p_id; end;
$$;

create function pos_update_order_refunded(p_id uuid,p_status text,p_amount numeric) returns void
language plpgsql security definer as $$
begin update sales_orders set status=p_status,refunded_total=refunded_total+p_amount where id=p_id; end;
$$;

alter function pos_insert_order(jsonb,jsonb,jsonb) owner to lt_pos_definer;
alter function pos_set_sale_line_cogs(uuid,numeric,jsonb) owner to lt_pos_definer;
alter function pos_complete_sales_order(uuid,uuid) owner to lt_pos_definer;
alter function pos_cancel_sales_order(uuid) owner to lt_pos_definer;
alter function pos_insert_sales_return(jsonb) owner to lt_pos_definer;
alter function pos_insert_sales_return_line(jsonb) owner to lt_pos_definer;
alter function pos_restore_sale_line_quantity(uuid,numeric) owner to lt_pos_definer;
alter function pos_set_return_journal(uuid,uuid) owner to lt_pos_definer;
alter function pos_update_order_refunded(uuid,text,numeric) owner to lt_pos_definer;

revoke all on function pos_insert_order(jsonb,jsonb,jsonb) from public;
revoke all on function pos_set_sale_line_cogs(uuid,numeric,jsonb) from public;
revoke all on function pos_complete_sales_order(uuid,uuid) from public;
revoke all on function pos_cancel_sales_order(uuid) from public;
revoke all on function pos_insert_sales_return(jsonb) from public;
revoke all on function pos_insert_sales_return_line(jsonb) from public;
revoke all on function pos_restore_sale_line_quantity(uuid,numeric) from public;
revoke all on function pos_set_return_journal(uuid,uuid) from public;
revoke all on function pos_update_order_refunded(uuid,text,numeric) from public;
grant execute on function pos_insert_order(jsonb,jsonb,jsonb) to lt_pos_definer;
grant execute on function pos_set_sale_line_cogs(uuid,numeric,jsonb) to lt_pos_definer;
grant execute on function pos_complete_sales_order(uuid,uuid) to lt_pos_definer;
grant execute on function pos_cancel_sales_order(uuid) to lt_pos_definer;
grant execute on function pos_insert_sales_return(jsonb) to lt_pos_definer;
grant execute on function pos_insert_sales_return_line(jsonb) to lt_pos_definer;
grant execute on function pos_restore_sale_line_quantity(uuid,numeric) to lt_pos_definer;
grant execute on function pos_set_return_journal(uuid,uuid) to lt_pos_definer;
grant execute on function pos_update_order_refunded(uuid,text,numeric) to lt_pos_definer;
do $$ begin
    if exists(select 1 from pg_roles where rolname='lt_app') then
        grant execute on function pos_insert_order(jsonb,jsonb,jsonb) to lt_app;
        grant execute on function pos_set_sale_line_cogs(uuid,numeric,jsonb) to lt_app;
        grant execute on function pos_complete_sales_order(uuid,uuid) to lt_app;
        grant execute on function pos_cancel_sales_order(uuid) to lt_app;
        grant execute on function pos_insert_sales_return(jsonb) to lt_app;
        grant execute on function pos_insert_sales_return_line(jsonb) to lt_app;
        grant execute on function pos_restore_sale_line_quantity(uuid,numeric) to lt_app;
        grant execute on function pos_set_return_journal(uuid,uuid) to lt_app;
        grant execute on function pos_update_order_refunded(uuid,text,numeric) to lt_app;
    end if;
end $$;

create function pos_guard_order_insert() returns trigger language plpgsql as $$
begin
    perform pos_assert_controlled_write('order');
    if new.status<>'pending' or new.paid_total<>0 or new.refunded_total<>0 or new.journal_entry_id is not null then
        raise exception 'POS orders must be inserted as unpaid pending documents without journal links';
    end if;
    return new;
end;
$$;
create trigger sales_orders_insert_guard before insert on sales_orders for each row execute function pos_guard_order_insert();

create function pos_guard_return_insert() returns trigger language plpgsql as $$
begin perform pos_assert_controlled_write('return'); return new; end;
$$;
create trigger sales_returns_insert_guard before insert on sales_returns for each row execute function pos_guard_return_insert();

create or replace function pos_guard_return_quantity() returns trigger language plpgsql as $$
declare v_order uuid; v_product uuid; v_limit numeric; v_return_order uuid; v_used numeric;
begin
    select l.order_id,l.product_id,l.quantity into v_order,v_product,v_limit from sales_order_lines l where l.id=new.original_line_id for update;
    if not found then raise exception 'refund original line not found'; end if;
    select r.original_order_id into v_return_order from sales_returns r where r.id=new.return_id;
    if v_return_order is distinct from v_order or v_product is distinct from new.product_id then
        raise exception 'refund line does not belong to original order';
    end if;
    select coalesce(sum(rl.quantity),0) into v_used from sales_return_lines rl
      join sales_returns r on r.id=rl.return_id
      where rl.original_line_id=new.original_line_id and rl.id<>new.id;
    if v_used+new.quantity>v_limit then
        raise exception 'refund quantity exceeds original order quantity';
    end if;
    perform pos_assert_controlled_write('return');
    return new;
end;
$$;

create or replace function pos_guard_pending_insert() returns trigger language plpgsql as $$
declare v_status text;
begin
    perform pos_assert_controlled_write('order');
    select status into v_status from sales_orders where id=new.order_id;
    if v_status is distinct from 'pending' then raise exception 'cannot insert lines or payments into a completed order'; end if;
    return new;
end;
$$;

create or replace function pos_guard_order_update() returns trigger language plpgsql as $$
declare v_refunded numeric; v_all_refunded boolean; v_has_valid_return boolean;
begin
    if not ((old.status='pending' and new.status in('completed','cancelled'))
        or (old.status='completed' and new.status in('partially_refunded','refunded'))
        or (old.status='partially_refunded' and new.status='refunded')
        or (old.status=new.status)) then
        raise exception 'invalid POS order state transition % to %',old.status,new.status;
    end if;
    if old.status<>'pending' and (
        new.subtotal is distinct from old.subtotal or new.discount_total is distinct from old.discount_total or
        new.tax_total is distinct from old.tax_total or new.shipping_total is distinct from old.shipping_total or
        new.total is distinct from old.total or new.paid_total is distinct from old.paid_total or
        new.store_id is distinct from old.store_id or new.warehouse_id is distinct from old.warehouse_id or
        new.client_id is distinct from old.client_id or new.currency is distinct from old.currency or
        new.order_no is distinct from old.order_no or new.cashier_id is distinct from old.cashier_id or
        new.idempotency_key is distinct from old.idempotency_key or new.request_hash is distinct from old.request_hash or
        new.journal_entry_id is distinct from old.journal_entry_id or new.occurred_at is distinct from old.occurred_at) then
        raise exception 'completed order amounts are immutable';
    end if;
    select coalesce(sum(r.refund_amount),0),bool_or(
        exists(select 1 from sales_return_lines rl where rl.return_id=r.id)
        and r.journal_entry_id is not null
        and exists(select 1 from stock_ledger sl where sl.reference_type='pos_return' and sl.reference_id=r.id)
        and exists(select 1 from journal_entries je where je.source_type='pos_return' and je.source_id=r.id::text))
      into v_refunded,v_has_valid_return from sales_returns r where r.original_order_id=old.id
        and exists(select 1 from sales_return_lines rl where rl.return_id=r.id)
        and r.journal_entry_id is not null
        and exists(select 1 from stock_ledger sl where sl.reference_type='pos_return' and sl.reference_id=r.id)
        and exists(select 1 from journal_entries je where je.source_type='pos_return' and je.source_id=r.id::text);
    v_has_valid_return:=coalesce(v_has_valid_return,false);
    if new.refunded_total is distinct from old.refunded_total and new.refunded_total<>v_refunded then
        raise exception 'refunded total must equal posted returns';
    end if;
    if new.status in('partially_refunded','refunded') then
        select bool_and(refunded_quantity=quantity) into v_all_refunded from sales_order_lines where order_id=old.id;
        if (new.status='refunded')<>v_all_refunded then raise exception 'refund status does not match returned quantities'; end if;
        if not v_has_valid_return then raise exception 'refund status requires FIFO and journal backed returns'; end if;
    end if;
    perform pos_assert_controlled_write('order');
    new.updated_at=now();
    return new;
end;
$$;

create or replace function pos_guard_order_line_update() returns trigger language plpgsql as $$
declare v_status text; v_expected numeric;
begin
    select status into v_status from sales_orders where id=old.order_id;
    if old.refunded_quantity is distinct from new.refunded_quantity then
        select coalesce(sum(rl.quantity),0) into v_expected from sales_return_lines rl where rl.original_line_id=old.id;
        if new.refunded_quantity<>v_expected then raise exception 'refunded quantity must equal posted return lines'; end if;
    end if;
    if v_status<>'pending' and (
        new.product_id is distinct from old.product_id or new.quantity is distinct from old.quantity or
        new.unit_price is distinct from old.unit_price or new.discount_amount is distinct from old.discount_amount or
        new.order_discount_amount is distinct from old.order_discount_amount or new.gross_total is distinct from old.gross_total or
        new.line_total is distinct from old.line_total or new.tax_amount is distinct from old.tax_amount or
        new.shipping_amount is distinct from old.shipping_amount or new.cogs_total is distinct from old.cogs_total or
        new.fifo_allocations is distinct from old.fifo_allocations) then
        raise exception 'completed order line amounts are immutable';
    end if;
    perform pos_assert_controlled_write('order');
    return new;
end;
$$;

create or replace function pos_guard_return_update() returns trigger language plpgsql as $$
begin
    if new.original_order_id is distinct from old.original_order_id or new.status is distinct from old.status or
       new.idempotency_key is distinct from old.idempotency_key or new.request_hash is distinct from old.request_hash or
       new.refund_amount is distinct from old.refund_amount or new.cogs_amount is distinct from old.cogs_amount or
       new.return_no is distinct from old.return_no or new.actor_id is distinct from old.actor_id or
       new.occurred_at is distinct from old.occurred_at or new.journal_entry_id is distinct from old.journal_entry_id and old.journal_entry_id is not null then
        raise exception 'posted POS return is immutable';
    end if;
    perform pos_assert_controlled_write('return');
    return new;
end;
$$;
