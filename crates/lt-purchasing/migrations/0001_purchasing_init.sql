-- M09 供應商與採購雙帳本單據；所有寫入只准經內容自驗的 SECURITY DEFINER 函式。

create table suppliers (
    id uuid primary key,
    organization_id uuid not null references organizations(id) on delete restrict,
    code text not null,
    name text not null,
    contact_name text not null,
    phone text not null,
    payment_terms text not null,
    is_active boolean not null default true,
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now(),
    unique(organization_id,code)
);
create index suppliers_page on suppliers(organization_id,is_active,code,id);

create table purchase_orders (
    id uuid primary key,
    organization_id uuid not null references organizations(id) on delete restrict,
    po_no text not null,
    supplier_id uuid not null references suppliers(id) on delete restrict,
    warehouse_id uuid not null references warehouses(id) on delete restrict,
    status text not null default 'pending' check(status in('pending','received','partially_returned','returned','cancelled')),
    currency char(3) not null,
    total_cost numeric(19,4) not null check(total_cost>0 and total_cost=round(total_cost,4)),
    paid_method text not null check(paid_method in('payable','bank')),
    idempotency_key text not null,
    request_hash char(64) not null,
    journal_entry_id uuid references journal_entries(id) on delete restrict,
    received_at timestamptz,
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now(),
    unique(organization_id,po_no),unique(organization_id,idempotency_key)
);
create index purchase_orders_page on purchase_orders(organization_id,supplier_id,status,created_at desc,id);

create table purchase_order_lines (
    id uuid primary key,
    purchase_order_id uuid not null references purchase_orders(id) on delete restrict,
    product_id uuid not null references products(id) on delete restrict,
    quantity numeric(19,4) not null check(quantity>0 and quantity=round(quantity,4)),
    unit_cost numeric(19,4) not null check(unit_cost>0 and unit_cost=round(unit_cost,4)),
    line_cost numeric(19,4) not null check(line_cost>0 and line_cost=round(line_cost,4) and line_cost=round(quantity*unit_cost,4)),
    returned_quantity numeric(19,4) not null default 0 check(returned_quantity>=0 and returned_quantity<=quantity and returned_quantity=round(returned_quantity,4)),
    unique(purchase_order_id,product_id)
);
create index purchase_order_lines_order on purchase_order_lines(purchase_order_id,product_id,id);

create table purchase_returns (
    id uuid primary key,
    organization_id uuid not null references organizations(id) on delete restrict,
    return_no text not null,
    original_po_id uuid not null references purchase_orders(id) on delete restrict,
    status text not null default 'pending' check(status in('pending','completed')),
    idempotency_key text not null,
    request_hash char(64) not null,
    total_cost numeric(19,4) not null check(total_cost>0 and total_cost=round(total_cost,4)),
    journal_entry_id uuid references journal_entries(id) on delete restrict,
    actor_id uuid not null references users(id) on delete restrict,
    occurred_at timestamptz not null default now(),
    created_at timestamptz not null default now(),
    unique(organization_id,return_no),unique(organization_id,idempotency_key)
);
create index purchase_returns_order on purchase_returns(original_po_id,occurred_at,id);

create table purchase_return_lines (
    id uuid primary key,
    return_id uuid not null references purchase_returns(id) on delete restrict,
    original_line_id uuid not null references purchase_order_lines(id) on delete restrict,
    product_id uuid not null references products(id) on delete restrict,
    quantity numeric(19,4) not null check(quantity>0 and quantity=round(quantity,4)),
    unit_cost numeric(19,4) not null check(unit_cost>0 and unit_cost=round(unit_cost,4)),
    line_cost numeric(19,4) not null check(line_cost>0 and line_cost=round(line_cost,4) and line_cost=round(quantity*unit_cost,4)),
    fifo_allocations jsonb not null default '[]'::jsonb check(jsonb_typeof(fifo_allocations)='array'),
    unique(return_id,original_line_id)
);

create or replace function purchasing_assert_controlled_write() returns void language plpgsql as $$
begin
    if current_user<>'lt_purchasing_definer' then
        raise exception 'direct purchasing writes are forbidden; use SECURITY DEFINER purchasing functions';
    end if;
end;
$$;

