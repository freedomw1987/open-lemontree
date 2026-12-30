-- M03-catalog：組織層商品、客戶、Custom Fields Schema 與 Transactional Outbox。
-- 本 story 不建立或更新任何庫存數量／餘額；期初庫存屬 M04／M00-US-006。

create table products (
    id uuid primary key,
    organization_id uuid not null references organizations(id) on delete restrict,
    sku text not null,
    barcode text not null,
    name text not null,
    price numeric(19, 4) not null,
    currency char(3) not null,
    unit text not null,
    custom_fields jsonb not null default '{}'::jsonb,
    is_active boolean not null default true,
    deactivated_at timestamptz,
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now()
);
create unique index products_organization_sku_key on products (organization_id, sku);
create unique index products_organization_barcode_key on products (organization_id, barcode);
create index products_custom_fields_gin on products using gin (custom_fields jsonb_path_ops);

create table clients (
    id uuid primary key,
    organization_id uuid not null references organizations(id) on delete restrict,
    code text not null,
    name text not null,
    contact_name text not null default '',
    phone text not null default '',
    email text not null default '',
    address text not null default '',
    custom_fields jsonb not null default '{}'::jsonb,
    is_active boolean not null default true,
    deactivated_at timestamptz,
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now()
);
create unique index clients_organization_code_key on clients (organization_id, code);
create index clients_custom_fields_gin on clients using gin (custom_fields jsonb_path_ops);

create table custom_field_definitions (
    id uuid primary key,
    organization_id uuid not null references organizations(id) on delete restrict,
    entity text not null check (entity in ('product', 'client')),
    key text not null,
    label text not null,
    field_type text not null check (field_type in ('string', 'number', 'boolean', 'date', 'enum')),
    enum_options jsonb not null default '[]'::jsonb,
    required boolean not null default false,
    default_value jsonb,
    filterable boolean not null default false,
    show_in_pos boolean not null default false,
    enabled boolean not null default true,
    sort_order integer not null default 0,
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now(),
    constraint custom_field_definitions_entity_key unique (organization_id, entity, key)
);

-- M07 背景 Worker 後續消費；M03 只在主數據同一交易 append，絕不對外同步派送。
create table outbox_events (
    sequence bigint generated always as identity unique,
    event_id uuid primary key,
    event_type text not null,
    schema_version text not null,
    occurred_at timestamptz not null,
    store_id uuid,
    actor_id uuid,
    payload jsonb not null,
    created_at timestamptz not null default now(),
    published_at timestamptz
);
create index outbox_events_unpublished on outbox_events (occurred_at, event_id) where published_at is null;
create index outbox_events_type on outbox_events (event_type, occurred_at);
