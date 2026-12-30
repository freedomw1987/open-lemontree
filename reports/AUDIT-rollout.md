# Audit Rollout — F-01～F-07 全模組審計覆蓋與實證

日期：2026-12-29  
工作目錄：`/Users/apple/orca/workspaces/open-lemontree/audit-rollout`  
DB：每個測試使用獨立 `lt_test_<uuid>` schema；沒有跑根 `docker compose`、沒有改 live 帳號。

> 來源備註：任務指定的 `reports/AUDIT-hardening-review.md` 在工作區及兄弟 worktree 均不存在；已於開始時透過 `task-update` 告知 coordinator。實作依任務內逐字列出的 reviewer F-01～F-07 準則，並完整讀取 `AUDIT-hardening.md`、兩個 audit hook 與 `dav-developer` 全檔。

## 0. 結果摘要

- **60 個寫入端點／操作全部有對應審計事件**；除 enterprise 的 in-memory License 安裝外，業務寫入與審計均同一 PostgreSQL transaction。License 個案在「殘留風險」明確列出。
- F-01 反證涵蓋 **auth、setup、catalog、inventory、POS、plugins、purchasing、accounting、import、export**：注入 audit 失敗後全部 HTTP 500、業務 before==after、零新增成功審計。
- F-04 空字串與相同密碼均為 no-op／false；真正改密碼才 true，before／after 形狀對稱，沒有 hash／明文。
- F-05 硬刪 role 的 before snapshot 加 `organization_id`，DB 同時驗 id＋org；F-06 以一條匯總事件記全部受影響員工並行鎖；F-07 以真實交錯 transaction 證明 scope 讀取與寫入同一 locked snapshot。
- 新探針 **17/17 EE、2/2 CE**；identity 既有探針 **14/14 EE**。全量：**CE 256/0、EE 244/0**；CE 後續 auth 變更再跑新增 CE 2/2＋`m00_us_001` 8/8。全量 `cargo test` 共 3 次（CE 1、EE 2），符合上限。
- fmt、CE／EE clippy、OpenAPI diff 0、Redocly、前端 typecheck／lint／**25/25** 全過。

原始輸出：
- `reports/AUDIT-rollout-evidence.log`：17 個新探針、逐模組 `AUDIT_SQL` before／after、F-01～F-07、敏感字掃描。
- `reports/AUDIT-rollout-identity-evidence.log`：identity 12 主檔端點及 TD-A2 concurrency 的 14 個探針。

## 1. 完整審計覆蓋表（由 route registry＋repository 實讀得出）

「同一 tx」指業務寫入、Outbox（如有）及 Audit 共用同一 transaction；CE hook no-op 的限制見 §7。

### identity（14）

| 端點／操作 | 有審計？ | 事件名 | 同一 tx？ | 備註 |
|---|---|---|---|---|
| POST `/api/v1/auth/login` | 是 | `auth.login` | 是 | Refresh Token 與 Audit 同生同死；不記 token |
| POST `/api/v1/auth/refresh` | 是 | `auth.refreshed` | 是 | 舊 token revoke＋新 token＋Audit；不記 token/hash |
| POST `/identity/employees` | 是 | `identity.employee.created` | 是 | before={} |
| PUT `/identity/employees/{id}` | 是 | `identity.employee.updated` | 是 | row lock；對稱 `password_changed` |
| DELETE `/identity/employees/{id}` | 是 | `identity.employee.deleted` | 是 | 停用前 snapshot |
| POST `/identity/roles` | 是 | `identity.role.created` | 是 | before={} |
| PUT `/identity/roles/{id}` | 是 | `identity.role.updated` | 是 | 含 `affected_employee_ids` |
| DELETE `/identity/roles/{id}` | 是 | `identity.role.deleted` | 是 | 硬刪前 id＋org snapshot |
| POST `/identity/stores` | 是 | `identity.store.created` | 是 | before={} |
| PUT `/identity/stores/{id}` | 是 | `identity.store.updated` | 是 | row lock |
| DELETE `/identity/stores/{id}` | 是 | `identity.store.deleted` | 是 | 停用前 snapshot |
| POST `/identity/warehouses` | 是 | `identity.warehouse.created` | 是 | before={} |
| PUT `/identity/warehouses/{id}` | 是 | `identity.warehouse.updated` | 是 | row lock |
| DELETE `/identity/warehouses/{id}` | 是 | `identity.warehouse.deleted` | 是 | 停用前 snapshot |

