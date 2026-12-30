-- M04 供 M06 使用的受控 POS 流水；退貨只能還原原 FIFO 層，不得偽造新批次。

alter table stock_ledger drop constraint if exists stock_ledger_movement_type_check;
alter table stock_ledger add constraint stock_ledger_movement_type_check check (
    movement_type in ('receipt','issue','transfer_out','transfer_in','count_adjustment','opening_balance','purchase_receipt','purchase_return','pos_sale','pos_return')
);

create or replace function append_stock_ledger(
    p_organization_id uuid, p_warehouse_id uuid, p_product_id uuid,
    p_movement_type text, p_quantity numeric, p_reference_type text,
    p_reference_id uuid, p_actor_id uuid, p_layers jsonb default '[]'::jsonb
) returns table (
    sequence bigint, id uuid, organization_id uuid, warehouse_id uuid, product_id uuid,
    movement_type text, quantity numeric, unit_cost numeric, total_cost numeric,
    reference_type text, reference_id uuid, actor_id uuid, occurred_at timestamptz,
    allocations jsonb
) language plpgsql security definer as $$
declare
    v_ledger stock_ledger;
    v_layer record;
    v_source fifo_cost_layers;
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
    if p_quantity = 0 then raise exception 'stock ledger quantity must be non-zero'; end if;
    if p_movement_type in ('issue','transfer_out','purchase_return','pos_sale') and p_quantity >= 0 then
        raise exception 'outbound movement quantity must be negative';
    end if;
    if p_movement_type in ('receipt','transfer_in','opening_balance','purchase_receipt','pos_return') and p_quantity <= 0 then
        raise exception 'inbound movement quantity must be positive';
    end if;
    if p_movement_type not in ('receipt','issue','transfer_out','transfer_in','count_adjustment','opening_balance','purchase_receipt','purchase_return','pos_sale','pos_return') then
        raise exception 'unknown stock movement type';
    end if;
    select w.store_id,w.allow_negative_stock into v_store_id,v_allow_negative from warehouses w where w.id=p_warehouse_id;
    if not found then raise exception 'warehouse not found'; end if;
    select b.quantity into v_balance from warehouse_stock_balances b where b.warehouse_id=p_warehouse_id and b.product_id=p_product_id;
    v_balance := coalesce(v_balance,0);
    if v_balance+p_quantity < 0 and not v_allow_negative then raise exception 'insufficient stock: negative inventory is forbidden'; end if;

    if p_quantity < 0 then
        v_outstanding := -p_quantity;
        select f.unit_cost into v_last_cost from fifo_cost_layers f
          where f.organization_id=p_organization_id and f.warehouse_id=p_warehouse_id and f.product_id=p_product_id
          order by f.received_at desc,f.sequence desc limit 1;
        v_last_cost := coalesce(v_last_cost,0);
        for v_layer in
            select f.id,f.remaining_qty,f.unit_cost,f.received_at from fifo_cost_layers f
              where f.organization_id=p_organization_id and f.warehouse_id=p_warehouse_id and f.product_id=p_product_id
                and f.layer_type='normal' and f.remaining_qty>0
              order by f.received_at,f.sequence,f.id for update
        loop
            exit when v_outstanding=0;
            v_qty := least(v_outstanding,v_layer.remaining_qty);
            v_cost := round(v_qty*v_layer.unit_cost,4);
            update fifo_cost_layers f set remaining_qty=f.remaining_qty-v_qty,
                remaining_value=f.remaining_value-v_cost where f.id=v_layer.id;
            v_total := v_total+v_cost;
            v_allocations := v_allocations||jsonb_build_object(
                'layer_id',v_layer.id,'quantity',v_qty::text,'unit_cost',v_layer.unit_cost::text,
                'cost',v_cost::text,'received_at',v_layer.received_at);
            v_outstanding := v_outstanding-v_qty;
        end loop;
        if v_outstanding>0 then
            v_cost := round(v_outstanding*v_last_cost,4);
            v_total := v_total+v_cost;
            v_allocations := v_allocations||jsonb_build_object(
                'layer_id',null,'quantity',v_outstanding::text,'unit_cost',v_last_cost::text,
                'cost',v_cost::text,'received_at',now());
        end if;
    else
        if jsonb_array_length(p_layers)=0 then raise exception 'positive stock movement requires FIFO layer data'; end if;
        for v_layer in select value as layer_data from jsonb_array_elements(p_layers) loop
            v_qty := (v_layer.layer_data->>'quantity')::numeric;
            if v_qty<=0 then raise exception 'FIFO layer quantity must be positive'; end if;
            if p_movement_type='pos_return' and nullif(v_layer.layer_data->>'layer_id','') is null then
                raise exception 'POS return must reference original FIFO layers';
            end if;
            v_qty_sum := v_qty_sum+v_qty;
            v_cost := coalesce((v_layer.layer_data->>'cost')::numeric,
                round(v_qty*(v_layer.layer_data->>'unit_cost')::numeric,4));
            v_total := v_total+v_cost;
        end loop;
        if v_qty_sum<>p_quantity then raise exception 'FIFO layer quantities must equal the ledger quantity'; end if;
    end if;

    insert into stock_ledger(id,organization_id,warehouse_id,product_id,movement_type,quantity,
        unit_cost,total_cost,reference_type,reference_id,actor_id)
    values(gen_random_uuid(),p_organization_id,p_warehouse_id,p_product_id,p_movement_type,p_quantity,
        v_total/abs(p_quantity),v_total,p_reference_type,p_reference_id,p_actor_id)
    returning * into v_ledger;

    if p_quantity<0 then
        if v_outstanding>0 then
            insert into fifo_cost_layers(id,organization_id,warehouse_id,product_id,source_ledger_id,
                original_qty,remaining_qty,remaining_value,unit_cost,received_at,layer_type)
            values(gen_random_uuid(),p_organization_id,p_warehouse_id,p_product_id,v_ledger.id,
                0,-v_outstanding,-round(v_outstanding*v_last_cost,4),v_last_cost,v_ledger.occurred_at,'deficit');
        end if;
    else
        for v_layer in select value as layer_data from jsonb_array_elements(p_layers) loop
            v_qty := (v_layer.layer_data->>'quantity')::numeric;
            v_cost := coalesce((v_layer.layer_data->>'cost')::numeric,
                round(v_qty*(v_layer.layer_data->>'unit_cost')::numeric,4));
            v_received_at := coalesce((v_layer.layer_data->>'received_at')::timestamptz,v_ledger.occurred_at);
            if nullif(v_layer.layer_data->>'layer_id','') is not null then
                select * into v_source from fifo_cost_layers f
                  where f.id=(v_layer.layer_data->>'layer_id')::uuid and f.organization_id=p_organization_id
                    and f.warehouse_id=p_warehouse_id and f.product_id=p_product_id for update;
                if not found or v_source.layer_type<>'normal' then raise exception 'original FIFO layer not found'; end if;
                if v_source.unit_cost<>(v_layer.layer_data->>'unit_cost')::numeric
                   or v_source.received_at<>v_received_at
                   or v_source.remaining_qty+v_qty>v_source.original_qty then
                    raise exception 'POS return FIFO restoration does not match original layer capacity or cost';
                end if;
                update fifo_cost_layers f set remaining_qty=f.remaining_qty+v_qty,
                    remaining_value=f.remaining_value+v_cost where f.id=v_source.id;
                v_allocations := v_allocations||jsonb_build_object(
                    'layer_id',v_source.id,'quantity',v_qty::text,'unit_cost',v_source.unit_cost::text,
                    'cost',v_cost::text,'received_at',v_source.received_at);
            else
                insert into fifo_cost_layers(id,organization_id,warehouse_id,product_id,source_ledger_id,
                    original_qty,remaining_qty,remaining_value,unit_cost,received_at,layer_type)
                values(gen_random_uuid(),p_organization_id,p_warehouse_id,p_product_id,v_ledger.id,
                    v_qty,v_qty,v_cost,(v_layer.layer_data->>'unit_cost')::numeric,v_received_at,'normal');
                v_allocations := v_allocations||jsonb_build_object(
                    'layer_id',null,'quantity',v_qty::text,'unit_cost',v_layer.layer_data->>'unit_cost',
                    'cost',v_cost::text,'received_at',v_received_at);
            end if;
        end loop;
    end if;

    insert into outbox_events(event_id,event_type,schema_version,occurred_at,store_id,actor_id,payload)
    values(gen_random_uuid(),'stock.ledger.created','1.0',v_ledger.occurred_at,v_store_id,p_actor_id,to_jsonb(v_ledger));
    if v_balance+p_quantity<0 then
        insert into outbox_events(event_id,event_type,schema_version,occurred_at,store_id,actor_id,payload)
        values(gen_random_uuid(),'stock.negative_alert','1.0',v_ledger.occurred_at,v_store_id,p_actor_id,
            jsonb_build_object('warehouse_id',p_warehouse_id,'product_id',p_product_id,'balance',v_balance+p_quantity,'ledger_id',v_ledger.id));
    end if;
    return query select v_ledger.sequence,v_ledger.id,v_ledger.organization_id,v_ledger.warehouse_id,
        v_ledger.product_id,v_ledger.movement_type,v_ledger.quantity,v_ledger.unit_cost,v_ledger.total_cost,
        v_ledger.reference_type,v_ledger.reference_id,v_ledger.actor_id,v_ledger.occurred_at,v_allocations;
end;
$$;

revoke execute on function append_stock_ledger(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb) from public;
grant execute on function append_stock_ledger(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb) to lt_inventory_definer;
do $$ begin
    if exists(select 1 from pg_roles where rolname='lt_app') then
        grant execute on function append_stock_ledger(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb) to lt_app;
    end if;
end $$;
