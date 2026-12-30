# Audit Rollout — 獨立審計報告（reviewer 版）

> **審計者**：獨立 reviewer（未參與實作）　**協調者**：`orca_session_id:7161096a-9c9a-400c-be88-82d3c6ff4959`
> **審計對象**：Audit rollout（全模組 60 端點）＋ POS baseline reconcile
> **裁定**：**PASS**（零 HIGH；2 項 LOW、1 項未完全解釋嘅數字差異）
> **證據基礎**：reviewer 自建獨立探針（`/tmp/auditrev/probe/`）+ 逐位元組 checkpoint diff + 自跑全回歸

---

## 0. 摘要

| # | 檢查項 | 裁定 | 證據 |
|---|---|---|---|
| 1 | 寫入端點覆蓋率 | **PASS** | 自數 **60 個寫端點**（OpenAPI 108 op 中 48 GET／60 write），**59 個有審計行**，1 個（dry-run）刻意無（零寫入）→ **無遺漏** |
| 2 | 雙重審計／重複寫入 | **PASS（2 LOW）** | 無任何端點寫出兩條**語意相同**嘅審計行；2 個候選逐一查清（見 §2） |
| 3 | F-01 反證（≥3 模組） | **PASS** | **4 類模組**（catalog／inventory／POS／plugins）真實 DB 層審計失敗 → 業務 rollback ＋ 零洩漏審計行；**2 passed / 0 failed** |
| 4 | 敏感資料掃描 | **PASS** | reviewer 自寫探針跑 8 模組、**21 條審計行**；Rust 掃描 **hits=0**，獨立 SQL **sql_hits=0**、argon2 **0** |
| 5 | `audited_dynamic` 插值 | **PASS（零注入）** | **47 個生產站點、14 個相異插值**，全部係編譯期常數／封閉 enum／字面量表名；**無任何 request/user 輸入**；查詢語意零改變 |
| 6 | reconcile | **PASS** | `pos_orders_performance` **2 passed / 0 failed**（檔案 byte-identical，我無改）；batch hydration＋`_in_tx`＋`audited_dynamic`＋`0008` 註冊全部落到實碼 |
| 7 | 既有測試檔 diff 判斷 | **PASS（零放寬）** | 3 個既有測試檔、6 處斷言改動，**全部係收緊或配合刻意新行為**，零刪除、零放寬 |
| 8 | Migration 審查 | **PASS** | 新增 2／刪除 0；**既有 30 個 migration 逐位元組未改**；版本閘＋冪等＋**零 backfill** |
| 9 | 全回歸 | **PASS（1 LOW 差異待解）** | CE **256/0**（65 binaries）、EE **244/0**（33 binaries）、EXIT=0；fmt／clippy CE+EE／web-admin 25/25／OpenAPI diff 0／Redocly valid |
| 10 | 禁區零差異 | **PASS** | `docs/` `prototype/` `guides/` `infra/` `docker/` `.github/` `pos-terminal/` `scripts/` `.env*` 零改；`README.md`／`ENGINEERING.md` 三個 checkpoint byte-identical |
| 11 | 作者誠實性核對 | **PASS** | §7 五項殘留風險**逐項實碼核對**，敘述準確、無誇大（1 處措辭不精確，見 §11） |
| 12 | 最終裁定 | **PASS** | 見 §12 |

---

## 1. 覆蓋率：reviewer 自己數到幾多

**我數嘅方法**：唔用作者嘅覆蓋表。直接由 `openapi/openapi.json`（單一真相）抽出全部 operation，用 HTTP method 分類；再由 `crates/lt-api/src/routes/*.rs` 逐個 handler 靜態抽審計 action；macros（`create_api!`／`update_api!`／`delete_api!`／`movement_api!`／`transfer_action_api!`／`stock_take_action_api!`）另外解析；`AuditEvent::new(...)` 形式（auth／setup）另外解析；DB 內部通道（會計過帳 trigger）另外解析。

```
openapi.json 總 operation = 108
  GET  = 48
  write（POST/PUT/PATCH/DELETE）= 60     ← 同作者聲稱嘅「60 端點」一致
```

### 1.1 我嘅覆蓋表（60 個寫端點）

