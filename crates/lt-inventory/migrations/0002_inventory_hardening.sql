-- M04 hardening：無 GUC 後門；只有 SECURITY DEFINER 函式可寫帳本、FIFO 與單據狀態。

do $$
begin
    if not exists (select 1 from pg_roles where rolname = 'lt_inventory_definer') then
        create role lt_inventory_definer nologin;
    end if;
end;
$$;

revoke insert, update, delete, truncate on stock_ledger, warehouse_stock_balances, fifo_cost_layers from public;
revoke insert, update, delete, truncate on stock_transfers, stock_transfer_lines, stock_takes, stock_take_lines from public;

create or replace function reject_inventory_direct_write() returns trigger language plpgsql as $$
begin
    if current_user <> 'lt_inventory_definer' then
        raise exception 'direct inventory writes are forbidden; use the SECURITY DEFINER inventory functions';
    end if;
    return case when tg_op = 'DELETE' then old else new end;
end;
$$;

create or replace function reject_inventory_status_write() returns trigger language plpgsql as $$
begin
    if current_user <> 'lt_inventory_definer' then
        raise exception 'document status is controlled by the SECURITY DEFINER state machine functions';
    end if;
    return case when tg_op = 'DELETE' then old else new end;
end;
$$;

create or replace function reject_inventory_truncate() returns trigger language plpgsql as $$
begin
    raise exception 'TRUNCATE is forbidden on inventory ledger tables';
end;
$$;

create or replace function reject_direct_balance_mutation() returns trigger language plpgsql as $$
begin
    if current_user <> 'lt_inventory_definer' then
        raise exception 'warehouse stock balances require the SECURITY DEFINER stock ledger function';
    end if;
    return case when tg_op = 'DELETE' then old else new end;
end;
$$;

create or replace function apply_stock_ledger_to_balance() returns trigger language plpgsql as $$
begin
    insert into warehouse_stock_balances (organization_id, warehouse_id, product_id, quantity, updated_at)
    values (new.organization_id, new.warehouse_id, new.product_id, new.quantity, new.occurred_at)
    on conflict (warehouse_id, product_id) do update
    set quantity = warehouse_stock_balances.quantity + excluded.quantity,
        updated_at = excluded.updated_at;
    return new;
end;
$$;

create trigger stock_ledger_insert_channel
before insert on stock_ledger for each row execute function reject_inventory_direct_write();
create trigger fifo_cost_layers_write_channel
before insert or update or delete on fifo_cost_layers for each row execute function reject_inventory_direct_write();
create trigger stock_transfers_state_channel
before update or delete on stock_transfers for each row execute function reject_inventory_status_write();
create trigger stock_takes_state_channel
before update or delete on stock_takes for each row execute function reject_inventory_status_write();
create trigger stock_transfer_lines_mutation_guard
before update or delete on stock_transfer_lines for each row execute function reject_inventory_status_write();
create trigger stock_take_lines_mutation_guard
before update or delete on stock_take_lines for each row execute function reject_inventory_status_write();

create trigger stock_ledger_no_truncate before truncate on stock_ledger for each statement execute function reject_inventory_truncate();
create trigger warehouse_stock_balances_no_truncate before truncate on warehouse_stock_balances for each statement execute function reject_inventory_truncate();
create trigger fifo_cost_layers_no_truncate before truncate on fifo_cost_layers for each statement execute function reject_inventory_truncate();
create trigger stock_transfers_no_truncate before truncate on stock_transfers for each statement execute function reject_inventory_truncate();
create trigger stock_takes_no_truncate before truncate on stock_takes for each statement execute function reject_inventory_truncate();

alter table fifo_cost_layers add column layer_type text not null default 'normal';
alter table fifo_cost_layers add column remaining_value numeric(19,4) not null default 0;
update fifo_cost_layers set remaining_value = round(remaining_qty * unit_cost, 4);
alter table fifo_cost_layers drop constraint if exists fifo_cost_layers_remaining_qty_check;
alter table fifo_cost_layers drop constraint if exists fifo_cost_layers_check;
alter table fifo_cost_layers drop constraint if exists fifo_cost_layers_original_qty_check;
alter table fifo_cost_layers add constraint fifo_cost_layers_shape_check check (
    (layer_type = 'normal' and original_qty > 0 and remaining_qty >= 0 and remaining_qty <= original_qty)
    or (layer_type = 'deficit' and original_qty = 0 and remaining_qty <= 0)
);
alter table fifo_cost_layers add constraint fifo_cost_layers_type_check check (layer_type in ('normal', 'deficit'));

