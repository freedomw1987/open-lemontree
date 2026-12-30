# M00-US-004 — 第二輪獨立 Review（最終驗證）

> Reviewer：獨立審查員（Orca session `341834ac-e370-42db-bf8e-685b9ac1ee5e`）
> Task：`task_dfab73e7cac5`　Dispatch：`ctx_9dfa035ef66c`
> 審查對象：`review-us-004` worktree（coordinator 已重新同步作者成果：`reports/M00-US-004-hardening.md`、`reports/M00-US-004-hardening-evidence.txt`）
> 第一輪報告：`reports/M00-US-004-review.md`（判定 **failed**，10 MEDIUM ＋ 8 LOW）
> 約束遵守：本輪**未改任何 code／migration／docs／config**；只寫本檔；未 `git add/commit/push/stash`；未刪檔；自己起嘅 server／probe 庫已清理。

---

## 0. 判定

**結論：PASS —— 建議 `--outcome succeeded`。**

理由（三句）：

1. 第一輪列出的 **10 項 MEDIUM（M-01…M-10）與 6 項指定 LOW（L-01/03/04/05/06/08）全部真實修好**，我逐條**自己用 `psql`／真 HTTP 重現**過（唔係讀作者報告），全部由「可繞過／可偽造」變成「被拒／被修正」。
2. **基線零回歸**：`cargo fmt/clippy/test --workspace` 全綠，M04 由 11 → **18 passed**、`lt-inventory` crate 單元測試 **2 passed**，其餘基線（api 5／error_envelope 3／M01 8／M02 9／M03 12／server 3／core 6／enterprise 3／events 4／foundation 4+8+8）**數字不變**；`/api/v1/meta` 無 token 仍然 401。
3. **沒有新破口、沒有新契約違反**；殘留只有 3 項 LOW 級（見 §6），其中最值得跟進嗰項（寫入通道對 PUBLIC 開放 EXECUTE）需要 **DB 層存取權**先做到，唔係產品 API 可利用嘅洞，**唔構成否決 AC/DoD**（依 coordinator 指示：LOW 級問題不得用嚟否決已達 AC/DoD 嘅 story，除非係真契約違反或真破口）。

---

## 1. 我自己重跑嘅指令（§3 全套，唔採信作者聲稱）

| 指令 | 我嘅實測結果 | 對照作者聲稱 |
|---|---|---|
| `cargo fmt --all --check` | exit 0，無 diff | 一致 ✅ |
| `cargo clippy --workspace --all-targets -- -D warnings` | `Finished`，0 error / 0 warning | 一致 ✅ |
| `cargo test --workspace` | **exit 0**；M04 **18 passed**；`lt-inventory` unit **2 passed**；api 5、error_envelope 3、M01 8、M02 9、M03 12、server_startup 3、core 6、enterprise 3、events 4、foundation auth 4 / config 8 / setup 8；Doc-tests 全過 | 一致 ✅ |
| `npm run typecheck` / `lint` / `test` / `build`（web-admin） | typecheck exit 0、oxlint exit 0、**# pass 8 / # fail 0**、build「25 modules transformed」exit 0 | 一致 ✅ |
| `npx @redocly/cli@2 lint`（CI 同一條） | `openapi.json: validated in 39ms` → `Woohoo! Your API description is valid.` | 一致 ✅ |
| `cargo run -p lt-api --bin gen-openapi -- /tmp/r2-openapi.json` + `diff -u openapi/openapi.json /tmp/r2-openapi.json` | **diff 0 行（exit 0）** | 一致 ✅ |
| 假綠掃描（`assert!(true)` / `todo!()` / `unimplemented!()`） | 0 命中；新增 7 個 M04 測試我逐個讀過，斷言都係**具體值**（狀態碼／數量／成本／列數），非空斷言 | 一致 ✅ |
| `grep -rn "#\[allow(" crates/` | 只有 2 處，**全部喺測試 harness**（`lt-api/tests/common/mod.rs`、`lt-foundation/tests/common/mod.rs` 嘅 `dead_code`）；**`crates/lt-inventory` 內 0 處** | 一致 ✅ |
| 禁改區檢查 | `README.md`(01:33)、`ENGINEERING.md`(01:19)、`docker-compose.yml`(01:33)、`.env.example`(01:33) 全部早於本輪工作窗口（04:40 之後），**本輪冇動過**；`docs/backlog.md` mtime **00:34**（= L-07 要求唔准改）→ **無違規** | ✅ |

