# FIX-f02 — F-01～F-06 修復與實跑證據

## 1. 結論與改動

- **F-02 已修**：`append_purchase_return` 入口立即要求 `p_reference_id` 是同 org、`status='pending'` 的真退貨單；不存在、跨 org、已完成 reference 都在 FIFO／ledger／outbox 之前拒絕。
- **F-03 已加最小明確檢查**：`purchasing_create_supplier` 先要求 `organization_id` 對應真 organization；不存在時報 `supplier organization not found`，正路建立照綠。
- **F-04 現狀核實已收口**：既有 `crates/lt-purchasing/migrations/0002_dual_write_invariants.sql` 的新版三參數函式已鎖定 return row、檢查同 org 及 `pending`，completed 會 raise；今輪沒有重複改寫，改為補強永久斷言。
- **F-01 已補**：四個新授欄位的直接 `UPDATE` 永久負面斷言，並加四個 `SELECT … FOR UPDATE` 正面斷言。
- **F-05 已修文字**：六張 module migration table 準確描述為只有版本號與套用時間；授權 SQL 沒有改。
- **F-06 已補**：`meta`、`enterprise_status`、`features`、`diagnostics`、`backup_guide` 都有具體內容斷言；`setup/status` 原有 `initialized=true` 保留。

### 新 migration

1. `crates/lt-inventory/migrations/0007_purchase_return_reference_guard.sql`  
   SHA-256：`dd9498c62c024819a91135a7a3fcd6b2602b180c3c96843d58a553db1113a12f`
2. `crates/lt-purchasing/migrations/0003_runtime_org_guards.sql`  
   SHA-256：`3b70aed207998fe99ca60c175ba22e8ffe32d2cebb75a7ace6cf96296bb28242`

F-02 的核心新增內容（完整函式及 ACL 見上述新檔）：

```sql
if not exists(select 1 from purchase_returns r
  where r.id=p_reference_id and r.organization_id=p_organization_id and r.status='pending') then
    raise exception 'purchase return reference must be a pending return in organization';
end if;
```

F-03 的核心新增內容：

```sql
if not exists(select 1 from organizations o
  where o.id=(p_supplier->>'organization_id')::uuid) then
    raise exception 'supplier organization not found';
end if;
```

既有 purchasing 0002 會在 inventory 0007 之後重掛 `append_purchase_return`。因此 `lt-purchasing/src/lib.rs` 在套用 purchasing 0003 後，重用 `lt_inventory::PURCHASE_RETURN_REFERENCE_GUARD_MIGRATION` 同一份 SQL 再掛最終函式，避免兩份函式碼漂移。fresh E2E 實測版本為 `inventory=7`、`purchasing=3`，正路沒有受影響。

## 2. Gate 1 — TDD 先紅後綠

依 Gate 規範，Gate 1 (TDD) 需要：測試先紅後綠，並在對話貼出「測試執行指令 + 失敗輸出 + 通過輸出」。

指令：

```sh
cargo test -p lt-api --test m00_us_011_review_fixes m09_f0 --no-fail-fast -- --nocapture
```

紅（實作前，`reports/FIX-f02-tdd-red.txt`）：

```text
F03_MISSING_ORG ERROR: ... violates foreign key constraint "suppliers_organization_id_fkey"
F02_MISSING_REFERENCE ERROR: ... purchase return reference document not found or inconsistent
running 2 tests
test result: FAILED. 0 passed; 2 failed
```

第一次轉綠時發現 purchasing 0002 覆蓋 inventory 0007（`reports/FIX-f02-tdd-green-first.txt`），修正最終掛載順序後，綠（`reports/FIX-f02-tdd-green-second.txt`）：

```text
F03_MISSING_ORG ERROR: ... supplier organization not found
F02_MISSING_REFERENCE ERROR: ... purchase return reference must be a pending return in organization
F02_CROSS_ORG_REFERENCE ERROR: ... purchase return reference must be a pending return in organization
F02_COMPLETED_REFERENCE ERROR: ... purchase return reference must be a pending return in organization
test result: ok. 2 passed; 0 failed
```

F-01／F-06 是為既有正確行為補掃描覆蓋，不需改產品碼；它們的綠燈與實際拒絕訊息見 §5。

## 3. F-02／F-03／F-04 DB 實測

定向指令：

```sh
cargo test -p lt-api --test m00_us_011 --test m00_us_011_review_fixes --no-fail-fast -- --nocapture
```

結果（`reports/FIX-f02-targeted-green.txt`）：**M09 8/8＋review 6/6，全綠**。

### F-02：三類偽造＋零殘留＋正路數字

測試：`m09_f02_runtime_return_reference_is_pending_and_org_scoped`，全部攻擊以真 `SET SESSION AUTHORIZATION lt_app` 執行。

| 場景 | 實際錯誤 |
|---|---|
| 隨機、不存在 return id | `purchase return reference must be a pending return in organization` |
| 真實但屬另一 org 的 pending return id | 同上 |
| 真實但已 completed 的 return id | 同上 |

