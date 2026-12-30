-- Review hardening：runtime 受控通道不再信任 caller reference；雙帳本在 COMMIT 前必須閉合。

-- M04 普通入／出／期初原本只有 UUID、沒有文件表；補上受控文件註冊，正路不必 revoke runtime。
create table inventory_movement_documents (
    id uuid primary key,
    organization_id uuid not null references organizations(id) on delete restrict,
    movement_type text not null check(movement_type in('receipt','issue','opening_balance')),
    warehouse_id uuid not null references warehouses(id) on delete restrict,
    product_id uuid not null references products(id) on delete restrict,
    quantity numeric(19,4) not null check(quantity<>0 and quantity=round(quantity,4)),
    unit_cost numeric(19,4) check(unit_cost is null or unit_cost>=0 and unit_cost=round(unit_cost,4)),
    actor_id uuid not null references users(id) on delete restrict,
    issued_by text not null default 'append_stock_ledger' check(issued_by='append_stock_ledger'),
    ledger_id uuid unique references stock_ledger(id) on delete restrict,
    created_at timestamptz not null default now()
);
create index inventory_movement_documents_context on inventory_movement_documents(organization_id,warehouse_id,product_id,created_at,id);
create trigger inventory_movement_documents_write_guard before insert or update or delete on inventory_movement_documents
for each row execute function reject_inventory_direct_write();
create trigger inventory_movement_documents_truncate_guard before truncate on inventory_movement_documents
for each statement execute function reject_inventory_truncate();

create or replace function register_inventory_movement(p_document jsonb) returns void
language plpgsql security definer as $$
declare v_type text; v_qty numeric;
begin
    v_type:=p_document->>'movement_type';
    v_qty:=(p_document->>'quantity')::numeric;
    if v_type not in('receipt','issue','opening_balance') then raise exception 'invalid inventory movement document type'; end if;
    if (v_type='issue' and v_qty>=0) or (v_type<>'issue' and v_qty<=0) then
        raise exception 'inventory movement document quantity has invalid sign';
    end if;
    if not exists(select 1 from warehouses w join stores s on s.id=w.store_id
      where w.id=(p_document->>'warehouse_id')::uuid and s.organization_id=(p_document->>'organization_id')::uuid) then
        raise exception 'inventory movement document warehouse or organization mismatch';
    end if;
    if not exists(select 1 from products where id=(p_document->>'product_id')::uuid
      and organization_id=(p_document->>'organization_id')::uuid) then
        raise exception 'inventory movement document product or organization mismatch';
    end if;
    insert into inventory_movement_documents(id,organization_id,movement_type,warehouse_id,product_id,quantity,unit_cost,actor_id)
    values((p_document->>'id')::uuid,(p_document->>'organization_id')::uuid,v_type,
      (p_document->>'warehouse_id')::uuid,(p_document->>'product_id')::uuid,v_qty,
      nullif(p_document->>'unit_cost','')::numeric,(p_document->>'actor_id')::uuid);
end;
$$;
alter function register_inventory_movement(jsonb) owner to lt_inventory_definer;
revoke all on function register_inventory_movement(jsonb) from public;
grant execute on function register_inventory_movement(jsonb) to lt_inventory_definer;
grant select,insert,update,delete on inventory_movement_documents to lt_inventory_definer;
grant select on warehouses,stores,products to lt_inventory_definer;
do $$ begin
    if exists(select 1 from pg_roles where rolname='lt_app') then
        grant select on inventory_movement_documents to lt_app;
        revoke execute on function register_inventory_movement(jsonb) from lt_app;
    end if;
end $$;

-- 只有 append_stock_ledger 內部可以簽發：引碼函式不對 runtime 開放，不得先簽單再自證。
alter function append_stock_ledger(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb) rename to append_stock_ledger_engine;
revoke all on function append_stock_ledger_engine(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb) from public;
grant execute on function append_stock_ledger_engine(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb) to lt_inventory_definer;
do $$ begin
    if exists(select 1 from pg_roles where rolname='lt_app') then
        revoke execute on function append_stock_ledger_engine(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb) from lt_app;
    end if;
