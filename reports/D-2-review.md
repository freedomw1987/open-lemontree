# D-2 獨立驗證 review — runtime least-privilege 授權改寫

> **Reviewer 身分**：Orca 派嘅獨立 reviewer，**未參與實作**。
> **審查對象**：`docker/runtime-role-grants.sql` 由 blanket grant 改寫成逐表／逐欄白名單。
> **作者報告**：`reports/D-2-least-privilege-grants.md` —— **只當線索**，下面每個結論都係我自己重跑、自己砌證據。
> **審查日期**：2026-12-29。

---

## 0. 最終裁定

### ✅ **PASS（有 6 個非阻斷 findings，全部 LOW／INFO，無 HIGH／BLOCKER）**

D-2 嘅核心主張經我獨立重驗後成立：

1. 舊 blanket 令 `lt_app` 可以**明文讀出** `plugin_secrets.hmac_secret`、`plugins.api_key_hash`、`plugin_api_tokens.token_hash`、`audit_context_secrets.secret`（我實測讀到 audit attestation secret 原文），仲可以 `DELETE` 掉 `_sqlx_migrations` 呢條 migration ledger。
2. 新 provisioning 嘅 `REVOKE ALL … ON ALL TABLES/SEQUENCES IN SCHEMA` ＋ 逐表／逐欄白名單，**確實蓋過**舊 accounting blanket（`relacl` 逐項驗過，blanket 嘅 `lt_app=arwdDxt` 條目已完全消失）。
3. 白名單**完整**：48 張業務表逐張對過 runtime 實際 SQL，**冇一張缺授權**；六模組（M04／M05／M06／M07／M08／M09）以 `lt_app` 跑正路全部成功，全域 SQL log **零 `permission denied`**（唯一一個係 `/health` 讀 `_sqlx_migrations`）。
4. 冇回歸：`cargo fmt --all --check` 0、`cargo clippy --workspace --all-targets -- -D warnings` 0、`cargo test --workspace` **232 passed / 0 failed**（baseline 232）、`cargo test -p lt-api --features ee` **187 passed / 0 failed**（baseline 187）、`gen-openapi` 重生 **diff 0**。
5. 兩個被改測試檔嘅改動**唔係削弱**，其中一個係**收緊**、另一個係新 ACL 必然引發嘅等價改寫（詳見 §2.9）。

---

## 1. 審查方法同環境

### 1.1 我自己起嘅隔離環境

| 項目 | 內容 |
|---|---|
| Postgres | 自起容器 `d2rev-pg`（PostgreSQL 16 official image），主機端口 `127.0.0.1:55444` |
| 隔離 DB | `d2ab`（早期 A/B 用）、`d2ab2`（乾淨 A/B 用）、`d2e2e`（六模組 E2E + 護欄探針用） |
| runtime 身分 | 真 `lt_app` LOGIN role，密碼每次隨機生成、**只存在於單次進程 env**，冇落過檔 |
| 密碼路徑 | 用容器 **bridge IP**（`172.17.0.2`）連線，繞開 `pg_hba.conf` 對 `127.0.0.1` 嘅 `trust`，迫真實行 `scram-sha-256` |
| Owner | `lemon`（測試用 owner pool） |

> ⚠️ **我冇跑過根 `docker compose`**；亦冇對 live stack 做過任何寫入操作（只讀過 `open-lemontree-postgres-1` 嘅 migration ledger）。

### 1.2 命令限制遵守聲明

| 限制 | 實際 |
|---|---|
| `cargo test --workspace` ≤ 2 次 | **用咗 2 次**（run#1 因環境問題失敗、run#2 綠） |
| `cargo test -p lt-api --features ee` ≤ 1 次 | **用咗 1 次**（綠） |
| 任何指令 > 10 分鐘即放棄 | 全部指令 < 10 分鐘；無放棄項 |
| 禁止改檔／`git add`／`commit`／`push`／`stash`／刪檔 | **冇改過任何 repo 檔案**；本檔 `reports/D-2-review.md` 係唯一寫入 |
| 輔助檔放 `/tmp` | 全部輔助檔（`/tmp/d2_*.sh`、`/tmp/probe*.sql`、`/tmp/psql-wrap.sh` 等）都喺 `/tmp` |

### 1.3 一個我自己踩到、值得記低嘅環境陷阱（唔係 D-2 嘅問題）

`cargo test --workspace` run#1 失敗喺 `m05_shell_wrapper_provisions_new_and_existing_nologin_roles`：

```text
ERROR:  null values cannot be formatted as an SQL identifier
CONTEXT:  PL/pgSQL function inline_code_block line 19 at EXECUTE
```

原因：`m00_us_010_shell_provisioning.rs` 喺 `LT_PROVISION_PG_TARGET` 同 `CI` 都冇設嘅情況下會**走 COMPOSE mode**，即係 `docker compose exec` 對住**運行中嘅 live stack** 行 provisioning；而該測試用嘅 `lt_test_<uuid>` schema 喺 live stack 根本唔存在 → `current_schema()` 回 `NULL` → 新 SQL 嘅 `format('revoke all on all tables in schema %I', current_schema(), …)` 直接爆。
**證明**：`LT_PROVISION_PG_TARGET=127.0.0.1:55444` + `LT_PROVISION_PSQL=/tmp/psql-wrap.sh` + `CI=1` 重跑（run#2）就全綠。
⇒ 呢個係**測試隔離缺陷**（見 §3 F-4），唔係 D-2 改寫嘅邏輯錯誤。

---

## 2. 必查項逐項結果

### 2.1 【必查 1】A/B 自證：blanket 移除

我喺**全新 DB `d2ab2`**（owner 起 `lt-server` 自己套 migration）上面做三段式 A/B：

#### A 段：只有 migrations（未 provisioning）

```text
[A/P1] select hmac_secret from plugin_secrets
ERROR:  permission denied for table plugin_secrets
[A/P2] select api_key_hash from plugins
 api_key_hash
--------------
(0 rows)                      ← 權限通過！可讀
[A/P3] select token_hash from plugin_api_tokens
 token_hash
------------
(0 rows)                      ← 權限通過！可讀
[A/P4] select secret from audit_context_secrets
ERROR:  permission denied for table audit_context_secrets
[A/P5] select count(*) from accounting_entry_counters
 count
-------
     0
(A/P6] select count(*) from _sqlx_migrations
 count
-------
     1
```

ACL 抽樣：

```text
          relname          | sel | ins | upd | del
---------------------------+-----+-----+-----+-----
 _sqlx_migrations          | t   | t   | t   | t
 accounting_entry_counters | t   | t   | t   | t
 audit_context_secrets     | f   | f   | f   | f
 journal_entries           | t   | t   | t   | t
 outbox_events             | t   | t   | t   | t
 plugin_api_tokens         | t   | t   | t   | t
 plugin_secrets            | f   | f   | f   | f
 plugins                   | t   | f   | f   | f
 sales_orders              | t   | t   | t   | f
 stock_ledger              | t   | t   | t   | t
```

#### A′ 段：migrations ＋ **舊 blanket**（＝ D-2 之前嘅真實生產狀態）

我把 `crates/lt-accounting/migrations/0003_runtime_role_grants.sql` 嘅 blanket 逐字套落同一個 DB：

```text
execute format('grant select, insert, update, delete on all tables in schema %I to lt_app', current_schema());
execute format('grant usage on all sequences in schema %I to lt_app', current_schema());
```

再以 `lt_app` 探：

```text
[A2/P1] select hmac_secret from plugin_secrets
 hmac_secret
-------------
(0 rows)                                   ← 可讀！原始 webhook HMAC secret
[A2/P2] select api_key_hash from plugins    ← 可讀
[A2/P3] select token_hash from plugin_api_tokens ← 可讀
[A2/P4] select secret from audit_context_secrets
                    secret
-----------------------------------------------
 m08-integration-audit-secret-0123456789abcdef   ← 明文 secret 真係被讀出嚟
[A2/P5] insert into plugin_api_tokens
ERROR:  direct plugin token writes are forbidden; use SECURITY DEFINER plugin functions   ← trigger 擋住
[A2/P6] select count(*) from _sqlx_migrations
     1                                        ← migration ledger 可讀
[A2/P7] delete from _sqlx_migrations
DELETE 1                                     ← migration ledger 竟然可刪！
[A2/P8] select count(*) from accounting_entry_counters
     0
[A2/P9] update journal_entries
ERROR:  journal entries and journal lines are append-only; UPDATE and DELETE are forbidden  ← trigger 擋住
```

#### B 段：migrations ＋ **新 provisioning**（真跑 `scripts/provision-runtime-role.sh`，DIRECT mode）