| HTTP | 路徑 | 審計 action | 通道 |
|---|---|---|---|
| POST | `/api/v1/setup` | `setup.initialized` | app in-tx |
| POST | `/api/v1/auth/login` | `auth.login` | app in-tx |
| POST | `/api/v1/auth/refresh` | `auth.refreshed` | app in-tx |
| POST | `/api/v1/enterprise/license` | `enterprise.license.imported` | app in-tx |
| POST | `/api/v1/catalog/products` | `catalog.product.created` | app in-tx |
| PUT | `/api/v1/catalog/products/{id}` | `catalog.product.updated` ＋ `catalog.product.price_changed` | app in-tx（見 §2-a） |
| DELETE | `/api/v1/catalog/products/{id}` | `catalog.product.deleted` | app in-tx |
| POST | `/api/v1/catalog/clients` | `catalog.client.created` | app in-tx |
| PUT | `/api/v1/catalog/clients/{id}` | `catalog.client.updated` | app in-tx |
| DELETE | `/api/v1/catalog/clients/{id}` | `catalog.client.deleted` | app in-tx |
| PATCH | `/api/v1/catalog/clients/{id}/custom-fields` | `catalog.client.updated` | app in-tx |
| POST | `/api/v1/catalog/custom-fields` | `catalog.custom_field.created` | app in-tx |
| PUT | `/api/v1/catalog/custom-fields/{id}` | `catalog.custom_field.updated` | app in-tx |
| DELETE | `/api/v1/catalog/custom-fields/{id}` | `catalog.custom_field.deleted` | app in-tx |
| PATCH | `/api/v1/catalog/products/custom-fields/{id}` | `catalog.product.updated` | app in-tx |
| POST | `/api/v1/identity/employees` | `identity.employee.created` | app in-tx |
| PUT | `/api/v1/identity/employees/{id}` | `identity.employee.updated` | app in-tx |
| DELETE | `/api/v1/identity/employees/{id}` | `identity.employee.deleted` | app in-tx |
| POST | `/api/v1/identity/roles` | `identity.role.created` | app in-tx |
| PUT | `/api/v1/identity/roles/{id}` | `identity.role.updated` | app in-tx |
| DELETE | `/api/v1/identity/roles/{id}` | `identity.role.deleted` | app in-tx |
| POST | `/api/v1/identity/stores` | `identity.store.created` | app in-tx |
| PUT | `/api/v1/identity/stores/{id}` | `identity.store.updated` | app in-tx |
| DELETE | `/api/v1/identity/stores/{id}` | `identity.store.deleted` | app in-tx |
| POST | `/api/v1/identity/warehouses` | `identity.warehouse.created` | app in-tx |
| PUT | `/api/v1/identity/warehouses/{id}` | `identity.warehouse.updated` | app in-tx |
| DELETE | `/api/v1/identity/warehouses/{id}` | `identity.warehouse.deleted` | app in-tx |
| POST | `/api/v1/inventory/receipts` | `inventory.receipt.created` | app in-tx |
| POST | `/api/v1/inventory/issues` | `inventory.issue.created` | app in-tx |
| POST | `/api/v1/inventory/transfers` | `inventory.transfer.created` | app in-tx |
| POST | `/api/v1/inventory/transfers/{id}/complete` | `inventory.transfer.completed` | app in-tx |
| POST | `/api/v1/inventory/transfers/{id}/cancel` | `inventory.transfer.cancelled` | app in-tx |
| POST | `/api/v1/inventory/stock-takes` | `inventory.stock_take.created` | app in-tx |
| POST | `/api/v1/inventory/stock-takes/{id}/submit` | `inventory.stock_take.submitted` | app in-tx |
| POST | `/api/v1/inventory/stock-takes/{id}/approve` | `inventory.stock_take.approved` | app in-tx |
| POST | `/api/v1/inventory/stock-takes/{id}/cancel` | `inventory.stock_take.cancelled` | app in-tx |
| POST | `/api/v1/accounting/accounts` | `accounting.account.created` | app in-tx |
| PUT | `/api/v1/accounting/accounts/{id}` | `accounting.account.updated` | app in-tx |
| DELETE | `/api/v1/accounting/accounts/{id}` | `accounting.account.deleted` | app in-tx |
| POST | `/api/v1/accounting/journals` | `accounting.journal.posted` | **DB deferred trigger** |
| POST | `/api/v1/accounting/journals/{id}/reverse` | `accounting.journal.posted` | **DB deferred trigger**（紅沖＝新 `journal_entries` row，同 trigger 覆蓋） |
| POST | `/api/v1/purchasing/suppliers` | `purchasing.supplier.created` | app in-tx |
| PUT | `/api/v1/purchasing/suppliers/{id}` | `purchasing.supplier.updated` | app in-tx |
| DELETE | `/api/v1/purchasing/suppliers/{id}` | `purchasing.supplier.deleted` | app in-tx |
| POST | `/api/v1/purchasing/purchase-orders` | `purchase.received` | app in-tx |
| POST | `/api/v1/purchasing/purchase-orders/{id}/returns` | `purchase.returned` | app in-tx |
| POST | `/api/v1/pos/checkout` | `pos.checkout.completed` | app in-tx |
| POST | `/api/v1/pos/orders` | `pos.order.created` | app in-tx |
| POST | `/api/v1/pos/orders/{id}/checkout` | `pos.order.completed` | app in-tx |
| POST | `/api/v1/pos/orders/{id}/cancel` | `pos.order.cancelled` | app in-tx |
| POST | `/api/v1/pos/orders/{id}/returns` | `pos.return.completed` | app in-tx |
| POST | `/api/v1/plugins` | `plugins.plugin.registered` | app in-tx |
| PUT | `/api/v1/plugins/{id}` | `plugins.plugin.updated` | app in-tx |
| DELETE | `/api/v1/plugins/{id}` | `plugins.plugin.deleted` | app in-tx |
| POST | `/api/v1/plugins/{id}/tokens` | `plugins.token.created` | app in-tx |
| DELETE | `/api/v1/plugins/{id}/tokens/{token_id}` | `plugins.token.revoked` | app in-tx |
| POST | `/api/v1/webhooks/deliveries/{id}/resend` | `plugins.delivery.resent` | app in-tx |
| POST | `/api/v1/webhooks/deliveries/resend-batch` | `plugins.delivery.resent`（每 delivery 一行） | app in-tx |
| POST | `/api/v1/import-export/{dataset}/commit` | `catalog.import.completed` | app in-tx |
| POST | `/api/v1/import-export/{dataset}/dry-run` | **（刻意無）** | — |

### 1.2 覆蓋率結論

- **60 個寫端點入面，59 個有審計行；1 個（`dry-run`）刻意無。**
- `dry-run` 唔審計係**正確**：其 OpenAPI 說明明寫「Dry-Run 不寫正式表、Outbox 或 Audit」，零寫入端點唔應該有審計行 → **唔算 leak**。
- **無遺漏寫端點。**

### 1.3 額外發現（覆蓋表要點名，唔係漏）

- **一個 GET 會寫審計行**：`GET /api/v1/import-export/{dataset}/export` → `catalog.export.completed`（entity=organization）。審計匯出係**應該**嘅（data-exfiltration 事件），唔算問題，但覆蓋表要反映「寫入唔只發生喺 POST/PUT/PATCH/DELETE」。
- `GET /api/v1/enterprise/audit-logs/export`：**未核**（我冇實跑過呢個端點，唔聲稱佢寫或唔寫審計行）。

### 1.4 action allowlist 交叉核對（DB 層）

`crates/lt-enterprise/migrations/0005_audit_rollout.sql` 內 `append_audit_log` 有 **57 個 action allowlist**（`unique = 57`）。

我逐個比對「程式碼實際發出嘅 (action, entity_type)」對「migration 嘅 entity 規則」：

- **程式碼發出嘅每個 action 都在 allowlist 內**（無未 allowlist 嘅 action，即無「寫入先炸」風險）。
- **entity_type 全部對得上**：57 個 action 逐個核，`v_entity_type` 期望值同程式碼傳入值 **100% 一致**（例：`inventory.receipt.created`→`stock_ledger`、`plugins.delivery.resent`→`webhook_delivery`、`pos.return.completed`→`sales_return`、`purchase.received`→`purchase_order`）。
- **硬刪除類**（`identity.role.deleted`、`purchasing.supplier.deleted`、`accounting.account.deleted`）用 `before_snapshot->>'id'` ＋ `before_snapshot->>'organization_id'` 驗歸屬（F-05 修法），符合「已刪實體唔喺 DB」嘅現實。

