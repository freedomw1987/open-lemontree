-- SPIKE-501 最小驗證 Schema
-- 目的：只驗證「JSONB Custom Fields + GIN 索引」與「行鎖併發扣庫存 + 複式過帳」兩件事，
--       刻意保持最小，不預先實作 M00-US-003/004/010 的完整領域模型（那屬於 TECH-401 之後的批次）。

DROP TABLE IF EXISTS journal_lines, journal_entries, accounts,
                     fifo_layers, stock_ledger, stock_balances,
                     products, custom_field_defs CASCADE;

-- ---------------------------------------------------------------- M00-US-003
-- Custom Fields Schema（型別／必填／filterable／showInPos／中文 label）
CREATE TABLE custom_field_defs (
    id            BIGSERIAL PRIMARY KEY,
    entity        TEXT NOT NULL CHECK (entity IN ('product', 'client')),
    key           TEXT NOT NULL,
    label         TEXT NOT NULL,               -- 中文名稱（呈現用 "label: value"）
    field_type    TEXT NOT NULL CHECK (field_type IN ('string','number','boolean','date','enum')),
    enum_options  JSONB,
    is_required   BOOLEAN NOT NULL DEFAULT false,
    default_value JSONB,
    filterable    BOOLEAN NOT NULL DEFAULT false,
    show_in_pos   BOOLEAN NOT NULL DEFAULT false,
    UNIQUE (entity, key)
);

CREATE TABLE products (
    id            BIGSERIAL PRIMARY KEY,
    sku           TEXT NOT NULL UNIQUE,
    barcode       TEXT UNIQUE,
    name          TEXT NOT NULL,
    price         NUMERIC(18,4) NOT NULL,      -- 定點十進位，禁浮點
    unit          TEXT NOT NULL DEFAULT 'pcs',
    is_active     BOOLEAN NOT NULL DEFAULT true,
    deleted_at    TIMESTAMPTZ,                 -- 軟刪除
    custom_fields JSONB NOT NULL DEFAULT '{}'::jsonb
);

-- 核心索引：jsonb_path_ops 支援 @> containment（等值／多欄 AND）
CREATE INDEX idx_products_custom_gin ON products USING GIN (custom_fields jsonb_path_ops);

-- ---------------------------------------------------------------- M00-US-004
CREATE TABLE stock_balances (
    warehouse_id BIGINT NOT NULL,
    product_id   BIGINT NOT NULL,
    qty          NUMERIC(18,4) NOT NULL DEFAULT 0,
    PRIMARY KEY (warehouse_id, product_id)     -- 鎖定單位：一行一 (倉, 商品)
);

CREATE TABLE stock_ledger (
    id            BIGSERIAL PRIMARY KEY,
    warehouse_id  BIGINT NOT NULL,
    product_id    BIGINT NOT NULL,
    qty_delta     NUMERIC(18,4) NOT NULL,
    balance_after NUMERIC(18,4) NOT NULL,
    movement_type TEXT NOT NULL,               -- sale / receipt / opening_balance / ...
    ref_type      TEXT,
    ref_id        TEXT,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_ledger_prod ON stock_ledger (warehouse_id, product_id, id);

CREATE TABLE fifo_layers (
    id            BIGSERIAL PRIMARY KEY,
    warehouse_id  BIGINT NOT NULL,
    product_id    BIGINT NOT NULL,
    seq           BIGINT NOT NULL,             -- 入庫序（FIFO 排序鍵）
    qty_remaining NUMERIC(18,4) NOT NULL,
    unit_cost     NUMERIC(18,4) NOT NULL,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_fifo_prod ON fifo_layers (warehouse_id, product_id, seq);

-- ---------------------------------------------------------------- M00-US-010
CREATE TABLE accounts (
    id           BIGSERIAL PRIMARY KEY,
    code         TEXT NOT NULL UNIQUE,
    name         TEXT NOT NULL,
    account_type TEXT NOT NULL CHECK (account_type IN ('asset','liability','equity','income','expense')),
    balance      NUMERIC(18,4) NOT NULL DEFAULT 0
);

CREATE TABLE journal_entries (
    id              BIGSERIAL PRIMARY KEY,
    idempotency_key TEXT UNIQUE,
    entry_date      DATE NOT NULL,
    memo            TEXT,
    source_type     TEXT NOT NULL,
    source_id       TEXT,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE journal_lines (
    id         BIGSERIAL PRIMARY KEY,
    entry_id   BIGINT NOT NULL REFERENCES journal_entries(id),
    line_no    INT NOT NULL,
    account_id BIGINT NOT NULL REFERENCES accounts(id),
    side       TEXT NOT NULL CHECK (side IN ('debit','credit')),
    amount     NUMERIC(18,4) NOT NULL CHECK (amount > 0),
    party_type TEXT,
    party_id   BIGINT,
    party_name TEXT,
    UNIQUE (entry_id, line_no)
);
CREATE INDEX idx_lines_account ON journal_lines (account_id);

-- 預設科目表（M00-US-010 AC-1 內建基礎科目）
INSERT INTO accounts (code, name, account_type) VALUES
    ('1001', '現金',            'asset'),
    ('1002', '銀行／電子支付',   'asset'),
    ('1101', '應收帳款',        'asset'),
    ('1201', '存貨資產',        'asset'),
    ('2001', '應付帳款',        'liability'),
    ('3001', '業主權益',        'equity'),
    ('4001', '銷售收入',        'income'),
    ('4002', '銷售退貨與折讓',   'income'),
    ('5001', '營運費用',        'expense'),
    ('5101', '銷貨成本 COGS',   'expense');