end $$;

create function append_stock_ledger(
    p_organization_id uuid, p_warehouse_id uuid, p_product_id uuid,
    p_movement_type text, p_quantity numeric, p_reference_type text,
    p_reference_id uuid, p_actor_id uuid, p_layers jsonb default '[]'::jsonb
) returns table (
    sequence bigint, id uuid, organization_id uuid, warehouse_id uuid, product_id uuid,
    movement_type text, quantity numeric, unit_cost numeric, total_cost numeric,
    reference_type text, reference_id uuid, actor_id uuid, occurred_at timestamptz,
    allocations jsonb
) language plpgsql security definer as $$
declare v_reference_id uuid; v_result record;
begin
    if p_movement_type in('receipt','issue','opening_balance') then
        if p_reference_id is null or p_reference_id='00000000-0000-0000-0000-000000000000'::uuid then
            v_reference_id:=gen_random_uuid();
            perform register_inventory_movement(jsonb_build_object(
                'id',v_reference_id,'organization_id',p_organization_id,'movement_type',p_movement_type,
                'warehouse_id',p_warehouse_id,'product_id',p_product_id,'quantity',p_quantity,
                'unit_cost',case when p_movement_type='issue' then null else (p_layers->0->>'unit_cost') end,
                'actor_id',p_actor_id));
        else
            v_reference_id:=p_reference_id;
            if not exists(select 1 from inventory_movement_documents d where d.id=v_reference_id
              and d.issued_by='append_stock_ledger' and d.organization_id=p_organization_id
              and d.movement_type=p_movement_type and d.warehouse_id=p_warehouse_id and d.product_id=p_product_id) then
                raise exception 'stock ledger reference document not found or inconsistent: %',p_movement_type;
            end if;
        end if;
    else
        v_reference_id:=p_reference_id;
    end if;
    for v_result in select * from append_stock_ledger_engine(
        p_organization_id,p_warehouse_id,p_product_id,p_movement_type,p_quantity,
        p_reference_type,v_reference_id,p_actor_id,p_layers)
    loop
        if p_movement_type in('receipt','issue','opening_balance') then
            update inventory_movement_documents set ledger_id=v_result.id where inventory_movement_documents.id=v_reference_id;
        end if;
        sequence:=v_result.sequence;
        id:=v_result.id;
        organization_id:=v_result.organization_id;
        warehouse_id:=v_result.warehouse_id;
        product_id:=v_result.product_id;
        movement_type:=v_result.movement_type;
        quantity:=v_result.quantity;
        unit_cost:=v_result.unit_cost;
        total_cost:=v_result.total_cost;
        reference_type:=v_result.reference_type;
        reference_id:=v_result.reference_id;
        actor_id:=v_result.actor_id;
        occurred_at:=v_result.occurred_at;
        allocations:=v_result.allocations;
        return next;
    end loop;
end;
$$;
alter function append_stock_ledger(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb) owner to lt_inventory_definer;
revoke all on function append_stock_ledger(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb) from public;
grant execute on function append_stock_ledger(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb) to lt_inventory_definer;
do $$ begin
    if exists(select 1 from pg_roles where rolname='lt_app') then
        grant execute on function append_stock_ledger(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb) to lt_app;
    end if;
end $$;