create or replace function purchasing_guard_insert() returns trigger language plpgsql as $$
begin perform purchasing_assert_controlled_write(); return new; end;
$$;
create or replace function purchasing_guard_mutation() returns trigger language plpgsql as $$
begin perform purchasing_assert_controlled_write(); return new; end;
$$;
create or replace function purchasing_guard_delete() returns trigger language plpgsql as $$
begin perform purchasing_assert_controlled_write(); return old; end;
$$;
create or replace function purchasing_guard_truncate() returns trigger language plpgsql as $$
begin raise exception 'TRUNCATE is forbidden on purchasing tables'; end;
$$;

create trigger suppliers_insert before insert on suppliers for each row execute function purchasing_guard_insert();
create trigger suppliers_update before update on suppliers for each row execute function purchasing_guard_mutation();
create trigger suppliers_delete before delete on suppliers for each row execute function purchasing_guard_delete();
create trigger purchase_orders_insert before insert on purchase_orders for each row execute function purchasing_guard_insert();
create trigger purchase_order_lines_insert before insert on purchase_order_lines for each row execute function purchasing_guard_insert();
create trigger purchase_returns_insert before insert on purchase_returns for each row execute function purchasing_guard_insert();
create trigger purchase_return_lines_insert before insert on purchase_return_lines for each row execute function purchasing_guard_insert();

create or replace function purchasing_guard_order_update() returns trigger language plpgsql as $$
declare v_all_returned boolean; v_any_returned boolean;
begin
    perform purchasing_assert_controlled_write();
    if not ((old.status='pending' and new.status in('received','cancelled'))
        or (old.status='received' and new.status in('partially_returned','returned'))
        or (old.status='partially_returned' and new.status='returned') or old.status=new.status) then
        raise exception 'invalid purchase order state transition % to %',old.status,new.status;
    end if;
    if new.organization_id is distinct from old.organization_id or new.po_no is distinct from old.po_no
       or new.supplier_id is distinct from old.supplier_id or new.warehouse_id is distinct from old.warehouse_id
       or new.currency is distinct from old.currency or new.total_cost is distinct from old.total_cost
       or new.paid_method is distinct from old.paid_method or new.idempotency_key is distinct from old.idempotency_key
       or new.request_hash is distinct from old.request_hash or new.created_at is distinct from old.created_at then
        raise exception 'received purchase order amounts and identity are immutable';
    end if;
    if old.status<>'pending' and (new.journal_entry_id is distinct from old.journal_entry_id or new.received_at is distinct from old.received_at) then
        raise exception 'received purchase order journal and timestamp are immutable';
    end if;
    if new.status='received' and (new.journal_entry_id is null or new.received_at is null) then
        raise exception 'received purchase order requires journal and received timestamp';
    end if;
    if new.status in('partially_returned','returned') then
        select bool_and(returned_quantity=quantity),bool_or(returned_quantity>0)
          into v_all_returned,v_any_returned from purchase_order_lines where purchase_order_id=old.id;
        if new.status='returned' and not coalesce(v_all_returned,false) then
            raise exception 'returned status requires every line fully returned';
        end if;
        if new.status='partially_returned' and (not coalesce(v_any_returned,false) or coalesce(v_all_returned,false)) then
            raise exception 'partial return status does not match returned quantities';
        end if;
    end if;
    new.updated_at=now();
    return new;
end;
$$;
create trigger purchase_orders_update before update on purchase_orders for each row execute function purchasing_guard_order_update();

create or replace function purchasing_guard_order_line_update() returns trigger language plpgsql as $$
declare v_expected numeric;
begin
    perform purchasing_assert_controlled_write();
    if new.purchase_order_id is distinct from old.purchase_order_id or new.product_id is distinct from old.product_id
       or new.quantity is distinct from old.quantity or new.unit_cost is distinct from old.unit_cost or new.line_cost is distinct from old.line_cost then
        raise exception 'purchase order line amounts are immutable';
    end if;
    if new.returned_quantity is distinct from old.returned_quantity then
        select coalesce(sum(rl.quantity),0) into v_expected from purchase_return_lines rl
          join purchase_returns r on r.id=rl.return_id where rl.original_line_id=old.id and r.status='completed';
        if new.returned_quantity<>v_expected then raise exception 'returned quantity must equal completed return lines'; end if;
    end if;
    return new;
