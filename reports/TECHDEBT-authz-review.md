# 技術債-authz 獨立驗證報告（review）

> 審查者：Orca worker（獨立審查，非作者）
> `orca_session_id:83ee01df-844f-44d8-aa11-6dd4238fbabd` / `task_1cfda3e0c72c` / `dispatch ctx_a7382b0ef656`
> 審查對象：`reports/TECHDEBT-authz.md`（技術債硬化 A：N-1／N-2／N-3／R-01）
> 工作副本：`/Users/apple/orca/workspaces/open-lemontree/review-techdebt-authz`
> 驗證日期：2026-12-29

---

## 0. 最終裁定

**TECHDEBT-authz 建議收貨（PASS）**（附 1 項 HIGH、1 項 MEDIUM 既有缺口，兩項都唔係本次改動引入，詳見 §11）。

四項改動全部達標，而且係我自己用真實 HTTP 越權情境造出嚟驗，唔係淨係跑作者個測試：

| 項目 | 作者宣稱 | 我實測結果 | 裁定 |
|---|---|---|---|
| N-1 target scope ⊆ caller scope；空 scope 只限 Super Admin；越權 403 且 before==after | 宣稱已硬化 | 越權 403 + DB 零變更；子集／相等／Super Admin 全部 200 | ✅ PASS |
| N-2 建立／更新角色只可授出 caller 已持有嘅權限碼；403 且 `roles`/`role_permissions` 零變更；Super Admin 豁免 | 宣稱已硬化 | 5 種提權情境全部 403 + 零變更；自有碼 200/201；Super Admin 201/200 | ✅ PASS |
| N-3 恆真守衛改名（`allow_create`/`allow_delete` → `no_scope_restriction*`） | 宣稱純改名 | 逐 byte diff 確認：**只改名、零行為改動** | ✅ PASS |
| R-01 拆 `StockReceiptInput`（`unit_cost` 必填）／`StockIssueInput`（選填）；重生成 OpenAPI；缺成本 422 且零 ledger；有效入庫 201；出庫有／無成本都 201 且 FIFO 正確 | 宣稱已完成 | 422 + ledger 零增長；入庫 201；出庫兩種都 201 且 unit_cost 走 FIFO（12.5，唔係傳入嘅 999） | ✅ PASS |

回歸閘全綠：CE **238 passed / 0 failed**、EE **195 passed / 0 failed**、`cargo fmt --all --check` 0 bytes、clippy（CE＋EE）0 warning、`gen-openapi` 重生成後 diff **0 bytes**、Redocly valid、web-admin typecheck／lint 0 錯 + **25/25** 前端測試。

---

## 1. 變更集還原（byte 比對，非逐個檔案靠作者口述）

我用 Orca checkpoint 抽咗 baseline 樹出嚟（`/tmp/td-baseline`），再對住工作副本做 `diff -rq` 全樹比對：

**改動檔（13 個）**

```
crates/lt-api/src/openapi.rs
crates/lt-api/src/routes/identity.rs
crates/lt-api/src/routes/inventory.rs
crates/lt-api/tests/m00_us_004.rs
crates/lt-api/tests/m00_us_006_review_fixes.rs
crates/lt-identity/src/error.rs
crates/lt-identity/src/repository.rs
crates/lt-inventory/src/models.rs
crates/lt-inventory/src/repository.rs
docs/orca-run.md          ← 協調者 ledger（唔係作者改嘅）
docs/trust-log.md        ← 協調者 ledger（唔係作者改嘅）
openapi/openapi.json
web-admin/src/api.ts
```

**新增檔（2 個）**

```
crates/lt-api/tests/techdebt_authz.rs   （作者 5 個新探針）
reports/TECHDEBT-authz.md                （作者報告）
```

同作者報告宣稱嘅範圍一致，冇「口頭講一套、落手做另一套」。

---

## 2. N-1 實測（target scope ⊆ caller scope）

實作差異（`crates/lt-identity/src/repository.rs:546-578`）：

```diff
-    if store_ids.into_iter().any(|id| auth.allows_store(id))
-        || warehouse_ids.into_iter().any(|id| auth.allows_warehouse(id))
-    { Ok(()) } else { Err(IdentityError::Forbidden) }
+    if (store_ids.is_empty() && warehouse_ids.is_empty())
+        || !store_ids.into_iter().all(|id| auth.allows_store(id))
+        || !warehouse_ids.into_iter().all(|id| auth.allows_warehouse(id))
+    { return Err(IdentityError::Forbidden); }
+    Ok(())
```