-- 即時驗證：每條貨流必須對應同組織、同類型、同倉／商品／數量（及適用成本）的真文件。
create or replace function inventory_validate_ledger_reference() returns trigger language plpgsql as $$
begin
    if new.movement_type in('receipt','issue','opening_balance') then
        if new.reference_type<>(case new.movement_type when 'receipt' then 'inventory_receipt' when 'issue' then 'inventory_issue' else 'opening_balance' end)
           or not exists(select 1 from inventory_movement_documents d
             where d.id=new.reference_id and d.organization_id=new.organization_id and d.movement_type=new.movement_type
               and d.issued_by='append_stock_ledger' and d.warehouse_id=new.warehouse_id and d.product_id=new.product_id and d.quantity=new.quantity
               and (new.movement_type='issue' or new.total_cost=round(d.quantity*d.unit_cost,4))) then
            raise exception 'stock ledger reference document not found or inconsistent: %',new.movement_type;
        end if;
    elsif new.movement_type in('transfer_out','transfer_in') then
        if new.reference_type<>'stock_transfer' or not exists(select 1 from stock_transfers t
          where t.id=new.reference_id and t.organization_id=new.organization_id and t.status in('draft','completed')
            and ((new.movement_type='transfer_out' and t.source_warehouse_id=new.warehouse_id)
              or (new.movement_type='transfer_in' and t.destination_warehouse_id=new.warehouse_id))
            and exists(select 1 from stock_transfer_lines l where l.transfer_id=t.id and l.product_id=new.product_id and l.quantity=-new.quantity*(case when new.quantity<0 then 1 else -1 end))) then
            raise exception 'stock ledger reference document not found or inconsistent: %',new.movement_type;
        end if;
    elsif new.movement_type='count_adjustment' then
        if new.reference_type<>'stock_take' or not exists(select 1 from stock_takes t
          where t.id=new.reference_id and t.organization_id=new.organization_id and t.warehouse_id=new.warehouse_id and t.status in('submitted','approved')
            and exists(select 1 from stock_take_lines l where l.stock_take_id=t.id and l.product_id=new.product_id
              and round(l.actual_quantity-l.book_quantity,4)=new.quantity)) then
            raise exception 'stock ledger reference document not found or inconsistent: %',new.movement_type;
        end if;
    elsif new.movement_type='purchase_receipt' then
        if new.reference_type<>'purchase_receipt' or not exists(select 1 from purchase_orders o
          where o.id=new.reference_id and o.organization_id=new.organization_id and o.warehouse_id=new.warehouse_id
            and o.status in('pending','received','partially_returned','returned')
            and exists(select 1 from purchase_order_lines l where l.purchase_order_id=o.id and l.product_id=new.product_id
              and l.quantity=new.quantity and l.line_cost=new.total_cost)) then
            raise exception 'stock ledger reference document not found or inconsistent: %',new.movement_type;
        end if;
    elsif new.movement_type='purchase_return' then
        if new.reference_type<>'purchase_return' or not exists(select 1 from purchase_returns r
          where r.id=new.reference_id and r.organization_id=new.organization_id and r.status in('pending','completed')
            and exists(select 1 from purchase_return_lines l where l.return_id=r.id and l.product_id=new.product_id
              and l.quantity=-new.quantity and l.line_cost=new.total_cost)) then
            raise exception 'purchase return reference document not found or inconsistent';
        end if;
    elsif new.movement_type='pos_sale' then
        if new.reference_type<>'pos_sale' or not exists(select 1 from sales_orders o
          where o.id=new.reference_id and o.organization_id=new.organization_id and o.warehouse_id=new.warehouse_id
            and o.status in('pending','completed','partially_refunded','refunded')
            and exists(select 1 from sales_order_lines l where l.order_id=o.id and l.product_id=new.product_id and l.quantity=-new.quantity)) then
            raise exception 'stock ledger reference document not found or inconsistent: %',new.movement_type;
        end if;
    elsif new.movement_type='pos_return' then
        if new.reference_type<>'pos_return' or not exists(select 1 from sales_returns r
          where r.id=new.reference_id and r.organization_id=new.organization_id and r.status='completed'
            and exists(select 1 from sales_return_lines l where l.return_id=r.id and l.product_id=new.product_id
              and l.quantity=new.quantity and l.cogs_amount=new.total_cost)) then
            raise exception 'stock ledger reference document not found or inconsistent: %',new.movement_type;
        end if;
    end if;
    return new;