end;
$$;
create trigger purchase_order_lines_update before update on purchase_order_lines for each row execute function purchasing_guard_order_line_update();

create or replace function purchasing_guard_return_update() returns trigger language plpgsql as $$
begin
    perform purchasing_assert_controlled_write();
    if not (old.status='pending' and new.status='completed') and old.status<>new.status then
        raise exception 'invalid purchase return state transition';
    end if;
    if new.organization_id is distinct from old.organization_id or new.return_no is distinct from old.return_no
       or new.original_po_id is distinct from old.original_po_id or new.idempotency_key is distinct from old.idempotency_key
       or new.request_hash is distinct from old.request_hash or new.total_cost is distinct from old.total_cost
       or new.actor_id is distinct from old.actor_id or new.occurred_at is distinct from old.occurred_at then
        raise exception 'purchase return amounts and identity are immutable';
    end if;
    if old.status='completed' and new.journal_entry_id is distinct from old.journal_entry_id then
        raise exception 'completed purchase return journal is immutable';
    end if;
    if new.status='completed' and new.journal_entry_id is null then
        raise exception 'completed purchase return requires non-null journal_entry_id';
    end if;
    return new;
end;
$$;
create trigger purchase_returns_update before update on purchase_returns for each row execute function purchasing_guard_return_update();

create or replace function purchasing_guard_return_line_update() returns trigger language plpgsql as $$
begin
    perform purchasing_assert_controlled_write();
    if new.return_id is distinct from old.return_id or new.original_line_id is distinct from old.original_line_id
       or new.product_id is distinct from old.product_id or new.quantity is distinct from old.quantity
       or new.unit_cost is distinct from old.unit_cost or new.line_cost is distinct from old.line_cost then
        raise exception 'purchase return line amounts are immutable';
    end if;
    return new;
end;
$$;
create trigger purchase_return_lines_update before update on purchase_return_lines for each row execute function purchasing_guard_return_line_update();

create or replace function purchasing_guard_return_quantity() returns trigger language plpgsql as $$
declare v_order uuid; v_product uuid; v_limit numeric; v_unit numeric; v_return_order uuid; v_used numeric;
begin
    perform purchasing_assert_controlled_write();
    select l.purchase_order_id,l.product_id,l.quantity,l.unit_cost into v_order,v_product,v_limit,v_unit
      from purchase_order_lines l where l.id=new.original_line_id for update;
    if not found then raise exception 'purchase return original line not found'; end if;
    select r.original_po_id into v_return_order from purchase_returns r where r.id=new.return_id;
    if v_return_order is distinct from v_order or v_product is distinct from new.product_id or v_unit is distinct from new.unit_cost then
        raise exception 'purchase return line does not match original receipt';
    end if;
    select coalesce(sum(rl.quantity),0) into v_used from purchase_return_lines rl
      join purchase_returns r on r.id=rl.return_id
      where rl.original_line_id=new.original_line_id and rl.id<>new.id and r.status in('pending','completed');
    if v_used+new.quantity>v_limit then
        raise exception 'purchase return quantity exceeds original receipt quantity';
    end if;
    return new;
end;
$$;
create trigger purchase_return_lines_quantity before insert or update on purchase_return_lines for each row execute function purchasing_guard_return_quantity();

create or replace function purchasing_no_delete() returns trigger language plpgsql as $$
begin perform purchasing_assert_controlled_write(); raise exception 'purchase orders and returns are append-only'; end;
$$;
create trigger purchase_orders_delete before delete on purchase_orders for each statement execute function purchasing_no_delete();
create trigger purchase_order_lines_delete before delete on purchase_order_lines for each statement execute function purchasing_no_delete();
create trigger purchase_returns_delete before delete on purchase_returns for each statement execute function purchasing_no_delete();
create trigger purchase_return_lines_delete before delete on purchase_return_lines for each statement execute function purchasing_no_delete();
create trigger suppliers_truncate before truncate on suppliers for each statement execute function purchasing_guard_truncate();
create trigger purchase_orders_truncate before truncate on purchase_orders for each statement execute function purchasing_guard_truncate();
create trigger purchase_order_lines_truncate before truncate on purchase_order_lines for each statement execute function purchasing_guard_truncate();
create trigger purchase_returns_truncate before truncate on purchase_returns for each statement execute function purchasing_guard_truncate();
create trigger purchase_return_lines_truncate before truncate on purchase_return_lines for each statement execute function purchasing_guard_truncate();