每次攻擊前後都比較以下 SQL 的完整 tuple，必須完全一致：

```sql
select (select count(*) from stock_ledger),
       (select count(*) from fifo_cost_layers),
       (select count(*) from purchase_return_lines), -- fifo_allocations 所在行
       (select count(*) from outbox_events),
       coalesce((select remaining_qty from fifo_cost_layers where product_id=$1),0)::numeric,
       coalesce((select remaining_value from fifo_cost_layers where product_id=$1),0)::numeric;
```

因此 ledger、FIFO layer、return allocations、outbox 全部零殘留。

正路亦以 `lt_app` 按 repository 順序執行：先 `purchasing_insert_return` 建立 pending return，再 `append_purchase_return`，再 `purchasing_set_return_allocations`。交易內實測回傳成本 `7.7777`、ledger=1、return line=1、FIFO `remaining_qty=2`、相關 outbox=1；隨後 rollback，外部狀態與交易前完全一致。正常 API 完成退貨後再核對：

```text
return total_cost = 7.7777
stock ledger total_cost = 7.7777
FIFO remaining_qty = 2
FIFO remaining_value = 15.5554
purchase_return journal lines = 2
```

此外 runtime-role surface 以受限 `lt_e2e_app` 真實 `POST /api/v1/purchasing/purchase-orders/{id}/returns` 得 **201**，證明受限 runtime 的完整正路照綠。

### F-03：負面與正路

測試：`m09_f03_runtime_supplier_organization_is_explicitly_checked`，同樣用 `lt_app`。

```text
不存在 org → supplier organization not found；suppliers 殘留=0
有效 org   → purchasing_create_supplier 成功；落庫 organization_id 精確等於傳入 org
```

**限制如實說明**：這是 reviewer 建議的最小「org 必須存在」檢查；既有 FK 本來亦會擋不存在 org。共享 runtime role 沒有可信任的逐請求 org／actor 身分，單靠此函式不能判定「某個已存在 org 是否屬於目前操作者」。要完全消除跨現存 org 的 confused-deputy 模式，需另做受控、不可由 runtime 偽造的 request identity channel；今輪沒有假稱已完成該較大改造。

### F-04：org／狀態與正路

- `F04_COMPLETED_ALLOCATIONS ERROR: completed purchase return FIFO allocations are immutable`
- `F_MED1_CROSS_ORG ERROR: purchase return line organization mismatch`
- 舊兩參數 signature：`permission denied for function purchasing_set_return_allocations`
- F-02 正路 pending transaction 內三參數函式成功；正常 API 退貨亦成功。

新增／加強的都是斷言，沒有削弱原檢查。

### `p_actor_id` 處置

沒有硬改。API repository 已由認證身份傳入 actor，但 SECURITY DEFINER 函式若被直接用共享 runtime role 呼叫，DB 沒有可信任的逐請求 actor 身分；現有 client-set GUC 亦不能當安全證明。低成本、不可繞過的收窄方案不存在，因此保留參數並建議 David 另立「受控 request identity／actor channel」改造，與 F-03 的完整跨 org 收口一併設計。

## 4. Mutation：撤檢查必紅、還原 SHA 相同

暫時撤走 0007 的 pending/org `if not exists` 檢查，執行：

```sh
cargo test -p lt-api --test m00_us_011_review_fixes \
  m09_f02_runtime_return_reference_is_pending_and_org_scoped -- --exact --nocapture
```

紅（`reports/FIX-f02-mutation-red.txt`）：

```text
F02_MISSING_REFERENCE ERROR: purchase return reference document not found or inconsistent
test result: FAILED. 0 passed; 1 failed
```

還原後同一測試 **1/1 綠**（`reports/FIX-f02-mutation-restored-green.txt`）。還原前後 SHA-256 均為：

```text
dd9498c62c024819a91135a7a3fcd6b2602b180c3c96843d58a553db1113a12f
```

## 5. F-01／F-05／F-06 掃描器實測

`e2e/runtime-role-surface.mjs` 新增四條授出欄直寫斷言，實際錯誤：

```text
plugins.updated_at → direct plugin writes are forbidden; use SECURITY DEFINER plugin functions
plugin_api_tokens.created_at → direct plugin token writes are forbidden; use SECURITY DEFINER plugin functions
webhook_deliveries.updated_at → direct webhook delivery writes are forbidden; use SECURITY DEFINER plugin functions
suppliers.updated_at → direct purchasing writes are forbidden; use SECURITY DEFINER purchasing functions
```

四張表 `SELECT … FOR UPDATE` 都輸出 `SURFACE_ROW_LOCK_PASS`，證明只解鎖 row-lock 資格。原有其他欄 ACL 負面斷言全部保留。

F-06 斷言包括：

- `diagnostics`：DB `status=ok`、至少七個 module migration version、七個指定 module 全部 `>0`、connections `>=1`；
- `features`：非空且 `offline_license` enabled/available；
- `enterprise_status`：EE active、有 license id 與 `ops_diagnostics`；
- `backup_guide`：沒有執行破壞指令、至少兩步、包含 `pg_dump`／`pg_restore`；
- `meta`：產品名精確相符且 version 非空。

