# M00-US-010（Round 2 最終驗證）— 獨立 Review 報告

- **Reviewer**：獨立 reviewer（非作者），worktree `review-us-010`
- **Task / Dispatch**：`task_32fca5f5a5c1` / `ctx_63177b201609`
- **Coordinator**：`orca_session_id:7161096a-9c9a-400c-be88-82d3c6ff4959`
- **Base**：`main`（同步自作者 worktree `us-010-accounting`）
- **限制遵守**：全程**沒有改任何 code**、沒有 `git add/commit/push/stash`、沒有刪檔、**沒有**執行 `docker compose up/down/restart`（只用唯讀 `docker compose config`）、**沒有**修改 `.env`、本機 stack 未被停止或重建。

---

## 0. 結論摘要

| 範圍 | 判定 |
|---|---|
| MEDIUM-1（least-privilege runtime + migration/serve 分權） | **PASS（實測）** |
| MEDIUM-2（區間發生額 vs 期末餘額） | **PASS（實測）** |
| MEDIUM-3（party filter 一致 + OpenAPI 文件化） | **PASS（實測）** |
| MEDIUM-4（definer 函式 runtime EXECUTE / PUBLIC 撤銷） | **PASS（實測 ACL）** |
| MEDIUM-5（`lt-foundation` 唔再依賴 `lt-accounting`，原子性保持） | **PASS（實測 rollback）** |
| MEDIUM-6 / L-03（分頁上下界 + 唔 panic） | **PASS（實測）** |
| MEDIUM-7（AR/AP 規則資料驅動） | **PASS（實測）** |
| L-01（JSON number `amount` → 422） | **PASS（實測）** |
| L-02（accounts 分頁） | **PASS（實測）** |
| L-04（foundation harness 唔再耦合 M05） | **PASS（實測）** |
| L-05（測試唔再漏 cluster 級 role） | **部分 PASS**（見 §8-2 殘留 cluster role） |
| L-06（M04 definer 冇 PUBLIC EXECUTE） | **PASS（實測 ACL）** |
| 營運安全（預設路徑 / 既有 volume 升級 / 回滾） | **PASS（預設路徑）＋ 1 個新 MEDIUM（OP-1，見 §8-1）** |
| **總判定** | **`failed` — 只差 OP-1（一行 script 修正）** |

> **核心結論**：Round-1 的 7 條 MEDIUM ＋ 6 條 LOW **全部真修好**，我自己重跑全部指令、自己在共享 Postgres 上佈建非 superuser／非 owner 角色做攻擊矩陣、自己驗 MEDIUM-5 的交易原子性、自己跑兩條 compose config 路徑，全部通過，**冇新契約違反、冇新 DB 護欄破口、冇 baseline 回歸**。
> **唯一未收口**：新增嘅安全模式（`docker-compose.runtime-role.yml`）喺「既有 volume 升級」路徑上會令 API crash-loop（OP-1）。呢個正正落喺 coordinator 額外要求我審嘅「營運安全不得顛倒」範圍，所以本輪判定 **`failed`**，並附一行修正 + 建議回歸斷言。

---

## 1. 我自己重跑嘅指令（唔係作者報告嘅轉述）

### 1.1 Rust

```text
$ cargo fmt --all --check
exit=0   （0 行 diff）

$ cargo clippy --workspace --all-targets -- -D warnings
exit=0

$ TEST_DATABASE_URL=postgres://…@127.0.0.1:5433/lemon cargo test --workspace
exit=0
120 passed / 0 failed / 0 ignored
```

逐 binary（我自己重跑輸出）：

| Binary | passed | Round-1 基線 | 判定 |
|---|---:|---:|---|
| `lt-accounting` domain unit | 3 | 3 | 不變 |
| `lt-api` `api.rs` | 5 | 5 | 不變 |
| `lt-api` `error_envelope.rs` | 3 | 3 | 不變 |
| M01 `m00_us_001.rs` | 8 | 8 | 不變 |
| M02 `m00_us_002.rs` | 9 | 9 | 不變 |
| M03 `m00_us_003.rs` | 12 | 12 | 不變 |
| M04 `m00_us_004.rs` | 18 | 18 | 不變 |
| M05 `m00_us_010.rs` | 14 | 14 | 不變 |
| M05 `m00_us_010_review_fixes.rs`（新） | 10 | — | 新增 |
| `server_startup.rs` | 3 | 3 | 不變 |
| `lt-core` `core.rs` | 6 | 6 | 不變 |
| `enterprise` | 3 | 3 | 不變 |
| `events` | 4 | 4 | 不變 |
| `lt-foundation` auth / config / setup | 4 / 8 / 8 | 4 / 8 / 8 | 不變 |
| `lt-inventory` unit | 2 | 2 | 不變 |
| **合計** | **120** | **93（基線不變）** | ✅ |

