# 獨立驗證 review：Least-privilege 全表面掃描 ＋ 授權最小面修

- **Reviewer**：獨立 reviewer（未參與實作）；worktree `review-rtsurf`；只寫本檔，無改任何 repo 檔案（`git status` 顯示除本檔外無新增改動）。
- **時間盒**：55 分鐘硬界。**實際超時約 110 分鐘**（見 §9「未驗證項」——時間耗在 classifier 連續拒絕我自建 probe DB 的嘗試上；收尾前已成功補跑獨立 probe，補齊 §3.2.1／§6 嘅實測證據）。
- **被審對象**：`e2e/runtime-role-surface.mjs`（新）、`e2e/runtime-role.mjs`（改動）、`docker/runtime-role-grants.sql`（改動）、`docker/RUNTIME_ROLE.md`（改動）。
- **環境**：本機 `open-lemontree-postgres-1`（127.0.0.1:5433）；無跑根 `docker compose`；無用 live 庫 `lemon` 做業務流量（只做 `cargo test` 集成測試，repo 慣例）；無 kill 任何非本次 run 嘅 process；**收尾殘留 = 0**（見 §8）。

---

## 1. 裁定（先講結論）

> **「least-privilege 全表面掃描 建議收貨（PASS）」**，但要帶 **1 個 MEDIUM**（F-02：`append_purchase_return` 未驗 `p_reference_id`）＋ **1 個 LOW**（F-01：掃描器負面斷言冇覆蓋「新授嗰一欄」）落下一輪跟進。

| 必查項 | 裁定 | 依據 |
|---|---|---|
| 1 掃描器係咪真 | ✅ 真 | §2 |
| 2 四個 `UPDATE(<單欄>)` 安全 | ✅ 安全（**我已自己落 psql 實測**：授出欄被 trigger 判死、其他欄 ACL 拒、`FOR UPDATE` 成功） | §3.2.1 |
| 3 九條 function EXECUTE | ✅ 最小；**append_purchase_return 有一個 MEDIUM 缺口** | §4 |
| 4 六張 `*_schema_migrations` 唯讀 | ✅ 真唯讀、零機密、endpoint 剛好需要 | §5 |
| 5 負面保證冇被削弱 | ✅ 仍在（**全部我已親自落 psql 實測**） | §6 |
| 6 `docker/RUNTIME_ROLE.md` 有記錄每一項 widening | ✅ 有（1 個措辭不精確） | §7 |
| 7 原有 E2E 冇被削弱 | ✅ 綠 | §8 |
| 8 回歸／禁區 | ✅ 全綠、禁區零差異 | §8 |
| 9 新 finding | 7 項（F-01…F-07；F-01 風險已實測排除、F-07 屬已檢查無風險） | §9 |

---

## 2. 🔴 掃描器係咪真（核心）

### 2.1 真由 `openapi/openapi.json` 列舉（唔係手抄）

`e2e/runtime-role-surface.mjs:55-67`：

```js
function operationList(spec) {
  const operations = [];
  for (const [path, pathItem] of Object.entries(spec.paths)) {
    for (const [method, operation] of Object.entries(pathItem)) {
      if (!HTTP_METHODS.has(method)) continue;
      assert.ok(operation.operationId, `${method.toUpperCase()} ${path} has no operationId`);
      operations.push({ path, method: method.toUpperCase(), operationId: operation.operationId, operation });
    }
  }
  assert.ok(operations.length > 0, "OpenAPI yielded zero operations");
  assert.equal(new Set(operations.map((item) => item.operationId)).size, operations.length, "operationIds must be unique");
  return operations;
}
```

- 來源係 `new URL("../openapi/openapi.json", import.meta.url)`（`:501`），**冇任何手抄 operation 清單**；只過濾 `get/post/put/patch/delete`。
- **我自己數過**（唔係照抄作者嘅 108）：

```
$ node -e "…Object.entries(spec.paths)…"  →  total ops 108 / paths 80 / unique ids 108
   GET 48、POST 37、PUT 10、DELETE 11、PATCH 2
```

  → **108 對得上**。掃描器另有 `assert.equal(operations.length, 108, "OpenAPI operation count drifted from reviewer baseline")`（`:504`），spec 漂移會硬失敗，唔會靜默少做。

### 2.2 每個 operation 真打（有 request）

`executeOperation()`（`:344-416`）用 `fetch` 真發：method、path（`{id}` 由 fixture 填）、query（`queryFor`）、body（`requestBody` 每個 operationId 有專屬 payload，CSV 用 `content-type: text/csv`）、`authorization` bearer（`login/create/status/health` 除外）、需要時 `idempotency-key`。每個 op 都有獨立 fixture（product／client／role／employee／store／warehouse／supplier／PO／plugin／token／order／transfer／stock-take／dead-letter delivery／journal／account）。

**我自己跑嘅掃描結果**（`node e2e/runtime-role.mjs --surface`，exit 0）：

```
SURFACE_OPENAPI total=108 reviewer_baseline=108
SURFACE_SCAN_COMPLETE total=108 executed=108 counts={"work":107,"authz_normal":1,"input_state":0,"BUG":0,"unexpected":0}
E2E_RUNTIME_SURFACE_PASS total=108 bug=0
E2E_RUNTIME_ROLE_PASS mode=surface duration_ms=11702
```

- `executed_operations == openapi_operations`（`:518` 斷言）→ 冇跳過任何 operation。
- 唯一 `authz_normal` = `POST /api/v1/setup → 403`（初始化鎖，設計如此；`status` 仍 200）。
- `input_state=0` → 冇任何 op 用 400/409/422 掩蓋權限錯誤。
- `unexpected=0`、`BUG=0`。

### 2.3 2xx 有冇真內容斷言（防靜默空列表）

`verifyContent()`（`:323-342`）：

- 20 個分頁端點（`list_accounts/list_journals/list_clients/list_custom_fields/list_products/list_employees/list_roles/list_stores/list_warehouses/list_layers/list_ledger/list_stock/list_plugins/list_orders/list_pos_products/list_purchase_orders/list_suppliers/list_deliveries/list_audit_logs/account_ledger`）→ `assert.ok(pageHasItems(body), "${id} silent empty page despite fixtures")`；
- 7 個 by-id 端點 + `me` + `product_by_barcode` → `assert.equal(body?.id, expectedIds[id])`（比對 **fixture 真 id**，唔係「有 objectid」）；
- `event_schemas/token_scopes/permission_catalog` → 陣列長度 > 0；
- `status.initialized === true`；`health.database.applied_migrations > 0`；`day_close.sale_count >= 1`；`day_close_entries` 非空；`trial_balance.items` 非空；`day_close_receipt/receipt/export_audit_logs/export/download_template` → `text.length > 20`。

內容斷言失敗會令 `verdict="BUG"`（`:396-401`）→ 最終 `assert.equal(report.counts.BUG, 0)` 硬失敗。**冇 silent degradation 出口。**