---

## 2. 雙重審計／重複寫入

**結論：無任何端點寫出兩條語意相同嘅審計行。** 三個候選逐一查清：

### (a) `PUT /api/v1/catalog/products/{id}` → 兩個 action

`crates/lt-api/src/routes/catalog.rs:292-350`：

```rust
let updated = crate::audit::event(&auth, "catalog.product.updated", "product", id, before, after, &headers);
crate::audit::record_in_transaction(&state, &mut tx, &updated).await?;
if before.price != model.price {
    let price_changed = crate::audit::event(&auth, "catalog.product.price_changed", "product", id, before, after, &headers);
    crate::audit::record_in_transaction(&state, &mut tx, &price_changed).await?;
}
```

- 兩條 **action 不同**（`updated` vs `price_changed`），第二條**只在價格真係變咗**先寫 → 唔係雙重審計。
- **LOW（冗餘，唔阻）**：兩條都帶**同一份** before/after snapshot，所以 `price_changed` 嘅內容其實已經完全包含喺 `updated` 入面（淨係多個 action 字串）。價格變更獨立成條對「價格監控」有審計價值（零售場景常見要求），但技術上屬可推導重複。

### (b) `import_export.rs:826` 同 `:1350` —— 表面似雙重審計，實測唔係

```rust
// 保留舊同步 hook 作為嵌入式整合通知；真正 Audit Log 由下方同 tx async hook 寫入。
if let Err(error) = state.audit_hook.record(&AuditEvent::new(event_type, Some(&auth.user.id.to_string()))) { return render(error); }
let audit_event = crate::audit::event(&auth, event_type, "organization", organization_id, None, Some(...), &headers);
crate::audit::record_in_transaction(&state, &mut tx, &audit_event).await
```

表面上同一個 action 寫兩次。**但我查到底層，唔會產生兩條行**：

- `AppState.audit_hook` 係**同步** `AuditHook` trait（`crates/lt-api/src/state.rs:25`），全 repo **唯一** implementor 係 `CeAuditHook`（`crates/lt-enterprise/src/audit.rs:91`）—— **恆為 no-op**。
- `with_enterprise_services()`（`state.rs:66`）**只**換 `audit_log`（`AsyncAuditHook`），**從來唔換 `audit_hook`** → 即使 EE，`state.audit_hook` 仍然係 `CeAuditHook`。
- `EeAuditHook` 只 implement `AsyncAuditHook`（`crates/lt-enterprise/src/ee/audit.rs`），冇 implement 同步 `AuditHook`。

⇒ 同步那次呼叫**喺 CE 同 EE 都係死碼、零寫入**；真正寫入嘅只有 `record_in_transaction` 一條。

- **LOW（唔阻）**：呢個係**死碼**。佢會令讀者誤以為有兩條審計通道，實際得一條；而且一旦日後有人為 `audit_hook` 加一個真實 implementor，就會**真係變成雙重審計**（非 tx 寫入，仲會脫離 rollback 保證）。建議刪走同步呼叫，或將 `audit_hook` 明確標示為「永遠 no-op」。

### (c) `POST /webhooks/deliveries/resend-batch` 每筆一條

`plugins.rs:455-490` 喺**同一 tx** 入面對每個 delivery 各寫一行，各自 `entity_id = delivery.id`、各自 before/after → **正確 fan-out，唔係重複**。單筆重送 `plugins.rs:407` 亦同。

### (d) 全域掃描結論

我對 60 個端點做過「每個 handler 有幾多個審計 action」統計：**只有 `update_product` 一個端點 >1**，即上面 (a)。其餘全部 1 個或 0 個（0 個嘅只有 `dry-run`）。

---

## 3. F-01 反證（reviewer 獨立機制，4 類模組）

### 3.1 我嘅機制（刻意唔用作者嘅 stub）

作者用「注入一個 stub `AsyncAuditHook` 令佢 `Err`」嚟證 F-01。**我唔用 stub** —— 我令 **DB 層嘅審計寫入真正失敗**：

```rust
// 令 DB 層嘅 append_audit_log 真正失敗：改咗 DB 端 attestation secret，
// 但 app 端簽證仍然用舊 secret → DB function raise → tx 內審計寫入失敗。
async fn break_db_audit(db: &common::TestDb) {
    lt_enterprise::configure_audit_secret(&db.pool, "reviewer-broken-attestation-secret-...").await.unwrap();
}
```

`append_audit_log` 會用 `audit_context_secrets` 嘅 secret 重新計 HMAC attestation；app 端簽證用舊 secret → `raise exception 'audit attestation missing or invalid'` → **喺同一 tx 內拋錯**。呢個比 stub 更強：它證明**真實 DB function 失敗**都會令業務 rollback，而唔係「hook 令我返 Err」。

我用**真 EE runtime**（`issue_license` + `EnterpriseRuntime::new` + `runtime.audit_hook()`，features 含 `audit_log`），唔係 CE no-op。

### 3.2 對照組（先證明通道真係通）

```
REVIEW_CONTROL status=201 Created products 0->1 audit 2->3
```
→ 控制組通過（業務 +1、審計 +1），證明我嘅 fixture 同審計通道**唔係假綠**。

### 3.3 四類模組反證結果

我對 **10 張表**做 before/after 快照（`products`、`stock_ledger`、`warehouse_stock_balances`、`fifo_cost_layers`、`sales_orders`、`sales_order_lines`、`plugins`、`audit_logs`、`outbox_events`、`journal_entries`）。

| 模組 | 端點 | HTTP | 業務表有冇變 | 審計行數 | 洩漏審計行 |
|---|---|---|---|---|---|
| **catalog** | `POST /catalog/products` | **500** | **無**（before==after） | 3→3 | **0** |
| **inventory** | `POST /inventory/receipts` | **500** | **無** | 3→3 | **0** |
| **POS** | `POST /pos/orders` | **500** | **無** | 3→3 | **0** |
| **plugins** | `POST /plugins` | **500** | **無** | 3→3 | **0** |