create or replace function purchasing_create_supplier(p_supplier jsonb) returns void language plpgsql security definer as $$
begin
    if length(trim(p_supplier->>'code'))=0 or length(p_supplier->>'code')>64
       or length(trim(p_supplier->>'name'))=0 or length(p_supplier->>'name')>200
       or length(p_supplier->>'contact_name')>200 or length(p_supplier->>'phone')>50 or length(p_supplier->>'payment_terms')>200 then
        raise exception 'supplier fields are empty or exceed length limits';
    end if;
    insert into suppliers(id,organization_id,code,name,contact_name,phone,payment_terms,is_active)
    values((p_supplier->>'id')::uuid,(p_supplier->>'organization_id')::uuid,trim(p_supplier->>'code'),trim(p_supplier->>'name'),
      trim(p_supplier->>'contact_name'),trim(p_supplier->>'phone'),trim(p_supplier->>'payment_terms'),true);
end;
$$;

create or replace function purchasing_update_supplier(p_organization_id uuid,p_id uuid,p_supplier jsonb) returns void language plpgsql security definer as $$
begin
    if length(trim(p_supplier->>'name'))=0 or length(p_supplier->>'name')>200
       or length(p_supplier->>'contact_name')>200 or length(p_supplier->>'phone')>50 or length(p_supplier->>'payment_terms')>200 then
        raise exception 'supplier fields are empty or exceed length limits';
    end if;
    update suppliers set name=trim(p_supplier->>'name'),contact_name=trim(p_supplier->>'contact_name'),
      phone=trim(p_supplier->>'phone'),payment_terms=trim(p_supplier->>'payment_terms'),
      is_active=coalesce((p_supplier->>'is_active')::boolean,is_active),updated_at=now()
      where id=p_id and organization_id=p_organization_id;
    if not found then raise exception 'supplier not found in organization'; end if;
end;
$$;

create or replace function purchasing_delete_supplier(p_organization_id uuid,p_id uuid) returns void language plpgsql security definer as $$
begin
    if exists(select 1 from purchase_orders where supplier_id=p_id and organization_id=p_organization_id) then
        raise exception 'supplier with purchase orders can only be soft deleted';
    end if;
    delete from suppliers where id=p_id and organization_id=p_organization_id;
    if not found then raise exception 'supplier not found in organization'; end if;
end;
$$;

create or replace function purchasing_insert_receipt(p_order jsonb,p_lines jsonb) returns void language plpgsql security definer as $$
declare v_line jsonb; v_sum numeric:=0; v_count integer:=0; v_product uuid; v_org uuid;
begin
    v_org:=(p_order->>'organization_id')::uuid;
    if jsonb_array_length(p_lines)=0 or jsonb_array_length(p_lines)>100 then raise exception 'purchase receipt requires 1 to 100 lines'; end if;
    if not exists(select 1 from suppliers where id=(p_order->>'supplier_id')::uuid and organization_id=v_org and is_active) then
        raise exception 'purchase receipt supplier is missing, inactive or outside organization';
    end if;
    if not exists(select 1 from warehouses w join stores s on s.id=w.store_id where w.id=(p_order->>'warehouse_id')::uuid and s.organization_id=v_org and w.is_active and s.is_active) then
        raise exception 'purchase receipt warehouse is missing, inactive or outside organization';
    end if;
    for v_line in select value from jsonb_array_elements(p_lines) loop
        v_count:=v_count+1;
        v_product:=(v_line->>'product_id')::uuid;
        if not exists(select 1 from products where id=v_product and organization_id=v_org and is_active) then
            raise exception 'purchase receipt product is missing, inactive or outside organization';
        end if;
        if (v_line->>'quantity')::numeric<=0 or (v_line->>'unit_cost')::numeric<=0
           or (v_line->>'line_cost')::numeric<>round((v_line->>'quantity')::numeric*(v_line->>'unit_cost')::numeric,4) then
            raise exception 'purchase receipt line quantity, unit cost or line cost is invalid';
        end if;
        if exists(select 1 from jsonb_array_elements(p_lines) other where (other.value->>'product_id')::uuid=v_product and other.value<>v_line) then
            raise exception 'purchase receipt duplicate product lines are forbidden';
        end if;
        v_sum:=v_sum+(v_line->>'line_cost')::numeric;
    end loop;
    if v_sum<>(p_order->>'total_cost')::numeric then raise exception 'purchase receipt total does not equal line costs'; end if;
    if p_order->>'paid_method' not in('payable','bank') then raise exception 'purchase receipt paid method is invalid'; end if;
    insert into purchase_orders(id,organization_id,po_no,supplier_id,warehouse_id,status,currency,total_cost,paid_method,idempotency_key,request_hash)
    values((p_order->>'id')::uuid,v_org,p_order->>'po_no',(p_order->>'supplier_id')::uuid,(p_order->>'warehouse_id')::uuid,
      'pending',p_order->>'currency',(p_order->>'total_cost')::numeric,p_order->>'paid_method',p_order->>'idempotency_key',p_order->>'request_hash');
    for v_line in select value from jsonb_array_elements(p_lines) loop
        insert into purchase_order_lines(id,purchase_order_id,product_id,quantity,unit_cost,line_cost)
        values((v_line->>'id')::uuid,(p_order->>'id')::uuid,(v_line->>'product_id')::uuid,
          (v_line->>'quantity')::numeric,(v_line->>'unit_cost')::numeric,(v_line->>'line_cost')::numeric);
    end loop;