end;
$$;
grant select on purchase_orders,purchase_order_lines,purchase_returns,purchase_return_lines,
  sales_orders,sales_order_lines,sales_returns,sales_return_lines,journal_entries to lt_inventory_definer;
grant select on purchase_orders,purchase_order_lines,purchase_returns,purchase_return_lines,
  sales_orders,sales_order_lines,sales_returns,sales_return_lines to lt_accounting_definer;
create trigger stock_ledger_reference_guard before insert on stock_ledger
for each row execute function inventory_validate_ledger_reference();

-- COMMIT 前閉合：pending 文件不能成為逃避 M05／完成狀態的通道。
create or replace function inventory_assert_ledger_document_at_commit() returns trigger language plpgsql as $$
declare v_journal uuid; v_ok boolean:=false;
begin
    if new.movement_type='purchase_receipt' then
        select o.journal_entry_id into v_journal from purchase_orders o where o.id=new.reference_id and o.organization_id=new.organization_id
          and o.status in('received','partially_returned','returned');
        v_ok:=v_journal is not null and exists(select 1 from journal_entries j where j.id=v_journal and j.organization_id=new.organization_id
          and j.source_type='purchase_receipt' and j.source_id=new.reference_id::text);
    elsif new.movement_type='purchase_return' then
        select r.journal_entry_id into v_journal from purchase_returns r where r.id=new.reference_id and r.organization_id=new.organization_id and r.status='completed';
        v_ok:=v_journal is not null and exists(select 1 from journal_entries j where j.id=v_journal and j.organization_id=new.organization_id
          and j.source_type='purchase_return' and j.source_id=new.reference_id::text);
    elsif new.movement_type='pos_sale' then
        select o.journal_entry_id into v_journal from sales_orders o where o.id=new.reference_id and o.organization_id=new.organization_id
          and o.status in('completed','partially_refunded','refunded');
        v_ok:=v_journal is not null and exists(select 1 from journal_entries j where j.id=v_journal and j.organization_id=new.organization_id
          and j.source_type='pos_sale' and j.source_id=new.reference_id::text);
    elsif new.movement_type='pos_return' then
        select r.journal_entry_id into v_journal from sales_returns r where r.id=new.reference_id and r.organization_id=new.organization_id and r.status='completed';
        v_ok:=v_journal is not null and exists(select 1 from journal_entries j where j.id=v_journal and j.organization_id=new.organization_id
          and j.source_type='pos_return' and j.source_id=new.reference_id::text);
    elsif new.movement_type in('receipt','issue','opening_balance') then
        v_ok:=exists(select 1 from inventory_movement_documents d where d.id=new.reference_id
          and d.organization_id=new.organization_id and d.movement_type=new.movement_type
          and d.issued_by='append_stock_ledger' and d.ledger_id=new.id);
    else
        v_ok:=true;
    end if;
    if not v_ok then raise exception 'stock ledger reference document is not completed with a matching journal or internal movement marker: %',new.movement_type; end if;
    return new;
end;
$$;
create constraint trigger stock_ledger_document_commit_guard after insert on stock_ledger
deferrable initially deferred for each row execute function inventory_assert_ledger_document_at_commit();

-- Journal 兩側同樣處理：假 source 即時拒絕；真 pending 文件但未連結也在 COMMIT 拒絕。
create or replace function accounting_validate_journal_source() returns trigger language plpgsql as $$
begin
    if new.source_type in('purchase_receipt','purchase_return','pos_sale','pos_return') then
        if new.source_id is null or new.source_id!~*'^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' then
            raise exception 'journal source reference document id is required: %',new.source_type;
        end if;
        if (new.source_type='purchase_receipt' and not exists(select 1 from purchase_orders where id=new.source_id::uuid and organization_id=new.organization_id))
           or (new.source_type='purchase_return' and not exists(select 1 from purchase_returns where id=new.source_id::uuid and organization_id=new.organization_id))
           or (new.source_type='pos_sale' and not exists(select 1 from sales_orders where id=new.source_id::uuid and organization_id=new.organization_id))
           or (new.source_type='pos_return' and not exists(select 1 from sales_returns where id=new.source_id::uuid and organization_id=new.organization_id)) then
            raise exception 'journal source reference document not found or inconsistent: %',new.source_type;
        end if;
    end if;
    return new;