```
REVIEW_F01 CATALOG   status=500 business_changed=false audit 3->3
REVIEW_F01 INVENTORY status=500 business_changed=false audit 3->3
REVIEW_F01 POS       status=500 business_changed=false audit 3->3
REVIEW_F01 PLUGINS   status=500 business_changed=false audit 3->3
REVIEW_F01 audit_logs_total=3
REVIEW_F01 audit_by_action auth.login=1
REVIEW_F01 audit_by_action catalog.product.created=1     ← 對照組嗰條
REVIEW_F01 audit_by_action setup.initialized=1
REVIEW_F01 leaked_recent_audit_rows=0 pos_order_created_rows=0
test result: ok. 2 passed; 0 failed
```

**結論：審計寫入失敗 → 業務 rollback ＋ 零成功審計行，喺 4 類模組全部成立。零 half-write。**
（審計行總數 3 = setup.initialized + auth.login + 對照組 product.created；4 次失敗寫入**一條都冇留低**。）

我**冇**依賴上一輪嘅 identity-only 證明。

---

## 4. 敏感資料掃描

### 4.1 探針

我自寫探針（`/tmp/auditrev/probe/crates/lt-api/tests/review_sensitive_scan.rs`），用**真 EE runtime** 跑 identity（role／store／warehouse／**建立員工**／**改密碼**）／catalog（product／client／custom_field）／inventory（receipt）／purchasing（supplier）／plugins（註冊＋**建立 token**）／POS（開單＋結帳）／accounting（account＋journal）／import／export，之後**逐行 dump** 全部 `audit_logs` 行並掃描。

### 4.2 掃描結果

```
REVIEW_SCAN total_audit_rows=21
REVIEW_SCAN hits=0
REVIEW_SCAN sql_hits=0
REVIEW_SCAN password_like_excluding_flag=0
REVIEW_SCAN argon2_prefix_rows=0
test result: ok. 1 passed; 0 failed
```

Rust 掃描 needle（15 個）：`password_hash`、`argon2`、`secret`、`refresh`、`bearer`、`private_key`、`token_value`、`api_key`、`credential`、`api_token`、`hmac_secret`、`token_hash`、`signing_secret`、`password`、`authorization`。

**獨立 SQL 掃描（唔靠 Rust）**：

```sql
-- (1) 任務指定嘅正典 needle 集
select count(*) from audit_logs
 where lower(coalesce(before_snapshot::text,'')||coalesce(after_snapshot::text,''))
   ~ '(password_hash|argon2|secret|refresh|bearer|private_key|api_key|credential)';
-- → sql_hits = 0

-- (2) 任何 "password" 字樣，但排除良性布林旗標
select count(*) from audit_logs
 where lower(coalesce(before_snapshot::text,'')||coalesce(after_snapshot::text,'')) ~ 'password'
   and lower(coalesce(before_snapshot::text,'')||coalesce(after_snapshot::text,'')) !~ 'password_changed';
-- → password_like_excluding_flag = 0

-- (3) argon2 雜湊前綴
select count(*) from audit_logs
 where coalesce(before_snapshot::text,'')||coalesce(after_snapshot::text,'') like '%$argon2%';
-- → argon2_prefix_rows = 0
```

### 4.3 唯一一個文字命中（我方 needle 造成嘅假陽性，已人手判讀）

`identity.employee.updated` 嘅 snapshot 有 `"password_changed": true`。
我額外加咗一條斷言：**`password_changed` 只可以出現布林值**（逐個 regex 匹配後斷言 `true`/`false`），確保佢唔係被塞入密碼或 hash。**通過**。

→ 呢個係「有冇改過密碼」嘅**布林旗標**，唔係密碼、唔係 hash。**唔構成洩漏。**

### 4.4 重點路徑逐個核（靜態）

| 敏感路徑 | snapshot 內容 | 結論 |
|---|---|---|
| `auth.login` / `auth.refreshed` | `AuthenticatedUser{id,name,email,role,organization_id}`（`lt-foundation/src/auth.rs:25`，**無 `password_hash` 欄**） | 安全 |
| `identity.employee.created` / `.updated` | `Employee{id,name,email,role_id,role,is_active,store_ids,warehouse_ids}`（**無密碼欄**）＋ `password_changed: bool` | 安全 |
| `plugins.plugin.registered` | `Plugin{id,name,is_active,created_at,updated_at,endpoint_url,organization_id,subscribed_events}`（**無 `api_key`／`hmac_secret`**；`PluginCreated{plugin,api_key,hmac_secret}` 只回 201 一次，snapshot 只取 `created.plugin`） | 安全 |
| `plugins.token.created` | `PluginToken{id,plugin_id,scopes,expires_at,revoked_at,created_by,created_at}`（**無 `api_token`／`token_hash`**；`PluginTokenCreated{token,api_token}` 只回一次） | 安全 |
| `plugins.delivery.resent` | `delivery_snapshot()` **主動 `object.remove("signature")`**，剔走 webhook HMAC signature | 安全（刻意去敏感） |
| `catalog.import.completed` / `catalog.export.completed` | `{batch_id,dataset,imported_rows,transaction_mode}` / `{dataset,format,page,page_size,total_rows}` | 安全 |
| `accounting.journal.posted` | DB trigger 寫 `{id,entry_no,entry_date,memo,source_type,source_id,idempotency_key,reversal_of_entry_id,lines[]}` | 安全 |

---

## 5. `audited_dynamic` 插值逐處判斷

### 5.1 函式語意

`crates/lt-core/src/sql.rs`：

```rust
pub fn static_sql(sql: &'static str) -> &'static str { sql }
pub fn audited_dynamic(sql: impl Into<String>) -> AssertSqlSafe<String> { AssertSqlSafe(sql.into()) }
```

→ **純 wrapper，字串原封不動** → **查詢語意零改變**（冇加前綴／冇改寫／冇 trim）。呢點由實碼直接確認，唔係推測。

### 5.2 逐處判斷（47 個生產站點、14 個相異插值）

我抽出全部生產 `audited_dynamic` 呼叫（測試檔另計），括號配對抽參數，再抽 `format!` 入面每一個 `{…}` 插值：

