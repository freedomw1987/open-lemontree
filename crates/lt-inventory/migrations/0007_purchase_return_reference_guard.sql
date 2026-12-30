-- F-02：退貨 FIFO 入口必须先驗證退貨單，不能依賴較後的 ledger trigger 才拒絕。
-- p_actor_id 仍由既有 repository 由認證身份傳入；共享 runtime role 沒有可簽名的逐請求 DB context。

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
    if not exists(select 1 from purchase_returns r
      where r.id=p_reference_id and r.organization_id=p_organization_id and r.status='pending') then
        raise exception 'purchase return reference must be a pending return in organization';
    end if;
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