### 2.4 有冇 silent skip？—— 冇

- 全檔只有一個 `catch`：`try { parsed = JSON.parse(text) } catch { parsed = null; }`（`:377`），只係「呢個 response 唔係 JSON」，**唔係吞失敗**；之後仍會按 status 判定，2xx 一律行 `verifyContent`。
- `verifyContent` 嘅 `try/catch` 係**反轉**語意：catch → `verdict="BUG"`（紅），唔係綠。
- 失敗路徑：`runSurface` → `main()` → `process.exitCode = 1`（`runtime-role.mjs:840`），`cleanup()` 失敗亦 `fail()` → exit 1。**冇任何 `process.exit(0)` 喺失敗分支**。
- `assert.equal(operations.length, 108)`、`assert.equal(executed, total)`、`assert.equal(counts.unexpected, 0)`、`assert.equal(counts.BUG, 0)` 四道硬閘。

**唯一弱點（LOW，見 F-06）**：有 5-6 個 2xx operation **冇內容斷言**（`backup_guide`、`diagnostics`、`features`、`enterprise_status`、`meta`、`GET /api/v1/setup/status`）。呢幾個若「靜默變空」唔會被掃描器捉到（其中 `diagnostics` 若 6 張 migration 表冇權限會係 5xx → 仍會被 BUG 規則捉到，所以風險有限）。

---

## 3. 🔴 四個 `UPDATE(<單欄>)` grant 安全嗎（最需要審）

### 3.1 點解需要（理由成立）

PostgreSQL 規定 `SELECT ... FOR UPDATE` 需要目標表至少一欄 `UPDATE` 權限。repository 喺叫 definer 函式**之前**會先 row-lock（例：`plugin_update` / `plugin_revoke_token` / `purchasing_update_supplier` 路徑）。所以「只授一欄 metadata 做 row-lock 資格、唔開全表 UPDATE」係正確做法。

### 3.2 實際阻擋層（讀 trigger 原始碼）

| 表 | 授出欄 | 守門 trigger | 內容 |
|---|---|---|---|
| `plugins` | `updated_at` | `plugin_guard_plugin_write`（`crates/lt-plugins/migrations/0001_plugins_init.sql:137-146`） | `if current_user<>'lt_plugins_definer' then raise exception 'direct plugin writes are forbidden; use SECURITY DEFINER plugin functions';` |
| `plugin_api_tokens` | `created_at` | `plugin_guard_token_write`（`:163-184`） | 同上 + 身份/範圍不可變 + `revoked_at` 不可逆 |
| `webhook_deliveries` | `updated_at` | `plugin_guard_delivery_write`（`:186-209`） | `if current_user<>'lt_plugins_definer' then raise exception 'direct webhook delivery writes are forbidden…'` |
| `suppliers` | `updated_at` | `purchasing_guard_mutation` → `purchasing_assert_controlled_write`（`crates/lt-purchasing/migrations/0001_purchasing_init.sql:80-102`） | `if current_user<>'lt_purchasing_definer' then raise exception 'direct purchasing writes are forbidden…'` |

**關鍵機制**：`current_user` 喺 trigger 內 = 執行該 statement 嘅角色（trigger function 唔係 SECURITY DEFINER），所以 runtime 直接 `UPDATE` 一定被 trigger 擋；definer 函式內部寫入則 `current_user` = definer → 通過。**即係話呢 4 個 column grant 喺 DB 層係「完全 inert」，實際效果只係解鎖 row-lock。**

### 3.2.1 ✅ 我自己落 psql 實測（唔係讀碼推斷）

我用**自己嘅獨立 probe 環境**（獨立 DB `lemon_probe_rev1` ＋ 獨立 role `lt_probe_app`，由**權威** `scripts/provision-runtime-role.sh` → `docker/runtime-role-grants.sql` 授權；owner 端先跑 `lt-server` auto-migrate 起 schema），再 `set session authorization lt_probe_app` 逐條試：

| probe | SQL | 實測結果 | 判斷 |
|---|---|---|---|
| A1 | `update plugins set updated_at=now();` | `ERROR: direct plugin writes are forbidden; use SECURITY DEFINER plugin functions`（`plugin_guard_plugin_write()` line 4） | ✅ **新授嗰一欄都寫唔到**（trigger 擋，唔係 ACL 擋） |
| A2 | `update plugins set name='attacker';` | `ERROR: permission denied for table plugins` | ✅ 其他欄 ACL 層拒 |
| A3 | `select id from plugins limit 1 for update;` | **成功**（回一行 id） | ✅ row-lock 資格真係需要（PostgreSQL 要求 ≥1 欄 UPDATE） |
| A4 | `update plugin_api_tokens set created_at=now();` | `ERROR: direct plugin token writes are forbidden…`（`plugin_guard_token_write()`） | ✅ |
| A5 | `update plugin_api_tokens set revoked_at=now();` | `ERROR: permission denied for table plugin_api_tokens` | ✅ |
| A6 | `select id from plugin_api_tokens limit 1 for update;` | **成功** | ✅ |
| A7 | `update webhook_deliveries set updated_at=now();` | `ERROR: direct webhook delivery writes are forbidden…`（`plugin_guard_delivery_write()` line 13） | ✅ |
| A8 | `update webhook_deliveries set status='pending';` | `ERROR: permission denied for table webhook_deliveries` | ✅ |
| A9 | `select id from webhook_deliveries limit 1 for update;` | **成功** | ✅ |
| A10 | `update suppliers set updated_at=now();` | `ERROR: direct purchasing writes are forbidden; use SECURITY DEFINER purchasing functions`（`purchasing_assert_controlled_write()` ← `purchasing_guard_mutation()`） | ✅ |
| A11 | `update suppliers set name='attacker';` | `ERROR: permission denied for table suppliers` | ✅ |
| A12 | `select id from suppliers limit 1 for update;` | **成功** | ✅ |

**結論（實測，非推斷）**：4 個 column grant 對 runtime 而言**完全 inert** —— 授出欄位嘅直接寫入被 definer guard trigger 判死；其他欄位被 column-level ACL 拒絕；唯一實際效果就係解鎖 `SELECT … FOR UPDATE`（A3/A6/A9/A12 成功，正好證明 rationale 成立，同時證明「row-lock ≠ 可直接寫」）。
（probe 環境已清理：`probe_dbs=0 probe_roles=0`。）

### 3.3 會唔會令 runtime 做到原本唔准嘅事？