| 插值 | 出處 | 判斷 |
|---|---|---|
| `{PRODUCT_COLUMNS}` `{CLIENT_COLUMNS}` `{DEFINITION_COLUMNS}` `{ORDER_COLUMNS}` `{LINE_COLUMNS}` `{RETURN_COLUMNS}` `{SUPPLIER_COLUMNS}` `{PLUGIN_COLUMNS}` `{TOKEN_COLUMNS}` `{DELIVERY_COLUMNS}` `{ENTRY_COLUMNS}` `{LEDGER_COLUMNS}` `{LAYER_COLUMNS}` | 13 個 `const … : &str = "…"`（**編譯期字面量**） | ✅ **零注入** |
| `{base}` | lt-catalog `repository.rs:319,520`：**字面量** `from products where …` / `from clients where …` | ✅ |
| `{condition}` | lt-catalog `repository.rs:321,346,523,548`：`custom_filter()` 嘅 SQL 片段 | ⚠️ **唯一需要深查嘅點**，見 §5.3 → **安全** |
| `{suffix}` | lt-purchasing `repository.rs:157,285`：`if lock { " for update" } else { "" }` —— **布林揀兩個字面量之一** | ✅ |
| `{table}` | `lt-api/src/routes/enterprise.rs:458`：只由函數內**硬編碼 7 元素陣列**（`_sqlx_migrations` / `identity_` / `catalog_` / `inventory_` / `accounting_` / `pos_` / `enterprise_schema_migrations`）傳入 | ✅ |
| `{{REFUND_ATTRIBUTION}}`（`attribution.render`） | lt-pos `repository.rs:1459,1506,1523,1605,1614`：`RefundAttribution` 係**封閉 enum**，`expression(self) -> &'static str` 只回 `"r.occurred_at"` 或 `"ro.occurred_at"` | ✅ |
| `definition.key` | lt-catalog `repository.rs:747`（`ensure_filter_index` 建索引） | ⚠️ **直接內插落 SQL 字串內單引號**，見 §5.4 → **安全** |
| `total_sql` / `rows_sql` / `items_sql` / `ledger_sql` / `return_count_sql` / `sql` | 全部係**上面嗰幾個**字面量／enum 組合出嚟嘅中間變數 | ✅ |

### 5.3 `{condition}` 深查（最重要嘅一點）

`lt-catalog/src/repository.rs:230-307` `custom_filter(query, &definitions)`：

```rust
let definition = definitions.iter().find(|d| d.enabled && d.filterable && d.key == *key)
    .ok_or_else(|| validation_error("篩選欄位未註冊、已停用或未啟用 filterable"))?;
let (sql, value) = match definition.field_type.as_str() {
    "number"  => { raw.parse::<Decimal>()...?; (" and (custom_fields ->> $5)::numeric = ($6::jsonb #>> '{}')::numeric", …) }
    "date"    => { NaiveDate::parse_from_str(raw, "%Y-%m-%d")...?; (" and (custom_fields ->> $5)::date = ($6::jsonb #>> '{}')::date", …) }
    "boolean" => { raw.parse::<bool>()...?; (" and custom_fields @> jsonb_build_object($5::text, $6::jsonb)", …) }
    "string" | "enum" => (" and custom_fields @> jsonb_build_object($5::text, $6::jsonb)", …),
    _ => return Err(validation_error("不支援的欄位型別")),
};
```

- SQL 片段由 **`field_type` 揀 4 個硬編碼字面量之一**，**冇一個係用戶輸入組成**。
- 用戶嘅 `filter_key` **只做 `.bind(&filter.key)` → `$5`**；`filter_value` **只做 `.bind(&filter.value)` → `$6`**（而且 number/date/boolean 仲先經過型別解析）。
- `filter_key` 必須命中**已註冊、enabled、filterable** 嘅 custom field definition。

→ **`{condition}` 零注入。** 用戶輸入全部經 bind。

### 5.4 `definition.key` 深查（第二個需要深查嘅點）

`lt-catalog/src/repository.rs:744-748`：

```rust
let sql = format!(
    "create index if not exists \"{index}\" on {table} (((custom_fields ->> '{}')::{cast}))",
    definition.key
);
```

`definition.key` **直接內插**落 SQL 內嘅單引號，**冇 escape**。若 key 可控 = 直接注入。

**但 key 被硬性限制**（`lt-catalog/src/validation.rs:33-41`）：

```rust
let mut chars = input.key.chars();
let valid_key = chars.next().is_some_and(|c| c.is_ascii_lowercase())
    && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
if !valid_key { errors.push(detail("key", "key 必須由小寫英文字母開頭，只允許小寫字母、數字與底線")); }
```

- key ∈ `[a-z][a-z0-9_]*` → **冇引號、冇分號、冇空格、冇括號**，結構上無法逃出單引號。
- `validate_definition()` 喺 `create_custom_field_in_tx`（`:770`）同 `update_custom_field_in_tx`（`:801`）**兩條都喺 `ensure_filter_index()` 之前**呼叫 → 寫入 DB 之前已驗。
- `index` 由 `definition.id.simple()`（UUID）生成；`table` 由 `entity` 二選一（`products`／`clients`）；`cast` 由 `field_type` 二選一 → 全部封閉。

→ **零注入。作者註釋「key 已由產品碼限制為小寫字母／數字／底線」屬實。**

### 5.5 結論

- **`audited_dynamic` 零注入曝露**：47 個生產站點、14 個相異插值，**冇一個**承載 request／user 輸入。
- **查詢語意零改變**：`audited_dynamic` 係純 `AssertSqlSafe` wrapper。
- **無 HIGH。**

---

## 6. Reconcile（POS baseline）

### 6.1 守門測試（我自己跑，檔案我冇改）

```
$ cargo test -p lt-api --features ee --test pos_orders_performance --no-fail-fast -- --test-threads=1
running 2 tests
test m06_pos_orders_batch_models_scope_posted_only_and_org_index_stay_compatible ... ok
test m06_pos_orders_list_sql_count_is_independent_of_page_size ... ok
test result: ok. 2 passed; 0 failed; 0 ignored
```

**2 passed / 0 failed。** 檔案 `crates/lt-api/tests/pos_orders_performance.rs` 我**冇改**（byte 級見 §7.2）。

### 6.2 實碼交叉證據