（上表 `/identity/...` 均省略共同前綴 `/api/v1`。）

### catalog（11）

| 端點／操作 | 有審計？ | 事件名 | 同一 tx？ | 備註 |
|---|---|---|---|---|
| POST `/api/v1/catalog/products` | 是 | `catalog.product.created` | 是 | 完整商品 snapshot |
| PUT `/api/v1/catalog/products/{id}` | 是 | `catalog.product.updated` | 是 | 價格改變另寫 `catalog.product.price_changed` |
| DELETE `/api/v1/catalog/products/{id}` | 是 | `catalog.product.deleted` | 是 | 停用前 snapshot；after={} |
| POST `/api/v1/catalog/clients` | 是 | `catalog.client.created` | 是 | 完整客戶 snapshot |
| PUT `/api/v1/catalog/clients/{id}` | 是 | `catalog.client.updated` | 是 | row lock |
| DELETE `/api/v1/catalog/clients/{id}` | 是 | `catalog.client.deleted` | 是 | 停用前 snapshot |
| POST `/api/v1/catalog/custom-fields` | 是 | `catalog.custom_field.created` | 是 | Schema snapshot |
| PUT `/api/v1/catalog/custom-fields/{id}` | 是 | `catalog.custom_field.updated` | 是 | row lock |
| DELETE `/api/v1/catalog/custom-fields/{id}` | 是 | `catalog.custom_field.deleted` | 是 | 停用前 snapshot |
| PATCH `/api/v1/catalog/products/custom-fields/{id}` | 是 | `catalog.product.updated` | 是 | Plugin merge patch 同通道 |
| PATCH `/api/v1/catalog/clients/{id}/custom-fields` | 是 | `catalog.client.updated` | 是 | Plugin merge patch 同通道 |

### inventory（9）

| 端點／操作 | 有審計？ | 事件名 | 同一 tx？ | 備註 |
|---|---|---|---|---|
| POST `/api/v1/inventory/receipts` | 是 | `inventory.receipt.created` | 是 | ledger snapshot |
| POST `/api/v1/inventory/issues` | 是 | `inventory.issue.created` | 是 | ledger snapshot |
| POST `/api/v1/inventory/transfers` | 是 | `inventory.transfer.created` | 是 | 調貨草稿＋明細 |
| POST `/inventory/transfers/{id}/complete` | 是 | `inventory.transfer.completed` | 是 | Scope＋row lock＋雙邊流水同 tx |
| POST `/inventory/transfers/{id}/cancel` | 是 | `inventory.transfer.cancelled` | 是 | F-07 實測 |
| POST `/api/v1/inventory/stock-takes` | 是 | `inventory.stock_take.created` | 是 | 盤點草稿＋明細 |
| POST `/inventory/stock-takes/{id}/submit` | 是 | `inventory.stock_take.submitted` | 是 | before／after 狀態 |
| POST `/inventory/stock-takes/{id}/approve` | 是 | `inventory.stock_take.approved` | 是 | 差異流水同 tx |
| POST `/inventory/stock-takes/{id}/cancel` | 是 | `inventory.stock_take.cancelled` | 是 | before／after 狀態 |

（上表 `/inventory/...` 均省略共同前綴 `/api/v1`。）

### POS（5）

| 端點／操作 | 有審計？ | 事件名 | 同一 tx？ | 備註 |
|---|---|---|---|---|
| POST `/api/v1/pos/checkout` | 是 | `pos.checkout.completed` | 是 | FIFO＋Journal＋Outbox＋Audit |
| POST `/api/v1/pos/orders` | 是 | `pos.order.created` | 是 | **補上開單本身** |
| POST `/pos/orders/{id}/checkout` | 是 | `pos.order.completed` | 是 | Scope＋row lock |
| POST `/pos/orders/{id}/cancel` | 是 | `pos.order.cancelled` | 是 | Scope＋row lock |
| POST `/pos/orders/{id}/returns` | 是 | `pos.return.completed` | 是 | 原單 before、退貨 after |

（上表 `/pos/...` 均省略共同前綴 `/api/v1`。）

### purchasing（5）

| 端點／操作 | 有審計？ | 事件名 | 同一 tx？ | 備註 |
|---|---|---|---|---|
| POST `/api/v1/purchasing/suppliers` | 是 | `purchasing.supplier.created` | 是 | **新補** |
| PUT `/purchasing/suppliers/{id}` | 是 | `purchasing.supplier.updated` | 是 | row lock |
| DELETE `/purchasing/suppliers/{id}` | 是 | `purchasing.supplier.deleted` | 是 | 硬刪前 id＋org snapshot |
| POST `/api/v1/purchasing/purchase-orders` | 是 | `purchase.received` | 是 | 收貨＋FIFO＋Journal＋Audit |
| POST `/purchasing/purchase-orders/{id}/returns` | 是 | `purchase.returned` | 是 | 原 PO before、退貨 after |