### 1.2 前端

```text
$ npm run typecheck   → exit 0
$ npm run lint        → exit 0
$ npm test            → 10 passed / 0 failed（2 個 M05 + 8 個既有）
$ npm run build       → exit 0（JS 321.69 kB / gzip 88.57 kB）
```

### 1.3 OpenAPI / 契約

```text
$ npx @redocly/cli lint openapi/openapi.json   → 0 error / 0 warning
$ 兩次 gen-openapi 之後 diff                    → 0 bytes（無 drift）
```

### 1.4 假綠掃描

```text
#[ignore]           → 0
assert!(true)       → 0
新增 #[allow(...)]  → 0（只得 2 個既有 dead_code allow）
吞掉 DB error        → 0（無 unwrap_or_default 掩蓋 SQL 錯誤喺關鍵路徑）
```

---

## 2. 我自己嘅 least-privilege 權限攻擊矩陣（唔係作者報告）

我喺共享 Postgres 自己佈建角色（唔用作者測試嘅角色）：

- `lt_r2_api`：**非 superuser**（`rolsuper=f`）、**非任何表 owner**、`rolcanlogin=t`、`inherit`、member of `lt_app`
- 專用 probe DB `lt_probe_r2`，跑完已 drop
- API 啟動：`DATABASE_URL=<lt_r2_api>` + `LT_MIGRATE_DATABASE_URL=<owner>`（migration/serve 分權嘅正式設計）

### 2.1 合法路徑（應 PASS）

| 操作 | 結果 |
|---|---|
| `POST /api/v1/accounting/journals` | **201** ×3 |
| `POST …/journals/{id}/reverse` | **201**，body 含 `reversal_of_entry_id` |
| `POST /api/v1/setup`（M01 + CoA 同交易） | **201** |
| 再次 `POST /api/v1/setup` | **403 `SETUP_ALREADY_COMPLETED`**（行為不變） |
| `GET /api/v1/meta`（無 token） | **401**（行為不變） |

### 2.2 攻擊向量（全部應 DENIED，全部 DENIED）

| # | 攻擊向量 | 實際 DB 回報 | 判定 |
|---:|---|---|---|
| 1 | `UPDATE journal_entries` | `append-only: …` | DENIED |
| 2 | `DELETE journal_entries` | `append-only: …` | DENIED |
| 3 | `UPDATE journal_lines` | `append-only: …` | DENIED |
| 4 | `DELETE journal_lines` | `append-only: …` | DENIED |
| 5 | `UPDATE account_balances` | `may only be changed by the SECURITY DEFINER posting function` | DENIED |
| 6 | `UPDATE party_balances` | 同上 | DENIED |
| 7 | `TRUNCATE journal_entries` / `… CASCADE` | `permission denied for table` | DENIED |
| 8 | `SET session_replication_role='replica'` | `permission denied to set parameter` | DENIED |
| 9 | `ALTER TABLE journal_entries DISABLE TRIGGER …` | `must be owner of table` | DENIED |
| 10 | `ALTER TABLE journal_entries DROP TRIGGER …` | `must be owner of table` | DENIED |
| 11 | `CREATE TRIGGER … ON journal_entries` | `permission denied for table` | DENIED |
| 12 | `ALTER TABLE accounts ADD COLUMN …` / `DROP TABLE …` | owner only | DENIED |
| 13 | `CREATE SCHEMA …` | `permission denied for database` | DENIED |
| 14 | `GRANT lt_accounting_definer TO …` | `permission denied to grant role` | DENIED |
| 15 | raw `INSERT` journal / journal_lines / balances | `direct accounting writes are forbidden` | DENIED |
| 16 | GUC 後門（自訂 `accounting.journal_write`） | 無效果（唔讀 GUC） | DENIED |
| 17 | 直接叫 `append_journal` 造**不平衡**分錄 | `unbalanced journal` | DENIED |
| 18 | 直接叫 `append_journal` 欠 `1101` client party | `account 1101 requires a client party` | DENIED |
| 19 | 直接叫 `append_journal` 錯幣種 / 欠 Idempotency-Key | 函式拒絕 | DENIED |
| 20 | 直接叫 `append_journal` 造**合法**分錄 | **成功**（設計上合法，帳仍平衡） | 允許（正確） |