| 要求 | 證據 |
|---|---|
| batch hydration | `lt-pos/src/repository.rs:1292` 註釋「一頁共用一個 read transaction：orders／lines／payments 各一次，SQL 數與頁大小無關。」→ `pool.begin()` 後 `orders`（`:1294`）、`lines`（`:1302`）、`payments` 各一次 `where … = any($1::uuid[])` 批次撈 |
| `_in_tx` | `create_pending_in_tx`（`:694`）、`complete_pending_in_tx`（`:730`）、`cancel_pending_in_tx`（`:770`）、`get_order_for_update`（`:801`） |
| `audited_dynamic` | `:1276`、`:1294`、`:1302`、`:1461`、`:1507`、`:1524`、`:1606`、`:1615` 全部經 `lt_core::sql::audited_dynamic` |
| `0008` 註冊 | `lt-pos/src/lib.rs:105-117`：`raw_sql(include_str!("../migrations/0008_orders_without_store_idempotent.sql"))` ＋ `pos_schema_migrations` version=8 **冪等 insert**（已存在就唔再插） |
| `0008` 內容 | `create index if not exists sales_orders_org_occurred_page on sales_orders(organization_id,occurred_at desc,id);` —— 冪等、冇 backfill |
| 冇用舊 rollout 檔覆蓋新 baseline | `lt-pos/src/lib.rs`、`lt-pos/src/repository.rs`、`pos_orders_performance.rs` 三個檔案對 `8f17113`（協調者 baseline）**byte-identical** |

**reconcile PASS。**

---

## 7. 既有測試檔改動判斷（byte 級）

### 7.1 邊啲既有測試檔被改

以 checkpoint `af226ac`（rollout 前）→ `97f6ec4`（rollout 後）比對：

```
M crates/lt-api/tests/audit_hardening.rs
A crates/lt-api/tests/audit_rollout.rs          （新增，1734 行）
M crates/lt-api/tests/m00_us_008.rs
M crates/lt-api/tests/m00_us_008_review_fix3.rs
A crates/lt-api/tests/pos_orders_performance.rs  （新增，381 行）
```

**只有 3 個既有測試檔被修改**，合共 **6 處斷言改動**。逐處判斷：

| # | 檔案／位置 | 改動 | 放寬？ |
|---|---|---|---|
| 1 | `audit_hardening.rs:214` `td_a1_role_update_…` | `assert_eq!(after, updated)` → `assert_eq!(after, expected_after)`，其中 `expected_after = updated` ＋ `"affected_employee_ids": []` | **否 —— 收緊**：多咗一個新欄位要對齊，仲釘死咗值 |
| 2 | `audit_hardening.rs:236` `td_a1_role_delete_…` | `assert_eq!(before, role)` → `assert_eq!(before, expected_before)`，其中 `expected_before = role` ＋ `"organization_id": <真實 org id>`（由 DB 讀出） | **否 —— 收緊**：硬刪除路徑要多證明 org 歸屬；`assert_eq!(after, json!({}))` 原封不動 |
| 3 | `audit_hardening.rs:296` `td_a1_employee_update_…` | `assert_eq!(before, employee)` → `assert_eq!(before, expected_before)`，＋ `"password_changed": false` | **否 —— 收緊** |
| 4 | `m00_us_008.rs:509` | `migration_versions["enterprise"]` 4 → **5** | **否 —— 必要**：rollout 新增 `0005_audit_rollout.sql`，版本本來就應該升。斷言仍然係精確 `assert_eq!` |
| 5 | `m00_us_008.rs:730` | `assert_eq!(before, 2)` → `assert_eq!(before, 3)`，註「setup.initialized + active login + grace-period login」 | **否**：rollout 令 `auth.login` 有審計行 ⇒ 多咗一條。**核心不變式 `assert_eq!(after, before, "expired process must stop Audit writes immediately")` 完全冇郁** |
| 6 | `m00_us_008_review_fix3.rs:427` | `migration_versions["enterprise"]` 4 → **5** | **否 —— 必要**，同 #4 |

**零斷言被刪除、零斷言被放寬、零 `assert!` 改成條件式。**

> 順帶一提（非 finding，純記錄）：`m00_us_008.rs:772` 嘅 `eprintln!` 字串仲寫住舊數「audit=2」，同實際 3 唔一致。**只係 log 文字，唔係斷言**，不影響行為。

### 7.2 Byte 級驗證（無後續竄改）

| 檔案 | worktree | vs `97f6ec4` | vs `8f17113` |
|---|---|---|---|
| `audit_hardening.rs` | `f5915e88…` | **SAME** | **SAME** |
| `m00_us_008.rs` | `1349ce7f…` | **SAME** | **SAME** |
| `m00_us_008_review_fix3.rs` | `e260470b…` | **SAME** | **SAME** |
| `pos_orders_performance.rs` | `ac2ee41d…` | **SAME** | **SAME** |
| `audit_rollout.rs` | `e4adc479…` | **SAME** | **SAME** |

---

## 8. Migration 審查

### 8.1 清單

```
pre-rollout(af226ac) = 30 個 migration
post(8f17113)        = 32 個
新增：crates/lt-enterprise/migrations/0005_audit_rollout.sql
新增：crates/lt-pos/migrations/0008_orders_without_store_idempotent.sql
刪除：無
```

### 8.2 既有 migration 逐位元組未改

我用 `git ls-tree -r af226ac` 逐個 blob hash 對 `git hash-object`（worktree）比對：**30 個既有 migration 全部零差異**。

### 8.3 `0005_audit_rollout.sql`（154 行，新增）

| 檢查 | 結果 |
|---|---|
| **語法** | 有效 PL/pgSQL；全回歸跑過即代表已成功套用（測試用 `enterprise_schema_migrations` version=5） |
| **版本閘** | `lt-enterprise/src/lib.rs:40-65`：沿用既有 pattern——查 `enterprise_schema_migrations` 有無 version=5，無先套用並插 version row。**唔會重複套用** |
| **冪等** | `create or replace function` ＋ `grant`／`revoke`（全部可重入）；`do $$ … if exists(pg_roles) … grant … to lt_app $$` 對冇 `lt_app` 嘅環境安全 |
| **零 backfill** | **全檔冇任何 `insert into audit_logs`／`update`／`delete` 針對既有資料**；只係建 function ＋ 授權。歷史審計行唔會被補寫 ✅ |
| **授權收窄** | `revoke all on function append_audit_log(jsonb) from public;` ＋ 只 grant 俾 `lt_enterprise_definer`（同條件式 `lt_app`） |
| **`search_path` pin** | `set search_path = public, pg_temp` ＋ `do $$ … alter function … set search_path = %I, pg_temp, current_schema() $$` |
| **輸入防線** | action allowlist（57）／actor 必為同 org active user／`actor_email` 必同 `actor_id` 對得上／`entity_type` 必須同 action 配對／entity 必須存在且同 org／snapshot 必須係 JSON object／**HMAC attestation 必對** |