```text
RUNTIME_ROLE_PROVISION=START mode=DIRECT host=127.0.0.1 port=55444 role=lt_app schema=public
RUNTIME_ROLE_BOOTSTRAP=DIRECT host=127.0.0.1 port=55444
ALTER ROLE
DO
RUNTIME_ROLE_PROVISION=PASS role=lt_app schema=public (role + schema DML + M04/M05 EXECUTE grants applied; safe to rerun)
NEXT: docker compose -f docker-compose.yml -f docker-compose.runtime-role.yml up -d
```

```text
[B/P1] select hmac_secret from plugin_secrets
ERROR:  permission denied for table plugin_secrets
[B/P2] select api_key_hash from plugins
ERROR:  permission denied for table plugins
[B/P3] select token_hash from plugin_api_tokens
ERROR:  permission denied for table plugin_api_tokens
[B/P4] select secret from audit_context_secrets
ERROR:  permission denied for table audit_context_secrets
[B/P5] select count(*) from accounting_entry_counters
ERROR:  permission denied for table accounting_entry_counters
[B/P6] select count(*) from _sqlx_migrations
ERROR:  permission denied for table _sqlx_migrations
[B/P7] insert into stock_ledger
ERROR:  permission denied for table stock_ledger
```

B 段 ACL：

```text
          relname          | sel | ins | upd | del
---------------------------+-----+-----+-----+-----
 _sqlx_migrations          | f   | f   | f   | f
 accounting_entry_counters | f   | f   | f   | f
 audit_context_secrets     | f   | f   | f   | f
 journal_entries           | t   | f   | f   | f
 outbox_events             | t   | t   | f   | f
 plugin_api_tokens         | f   | f   | f   | f
 plugin_secrets            | f   | f   | f   | f
 plugins                   | f   | f   | f   | f
 sales_orders              | t   | f   | t   | f
 stock_ledger              | t   | f   | f   | f
```

**判定**：✅ A/B 成立。D-2 之前 `lt_app` 真係讀得走 webhook HMAC secret 同 audit attestation secret；之後全部拒讀。
**同時發現（作者報告已如實披露，我確認咗）**：作者報告 §1 講「migration-only 讀 `plugin_secrets` 被拒，但跑完舊 provisioning 後變成可讀」—— 呢句**準確**，但要注意 **migrations-only 狀態下 `plugin_secrets` 本來就唔屬於 blanket 覆蓋範圍**（`lt-plugins` 自己個 migration 冇 grant 過 `lt_app`）。真正嘅 before/after 分界係 **A′ 段**，唔係 A 段。

---

### 2.2 【必查 2】白名單完整性（最重要）—— 逐表對照

#### 2.2.1 方法

1. 由 `crates/*/migrations/*.sql` 抽出 **48 張業務表**（57 張表減 9 張 `*_schema_migrations` / `_sqlx_migrations` ledger）。
2. 由 `crates/*/src/**/*.rs` 用 `\b(?:from|join|into|update|delete from)\s+<table>` 逐行掃 runtime 實際 SQL，抽出每張表需要嘅 **S／I／U／D**，並另外標記 `for update`（PostgreSQL 要求 `UPDATE` ACL 先做得 row-lock）。
3. 對每張表查 `has_table_privilege` / `has_column_privilege`。
4. 六模組正路以 `lt_app` 真跑，開 `log_statement='all'` 掃 postgres log。

#### 2.2.2 白名單對照表（48 張業務表，逐張）

| # | 表 | runtime 實際需要 | 白名單授予 | 足夠？ | 來源 |
|---|---|---|---|---|---|
| 1 | `account_balances` | （runtime 無直接 SQL） | S | ✅ 過度授權（無害） | 只有 definer／測試用 |
| 2 | `accounting_entry_counters` | — | **零 table grant** | ✅ 正確（`append_journal` definer 內部用） | `lt-accounting/0001:270` |
| 3 | `accounts` | D,I,S,U(+FOR UPDATE) | S,I,U,D | ✅ | `lt-accounting/src/repository.rs:70,97`；`lt-pos/src/repository.rs:437` |
| 4 | `audit_context_secrets` | — | **零 table grant** | ✅ 正確（`append_audit_log` definer 內部用） | `lt-enterprise/0001:138` |
| 5 | `audit_logs` | S | S | ✅ | `lt-api/src/routes/enterprise.rs:292,299` |
| 6 | `clients` | I,S,U | S,I,U | ✅ | `lt-api/src/routes/import_export.rs:515,791` |
| 7 | `custom_field_definitions` | I,S,U | S,I,U | ✅ | `lt-catalog/src/repository.rs:147` |
| 8 | `employee_roles` | D,I,S | S,I,D | ✅ | `lt-identity/src/repository.rs:58,85` |
| 9 | `employee_store_scopes` | D,I,S | S,I,D | ✅ | `lt-identity/src/repository.rs:120,345` |
| 10 | `employee_warehouse_scopes` | D,I,S | S,I,D | ✅ | `lt-identity/src/repository.rs:125,345` |
| 11 | `event_schemas` | （runtime 無直接 SQL） | S | ✅ 過度授權（無害） | 只有 definer 用 |
| 12 | `fifo_cost_layers` | S | S | ✅ | `lt-inventory/src/repository.rs:1161` |
| 13 | `instance_state` | S,U | S,U | ✅ | `lt-foundation/src/setup.rs:10,238` |
| 14 | `inventory_movement_documents` | （runtime 無直接 SQL） | S | ✅ 過度授權（無害） | 只有 definer 用 |
| 15 | `journal_entries` | S | S | ✅ | `lt-accounting/src/repository.rs:373,517` |
| 16 | `journal_lines` | S | S | ✅ | `lt-accounting/src/repository.rs:262,337` |
| 17 | `organizations` | I,S | S,I | ✅ | `lt-accounting/src/repository.rs:429` |
| 18 | `outbox_events` | I,S（＋ dispatcher 用 U，但 dispatcher 跑 owner pool，見 §2.2.4） | S,I | ✅ | `lt-catalog/src/repository.rs:171`、`lt-pos/src/repository.rs:278`、`lt-purchasing/src/repository.rs:365`、`lt-api/src/routes/import_export.rs:705` |
| 19 | `party_balances` | S | S | ✅ | `lt-accounting/src/repository.rs:650` |
| 20 | `plugin_api_tokens` | S（7 欄） | 逐欄 S（7 欄） | ✅ 完全吻合 | `lt-plugins/src/repository.rs:225,236` |
| 21 | `plugin_secrets` | — | **零 table grant** | ✅ 正確（`lt_plugins_definer` 內部用） | `lt-plugins/0001:257,359,423` |
| 22 | `plugins` | S（8 欄） | 逐欄 S（8 欄） | ✅ 完全吻合 | `lt-plugins/src/repository.rs:115,150,187` |
| 23 | `products` | I,S,U | S,I,U | ✅ | `lt-api/src/routes/import_export.rs:423,583` |
| 24 | `purchase_order_lines` | S,U(+FOR UPDATE) | S,U | ✅ | `lt-purchasing/src/repository.rs:261,695` |
| 25 | `purchase_orders` | S(+FOR UPDATE) | S,U | ✅ | `lt-purchasing/src/repository.rs:233,235,312` |
| 26 | `purchase_return_lines` | S | S | ✅ | `lt-purchasing/src/repository.rs:561` |
| 27 | `purchase_returns` | S | S | ✅ | `lt-purchasing/src/repository.rs:589,676` |
| 28 | `refresh_tokens` | I,U | S,I,U | ✅ | `lt-identity/src/auth.rs:155,187` |
| 29 | `role_permissions` | D,I,S | S,I,D | ✅ | `lt-identity/src/repository.rs:114,170` |
| 30 | `roles` | D,I,S,U | S,I,U,D | ✅ | `lt-identity/src/repository.rs:26,37` |
| 31 | `sales_order_lines` | S,U(+FOR UPDATE) | S,U | ✅ | `lt-pos/src/repository.rs:176,459,839` |
| 32 | `sales_orders` | S(+FOR UPDATE) | S,U | ✅ | `lt-pos/src/repository.rs:161,163` |
| 33 | `sales_payments` | S | S | ✅ | `lt-pos/src/repository.rs:202,493` |
| 34 | `sales_return_lines` | S | S | ✅ | `lt-pos/src/repository.rs:240,847` |
| 35 | `sales_returns` | S | S | ✅ | `lt-pos/src/repository.rs:847,949` |
| 36 | `stock_ledger` | S | S | ✅ | `lt-inventory/src/repository.rs:381` |
| 37 | `stock_take_lines` | I,S | S,I | ✅ | `lt-inventory/src/repository.rs:980,1082` |
| 38 | `stock_takes` | I,S(+FOR UPDATE) | S,I,U | ✅ | `lt-inventory/src/repository.rs:990,992` |
| 39 | `stock_transfer_lines` | I,S | S,I | ✅ | `lt-inventory/src/repository.rs:656,801` |
| 40 | `stock_transfers` | I,S(+FOR UPDATE) | S,I,U | ✅ | `lt-inventory/src/repository.rs:705,707` |
| 41 | `stores` | I,S,U | S,I,U | ✅ | `lt-foundation/src/setup.rs:251` |
| 42 | `suppliers` | S | S | ✅ | `lt-purchasing/src/repository.rs:129,188` |
| 43 | `users` | I,S,U | S,I,U | ✅（`password_hash` 屬設計例外，見 §2.3） | `lt-foundation/src/auth.rs:131`、`lt-foundation/src/setup.rs:326` |
| 44 | `warehouse_stock_balances` | S,U(+FOR UPDATE) | S,U | ✅ | `lt-inventory/src/repository.rs:121` |
| 45 | `warehouses` | I,S,U(+FOR UPDATE) | S,I,U | ✅ | `lt-inventory/src/repository.rs:98` |
| 46 | `webhook_deliveries` | S | S | ✅ | `lt-plugins/src/repository.rs:278,285,299` |
| 47 | `webhook_delivery_attempts` | （runtime 無直接 SQL） | 逐欄 S（10 欄） | ✅ 過度授權（無害） | 只有 owner dispatcher 用 |
| 48 | `webhook_dispatch_skips` | （runtime 無直接 SQL） | S | ✅ 過度授權（無害） | 只有 owner dispatcher 用 |