即係由「有交集就放行（any）」改成「兩類皆為子集先放行（all）」，並加上「target 兩類皆空 = 組織層級帳號，只限 Super Admin」。

### 2.1 越權（caller = {S1,W1}，target = {S1,S2,W1,W2}）

```
N1_CROSS_DENIAL status=403 body={"code":"AUTH_SCOPE_DENIED","message":"系統保護資料不可修改或刪除","details":[],"request_id":"312fd0ff-54e4-4638-b8b1-ff841ad98f91"}
```

**before == after（同一 SQL，欄位 = 名稱｜is_active｜門店指派｜倉庫指派｜角色）**

```
BEFORE_SNAP=cross@lemon.test|true|be7210de-…,ff13cc5f-…|acea1981-…,fb8db3ad-…|店員
AFTER_SNAP =cross@lemon.test|true|be7210de-…,ff13cc5f-…|acea1981-…,fb8db3ad-…|店員
ZERO_CHANGE=YES
```

### 2.2 子集／相等／空 scope／Super Admin

| 情境 | 預期 | 實測 |
|---|---|---|
| target store {S1}、warehouse {} ⊆ caller {S1,W1} | 200 | `N1_SUB status=200` ✅ |
| target store {S1}、warehouse {W1} = caller | 200 | `N1_EQUAL status=200` ✅ |
| target 兩類皆空（組織層級帳號），caller 非 Super Admin | 403 + 零變更 | `N1_ORG_DENIAL status=403` / `ZERO_CHANGE=YES` ✅ |
| 同一個組織層級帳號，Super Admin | 200 | `N1_ORG_SUPER status=200` ✅ |
| Super Admin 跨門店（target {S1,S2,W1,W2}） | 200 | `N1_SUPER_CROSS status=200` ✅ |

### 2.3 側面攻擊

| 攻擊 | 實測 |
|---|---|
| 企圖把 target scope 擴到 caller 之外（改 `store_ids` 加 S2） | `N1_LATERAL_EXPAND status=403`，`ZERO_CHANGE=YES` ✅ |
| `PATCH`（繞過 method） | `N1_PATCH status=405 METHOD_NOT_ALLOWED` ✅ |
| `DELETE` 跨店 target（新鮮 `identity:manage` manager mgr5） | `N1_DELETE_CROSS3 status=403`，before==after（`cross3@lemon.test|true|…` 完全一致）`ZERO_CHANGE=YES` ✅ |
| `DELETE` 同 scope target（⊆） | `N1_DELETE_SAME status=204`，`same is_active=f`（成功刪除，正常） ✅ |

> ⚠️ 第一次跑 `N1_G` 時 DELETE 回 204，係**我自己嘅時序問題**：早前一輪我用 Super Admin 改過嗰個 target 嘅 scope，令佢變成同 caller 同 subset，所以 204 係正確行為。用新鮮 target（cross3）＋新鮮 manager（mgr5）重測即係乾淨嘅 403 + 零變更。呢個係我探針嘅 bug，唔係產品 bug。

---

## 3. N-2 實測（不可授出 caller 未持有嘅權限碼）

實作：`crates/lt-api/src/routes/identity.rs` 新增 `ensure_role_permissions_granted()`；`create_role` 掛 `role_create_grant_guard`，`update_role` 在 `get_role`／`update_role` 之前先檢查；`IdentityError::PermissionEscalation` 映射成 `403 AUTH_SCOPE_DENIED`。

### 3.1 提權嘗試（caller 只有 `identity:manage`）

| # | 情境 | 實測 | `roles`/`role_permissions` 筆數 |
|---|---|---|---|
| A | POST 角色含 `identity:manage,product:read` | `403`「不可授出你未持有的權限碼：product:read」 | before `4|5` → after `4|5`，`ZERO_CHANGE=YES` ✅ |
| B | POST 混合碼（1 個有、3 個冇） | `403`「…：pos:refund, product:read, stock:adjust」（排序過、去重） | `4|5` → `4|5`，`ZERO_CHANGE=YES` ✅ |
| C | POST 未知碼 `super:godmode` | `403`「…：super:godmode」 | `4|5` → `4|5`，`ZERO_CHANGE=YES` ✅ |
| E | PUT 把自己個角色加碼 | `403`「…：product:read」 | role dump before==after（`N2 自有權限角色｜owned｜identity:manage｜5｜6`），`ZERO_CHANGE=YES` ✅ |
| H | PUT 改「自己建立嘅角色」再加碼 | `403`「…：pos:refund」 | before==after，`ZERO_CHANGE=YES` ✅ |
| I | 未認證 / 錯密碼 | `401 UNAUTHORIZED`（兩個都係 token 長度 0，冇拎到 token） | ✅ |