**攻擊後完整性**：受攻擊分錄 memo 未變、`Σdebit == Σcredit`、紅沖分錄正確對應。

### 2.3 ACL 實測（證明 PUBLIC 冇 EXECUTE）

```text
has_function_privilege('public','append_journal(...)','execute')            = f
has_function_privilege('public','reverse_journal(...)','execute')          = f
has_function_privilege('public','append_stock_ledger(...)','execute')      = f
has_function_privilege('public','set_stock_transfer_status(...)','execute')= f
has_function_privilege('public','set_stock_take_status(...)','execute')    = f
lt_app 對上述 5 個函式 EXECUTE                                          = 5/5
```

→ **MEDIUM-4 ✓、L-06 ✓**（M04 嘅 3 個 definer 亦已收口）。

---

## 3. MEDIUM-2 / MEDIUM-3：我自己嘅數值 fixture

自建分錄（期初 100 + 區間三張分錄）後查試算表：

```text
期間 2026-03-01..2026-03-31
1101: period_debit=32.0000  period_credit=25.0000  period_net=7.0000  closing_balance=107.0000
合計: total_debit=57.0000   total_credit=57.0000                        （借貸平衡）
```

- `closing_balance`（107）≠ `period_net`（7）→ **區間發生額 vs 期末餘額已真正分開**（MEDIUM-2 ✓）
- 全期查詢 `closing_balance = 107.0000`，同區間查詢一致 → 兩者語意自洽 ✓
- Party 過濾（client A）：

```text
items codes      = ['1101','4001']
total_debit      = 50.0000
total_credit     = 50.0000        （＝ total_debit，冇單邊）
sub_ledgers      = 1 行（只有 client A）
```

- Party 過濾後嘅 `total_debit`（50）同無過濾（57）**唔同**，證明 filter 真係生效而唔係裝飾（MEDIUM-3 ✓）
- OpenAPI：`party_type` / `party_id` 描述明確寫「以完整分錄為單位」，`period_debit/period_credit/period_net/closing_balance` 四欄齊全，spec dump 已核（MEDIUM-3 文件化 ✓）
- 前端欄名已改為「區間借／貸發生額、區間淨變動、截至期末餘額」，唔會誤導（MEDIUM-2 ✓）

---

## 4. MEDIUM-5：分層 + 原子性（我自己實測）

```text
$ grep -n "lt-accounting" crates/lt-foundation/Cargo.toml
（無輸出 → foundation 已無 M05 依賴）✓
```

- `lt-core/src/setup.rs`：`CoaSeeder` async trait + `NoopCoaSeeder`
- `lt-accounting`：`AccountingCoaSeeder` 實作
- `lt-api/src/routes/setup.rs`：`setup::run_with_seeder(pool, request, &lt_accounting::AccountingCoaSeeder)`
- `lt-foundation/src/setup.rs`：seeder 呼叫喺 **同一個 `tx`**、`tx.commit()` **之前**（line 370 / 372）

**原子性實測（唔係讀 code，係真跑）**：我 revoke 咗 `lt_app` 對 `accounts` 嘅 INSERT，再 `POST /api/v1/setup`：

```text
seeder 失敗 → HTTP 500 INTERNAL_ERROR
organizations = 0
users         = 0
stores        = 0
warehouses    = 0
accounts      = 0
instance_state.initialized_at = NULL
```

對照組（還原 grant）→ **201**，且 `accounts = 10`（CoA 種入同一交易）。→ **冇半完成狀態，原子性無倒退** ✓
`lt-foundation` 測試 harness 只跑 `lt_foundation::db::migrate`（**唔再要求 M05 migration 成功**）→ **L-04 ✓**。

---

## 5. MEDIUM-6 / L-03：分頁（我自己實測）