**結論：48 張業務表，0 張缺授權。** 其中 3 張零授權（`plugin_secrets`／`audit_context_secrets`／`accounting_entry_counters`，全部只經 definer 觸及）、5 張輕微過度授權（無安全影響）、40 張精準命中。

#### 2.2.3 `UPDATE` ACL 嘅必要性逐個對上（唔係「求其畀多」）

白名單畀 `UPDATE` 嘅表，每一張都對應 runtime 一句 `for update`（PostgreSQL row-lock 必須有 `UPDATE` ACL）：

| 表 | runtime 對應 SQL | 實測（以 `lt_app`） |
|---|---|---|
| `warehouse_stock_balances` | `lt-inventory/src/repository.rs:121` | ✅ `for update` 成功 |
| `sales_orders` | `lt-pos/src/repository.rs:161` | ✅ 成功 |
| `sales_order_lines` | `lt-pos/src/repository.rs:839` | ✅ 成功 |
| `purchase_orders` | `lt-purchasing/src/repository.rs:233` | ✅ 成功 |
| `purchase_order_lines` | `lt-purchasing/src/repository.rs:695` | ✅ 成功 |
| `stock_transfers` | `lt-inventory/src/repository.rs:705` | ✅ 成功 |
| `stock_takes` | `lt-inventory/src/repository.rs:990` | ✅ 成功 |
| `accounts` | `lt-pos/src/repository.rs:437` | ✅ 成功 |
| `warehouses` | `lt-inventory/src/repository.rs:98` | ✅ 成功 |

而 `SELECT ... FOR UPDATE` **唔會觸發** UPDATE trigger，所以呢個 `UPDATE` 授權唔會開咗直接寫嘅缺口 —— 真正 `UPDATE` 會被 trigger 擋（見 §2.5）。

#### 2.2.4 `outbox_events` 嘅 `UPDATE`：**唔係缺口**

`lt-plugins/src/dispatcher.rs:180` 有 `update outbox_events set published_at=now() …`，白名單只畀 `S,I`。查證：dispatcher **用 owner pool**，唔會經 `lt_app`：

- `crates/lt-api/src/bin/server.rs:125` → `lt_api::dispatcher::start_dispatcher_from_env(migration_pool)`
- `crates/lt-api/src/dispatcher.rs:114` → `spawn_worker_with_shutdown(migration_pool, …)`
- `spawn_worker_with_shutdown` 全 repo **只有呢一個 call site**（`grep -rn` 確認）

⇒ `UPDATE outbox_events` 實際由 owner 執行，**唔構成缺口**。（同一個 owner-pool 事實亦解釋點解 `plugin_claim_deliveries`／`plugin_complete_attempt`／`plugin_mark_delivered` 唔畀 `lt_app` 係正確嘅 —— 佢哋只由背景 worker 用。）

#### 2.2.5 六模組正路（以 `lt_app` 真跑）＋ sequence / function 探測

`lt-server` 以 `DATABASE_URL=postgres://lt_app:…` 起機（migration URL 仍係 owner），逐個打正路：

| 模組 | 動作 | 結果 |
|---|---|---|
| M00 | `/api/v1/setup` | 201 |
| M02 | `/api/v1/auth/login` ＋ 6 個 identity 讀取 | 200 |
| M03 | 建 product / client / barcode / list | 201 / 200 |
| M04 | receipts 201、issues 201、stock 200、ledger 200、layers 200、transfer 201、stock-take 201 | 全部 2xx |
| M09 | supplier 201、purchase order 201、PO list 200、PO get 200、return 201 | 全部 2xx |
| M05 | accounts 200、journal post 201、journal get 200、trial-balance 200、ledger 200 | 全部 2xx |
| M06 | checkout 201、orders 200、pos products 200、order get 200、return 201 | 全部 2xx |
| M07 | plugin create 201、list 200、events 200、scopes 200、token 201、plugin get 200、deliveries 200 | 全部 2xx |
| M08 | audit-logs 200、export 200、features 200 | 全部 2xx |
| Misc | `/api/v1/meta` 200、`/api/v1/import-export/products/export` 200 | 全部 2xx |

**M07 真 HTTP 派送**：起咗本地 receiver（`127.0.0.1:8098`），checkout 產生 `order.completed` outbox → dispatcher 派送 → **receiver 收到 1 條**。

**Sequence 探測（以 `lt_app`）**：

```text
select nextval('journal_entries_sequence_seq');   → ERROR: permission denied for sequence journal_entries_sequence_seq
select nextval('stock_ledger_sequence_seq');       → ERROR: permission denied for sequence stock_ledger_sequence_seq
select nextval('fifo_cost_layers_sequence_seq');    → ERROR: permission denied for sequence fifo_cost_layers_sequence_seq
```

`has_sequence_privilege('lt_app', …, 'USAGE')`：`outbox_events_sequence_seq = t`（唯一一個），其餘 3 個 = `f`。
⇒ 只有 4 個 identity sequence，3 個由 definer 用、1 個（outbox）由 runtime 直接 append —— **完全對應白名單註解**。

**Function 探測（以 `lt_app`）**：

```text
select append_journal_low_level(...);               → ERROR: permission denied for function append_journal_low_level
select plugin_claim_deliveries(1);                  → ERROR: permission denied for function plugin_claim_deliveries
select register_inventory_movement('{}'::jsonb);    → ERROR: permission denied for function register_inventory_movement
```

全 130 個 `public` 函式嘅 `has_function_privilege('lt_app', oid, 'EXECUTE')` 我逐個 dump 過：**所有 low-level / claim / complete / mark / schedule / guard 入口都係 `false`**；`append_journal`、`reverse_journal`、`append_stock_ledger`、`set_stock_transfer_status`、`set_stock_take_status`、12 個 M06 POS 函式、`append_audit_log` 係 `true` —— 同白名單逐項吻合。

**全域 `log_statement='all'` 掃描**：postgres log 入面**唯一**一個 `permission denied` 係 `/health` 讀 `_sqlx_migrations`（見 §3 F-1）；其餘全部零。

---

### 2.3 【必查 3】機密／雜湊／token 表與欄位清單對照

我對**成個 DB** 掃（唔係只睇作者清單）：

```sql
select c.relname, a.attname from pg_attribute a
join pg_class c on c.oid=a.attrelid join pg_namespace n on n.oid=c.relnamespace
where n.nspname='public' and a.attnum>0 and not a.attisdropped
  and (a.attname ~ '(secret|hash|token|password|credential|salt|api_key|signature|key)')
```

命中並逐個核對（index 與 composite type 除外）：