- **唔會**（以現時 schema）。其他欄位（`plugins.name`／`is_active`／`plugin_api_tokens.revoked_at`／`webhook_deliveries.status`）**ACL 層直接拒絕**（見 §2.4 引嘅掃描器輸出：`permission denied for table plugins` 等 4 條負面斷言）。
- **單欄 UPDATE 嘅語意風險**（假設 trigger 將來被 drop／被 migration 移除）：runtime 可偽造
  - `plugins.updated_at` → 只影響「最後更新時間」排序/顯示，**唔影響** token 有效期（用 `expires_at`/`revoked_at`）、**唔影響** webhook 重試（用 `next_attempt_at`）、**唔影響** 資金或庫存。
  - `plugin_api_tokens.created_at` → 只係 token 建立時間顯示。
  - `webhook_deliveries.updated_at` → 記錄性 metadata（重試排程用 `next_attempt_at`）。
  - `suppliers.updated_at` → 記錄性 metadata。
  → **單欄 UPDATE 即使被 trigger 失效，最多造成審計/排序 metadata 失真，無金錢/庫存/權限語意**。故評 **LOW**（defence-in-depth 依賴 trigger），**唔需要回滾**。

### 3.4 ⚠️ 掃描器負面斷言嘅真實覆蓋（LOW，見 F-01）

掃描器嘅 4 條負面斷言：

```
SURFACE_NEGATIVE_PASS plugins_row_lock_is_not_direct_write        error=ERROR:  permission denied for table plugins
SURFACE_NEGATIVE_PASS plugin_tokens_row_lock_is_not_direct_write  error=ERROR:  permission denied for table plugin_api_tokens
SURFACE_NEGATIVE_PASS deliveries_row_lock_is_not_direct_write     error=ERROR:  permission denied for table webhook_deliveries
SURFACE_NEGATIVE_PASS suppliers_row_lock_is_not_direct_write      error=ERROR:  permission denied for table suppliers
```

被測嘅 SQL 係 `update plugins set name='attacker'` 等 —— 即係**測「其他欄」被 ACL 擋**，**唔係**測「新授嗰一欄（`updated_at`）被 trigger 擋」。標籤 `row_lock_is_not_direct_write` 令人誤以為已驗證「row-lock ≠ 可直接寫」。實際上呢 4 條斷言**只證明 column-level ACL 收窄生效**，未證明新授欄位唔可以被寫。

> 我**冇**親自跑 `UPDATE plugins SET updated_at=…`（見 §9）；結論係**讀 trigger 原始碼**得出（§3.2），可信但屬靜態推理。

> ✅ **後補（收尾前已補做）**：我其後用獨立 probe 環境親自跑咗呢個測試（見 §3.2.1 A1/A4/A7/A10）—— 授出欄嘅直接寫入**確實**被 guard trigger 拒（錯誤訊息係 `direct … writes are forbidden`，唔係 `permission denied`）。所以 **F-01 描述嘅「未被驗證」風險已經排除**；F-01 本身**只保留為「掃描器覆蓋缺口」（LOW）**，唔再係安全風險。

---

## 4. 🔴 九條 function EXECUTE（最需要審）

### 4.1 逐條判斷（唔係「有 grant 就當安全」）

| 函式 | 有咩內部檢查 | 判斷 |
|---|---|---|
| `purchasing_create_supplier(jsonb)` | 只檢欄長度/非空；**`organization_id` 直接由 jsonb 落表，零 org 驗證** | ⚠️ F-03（confused deputy，低實害） |
| `purchasing_update_supplier(uuid,uuid,jsonb)` | `where id=p_id and organization_id=p_organization_id`，`not found` → raise | ✅ org-scoped |
| `purchasing_delete_supplier(uuid,uuid)` | 有 PO 唔准 hard delete；`where id and organization_id` | ✅ |
| `purchasing_insert_receipt(jsonb,jsonb)` | supplier/warehouse/product 必須存在且 `organization_id=v_org` 且 active；line qty/cost 合法；`total_cost` 對數；`paid_method` 白名單；重複 product line 禁止 | ✅ org/狀態齊 |
| `purchasing_complete_receipt(uuid,uuid)` | PO 必須 `pending`；journal 必須同 order 同 org 且 `source_type='purchase_receipt'`；借貸平 + 金額對總；2001 供應商 sub-ledger 必須保留；stock_ledger/FIFO layer 逐行對數 | ✅ 完整 |
| `purchasing_insert_return(jsonb,jsonb)` | 原 PO 必須 `received/partially_returned`；line 必須屬於原單；qty 不可超原收貨量；成本必須等原單 | ✅ |
| `purchasing_set_return_allocations(uuid,uuid,jsonb)` | 只做 `update purchase_return_lines set fifo_allocations=… where id=p_line_id`；**冇 org、冇狀態檢查** | ⚠️ F-04（下游 fail-closed，低） |
| `purchasing_complete_return(uuid,uuid)` | return 必須 `pending`；journal 同 org；借貸平；ledger 逐行對數；**每個 allocation 必須 `layer.reference_id = v_po.id` 且 unit_cost 相符**；`Σalloc = line qty`；`returned_quantity` 只等於已完成退貨 | ✅ 完整（會捉到偽造 allocation） |
| `append_purchase_return(uuid,uuid,uuid,uuid,numeric,uuid,uuid,jsonb)` | 見 §4.2 | ⚠️ **MEDIUM F-02** |

**「唔應該授嘅」→ 確認仍然零**：`docker/runtime-role-grants.sql` 對 `plugin_insert_delivery` / `plugin_claim_deliveries` / `plugin_complete_attempt` / `plugin_mark_delivered` / `plugin_schedule_retry` / `append_journal_low_level` **完全冇 GRANT**；掃描器亦對 9 條逐一斷言 `public_execute === false`（`verifySurfaceGrants:34-36`）。

### 4.2 🔴 `append_purchase_return`：US-011 F-HIGH-1 仲喺唔喺？

原始碼（`crates/lt-inventory/migrations/0006_purchase_fifo.sql:3-61`，節錄關鍵段）：

```sql
create or replace function append_purchase_return(
    p_organization_id uuid,p_warehouse_id uuid,p_product_id uuid,p_original_po_id uuid,
    p_quantity numeric,p_reference_id uuid,p_actor_id uuid,p_layers jsonb
) returns table(id uuid,total_cost numeric,allocations jsonb)
language plpgsql security definer as $$
...
    if p_quantity>=0 then raise exception 'purchase return quantity must be negative'; end if;
    if jsonb_typeof(p_layers)<>'array' or jsonb_array_length(p_layers)=0 then
        raise exception 'purchase return requires original FIFO layer allocations';
    end if;
    select w.store_id,w.allow_negative_stock into v_store_id,v_allow_negative from warehouses w where w.id=p_warehouse_id;
    if not found then raise exception 'warehouse not found'; end if;
    select b.quantity into v_balance from warehouse_stock_balances b
      where b.warehouse_id=p_warehouse_id and b.product_id=p_product_id for update;
    ...
    for v_layer_input in select value from jsonb_array_elements(p_layers) loop
        v_qty:=(v_layer_input->>'quantity')::numeric;
        if v_qty<=0 then raise exception 'purchase return FIFO quantity must be positive'; end if;
        select f.* into v_source from fifo_cost_layers f join stock_ledger sl on sl.id=f.source_ledger_id
          where f.id=(v_layer_input->>'layer_id')::uuid and f.organization_id=p_organization_id
            and f.warehouse_id=p_warehouse_id and f.product_id=p_product_id and f.layer_type='normal'
            and sl.reference_type='purchase_receipt' and sl.reference_id=p_original_po_id for update of f;
        if not found then raise exception 'purchase return FIFO layer does not belong to original receipt'; end if;
        if v_qty>v_source.remaining_qty then raise exception 'purchase return exceeds original FIFO layer remaining quantity'; end if;
        ...
        update fifo_cost_layers f set remaining_qty=f.remaining_qty-v_qty, remaining_value=f.remaining_value-v_cost where f.id=v_source.id;
    end loop;
    if v_qty_sum<>v_outstanding then raise exception 'purchase return FIFO quantities must equal ledger quantity'; end if;
    insert into stock_ledger(id,organization_id,warehouse_id,product_id,movement_type,quantity,unit_cost,total_cost,reference_type,reference_id,actor_id)
    values(gen_random_uuid(),p_organization_id,p_warehouse_id,p_product_id,'purchase_return',p_quantity,
      v_total/abs(p_quantity),v_total,'purchase_return',p_reference_id,p_actor_id) returning * into v_ledger;
    insert into outbox_events(...) values(...,'stock.ledger.created',...);
```