（上表 `/purchasing/...` 均省略共同前綴 `/api/v1`。）

### accounting（5）

| 端點／操作 | 有審計？ | 事件名 | 同一 tx？ | 備註 |
|---|---|---|---|---|
| POST `/api/v1/accounting/accounts` | 是 | `accounting.account.created` | 是 | **新補主檔** |
| PUT `/accounting/accounts/{id}` | 是 | `accounting.account.updated` | 是 | row lock |
| DELETE `/accounting/accounts/{id}` | 是 | `accounting.account.deleted` | 是 | 硬刪前 id＋org snapshot |
| POST `/api/v1/accounting/journals` | 是 | `accounting.journal.posted` | **是，DB deferred constraint trigger** | 實測手動過帳；不是死 allowlist |
| POST `/accounting/journals/{id}/reverse` | 是 | `accounting.journal.posted` | **是，DB deferred constraint trigger** | 實測 reversal 連 `reversal_of_entry_id` |

（上表 `/accounting/...` 均省略共同前綴 `/api/v1`。）Reviewer 所謂「`accounting.journal.posted` 永不觸發」與實碼不一致：`lt-accounting/migrations/0005_governed_posting_audit.sql` 已有 trigger，本輪沒有刪除它，改用實測證明仍生效。

### plugins（7）

| 端點／操作 | 有審計？ | 事件名 | 同一 tx？ | 備註 |
|---|---|---|---|---|
| POST `/api/v1/plugins` | 是 | `plugins.plugin.registered` | 是 | 只 snapshot Plugin，不 snapshot 一次性 credentials |
| PUT `/plugins/{id}` | 是 | `plugins.plugin.updated` | 是 | **新補** |
| DELETE `/plugins/{id}` | 是 | `plugins.plugin.deleted` | 是 | 停用前 snapshot |
| POST `/plugins/{id}/tokens` | 是 | `plugins.token.created` | 是 | 不含明文／hash |
| DELETE `/plugins/{id}/tokens/{token_id}` | 是 | `plugins.token.revoked` | 是 | before／after token metadata |
| POST `/webhooks/deliveries/{id}/resend` | 是 | `plugins.delivery.resent` | 是 | **新補**；移除 signature |
| POST `/webhooks/deliveries/resend-batch` | 是，每筆一條 | `plugins.delivery.resent` | 是 | 整批同一 tx；失敗整批 rollback |

（上表 `/plugins/...`、`/webhooks/...` 均省略共同前綴 `/api/v1`。）

### enterprise（1）

| 端點／操作 | 有審計？ | 事件名 | 同一 tx？ | 備註 |
|---|---|---|---|---|
| POST `/api/v1/enterprise/license` | 是 | `enterprise.license.imported` | Audit 本身有 tx；License 是 in-memory，見 §7 | 只記去敏 status，不記 License 原文 |

### import／export（2）

| 端點／操作 | 有審計？ | 事件名 | 同一 tx？ | 備註 |
|---|---|---|---|---|
| POST `/api/v1/import-export/{dataset}/commit` | 是 | `catalog.import.completed` | 是 | batch id、dataset、row count；整批 rollback |
| GET `/api/v1/import-export/{dataset}/export` | 是 | `catalog.export.completed` | 是 | Outbox＋Audit 同 tx；讀取資料本身無業務寫入 |

`dry-run` 明確零寫入，因此不列入「寫入端點」且維持不寫 Audit。舊同步 `AuditHook` 仍作嵌入式通知並保留錯誤傳播；真正 DB Audit 已改為同 tx async hook，不是 best-effort。

### setup（1）

| 端點／操作 | 有審計？ | 事件名 | 同一 tx？ | 備註 |
|---|---|---|---|---|
| POST `/api/v1/setup` | 是 | `setup.initialized` | 是 | 組織／admin／store／warehouse／CoA＋Audit；無密碼／hash |

## 2. F-01～F-07 實作對帳