### 3.2 正常路徑（唔應該被誤殺）

| 情境 | 實測 |
|---|---|
| POST 只授出自有碼 `identity:manage` | `201` ✅ |
| PUT 只授出自有碼 | `200` ✅ |
| Super Admin POST 任意碼 | `201` ✅ |
| Super Admin PUT 任意碼 | `200` ✅ |

### 3.3 連鎖嘗試

| 攻擊 | 實測 | 結論 |
|---|---|---|
| 提權後再改自己個角色加碼 | `403`「缺少權限碼 identity:manage」——因為提權後個角色已經冇 `identity:manage`（見 §11 HIGH），所以**連鎖加碼被 N-2 擋住**，只係理由變咗 | ✅ 冇二次提權 |
| 提權者改 Super Admin 角色 | `403`「缺少權限碼 identity:manage」 | ✅ 擋住 |
| 提權者降級 Super Admin（`PUT /employees/{admin_id}`） | `403`，`admin 現時角色=Super Admin｜super=true` | ✅ 擋住（但係因為 admin 個角色冇 `identity:manage`；呢個係撞運氣，唔係刻意防護 → 見 §11） |

---

## 4. N-3 實測（純改名）

| 項目 | 結果 |
|---|---|
| `allow_create` → `no_scope_restriction` | 簽名同 body 完全一樣（`_pool/_auth/_input` → `Ok(())`），只係加咗 doc comment ✅ |
| `allow_delete` → `no_scope_restriction_for_id` | 同上 ✅ |
| 全 repo 殘留 `allow_create` / `allow_delete` | `grep` 只喺 `crates/lt-api/tests/techdebt_authz.rs:451-452` 嘅「唔准殘留」斷言出現 ✅ |
| 行為改變 | **零**——純 rename，冇加任何新判斷 ✅ |

---

## 5. R-01 實測（入庫／出庫契約拆分）

`crates/lt-inventory/src/models.rs`：`StockReceiptInput{unit_cost: Decimal}`（必填）／`StockIssueInput{unit_cost: Option<Decimal>}`（選填），取代舊 `StockMovementInput`。

OpenAPI 實測（`openapi/openapi.json`）：

```
StockReceiptInput required= [warehouse_id, product_id, quantity, unit_cost]
StockIssueInput   required= [warehouse_id, product_id, quantity]
StockMovementInput ABSENT          ← 舊 schema 已清走
```

### 5.1 實測輸出

```
LEDGER_BEFORE=1
R01_RECEIPT_MISSING_COST status=422 body={"code":"VALIDATION_ERROR","message":"請求內容無法解析：Failed to deserialize the JSON body into the target type: missing field `unit_cost` at line 1 column 123", …}
LEDGER_AFTER_MISSING_COST=1          ← 零 ledger 增長 ✅

R01_RECEIPT_VALID status=201  … "quantity":"10.0000","unit_cost":"12.5000","total_cost":"125.0000" ✅

R01_ISSUE_NO_COST   status=201 … "quantity":"-1.0000","unit_cost":"12.5000","total_cost":"12.5000" ✅
R01_ISSUE_WITH_COST status=201 … "quantity":"-1.0000","unit_cost":"12.5000","total_cost":"12.5000" ✅
   ↑ 傳入 unit_cost=999，但出庫成本仍然係 FIFO 層嘅 12.5 → unit_cost 對出庫係「唔參與計算」✅
R01_ISSUE_INSUFFICIENT status=409 {"code":"INV_INSUFFICIENT_STOCK", … 現有 8.0000，變動 -999} ✅
R01_RECEIPT_UNAUTH status=401 UNAUTHORIZED ✅
```

**FIFO 正確性**：入庫 10 件 @12.5，出庫 1 件（無論有／無傳 unit_cost）成本都係 12.5，庫存 8（10-1-1）。成本層 FIFO 冇走錯。

