-- M06 POS 單據、冪等快照與 DB 層狀態／超退護欄。

create table sales_orders (
    id uuid primary key,
    organization_id uuid not null references organizations(id) on delete restrict,
    order_no text not null,
    store_id uuid not null references stores(id) on delete restrict,
    warehouse_id uuid not null references warehouses(id) on delete restrict,
    status text not null default 'pending' check(status in('pending','completed','cancelled','refunded','partially_refunded')),
    currency char(3) not null,
    subtotal numeric(19,4) not null check(subtotal>=0 and subtotal=round(subtotal,4)),
    discount_total numeric(19,4) not null default 0 check(discount_total>=0 and discount_total=round(discount_total,4)),
    tax_total numeric(19,4) not null default 0 check(tax_total>=0 and tax_total=round(tax_total,4)),
    shipping_total numeric(19,4) not null default 0 check(shipping_total>=0 and shipping_total=round(shipping_total,4)),
    total numeric(19,4) not null check(total>=0 and total=round(total,4)),
    paid_total numeric(19,4) not null default 0 check(paid_total>=0 and paid_total=round(paid_total,4)),
    refunded_total numeric(19,4) not null default 0 check(refunded_total>=0 and refunded_total=round(refunded_total,4)),
    client_id uuid references clients(id) on delete restrict,
    cashier_id uuid not null references users(id) on delete restrict,
    idempotency_key text not null,
    request_hash char(64) not null,
    journal_entry_id uuid references journal_entries(id) on delete restrict,
    occurred_at timestamptz not null default now(),
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now(),
    unique(organization_id,order_no), unique(organization_id,idempotency_key)
);
create index sales_orders_page on sales_orders(organization_id,store_id,occurred_at desc,id);

create table sales_order_lines (
    id uuid primary key,
    order_id uuid not null references sales_orders(id) on delete restrict,
    product_id uuid not null references products(id) on delete restrict,
    quantity numeric(19,4) not null check(quantity>0 and quantity=round(quantity,4)),
    unit_price numeric(19,4) not null check(unit_price>=0 and unit_price=round(unit_price,4)),
    discount_amount numeric(19,4) not null default 0 check(discount_amount>=0 and discount_amount=round(discount_amount,4)),
    order_discount_amount numeric(19,4) not null default 0 check(order_discount_amount>=0 and order_discount_amount=round(order_discount_amount,4)),
    gross_total numeric(19,4) not null check(gross_total>=0 and gross_total=round(gross_total,4)),
    line_total numeric(19,4) not null check(line_total>=0 and line_total=round(line_total,4)),
    tax_amount numeric(19,4) not null default 0 check(tax_amount>=0 and tax_amount=round(tax_amount,4)),
    shipping_amount numeric(19,4) not null default 0 check(shipping_amount>=0 and shipping_amount=round(shipping_amount,4)),
    cogs_total numeric(19,4) not null default 0 check(cogs_total>=0 and cogs_total=round(cogs_total,4)),
    refunded_quantity numeric(19,4) not null default 0 check(refunded_quantity>=0 and refunded_quantity<=quantity and refunded_quantity=round(refunded_quantity,4)),
    fifo_allocations jsonb not null default '[]'::jsonb check(jsonb_typeof(fifo_allocations)='array'),
    unique(order_id,product_id)
);
create index sales_order_lines_order on sales_order_lines(order_id,id);

create table sales_payments (
    id uuid primary key,
    order_id uuid not null references sales_orders(id) on delete restrict,
    method text not null check(method in('cash','bank','credit')),
    account_id uuid not null references accounts(id) on delete restrict,
    amount numeric(19,4) not null check(amount>=0 and amount=round(amount,4)),
    client_id uuid references clients(id) on delete restrict,
    unique(order_id)
);

create table sales_returns (
    id uuid primary key,
    organization_id uuid not null references organizations(id) on delete restrict,
    return_no text not null,
    original_order_id uuid not null references sales_orders(id) on delete restrict,
    status text not null default 'completed' check(status='completed'),
    idempotency_key text not null,
    request_hash char(64) not null,
    refund_amount numeric(19,4) not null check(refund_amount>=0 and refund_amount=round(refund_amount,4)),
    cogs_amount numeric(19,4) not null check(cogs_amount>=0 and cogs_amount=round(cogs_amount,4)),
    journal_entry_id uuid references journal_entries(id) on delete restrict,
    actor_id uuid not null references users(id) on delete restrict,
    occurred_at timestamptz not null default now(),
    created_at timestamptz not null default now(),
    unique(organization_id,return_no), unique(organization_id,idempotency_key)
);
create index sales_returns_order on sales_returns(original_order_id,occurred_at,id);