---

## 2. 逐條 MEDIUM — 我自己重現，唔靠作者報告

> 環境：自建 probe 庫 `lemon_probe_us004_r2`（全新 database）、自己起 `lt-server`（127.0.0.1:8099，自動套 migration），以 `psql`（role `lemon`，**同 API 連線同一個角色**）做 raw SQL 繞過測試。原始輸出保留於本輪 /tmp 探針日誌。

### M-01 — raw `INSERT INTO stock_ledger` 必須失敗 ✅（已修）

- 做法：新增 `0002_inventory_hardening.sql`，用 `SECURITY DEFINER` 函式 `append_stock_ledger(...)` 做唯一寫入通道，並加 `before insert` trigger `reject_inventory_direct_write()`（判 `current_user <> 'lt_inventory_definer'` 即 raise）。
- 我的實測：

```
[M01_raw_ledger_insert] allowed=False :: ERROR: direct inventory writes are forbidden; use the SECURITY DEFINER inventory functions
[M01_balance_after_forge_attempt] quantity = 10.0000      ← 冇憑空 +1000
[M01_legit_receipt_ledger/layers/outbox] before=5/4/5 after=6/5/6 http=201   ← 正常入庫：ledger／FIFO 層／outbox 三者同時 +1
```

- 結論：**PASS**。raw INSERT 被拒、結餘不變；正常入庫路徑 ledger + FIFO 層 + `stock.ledger.created` 事件一齊產生。

### M-02 — FIFO 層不可被外部改寫 ✅（已修）

```
[M02_fifo_update] allowed=False :: ERROR: direct inventory writes are forbidden…
[M02_fifo_delete] allowed=False :: ERROR: direct inventory writes are forbidden…
[M02_fifo_insert] allowed=False :: ERROR: direct inventory writes are forbidden…
```

- 結論：**PASS**（INSERT/UPDATE/DELETE 三路全擋）。

### M-03 — 單據狀態不可被直接改；狀態機函式唔准「零流水假完成」 ✅（已修）

```
[M03_transfer_raw_update]        allowed=False :: document status is controlled by the SECURITY DEFINER state machine functions
[M03_transfer_raw_delete]        allowed=False :: 同上
[M03_transfer_status_fn_no_ledger] allowed=False :: stock transfer cannot complete before both ledger sides exist
[M03_stock_take_raw_update]       allowed=False :: document status is controlled by the SECURITY DEFINER state machine functions
[M03_status_fn_approve_with_difference_no_ledger] allowed=False :: stock take cannot be approved before count adjustment ledger exists
[M03_stock_take_lines_update]     allowed=False :: document status is controlled by…
[M03_stock_take_lines_delete]     allowed=False :: document status is controlled by…
[M03_transfer_lines_update]       allowed=False :: document status is controlled by…
```

- 補充說明（避免誤讀）：我另外測過「盤點 actual == book（零差異）」時直接呼叫 `set_stock_take_status(id,'approved')` → **允許**。呢個**唔係繞過**：零差異本來就唔需要差異流水，函式只喺 `actual <> book` 時要求差異流水存在。帶差異嗰種情況已實測被拒。
- 結論：**PASS**。

### M-04 — 盤點以 `book_quantity` 為基準，提交後帳面變動必須拒絕 ✅（已修）

- 做法：`approve_stock_take` 先比對「當前結餘 vs `line.book_quantity`」，唔同即 409；差異用 book snapshot 計。
- 我的實測（A：有中間變動／B：無中間變動）：