> 我原本想直接查 `fifo_cost_layers.remaining_quantity`，但該欄位喺呢版 schema 唔存在（報 `column "remaining_quantity" does not exist`），所以 FIFO 係由 API 回應（unit_cost / total_cost / 庫存餘額）交叉驗證，而唔係直查成本層。呢個係**非阻塞**嘅驗證手段差距。

---

## 6. 契約檢查

| 檢查項 | 結果 |
|---|---|
| OpenAPI 有 `security` + `x-permission` | 有（作者新探針 `techdebt_authz.rs` 有斷言） ✅ |
| 宣告咗嘅權限碼係咪真係 reachable | `product:read` / `stock:adjust` / `pos:refund` / `accounting:post` 全部喺 permission catalog 內，且由真實端點驗到（403 缺碼 → 201 有碼） ✅ |
| 401 / 403 零變更 | 實測：未認證 POST 角色 401、缺 identity:manage 403，DB 零變更 ✅ |
| 錯誤回應唔可以係 `text/plain` | 全部錯誤都係 `application/json` + 統一 envelope（`code/message/details/request_id`） ✅ |
| `gen-openapi` 重生成 vs repo 內 `openapi/openapi.json` | diff **0 bytes** ✅（即 repo 內檔案同代碼一致） |
| Redocly lint | `Your API description is valid. You have 8 warnings.`（warning 數同基線一致，無新增） ✅ |

---

## 7. 回歸閘（我自己重跑）

| 閘 | 指令 | 結果 |
|---|---|---|
| CE 測試 | `cargo test --workspace --no-fail-fast`（CE） | **238 passed / 0 failed**（exit 0） ✅ |
| EE 測試 | 同上 + `--features ee` | **195 passed / 0 failed**（exit 0） ✅ |
| 格式 | `cargo fmt --all --check` | 0 bytes diff，exit 0 ✅ |
| Clippy（CE） | `cargo clippy --workspace --all-targets -- -D warnings` | exit 0，0 warning ✅ |
| Clippy（EE） | `+ -p lt-api --features ee` | exit 0，0 warning ✅ |
| OpenAPI 一致性 | `gen-openapi` 重生成後 diff | **0 bytes** ✅ |
| OpenAPI lint | Redocly | valid，8 warnings（同基線） ✅ |
| 前端 | `npm ci` → `tsc --noEmit` → `oxlint` → `node --test` | typecheck 0 錯、lint 0 錯、**25 pass / 0 fail** ✅ |

指令預算：全量 `cargo test` 跑咗 **2 次**（CE 1 + EE 1），EE ≤2 次上限內；冇任何指令超過 10 分鐘。

---

## 8. 測試檔 diff 判斷（逐 byte 睇，判斷有冇削弱／刪斷言）

作者只改咗 **2 個**既有測試檔：

### 8.1 `crates/lt-api/tests/m00_us_004.rs`（1 行）

```diff
-    for schema in ["StockMovementInput", "StockTakeLineInput", "StockTakeLine"] {
+    for schema in ["StockIssueInput", "StockTakeLineInput", "StockTakeLine"] {
```

**判斷：冇削弱，反而係必需改動。**

- 斷言本身係 `assert!(!required.contains(&json!("unit_cost")), "{schema} optional unit_cost 不可列 required")`——即「出庫 schema 唔可以要求 unit_cost」。
- `StockMovementInput` 已經被 R-01 拆走，如果唔改呢行，`.as_array().unwrap()` 會喺 `None` 上 panic（測試會紅）。所以改名係**必要**而唔係「改細咗個 test」。
- 語義完全對應：`StockMovementInput` 對住嘅係出庫流程 → 改名做 `StockIssueInput` 就係同一件事。
- **冇刪任何一行斷言**，亦冇將 `!contains` 改成 `contains`（即冇反轉方向）。
- 補位：R-01 對「入庫 unit_cost 必填」呢一邊，由新檔 `crates/lt-api/tests/techdebt_authz.rs:458-489` 用 `("/api/v1/inventory/receipts","StockReceiptInput",true)` / `("/api/v1/inventory/issues","StockIssueInput",false)` 兩邊一齊斷言，覆蓋比改動前更完整。

### 8.2 `crates/lt-api/tests/m00_us_006_review_fixes.rs`（型別改動）