F-05 只改 `docker/RUNTIME_ROLE.md` 文字；`docker/runtime-role-grants.sql` SHA-256 仍是 `7f4dd33003e9ab6cdf1b2969e3eb0731eaba2b46268908e8bb0fd5ce9703118e`。

## 6. Gate 2／Gate 3 與全量回歸

依 Gate 規範，Gate 2 (lint / syntax) 需要：對應語言的 linter 0 error / 0 warning，並在對話貼出 linter 完整 output。

依 Gate 規範，Gate 3 (regression) 需要：探針埋好 + 改動範圍內測試套件跑過，並在對話貼出「修改前 baseline + 修改後 output + Diff 對比」。

| 檢查 | 實跑結果 | 證據 |
|---|---|---|
| Baseline：M09＋review | 8＋4＝**12 passed / 0 failed** | `FIX-f02-baseline-targeted.txt` |
| 修改後同範圍 | 8＋6＝**14 passed / 0 failed**（只加 2 個探針） | `FIX-f02-targeted-green.txt` |
| `cargo fmt --all --check` | exit 0，最終無 diff | `FIX-f02-fmt.txt` |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0，0 warning | `FIX-f02-clippy-ce.txt` |
| `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | exit 0，0 warning | `FIX-f02-clippy-ee.txt` |
| `cargo test --workspace --no-fail-fast` | **258 passed / 0 failed / 0 ignored**（256＋新 2） | `FIX-f02-workspace-tests.txt` |
| `cargo test -p lt-api --features ee --no-fail-fast` | **246 passed / 0 failed / 0 ignored**（244＋新 2） | `FIX-f02-ee-tests.txt` |
| `gen-openapi` → `/tmp` 再 diff | **OPENAPI_IDENTICAL**，repo spec 無改 | `FIX-f02-gen-openapi.txt`／空 diff |
| `node e2e/run.mjs` | **E2E_PASS**：8 階段＋S1–S7＋W1–W4 | `FIX-f02-e2e-run.txt` |
| `node e2e/runtime-role.mjs` | **E2E_RUNTIME_ROLE_PASS mode=full** | `FIX-f02-runtime-role-full.txt` |
| `node e2e/runtime-role.mjs --surface` | **108 executed / BUG=0 / unexpected=0** | `FIX-f02-surface-second.txt` |

全量 `cargo test --workspace` 使用 **1/3** 次額度。首次 surface 啟動缺少 `puppeteer-core`，以 `npm ci --prefix pos-terminal` 補齊既有 lockfile 依賴後重跑通過；沒有改 manifest／lockfile。

## 7. 禁區、殘留與操作紀律

`reports/FIX-f02-scope-check.txt` 以任務開始時的 SHA-256 manifest 逐檔比對：

```text
EXISTING_MIGRATIONS_BYTE_IDENTICAL count=32
FORBIDDEN_EXISTING_FILES_BYTE_IDENTICAL count=238
FORBIDDEN_NO_NEW_SOURCE_FILES（generated node_modules/dist 排除）
ROOT_README_ENGINEERING_COMPOSE_ENV_BYTE_IDENTICAL count=5
RUNTIME_ROLE_GRANTS_UNCHANGED=True
SCOPE_CHECK_PASS
```

即 `docs/**`、`prototype/**`、根 `README.md`／`ENGINEERING.md`／compose／`.env*`、`guides/**`、`web-admin/**`、`pos-terminal/**` source、`infra/**`、`.github/**`、`scripts/**` 零差異；`docker/**` 只有允許的 `RUNTIME_ROLE.md` 文字改動。OpenAPI 無 diff。

清理結果：

- 三次 runtime／surface E2E 都輸出 `ORPHAN_ASSERT orphans=0 remaining=0` 與 `CLEANUP_ASSERT residual_processes=0 … lemon_e2e_dbs=0 runtime_roles=0 idle_in_transaction=0`；golden E2E 同樣零殘留。
- 最終獨立 SQL 複核：`lemon_e2e_dbs=0`、`runtime_roles=0`、`idle_in_transaction=0`。
- TDD／mutation 預期紅產生的 4 個本 run `lt_test_*` schema 已按時間窗與 fixture 精確識別後 drop，沒有碰其他既有 schema。

沒有 `git add/commit/push/stash`、沒有刪 repo 檔、沒有跑根 `docker compose`、沒有 kill 非本 run process、沒有用 live `lemon` 做手動業務流量。

## 8. 修改檔案

```text
crates/lt-api/tests/m00_us_011_review_fixes.rs
crates/lt-inventory/migrations/0007_purchase_return_reference_guard.sql（新）
crates/lt-inventory/src/lib.rs
crates/lt-purchasing/migrations/0003_runtime_org_guards.sql（新）
crates/lt-purchasing/src/lib.rs
docker/RUNTIME_ROLE.md
e2e/runtime-role-surface.mjs
reports/FIX-f02*.txt／.diff（實跑證據）
reports/FIX-f02.md
```