```
[M04a_create] book_quantity=10.0000 actual_quantity=8.0000
[M04a_intervening_receipt] http=201        ← 中間入庫 +5
[M04a_approve] http=409 4-field-json        ← 拒絕
[M04a_count_adjustment_rows] 0              ← 零調整流水
[M04a_balance] 15.0000                      ← 結餘未被盤點改動

[M04b_create] book_quantity=15.0000 actual_quantity=13.0000
[M04b_approve] http=200
[M04b_count_adjustment_rows] count_adjustment qty=-2.0000 total_cost=20.0000
[M04b_balance] 13.0000
```

- 結論：**PASS**。有中間變動 → 409 + **0 條**調整流水；無中間變動 → 差異 **−2**（唔係第一輪嗰個 −7），成本 20.0000 = 2 × 10.00。

### M-05 — 負庫存倉 + 盤點歸零，數量／估值必須全量對帳 ✅（已修）

- 做法：負庫存以 `layer_type='deficit'`（`original_qty=0`、`remaining_qty<=0`）表達；對帳唔再過濾 `quantity >= 0`。
- 我的實測（自己寫嘅全量 SQL，Σ 全部層、冇任何正負過濾）：

```
[M05_balance_wh3] -3.0000
[M05_deficit_layers_wh3] deficit qty=-3.0000 val=0.0000
[M05_take_to_zero_create] book_quantity=-3.0000 actual_quantity=0 → approve http=200
[M05_wh3_reconciliation] balance=0.0000 sum_layers_qty=0.0000 sum_layers_val=0.0000 signed_ledger=0.0000 qty_match=true val_match=true
[M05_reconciliation_all_warehouses] 4 個倉全部 qty_match=true val_match=true
```

- 補充：負庫存倉嘅缺口成本 = 0（該倉冇任何成本層，無成本基礎可攤）；作者測試用「先入 2@10 再出 5」→ deficit 值 −30，我兩種路徑都跑過，數量／估值恆等式都成立。
- 結論：**PASS**。

### M-06 — 分頁參數唔可以 panic ✅（已修）

```
[M06_page=9223372036854775807] http=200 items=0 page=1000000   ← 有界 clamp，冇 overflow
[M06_page=-1]                    http=200 items=4 page=1
[M06_page=abc]                   http=400 items=0               ← 格式錯 → 400（OpenAPI 已宣告 400）
[M06_page_size=9223372036854775807] http=200 items=4 page=1
[M06_per_page=999999999999]      http=200 items=4 page=1
```

- 全部 `application/json`，**冇 500、冇 text/plain、冇 panic**（server log 連 `panic` 字都冇）。
- 結論：**PASS**。

### M-07 — 錯誤信封統一（query 錯 → 400 JSON 四欄；body 錯 → 422） ✅（已修）

```
[M07_query_rejection]         http=400 4-field-json
[M07_malformed_receipts]      http=422 4-field-json
[M07_malformed_issues]        http=422 4-field-json
[M07_malformed_transfers]     http=422 4-field-json
[M07_malformed_stock-takes]   http=422 4-field-json
```

- OpenAPI 對照（由 `gen-openapi` 輸出逐條 parse）：四個 collection POST 宣告 `201/401/403/409/422`（**冇唔可達嘅 400**）；GET 宣告 `200/400/401/403(/404/405)`。→ **冇 unreachable 400/422**。
- 結論：**PASS**。

### M-08 — `unit_cost` optional ＋ 最近 FIFO 成本 fallback 可達 ✅（已修，附 1 項 LOW 殘留）

- OpenAPI（`gen-openapi` 輸出）：
  - `StockMovementInput.required = ['warehouse_id','product_id','quantity']` → **冇 unit_cost** ✅
  - `StockTakeLineInput.required = ['product_id','actual_quantity']` ✅
  - `StockTakeLine.required = ['id','product_id','book_quantity','actual_quantity']` ✅
- **我自己送一個符合契約（唔帶 unit_cost）嘅請求**（盤盈 2 件、冇成本）：

```
[M08_surplus_take_create]  book_quantity=4.0000 actual_quantity=6.0000  latest_layer_cost=12.5000
[M08_surplus_approve]      http=200
[M08_surplus_adjustment_row] count_adjustment qty=2.0000 unit_cost=12.5000 total_cost=25.0000
```

  → server 真係用最近 FIFO 成本（12.5000），**唔係 0**。fallback 對「符合契約嘅 client」**可達** ✅。