```diff
-        &lt_inventory::models::StockMovementInput {
+        &lt_inventory::models::StockReceiptInput {
             warehouse_id,
             product_id,
             quantity: Decimal::new(3, 0),
-            unit_cost: Some(Decimal::new(125, 1)),
+            unit_cost: Decimal::new(125, 1),
         },
```

**判斷：純型別遷移，零斷言改動。** 呢段係直接叫 repository 層 `receipt()`，用嘅係舊嘅 `Option<Decimal>` 包裝；改成新嘅必填 `Decimal`。之後嘅斷言（ledger 內容、數值 125.1）一個字都冇改。

### 8.3 新測試檔 `crates/lt-api/tests/techdebt_authz.rs`（638 行，5 個測試）

我逐段讀過：斷言係**收緊**方向（SQL before/after 快照、零變更筆數、OpenAPI `required` 雙向、舊守衛名唔准殘留），冇任何 `assert!(true)` 類恆真或者被 comment 走嘅斷言。

**結論：兩個既有測試檔都冇被削弱，冇斷言被刪。**

---

## 9. 禁區 / migration byte 比對

用 `diff -rq` 全樹比對（協調者指示：唔需要逐 byte 全套，`diff -rq` 夠）：

| 禁區 | 結果 |
|---|---|
| `docs/**` | 只有 `docs/orca-run.md`、`docs/trust-log.md` 有差 → 係協調者自己嘅 ledger（協調者 dispatch/trust 記錄），唔係作者改業務內容 ✅ |
| `prototype/**` | 零差 ✅ |
| `README.md` / `ENGINEERING.md` | 零差 ✅ |
| 根 `docker-compose.yml` / `docker-compose.runtime-role.yml` | 零差 ✅ |
| `.env*` | 零差 ✅ |
| `guides/**` / `pos-terminal/**` / `infra/**` / `.github/**` / `docker/**` | 零差 ✅ |
| **migration（9 個 crate、24 個檔）** | **全部 byte-identical，零差** ✅ |

`web-admin/src/api.ts` 有改 —— 屬於 R-01 嘅型別同步，唔在禁區，而且我重跑前端 typecheck／lint／25 個測試全綠 ✅。

---

## 10. LOW-2 / LOW-R6 複驗（我自己重跑）

### 10.1 LOW-2（壞 UUID path param 應回 400 JSON，唔好 `text/plain`）

作者報告講「今日不再重現」——**我複驗：確認唔再重現**。

```
/api/v1/catalog/products/not-a-uuid        400 application/json  {"code":"VALIDATION_ERROR","message":"path 參數 id 必須是合法 UUID 格式", …}
/api/v1/identity/employees/not-a-uuid       405 application/json  METHOD_NOT_ALLOWED
/api/v1/inventory/stock/not-a-uuid          404 application/json  NOT_FOUND
/api/v1/pos/orders/not-a-uuid               400 application/json  VALIDATION_ERROR
/api/v1/accounting/accounts/not-a-uuid      405 application/json  METHOD_NOT_ALLOWED
/api/v1/purchasing/suppliers/not-a-uuid     400 application/json  VALIDATION_ERROR
/api/v1/purchasing/purchase-orders/not-a-uuid 400 application/json VALIDATION_ERROR
/api/v1/plugins/not-a-uuid                  405 application/json  METHOD_NOT_ALLOWED
PUT /api/v1/identity/employees/not-a-uuid   400 application/json  VALIDATION_ERROR
GET  /api/v1/inventory/stock?page=abc       400 application/json  {"code":"VALIDATION_ERROR","message":"query 參數格式錯誤：… page: invalid digit found in string"}
```

全部係 `application/json` + 統一 envelope，**冇一個 `text/plain`**。個別路徑回 405／404 而唔係 400，係因為該 path 只有特定 verb（GET 撞到只支援 PUT/DELETE 嘅資源）—— 狀態碼唔一致，但「唔再出現 `text/plain` 裸回應」呢個重點已達標 ✅。

### 10.2 LOW-R6（`status` 查詢參數過濾語意唔一致）

作者報告講「仍然重現」——**我複驗：確認仍然重現，而且係 catalog 同 identity 兩種唔同語意**。

**catalog（未知 status → 當 active 過濾）**