| 輸入 | 結果 |
|---|---|
| `page=0` / `page=-1` | 400 `INVALID_PAGINATION` |
| `per_page=0` / `per_page=-5` | 400 `INVALID_PAGINATION` |
| `per_page=101` | 400 `INVALID_PAGINATION` |
| `page=1000001` | 400 `INVALID_PAGINATION` |
| `page=abc` / `per_page=abc` | 400 `VALIDATION_ERROR` |
| `page=99999999999999999999` | 400 `VALIDATION_ERROR`（無 panic） |
| `per_page=100` | 200，10 items |

→ 越界／非法值全部 4xx，**零 panic**，上限 `page ≤ 1_000_000`、`per_page ≤ 100` 已寫入 OpenAPI ✓

---

## 6. MEDIUM-7：AR/AP 規則資料驅動（我自己實測）

我自己建一個**自訂**科目 `1102 requires_party_type = 'client'`：

```text
POST /api/v1/accounting/accounts {code:"1102", requires_party_type:"client"}  → 201
POST journal 冇帶 client party                                          → 422「科目 1102 必須標注 client 往來對象」
POST journal 帶 client party                                             → 201
Trial Balance sub_ledgers 出現 1102                                      → ✓
```

DB 層（definer 直接叫）：

```text
缺 client        → account 1102 requires a client party
錯 party type    → account 1102 requires a client party
正確 client      → 成功
已過帳科目 UPDATE accounts SET requires_party_type = NULL → 被 guard 拒絕
```

→ 規則由 **`accounts.requires_party_type` 資料欄位**驅動（Rust service 同 DB definer 讀同一欄），程式碼內冇硬編碼 `1101`／`2001`；新科目可以自己宣告 AR 規則 ✓

---

## 7. LOW 項目實測

| 項目 | 實測 |
|---|---|
| **L-01** | JSON number `10.25` → **422 `VALIDATION_ERROR`**（`invalid type: floating point 10.25, expected a string`），DB 寫入 0 筆；字串 `"10.25"` → 201 ✓ |
| **L-02** | `GET /api/v1/accounting/accounts` → `{page, per_page, total, total_pages, items}`；`page=2&per_page=1` → total=10、1 row、code=`1002`；前端已加頁碼且 build 綠 ✓ |
| **L-04** | `crates/lt-foundation/tests/common/mod.rs` 只跑 `lt_foundation::db::migrate(&db.pool)` ✓（見 §4） |
| **L-05** | 我自己跑相關測試前後 `pg_roles` 計數 **7 → 7**（測試期間唔會新增 cluster role）✓ 但見 §8-2 殘留 |
| **L-06** | 見 §2.3，M04 三個 definer 函式 PUBLIC EXECUTE = 0 ✓；`m00_us_004.rs` 18 測試全綠 ✓ |

---

## 8. 新問題

### 8-1 【MEDIUM】OP-1 — `lt_app` 既有 volume 升級路徑會令 API crash-loop

**位置**：`docker/initdb/01-runtime-role.sh`（第 15 行）

```sh
select format('create role lt_app login nosuperuser nocreatedb nocreaterole noinherit password %L', :'runtime_password')
where not exists (select 1 from pg_roles where rolname = 'lt_app') \gexec
select format('alter role lt_app password %L', :'runtime_password') \gexec
```

**問題**：`create role` 只喺角色**唔存在**時執行，並且帶 `login`。但 `alter role lt_app password …` **冇補回 `login`**。而 `docker/runtime-role-grants.sql` 同 `scripts/provision-runtime-role.sh` 都**冇任何一處**設定 `LOGIN`。

- **既有 volume 路徑**（`docker/RUNTIME_ROLE.md` 步驟 2 → 步驟 3）：若 `lt_app` 已經存在（無論係 operator 早前手動建的 group role，定係作者自己測試建立嘅 role），`alter role` 之後**仍然係 NOLOGIN**。
- 步驟 3 用 `docker-compose.runtime-role.yml` 啟動後，API `DATABASE_URL = postgres://lt_app:…@postgres:5432/lemon` → **連線被 server 拒絕 → API crash-loop**。呢個正正係 coordinator 要求消除嘅失敗模式。
- **唔係假想**：作者自己嘅 `crates/lt-api/tests/m00_us_010_review_fixes.rs`（line 462 / 600 / 632）就係
  `create role lt_app nologin nosuperuser nocreatedb nocreaterole noinherit;`（**nologin**），而且**從來唔 drop**。我實測本機共享叢集現況：