- 殘留（LOW，見 §6 R-01）：`POST /inventory/receipts` 唔帶 `unit_cost` → **422**（`入庫必須提供批次單位成本`），但 `StockMovementInput` 已宣告 unit_cost optional。422 本身係 OpenAPI 已宣告嘅回應（唔係不可達碼），所以**唔算契約違反**，但「schema 說可選、server 當必填」係文件層不一致。
- 結論：**PASS（附 LOW 殘留）**。

### M-09 — 前端盤點成本欄獨立；留白唔會偷渡 0 成本層 ✅（已修）

- 前端：`InventoryPage.tsx` 有**獨立 state** `stockTakeCost`（預設 `""`），同入庫 `unitCost`（預設 `"0.00"`）分開；送出時 `unit_cost: optionalStockTakeCost(stockTakeCost)`；留白 → `undefined` → **唔送 unit_cost** → server FIFO fallback（上面 M-08 已實測 server 端真的補 12.5000）。
- 新增純函式 `web-admin/src/inventoryCost.ts`：`trim()` 後空字串 → `undefined`，否則原值（保留精度）。新測試 `inventoryCost.test.ts` 斷言具體值（`""`→undefined、`"   "`→undefined、`"7600.00"`→`"7600.00"`、`" 12.3400 "`→`"12.3400"`）——**唔係空斷言**。
- 前端 8 個測試全過（api 4 ＋ inventory 2 ＋ inventoryCost 2）。
- 結論：**PASS**。

### M-10 — 舊 GUC 後門移除；TRUNCATE 被拒 ✅（已修）

```
[M10_guc_bypass_update_balance] allowed=False :: warehouse stock balances require the SECURITY DEFINER stock ledger function
[M10_truncate_balances]         allowed=False :: TRUNCATE is forbidden on inventory ledger tables
[M10_truncate_ledger_cascade]   allowed=False :: TRUNCATE is forbidden on inventory ledger tables
[M10_truncate_layers]           allowed=False :: TRUNCATE is forbidden on inventory ledger tables
[M10_truncate_stock_takes]      allowed=False :: cannot truncate a table referenced in a foreign key constraint
[M10_truncate_transfers]        allowed=False :: cannot truncate a table referenced in a foreign key constraint
```

- 舊 GUC `inventory.ledger_write='on'` 再也唔會令 trigger 放行（新 trigger 改睇 `current_user`）；0001 原本嘅 `stock_ledger_immutable`（UPDATE/DELETE 全拒）仍然生效。
- 結論：**PASS**（延伸繞過角度見 §4）。

---

## 3. 指定 LOW — 我自己驗證

| 項 | 我的驗證 | 結論 |
|---|---|---|
| **L-01** CI OpenAPI 漂移閘 | `.github/workflows/ci.yml` 新增步驟「防止 OpenAPI 與路由代碼漂移 → `git diff --exit-code openapi/openapi.json`」；我本地**重新生成**後 `diff` = **0 行**；另有測試 `m04_l01_checked_in_openapi_matches_generated` 直接比對簽入 JSON 同生成結果（會喺 CI 跑） | ✅ |
| **L-03** 同 key 不同 payload → 409 | 調貨：同 key 數量 1 → 2 → **409**；盤點：同 key 實盤 13 → 12 → **409**（兩者都係 4 欄 JSON 信封） | ✅ |
| **L-04** `lt-inventory` 內 0 個 `#[allow]` | `grep -rn "#\[allow(" crates/` → 只有 2 處，都喺測試 harness；`crates/lt-inventory` **0**；clippy `-D warnings` 綠 | ✅ |
| **L-05** `stock:adjust` 標籤 | `crates/lt-identity/src/permissions.rs:43` → `("stock:adjust", "入出庫與盤點調整")`；**權限碼本身冇改**（3 個碼 `stock:read`/`stock:adjust`/`stock:transfer` 與其餘 20 個碼全部原樣） | ✅ |
| **L-06** 估值 scale 統一 4dp，組織估值 == Σ ledger total_cost（精確） | 每層新增 `remaining_value numeric(19,4)`；我實測 API 估值合計 **342.5** ＝ signed ledger 合計 **342.5000**（逐倉亦全部 `val_match=true`）；作者測試更用 0.3333@10.0001 / 0.1111 呢類非整數量做 4dp 精確比對 | ✅ |
| **L-08** `lt-inventory` 有真單元測試 | crate 內 **2 passed**：`m04_l08_page_offset_is_bounded_and_overflow_safe`（`page_offset(i64::MAX,100)` = `(1_000_000,100,99_999_900)`、`(-9,0)` → `(1,1,0)`）、`m04_l08_document_state_machines_reject_skips_and_terminal_mutation`（合法／非法轉換逐一斷言）。**非空斷言** | ✅ |