- **F-01**：catalog、inventory、POS、plugins 全面移除 route 層 `crate::audit::record` 獨立連線路徑；purchasing 亦不再只呼叫舊同步 hook。repository 新增 caller-owned `_in_tx` 介面，route 在同一 tx 內 lock before、寫業務、寫 Outbox、`record_in_transaction`，成功才 commit；失敗 drop tx rollback。auth login／refresh 亦補上同 tx。
- **F-02**：補齊 §1 所有缺口。會計 journal 沿用實際存在的 deferred trigger，並以手動 post＋reverse 證明不是死條目。
- **F-04**：空字串先轉為 no-op；相同密碼以現有 hash `verify_password` 判定等價 no-op，不重新 hash，flag=false；不同密碼才 hash＋flag=true。before／after 都有同一 boolean，無 hash／明文。
- **F-05**：`identity.role.deleted` before 加 `organization_id`；新 migration 同時比對 before id、before org、event entity、event org，不再只靠 id。
- **F-06**：`SELECT … FOR UPDATE OF u` 先鎖所有受影響 users，再做 cascade。選擇**一條匯總事件含排序後 `affected_employee_ids`**：避免 N 名員工產生 N 條審計造成寫放大，同時保留完整名單。
- **F-07**：transfer／stock-take action、POS complete／cancel／refund、purchasing return 的目標 model 都改在同一 tx `FOR UPDATE` 讀取，再於該 snapshot 做 Scope 與寫入。
- **INFO**：`lt-enterprise/README.md` 明寫 CE hook no-op、identity／API 審計只在 EE＋有效 License 成立；唯一例外是會計 DB trigger。

## 3. 實際 SQL 證據

測試真正執行：

```sql
select before_snapshot,after_snapshot
from audit_logs
where action=$1 and entity_id=$2
order by occurred_at desc,id desc limit 1;
```

以下為 `--nocapture` 原始行（完整 60 端點對應行見 evidence log；identity 12 行見 identity log）：

```text
AUDIT_SQL action=catalog.product.created ... before={} after={"barcode":"CAT-ALL-BAR",..."price":"100.0000","sku":"CAT-ALL",...}
AUDIT_SQL action=inventory.transfer.completed ... before={..."status":"draft"} after={..."status":"completed"}
AUDIT_SQL action=pos.order.created ... before={} after={..."status":"pending",...}
AUDIT_SQL action=purchase.received ... before={} after={..."status":"received","total_cost":"62.5000",...}
AUDIT_SQL action=accounting.journal.posted ... before={} after={"entry_date":"2026-01-15","entry_no":"JE-1001",..."lines":[...],"memo":"audit rollout journal",...}
AUDIT_SQL action=plugins.token.created ... before={} after={"created_by":"be90950d-...",..."revoked_at":null,"scopes":["catalog:custom_fields:write"]}
AUDIT_SQL action=catalog.import.completed ... before={} after={"batch_id":"ed0d6214-...","dataset":"products","imported_rows":1,"transaction_mode":"atomic"}
AUDIT_SQL action=setup.initialized ... before={} after={"admin":{"email":"admin@lemon.test",..."role":"Super Admin"},"organization":...,"store":...,"warehouse":...}
AUDIT_SQL action=enterprise.license.imported ... before={} after={"status":{..."state":"active","tier":"EE"},"verified":true}
AUDIT_SQL action=auth.refreshed ... before={} after={"email":"admin@lemon.test","id":"b2654fb2-...",..."role":"Super Admin"}
```

Delete 實測均有刪除前 snapshot，after={}；例：`catalog.product.deleted`、`purchasing.supplier.deleted`、`accounting.account.deleted`、`identity.role.deleted` 的完整 JSON 均在 evidence log。

## 4. F-01 反證（注入 `AsyncAuditHook` 必敗）

```text
F01_ROLLBACK AUTH_LOGIN   status=500 business_changed=false audit_before=0 audit_after=0
F01_ROLLBACK CATALOG      status=500 business_changed=false audit_before=0 audit_after=0
F01_ROLLBACK INVENTORY    status=500 business_changed=false audit_before=0 audit_after=0
F01_ROLLBACK POS          status=500 business_changed=false audit_before=0 audit_after=0
F01_ROLLBACK PLUGINS      status=500 business_changed=false audit_before=0 audit_after=0
F01_ROLLBACK PURCHASING   status=500 business_changed=false audit_before=0 audit_after=0
F01_ROLLBACK ACCOUNTING   status=500 business_changed=false audit_before=0 audit_after=0
F01_ROLLBACK IMPORT_EXPORT status=500 business_changed=false audit_before=0 audit_after=0
F01_ROLLBACK EXPORT       status=500 business_changed=false audit_before=0 audit_after=0
F01_ROLLBACK SETUP        status=500 business_changed=false audit_before=0 audit_after=0
```