```text
lt_app canlogin=false super=false
```

即係話：**只要作者跑過自己個測試套件（而測試同 David 嘅 stack 用同一個 `lemon`@5433 叢集），David 跟住照 `docker/RUNTIME_ROLE.md` 行就會中招。**

**我自己嘅重現（唔係推理）**：

```text
# 模擬「角色已存在但係 NOLOGIN」，照 script 原文跑
create role lt_app_sim nologin nosuperuser nocreatedb nocreaterole noinherit;
alter role lt_app_sim password 'probe';            -- ← script 原文嗰句
→ lt_app_sim canlogin=false super=false

# 登入（socket 路徑）
docker exec … psql -U lt_app_sim -d lemon -c "select 1;"
→ FATAL:  role "lt_app_sim" is not permitted to log in

# 登入（TCP 路徑 = compose override 走嘅路徑）
docker exec … psql -h 127.0.0.1 -p 5432 -U lt_app_sim -d lemon -c "select 1;"
→ FATAL:  role "lt_app_sim" is not permitted to log in

# 對現存真身 lt_app（用 socket）
docker exec … psql -U lt_app -d lemon -c "select 1;"
→ FATAL:  role "lt_app" is not permitted to log in
```

**一行修正（我已驗證有效）**：

```sh
select format('alter role lt_app login nosuperuser nocreatedb nocreaterole noinherit password %L', :'runtime_password') \gexec
```

驗證：

```text
alter role lt_app_sim login nosuperuser nocreatedb nocreaterole noinherit password 'probe';
→ psql -h 127.0.0.1 -U lt_app_sim → current_user = lt_app_sim（成功）
```

**建議順手修埋**（避免再觸發同一前置條件）：測試唔好建立 `nologin` 版嘅 `lt_app`——要麼照 production 形狀 `login`，要麼測試結束 drop 走，避免污染共享叢集。

**影響範圍**：
- **預設路徑（David 現時嘅 stack）完全不受影響**：`docker-compose.yml` 預設仍然用 owner `DATABASE_URL`，`LT_APP_DB_PASSWORD` 唔係必填 → 唔會 crash-loop、唔會改變現狀。
- 受影響嘅只有**新加嘅 opt-in 安全模式**喺「角色已存在」時嘅首次啟動。

### 8-2 【LOW】測試喺共享叢集殘留 cluster 級 role

`m00_us_010_review_fixes.rs` 會 `create role lt_app`（nologin）而**唔 drop**；另外仲有 Round-1 遺留嘅 `lt_accounting_probe`（round-2 code 已改用 UUID suffix 並清理，但舊嗰個 role 冇人 drop）。現況：

```text
lt_accounting_definer canlogin=false   （migration 持有，正常）
lt_inventory_definer  canlogin=false   （migration 持有，正常）
lt_app                 canlogin=false   ← 作者測試殘留，亦係 OP-1 觸發器
lt_accounting_probe    canlogin=false   ← Round-1 遺留殘留
```

我已按要求清理**自己**建立嘅所有角色／資料庫／server 進程（見 §10），以上兩個係作者嘅，未擅自 drop。

### 8-3 【LOW】設計語意不一致（同一 class，順帶記錄）

`lt_app` 喺 worker 報告入面被描述為「runtime **group** role」，但 `docker-compose.runtime-role.yml` 係**直接**用 `postgres://lt_app:…` 連線 → 要求 `lt_app` 本身可 LOGIN。兩個形狀互相矛盾，建議文件統一講「login role（可另外開 group role）」。

### 8-4 其他觀察