end;
$$;

create or replace function purchasing_complete_receipt(p_id uuid,p_journal_entry_id uuid) returns void language plpgsql security definer as $$
declare v_po purchase_orders; v_debit numeric; v_credit numeric; v_inventory numeric; v_funding numeric;
  v_line_count integer; v_ledger_count integer; v_line_qty numeric; v_ledger_qty numeric; v_ledger_cost numeric;
begin
    if p_journal_entry_id is null then raise exception 'purchase receipt requires non-null journal_entry_id'; end if;
    select * into v_po from purchase_orders where id=p_id for update;
    if not found then raise exception 'purchase receipt not found'; end if;
    if v_po.status<>'pending' then raise exception 'invalid purchase order state transition % to received',v_po.status; end if;
    if not exists(select 1 from journal_entries where id=p_journal_entry_id and organization_id=v_po.organization_id
      and source_type='purchase_receipt' and source_id=p_id::text) then
        raise exception 'purchase receipt journal must belong to order and organization';
    end if;
    select coalesce(sum(l.amount) filter(where l.side='debit'),0),coalesce(sum(l.amount) filter(where l.side='credit'),0),
      coalesce(sum(l.amount) filter(where l.side='debit' and a.code='1201'),0),
      coalesce(sum(l.amount) filter(where l.side='credit' and a.code=case v_po.paid_method when 'payable' then '2001' else '1002' end),0)
      into v_debit,v_credit,v_inventory,v_funding from journal_lines l join accounts a on a.id=l.account_id where l.entry_id=p_journal_entry_id;
    if v_debit<>v_credit or v_debit<>v_po.total_cost or v_inventory<>v_po.total_cost or v_funding<>v_po.total_cost then
        raise exception 'purchase receipt journal is unbalanced or does not match total cost';
    end if;
    if v_po.paid_method='payable' and not exists(select 1 from journal_lines l join accounts a on a.id=l.account_id
      where l.entry_id=p_journal_entry_id and a.code='2001' and l.side='credit' and l.amount=v_po.total_cost
        and l.party_type='supplier' and l.party_id=v_po.supplier_id and coalesce(l.party_name,'')<>'') then
        raise exception 'purchase receipt 2001 line must retain supplier sub-ledger';
    end if;
    select count(*),coalesce(sum(quantity),0) into v_line_count,v_line_qty from purchase_order_lines where purchase_order_id=p_id;
    select count(*),coalesce(sum(quantity),0),coalesce(sum(total_cost),0) into v_ledger_count,v_ledger_qty,v_ledger_cost
      from stock_ledger where organization_id=v_po.organization_id and reference_type='purchase_receipt' and reference_id=p_id and movement_type='purchase_receipt';
    if v_line_count<>v_ledger_count or v_line_qty<>v_ledger_qty or v_ledger_cost<>v_po.total_cost then
        raise exception 'purchase receipt stock ledger does not match order lines';
    end if;
    if exists(select 1 from purchase_order_lines pl where pl.purchase_order_id=p_id and not exists(
      select 1 from stock_ledger sl where sl.reference_type='purchase_receipt' and sl.reference_id=p_id
        and sl.product_id=pl.product_id and sl.quantity=pl.quantity and sl.total_cost=pl.line_cost)) then
        raise exception 'purchase receipt per-line ledger quantity or cost mismatch';
    end if;
    if exists(select 1 from purchase_order_lines pl where pl.purchase_order_id=p_id and not exists(
      select 1 from fifo_cost_layers f join stock_ledger sl on sl.id=f.source_ledger_id
        where sl.reference_type='purchase_receipt' and sl.reference_id=p_id and f.product_id=pl.product_id
          and f.original_qty=pl.quantity and f.remaining_qty=pl.quantity and f.unit_cost=pl.unit_cost and f.remaining_value=pl.line_cost)) then
        raise exception 'purchase receipt FIFO layer quantity or cost mismatch';
    end if;
    update purchase_orders set status='received',journal_entry_id=p_journal_entry_id,received_at=now() where id=p_id;
