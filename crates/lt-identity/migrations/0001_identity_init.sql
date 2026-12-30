-- M02-identity：四大主檔、RBAC、資料 Scope 與 refresh token。
-- M01 foundation migration 保持不變；本檔由 lt_identity::migrate 獨立追蹤版本。

alter table stores add column if not exists default_pos_warehouse_id uuid;
alter table stores add column if not exists updated_at timestamptz not null default now();
alter table warehouses add column if not exists is_active boolean not null default true;
alter table warehouses add column if not exists updated_at timestamptz not null default now();
alter table users add column if not exists updated_at timestamptz not null default now();

create table roles (
    id uuid primary key,
    organization_id uuid not null references organizations(id) on delete restrict,
    name text not null,
    description text not null default '',
    is_system boolean not null default false,
    is_active boolean not null default true,
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now()
);
create unique index roles_organization_name_key on roles (organization_id, lower(name));

create table role_permissions (
    role_id uuid not null references roles(id) on delete cascade,
    permission_code text not null,
    primary key (role_id, permission_code)
);

create table employee_roles (
    user_id uuid not null references users(id) on delete restrict,
    role_id uuid not null references roles(id) on delete restrict,
    primary key (user_id, role_id)
);
create unique index employee_roles_single_role on employee_roles (user_id);

create table employee_store_scopes (
    user_id uuid not null references users(id) on delete cascade,
    store_id uuid not null references stores(id) on delete restrict,
    primary key (user_id, store_id)
);

create table employee_warehouse_scopes (
    user_id uuid not null references users(id) on delete cascade,
    warehouse_id uuid not null references warehouses(id) on delete restrict,
    primary key (user_id, warehouse_id)
);

create table refresh_tokens (
    id uuid primary key,
    user_id uuid not null references users(id) on delete cascade,
    token_hash char(64) not null unique,
    expires_at timestamptz not null,
    revoked_at timestamptz,
    created_at timestamptz not null default now()
);
create index refresh_tokens_user_active on refresh_tokens(user_id, expires_at) where revoked_at is null;

alter table stores add constraint stores_default_pos_warehouse_fk
    foreign key (default_pos_warehouse_id) references warehouses(id) on delete restrict;