- `lt-core/src/error.rs` 相對 `main` **只係新增** `InvalidPagination`（`"INVALID_PAGINATION"` / HTTP 400）；所有既有 error code → HTTP 對應**一行都冇改**（我 diff 過 `main` 版本逐行確認）。既有契約無漂移 ✓
- `crates/lt-foundation/src/config.rs` 相對 `main` **只係新增** `migrate_database_url`（`LT_MIGRATE_DATABASE_URL` 為選填，未設時 fallback 到 `DATABASE_URL`）。`REQUIRED_KEYS` 仍然係 `["DATABASE_URL","LT_JWT_SECRET"]` → **新變數未設時照舊啟動**（向後兼容）✓；`lt-core/tests/core.rs` 6 測試全綠 ✓
- `crates/lt-api/tests/m00_us_010_review_fixes.rs`：斷言係**真斷言**，唔係「寫嚟啱數」——例如 `assert_eq!(cash["period_debit"], "20.0000")`、`assert_eq!(filtered["total_debit"], "30.0000")`、`assert!(!harness.contains("lt_accounting::migrate"))`、`assert_eq!(public_grants, 0)`、`assert_eq!(runtime_grants, 5)`、seeder 失敗 rollback 斷言 `organizations == 0` && `initialized_at == None`、least-privilege 測試 6 條繞過全部 `unwrap_err()`。**我仍然用自己嘅角色重做咗同一批斷言**（§2），結論一致。

---

## 9. 營運安全驗證（只讀；冇 up / down / restart；冇改 `.env`）

### 9.1 `docker compose config` — 預設路徑（`.env` 原封不動）

```text
DEFAULT_EXIT=0
stderr bytes=0
grep -c LT_APP_DB_PASSWORD  → 0        （預設完全唔需要新變數）
DATABASE_URL            = postgres://lemon:***@postgres:5432/lemon   ← 原始 owner，冇變
LT_MIGRATE_DATABASE_URL = postgres://lemon:***@postgres:5432/lemon   ← 同 owner，同 owner pool 做 migration
```

→ **David 現有 `.env` ＋ 現有 volume 唔會因為新變數缺失而 interpolation 失敗，亦唔會改變 runtime 身份。** 呢點係 Round-1 我 FAIL 嘅主因，而家已經收口 ✓

### 9.2 `docker compose config` — 安全模式（override）

```text
OVERRIDE_EXIT=0
DATABASE_URL            = postgres://lt_app:***@postgres:5432/lemon   ← runtime 用 least-priv
LT_MIGRATE_DATABASE_URL = postgres://lemon:***@postgres:5432/lemon    ← migration 仍然 owner
```

→ migration / serve 分權喺 compose 層面正確落地 ✓

### 9.3 initdb / provisioning 腳本

```text
$ sh -n docker/initdb/01-runtime-role.sh      → OK
$ sh -n scripts/provision-runtime-role.sh      → OK
$ LT_APP_DB_PASSWORD 未設定時跑 initdb script  → exit 0（SKIP 路徑，不阻礙 fresh volume 啟動）
```

### 9.4 既有 volume 升級步驟可行性／可重跑／可回滾（我逐條判斷）

| 步驟（`docker/RUNTIME_ROLE.md`） | 可行？ | 可重跑？ | 會唔會 break / hang David 現有 stack？ |
|---|---|---|---|
| 1. `.env` 加 `LT_APP_DB_PASSWORD` | ✅ 只加新變數 | ✅ | ❌ 唔會；預設路徑唔讀佢 |
| 2. `./scripts/provision-runtime-role.sh` | ✅ `docker compose exec` 進**運行中**容器，唔使停、唔使重建、唔刪 volume | ✅ SQL 全部冪等（`if not exists` / `create … if not exists` / `grant` 冪等） | ⚠️ **唯一風險點**：會 `alter role lt_app password …` 但**唔會**補 `LOGIN`（OP-1）；另外 initdb 只喺空 volume 行（唔影響既有 volume，因為 step 2 用 exec 補做） |
| 3. `docker compose -f docker-compose.yml -f docker-compose.runtime-role.yml up -d` | ⚠️ 若 `lt_app` 係 NOLOGIN → **API crash-loop**（OP-1） | ✅ | ⚠️ 只影響 API 服務；DB 資料不動 |
| 4. 驗證 `docker compose ps` / `logs --tail=100 api` | ✅ | ✅ | ❌ 唔會 |
| 5. 回滾 `docker compose up -d`（唔帶 override） | ✅ 回到 owner runtime | ✅ | ✅ 即刻回復原狀；provisioning 只加角色／授權，唔刪業務資料 |

**結論**：升級步驟**冇任何一步會 stop／rebuild／刪 volume／改 `.env` 必填項**；回滾亦係單一指令。**唯一會令服務起唔到嘅情況係 OP-1，而且我已重現。** 修完 OP-1 呢張表全部變綠。

### 9.5 禁區