end;
$$;
create trigger journal_entries_source_reference_guard before insert on journal_entries
for each row execute function accounting_validate_journal_source();

create or replace function accounting_assert_journal_document_at_commit() returns trigger language plpgsql as $$
declare v_ok boolean:=true;
begin
    if new.source_type='purchase_receipt' then
        v_ok:=exists(select 1 from purchase_orders o where o.id=new.source_id::uuid and o.organization_id=new.organization_id and o.journal_entry_id=new.id);
    elsif new.source_type='purchase_return' then
        v_ok:=exists(select 1 from purchase_returns r where r.id=new.source_id::uuid and r.organization_id=new.organization_id and r.journal_entry_id=new.id);
    elsif new.source_type='pos_sale' then
        v_ok:=exists(select 1 from sales_orders o where o.id=new.source_id::uuid and o.organization_id=new.organization_id and o.journal_entry_id=new.id);
    elsif new.source_type='pos_return' then
        v_ok:=exists(select 1 from sales_returns r where r.id=new.source_id::uuid and r.organization_id=new.organization_id and r.journal_entry_id=new.id);
    end if;
    if not v_ok then raise exception 'journal source document does not link this journal: %',new.source_type; end if;
    return new;
end;
$$;
create constraint trigger journal_entries_document_commit_guard after insert on journal_entries
deferrable initially deferred for each row execute function accounting_assert_journal_document_at_commit();

-- F-MED-1：已完成退貨配置不可變；新函式強制 org＋pending，舊 signature 不再開放 runtime。
create or replace function purchasing_guard_return_line_update() returns trigger language plpgsql as $$
begin
    perform purchasing_assert_controlled_write();
    if new.return_id is distinct from old.return_id or new.original_line_id is distinct from old.original_line_id
       or new.product_id is distinct from old.product_id or new.quantity is distinct from old.quantity
       or new.unit_cost is distinct from old.unit_cost or new.line_cost is distinct from old.line_cost then
        raise exception 'purchase return line amounts are immutable';
    end if;
    if new.fifo_allocations is distinct from old.fifo_allocations
       and exists(select 1 from purchase_returns r where r.id=old.return_id and r.status='completed') then
        raise exception 'completed purchase return FIFO allocations are immutable';
    end if;
    return new;
end;
$$;

create or replace function purchasing_set_return_allocations(p_organization_id uuid,p_line_id uuid,p_allocations jsonb) returns void
language plpgsql security definer as $$
declare v_org uuid; v_status text;
begin
    if jsonb_typeof(p_allocations)<>'array' or jsonb_array_length(p_allocations)=0 then raise exception 'purchase return FIFO allocations are required'; end if;
    select r.organization_id,r.status into v_org,v_status from purchase_returns r
      join purchase_return_lines rl on rl.return_id=r.id where rl.id=p_line_id for update of r;
    if not found or v_org<>p_organization_id then raise exception 'purchase return line organization mismatch'; end if;
    if v_status<>'pending' then raise exception 'completed purchase return FIFO allocations are immutable'; end if;
    update purchase_return_lines set fifo_allocations=p_allocations where id=p_line_id;
end;
$$;
alter function purchasing_set_return_allocations(uuid,uuid,jsonb) owner to lt_purchasing_definer;
revoke all on function purchasing_set_return_allocations(uuid,uuid,jsonb) from public;
grant execute on function purchasing_set_return_allocations(uuid,uuid,jsonb) to lt_purchasing_definer;
revoke execute on function purchasing_set_return_allocations(uuid,jsonb) from public;
do $$ begin
    if exists(select 1 from pg_roles where rolname='lt_app') then
        revoke execute on function purchasing_set_return_allocations(uuid,jsonb) from lt_app;
        grant execute on function purchasing_set_return_allocations(uuid,uuid,jsonb) to lt_app;
    end if;