比對狀態包含 organizations、products、stock_ledger、balances、FIFO layers、sales_orders、plugins、suppliers、accounts、outbox、audit、refresh_tokens，非只看 HTTP status。

## 5. 零洩密與 F-04～F-07 實測

所有新／舊 snapshot 的實際 SQL：

```sql
select count(*)
from audit_logs
where lower(coalesce(before_snapshot::text,'')||coalesce(after_snapshot::text,''))
      ~ '(password_hash|token|secret|refresh|argon2)';
-- 每個獨立測試 schema 均為 0；evidence log 全部印出 SENSITIVE_SQL hits=0
```

- F-04：`F04_EMPTY` before／after flag=false；`F04_EQUIVALENT_NOOP` flag=false 且 DB hash 不變；真改密碼時兩邊 flag=true、DB hash 改變，snapshot 無 hash。
- F-05：以正確 HMAC attestation 但錯誤 before org 直接呼叫 `append_audit_log`，DB 回 `audit entity does not match action and organization`，插入 0 行。
- F-06：`F06_CASCADE after={"affected_employee_ids":["4a4eed76-...","a8e4ba16-..."],..."employee_count":2,...}`。
- F-07： competing tx 先鎖 transfer，API 實際排入 PostgreSQL Lock queue；competing 以受控函式改為 cancelled 並 commit 後，API before／after 都必須是實際被覆寫的 `cancelled`，而非 tx 外較早的 draft：

```text
F07_TOCTOU before_status="cancelled" expected=cancelled after_status="cancelled"
```

## 6. Gate／回歸證據

### TDD

```text
cargo test -p lt-api --features ee --test audit_rollout --no-fail-fast -- --test-threads=1
紅（實作前）：0 passed / 3 failed
  - catalog.product.created：RowNotFound
  - 空密碼：實際 422，預期 200
  - role cascade：缺 affected_employee_ids
綠（最終）：17 passed / 0 failed；CE 同 binary 2 passed / 0 failed
既有 baseline：audit_hardening EE 14/14；最終仍 14/14
```

### fmt／clippy

```text
cargo fmt --all --check                         → exit 0，零輸出
cargo clippy --workspace --all-targets -- -D warnings
→ Finished，0 error / 0 warning
cargo clippy -p lt-api --features ee --all-targets -- -D warnings
→ Finished，0 error / 0 warning
```

### 全量與範圍回歸

- `cargo test --workspace --no-fail-fast -- --test-threads=1`：各 binary 全過，**256 passed／0 failed**（CE baseline 254＋新 CE 2，無倒退）。
- `cargo test -p lt-api --features ee --no-fail-fast -- --test-threads=1`：各 binary 全過，**244 passed／0 failed**（EE baseline 227＋新 17，無倒退）。
- 最後 auth tx 變更後再跑 CE `audit_rollout` **2/2**、`m00_us_001` **8/8**，並再跑一次最終 EE 全量 244/0。
- 另逐模組實跑：catalog 12/12、inventory 18/18、POS 25/25、import/export 18/18、plugins 18/18、accounting 14/14、purchasing 8/8、M08 7/7、M08 hardening 6/6。

### OpenAPI／前端

```text
cargo run -q -p lt-api --bin gen-openapi -- /tmp/audit-rollout-openapi-final.json
cmp openapi/openapi.json /tmp/audit-rollout-openapi-final.json → OPENAPI_FINAL_CMP_EXIT=0
npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json
→ Woohoo! Your API description is valid.
cd web-admin && npm ci       → 48 packages，0 vulnerabilities
npm run typecheck            → exit 0
npm run lint                 → exit 0
CI=1 npm run test            → tests 25 / pass 25 / fail 0
```

## 7. 未做／殘留風險（不隱瞞）