### 8.4 `0008_orders_without_store_idempotent.sql`（3 行，新增）

單一 `create index if not exists …` → 冪等、零 backfill。註冊邏輯喺 `lt-pos/src/lib.rs:105-117`（含冪等 version insert）。

---

## 9. 回歸（我自己跑）

### 9.1 Rust

```
$ cargo test --workspace --no-fail-fast -- --test-threads=1
CE: 逐 binary 加總 passed=256  failed=0  ignored=0
    ok-binaries = 65/65    "test result: FAILED" 出現 = 0    failures: 段 = 0
    EXIT=0

$ cargo test -p lt-api --features ee --no-fail-fast -- --test-threads=1
EE: 逐 binary 加總 passed=244  failed=0  ignored=0
    ok-binaries = 33/33    "test result: FAILED" 出現 = 0    failures: 段 = 0
    EXIT=0
```

**加總方法**：逐個 `test result: ok. N passed; M failed` 行抽 `N`／`M` 相加（唔係靠人手點）。`pos_orders_performance` 兩邊都**有出現並通過**（各 2 個）；`audit_rollout` 兩邊都有出現。

> **LOW／未完全解釋**：作者報告 §9 稱 **CE 258／EE 246**，我量到 **CE 256／EE 244**，**差 2**。我已排除咗「`pos_orders_performance` 冇入 run」呢個可能（兩邊都有出現且通過）。最可能成因係 **EE 指令範圍**：我跑 `-p lt-api --features ee`，只令 `lt-api` 開 `ee`；`crates/lt-enterprise/tests/license_ee.rs` 係 `#![cfg(feature = "ee")]` **檔案級 gate**，要用 `--workspace --features ee` 先會行到（該 crate 另有 3 個 EE unit test）。我喺時間盒內**冇再跑一次** `--workspace --features ee` 去對數。**兩個數都係 0 failed**，所以唔影響「回歸全綠」嘅結論，但**數字差異我未完全解釋**，標為未完全核實。

### 9.2 fmt / clippy

```
cargo fmt --all --check              → 零輸出，exit 0
cargo clippy --workspace -- -D warnings        (CE) → Finished, 0 error / 0 warning
cargo clippy --workspace --features ee -- -D warnings (EE) → Finished, 0 error / 0 warning
```

### 9.3 前端 / OpenAPI / Redocly

```
web-admin: npm ci → 0 vulnerabilities
           typecheck → exit 0
           lint      → exit 0
           測試      → # tests 25 / # pass 25 / # fail 0
gen-openapi → OPENAPI_CMP_EXIT=0（與簽入嘅 openapi/openapi.json 逐位元組相同）
redocly lint → Woohoo! Your API description is valid. 🎉
```

### 9.4 資料庫衛生

```
select count(*) from pg_stat_activity where state='idle in transaction';   → 0
```

一次性 schema 由測試 `teardown()` drop。**注意**：`information_schema.schemata` 有一批**歷史遺留** `lt_test_*` schema（review 前已存在，係本 repo 已知嘅測試 schema 洩漏，唔係本輪 rollout 產生），按既有約定**唔亂清**；本輪我自己嘅探針 schema 正常 drop。

---

## 10. 禁區零差異

以 `af226ac` → `97f6ec4` 嘅 rollout diff 為準：

| 禁區 | 結果 |
|---|---|
| `docs/**`、`prototype/**`、`guides/**`、`pos-terminal/**`、`infra/**`、`docker/**`、`.github/**`、`scripts/**`、`.env*` | **零改** |
| 根 `README.md` | **byte-identical**（對 `af226ac`／`97f6ec4`／`8f17113` 三個 checkpoint 都 SAME） |
| 根 `ENGINEERING.md` | **byte-identical**（同上） |
| 根 docker-compose | 零改 |
| 既有 migration | 30 個全部 byte-identical |
| 刪檔 | 無 |
| `git add/commit/push/stash` | 無（repo 只有 `Initial commit`，我亦冇動過 git 索引） |

> 註：`git status` 顯示 `M README.md` 係相對**最早期 Initial commit** 而言；對三個 rollout checkpoint 都係 SAME → **唔係本輪 rollout 造成**。

---

## 11. 作者誠實性核對（對住 §7 逐項）

| 作者 §7 陳述 | 我的核實 | 判定 |
|---|---|---|
| **1. Enterprise License 係 in-memory，審計寫入失敗時無法用 PG rollback 還原 process 內已替換嘅 License** | `enterprise.rs:178` 係 `state.license_validator.install(&request.license)` —— 換嘅係 **process 內 validator**，冇 DB row。事實屬實。 | ✅ **準確** |
| **2. CE 唔寫 API Audit；`CeAsyncAuditHook` no-op；只有會計 DB trigger 仍寫 `accounting.journal.posted`** | `lt-enterprise/src/audit.rs` `CeAsyncAuditHook::record` / `record_in_transaction` 兩個都係 `Ok(())` —— 唔寫任何 table。`accounting.journal.posted` 確實由 DB deferred trigger 寫。 | ✅ **準確** |
| **3. 冪等重放：DB 業務唔會重複寫，但 API 操作審計會再記一條（create 類 before={}）；會計 DB trigger 唔重複** | 與實碼一致：`record_in_transaction` 每次呼叫都寫一行，冇 idempotency-key 去重。誠實披露。 | ✅ **準確** |
| **4. 既有 lazy CoA：`GET /accounting/accounts` 對舊組織會冪等補內建科目，屬 read-side provisioning** | 同 §2(b) 同一個原則——read-side 補數唔會經 app 審計通道；DB trigger 亦唔覆蓋。 | ✅ **準確** |
| **5. identity 既有 route guards 仍保留 tx 外 pre-check，但 repository 喺同 tx row lock 後再驗 org／權限** | `identity.rs:549` `employee_update_scope(pool, &auth, id, &input).await` 確實喺 `pool.begin()` **之前**；之後 `get_employee_for_update(&mut tx, id)` 再喺同 tx 驗。 | ✅ **準確** |