end $$;

-- 分數退貨以「層現值差額」為成本，令 remaining_value 永遠等於 round(remaining_qty*unit_cost,4)。
alter table purchase_return_lines drop constraint if exists purchase_return_lines_line_cost_check;
alter table purchase_return_lines drop constraint if exists purchase_return_lines_check;
alter table purchase_return_lines add constraint purchase_return_lines_line_cost_check
  check(line_cost>0 and line_cost=round(line_cost,4));

create or replace function append_purchase_return(
    p_organization_id uuid,p_warehouse_id uuid,p_product_id uuid,p_original_po_id uuid,
    p_quantity numeric,p_reference_id uuid,p_actor_id uuid,p_layers jsonb
) returns table(id uuid,total_cost numeric,allocations jsonb)
language plpgsql security definer as $$
declare
    v_ledger stock_ledger;
    v_layer_input jsonb;
    v_source fifo_cost_layers;
    v_balance numeric;
    v_outstanding numeric;
    v_qty numeric;
    v_qty_sum numeric:=0;
    v_cost numeric;
    v_total numeric:=0;
    v_store_id uuid;
    v_allow_negative boolean;
    v_allocations jsonb:='[]'::jsonb;
begin
    if p_quantity>=0 then raise exception 'purchase return quantity must be negative'; end if;
    if jsonb_typeof(p_layers)<>'array' or jsonb_array_length(p_layers)=0 then
        raise exception 'purchase return requires original FIFO layer allocations';
    end if;
    select w.store_id,w.allow_negative_stock into v_store_id,v_allow_negative from warehouses w where w.id=p_warehouse_id;
    if not found then raise exception 'warehouse not found'; end if;
    select b.quantity into v_balance from warehouse_stock_balances b where b.warehouse_id=p_warehouse_id and b.product_id=p_product_id for update;
    v_balance:=coalesce(v_balance,0);
    if v_balance+p_quantity<0 and not v_allow_negative then raise exception 'insufficient stock: negative inventory is forbidden'; end if;
    v_outstanding:=-p_quantity;
    for v_layer_input in select value from jsonb_array_elements(p_layers) loop
        v_qty:=(v_layer_input->>'quantity')::numeric;
        if v_qty<=0 then raise exception 'purchase return FIFO quantity must be positive'; end if;
        select f.* into v_source from fifo_cost_layers f join stock_ledger sl on sl.id=f.source_ledger_id
          where f.id=(v_layer_input->>'layer_id')::uuid and f.organization_id=p_organization_id
            and f.warehouse_id=p_warehouse_id and f.product_id=p_product_id and f.layer_type='normal'
            and sl.reference_type='purchase_receipt' and sl.reference_id=p_original_po_id for update of f;
        if not found then raise exception 'purchase return FIFO layer does not belong to original receipt'; end if;
        if v_qty>v_source.remaining_qty then raise exception 'purchase return exceeds original FIFO layer remaining quantity'; end if;
        v_cost:=v_source.remaining_value-round((v_source.remaining_qty-v_qty)*v_source.unit_cost,4);
        v_qty_sum:=v_qty_sum+v_qty;
        v_total:=v_total+v_cost;
        update fifo_cost_layers f set remaining_qty=f.remaining_qty-v_qty,
          remaining_value=round((f.remaining_qty-v_qty)*f.unit_cost,4) where f.id=v_source.id;
        v_allocations:=v_allocations||jsonb_build_object('layer_id',v_source.id,'quantity',v_qty::text,
          'unit_cost',v_source.unit_cost::text,'cost',v_cost::text,'received_at',v_source.received_at);
    end loop;
    if v_qty_sum<>v_outstanding then raise exception 'purchase return FIFO quantities must equal ledger quantity'; end if;
    insert into stock_ledger(id,organization_id,warehouse_id,product_id,movement_type,quantity,unit_cost,total_cost,reference_type,reference_id,actor_id)
    values(gen_random_uuid(),p_organization_id,p_warehouse_id,p_product_id,'purchase_return',p_quantity,
      v_total/abs(p_quantity),v_total,'purchase_return',p_reference_id,p_actor_id) returning * into v_ledger;
    insert into outbox_events(event_id,event_type,schema_version,occurred_at,store_id,actor_id,payload)
    values(gen_random_uuid(),'stock.ledger.created','1.0',v_ledger.occurred_at,v_store_id,p_actor_id,to_jsonb(v_ledger));
    if v_balance+p_quantity<0 then
        insert into outbox_events(event_id,event_type,schema_version,occurred_at,store_id,actor_id,payload)
        values(gen_random_uuid(),'stock.negative_alert','1.0',v_ledger.occurred_at,v_store_id,p_actor_id,
          jsonb_build_object('warehouse_id',p_warehouse_id,'product_id',p_product_id,'balance',v_balance+p_quantity,'ledger_id',v_ledger.id));
    end if;
    return query select v_ledger.id,v_total,v_allocations;