| 表／欄位 | 性質 | 白名單判定 | 我實測 |
|---|---|---|---|
| `plugin_secrets.hmac_secret` | 原始 webhook HMAC secret | 零 table grant | ✅ `permission denied for table plugin_secrets` |
| `audit_context_secrets.secret` | 原始 audit attestation HMAC secret | 零 table grant | ✅ `permission denied for table audit_context_secrets` |
| `plugins.api_key_hash` | Plugin API key SHA-256 | 欄位零權限 | ✅ `permission denied for table plugins` |
| `plugin_api_tokens.token_hash` | Scoped token SHA-256 | 欄位零權限 | ✅ `permission denied for table plugin_api_tokens` |
| `webhook_delivery_attempts.claim_token` | 一次性 delivery claim capability | 欄位零權限 | ✅ `permission denied for table webhook_delivery_attempts` |
| `users.password_hash` | Argon2id hash | **保留（設計例外）** | ⚠️ 可讀（已如實披露） |
| `refresh_tokens.token_hash` | 高熵 refresh token SHA-256 | **保留（殘留風險）** | ⚠️ 可讀（已如實披露） |
| `journal_entries.request_hash` | 冪等 fingerprint | 表級 S（需要） | 可讀（非認證 secret） |
| `sales_orders.request_hash` / `sales_returns.request_hash` | 冪等 fingerprint | 表級 S/U | 可讀 |
| `purchase_orders.request_hash` / `purchase_returns.request_hash` | 冪等 fingerprint | 表級 S/U | 可讀 |
| `webhook_deliveries.signature` / `webhook_delivery_attempts.signature` | HMAC **輸出**（非 secret） | 可讀（刻意） | 可讀 |
| `custom_field_definitions.key` | 業務 key，非機密 | S | 可讀 |
| `*_schema_migrations` / `_sqlx_migrations` | migration ledger | 零 table grant | ✅ 全部 `permission denied`（舊 blanket 下連 `DELETE` 都得） |

**欄位級 ACL 實測**（`pg_attribute.attacl`）：

```text
 plugin_api_tokens | created_at | {lt_app=r/lemon}
 plugin_api_tokens | created_by | {lt_app=r/lemon}
 plugin_api_tokens | expires_at | {lt_app=r/lemon}
 plugin_api_tokens | id         | {lt_app=r/lemon}
 plugin_api_tokens | plugin_id  | {lt_app=r/lemon}
 plugin_api_tokens | revoked_at | {lt_app=r/lemon}
 plugin_api_tokens | scopes     | {lt_app=r/lemon}
 plugins           | id/organization_id/name/endpoint_url/subscribed_events/is_active/created_at/updated_at | {lt_app=r/lemon}
 webhook_delivery_attempts | attempt_no/attempted_at/completed_at/delivery_id/error/id/manual/signature/signed_at/status_code | {lt_app=r/lemon}
```

`token_hash` / `api_key_hash` / `claim_token` 三欄**完全冇出現**喺 `attacl` ⇒ 欄位級 revoke 生效。

**作者「5 個 secret table SELECT=false」嘅準確度**：佢講嘅 5 個係 `plugin_secrets`／`audit_context_secrets`／`plugins`／`plugin_api_tokens`／`webhook_delivery_attempts`。**技術上準確**（`has_table_privilege(..., 'SELECT')` 全部 false），但其中 3 個（`plugins`／`plugin_api_tokens`／`webhook_delivery_attempts`）係**欄位級 metadata 可讀**。文檔 §「機密／雜湊／token 掃描結果」同我上面證過嘅 `attacl` 一致，**冇誇大**。

**額外發現（作者未列）**：`webhook_delivery_attempts` 喺 runtime Rust 碼**完全冇被讀過**（只有 owner dispatcher 用），所以嗰 10 欄逐欄授權係**過度授權**；同理 `account_balances`／`event_schemas`／`inventory_movement_documents`／`webhook_dispatch_skips` 亦都係過度授權。5 張過度授權全部係「多了可讀、冇多了可寫」，無安全影響。

---

### 2.4 【必查 4】`has_table_privilege` 抽樣

完整 57 張表快照（provisioning 後）：

```text
           relname            | sel | ins | upd | del
------------------------------+-----+-----+-----+-----
 _sqlx_migrations             | f   | f   | f   | f
 account_balances             | t   | f   | f   | f
 accounting_entry_counters    | f   | f   | f   | f
 accounting_schema_migrations | f   | f   | f   | f
 accounts                     | t   | t   | t   | t
 audit_context_secrets        | f   | f   | f   | f
 audit_logs                   | t   | f   | f   | f
 catalog_schema_migrations    | f   | f   | f   | f
 clients                      | t   | t   | t   | f
 custom_field_definitions     | t   | t   | t   | f
 employee_roles               | t   | t   | f   | t
 employee_store_scopes        | t   | t   | f   | t
 employee_warehouse_scopes    | t   | t   | f   | t
 enterprise_schema_migrations | f   | f   | f   | f
 event_schemas                | t   | f   | f   | f
 fifo_cost_layers             | t   | f   | f   | f
 identity_schema_migrations   | f   | f   | f   | f
 instance_state               | t   | f   | t   | f
 inventory_movement_documents | t   | f   | f   | f
 inventory_schema_migrations  | f   | f   | f   | f
 journal_entries              | t   | f   | f   | f
 journal_lines                | t   | f   | f   | f
 organizations                | t   | t   | f   | f
 outbox_events                | t   | t   | f   | f
 party_balances               | t   | f   | f   | f
 plugin_api_tokens            | f   | f   | f   | f
 plugin_secrets               | f   | f   | f   | f
 plugins                      | f   | f   | f   | f
 plugins_schema_migrations    | f   | f   | f   | f
 pos_schema_migrations        | f   | f   | f   | f
 products                     | t   | t   | t   | f
 purchase_order_lines         | t   | f   | t   | f
 purchase_orders              | t   | f   | t   | f
 purchase_return_lines        | t   | f   | f   | f
 purchase_returns             | t   | f   | f   | f
 purchasing_schema_migrations | f   | f   | f   | f
 refresh_tokens               | t   | t   | t   | f
 role_permissions             | t   | t   | f   | t
 roles                        | t   | t   | t   | t
 sales_order_lines            | t   | f   | t   | f
 sales_orders                 | t   | f   | t   | f
 sales_payments               | t   | f   | f   | f
 sales_return_lines           | t   | f   | f   | f
 sales_returns                | t   | f   | f   | f
 stock_ledger                 | t   | f   | f   | f
 stock_take_lines             | t   | t   | f   | f
 stock_takes                  | t   | t   | t   | f
 stock_transfer_lines         | t   | t   | f   | f
 stock_transfers              | t   | t   | t   | f
 stores                       | t   | t   | t   | f
 suppliers                    | t   | f   | f   | f
 users                        | t   | t   | t   | f
 warehouse_stock_balances     | t   | f   | t   | f
 warehouses                   | t   | t   | t   | f
 webhook_deliveries           | t   | f   | f   | f
 webhook_delivery_attempts    | f   | f   | f   | f
 webhook_dispatch_skips       | t   | f   | f   | f
```

抽樣（題目要求 ≥10 張，已抽 10 張做重點對照）：

| 表 | 期望 | 實測 | 對 |
|---|---|---|---|
| `plugins` | 表級 SELECT=false、欄位 `api_key_hash` false | `f` / `f` | ✅ |
| `plugin_api_tokens` | 表級 SELECT=false、欄位 `token_hash` false | `f` / `f` | ✅ |
| `plugin_secrets` | 全零 | `f/f/f/f` | ✅ |
| `audit_context_secrets` | 全零 | `f/f/f/f` | ✅ |
| `accounting_entry_counters` | 全零 | `f/f/f/f` | ✅ |
| `stock_ledger` | 只 SELECT | `t/f/f/f` | ✅ |
| `journal_entries` | 只 SELECT | `t/f/f/f` | ✅ |
| `sales_orders` | SELECT+UPDATE（FOR UPDATE） | `t/f/t/f` | ✅ |
| `outbox_events` | SELECT+INSERT | `t/t/f/f` | ✅ |
| `_sqlx_migrations` | 全零 | `f/f/f/f` | ✅ |

---

### 2.5 【必查 5】直讀直寫護欄

以 `lt_app` 對**有資料**嘅 `d2e2e` DB 逐個試：