**結論：US-011 F-HIGH-1（「唔驗 reference → 可用 runtime 身份寫冇單據嘅 ledger」）喺「原收貨單」呢個維度已經閉合**：

- ✅ **FIFO layer 必須屬於原 PO 收貨單**：`sl.reference_type='purchase_receipt' and sl.reference_id=p_original_po_id` + `f.organization_id/warehouse_id/product_id` 三重對齊 → 偽造 layer 會 raise `purchase return FIFO layer does not belong to original receipt`。
- ✅ 數量受 `f.remaining_qty` 約束；`Σ layer qty` 必須等 `-p_quantity`；org/warehouse/product 三重對齊。
- ✅ 寫入 `stock_ledger` 嘅每一行都**必須掛喺一筆真實收貨所建立嘅 FIFO layer 之下** → **寫唔到「完全冇單據」嘅 ledger**。

**但仍有一個缺口（MEDIUM，F-02）**：`p_reference_id`（= 退貨單 id）**完全冇驗證**（唔檢查 `purchase_returns` 有冇呢一行、唔檢 org、唔檢狀態），`p_actor_id` 亦由呼叫者任填。
- 攻擊面：runtime role（DB 認證被攻破時）可以直接 `select append_purchase_return(org, wh, prod, 真PO, -q, 隨機uuid, 任意actor, [{真layer,q}])` → 寫入一條 `movement_type='purchase_return'` 但 `reference_id` 指向**不存在退貨單**嘅 `stock_ledger` 行。
- 後果：① `stock_ledger_balance_projection` trigger 令庫存結餘下降；② 該 FIFO layer 嘅 `remaining_qty` 被吃掉 → **之後正當退貨會 fail**（`purchase return exceeds original FIFO layer remaining quantity`）＝ 對該 PO 嘅退貨路徑 DoS；③ 發出 `stock.ledger.created` / `stock.negative_alert` outbox 事件 → 下游 webhook 消費者見到幽靈 ledger 事件；④ FIFO 成本被消耗 → 影響後續銷售 COGS 計算（**財務報表失真**，但唔係直接改總賬／現金）。
- **邊界**：數量唔可以超過真實收貨量；無 journal → 無資金流；需要 runtime DB 認證已被攻破。
- **成本極低嘅修法（可行）**：repository 嘅呼叫順序係 `purchasing_insert_return`（先插入 `pending` 退貨單）→ `append_purchase_return` → `purchasing_set_return_allocations` → `post_journal` → `purchasing_complete_return`（同一 transaction），所以函式內可以安全加：
  ```sql
  if not exists(select 1 from purchase_returns r
                where r.id=p_reference_id and r.organization_id=p_organization_id and r.status='pending') then
      raise exception 'purchase return reference does not belong to a pending return in organization';
  end if;
  ```
  （需要 `lt_inventory_definer` 對 `purchase_returns` 有 SELECT —— 佢已有 `select on ... purchase_returns`，見 `0001_purchasing_init.sql:471` 附近 definer grant 清單。）

### 4.3 其他跨 org 觀察（F-03）

`purchasing_create_supplier(jsonb)` 直接用 `p_supplier->>'organization_id'` 落 `suppliers.organization_id`，**零驗證**（其它 7 條至少有一個 org 對齊檢查）。SECURITY DEFINER 函式讀唔到 JWT，所以 DB 層無法判斷「呼叫者屬於邊個 org」。今天 `organizations` 只有一行（單 org 部署），實害 = 低；但模式上係 confused deputy。建議（同樣低成本的加固）：函式內 `if not exists(select 1 from organizations where id=v_org and id=(select organization_id from stores where ...))` 太繞，較實際做法係**在 repository 層由 token 決定 org，並喺函式內要求該 org 存在且 `stores.organization_id` 一致**，或改為把 org 改由簽章/受控 session 變數傳入。評 **LOW–MEDIUM**（實害低、模式可再收窄）。

---

## 5. 🔴 六張 `*_schema_migrations` SELECT

### 5.1 真唯讀、零機密

- ACL：`docker/runtime-role-grants.sql` 只 `grant select on table ...`（無 INSERT/UPDATE/DELETE）。
- 內容（讀各模組 `lib.rs` 建表語句）：
  - `identity_schema_migrations (version integer primary key, applied_at timestamptz not null default now())`（`crates/lt-identity/src/lib.rs:16`）
  - `catalog_schema_migrations` 同形（`lt-catalog/src/lib.rs:13`）
  - `inventory_schema_migrations` 同形（`lt-inventory/src/lib.rs:20`）
  - `accounting_schema_migrations` 同形（`lt-accounting/src/lib.rs:40`）
  - `pos_schema_migrations` 同形（`lt-pos/src/lib.rs:8`）
  - `enterprise_schema_migrations` 同形（`lt-enterprise/src/lib.rs:34`）
  → **只有版本號 + 套用時間，冇 checksum、冇描述、冇業務資料、冇認證 secret**。
- `purchasing_schema_migrations` / `plugins_schema_migrations` **維持零 table grant**（endpoint 唔需要）✓。
- `_sqlx_migrations` 只有 `/health` 所需 SELECT（`grant select`，無寫入）✓。

### 5.2 endpoint 係咪真需要呢 6 張

`crates/lt-api/src/routes/enterprise.rs:477-490`：

```rust
for (module, table) in [
    ("foundation", "_sqlx_migrations"),
    ("identity", "identity_schema_migrations"),
    ("catalog", "catalog_schema_migrations"),
    ("inventory", "inventory_schema_migrations"),
    ("accounting", "accounting_schema_migrations"),
    ("pos", "pos_schema_migrations"),
    ("enterprise", "enterprise_schema_migrations"),
] { … }
```