end;
$$;
alter function append_purchase_return(uuid,uuid,uuid,uuid,numeric,uuid,uuid,jsonb) owner to lt_inventory_definer;
revoke all on function append_purchase_return(uuid,uuid,uuid,uuid,numeric,uuid,uuid,jsonb) from public;
grant execute on function append_purchase_return(uuid,uuid,uuid,uuid,numeric,uuid,uuid,jsonb) to lt_inventory_definer;
do $$ begin
    if exists(select 1 from pg_roles where rolname='lt_app') then
        grant execute on function append_purchase_return(uuid,uuid,uuid,uuid,numeric,uuid,uuid,jsonb) to lt_app;
    end if;
end $$;

-- DB 自身驗證退貨行 allocations 與現值差額，caller 不能自報一個不同 line_cost。
grant update on fifo_cost_layers to lt_purchasing_definer;
create or replace function purchasing_insert_return(p_return jsonb,p_lines jsonb) returns void language plpgsql security definer as $$
declare v_po purchase_orders; v_line jsonb; v_original purchase_order_lines;
  v_allocation jsonb; v_layer record; v_sum numeric:=0; v_alloc_sum numeric; v_alloc_qty numeric; v_cost numeric;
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
        if (v_line->>'unit_cost')::numeric<>v_original.unit_cost then raise exception 'purchase return cost must equal original receipt cost'; end if;
        v_alloc_sum:=0; v_alloc_qty:=0;
        if jsonb_typeof(v_line->'fifo_allocations')<>'array' or jsonb_array_length(v_line->'fifo_allocations')=0 then
            raise exception 'purchase return FIFO allocations are required';
        end if;
        for v_allocation in select value from jsonb_array_elements(v_line->'fifo_allocations') loop
            select f.remaining_qty,f.remaining_value,f.unit_cost,f.product_id,sl.reference_id into v_layer
              from fifo_cost_layers f join stock_ledger sl on sl.id=f.source_ledger_id
              where f.id=(v_allocation->>'layer_id')::uuid and sl.reference_type='purchase_receipt' for share of f;
            if not found or v_layer.reference_id<>v_po.id or v_layer.product_id<>v_original.product_id
               or v_layer.unit_cost<>(v_allocation->>'unit_cost')::numeric then
                raise exception 'purchase return FIFO layer does not belong to original receipt';
            end if;
            if (v_allocation->>'quantity')::numeric<=0 or (v_allocation->>'quantity')::numeric>v_layer.remaining_qty then
                raise exception 'purchase return exceeds original FIFO layer remaining quantity';
            end if;
            v_cost:=v_layer.remaining_value-round((v_layer.remaining_qty-(v_allocation->>'quantity')::numeric)*v_layer.unit_cost,4);
            if v_cost<>(v_allocation->>'cost')::numeric then raise exception 'purchase return allocation cost does not match FIFO valuation delta'; end if;
            v_alloc_sum:=v_alloc_sum+v_cost;
            v_alloc_qty:=v_alloc_qty+(v_allocation->>'quantity')::numeric;
        end loop;
        if v_alloc_qty<>(v_line->>'quantity')::numeric or v_alloc_sum<>(v_line->>'line_cost')::numeric then
            raise exception 'purchase return total does not match FIFO allocation costs';
        end if;
        v_sum:=v_sum+v_alloc_sum;
        insert into purchase_return_lines(id,return_id,original_line_id,product_id,quantity,unit_cost,line_cost,fifo_allocations)
        values((v_line->>'id')::uuid,(p_return->>'id')::uuid,v_original.id,v_original.product_id,
          (v_line->>'quantity')::numeric,v_original.unit_cost,v_alloc_sum,v_line->'fifo_allocations');
    end loop;
    if v_sum<>(p_return->>'total_cost')::numeric then raise exception 'purchase return total does not equal line costs'; end if;