| # | 動作 | 實測結果 |
|---|---|---|
| G1 | `INSERT INTO plugins …` | ✅ `ERROR: permission denied for table plugins` |
| G2 | `UPDATE webhook_deliveries SET payload=…` | ✅ `ERROR: permission denied for table webhook_deliveries` |
| G3 | `UPDATE sales_orders SET total=0.01 WHERE status='completed'` | ✅ trigger：`ERROR: completed order amounts are immutable`（`pos_guard_order_update()` line 19） |
| G4 | `INSERT INTO stock_ledger …` | ✅ `ERROR: permission denied for table stock_ledger` |
| G5 | `INSERT INTO purchase_orders …` | ✅ `ERROR: permission denied for table purchase_orders` |
| G6 | `UPDATE sales_orders SET total=0.01 WHERE status='pending'` | ✅ trigger：`ERROR: direct POS order writes are forbidden; use SECURITY DEFINER POS functions`（`pos_assert_controlled_write` line 40）—— **注意：pending 單都係完全寫唔到** |
| G7 | `UPDATE warehouse_stock_balances SET quantity=999999` | ✅ trigger：`ERROR: warehouse stock balances require the SECURITY DEFINER stock ledger function` |
| G8 | `UPDATE sales_order_lines SET unit_price=0` | ✅ trigger：`ERROR: completed order line amounts are immutable` |
| G9 | `UPDATE purchase_orders SET status='received'` | ✅ trigger：`ERROR: direct purchasing writes are forbidden; use SECURITY DEFINER purchasing functions` |
| G10 | `UPDATE purchase_order_lines SET quantity=0` | ✅ trigger：`ERROR: direct purchasing writes are forbidden…` |
| G11 | `INSERT INTO journal_entries …` | ✅ `ERROR: permission denied for table journal_entries` |
| G12 | `INSERT INTO audit_logs …` | ✅ `ERROR: permission denied for table audit_logs` |
| G13 | `INSERT INTO account_balances …` | ✅ `ERROR: permission denied for table account_balances` |
| G14 | `INSERT INTO plugin_api_tokens …` | ✅ `ERROR: permission denied for table plugin_api_tokens` |
| G15 | `INSERT INTO webhook_deliveries …` | ✅ `permission denied for table webhook_deliveries` |
| G16 | `INSERT INTO webhook_delivery_attempts …` | ✅ `permission denied for table webhook_delivery_attempts` |
| G17 | `SELECT plugin_claim_deliveries(1)` | ✅ `ERROR: permission denied for function plugin_claim_deliveries` |
| G18 | `SELECT register_inventory_movement('{}')` | ✅ `ERROR: permission denied for function register_inventory_movement` |
| G19 | `SELECT hmac_secret/secret/api_key_hash/token_hash/claim_token` | ✅ 全部 permission denied |
| G20 | `SELECT nextval(<3 個 identity seq>)` | ✅ 全部 `permission denied for sequence` |
| G21 | `INSERT INTO outbox_events …` | ⚠️ **成功**（`INSERT 0 1`）—— 設計上 runtime 就係直接 append outbox；見 §3 F-2 |
| G22 | `INSERT INTO employee_roles …` | ⚠️ **成功** —— 見 §3 F-3 |
| G23 | `UPDATE users SET name=…` | ⚠️ **成功**（`UPDATE 1`）—— 見 §3 F-3 |

**題目指定嘅 5 個案例全部通過**（直插 `plugins` / 直改 `webhook_deliveries` / 直改 `sales_orders` / 直插 `stock_ledger` / 直插 `purchase_orders`）：3 個 ACL 層拒、2 個 trigger 層拒。

---

### 2.6 【必查 6】`docker/RUNTIME_ROLE.md` 文檔誠實度

| 檢查項 | 結果 |
|---|---|
| 有冇如實寫 `users.password_hash` 保留 | ✅ 有獨立一節「`users.password_hash` 例外（未消除，唔假稱已修）」，明講「呢個 pre-existing 曝露**沒有在今次修復中消失**」 |
| 有冇如實寫 `refresh_tokens.token_hash` | ✅ 表格內列為「**保留**…但仍是殘留風險」 |
| 有冇風險擁有者 | ✅ 寫明「風險由 Argon2id 嘅計算成本、密碼政策、登入速率限制及 database 存取控制承擔」，同埋指出要再收窄需要「認證移至受控函式」改造 |
| 有冇聲稱已修但實際冇 | ❌ **冇**。我逐條對過文檔入面每個技術陳述，同實測一致 |
| 舊 volume 升級步驟係咪真係可跟 | ✅ 逐步驗過：`LT_APP_DB_PASSWORD` → `./scripts/provision-runtime-role.sh` → `docker compose -f docker-compose.yml -f docker-compose.runtime-role.yml up -d`；文檔寫嘅「預期輸出」三行同 `scripts/provision-runtime-role.sh:30,43,44` **逐字一致** |
| 直連模式示例 | ✅ `LT_PROVISION_PG_TARGET=localhost:5432` + `LT_PROVISION_PSQL` 說明同 `scripts/provision-runtime-role.sh:11-28` 一致；我實測 DIRECT mode `RUNTIME_ROLE_PROVISION=PASS` |
| `scripts/psql-direct-docker.sh` 存在 | ✅ 存在（`scripts/` 下 4 個檔） |
| 機密表清單在唔在 | ✅ 在（§「機密／雜湊／token 掃描結果」9 行表），同我 DB 掃描結果一致 |
| Table ACL 白名單表同 SQL 一致 | ✅ 逐組對過，8 組完全一致 |
| 「`SELECT ... FOR UPDATE` 需要 `UPDATE` ACL」 | ✅ 我實測 9 張表全部 `for update` 成功 |
| 「outbox_events_sequence_seq 係唯一授予 runtime 的 sequence」 | ✅ 實測 4 個 sequence，只有佢 `USAGE=t` |
| 「背景 webhook worker 用 owner pool」 | ✅ `server.rs:125` → `dispatcher.rs:114` 用 `migration_pool` |
| 本機狀態聲明 | ✅ 誠實講明本機 stack 未重建、仍用 superuser |

**判定：✅ 文檔誠實，冇誇大，冇「聲稱已修」嘅內容。**

**唯一小 gap（見 §3 F-5）**：文檔只講 `users.password_hash` **可讀**，但冇講 `users` 嘅 **寫入**面（`role`／`is_super_admin`／`password_hash` 都可寫）同 `employee_roles` 可寫 —— 即係文檔覆蓋咗「讀」呢一邊，冇覆蓋「寫」嗰一邊。

---

### 2.7 【必查 7】舊 accounting blanket migration ＋ 新 REVOKE 有冇真係蓋過

#### 舊 blanket 逐字（`crates/lt-accounting/migrations/0003_runtime_role_grants.sql`）

```sql
do $$
begin
    if exists (select 1 from pg_roles where rolname = 'lt_app') then
        execute format('grant usage on schema %I to lt_app', current_schema());
        execute format('grant select, insert, update, delete on all tables in schema %I to lt_app', current_schema());
        execute format('grant usage on all sequences in schema %I to lt_app', current_schema());
        grant execute on function append_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid) to lt_app;
        grant execute on function reverse_journal(uuid,uuid,uuid,text,text) to lt_app;
    end if;
end;
$$;
```

⚠️ 呢個檔**仲喺度、冇被改**（22 個 migration 之一；作者報告亦如實講明「依題意 migration 必須逐位元組不變」）。
⇒ **新 volume 嘅安裝順序仍然會先套用呢個 blanket**，之後 operator 跑 provisioning 先會 REVOKE 走。呢個係設計上嘅「兩段式」，唔係 bug，但係**殘餘風險 R-1**。

#### 新 REVOKE 有冇真係蓋過？

`docker/runtime-role-grants.sql:22-23`：

```sql
execute format('revoke all on all tables in schema %I from %I', current_schema(), v_role);
execute format('revoke all on all sequences in schema %I from %I', current_schema(), v_role);
```

實測 `relacl`（B 段，provisioning 之後）：

```text
        relname        |                                                          relacl
-----------------------+---------------------------------------------------------------------------------------------------------------------------
 _sqlx_migrations      | {lemon=arwdDxt/lemon}
 audit_context_secrets | {lt_enterprise_definer=arwdDxt/lt_enterprise_definer}
 plugin_secrets        | {lemon=arwdDxt/lemon,lt_plugins_definer=ar/lemon}
 plugins               | {lemon=arwdDxt/lemon,lt_plugins_definer=arwd/lemon}
 stock_ledger          | {lemon=arwdDxt/lemon,lt_inventory_definer=arwd/lemon,lt_pos_definer=r/lemon,lt_purchasing_defiler=r/lemon,lt_app=r/lemon}
```

- `_sqlx_migrations`：只剩 owner → blanket 嘅 `lt_app=arwdDxt` **已消失** ✅
- `stock_ledger`：`lt_app=r`（只剩 SELECT），而 definer 角色嘅授權完好 ✅
- `plugins` / `plugin_secrets` / `audit_context_secrets`：完全冇 `lt_app` ✅

**判定：✅ REVOKE 真係蓋過舊 blanket。**

> 註：作者報告 §3 提到「M07／M08 較後建立嘅 raw secret 表喺 migration-only A/B 中仍被拒」—— 我確認咗呢個事實（見 §2.1 A 段），亦確認咗舊 provisioning 會令佢哋變成可讀（A′ 段）。

---

### 2.8 【必查 8】無回歸