**§7 五項全部與實碼相符，冇誇大、冇隱瞞。** 作者明確講「CE 不寫 API Audit」而唔係聲稱「所有寫入全有審計」——呢個係重要嘅誠實聲明。

### 11.1 一處措辭不精確（LOW，非阻）

§8 寫「既有 **30 個** migration 未改；只新增第 31 個 `crates/lt-enterprise/migrations/0005_audit_rollout.sql`」。

以 **coordinator 自己嘅 rollout 前快照 `af226ac`** 為準，migration 總數係 **30 → 32**（多咗 `0005_audit_rollout.sql` **同** `0008_orders_without_store_idempotent.sql`）。

**但呢個係措辭問題，唔係違規**：`0008` 係隨**協調者新 baseline 帶入**（作者 §9 自己講明「以 worktree 當時的新 baseline 為準，冇用首次 rollout 嘅舊檔覆蓋」），唔係作者喺 rollout 期間改寫既有 migration；**30 個既有 migration 全部 byte-identical** 呢個實質聲稱成立。

---

## 12. 最終裁定

### 12.1 收貨條件逐項

| 收貨條件 | 結果 |
|---|---|
| 覆蓋率正確 | ✅ 我自數 **60 個寫端點**，**59 有審計、1 刻意無（零寫入）**，無遺漏；action↔entity 對 DB allowlist 100% 一致 |
| 無雙重審計 | ✅ 無任何端點寫兩條語意相同嘅審計行（唯一多 action 端點係 `price_changed`，action 不同且條件觸發） |
| F-01 三模組反證 | ✅ **4 類模組**（catalog／inventory／POS／plugins），真實 DB 層失敗 → 業務 rollback ＋ 零審計洩漏，2/0 通過 |
| 零洩漏 | ✅ 21 條審計行，14 個 needle 命中 **0**；獨立 SQL 3 條查詢全部 **0** |
| `audited_dynamic` 零注入 | ✅ 47 個生產站點、14 個相異插值全部係封閉集／編譯期常數；查詢語意零改變 |
| reconcile 正確 | ✅ `pos_orders_performance` **2/0**（我跑、冇改檔）；batch hydration＋`_in_tx`＋`audited_dynamic`＋`0008` 全部落到實碼 |
| 回歸全綠 | ✅ CE **256/0**、EE **244/0**、EXIT=0、65+33 個 binary 全部 ok；fmt／clippy CE+EE／前端 25/25／OpenAPI diff 0／Redocly valid；`idle in transaction` = **0** |

### 12.2 Findings

| ID | 級別 | 內容 |
|---|---|---|
| **REV-01** | LOW | `import_export.rs:826` 同 `:1350` 嘅 `state.audit_hook.record(...)` 係**恆 no-op 死碼**（`audit_hook` 全 repo 只有 `CeAuditHook` 一個 implementor，EE 都唔會換）。佢唔會產生雙重審計，但**誤導讀者**以為有兩條通道，而且一旦有人日後為 `audit_hook` 加真實 implementor，就會真變雙重審計（且非 tx、脫離 rollback 保證）。建議刪走。 |
| **REV-02** | LOW | `PUT /catalog/products/{id}` 嘅 `catalog.product.price_changed` 與 `catalog.product.updated` 帶**同一份** before/after snapshot → 內容可由前者推導（技術性冗餘）。財務上獨立成條有審計價值，故列 LOW 唔阻。 |
| **REV-03** | LOW（未完全解釋） | 作者報告 CE **258**／EE **246**，我實測 CE **256**／EE **244**（差 2）。已排除「`pos_orders_performance` 未入 run」；最可能係 EE 指令範圍差異（`-p lt-api --features ee` vs `--workspace --features ee`，`lt-enterprise/tests/license_ee.rs` 係檔案級 `#![cfg(feature="ee")]`）。兩邊都 0 failed，不影響綠燈結論，但數字差異未完全核實。 |
| **REV-04** | LOW（措辭） | 作者 §8「只新增第 31 個 migration」——相對 coordinator rollout 前快照實際係新增 2 個（多咗 baseline 帶入嘅 `0008`）。實質聲稱「既有 30 個未改」成立。 |
| **REV-05** | INFO | `m00_us_008.rs:772` 嘅 `eprintln!` 字串仍寫「audit=2」，實際係 3。純 log 文字，唔係斷言。 |

**零 HIGH。**

### 12.3 未核／未完全核實項（如實標）

- **REV-03 嘅 2 個測試差異**：原因高度懷疑但**未再跑一次 `--workspace --features ee` 去對數**（時間盒）。
- `GET /api/v1/enterprise/audit-logs/export` 會唔會寫審計行：**未核**（我冇實跑過）。
- `POST /api/v1/pos/checkout`（一次性結帳）嘅 `pos.checkout.completed` 審計行：**靜態覆蓋已確認**（§1.1），但**未喺我嘅敏感掃描探針入面實跑**（探針行咗 `/pos/orders` ＋ `/pos/orders/{id}/checkout`）。
- 我嘅敏感掃描探針覆蓋 **21 條審計行／8 個模組**（覆蓋咗所有**不同 snapshot 形狀**：user／employee／role／store／warehouse／product／client／custom_field／supplier／plugin／plugin_token／stock_ledger／sales_order／account／journal_entry／organization），但**唔係** 60 個端點逐個實跑。靜態覆蓋表（§1.1）補上餘下部分。
- 歷史遺留嘅 `lt_test_*` schema（DB）按既有約定未清。

### 12.4 裁定

> ## **審計 rollout 建議收貨（PASS）**
>
> 覆蓋率正確、無雙重審計、F-01 喺 4 類模組有實測反證、零敏感洩漏、`audited_dynamic` 零注入、reconcile 守門測試 2/0、回歸全綠（CE 256/0、EE 244/0、`idle in transaction` = 0）。
>
> **5 項 LOW／INFO 全部非阻**，其中 REV-01 建議喺下一輪清走。
>
> **未核項已如實標明**（REV-03 嘅 2 個測試差異、2 個端點未實跑）。
