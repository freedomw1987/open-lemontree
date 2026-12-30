-- M04-inventory：Stock Ledger 是唯一數量事實來源；結餘只由 ledger trigger 維護。

create table warehouse_stock_balances (
    organization_id uuid not null references organizations(id) on delete restrict,
    warehouse_id uuid not null references warehouses(id) on delete restrict,
    product_id uuid not null references products(id) on delete restrict,
    quantity numeric(19, 4) not null default 0,
    updated_at timestamptz not null default now(),
    primary key (warehouse_id, product_id)
);

create table stock_ledger (
    sequence bigint generated always as identity unique,
    id uuid primary key,
    organization_id uuid not null references organizations(id) on delete restrict,
    warehouse_id uuid not null references warehouses(id) on delete restrict,
    product_id uuid not null references products(id) on delete restrict,
    movement_type text not null check (movement_type in ('receipt','issue','transfer_out','transfer_in','count_adjustment','opening_balance','purchase_receipt','purchase_return')),
    quantity numeric(19, 4) not null check (quantity <> 0),
    unit_cost numeric(19, 4) not null default 0,
    total_cost numeric(19, 4) not null default 0,
    reference_type text not null,
    reference_id uuid not null,
    actor_id uuid not null references users(id) on delete restrict,
    occurred_at timestamptz not null default now()
);
create index stock_ledger_product_page on stock_ledger(organization_id, warehouse_id, product_id, sequence);
create index stock_ledger_reference on stock_ledger(reference_type, reference_id);

create function reject_stock_ledger_mutation() returns trigger language plpgsql as $$
begin
    raise exception 'stock_ledger is append-only; UPDATE and DELETE are forbidden';
end;
$$;
create trigger stock_ledger_immutable
before update or delete on stock_ledger
for each statement execute function reject_stock_ledger_mutation();

create function reject_direct_balance_mutation() returns trigger language plpgsql as $$
begin
    if coalesce(current_setting('inventory.ledger_write', true), 'off') <> 'on' then
        raise exception 'warehouse stock balances may only be changed through the stock ledger';
    end if;
    return case when tg_op = 'DELETE' then old else new end;
end;
$$;
create trigger warehouse_stock_balances_guard
before insert or update or delete on warehouse_stock_balances
for each row execute function reject_direct_balance_mutation();

create function apply_stock_ledger_to_balance() returns trigger language plpgsql as $$
begin
    perform set_config('inventory.ledger_write', 'on', true);
    insert into warehouse_stock_balances (organization_id, warehouse_id, product_id, quantity, updated_at)
    values (new.organization_id, new.warehouse_id, new.product_id, new.quantity, new.occurred_at)
    on conflict (warehouse_id, product_id) do update
    set quantity = warehouse_stock_balances.quantity + excluded.quantity,
        updated_at = excluded.updated_at;
    perform set_config('inventory.ledger_write', 'off', true);
    return new;
end;
$$;
create trigger stock_ledger_balance_projection
after insert on stock_ledger
for each row execute function apply_stock_ledger_to_balance();

create table fifo_cost_layers (
    sequence bigint generated always as identity unique,
    id uuid primary key,
    organization_id uuid not null references organizations(id) on delete restrict,
    warehouse_id uuid not null references warehouses(id) on delete restrict,
    product_id uuid not null references products(id) on delete restrict,
    source_ledger_id uuid not null references stock_ledger(id) on delete restrict,
    original_qty numeric(19, 4) not null check (original_qty > 0),
    remaining_qty numeric(19, 4) not null check (remaining_qty >= 0 and remaining_qty <= original_qty),
    unit_cost numeric(19, 4) not null check (unit_cost >= 0),
    received_at timestamptz not null
);
create index fifo_cost_layers_consume on fifo_cost_layers(organization_id, warehouse_id, product_id, received_at, sequence) where remaining_qty > 0;

create table stock_transfers (
    id uuid primary key,
    organization_id uuid not null references organizations(id) on delete restrict,
    source_warehouse_id uuid not null references warehouses(id) on delete restrict,
    destination_warehouse_id uuid not null references warehouses(id) on delete restrict,
    status text not null default 'draft' check (status in ('draft','completed','cancelled')),
    idempotency_key text not null,
    actor_id uuid not null references users(id) on delete restrict,
    created_at timestamptz not null default now(),
    completed_at timestamptz,
    cancelled_at timestamptz,
    unique (organization_id, idempotency_key),
    check (source_warehouse_id <> destination_warehouse_id)
);
create table stock_transfer_lines (
    id uuid primary key,
    transfer_id uuid not null references stock_transfers(id) on delete restrict,
    product_id uuid not null references products(id) on delete restrict,
    quantity numeric(19, 4) not null check (quantity > 0),
    unique (transfer_id, product_id)
);

create table stock_takes (
    id uuid primary key,
    organization_id uuid not null references organizations(id) on delete restrict,
    warehouse_id uuid not null references warehouses(id) on delete restrict,
    status text not null default 'draft' check (status in ('draft','submitted','approved','cancelled')),
    idempotency_key text not null,
    actor_id uuid not null references users(id) on delete restrict,
    created_at timestamptz not null default now(),
    submitted_at timestamptz,
    approved_at timestamptz,
    cancelled_at timestamptz,
    unique (organization_id, idempotency_key)
);
create table stock_take_lines (
    id uuid primary key,
    stock_take_id uuid not null references stock_takes(id) on delete restrict,
    product_id uuid not null references products(id) on delete restrict,
    book_quantity numeric(19, 4) not null,
    actual_quantity numeric(19, 4) not null check (actual_quantity >= 0),
    unit_cost numeric(19, 4),
    unique (stock_take_id, product_id)
);