end;
$$;

create or replace function purchasing_insert_return(p_return jsonb,p_lines jsonb) returns void language plpgsql security definer as $$
declare v_return purchase_returns; v_po purchase_orders; v_line jsonb; v_original purchase_order_lines;
  v_sum numeric:=0; v_used numeric;
begin
    select * into v_po from purchase_orders where id=(p_return->>'original_po_id')::uuid and organization_id=(p_return->>'organization_id')::uuid for update;
    if not found then raise exception 'purchase return original order not found'; end if;
    if v_po.status not in('received','partially_returned') then raise exception 'purchase return requires a received order'; end if;
    if jsonb_array_length(p_lines)=0 or jsonb_array_length(p_lines)>100 then raise exception 'purchase return requires 1 to 100 lines'; end if;
    insert into purchase_returns(id,organization_id,return_no,original_po_id,status,idempotency_key,request_hash,total_cost,actor_id,occurred_at)
    values((p_return->>'id')::uuid,(p_return->>'organization_id')::uuid,p_return->>'return_no',v_po.id,'pending',
      p_return->>'idempotency_key',p_return->>'request_hash',(p_return->>'total_cost')::numeric,(p_return->>'actor_id')::uuid,now());
    for v_line in select value from jsonb_array_elements(p_lines) loop
        select * into v_original from purchase_order_lines where id=(v_line->>'original_line_id')::uuid and purchase_order_id=v_po.id for update;
        if not found then raise exception 'purchase return line does not belong to original order'; end if;
        if (v_line->>'quantity')::numeric<=0 or (v_line->>'quantity')::numeric+(v_original.returned_quantity)>v_original.quantity then
            raise exception 'purchase return quantity exceeds original receipt quantity';
        end if;
        if (v_line->>'unit_cost')::numeric<>v_original.unit_cost
           or (v_line->>'line_cost')::numeric<>round((v_line->>'quantity')::numeric*v_original.unit_cost,4) then
            raise exception 'purchase return cost must equal original receipt cost';
        end if;
        v_sum:=v_sum+(v_line->>'line_cost')::numeric;
        insert into purchase_return_lines(id,return_id,original_line_id,product_id,quantity,unit_cost,line_cost)
        values((v_line->>'id')::uuid,(p_return->>'id')::uuid,v_original.id,v_original.product_id,
          (v_line->>'quantity')::numeric,v_original.unit_cost,(v_line->>'line_cost')::numeric);
    end loop;
    if v_sum<>(p_return->>'total_cost')::numeric then raise exception 'purchase return total does not equal line costs'; end if;
end;
$$;

create or replace function purchasing_set_return_allocations(p_line_id uuid,p_allocations jsonb) returns void language plpgsql security definer as $$
begin
    if jsonb_typeof(p_allocations)<>'array' or jsonb_array_length(p_allocations)=0 then raise exception 'purchase return FIFO allocations are required'; end if;
    update purchase_return_lines set fifo_allocations=p_allocations where id=p_line_id;
    if not found then raise exception 'purchase return line not found'; end if;
end;
$$;