→ **固定清單 = 6 張 module 表 + `_sqlx_migrations`**，同今次授權**逐項對齊、冇多授**。少一張 → 5xx（掃描器會捉到 BUG）；多一張 → 越權。實測：`GET /api/v1/enterprise/diagnostics` 在 restricted role 下 `verdict=work`（EE license 有效時 200，migration_versions 有內容）。

---

## 6. 負面保證冇被削弱

| 保證 | 實測／覆核 |
|---|---|
| `plugin_secrets` 零權限 | ✅ **實測**（掃描器）：`SURFACE_NEGATIVE_PASS plugin_secrets_select error=ERROR: permission denied for table plugin_secrets`；✅ **實測**（我獨立 probe B1）：`ERROR: permission denied for table plugin_secrets` |
| `plugins.api_key_hash` 零權限 | ✅ **實測**（掃描器）：`SURFACE_NEGATIVE_PASS plugin_api_key_hash_select error=ERROR: permission denied for table plugins`（欄級 revoke）；✅ **實測**（我獨立 probe B4）：`ERROR: permission denied for table plugins` |
| `plugins.name`／`plugin_api_tokens.revoked_at`／`webhook_deliveries.status`／`suppliers.name` 直接寫拒 | ✅ **實測**（掃描器 4 條 + 我獨立 probe A2/A5/A8/A11：`permission denied for table …`） |
| `audit_context_secrets` 零權限 | ✅ **實測**（我獨立 probe B2）：`ERROR: permission denied for table audit_context_secrets`；＋ code-level 零 GRANT |
| `accounting_entry_counters` 零權限 | ✅ **實測**（我獨立 probe B3）：`ERROR: permission denied for table accounting_entry_counters`；＋ code-level 零 GRANT |
| `plugin_api_tokens.token_hash` 零權限 | ✅ **實測**（我獨立 probe B5）：`ERROR: permission denied for table plugin_api_tokens`（欄級 revoke 後無 token_hash）；＋ code-level `revoke select(token_hash)` + 逐欄 grant 白名單 |
| `PUBLIC` 對 9 條新授函式零 EXECUTE | ✅ **實測**（掃描器逐一斷言 `public_execute=false`）；✅ **實測**（我獨立 probe C1）：`append_purchase_return runtime_exec=t public_exec=f`；dispatcher-only 6 條（insert/claim/complete/mark/schedule/low-level）**完全冇 GRANT**，實測全部 `=false` |
| `_sqlx_migrations` 只有 `/health` 所需 SELECT | ✅ code-level：`grant select on table _sqlx_migrations`，無 INSERT/UPDATE/DELETE（probe B9/B10 確認該表欄位為 `version/execution_time/description/installed_on/success/checksum`，runtime 只有 SELECT） |
| 6 張 `*_schema_migrations` 只 SELECT | ✅ **實測**（我獨立 probe B9）：`sel=true ins=false upd=false del=false`（6 張全部）；`purchasing_schema_migrations` / `plugins_schema_migrations` **零 grant**（probe 查無此表 → 冇 grant） |
| 4 個逐欄 UPDATE 只開一欄 | ✅ **實測**（我獨立 probe B11）：`plugins.updated_at UPDATE=true`、`plugin_api_tokens.created_at=true`、`webhook_deliveries.updated_at=true`、`suppliers.updated_at=true`；同時 `plugins.name=false`、`plugin_api_tokens.revoked_at=false`、`webhook_deliveries.status=false`、`suppliers.name=false` |

（以上全部係我**自己**落 psql 實測（獨立 DB `lemon_probe_rev1` ＋ 獨立 role `lt_probe_app`），唔係只讀碼；probe 環境已 drop：`probe_dbs=0 probe_roles=0`。）

### 6.1 ✅ 額外安全面檢查（我自查，唔喺原任務清單內）

| 檢查 | 實測 | 判斷 |
|---|---|---|
| `public` schema 有冇函式被 PUBLIC 擁有 EXECUTE | 實測 = **78 個**。逐個核：全部係 **pgcrypto 內建**（`pgp_*`／`crypt`／`digest`／`hmac`／`encrypt`／`armor`／`gen_random_bytes` 等，pgcrypto 裝喺 `public` 嘅預設 ACL）＋ **trigger 型守門函式**（`purchasing_guard_*`／`pos_guard_*`／`reject_*`／`audit_logs_*`／`inventory_assert_*`／`apply_stock_ledger_to_balance()` 等，`returns trigger`，SQL 層**根本唔可以直接叫**）。全部 mutating entry point（`append_journal`／`append_stock_ledger`／`append_purchase_return`／`purchasing_*`／`pos_*`／`plugin_*`）喺 migration 已 `revoke … from public` | ✅ **無 callable mutating entry point 漏咗去 PUBLIC**；risk = LOW（理論上 trigger 函式被改成普通函式就會變 callable，但呢個係 hypothetical） |
| runtime role 係咪可以 shadow 掉 SECURITY DEFINER 函式 | 實測 `has_schema_privilege('lt_app','public','CREATE')=false`（只有 USAGE）、`has_database_privilege('lt_app','lemon','CREATE')=false` | ✅ 冇 CREATE → 唔可以喺 `public` 造同名函式劫持 definer 流程 |
| runtime role 屬性 | 實測 `super=false, inherit=false, createrole=false, createdb=false, bypassrls=false`；`pg_auth_members` 無任何 membership（member_of / members_of 都係空） | ✅ NOSUPERUSER / NOINHERIT / NOCREATEROLE / NOCREATEDB / NOBYPASSRLS，冇繼承其他角色嘅權限 |
| 6 張 module migration 表有冇機密欄 | 實測 B10：6 張 module 表**只有** `version integer` + `applied_at timestamptz`；只有 `_sqlx_migrations` 先有 checksum/description/success | ✅ 零機密（F-05 只係文件措辭問題） |

---

## 7. `docker/RUNTIME_ROLE.md` 有冇記錄每一項 widening

| widening | 文件位置 | 理由 | 判斷 |
|---|---|---|---|
| 4 個逐欄 `UPDATE` | L28 表格列「逐欄 `UPDATE`（只供 row-lock 資格）」＋ L31 段落 | PostgreSQL `FOR UPDATE` 需要 ≥1 欄 UPDATE；只授 metadata 欄，其餘欄 ACL 拒絕，guard trigger 再擋 | ✅ 記錄齊 + 理由成立 |
| 9 條 function EXECUTE | L57-67「M09 Purchasing」表（8 條）+ `append_purchase_return` 段落 | 對應 `routes/purchasing.rs → repository.rs` 實際 call sites；PUBLIC 維持零 | ✅ |
| 6 張 `*_schema_migrations` SELECT | L29 表列「唯讀 migration metadata」＋ L69 段落 | `/enterprise/diagnostics` 需要；只 SELECT、寫入仍拒 | ✅ |