grant usage on schema public to lt_inventory_definer;
do $$
begin
    execute format('grant usage on schema %I to lt_inventory_definer', current_schema());
end;
$$;
grant select, insert, update, delete on stock_ledger, warehouse_stock_balances, fifo_cost_layers to lt_inventory_definer;
grant select, insert, update, delete on stock_transfers, stock_transfer_lines, stock_takes, stock_take_lines to lt_inventory_definer;
grant select on warehouses to lt_inventory_definer;
grant insert on outbox_events to lt_inventory_definer;

create or replace function append_stock_ledger(
    p_organization_id uuid,
    p_warehouse_id uuid,
    p_product_id uuid,
    p_movement_type text,
    p_quantity numeric,
    p_reference_type text,
    p_reference_id uuid,
    p_actor_id uuid,
    p_layers jsonb default '[]'::jsonb
) returns table (
    sequence bigint, id uuid, organization_id uuid, warehouse_id uuid, product_id uuid,
    movement_type text, quantity numeric, unit_cost numeric, total_cost numeric,
    reference_type text, reference_id uuid, actor_id uuid, occurred_at timestamptz,
    allocations jsonb
) language plpgsql security definer as $$
declare
    v_ledger stock_ledger;
    v_layer record;
    v_balance numeric;
    v_outstanding numeric;
    v_qty numeric;
    v_qty_sum numeric := 0;
    v_cost numeric;
    v_total numeric := 0;
    v_last_cost numeric;
    v_store_id uuid;
    v_allow_negative boolean;
    v_allocations jsonb := '[]'::jsonb;
    v_received_at timestamptz;