create or replace function purchasing_complete_return(p_id uuid,p_journal_entry_id uuid) returns void language plpgsql security definer as $$
declare v_return purchase_returns; v_po purchase_orders; v_debit numeric; v_credit numeric; v_inventory numeric; v_funding numeric;
  v_line record; v_allocation jsonb; v_alloc_qty numeric; v_layer record; v_all boolean; v_any boolean;
  v_line_count integer; v_ledger_count integer; v_line_qty numeric; v_ledger_qty numeric; v_ledger_cost numeric;
begin
    if p_journal_entry_id is null then raise exception 'purchase return requires non-null journal_entry_id'; end if;
    select * into v_return from purchase_returns where id=p_id for update;
    if not found then raise exception 'purchase return not found'; end if;
    if v_return.status<>'pending' then raise exception 'invalid purchase return state transition'; end if;
    select * into v_po from purchase_orders where id=v_return.original_po_id for update;
    if not exists(select 1 from journal_entries where id=p_journal_entry_id and organization_id=v_return.organization_id
      and source_type='purchase_return' and source_id=p_id::text) then
        raise exception 'purchase return journal must belong to return and organization';
    end if;
    select coalesce(sum(l.amount) filter(where l.side='debit'),0),coalesce(sum(l.amount) filter(where l.side='credit'),0),
      coalesce(sum(l.amount) filter(where l.side='credit' and a.code='1201'),0),
      coalesce(sum(l.amount) filter(where l.side='debit' and a.code=case v_po.paid_method when 'payable' then '2001' else '1002' end),0)
      into v_debit,v_credit,v_inventory,v_funding from journal_lines l join accounts a on a.id=l.account_id where l.entry_id=p_journal_entry_id;
    if v_debit<>v_credit or v_debit<>v_return.total_cost or v_inventory<>v_return.total_cost or v_funding<>v_return.total_cost then
        raise exception 'purchase return journal is unbalanced or does not match return cost';
    end if;
    if v_po.paid_method='payable' and not exists(select 1 from journal_lines l join accounts a on a.id=l.account_id
      where l.entry_id=p_journal_entry_id and a.code='2001' and l.side='debit' and l.amount=v_return.total_cost
        and l.party_type='supplier' and l.party_id=v_po.supplier_id and coalesce(l.party_name,'')<>'') then
        raise exception 'purchase return 2001 line must retain original supplier sub-ledger';
    end if;
    select count(*),coalesce(sum(quantity),0) into v_line_count,v_line_qty from purchase_return_lines where return_id=p_id;
    select count(*),coalesce(sum(quantity),0),coalesce(sum(total_cost),0) into v_ledger_count,v_ledger_qty,v_ledger_cost
      from stock_ledger where organization_id=v_return.organization_id and reference_type='purchase_return' and reference_id=p_id and movement_type='purchase_return';
    if v_line_count<>v_ledger_count or -v_line_qty<>v_ledger_qty or v_ledger_cost<>v_return.total_cost then
        raise exception 'purchase return aggregate stock ledger does not match return lines';
    end if;
    for v_line in select * from purchase_return_lines where return_id=p_id loop
        if not exists(select 1 from stock_ledger sl where sl.reference_type='purchase_return' and sl.reference_id=p_id
          and sl.product_id=v_line.product_id and sl.quantity=-v_line.quantity and sl.total_cost=v_line.line_cost) then
            raise exception 'purchase return per-line stock ledger quantity or cost mismatch';
        end if;
        select coalesce(sum((value->>'quantity')::numeric),0) into v_alloc_qty from jsonb_array_elements(v_line.fifo_allocations);
        if v_alloc_qty<>v_line.quantity then raise exception 'purchase return FIFO allocations do not match line quantity'; end if;
        for v_allocation in select value from jsonb_array_elements(v_line.fifo_allocations) loop
            select f.id,f.product_id,f.unit_cost,sl.reference_id into v_layer from fifo_cost_layers f join stock_ledger sl on sl.id=f.source_ledger_id
              where f.id=(v_allocation->>'layer_id')::uuid;
            if not found or v_layer.reference_id<>v_po.id or v_layer.product_id<>v_line.product_id
               or v_layer.unit_cost<>(v_allocation->>'unit_cost')::numeric then
                raise exception 'purchase return FIFO layer does not belong to original receipt';
            end if;
        end loop;
    end loop;
    update purchase_returns set status='completed',journal_entry_id=p_journal_entry_id where id=p_id;
    update purchase_order_lines pl set returned_quantity=coalesce((select sum(rl.quantity) from purchase_return_lines rl
      join purchase_returns r on r.id=rl.return_id where rl.original_line_id=pl.id and r.status='completed'),0)
      where pl.purchase_order_id=v_po.id;
    select bool_and(returned_quantity=quantity),bool_or(returned_quantity>0) into v_all,v_any from purchase_order_lines where purchase_order_id=v_po.id;
    update purchase_orders set status=case when coalesce(v_all,false) then 'returned' when coalesce(v_any,false) then 'partially_returned' else 'received' end where id=v_po.id;