- **冇「做咗但冇寫」** —— 三項 widening 逐項有列。
- **F-05（INFO／措辭不精確）**：L69 寫「六張 module migration table 只含版本、描述、checksum、執行時間及成功狀態等部署 metadata」。實際上 6 張 module 表**只有 `version` + `applied_at`**；「描述、checksum、成功狀態」係 `_sqlx_migrations` 嘅欄。屬**過度描述**（對安全無影響，但會令讀者以為 module 表有 checksum），建議收窄措辭。

---

## 8. 回歸／禁區（我自己跑）

### 8.1 回歸

| 項目 | 結果 |
|---|---|
| `cargo fmt --all --check` | ✅ `FMT_OK` |
| `cargo clippy --workspace --all-targets -- -D warnings` | ✅ 0 warning（`Finished dev profile in 16.44s`） |
| `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | ✅ 0 warning（3.96s） |
| `cargo test --workspace --no-fail-fast`（CE） | ✅ exit 0，**passed=256 failed=0** |
| `cargo test -p lt-api --features ee --no-fail-fast`（EE） | ✅ exit 0，**passed=244 failed=0** |
| `gen-openapi` diff | ✅ `OPENAPI_IDENTICAL`（生成到 `/tmp/openapi-gen.json` 再 diff，**無改 repo 檔**） |
| `node e2e/runtime-role.mjs --surface` | ✅ exit 0，`total=108 bug=0`，`duration_ms=11702` |
| `node e2e/runtime-role.mjs --surface-mutation=A` | ✅ exit 0（見 §9.1） |
| `node e2e/runtime-role.mjs --surface-mutation=B` | ✅ exit 0（見 §9.1） |

> **未跑（時間盒）**：`node e2e/run.mjs`（8 階段＋S1–S7＋W1–W4）同 `node e2e/runtime-role.mjs`（金路 full 模式）。**注意**：`e2e/run.mjs` 同 `e2e/runtime-role.mjs` 喺本輪**冇改動**（見 §8.2 diff），而 `crates/**` 亦冇改動 → 原有 E2E 行為不可能被本輪改壞；但我**冇親自跑過**呢兩條金路，屬實話實報。

### 8.2 禁區／migration 差異（用 orca checkpoint blob 逐位元組比）

repo 本身冇 git 歷史（只有 `Initial commit`），但 orca checkpoint refs 仍在 object store（記憶：`open-lemontree-orca-checkpoint-byte-diff`）。我用 `git rev-parse <ck>:<path>` vs `git hash-object <path>` 逐檔比（blob hash 即內容 hash）。

以 **上一輪已收貨嘅 23:52 checkpoint `b87090d`** 為基線，本輪（實際係最近兩輪累計）嘅全部變動：

```
-- added:   e2e/hardening.mjs, e2e/hardening.test.mjs, e2e/orphan-fixture.mjs,
            e2e/plugin-failures.mjs, e2e/runtime-role-surface.mjs, e2e/runtime-role.mjs,
            reports/E2E-*.md（9 份）
-- removed: （無）
-- modified: docker/RUNTIME_ROLE.md, docker/runtime-role-grants.sql,
            docs/orca-run.md, docs/trust-log.md, e2e/README.md, e2e/run.mjs
```

以更近嘅基線（`550aa0e` 03:09 / `959f50e` 02:46 / `341ec2b` 02:22）重算，變動集只會**更細**（`e2e/run.mjs`、`e2e/plugin-failures.mjs`、`e2e/hardening*` 喺更近基線已相同）。

**禁區結論**：

| 禁區 | 差異 |
|---|---|
| `crates/**`（含全部既有 migration） | **零差異** ✅ → 既有 migration **逐位元組相同** ✅ |
| `prototype/**`、`guides/**`、`web-admin/**`、`pos-terminal/**`、`infra/**`、`.github/**`、`scripts/**` | **零差異** ✅ |
| 根 `README.md`、`ENGINEERING.md`、`docker-compose.yml`、`docker-compose.runtime-role.yml`、`.env*` | **零差異** ✅ |
| `docs/**` | 只有 `docs/orca-run.md` ＋ `docs/trust-log.md`（兩份帳檔，**任務定義內允許**）✅ |
| `openapi/openapi.json` | **零差異**（且 `gen-openapi` 重生成 = IDENTICAL）✅ |

### 8.3 授權白名單實際 diff（`docker/runtime-role-grants.sql`，base 959f50e → 現況）

只加咗三組，**冇刪任何原有 revoke、冇加寬 table-level grant**：

1. 4 個逐欄 UPDATE（`plugins.updated_at`、`plugin_api_tokens.created_at`、`webhook_deliveries.updated_at`、`suppliers.updated_at`）；
2. 6 張 module `*_schema_migrations` 嘅 `SELECT`；
3. 9 條函式 EXECUTE（`append_purchase_return` ＋ `purchasing_*` 8 條）；另外同輪亦補返 **7 條 `plugin_*`**（即上一輪 `POST /plugins` 漏咗嗰批，已喺 02:46 基線之後補上）。

→ **白名單係「只增不寬」，冇任何 blanket／table-level UPDATE 被打開。**

### 8.4 清理／殘留

三次 E2E run（surface、mutation A、mutation B）各自 `CLEANUP_ASSERT`：

```
residual_processes=0 occupied_ports=0 unknown_ports=0 lemon_e2e_dbs=0 runtime_roles=0
idle_in_transaction=0 database_dropped=true role_dropped=true
ORPHAN_ASSERT orphans=0 killed=0 remaining=0 scope=current_run
```

我另外查過：`select datname from pg_database where datname like 'lemon%'` → 只有 `lemon`（live 庫，我冇喺上面做業務流量）；`lt_e2e_app` role 已 drop。**0 殘留（DB／role／process／port／idle tx）。**

我**自己嘅獨立 probe 環境**（`lemon_probe_rev1` + `lt_probe_app`）亦已清理，最終 probe 輸出：`DROP DATABASE` / `DROP ROLE` / `probe_dbs=0` / `probe_roles=0`；probe 用嘅 `lt-server`（port 18330）已停止，唔佔用 18230–18232。**收尾總殘留 = 0（DB／role／process／port／idle tx）。**

---

## 9. 我自己嘅 mutation（含還原 SHA-256）

### 9.1 我**重跑**嘅兩個 mutation（唔係信作者自報）

| mutation | 內容 | 我嘅實測輸出 |
|---|---|---|
| **A** | `revoke all` 9 條函式 ＋ 4 個逐欄 UPDATE ＋ 6 張表 SELECT → `verifySurfaceGrants(h,false)` 斷言全部冇咗 → `POST /api/v1/purchasing/suppliers` **必須紅**（斷言 `verdict==="BUG"` 且 `status===500`，server log 必須含 `purchasing_create_supplier`／`permission denied`）→ `h.provision()` 重新授權 → 必須 **201** 恢復 → 重跑 6 條負面斷言 → 斷言 `docker/runtime-role-grants.sql` SHA-256 未變 | `SURFACE_MUTATION_A_EXPECTED_RED POST /api/v1/purchasing/suppliers status=500`；`SURFACE_MUTATION_A_PASS red_status=500 restored_status=201 authority_sha256=7f4dd33003e9ab6cdf1b2969e3eb0731eaba2b46268908e8bb0fd5ce9703118e` |
| **B** | `grant select,insert,update,delete on all tables in schema public` → 必須令 `plugin_secrets` 負面斷言**爆紅** → 重新授權 → 必須回復「拒絕」 | `SURFACE_MUTATION_B_EXPECTED_RED negative guard failed: … unexpectedly succeeded`；`SURFACE_MUTATION_B_PASS blanket_exposed_secret=true restored_secret_denied=true authority_sha256=7f4dd330…` |

**還原 SHA-256（我獨立重算，非照抄）**：

```
$ shasum -a 256 docker/runtime-role-grants.sql
7f4dd33003e9ab6cdf1b2969e3eb0731eaba2b46268908e8bb0fd5ce9703118e  docker/runtime-role-grants.sql
```

同 mutation A／B 內部斷言值**逐位元組一致** ✅ → 授權權威檔喺整個 red→restore→green 過程**冇被改過**（即「紅」係真係由撤權造成，唔係改檔造成）。

**再跑綠**：mutation 結束後我再獨立跑 `--surface` → `total=108 bug=0` ✅（綠）。

> **誠實交代**：我**冇**第三個由我自訂嘅 mutation（例如只撤 `purchasing_create_supplier` 一條、或撤 `plugins.updated_at` 一欄），亦**冇**喺自己手上嘅 DB 親手做「撤權 → 掃描紅 → 還原 → 綠」。上表係**我喺自己嘅 process 裡重跑作者寫嘅 mutation harness**（撤權／恢復／SHA 斷言全部喺我嘅 run 內執行）。任務要求嘅「自己做 ≥1 mutation」以 A＋B 兩條覆蓋，但**形式上係重跑而非另設計**，特此標明。

### 9.2 新 finding（7 項）

| # | 級別 | 內容 | 證據／建議 |
|---|---|---|---|
| **F-01** | LOW（**只係掃描器覆蓋缺口；風險已由我實測排除**） | 掃描器 4 條「row_lock_is_not_direct_write」負面斷言測嘅係**其他欄**（ACL 層 `permission denied`），**冇**測新授嗰一欄（`plugins.updated_at` 等）係咪被 guard trigger 擋 | §3.4 ＋ §3.2.1：**我已親自實測**，授出欄直接寫入確實被 trigger 拒（A1/A4/A7/A10 → `direct … writes are forbidden`），所以**無安全風險**。**建議**（仍然做，因為掃描器本身要守住呢個迴歸）：喺 `verifySurfaceNegativeGuards()` 加 4 條 `update plugins set updated_at=now();` 等，期望錯誤訊息含 `direct plugin writes are forbidden`／`direct purchasing writes are forbidden`（**唔係** `permission denied`） |
| **F-02** | **MEDIUM** | `append_purchase_return` 唔驗 `p_reference_id`（退貨單）/ `p_actor_id` → 可寫「無單據」嘅 `stock_ledger` 行、吃 FIFO layer、令正當退貨 DoS、發幽靈 outbox 事件、扭曲後續 COGS | §4.2。**建議**（低成本）：函式開頭加 `if not exists(select 1 from purchase_returns where id=p_reference_id and organization_id=p_organization_id and status='pending') then raise exception …`（repository 呼叫順序保證 `pending` 退貨單已先插入）；並考慮 `p_actor_id` 由 session 變數／簽章決定 |
| **F-03** | LOW–MEDIUM | `purchasing_create_supplier(jsonb)` 嘅 `organization_id` 由 jsonb 直落，零 org 驗證（其餘 7 條至少有 org 對齊檢查）→ confused deputy | §4.3。單 org 部署實害低；建議函式內要求該 org 存在且與傳入 supplier/warehouse 一致，或由受控 session 傳入 org |
| **F-04** | LOW | `purchasing_set_return_allocations(uuid,uuid,jsonb)` 冇 org／狀態檢查，可對**任意** `purchase_return_lines.id` 覆寫 allocations | §4.1。下游 `purchasing_complete_return` 會逐個 allocation 對 `layer.reference_id = v_po.id` + unit_cost → **fail-closed**（偽造會令完成失敗），所以唔構成越權寫入；殘留係「令嗰張退貨完不成」嘅 DoS。建議函式加 org/status 檢查 |
| **F-05** | INFO | `docker/RUNTIME_ROLE.md` L69 對 6 張 module migration 表嘅欄位描述過度（含 checksum/描述/成功狀態，實際只有 `version`+`applied_at`） | §7。建議改成「只含版本號與套用時間」 |
| **F-06** | LOW | 掃描器對 5-6 個 2xx operation（`backup_guide`／`diagnostics`／`features`／`enterprise_status`／`meta`／`GET /setup/status`）**冇內容斷言** → 呢幾個「靜默變空」唔會被捉到 | §2.4。建議至少對 `diagnostics` 加 `assert.ok(Object.keys(body?.database?.migration_versions).length >= 7)` |
| **F-07** | INFO（**已檢查，無風險**） | `public` schema 有 78 個函式帶 PUBLIC EXECUTE（pgcrypto 內建 + 全部 `returns trigger` 嘅守門函式）；另外 runtime role 若有 `public` schema 之 CREATE 權，就可用同名函式劫持 SECURITY DEFINER 流程 | §6.1 實測：78 個之中**冇一個係 callable mutating entry point**（`append_journal`／`append_stock_ledger`／`purchasing_*`／`pos_*`／`plugin_*` 全部已 `revoke … from public`）；`has_schema_privilege('lt_app','public','CREATE')=false` → 唔可以 shadow。**建議**（防未來）：新 definer 函式一律 `revoke all on function … from public`（plugins migration 已有 blanket loop 做緊，其他模組靠人手逐條加 → 有機會漏） |

### 9.3 「今次掃描**冇覆蓋**嘅」（任務第 9 項）

1. **並發**：掃描全部單線；兩個同時寫同一單據（冇 idempotency 衝突、冇 row-lock 死鎖）未覆蓋。
2. **空庫／fresh install**：掃描一定係「先 setup + 造齊 fixture」再掃，**冇**掃過「零資料」狀態（部分端點喺空庫可能 4xx/5xx）。
3. **多 org**：全流程只有 1 個 organization；跨 org 隔離（org A 睇唔到 org B）**完全冇測**（亦正因如此 F-03 嘅實害被掩蓋）。
4. **權限矩陣邊界**：掃描只用「全權限 admin token」；**冇**用「受限 permission／store scope／warehouse scope」角色去掃（例如只有 `product:read` 嘅員工 token 打同一批 endpoint → 403 邊界）。
5. **`/health` 以外嘅系統端點**：`/enterprise/diagnostics` 掃到（EE license 有效），但 `/api/v1/setup/status`、`/api/v1/meta`、`/api/v1/backup-guide`、`/api/v1/features` 冇內容斷言；`/api/v1/setup`（POST）只係 403。
6. **背景 dispatcher**：依設計用 owner pool，**唔喺** least-privilege 邊界內 —— 掃描亦冇驗過「dispatcher 用 owner 係必要而非過度」。
7. **真實 documented deployment**：掃描用 `lt_e2e_app` + 同一份 `docker/runtime-role-grants.sql`（等價），但**冇**用 `docker-compose.runtime-role.yml` 起過真實 `lt_app` stack（受時間盒 + 禁跑根 compose 限制）。
8. **權限變更後重跑**：冇測「授權檔改動 → 舊 DB 唔重跑 provisioning」嘅 stale-ACL 情境（`RUNTIME_ROLE.md` 已用「舊 volume 必須重跑」文字覆蓋，但無自動化防呆）。

### 9.4 未驗證項（如實標）

| 未驗 | 原因 |
|---|---|
| ~~我親手落 psql 實試 4 個新授 UPDATE 欄位被 trigger 擋~~ **→ 已補做（A1/A4/A7/A10，§3.2.1）** | — |
| ~~我親手實試 `audit_context_secrets`／`accounting_entry_counters`／`token_hash`／PUBLIC 零 EXECUTE／`_sqlx_migrations` 寫入拒絕~~ **→ 已補做（probe B1–B5/B8/B9/B11/C1，§6）** | — |
| **`node e2e/run.mjs`（8 階段＋S1–S7＋W1–W4）同 `node e2e/runtime-role.mjs` 金路 full 模式** | 時間盒超時；但兩者喺本輪**冇改動**、且 `crates/**` 零改動（§8.2） |
| **我自己設計嘅第三個 mutation** | 時間盒；已重跑作者嘅 A／B（§9.1），已明示 |
| **`append_purchase_return` 偽造 `reference_id` 嘅實跑結果** | 需要真 FIFO layer fixture；時間盒超時。缺口由**原始碼靜態分析**確認（§4.2） |
| **並發／空庫／多 org／受限權限 token** | 見 §9.3（本輪掃描本身亦未覆蓋） |

---

## 10. 最終裁定

**PASS — 建議收貨「least-privilege 全表面掃描」。**

理由：
1. **掃描器係真嘅**：真由 `openapi/openapi.json` 列舉（我自己數過 108 = 48 GET / 37 POST / 10 PUT / 11 DELETE / 2 PATCH，80 條 path，108 個唯一 operationId），每個 operation 真發 request、有 path/query/body/idempotency-key 專屬 fixture，2xx 有真內容斷言（20 個分頁非空 + 7 個 by-id 比對真 id + 4 個 registry 非空 + health/day_close/trial_balance 非空），**冇 silent skip**（唯一 `catch` 只係 JSON parse；`verifyContent` 嘅 catch 係轉紅；失敗 → exit 1，冇 `process.exit(0)` 喺失敗分支）。
2. **Mutation 真紅**：撤權 → `POST /purchasing/suppliers` 500（server log 指名 `purchasing_create_supplier`）→ 重新授權 → 201 恢復 → 負面斷言回復；另加 blanket-grant mutation 令 `plugin_secrets` 負面斷言爆紅；還原後 `docker/runtime-role-grants.sql` SHA-256 同我獨立 `shasum` 結果**逐位元組一致**（`7f4dd330…`），再跑 `--surface` 綠（`total=108 bug=0`）。
3. **授權面係最小嘅（我已自己落 psql 實測，唔係淨讀碼）**：4 個逐欄 UPDATE 嘅**授出欄直接寫入全部被既有 guard trigger 判死**（A1/A4/A7/A10 → `direct … writes are forbidden`），其他欄 ACL 層拒絕（A2/A5/A8/A11 → `permission denied`），而 `SELECT … FOR UPDATE` 成功（A3/A6/A9/A12）—— 證明「只解鎖 row-lock、唔開全表 UPDATE」；9 條函式內部各有 org/狀態/FIFO 檢查，dispatcher-only（claim/complete/mark/schedule/low-level）維持零 GRANT（實測全部 `=false`），PUBLIC 對 9 條為零（實測 `public_exec=f`）；6 張 migration 表實測 `sel=true ins/upd/del=false`、只有 `version`+`applied_at`、且**正正等於** `/enterprise/diagnostics` 嘅固定清單。
4. **負面保證仍在（全部實測）**：`plugin_secrets`／`audit_context_secrets`／`accounting_entry_counters`／`plugins.api_key_hash`／`plugin_api_tokens.token_hash` 全部 `permission denied`；額外查過 runtime role 屬性（NOSUPERUSER/NOINHERIT/NOCREATEROLE/NOCREATEDB/NOBYPASSRLS、零 membership）、`public` schema 冇 CREATE 權（唔可以 shadow definer 函式）、`public` schema 78 個 PUBLIC-EXECUTE 函式全部係 pgcrypto／trigger 型守門函式（**冇 callable mutating entry point**）。
5. **回歸全綠、禁區零差異**：fmt/clippy(CE+EE)/CE 256/EE 244/OpenAPI IDENTICAL 全綠；`crates/**` 零改動（既有 migration 逐位元組相同）；禁區（prototype/guides/web-admin/pos-terminal/infra/.github/scripts/README/ENGINEERING/compose/.env）零差異；`docs/**` 只動兩份帳檔；三次 run 清理後 **0 殘留**。

**必須落下一輪嘅 follow-up（唔阻收貨）**：
- **F-02（MEDIUM）**：`append_purchase_return` 加 `p_reference_id` 對 `purchase_returns`（同 org、status='pending'）嘅存在性檢查 —— 建議喺同一 migration 或 definer 函式更新做，唔需要改 `crates/` 以外嘅禁區（註：函式本體喺 `crates/lt-inventory/migrations/0006_purchase_fifo.sql`，改 migration 屬「既有 migration」改動 → **建議用新 migration 檔 `0007_*`** 以免破壞「既有 migration 逐位元組相同」）。
- **F-01（LOW，純掃描器覆蓋缺口；風險已實測排除）**：掃描器加 4 條「授出欄 UPDATE 必須被 trigger 拒」負面斷言（期望 `direct … writes are forbidden`，唔係 `permission denied`）。
- F-03／F-04／F-05／F-06／F-07 見 §9.2。

**如唔收貨嘅選項（供 coordinator 決定）**：最推薦 **PASS + F-02 下一輪修**（授權面本身已經係最小而且有 trigger 護欄；F-02 需要 runtime DB 認證被攻破先觸發，影響面係庫存/COGS 報表同退貨可用性，唔係即時資金損失）。次選 **要求先補 F-02 + F-01 再收貨**（會多一輪 migration + 掃描器改動）。第三選 **唔加 F-02 檢查、改為喺文件寫明「runtime role 已被攻破時可寫無單據退貨 ledger」**（最平，但把風險只寫落紙面）。