begin
    if p_quantity = 0 then
        raise exception 'stock ledger quantity must be non-zero';
    end if;
    if p_movement_type in ('issue', 'transfer_out', 'purchase_return') and p_quantity >= 0 then
        raise exception 'outbound movement quantity must be negative';
    end if;
    if p_movement_type in ('receipt', 'transfer_in', 'opening_balance', 'purchase_receipt') and p_quantity <= 0 then
        raise exception 'inbound movement quantity must be positive';
    end if;
    if p_movement_type not in ('receipt','issue','transfer_out','transfer_in','count_adjustment','opening_balance','purchase_receipt','purchase_return') then
        raise exception 'unknown stock movement type';
    end if;

    select w.store_id, w.allow_negative_stock into v_store_id, v_allow_negative from warehouses w where w.id = p_warehouse_id;
    if not found then
        raise exception 'warehouse not found';
    end if;
    select b.quantity into v_balance from warehouse_stock_balances b
        where b.warehouse_id = p_warehouse_id and b.product_id = p_product_id;
    v_balance := coalesce(v_balance, 0);
    if v_balance + p_quantity < 0 and not v_allow_negative then
        raise exception 'insufficient stock: negative inventory is forbidden';
    end if;

    if p_quantity < 0 then
        v_outstanding := -p_quantity;
        select f.unit_cost into v_last_cost from fifo_cost_layers f
            where f.organization_id = p_organization_id and f.warehouse_id = p_warehouse_id and f.product_id = p_product_id
            order by f.received_at desc, f.sequence desc limit 1;
        v_last_cost := coalesce(v_last_cost, 0);
        for v_layer in
            select f.id, f.remaining_qty, f.unit_cost, f.received_at from fifo_cost_layers f
            where f.organization_id = p_organization_id and f.warehouse_id = p_warehouse_id and f.product_id = p_product_id
              and f.layer_type = 'normal' and f.remaining_qty > 0
            order by f.received_at, f.sequence, f.id for update
        loop
            exit when v_outstanding = 0;
            v_qty := least(v_outstanding, v_layer.remaining_qty);
            v_cost := round(v_qty * v_layer.unit_cost, 4);
            update fifo_cost_layers f set remaining_qty = f.remaining_qty - v_qty,
                remaining_value = f.remaining_value - v_cost where f.id = v_layer.id;
            v_total := v_total + v_cost;
            v_allocations := v_allocations || jsonb_build_object(
                'quantity', v_qty::text, 'unit_cost', v_layer.unit_cost::text,
                'cost', v_cost::text, 'received_at', v_layer.received_at);
            v_outstanding := v_outstanding - v_qty;
        end loop;
        if v_outstanding > 0 then
            v_cost := round(v_outstanding * v_last_cost, 4);
            v_total := v_total + v_cost;
            v_allocations := v_allocations || jsonb_build_object(
                'quantity', v_outstanding::text, 'unit_cost', v_last_cost::text,
                'cost', v_cost::text, 'received_at', now());
        end if;
    else
        if jsonb_array_length(p_layers) = 0 then
            raise exception 'positive stock movement requires FIFO layer data';
        end if;
        for v_layer in select value as layer_data from jsonb_array_elements(p_layers)
        loop
            v_qty := (v_layer.layer_data->>'quantity')::numeric;
            if v_qty <= 0 then
                raise exception 'FIFO layer quantity must be positive';
            end if;
            v_qty_sum := v_qty_sum + v_qty;
            v_cost := coalesce((v_layer.layer_data->>'cost')::numeric,
                round(v_qty * (v_layer.layer_data->>'unit_cost')::numeric, 4));
            v_total := v_total + v_cost;
        end loop;
        if v_qty_sum <> p_quantity then
            raise exception 'FIFO layer quantities must equal the ledger quantity';
        end if;
    end if;

    insert into stock_ledger (
        id, organization_id, warehouse_id, product_id, movement_type, quantity,
        unit_cost, total_cost, reference_type, reference_id, actor_id)
    values (
        gen_random_uuid(), p_organization_id, p_warehouse_id, p_product_id, p_movement_type, p_quantity,
        v_total / abs(p_quantity), v_total,
        p_reference_type, p_reference_id, p_actor_id)
    returning * into v_ledger;

    if p_quantity < 0 then
        if v_outstanding > 0 then
            insert into fifo_cost_layers (
                id, organization_id, warehouse_id, product_id, source_ledger_id,
                original_qty, remaining_qty, remaining_value, unit_cost, received_at, layer_type)
            values (
                gen_random_uuid(), p_organization_id, p_warehouse_id, p_product_id, v_ledger.id,
                0, -v_outstanding, -round(v_outstanding * v_last_cost, 4), v_last_cost, v_ledger.occurred_at, 'deficit');
        end if;
    else
        for v_layer in select value as layer_data from jsonb_array_elements(p_layers)
        loop
            v_qty := (v_layer.layer_data->>'quantity')::numeric;
            if v_qty <= 0 then
                raise exception 'FIFO layer quantity must be positive';
            end if;
            v_qty_sum := v_qty_sum + v_qty;
            v_cost := coalesce((v_layer.layer_data->>'cost')::numeric,
                round(v_qty * (v_layer.layer_data->>'unit_cost')::numeric, 4));
            v_received_at := coalesce((v_layer.layer_data->>'received_at')::timestamptz, v_ledger.occurred_at);
            insert into fifo_cost_layers (
                id, organization_id, warehouse_id, product_id, source_ledger_id,
                original_qty, remaining_qty, remaining_value, unit_cost, received_at, layer_type)
            values (
                gen_random_uuid(), p_organization_id, p_warehouse_id, p_product_id, v_ledger.id,
                v_qty, v_qty, v_cost, (v_layer.layer_data->>'unit_cost')::numeric, v_received_at, 'normal');
            v_allocations := v_allocations || jsonb_build_object(
                'quantity', v_qty::text, 'unit_cost', v_layer.layer_data->>'unit_cost',
                'cost', v_cost::text, 'received_at', v_received_at);
        end loop;
    end if;

    insert into outbox_events (event_id, event_type, schema_version, occurred_at, store_id, actor_id, payload)
    values (gen_random_uuid(), 'stock.ledger.created', '1.0', v_ledger.occurred_at, v_store_id, p_actor_id, to_jsonb(v_ledger));
    if v_balance + p_quantity < 0 then
        insert into outbox_events (event_id, event_type, schema_version, occurred_at, store_id, actor_id, payload)
        values (gen_random_uuid(), 'stock.negative_alert', '1.0', v_ledger.occurred_at, v_store_id, p_actor_id,
            jsonb_build_object('warehouse_id', p_warehouse_id, 'product_id', p_product_id,
                'balance', v_balance + p_quantity, 'ledger_id', v_ledger.id));
    end if;
    return query select v_ledger.sequence, v_ledger.id, v_ledger.organization_id, v_ledger.warehouse_id,
        v_ledger.product_id, v_ledger.movement_type, v_ledger.quantity, v_ledger.unit_cost, v_ledger.total_cost,
        v_ledger.reference_type, v_ledger.reference_id, v_ledger.actor_id, v_ledger.occurred_at, v_allocations;