create table sales_return_lines (
    id uuid primary key,
    return_id uuid not null references sales_returns(id) on delete restrict,
    original_line_id uuid not null references sales_order_lines(id) on delete restrict,
    product_id uuid not null references products(id) on delete restrict,
    quantity numeric(19,4) not null check(quantity>0 and quantity=round(quantity,4)),
    refund_amount numeric(19,4) not null check(refund_amount>=0 and refund_amount=round(refund_amount,4)),
    cogs_amount numeric(19,4) not null check(cogs_amount>=0 and cogs_amount=round(cogs_amount,4)),
    gross_refund_amount numeric(19,4) not null check(gross_refund_amount>=0 and gross_refund_amount=round(gross_refund_amount,4)),
    discount_reversal_amount numeric(19,4) not null default 0 check(discount_reversal_amount>=0 and discount_reversal_amount=round(discount_reversal_amount,4)),
    tax_refund_amount numeric(19,4) not null default 0 check(tax_refund_amount>=0 and tax_refund_amount=round(tax_refund_amount,4)),
    shipping_refund_amount numeric(19,4) not null default 0 check(shipping_refund_amount>=0 and shipping_refund_amount=round(shipping_refund_amount,4)),
    fifo_allocations jsonb not null check(jsonb_typeof(fifo_allocations)='array'),
    unique(return_id,original_line_id)
);

create function pos_guard_return_quantity() returns trigger language plpgsql as $$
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
    return new;
end;
$$;
create trigger sales_return_lines_quantity_guard before insert or update on sales_return_lines
for each row execute function pos_guard_return_quantity();

create function pos_guard_order_line_update() returns trigger language plpgsql as $$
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
    return new;
end;
$$;
create trigger sales_order_lines_update_guard before update on sales_order_lines
for each row execute function pos_guard_order_line_update();

create function pos_guard_order_update() returns trigger language plpgsql as $$
declare v_refunded numeric; v_all_refunded boolean;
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
    if new.refunded_total is distinct from old.refunded_total then
        select coalesce(sum(refund_amount),0) into v_refunded from sales_returns where original_order_id=old.id;
        if new.refunded_total<>v_refunded then raise exception 'refunded total must equal posted returns'; end if;
    end if;
    if new.status in('partially_refunded','refunded') then
        select bool_and(refunded_quantity=quantity) into v_all_refunded from sales_order_lines where order_id=old.id;
        if (new.status='refunded')<>v_all_refunded then raise exception 'refund status does not match returned quantities'; end if;
    end if;
    new.updated_at=now();
    return new;
end;
$$;
create trigger sales_orders_update_guard before update on sales_orders
for each row execute function pos_guard_order_update();

create function pos_guard_return_update() returns trigger language plpgsql as $$
begin
    if new.original_order_id is distinct from old.original_order_id or new.status is distinct from old.status or
       new.idempotency_key is distinct from old.idempotency_key or new.request_hash is distinct from old.request_hash or
       new.refund_amount is distinct from old.refund_amount or new.cogs_amount is distinct from old.cogs_amount or
       new.return_no is distinct from old.return_no or new.actor_id is distinct from old.actor_id or
       new.occurred_at is distinct from old.occurred_at or new.journal_entry_id is distinct from old.journal_entry_id and old.journal_entry_id is not null then
        raise exception 'posted POS return is immutable';
    end if;
    return new;
end;
$$;
create trigger sales_returns_update_guard before update on sales_returns for each row execute function pos_guard_return_update();

create function pos_reject_pos_line_mutation() returns trigger language plpgsql as $$
begin raise exception 'posted POS lines and payments are immutable'; end;
$$;
create trigger sales_return_lines_no_update before update on sales_return_lines for each statement execute function pos_reject_pos_line_mutation();
create trigger sales_payments_no_update before update or delete on sales_payments for each statement execute function pos_reject_pos_line_mutation();
create trigger sales_order_lines_no_delete before delete on sales_order_lines for each statement execute function pos_reject_pos_line_mutation();

create function pos_guard_pending_insert() returns trigger language plpgsql as $$
declare v_order uuid; v_status text;
begin
    if tg_table_name='sales_payments' then v_order=new.order_id; else v_order=new.order_id; end if;
    select status into v_status from sales_orders where id=v_order;
    if v_status is distinct from 'pending' then raise exception 'cannot insert lines or payments into a completed order'; end if;
    return new;
end;
$$;
create trigger sales_order_lines_pending_insert before insert on sales_order_lines for each row execute function pos_guard_pending_insert();
create trigger sales_payments_pending_insert before insert on sales_payments for each row execute function pos_guard_pending_insert();

create function pos_guard_order_delete() returns trigger language plpgsql as $$
begin raise exception 'POS orders and returns are append-only'; end;
$$;
create trigger sales_orders_no_delete before delete on sales_orders for each statement execute function pos_guard_order_delete();
create trigger sales_returns_no_delete before delete on sales_returns for each statement execute function pos_guard_order_delete();
create trigger sales_return_lines_no_delete before delete on sales_return_lines for each statement execute function pos_guard_order_delete();

do $$ begin
    if exists(select 1 from pg_roles where rolname='lt_app') then
        execute format('grant usage on schema %I to lt_app',current_schema());
        grant select,insert,update on sales_orders,sales_order_lines,sales_payments,sales_returns,sales_return_lines to lt_app;
    end if;
end $$;