end;
$$;

do $$ begin
    if not exists(select 1 from pg_roles where rolname='lt_purchasing_definer') then create role lt_purchasing_definer nologin; end if;
end $$;
do $$ begin execute format('grant usage on schema %I to lt_purchasing_definer',current_schema()); end $$;
grant select,insert,update,delete on suppliers,purchase_orders,purchase_order_lines,purchase_returns,purchase_return_lines to lt_purchasing_definer;
grant select on organizations,stores,warehouses,products,stock_ledger,fifo_cost_layers,journal_entries,journal_lines,accounts to lt_purchasing_definer;

alter function purchasing_create_supplier(jsonb) owner to lt_purchasing_definer;
alter function purchasing_update_supplier(uuid,uuid,jsonb) owner to lt_purchasing_definer;
alter function purchasing_delete_supplier(uuid,uuid) owner to lt_purchasing_definer;
alter function purchasing_insert_receipt(jsonb,jsonb) owner to lt_purchasing_definer;
alter function purchasing_complete_receipt(uuid,uuid) owner to lt_purchasing_definer;
alter function purchasing_insert_return(jsonb,jsonb) owner to lt_purchasing_definer;
alter function purchasing_set_return_allocations(uuid,jsonb) owner to lt_purchasing_definer;
alter function purchasing_complete_return(uuid,uuid) owner to lt_purchasing_definer;

revoke all on function purchasing_create_supplier(jsonb) from public;
revoke all on function purchasing_update_supplier(uuid,uuid,jsonb) from public;
revoke all on function purchasing_delete_supplier(uuid,uuid) from public;
revoke all on function purchasing_insert_receipt(jsonb,jsonb) from public;
revoke all on function purchasing_complete_receipt(uuid,uuid) from public;
revoke all on function purchasing_insert_return(jsonb,jsonb) from public;
revoke all on function purchasing_set_return_allocations(uuid,jsonb) from public;
revoke all on function purchasing_complete_return(uuid,uuid) from public;
grant execute on function purchasing_create_supplier(jsonb) to lt_purchasing_definer;
grant execute on function purchasing_update_supplier(uuid,uuid,jsonb) to lt_purchasing_definer;
grant execute on function purchasing_delete_supplier(uuid,uuid) to lt_purchasing_definer;
grant execute on function purchasing_insert_receipt(jsonb,jsonb) to lt_purchasing_definer;
grant execute on function purchasing_complete_receipt(uuid,uuid) to lt_purchasing_definer;
grant execute on function purchasing_insert_return(jsonb,jsonb) to lt_purchasing_definer;
grant execute on function purchasing_set_return_allocations(uuid,jsonb) to lt_purchasing_definer;
grant execute on function purchasing_complete_return(uuid,uuid) to lt_purchasing_definer;

do $$ begin
    if exists(select 1 from pg_roles where rolname='lt_app') then
        execute format('grant usage on schema %I to lt_app',current_schema());
        grant select on suppliers,purchase_orders,purchase_order_lines,purchase_returns,purchase_return_lines to lt_app;
        grant execute on function purchasing_create_supplier(jsonb) to lt_app;
        grant execute on function purchasing_update_supplier(uuid,uuid,jsonb) to lt_app;
        grant execute on function purchasing_delete_supplier(uuid,uuid) to lt_app;
        grant execute on function purchasing_insert_receipt(jsonb,jsonb) to lt_app;
        grant execute on function purchasing_complete_receipt(uuid,uuid) to lt_app;
        grant execute on function purchasing_insert_return(jsonb,jsonb) to lt_app;
        grant execute on function purchasing_set_return_allocations(uuid,jsonb) to lt_app;
        grant execute on function purchasing_complete_return(uuid,uuid) to lt_app;
    end if;
end $$;