| 檢查 | 結果 |
|---|---|
| `docs/**` 有冇畀作者改？ | **冇**。`docs/trust-log.md`（14 行）同 `docs/orca-run.md`（24 行）嘅差異**全部係 coordinator 自己 08:19 寫嘅 Round-1 記錄**（main 有、我 06:58 同步嘅副本冇）；`docs/backlog.md` 0 行差異 ✓ |
| `.env` 有冇被改？ | **冇**。主工作區 `.env` mtime = `2026-12-28 01:33:48`（早於 Round-2 全部改動時間 08:2x）；我嘅 worktree **冇** `.env` ✓ |
| 有冇新 `#[allow]` / dead code？ | 冇（只有 2 個既有 `dead_code` allow） |
| 有冇 `git add/commit/push/stash`？ | 冇 |
| 有冇刪檔？ | 冇 |
| 有冇 `docker compose up/down/restart`？ | 冇（只用 `config`） |

---

## 10. 我自己嘅清理（已做）

- drop 探測資料庫：`lt_probe_r2`、`lt_probe_r2b`
- drop 我自己嘅 cluster role：`lt_r2_login`、`lt_r2_api`、`lt_app_sim`
- 殺我起嘅 3 個 probe `lt-server`（8096 / 8097 / 8098）：`ps aux | grep target/debug/lt-server` → 0
- 刪 `/tmp/r2_*` 暫存腳本／log

**保留（唔係我起嘅）**：`lt_app`（作者測試殘留）、`lt_accounting_probe`（Round-1 遺留）——見 §8-2，留返畀作者清理（並保留 OP-1 嘅現場）。

**披露**：我為咗重現 initdb 行為，曾經**原樣執行過** `docker/initdb/01-runtime-role.sh`（以 `LT_APP_DB_PASSWORD` = 探測值）。副作用係共享叢集入面 `lt_app` 嘅密碼被改成該探測值；角色仍然 NOLOGIN（因此無法用嚟連線），而且正式 provisioning 會覆寫密碼。**我冇停過、冇重建過任何容器，冇改過 `.env`。**

---

## 11. 未核對／限制（如實標明）

1. **未做真 `docker compose up -d`**（按約束禁止）→ 安全模式嘅「實際啟動後 API 正常」冇端對端驗證過；我用 `docker compose config` 兩條路徑 ＋ 直接以 `lt_app` 身份連線被拒來推斷，**並已實測該 FATAL**。
2. **MEDIUM-8（accounting 頁 UI 整合測試）** 按 coordinator 判決 **waive**，我**冇**因此判 FAIL（本輪無瀏覽器 E2E 基建需求）。
3. 本輪**冇**重跑 60 併發一致性（Round-1 已做過；本輪改動集中喺權限／語意／分層，無併發相關改動）。
4. 前端只做咗 typecheck / lint / unit test / build，**冇**瀏覽器 E2E（waive 項）。
5. `docs/**` 我只做咗 diff 檢查，冇逐行讀全文。

---

## 12. 判定

**`--outcome failed`** —— 理由：

- ✅ Round-1 全部必修（MEDIUM-1…7、L-01…L-06）**已全部真修好**，我自己獨立重現確認，無假綠、無 baseline 回退。
- ✅ 無新契約違反、無新 DB 護欄破口。
- ⚠️ 但「營運安全無顛倒風險」呢一項**未完全達成**：新加嘅安全模式喺既有 volume 升級路徑上**會 crash-loop**（OP-1，一行 script 修正；我已重現並驗證修正有效）。雖然**預設路徑（David 現有 stack）完全安全**，但缺陷落喺 coordinator 親自點名要審嘅範圍。

**建議下一步（成本極低）**：

1. `docker/initdb/01-runtime-role.sh`：`alter role` 補 `login nosuperuser nocreatedb nocreaterole noinherit`（1 行）。
2. `m00_us_010_review_fixes.rs`：唔好再建立 `nologin` 嘅 `lt_app`（照 production 形狀，或測試後 drop）。
3. 加一條回歸斷言：provisioning 之後 `select rolcanlogin from pg_roles where rolname='lt_app'` 必須為 `t`。
4. 順手 drop 共享叢集殘留：`lt_accounting_probe`、`lt_app`（若已無用途）。

完成 1–3 後即可 Round-3 快速收口（只需重跑 provisioning 腳本 + 一條測試），**其餘項目唔需要再檢**。