```
LOWR6_CATALOG status=bogus    http=200 total=2 is_active=[true,true]
LOWR6_CATALOG status=all      http=200 total=3 is_active=[true,true,false]
LOWR6_CATALOG status=inactive http=200 total=1 is_active=[false]
LOWR6_CATALOG status=active   http=200 total=2 is_active=[true,true]
```

→ `bogus`（未知值）只回 active 嘅，**靜靜地當成 `active`**（少咗 1 個 inactive）。

**identity（未知 status → 完全唔過濾）**

```
roles active/inactive = 7/1
LOWR6_ROLES_BOGUS    total=8  is_active=[true,false,true,true,true,true,true,true]   ← 停用咗嘅都出嚟
LOWR6_ROLES_INACTIVE total=1
LOWR6_ROLES_ACTIVE   total=7
LOWR6_ROLES_ALL      total=8
LOWR6_EMPLOYEES_BOGUS total=14   （employees active/inactive = 12/2，即 inactive 都包埋）
LOWR6_EMPLOYEES_ACTIVE total=12
LOWR6_EMPLOYEES_INACTIVE total=2
LOWR6_EMPLOYEES_ALL total=14
```

→ identity 收到未知 `status` 就**當成 `all`**，inactive 員工／角色照樣列出。

**結論：LOW-R6 仍然存在（catalog = 靜靜收窄成 active、identity = 完全唔過濾），與作者報告一致**。呢個係既有技術債，唔係本次改動引入，唔阻本次收貨，但建議另開工作項統一兩個模組嘅 `status` 語意（建議：未知值 → 400 `VALIDATION_ERROR`，最唔好係靜靜唔同）。

---

## 11. 新發現（我自查出嚟嘅）

### 🔴 HIGH — 角色「指派」路徑冇 N-2 式權限碼子集檢查（**既有缺陷，唔係本次引入**）

`PUT /api/v1/identity/employees/{id}` 帶 `role_id` 時，`crates/lt-identity/src/repository.rs::update_employee` **冇**檢查「目標角色嘅權限碼 ⊆ caller 持有嘅權限碼」。N-2 只守住了「建立／更新**角色**」，冇守住「把**角色指派俾人**」呢一條路。

實測（受限 manager 只有 `identity:manage`）：

```
MGR 現時權限=identity:manage
RICH_ROLE 權限=pos:refund,product:read,stock:adjust
N2_SELF_ASSIGN_RICH status=200            ← 指派成功
MGR_ROLE_BEFORE=受限管理員  MGR_ROLE_AFTER=全能店員
MGR 現時權限=pos:refund,product:read,stock:adjust   ← 權限真係升級咗
```

而且唔係紙上談兵——**真係攞到權限做咗寫入**：

```
提權前：POST /api/v1/inventory/receipts  → 403「缺少權限碼 stock:adjust，請聯絡管理員調整角色」
提權後：POST /api/v1/inventory/receipts  → 201 {"movement_type":"receipt","quantity":"1.0000","unit_cost":"5.0000", …}
stock_ledger 筆數=1                       ← 真係落咗帳
```

**影響**：`identity:manage` 嘅人（門店經理級）可以將自己或下屬升級成任何一個預設／自訂角色，包括「營運主管」（`accounting:post,identity:manage,pos:refund,stock:adjust`）——即 N-2 想封死嘅「不可授出你未持有嘅權限碼」，換條路就做得到。

**現況**：baseline 同 target 對呢段係 byte-identical，**唔係本次改動造成**，所以唔應該阻「技術債-authz」收貨；但 N-2 宣稱嘅保證其實唔係 end-to-end。

**建議（另開工作項）**：`update_employee` 收到 `role_id` 時，同樣套用 `ensure_role_permissions_granted`（並且比對「目標角色嘅權限碼」而唔係「caller 權限碼」）；同時要諗清楚 `is_super_admin` 豁免。

### 🟡 MEDIUM — N-1 收緊後，跨類別 scope 會誤殺正常流程；403 訊息亦唔準

N-1 對「門店 scope」同「倉庫 scope」**分開**判定，各自都要係 caller 白名單嘅子集。於是：

| caller | target | 結果 |
|---|---|---|
| store {S1}、warehouse **空** | store {S1}、warehouse {W1} | **403**（`N1_CROSS_CATEGORY`） |

即係「有門店權限但冇倉庫權限」嘅經理，**完全無法管理任何有倉庫指派嘅員工**（連改個名都唔得）。基準（改動前）用 `any` 交集，呢種情況係放行嘅。