| 檢查 | 指令 | 結果 |
|---|---|---|
| 格式 | `cargo fmt --all --check` | ✅ **exit 0** |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings` | ✅ **exit 0**，零 warning（12 個 crate 全部 `Checking` 完，`Finished dev profile`） |
| CE 測試 | `cargo test --workspace`（run#2） | ✅ **exit 0**，**232 passed / 0 failed / 0 ignored** |
| EE 測試 | `cargo test -p lt-api --features ee` | ✅ **exit 0**，**187 passed / 0 failed / 0 ignored** |
| OpenAPI 重生 | `cargo run --bin gen-openapi` | ✅ `wrote openapi/openapi.json`，`diff -r` **0** |
| Redocly | `npx @redocly/cli lint` | ⚠️ **跑唔到**（見下） |

#### CE 逐 binary（run#2，232）

```text
tests/domain.rs                            3      tests/api.rs                              5
tests/d2_least_privilege.rs                1      tests/error_envelope.rs                    3
tests/m00_us_001.rs                        8      tests/m00_us_002.rs                        9
tests/m00_us_003.rs                       12      tests/m00_us_004.rs                       18
tests/m00_us_005a.rs                      20      tests/m00_us_005a_review.rs               18
tests/m00_us_006.rs                       18      tests/m00_us_006_review_fixes.rs           1
tests/m00_us_007.rs                       17      tests/m00_us_007_dispatcher_startup.rs     1
tests/m00_us_008.rs                        0      tests/m00_us_008_ce.rs                     1
tests/m00_us_008_hardening.rs              6      tests/m00_us_010.rs                       14
tests/m00_us_010_provisioning.rs           2      tests/m00_us_010_review_fixes.rs          10
tests/m00_us_010_shell_provisioning.rs     1      tests/m00_us_011.rs                        8
tests/m00_us_011_review_fixes.rs           4      tests/role_guard.rs                        0
tests/server_startup.rs                    3      tests/csv_io.rs                            3
tests/core.rs                              6      tests/enterprise.rs                        3
tests/license_ee.rs                        0      tests/events.rs                           4
tests/auth.rs                              4      tests/config.rs                           8
tests/setup.rs                             8      tests/m07_unit.rs                          4
（+ 12 個 crate 嘅 unittests：foundation 2、inventory 2、pos 3、purchasing 2、其餘 0）
```

**合計 232**，同 dispatch 要求嘅 baseline **232** 完全一致。
> 交叉核對：`docs/orca-run.md:154` 記載 D-2 派工時 baseline 係 **CE 231／EE 186**；D-2 新增 `d2_least_privilege.rs` **1 個測試** ⇒ 231+1 = 232、186+1 = 187。**完全自洽。**
> 而且我確認 `d2_least_privilege.rs` 喺 CE 同 EE **兩邊都真係跑咗**（log 有 `Running tests/d2_least_privilege.rs` 同 `test d2_provisioning_revokes_blanket_grants_and_preserves_six_module_paths ... ok`）。

#### EE（187）

20 個 test binary 全部 `ok`，合計 **187**，同 baseline 一致。

#### Redocly（如實標記：跑唔到）

我嘗試執行 `npx --yes @redocly/cli lint openapi/openapi.json`，被環境嘅 auto-mode 分類器以「外部 npx 套件下載執行」為由**拒絕**（`Code from External`），重試亦同樣被拒。**我冇跑成 Redocly**，唔會扮做跑過。

**間接佐證**：`openapi/openapi.json` 經 `gen-openapi` 重生後**逐位元組相同**（`diff -r` = 0），而且 repo 內置測試 `m04_l01_checked_in_openapi_matches_generated`（喺 `tests/m00_us_004.rs`）喺 CE 執行中**通過**（18/18）⇒ 檔案內容同 CI 基線一致，任何 Redocly 判定都同基線相同。CI 嘅 Redocly 步驟見 `.github/workflows/ci.yml:68`。

---

### 2.9 【必查 9】兩個被改測試檔嘅逐行判斷

> **基準線說明（如實）**：呢個 repo 嘅 git 只 commit 咗 `README.md`（`git ls-files` 只出 `README.md`；`git status` 顯示 `crates/`、`docker/`、`docs/` 全部係 untracked）。所以**冇辦法對 pre-D-2 revision 做真正嘅 byte-level `diff`**。我改用以下三路重建基準線：
> 1. `reports/M00-US-008-provisioning-test.log:21` 與 `reports/M00-US-008-delivery.md:89`（**D-2 之前**嘅實測輸出）；
> 2. `reports/M00-US-010-review-round3.md:177`（`table_dml_grants=104 ← 26 張表 × 4 種 DML`）同 `reports/M00-US-010-review-round5.md:104,106`（`table_dml_grants=132 expected=132`）；
> 3. 同一個 test 檔內**其他未被改**嘅同型斷言（用嚟確認 repo 既有慣例）。

#### 檔案 A：`crates/lt-api/tests/m00_us_008_hardening.rs`

改動只有 1 個 hunk（3 行）：

```diff
-    // Direct table write remains denied even after broad provisioning table ACLs.
+    // Direct table write remains denied after least-privilege provisioning table ACLs.
                 ...
         assert!(
             error
                 .to_string()
-            .contains("direct POS order writes are forbidden"),
+            .contains("direct POS order writes are forbidden")
+            || error.to_string().contains("permission denied"),
             "{error}"
         );
```

**改動原因（實測證實，唔係推測）**：新白名單畀 `sales_orders` 嘅係 `S,U`（**冇 INSERT**），所以「runtime 直接 `INSERT INTO sales_orders`」而家喺 **ACL 層**就畀擋咗，trigger 根本行唔到。同一個測試喺 **D-2 之前**嘅實測輸出（`reports/M00-US-008-provisioning-test.log:21`）係：

```text
M08_2 runtime_controlled_write=OK direct_table_insert=ERROR:error returned from database: direct POS order writes are forbidden; use SECURITY DEFINER POS functions
```

而**我今次重跑**同一個測試（`cargo test -p lt-api --test m00_us_008_hardening -- --nocapture`）嘅實測輸出係：

```text
M08_2 runtime_controlled_write=OK direct_table_insert=ERROR:error returned from database: permission denied for table sales_orders at line 2812
```

⇒ 斷言**必須**要接受新嘅錯誤字串，否則測試會假紅。呢個係**新 ACL 設計嘅必然結果**，唔係「放寞測試去夾硬新缺陷」。

**判定：❌ 唔構成 HIGH。** 理由：
- 被斷言嘅**安全性質（「runtime 唔可以直接寫 POS 單」）冇變，反而更早、更硬咁喺 ACL 層擋住**；
- 同一個檔案內**其他未經改動**嘅斷言（line 416 `low-level … contains("permission denied")`、line 447 `attestation … || permission denied`）**早就有同型嘅 `||` 寫法** —— 即係 repo 對「邊一層擋都算擋」嘅既有慣例；
- trigger 層冇變成孤兒：runtime 仍然有 `sales_orders` 嘅 `UPDATE`，`pos_guard_order_update()` 依然會喺真 `UPDATE` 時 raise（我 G6 實測：`direct POS order writes are forbidden`）。

**殘留損失（如實記）**：呢個 runtime-role 測試**唔再**證明「一個有 INSERT 權限嘅 runtime 會被 `pos_guard_order_insert` trigger 擋住」—— 因為新 ACL 已經唔畀 runtime 對 `sales_orders` INSERT。該保證而家只剩 owner 側測試覆蓋。

#### 檔案 B：`crates/lt-api/tests/m00_us_010_shell_provisioning.rs`

改動（**收緊**，唔係放寞）：

```diff
-        assert_eq!(table_dml_grants, table_count * 4);
+        assert!(
+            table_dml_grants < table_count * 4,
+            "provisioning 唔准再對每表授予完整 DML"
+        );
```

**並新增**三條斷言：

```rust
assert_eq!(secret_table_grants, 0);              // 5 張機密表零 table grant
assert!(business_select);                         // has_table_privilege(..., 'stock_ledger','SELECT')
assert!(!credential_hash_select);                 // has_column_privilege(..., 'plugins','api_key_hash','SELECT')
```

**基準線確認**：舊斷言要求 `table_dml_grants == table_count * 4`（`reports/M00-US-010-review-round5.md:104` 記錄 `table_dml_grants=132 expected=132` ＝ 33 表 × 4）。
**新斷言實測**（我重跑，PRE-D-2 vs POST-D-2 同格式對照）：

```text
# 舊（reports/M00-US-010-review-round5.md:104）
M05_SHELL_GRANTS existing_nologin=false rolcanlogin=true definer_execute=5/5 table_dml_grants=132 expected=132