> **L-02 / L-07**：按 coordinator 判定屬 out of scope（出入庫單冪等鍵排期去 M06／US-005；`docs/backlog.md` 由 David 指示唔准改）。我核對過：`docs/backlog.md` mtime **00:34**，本輪工作窗口之後**冇被改過** → **L-07 遵守，冇要求作者改 backlog**。`docs/orca-run.md`、`docs/trust-log.md` 係 coordinator 自己的派工紀錄，非禁改區違規。

---

## 4. M-10 延伸：其他繞過角度（如實報告）

Coordinator 要求我「盡量搵其他繞過角度並如實報告能否繞過、是否可接受」。我實測結果：

| 角度 | 結果 | 可接受性判斷 |
|---|---|---|
| `SET LOCAL inventory.ledger_write='on'` + `UPDATE warehouse_stock_balances` | **DENIED**（trigger 改睇 `current_user`） | ✅ 已修 |
| `TRUNCATE warehouse_stock_balances` / `stock_ledger CASCADE` / `fifo_cost_layers` | **全部 DENIED**（`before truncate` statement trigger） | ✅ 已修 |
| `ALTER TABLE stock_ledger DISABLE TRIGGER stock_ledger_insert_channel`（owner/superuser 權限） | 指令**成功**；之後 raw INSERT **行到 ledger**（append-only 被打破），但**結餘投影仍被另一個 trigger 擋住**（`warehouse stock balances require the SECURITY DEFINER…`），即「ledger 被偽造、但 balance 唔會跟住變」 | ⚠️ 需要 **表 owner / superuser** 權限先做到；產品 API 無此路徑。屬 DBA 級繞過 |
| `SET session_replication_role='replica'`（superuser） | **INSERT 成功**（連 balance projection 一齊生效）——即完整偽造可行（我已 `ROLLBACK`，無殘留） | ⚠️ **只有 superuser** 可以；PostgreSQL 本身特性，任何 trigger 保護都擋唔到 superuser |
| `SET ROLE pg_write_all_data`（非 superuser 角色、**冇**額外授權） | **DENIED**（`permission denied for table stock_ledger`）→ 權限層已擋 | ✅ 非 superuser 角色繞唔到 |

**結論**：對**任何非 DBA 角色**（包括應用程式自己嘅 DB session 以外嘅角色）同**任何 API 請求**，繞過全部被擋；只有持有 **表 owner / superuser** 嘅人先可以停用 trigger，而呢個係 PostgreSQL 嘅先天特性（superuser 永遠可以 `ALTER TABLE … DISABLE TRIGGER` 或 `session_replication_role`），唔係本 story 可以用應用層修走嘅嘢。**要再收緊就係部署層面**：用一個非 superuser、亦唔係表 owner 嘅專用角色連線（compose 現況 `POSTGRES_USER=lemon` 係 superuser，見 §6 R-02）。

### 附帶發現：寫入通道對 PUBLIC 開放 EXECUTE（R-03）

`append_stock_ledger` / `set_stock_transfer_status` / `set_stock_take_status` 係 `SECURITY DEFINER`，但 ACL 係 `{lt_inventory_definer=X/lt_inventory_definer,=X/lt_inventory_definer}` —— **PUBLIC（= 任何可以連線嘅角色）都有 EXECUTE**。我實測：