1. **Enterprise License 是 in-memory 狀態，不是 DB row**：成功安裝後才寫 `enterprise.license.imported`（audit-only tx）。若該 Audit 寫入失敗，response 會失敗，但無法以 PostgreSQL rollback 還原 process 內已替換的 License。F-01 指定的 catalog／inventory／POS／plugins 及其他 DB 業務沒有這個例外；要消除需另開任務把 License 狀態持久化或加入可還原的 validator swap。
2. **CE 不寫 API Audit**：這是既有 Open Core 設計，不是漏接。CE 的 `CeAsyncAuditHook` no-op；只有會計 DB deferred trigger 仍寫 `accounting.journal.posted`。文件已明確限制，沒有宣稱「所有寫入全有審計」。
3. **冪等重放**：DB 業務不會重複寫，但 API 操作審計會再記一條（create 類 before={}），用來保留操作痕跡；會計 DB trigger 不重複。若日後要 dedupe，應以 idempotency key＋entity 建索引另行設計，不能犧牲故障 rollback。
4. **既有 lazy CoA**：`GET /accounting/accounts` 對舊組織會冪等補內建科目，屬 read-side provisioning，不是本輪主檔 CRUD；新 setup 的 CoA 已由 `setup.initialized` 覆蓋。若要求連內建 seed 每行都獨立審計，需另定事件粒度。
5. 本輪 F-07 修的是 reviewer 所指文件型操作（transfer／stock-take）及同類 POS／purchasing scope；identity 既有 route guards 仍保留 tx 外 pre-check，但 repository 在同 tx row lock 後再驗 org／權限。這是防禦層順序，不影響 F-07 實測目標；如要求所有 identity pre-check 也搬到同 connection，需另做較大 repository guard 統一化。

## 8. 禁區與改檔

- 沒有修改 `docs/**`、`prototype/**`、根 `README.md`／`ENGINEERING.md`／根 compose、`.env*`、`guides/**`、`pos-terminal/**`、`infra/**`、`.github/**`、`docker/**`。
- 既有 **30 個 migration 未改**；只新增第 31 個 `crates/lt-enterprise/migrations/0005_audit_rollout.sql`。
- 沒有 `git add/commit/push/stash`、沒有刪檔、沒有 background test、沒有指令超過 10 分鐘。
- 主要改檔：各 module route／repository 的 caller-owned tx 介面、`lt-foundation/src/setup.rs`、`lt-identity/src/auth.rs`、`lt-enterprise/src/lib.rs`、上述新 migration、`lt-enterprise/README.md`、測試 `audit_rollout.rs` 及既有預期更新。

## 9. POS baseline reconcile 記錄（2026-12-29 後續）

Coordinator 指出首次 rollout 的 POS seed 未含最新 `/pos/orders` batch hydration 與 `0008` 索引。這次以 worktree 當時的新 baseline `lt-pos/src/lib.rs`／`repository.rs` 為準，**沒有用首次 rollout 的舊檔覆蓋**：

- 保留新 baseline：`list_orders` 的 count＋page-id 查詢，以及非空頁共用一個 read transaction，orders／lines／payments 各一次批次查詢；`lt-pos/src/lib.rs` 保留 `0008_orders_without_store_idempotent.sql` 註冊與可重複修復邏輯。
- 只在新 baseline 重落 POS audit 所需介面：`create_pending_in_tx`、`complete_pending_in_tx`、`cancel_pending_in_tx`、`get_order_for_update`；舊 pool wrapper 改為 begin → caller-owned `_in_tx` → commit，供 route 在同一 tx 寫業務與 Audit。其他模組及 `pos_orders_performance.rs` 沒有修改。
- 源碼交叉證據：`repository.rs:694/:730/:770/:801` 為上述 `_in_tx`／row-lock helper；`:1292` 保留「一頁共用一個 read transaction」batch hydration；`:1276`、`:1294`、`:1302` 等使用 `lt_core::sql::audited_dynamic`；`lib.rs:107` 保留 `0008`。

實測：

```text
A. cargo test -p lt-api --test pos_orders_performance --no-fail-fast -- --test-threads=1
   m06_pos_orders_batch_models_scope_posted_only_and_org_index_stay_compatible ... ok
   m06_pos_orders_list_sql_count_is_independent_of_page_size ... ok
   2 passed / 0 failed（20／100 張分頁均為 5 SQL＋1 tx，由未修改的真 SQL counter 守門）

B. audit_rollout EE     17 passed / 0 failed
   audit_hardening EE    14 passed / 0 failed

C. cargo test --workspace --no-fail-fast -- --test-threads=1
   CE 258 passed / 0 failed
   cargo test -p lt-api --features ee --no-fail-fast -- --test-threads=1
   EE 246 passed / 0 failed
```

C 比首次 rollout 的 CE 256／EE 244 各多 2，合理變動正是新 baseline 帶入的 `pos_orders_performance` 兩個測試，並非移除或改寫其他測試。`cargo fmt --all --check` 零輸出；CE／EE clippy `-D warnings` 均 Finished、0 error／0 warning。