end;
$$;

create or replace function set_stock_transfer_status(p_id uuid, p_status text) returns void
language plpgsql security definer as $$
declare v_current text;
begin
    select status into v_current from stock_transfers where id = p_id for update;
    if not found then raise exception 'stock transfer not found'; end if;
    if not ((v_current = 'draft' and p_status in ('completed','cancelled'))) then
        raise exception 'invalid stock transfer state machine transition % to %', v_current, p_status;
    end if;
    if p_status = 'completed' and (
        not exists (select 1 from stock_ledger where reference_type = 'stock_transfer' and reference_id = p_id and movement_type = 'transfer_out')
        or not exists (select 1 from stock_ledger where reference_type = 'stock_transfer' and reference_id = p_id and movement_type = 'transfer_in')) then
        raise exception 'stock transfer cannot complete before both ledger sides exist';
    end if;
    update stock_transfers set status = p_status,
        completed_at = case when p_status = 'completed' then now() else completed_at end,
        cancelled_at = case when p_status = 'cancelled' then now() else cancelled_at end
    where id = p_id;
end;
$$;

create or replace function set_stock_take_status(p_id uuid, p_status text) returns void
language plpgsql security definer as $$
declare v_current text;
begin
    select status into v_current from stock_takes where id = p_id for update;
    if not found then raise exception 'stock take not found'; end if;
    if not ((v_current = 'draft' and p_status in ('submitted','cancelled')) or
            (v_current = 'submitted' and p_status in ('approved','cancelled'))) then
        raise exception 'invalid stock take state machine transition % to %', v_current, p_status;
    end if;
    if p_status = 'approved' and exists (
        select 1 from stock_take_lines l where l.stock_take_id = p_id and l.actual_quantity <> l.book_quantity
          and not exists (select 1 from stock_ledger s where s.reference_type = 'stock_take' and s.reference_id = p_id
              and s.movement_type = 'count_adjustment' and s.product_id = l.product_id)) then
        raise exception 'stock take cannot be approved before count adjustment ledger exists';
    end if;
    update stock_takes set status = p_status,
        submitted_at = case when p_status = 'submitted' then now() else submitted_at end,
        approved_at = case when p_status = 'approved' then now() else approved_at end,
        cancelled_at = case when p_status = 'cancelled' then now() else cancelled_at end
    where id = p_id;
end;
$$;

alter function append_stock_ledger(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb) owner to lt_inventory_definer;
alter function set_stock_transfer_status(uuid,text) owner to lt_inventory_definer;
alter function set_stock_take_status(uuid,text) owner to lt_inventory_definer;
revoke all on function append_stock_ledger(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb) from public;
revoke all on function set_stock_transfer_status(uuid,text) from public;
revoke all on function set_stock_take_status(uuid,text) from public;
grant execute on function append_stock_ledger(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb) to public;
grant execute on function set_stock_transfer_status(uuid,text) to public;
grant execute on function set_stock_take_status(uuid,text) to public;