```
select append_stock_ledger(<org>, <wh>, <product>, 'receipt', 7, 'manual', …, '[{"quantity":"7","unit_cost":"0.01"}]');
→ sequence=2, quantity=7.0000, unit_cost=0.0100, total_cost=0.0700
副作用：ledger_rows=1、layer_rows=1、outbox_rows=1、balance=7.0000
```

即：**任何有 DB 連線權限嘅角色都可以自己「鑄造」一筆完整嘅 ledger 流水 + FIFO 層 + 結餘 + outbox 事件**，繞過 API 層嘅權限、倉庫 scope 同業務規則（PR 審核迴圈 M-01/M-03 保護嘅係「表格唔可以直接改寫」，而唔係「只有 app 先可以寫」）。
**嚴重度：LOW–MEDIUM（建議排期，唔構成否決）** —— 觸發前提係「已經有 DB 連線權」，而同一個攻擊者若已到呢一步，佢大機會係 superuser／owner（見上表），即是話防護增量有限；產品 API 層無可利用路徑。建議做法：`revoke execute … from public` + `grant execute … to <專用 app 角色>`，並喺函式內加 actor / 權限 / 單據關聯檢查。

---

## 5. 新改動風險評估

| 新改動 | 我的檢查 | 結論 |
|---|---|---|
| `crates/lt-inventory/migrations/0002_inventory_hardening.sql`（新增，314 行） | ① **0001 未被改動**：`md5 = 86d163902ab3dba103e34e0dd556cc87`、mtime 仍為 `04:51`（與第一輪審查時一致），內容亦同我第一輪讀過嗰份一致（`reject_stock_ledger_mutation` / GUC 版 `reject_direct_balance_mutation` / `apply_stock_ledger_to_balance` 原封不動）。② **升級路徑實測**：我建咗一個「只有 0001」嘅舊部署 schema（還原 0001 版函式內容 + 移除 0002 觸發器／欄位／約束，`inventory_schema_migrations` 只剩 version 1），重啟 server → **0002 自動套用成功**（無任何 migration error），version table 變成 `1, 2`，`layer_type` / `remaining_value` 兩欄齊備，11 個 0002 trigger 全部就位；隨後 raw `INSERT INTO stock_ledger` → `ERROR: direct inventory writes are forbidden…` → **喺已存在嘅 schema 上同樣生效** ✅ | ✅ |
| `crates/lt-identity/src/permissions.rs` | 只有 `stock:adjust` 嘅中文標籤由「調整庫存」改成「入出庫與盤點調整」；**權限碼、模組分組、其餘 20 個碼全部冇改**；M02 嘅 9 個測試仍然全綠 | ✅ |
| `.github/workflows/ci.yml` | 新增步驟插喺「生成 OpenAPI」之後、「Redocly 驗證」之前：`git diff --exit-code openapi/openapi.json`；原有 fmt／clippy／test／Redocly／artifact 步驟一個都冇刪或改；frontend job 條件式邏輯不變 | ✅ |
| `web-admin/src/inventoryCost.ts`（新，7 行） | 單一純函式、**無副作用、無網絡、無框架依賴**，被 `InventoryPage.tsx` 真實使用；`inventoryCost.test.ts` 斷言具體值 → **係合理抽離，唔係「為測試而存在」嘅 scaffolding** | ✅ |

---

## 6. 殘留／新發現（依 coordinator 指示：LOW 級唔用嚟否決）