end;
$$;
alter function purchasing_insert_return(jsonb,jsonb) owner to lt_purchasing_definer;
revoke all on function purchasing_insert_return(jsonb,jsonb) from public;
grant execute on function purchasing_insert_return(jsonb,jsonb) to lt_purchasing_definer;
do $$ begin
    if exists(select 1 from pg_roles where rolname='lt_app') then
        grant execute on function purchasing_insert_return(jsonb,jsonb) to lt_app;
    end if;
end $$;

-- 同類掃描收口：POS 退貨單與原銷售單必須同組織，不得只靠 FK。
create or replace function pos_insert_sales_return(p_return jsonb) returns void
language plpgsql security definer as $$
declare v_order_org uuid;
begin
    select organization_id into v_order_org from sales_orders where id=(p_return->>'original_order_id')::uuid for update;
    if not found or v_order_org<>(p_return->>'organization_id')::uuid then
        raise exception 'POS return original order organization mismatch';
    end if;
    insert into sales_returns(id,organization_id,return_no,original_order_id,status,idempotency_key,
        request_hash,refund_amount,cogs_amount,actor_id,occurred_at)
    values((p_return->>'id')::uuid,(p_return->>'organization_id')::uuid,p_return->>'return_no',
        (p_return->>'original_order_id')::uuid,'completed',p_return->>'idempotency_key',p_return->>'request_hash',
        (p_return->>'refund_amount')::numeric,(p_return->>'cogs_amount')::numeric,
        (p_return->>'actor_id')::uuid,coalesce((p_return->>'occurred_at')::timestamptz,now()));
end;
$$;

create or replace function pos_guard_return_quantity() returns trigger language plpgsql as $$
declare v_order uuid; v_product uuid; v_limit numeric; v_return_order uuid; v_used numeric;
  v_order_org uuid; v_return_org uuid;
begin
    select l.order_id,l.product_id,l.quantity,o.organization_id into v_order,v_product,v_limit,v_order_org
      from sales_order_lines l join sales_orders o on o.id=l.order_id where l.id=new.original_line_id for update of l;
    if not found then raise exception 'refund original line not found'; end if;
    select r.original_order_id,r.organization_id into v_return_order,v_return_org from sales_returns r where r.id=new.return_id;
    if v_return_order is distinct from v_order or v_product is distinct from new.product_id then
        raise exception 'refund line does not belong to original order';
    end if;
    if v_return_org is distinct from v_order_org then raise exception 'POS return original order organization mismatch'; end if;
    select coalesce(sum(rl.quantity),0) into v_used from sales_return_lines rl
      join sales_returns r on r.id=rl.return_id
      where rl.original_line_id=new.original_line_id and rl.id<>new.id;
    if v_used+new.quantity>v_limit then raise exception 'refund quantity exceeds original order quantity'; end if;
    perform pos_assert_controlled_write('return');
    return new;
end;
$$;