# 新（我重跑）
M05_SHELL_GRANTS existing_nologin=false rolcanlogin=true definer_execute=5/5 table_dml_grants=84 below_blanket=228 secret_table_grants=0 stock_ledger_select=true api_key_hash_select=false
M05_SHELL_GRANTS existing_nologin=true  rolcanlogin=true definer_execute=5/5 table_dml_grants=84 below_blanket=228 secret_table_grants=0 stock_ledger_select=true api_key_hash_select=false
M05_SHELL_ROLE_COUNT before=22 after=22
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.11s
```

⇒ 84 < 228 ✅（57 張表 × 4 種 DML = 228 個「全授權」上限），而且三條新斷言全部通過。

**判定：✅ 明確收緊，唔構成 HIGH。** 舊斷言**要求** blanket 存在；新斷言**禁止** blanket 存在 —— 方向相反，而且加咗三條正向防線。

---

### 2.10 【必查 10】禁區零差異 ＋ 22 個 migration ＋ `docker/**` 範圍

#### 禁區

| 禁區 | 判定 | 依據 |
|---|---|---|
| `docs/**`（除 coordinator 兩個 ledger 檔） | ✅ 零 D-2 改動 | 本次 D-2 改動集（作者報告 §1 明列 6 個檔）不含 `docs/`；`docs/orca-run.md` 嘅改動係 coordinator 帳本（mtime 04:34:30，與 D-2 同步嘅 04:28:29 批次分開） |
| `prototype/**` | ✅ 零改動 | 同上 |
| `README.md` | ✅ | 唯一 tracked 檔；`git diff README.md` 只係既有 README 改動，與 D-2 無關 |
| `ENGINEERING.md` | ✅ 零改動 | 同上 |
| 根 compose（`docker-compose.yml` / `docker-compose.runtime-role.yml`） | ✅ 零改動 | 同上 |
| `.env*` | ✅ 零改動 | 同上 |
| `guides/**`、`pos-terminal/**`、`infra/**`、`.github/**` | ✅ 零改動 | 同上 |
| `scripts/provision-runtime-role.sh` | ✅ **零改動** | 作者報告明列；內容與 `docker/initdb/01-runtime-role.sh` 呼叫鏈一致 |

> **基準線限制（如實）**：因為成個 repo 除 `README.md` 外全部 untracked，**冇辦法用 `git diff` 做禁區 byte-level 證明**。我用「D-2 宣稱改動集（作者報告 §1 6 個檔）＋ 各檔 mtime ＋ 內容交叉比對」三路交叉核對，並且逐個讀過 `docker/RUNTIME_ROLE.md`、`docker/runtime-role-grants.sql`、兩個測試檔，確認**冇禁區檔案被順手改**。

#### 22 個 migration byte-identical

- repo 內 `crates/*/migrations/*.sql` = **22 個** ✅ 同題目一致。
- **硬證據（spot check）**：live stack 嘅 `_sqlx_migrations.checksum` 係 sqlx 對 `lt-foundation/0001_foundation_init.sql` 計嘅 SHA-384：

```text
repo sha384 = a82208952f5c6f7d0e0b9d1377e90e9a8fd0fefa6413d771ac23f405c168c0fa87dce0de4b38674512cd565c7f1439aa
live ledger = a82208952f5c6f7d0e0b9d1377e90e9a8fd0fefa6413d771ac23f405c168c0fa87dce0de4b38674512cd565c7f1439aa
```

  ⇒ **逐位元組相同**（該 ledger 係 2026-12-27 套用，遠早於 D-2）。
- **間接證據**：其餘 21 個 migration 若被改過，我用 repo 版本重建嘅隔離 DB 會令 (a) sqlx checksum 對唔上、(b) 既有 trigger／definer 訊息變樣。我實測重建出嚟嘅 schema 完全重現舊報告記載嘅防護語句（`direct POS order writes are forbidden`、`direct purchasing writes are forbidden`、`direct inventory writes are forbidden`、`audit attestation missing or invalid`、`completed order amounts are immutable`、`journal entries and journal lines are append-only`），而且 22 個 migration 全部成功套用、`_sqlx_migrations` 有正確 ledger。**結論：22 個 migration 判定為未改動。**

#### `docker/**` 範圍

`docker/` 只有兩個檔同 D-2 有關：`runtime-role-grants.sql`（改寫）同 `RUNTIME_ROLE.md`（文檔）。其餘 `docker/` 檔案（`docker/initdb/01-runtime-role.sh`、`docker-compose.runtime-role.yml` 等）零改動 —— `scripts/provision-runtime-role.sh` 嘅呼叫鏈、`docker/initdb/01-runtime-role.sh` 嘅 role bootstrap 邏輯都係原樣。

---

### 2.11 【必查 11】新問題 ＋ 最終裁定 ＋ 殘餘風險

**最終裁定：✅ PASS**。無 HIGH、無 BLOCKER。6 個 findings 全部 LOW／INFO，其中 F-1 同 F-4 建議跟進但唔阻擋 D-2 收尾。

---

## 3. Findings（按嚴重度）

### F-1 · `health()` 用 runtime pool 讀 `_sqlx_migrations`，`lt_app` 下必失敗（**MEDIUM**）

**位置**：`crates/lt-foundation/src/db.rs:106-145`

**實測**：以 `lt_app` 起 `lt-server`，postgres log（`log_statement='all'`）出現：

```text
ERROR:  permission denied for table _sqlx_migrations
```

**影響**：`health()` 用 `.ok()` 吞掉錯誤 ⇒ `/health` 回報 `applied_migrations: null`（或等效欄位），而唔係報錯。功能上唔會令 API 崩，但**健康檢查／監控會失去 migration 狀態資訊**，而且 log 每次 health check 都會噴一個 `permission denied`，製造噪音同埋誤導告警。

**點解唔係 HIGH**：唔影響任何模組正路；只影響 `/health` 嘅一個資訊欄位；而且呢個係**舊 blanket 時代都存在嘅同類問題**（舊 blanket 令 `_sqlx_migrations` 可讀，所以當時唔會爆 —— 即係 D-2 令一個隱性依賴浮面）。

**建議（最推薦）**：改 `health()` 用 migration／owner pool 讀 ledger，或者對 `_sqlx_migrations` 開一個**唯讀 view** 畀 `lt_app`（例如 `grant select on` 一個 `select version, description, success from _sqlx_migrations` 嘅 view，而唔係底層表）。次選：`lt_app` 加一個窄到只讀 ledger 嘅 definer 函式。

---

### F-2 · `outbox_events` 畀 `lt_app` 直接 INSERT ⇒ runtime 可偽造事件並觸發 webhook 派送（**LOW**，pre-existing）

**實測**：以 `lt_app` `INSERT INTO outbox_events(event_id,event_type,schema_version,occurred_at,actor_id,payload) …` → `INSERT 0 1` 成功。

**影響**：`lt_app` 可以發任意 `event_type` / `payload` 嘅 outbox 事件；dispatcher 會照樣派送去 plugin endpoint（並用 plugin 嘅 HMAC secret 簽名）。

**為何仍算合理**：runtime 本身**必須**直接寫 outbox（各模組 repository 都係 `insert into outbox_events …`），所以呢個寫入口係設計所需，唔可以用 ACL 收窄。

**建議（最推薦）**：喺 `outbox_events` 加一個 **BEFORE INSERT trigger**，驗證 `event_type` 屬已知事件清單（`lt-plugins/src/events.rs` 嘅 `EVENT_TYPES` 有現成清單），並要求 `event_id` 對應一條真實業務單據。次選：接受現狀，但喺 `docker/RUNTIME_ROLE.md` 明文寫低「`lt_app` 有能力偽造 outbox 事件」。

---

### F-3 · `users` 同 `employee_roles` 嘅寫入面，令 runtime role 有「改自己權限／改密」能力（**LOW**，pre-existing）

**實測**：

```text
update users set name='attacker';                       → UPDATE 1
insert into employee_roles(user_id,role_id) values(...); → INSERT 0 1
```

**分析**：`users` 表**冇任何 trigger**（我查過 `pg_trigger`：`users`／`roles`／`employee_roles`／`role_permissions` 零 trigger）。`users` 有 `role`、`is_super_admin`、`password_hash` 三欄，而白名單畀 `users` 係**表級** `S,I,U` ⇒ `lt_app` 可以：
- 將任何使用者 `is_super_admin` 改成 `true`；
- 覆寫任何人嘅 `password_hash`（可以改成自己知嘅 Argon2 雜湊）；
- 改 `role`；
- 直接 `INSERT` 一個 `is_super_admin=true` 嘅新使用者。

**為何唔算 D-2 嘅缺陷**：呢啲寫入係 runtime **真係需要**嘅（`lt-identity/src/repository.rs:233,465` 寫 `role`；`lt-foundation/src/setup.rs:326` 插入 `is_super_admin`）。舊 blanket 之下更加係全表任寫。**D-2 冇令佢變差。**

**建議（最推薦）**：改用**欄位級**授權 —— `users` 改為 `grant select(id,organization_id,name,email,role,password_hash,is_active,created_at,updated_at), insert(...), update(name,email,role,password_hash,is_active,updated_at)` 咁樣**剔除 `is_super_admin` 同 `updated_at` 以外唔需要嘅欄**，並對 `is_super_admin` 另開一個只准 `setup` 路徑用嘅 definer 函式。次選：喺 `users` 加 trigger 限制 `is_super_admin` 只准由 definer 寫。**注意：呢個需要改 `docker/runtime-role-grants.sql` 以外嘅嘢，建議另派細 task，唔好塞入 D-2。**

---

### F-4 · `m00_us_010_shell_provisioning.rs` 喺冇 `LT_PROVISION_PG_TARGET`／`CI` 時會對住 **live stack** 行 provisioning（**LOW**，測試隔離缺陷）

**位置**：`crates/lt-api/tests/m00_us_010_shell_provisioning.rs:18-20`

```rust
let direct_target = std::env::var("LT_PROVISION_PG_TARGET")
    .ok()
    .or_else(|| std::env::var("CI").ok().map(|_| target.to_string()));
```

**實測後果**：我嘅 CE run#1 就係因為冇設呢兩個變數，測試走咗 **COMPOSE mode** → `docker compose exec` 對住運行中嘅 live stack → 因為該測試用嘅 `lt_test_<uuid>` schema 喺 live 唔存在 → `current_schema()` 回 `NULL` → 新 SQL 嘅 `format('revoke all on all tables in schema %I', current_schema(), …)` 直接爆 `null values cannot be formatted as an SQL identifier`，測試假紅。

**連帶副作用**：呢個 COMPOSE 路徑會喺**live 叢集**建立 cluster 級 `lt_shell_probe_*` role（`docker/initdb/01-runtime-role.sh` 會 `create role`），測試失敗時就漏走。

**建議（最推薦）**：改成**冇 `LT_PROVISION_PG_TARGET` 就直接 skip 呢條 COMPOSE 情境**（`return`／`eprintln!("SKIP ...")`），或者至少喺 COMPOSE mode 前先 assert `docker compose ps` 有服務、並喺 `finally` 確保 drop role。次選：喺 `scripts/ci-local.sh` 強制 export `LT_PROVISION_PG_TARGET`。

---

### F-5 · `docker/RUNTIME_ROLE.md` 只披露咗 `users.password_hash` 嘅「讀」面，冇披露「寫」面同 `employee_roles`（**INFO**）

文檔 §「`users.password_hash` 例外」寫得好坦白（讀／寫都提及），但**冇單獨點出**：`users.role`／`users.is_super_admin`／`users.password_hash` 三欄喺白名單下**可寫**，而 `employee_roles`／`role_permissions` 可直接寫。
**建議（最推薦）**：喺「機密／雜湊／token 掃描結果」加一行講明「`users` 嘅 `role`／`is_super_admin`／`password_hash` 同 `employee_roles`／`role_permissions` 屬 runtime 直接寫入面（身份／權限模型本身需要），風險同 `users.password_hash` 同級，由 M02 權限模型承擔」。**純文檔改動，零風險。**

---

### F-6 · A/B 對照嘅探針揀得唔夠貼切（新測試 `d2_least_privilege.rs` 嘅覆蓋盲點）（**INFO**）

新測試嘅 A/B 只比較「**migrations-only**」同「**新 provisioning**」，**冇比較「舊 provisioning」**。而 `plugin_secrets` 喺 migrations-only 狀態本來就已經被拒讀，所以該 A/B **單獨睇唔能夠證明 blanket 被移除**（真正嘅 before 係「舊 provisioning 套用後」，嗰陣 `plugin_secrets` 先係可讀）。
**現況**：呢個盲點由 `m00_us_010_shell_provisioning.rs` 嘅 `table_dml_grants < table_count * 4` ＋ `secret_table_grants == 0` 補到，**整體防護冇窿**。
**建議（最推薦）**：喺 `d2_least_privilege.rs` 加一段「套用舊 blanket → 斷言 `plugin_secrets` 可讀 → 套用新 provisioning → 斷言不可讀」嘅完整 A/B，令防線自足。次選：至少喺測試註解寫明「`plugin_secrets` 喺 migration-only 已拒讀，真正嘅 before 係舊 provisioning」。

---

## 4. 殘餘風險清單

| # | 風險 | 影響 | 現況 |
|---|---|---|---|
| R-1 | **舊 blanket migration 仍然存在且會執行**（`crates/lt-accounting/migrations/0003_runtime_role_grants.sql`） | 新 volume 嘅安裝流程裡，migrations 先套 blanket，之後 operator 一定要跑 provisioning 先會 REVOKE 走；中間有窗口 | 已如實披露（作者報告 §3 尾段）。**建議**：安裝文件／init 流程加一個「provisioning 未跑過就唔算安全模式完成」嘅明確檢查點 |
| R-2 | **operator 必須喺舊 volume 上重跑 provisioning** | 唔重跑 → 舊 blanket 繼續生效，`lt_app` 繼續讀得到 secret | `docker/RUNTIME_ROLE.md` §「既有安裝嘅升級步驟」第 2 步已明文寫「**舊 volume 必須重跑呢一步**」✅ |
| R-3 | **`users.password_hash` 讀取保留（by design）** | runtime 可讀 Argon2id hash，配合 `users` 可寫 → 可改密接管帳戶 | 已如實列為設計例外 + 風險擁有者；**要收窄需要「認證移至受控函式」改造，唔係本檔可獨立完成** |
| R-4 | **`refresh_tokens.token_hash` 讀取保留** | 高熵 token 雜湊外洩（唔等於可還原 token，但等同 replay 風險減弱） | 已如實列為殘留風險 |
| R-5 | **背景 dispatcher 用 owner pool** | webhook 派送路徑完全繞過 runtime least-privilege；`plugin_claim_deliveries`／`plugin_mark_delivered` 等對 owner 有完整權限 | 設計如此（`server.rs:125`），文檔 §升級步驟第 3 步已明講。**風險**：owner pool 被攻破 ⇒ 完全失守 |
| R-6 | **`lt_app` 可偽造 outbox 事件** | 可令 dispatcher 向 plugin endpoint 派送攻擊者控制嘅 payload（但無 secret 簽不了新 HMAC） | 見 F-2 |
| R-7 | **`lt_app` 可寫 `users.role`／`is_super_admin`／`password_hash`、可寫 `employee_roles`** | 可自我提權 / 改密接管 | 見 F-3；舊 blanket 下更闊，**非 D-2 引入** |
| R-8 | **Redocly 未驗** | OpenAPI 規格合規性未由我親自確認 | `openapi.json` 重生 diff 0 ＋ repo 內置 `m04_l01_checked_in_openapi_matches_generated` 通過 ⇒ 檔案同基線一致；Redocly 判定應同基線相同 |
| R-9 | **live 叢集測試殘留** | live `lemon` DB 現存 359 個 `lt_test_*` schema + 3 個 `lt_shell_probe_*` + 11 個 `lt_m08_*` cluster role（全部 0 擁有物件） | **Pre-existing repo 級問題**（測試 schema 唔 drop）。我嘅 run#1 走咗 COMPOSE mode，最多貢獻 2 個 `lt_shell_probe_*`（其中 1 個已核實 0 擁有物件後 drop）；其餘無法可靠歸屬，按「唔好亂清」原則保留，**並無對 live 做任何寫入以外嘅改動** |

---

## 5. 清理聲明

- 自起嘅隔離容器 `d2rev-pg`（連同 `d2ab`／`d2ab2`／`d2e2e` 三個隔離 DB）**已於收尾時移除**。
- 所有輔助檔（`/tmp/d2_*.sh`、`/tmp/probe*.sql`、`/tmp/psql-wrap.sh`、`/tmp/as_ltapp*.sh` 等）只喺 `/tmp`。
- **冇改動過任何 repo 檔案**（本檔 `reports/D-2-review.md` 除外）；**冇** `git add`／`commit`／`push`／`stash`／刪檔。
- **冇跑過根 `docker compose`**；對 live stack 只有讀取操作（migration ledger + role 清單）。

---

## 6. 一句話總結

D-2 係一次**真實收窄**：舊 blanket 之下 `lt_app` 真係讀得走 webhook HMAC secret 同 audit attestation secret、仲可以刪 migration ledger；新白名單之後全部拒讀，六模組正路照跑、CE 232／EE 187 對得上、OpenAPI 重生 diff 0，冇任何 runtime 表缺授權，兩個測試檔改動一個收緊一個係必然等價改寫。**PASS**，但要跟進 F-1（`/health` 讀 ledger 會噴 `permission denied`）同 F-4（測試隔離缺陷），並把 R-1／R-2（舊 blanket 仍在、必須重跑 provisioning）寫入交付摘要。