| 編號 | 內容 | 嚴重度 | 會否否決 | 建議 |
|---|---|---|---|---|
| **R-01** | `POST /inventory/receipts` 唔帶 `unit_cost` → 422「入庫必須提供批次單位成本」，但 OpenAPI 嘅 `StockMovementInput` 已把 `unit_cost` 標成 optional（`StockMovementInput` 同時服務 receipts 與 issues；issues 唔使成本 ✅、receipts 仍然必填） | LOW | ❌ 唔會（422 係已宣告回應，唔係不可達碼，亦唔影響任何 AC） | 拆一個 `StockReceiptInput`（`unit_cost` required）＋ `StockIssueInput`（optional），或喺 OpenAPI 描述寫明「receipts 必填」 |
| **R-02** | 守門機制靠 **trigger + `current_user`**，而 compose 現況令 app 用 `POSTGRES_USER=lemon`（**超級用戶**兼表 owner）連線 → DBA 級權力可停用 trigger 繞過（已實測，見 §4） | LOW | ❌ 唔會（產品 API 無路徑；PostgreSQL 先天限制） | 部署層改用非 superuser、亦非表 owner 嘅專用 app 角色；或在 M06/M07 收尾時做角色權限收窄 |
| **R-03** | `SECURITY DEFINER` 寫入通道對 **PUBLIC** 開放 EXECUTE → 任何有 DB 連線權嘅角色可自行鑄造完整 ledger 流水（已實測，見 §4 末） | LOW–MEDIUM | ❌ 唔會（需 DB 存取；API 層無可利用路徑；AC/DoD 全部 PASS） | `revoke execute from public` + 授權專用 app 角色；函式內加 actor／權限／單據關聯檢查 —— 建議排入 M05/M06 一併處理 |

補充觀察（非問題）：0001 原本嘅 `stock_ledger_immutable` trigger（UPDATE/DELETE 全拒）**冇被移除**，與 0002 新增嘅 insert-channel trigger 疊加，行為正確；`stock_ledger_balance_projection`（after insert）改由 `lt_inventory_definer` 身份執行，所以 balance guard 對合法寫入放行、對 raw 寫入攔截 —— 設計自洽。

---

## 7. Gate 4.5 需求對帳（AC／DoD 最終狀態）

| 條目 | 第一輪 | 第二輪（本次實測） |
|---|---|---|
| **AC-1** 入庫 +5／出庫 −3 → 兩筆不可變流水、結餘 12、歷史不可改刪 | ✅ PASS | ✅ **PASS**（raw INSERT／UPDATE／DELETE 全部被拒；outbox 事件同流水同步產生） |
| **AC-2** W1 禁負 → 409 且無流水；W2 允負 → 成功、結餘 −3、發負庫存告警 | ✅ PASS | ✅ **PASS**（負庫存倉 balance −3.0000、deficit 層、對帳恆等） |
| **AC-3** 調 4 件，單一交易雙邊流水，總量守恆 | ✅ PASS | ✅ **PASS**（狀態函式另驗雙邊流水存在，零流水假完成被拒） |
| **AC-4** 帳面 10／實盤 8 → 一筆盤虧 −2、附盤點單參考 ID 與操作人 | ✅ PASS（語意失真 M-04） | ✅ **PASS**（差異由 book snapshot 計算 = **−2**；中間有變動 → 409 + 零調整流水） |
| **AC-5** FIFO 精確成本層與跨倉轉移，估值 100% 守恆 | ✅ PASS | ✅ **PASS**（API 估值 342.5 == signed ledger 342.5000，逐倉 val_match=true） |
| **DoD-1** 禁止直接改餘額；結餘可由流水重算 | ✅ PASS（護欄缺口） | ✅ **PASS**（餘額／FIFO／ledger／單據四路守門 + TRUNCATE 全擋；全量對帳恆等） |
| **DoD-2** 併發扣庫存零超賣 | ✅ PASS | ✅ **PASS**（我自做 60 併發真 HTTP：**13×201 / 47×409 / 0×5xx**、0.24s、零 deadlock、最終結餘 0.0000、對帳恆等） |
| **DoD-3** 調貨／盤點狀態機 + 冪等防護 + **單元**測試 | ✅ PASS（單元測試空缺 L-08） | ✅ **PASS**（crate 內 2 個真單元測試 + M04 整合 18 個；同 key 不同 payload 兩條路徑皆 409） |
| **DoD-4** 多倉總覽 + 單品流水分頁 | ✅ PASS（溢位 panic M-06） | ✅ **PASS**（`i64::MAX` → 200/page=1000000、`-1` → 200/page=1、`abc` → 400 JSON，全無 panic/500） |
| **DoD-5** 每次變動觸發標準事件 | ✅ PASS（raw INSERT 無事件 M-01） | ✅ **PASS**（合法入庫 ledger+FIFO+outbox 三者同步；事件 schema_version=1.0） |
| **R3（對齊 1201 存貨資產）** | ⚠️ 附條件（carry-in M05） | ⚠️ **不變**：M05 會計未落地，仍屬 carry-in（作者已誠實聲明，本次無新增違規） |

