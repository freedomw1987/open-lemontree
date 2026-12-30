-- M01-foundation 初始 schema（對應 M00-US-001）
--
-- 範圍：只建立「首次初始化」所需嘅最小主檔（組織／首位超級管理員／門店／預設倉庫）。
-- 完整 RBAC 角色矩陣、門店／倉庫 Scope、SSO 掛載點屬 M02-identity（M00-US-002），
-- 屆時以新增 migration 擴充本檔表格（不修改已套用嘅 migration）。

-- 單列實例狀態：`initialized_at` 由 NULL 變非 NULL 即永久鎖定初始化端點。
-- 以 UPDATE ... WHERE initialized_at IS NULL RETURNING 達成原子鎖定（防重入＋防併發）。
create table instance_state (
    id             smallint primary key,
    initialized_at timestamptz,
    constraint instance_state_singleton check (id = 1)
);

insert into instance_state (id, initialized_at) values (1, null);

create table organizations (
    id            uuid primary key,
    name          text not null,
    base_currency char(3) not null,
    created_at    timestamptz not null default now(),
    updated_at    timestamptz not null default now()
);

create table stores (
    id              uuid primary key,
    organization_id uuid not null references organizations (id) on delete restrict,
    name            text not null,
    code            text not null,
    is_active       boolean not null default true,
    created_at      timestamptz not null default now(),
    unique (organization_id, code)
);

create table warehouses (
    id                   uuid primary key,
    store_id             uuid not null references stores (id) on delete restrict,
    name                 text not null,
    code                 text not null,
    is_default           boolean not null default false,
    allow_negative_stock boolean not null default false,
    created_at           timestamptz not null default now(),
    unique (store_id, code)
);

create table users (
    id              uuid primary key,
    organization_id uuid not null references organizations (id) on delete restrict,
    name            text not null,
    email           text not null,
    role            text not null,
    password_hash   text not null,
    is_super_admin  boolean not null default false,
    is_active       boolean not null default true,
    created_at      timestamptz not null default now()
);

-- email 唯一性大小寫不敏感（登入以 lower(email) 比對）
create unique index users_email_lower_key on users (lower(email));