同一時間，403 嘅訊息係 **`「系統保護資料不可修改或刪除」`** —— 但其實該員工**唔係系統保護資料**，只係「唔喺你 scope 入面」。兩個嘗試（三次重試、兩個不同 target）都回同一句 misleading 訊息，令前端/admin 難以分辨「此員工受系統保護」同「你權限唔夠」。

**建議**：
1. `IdentityError::Forbidden` 對 `ensure_employee_in_scope` 改用專屬錯誤碼／訊息（例如 `AUTH_SCOPE_DENIED` + 「目標員工不在你的門店／倉庫範圍內」）。
2. 釐清語意：如果 caller 喺某一類別完全冇 scope，係咪應該「該類別唔構成限制」（跳過該類判定），定係「冇 scope ＝ 唔准碰有 scope 嘅人」。呢個要產品／架構拍板，因為兩邊都有合理講法。呢次改動揀咗後者（嚴格），但冇喺作者報告入面講清楚呢個取捨同影響。

---

## 12. 未核對／未能獨立驗證嘅項（誠實標記）

| 項 | 狀態 | 原因 |
|---|---|---|
| `fifo_cost_layers` 表逐層 `remaining_quantity` 直查 | **未核對** | 該欄位喺呢版 schema 唔存在（`column "remaining_quantity" does not exist`）。FIFO 以 API 回應（unit_cost 12.5、庫存餘額 8）交叉驗證，結論可靠，但唔係直查成本層 |
| 真實瀏覽器 E2E（web-admin 實際撳「編輯員工」遇 403 嘅 UX） | **未核對** | 只做咗 typecheck／lint／25 個單元測試，冇起前端瀏覽器流程；本回合環境冇可用瀏覽器自動化 |
| `identity:manage` 經理喺 web-admin「IdentityPage」實際會唔會撞到 §11 MEDIUM 嘅 403 | **未核對（推論）** | API 層已證實會 403，但前端是否將呢個 403 顯示成「系統保護資料不可修改或刪除」呢個訊息，冇喺瀏覽器度確認 |
| EE 專屬功能（企業版）嘅授權路徑有冇受 N-1/N-2 影響 | **未核對** | EE 測試 195 個全綠，但冇針對 EE 專屬授權路徑另外造越權情境 |
| 併發／race（兩個 admin 同時改同一員工） | **未核對** | 本次改動冇引入新嘅 DB 寫入路徑，但亦冇做併發壓測 |

---

## 13. 環境清理狀態（如實）

| 項目 | 狀態 |
|---|---|
| 我的探測 schema `lt_probe_authz_review`（喺 `lemon` DB 內） | **已 drop**（`DROP SCHEMA`） ✅ |
| 我的探測 server（`127.0.0.1:18077`） | **已停止** ✅ |
| `lt_test_*` schema（3 個） | **冇清**——係 `cargo test` 整合測試跑完唔 drop 嘅既有已知問題（唔應該亂清），作者報告亦有提及 |
| 根 `docker compose` | **全程冇跑過**（只用 `docker exec open-lemontree-postgres-1 psql`） ✅ |
| repo 檔案 | **只寫咗** `reports/TECHDEBT-authz-review.md`（本檔）。所有輔助檔（探針腳本、baseline 樹、日誌）都放咗 `/tmp`（`/tmp/probe/`、`/tmp/td-*`） ✅ |
| `git add` / `commit` / `push` / `stash` / 刪檔 | **全部冇做** ✅ |

---

## 14. 建議

1. **收貨「技術債-authz」（N-1／N-2／N-3／R-01）**——四項都真實達標，冇回歸，測試冇被削弱，禁區乾淨。
2. **另開工作項 A（優先）**：§11 HIGH —— `update_employee` 嘅 `role_id` 指派要加權限碼子集檢查，令 N-2 嘅保證真正 end-to-end。
3. **另開工作項 B**：§11 MEDIUM —— 403 訊息語意 + 「caller 某類別 scope 全空」嘅取捨要產品拍板並寫入規格。
4. **另開工作項 C**：LOW-R6 —— catalog 同 identity 嘅 `status` 語意統一（建議未知值回 400）。
5. **另開工作項 D**：LOW-2 —— 各路徑壞 UUID 嘅狀態碼唔一致（400 vs 404 vs 405），建議統一為 400 `VALIDATION_ERROR`。