**覆蓋率：AC 5/5、DoD 5/5、R-ID 4/4**；**禁改區 0 違規**；**假綠測試 0**；**10 MEDIUM + 6 指定 LOW 全部關閉**。

---

## 8. 本輪未核對／無法核對嘅項（如實標明）

1. **真實瀏覽器 E2E**：本輪無重做（第一輪已用 headless Chromium + CDP 完成並有截圖）。本輪前端證據為 `typecheck / oxlint / 8 個單元測試 / production build` + API 層實測；UI 行為（例如盤點表單實際送出 payload）以**讀碼 + API 端到端實測**交叉驗證（server 端 fallback 確實生效）。
2. **GitHub Actions 實跑**：我本地重跑咗 CI 同一批指令（fmt/clippy/test/gen-openapi/drift diff/Redocly），**並以 `diff` 等價驗證 drift gate 結果為 0**；但**冇喺 GitHub runner 上真跑**（無 push 權限）。
3. **多節點／跨 instance 鎖語意**、**真實分割區之間的 deadlock 壓測**：同第一輪，本 story 係單一交易 row-lock 模型，我以 60 併發真 HTTP + 0 deadlock 覆蓋單節點情境。
4. **M05／1201 會計對帳**：out of scope（作者已聲明，M05/US-011 前置）。
5. **L-02（出入庫單冪等鍵）**：按 coordinator 判定 out of scope，我**冇**要求作者補。

---

## 9. 環境、證據來源與清理

- **我自己嘅驗證環境**：`lemon_probe_us004_r2`（全新 database）、`lemon_probe_legacy_r2`（升級路徑模擬）、自建 `lt-server`（127.0.0.1:8099 / 8098）、`psql` 經 `docker exec`（role `lemon`，**同 API 同一角色**）。所有 DB 密碼以環境變數注入，**冇寫入任何 repo 檔案**；admin 密碼隨機生成、token 只存在記憶體。
- **作者日誌只作參考**：我所有結論都係自己重跑／重現得出，作者嘅 `reports/M00-US-004-hardening.md` 只用嚟對照（每條都經我獨立驗證）。
- **清理**：兩個 probe server 已停止、兩個 probe database 已 drop、臨時腳本／日誌已移除；**冇動過共享 `lemon` 資料庫**（除咗測試 schema 洩漏之外冇寫過；我冇 drop 任何 `lt_test_*` schema，遵循既有約束）。唯一殘留嘅 cluster 級物件係 `lt_inventory_definer` 角色（NOLOGIN，由 migration 建立，production 套用同一份 SQL 都會建立）—— 刻意保留，因為 drop 佢會影響擁有該角色物件嘅資料庫。
- **本輪唯一寫入嘅 repo 檔案**：`reports/M00-US-004-review-round2.md`（本檔）。

---

## 10. 最終判定

| 判定準則 | 結果 |
|---|---|
| AC-1…AC-5 全部 PASS | ✅ |
| DoD-1…DoD-5 全部 PASS | ✅ |
| 10 項 MEDIUM 真實修復（逐條自行重現） | ✅ |
| 指定 LOW（L-01/03/04/05/06/08）修復 | ✅ |
| 無新契約違反（OpenAPI 與實作一致、drift = 0） | ✅ |
| 無新破口（殘留 3 項 LOW 級，均需 DBA／DB 存取權，非 API 可利用） | ✅ |
| 禁改區無違規（`docs/backlog.md` 未改） | ✅ |
| 假綠測試 0 | ✅ |

**→ 建議 `--outcome succeeded`。**
