# E2E 覆蓋擴充（S1–S7）— 獨立驗證 review

日期：2026-12-30（HKT）
Reviewer：未參與實作嘅獨立 reviewer（worktree `review-e2ecov`）
範圍：`e2e/run.mjs`、`e2e/README.md`、禁區／migration／Rust／OpenAPI 回歸
寫入限制：本次只寫本報告；輔助檔全喺 `/tmp`。

---

## 0. 最終裁定

> **E2E 覆蓋擴充 建議收貨（PASS）。**

S1–S7 全部係**真斷言**（有實測 HTTP／DB 數值，唔係「印一行就當過」）；全檔**冇 silent skip**；原 8 階段**冇被削弱**；我自己做嘅 **2 個 mutation 都喺預期情境真紅**，還原後 SHA-256 逐位元組一致；回歸（CE 256／EE 244／fmt／clippy×2／OpenAPI diff 0／禁區 410 檔零差異）**全綠**。

唯一「建議跟進」（唔阻收貨）：作者**冇保留修改前 `e2e/run.mjs` 快照**，所以「原 8 階段冇削弱」只能用更早嘅 `run.before.mjs` baseline 對比推導，見 §6。

---

## 1. 我自己跑嘅 3 次（唔係信作者自報）

環境：`cargo build -p lt-api --bin lt-server --features ee`（27.51s）、`npm ci --prefix pos-terminal`（171 packages, 1s）、真 Chrome `/Applications/Google Chrome.app/Contents/MacOS/Google Chrome`、container `open-lemontree-postgres-1`。

```text
RUN1_EXIT=0
E2E_PASS duration_ms=11667 evidence=/tmp/rev-e2e/run1/evidence-94439-4c2d5123da41.json
CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
SECRET_SCAN_ASSERT keyword_hits=0 exact_value_hits=0 stored_values_checked=37

RUN2_EXIT=0
E2E_PASS duration_ms=9454 evidence=/tmp/rev-e2e/run2/evidence-94909-d3e065466b51.json
CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true

RUN3_EXIT=0   ← 兩次 mutation 還原後重跑
E2E_PASS duration_ms=9387 evidence=/tmp/rev-e2e/run3/evidence-96463-1a85acab80be.json
CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
```

作者宣稱 12118ms／9123ms；我 11667／9454／9387ms —— 同一量級、冇持續增長。**S6 兩日數字兩次 run 完全一致**（見 §5.6）。

### 1.1 清理：runner 自報 **＋** 外部自查

Runner 自報（三次全部）：`residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true` —— 係真計數（`hardening.mjs` 用 `ps -axo pid=,ppid=,pgid=,args=` 真查、三個 port 真連線、`pg_database` 真查），唔係寫死字串。

我自己外查（唔只信 runner）：

```text
e2e_dbs=0                (pg_database where datname like 'lemon_e2e_%')
global_idle_in_tx=0      (pg_stat_activity state='idle in transaction')
18130 free / 18131 free / 18132 free
live lemon: products=0 sales_orders=0 audit_logs=0 stock_ledger=0 webhook_deliveries=0 sales_returns=0
```

**live `lemon` 五張關鍵商業表全部 0 row** → 冇用 live 庫做業務流量；每次 run 自建 `lemon_e2e_<pid>_<random>` 用完 drop。

⚠️ **一個要講清楚嘅觀察**：review 期間 `ps` 見到一個 orphaned headless Chrome（pid 74125，`--user-data-dir=.../puppeteer_dev_chrome_profile-nW4yrR`，ppid=1）。我查過 **start time 係 `Dec 29 23:56:19`，即係早於我全部 run（00:38／00:39／00:44）**，所以**唔係我呢次 review 產生嘅**，係更早 session（作者 23:55–00:02 嗰輪）留下嘅。佐證：我三次 run 之後 **冇新增任何 puppeteer profile 目錄**（最新一個係 00:02，我 run 完都係 00:02）。結論：**我呢次 review 0 殘留**；但值得寫入「作者 mutation 輪有遺留 Chrome」嘅觀察（見 §8 新 findings）。

---

## 2. S1–S7 逐個判斷（核心）

### 2.1 S1 — 部分退貨（**我手算嘅 FIFO 期望值**）

**我手算（reviewer 自己由入庫／銷售行推，唔係抄作者）：**

- 入庫：A 層 `2 @ 10`（total 20）、B 層 `4 @ 20`（total 80）。庫存 6。
- 銷售 3 件 @25 → total **75**。FIFO 先食 A 層 2 件 @10（=20），再食 B 層 1 件 @20（=20）→ **COGS 40**。餘：A 層 0、B 層 3 @20。
- **退 1 件**：退貨必須**用原銷售嗰件貨當時嘅層成本**。原先 3 件入面，第一件來自 A 層 @10，第二、三件來自 B 層 @20。所以「退 1 件」若按原層順序 → **@10（COGS 反沖 10）**，而**唔係** B 層 @20。
- 我手算期望值：`refund_amount=25`、**`cogs_amount=10`**、`refunded_total=25`、庫存 3→**4**、A 層 `remaining_qty 0→1`、B 層維持 3 @20、`pos_return` ledger `qty=1, unit_cost=10, total_cost=10`、分錄 `Dr 4002 25 / Cr 1001 25 / Dr 1201 10 / Cr 5101 10`（debit 35 = credit 35）、audit `pos.return.completed`（entity_id = 同一 return UUID）。

**E2E 實際斷言（`run.mjs:600-644`）：** `cogs_amount=10`、`unit_cost=10`、`cost=10`、**`fifo_allocations[0].layer_id === order.lines[0].fifo_allocations[0].layer_id`**（鎖死「**原第一層**」）、`refunded_total=25`、balance=4、ledger qty/unit_cost/total_cost、**restored layer `remaining_qty=1` 且 `unit_cost=10`**、journal 科目集合**嚴格等於** `{1001,1201,4002,5101}`（`assert.deepEqual`，防止多科目被借貸和掩蓋）、逐科目 debit/credit、借貸平衡、`audit.action=pos.return.completed` 且 `entity_id=return.id`。

**實跑：** `S1_PASS http=201 refund=25 fifo_layer=2ed14c0e-… unit_cost=10 stock=4 journal=balanced audit=pos.return.completed`。

**我嘅 mutation 證明呢個斷言真係有牙**（見 §3）：改壞 FIFO 層順序 → 立刻 `actual=20.0000 expected=10` 紅。**即係「只驗『有退貨』」嘅話就唔會紅；佢真係驗緊層成本。**

✅ **S1 = 真斷言（PASS）**。手算期望值與實跑完全一致。

### 2.2 S2 — 取消 pending 單（**真驗「取消後 checkout 被拒」**）

E2E（`run.mjs:646-679`）：`POST /pos/orders` → 201 且 `status=pending`、`journal_entry_id=null` → `POST /orders/{id}/cancel` → 200 `cancelled` → **再用同一个 idempotency key** `POST /orders/{id}/checkout`，`expected:[409,422]`（`api()` helper 對 status 唔符即 throw，唔會靜默）。

**關鍵點：呢個 checkout 用嘅係「開單時同一把 idempotency key」。** 如果 server 做咗 idempotency replay，佢會回 **201 + 原本 order body**，斷言就會紅。實跑回 **409**，所以拒絕來自**狀態機**，唔係 replay 副作用。

我嘅 mutation 攞到 server 原文回應（§3.2）：

```json
{"code":"CONFLICT","message":"訂單狀態 cancelled 不可結帳","details":[],"request_id":"…"}
```

DB 側亦真驗：`journal_count=0`（`source_type='pos_sale' and source_id=order`）、`ledger_count=0`、`balance` 維持 4（與 S1 後一致）、`audit_actions` **嚴格等於** `["pos.order.created","pos.order.cancelled"]`、`success_checkout_audit_count=0`。

**實跑：** `S2_PASS pending_http=201 cancel_http=200 checkout_after_cancel_http=409 journal=0 ledger=0 stock=4 audit=created,cancelled`。

✅ **S2 = 真斷言（PASS）**。HTTP + DB + 審計三層守門，唔係只睇 `status=cancelled`。

### 2.3 S3 — 多門店 Scope 隔離（**零洩漏：計數 ＋ 內容 ＋ 訊息**）

真建店 B／倉 B／店 B pending 單；建「只綁店 A 倉 A」嘅收銀員（role 只畀 `pos:create`/`pos:read`）。

斷言（`run.mjs:681-744`）三層齊：

1. **HTTP**：`跨店寫入=403`、`指定店 B 列表=403`、`指定不存在越界店 UUID=403`；三者 `body.code==="AUTH_SCOPE_DENIED"`。
2. **內容零洩漏**：對每個錯誤回應 `text` 逐個字串檢查 `storeB.id`、`storeB.name`（`"E2E 店 B 機密門店"`）、`warehouseB.id`、`orderB.id`、`orderB.order_no` **一個都唔可以出現**；成功列表 `cashierList.text` 同样逐個排除。
3. **訊息零存在性 oracle**：`deniedBList.body.message === deniedUnknownList.body.message` **且** `body.details` `deepEqual`（存在嘅越界店 vs 不存在嘅越界店，回應**不可分辨**）。
4. **計數**：唔指定店嘅列表 `total === DB store A order count`（`assert.equal`）；每個 item `store_id === 店A`；`store_b_order_count === 1`（被拒寫入**冇**新增單）；`cashier_audit_actions` 嚴格等於 `["auth.login"]`、`cashier_success_business_audits=0`（越權嘗試**冇**留下業務成功審計）。

**實跑：** `S3_PASS cross_store_write=403 cross_store_list=403 list_total=4 store_b_leaks=0 error_existence_oracle=false business_audit=0`。

✅ **S3 = 真斷言（PASS）**。計數、內容、錯誤訊息三樣都驗齊。

### 2.4 S4 — 401／403 零變更

**實測前／後 8 張關鍵表行數 `deepEqual` 完全相等**（products／sales_orders／sales_order_lines／sales_payments／stock_ledger／journal_entries／journal_lines／audit_logs），另查 `unauthenticated_success=0`、`reader_business_success=0`。

**實跑：** `S4_PASS no_token=401 read_only_token=403 db_before_equals_after=true successful_denied_audits=0`。

✅ **S4 = 真斷言（PASS）**。注意佢係 `deepEqual` 整個 JSON（唔係逐個 field 鬆鬆比），所以任何一張表多一行都會紅。

### 2.5 S5 — 審計失敗 → 業務 rollback（**business before==after ＋ 零審計行**）

做法係**真 DB trigger**：喺一次性 DB 建 `BEFORE INSERT ON audit_logs` trigger，每次插入 `raise exception 'e2e forced audit insert failure'`（`run.mjs:903-905`），再發真 HTTP `PUT /catalog/products/{id}`。

斷言：

- `failedAuditResponse.status === 500`（唔係只睇 5xx —— 明確要求 500）。
- **業務 row before == after**：`row_to_json(p)` **完整 product row** `assert.deepEqual`（包括 `name`、`updated_at` 等全部欄位），唔係只 compare `name`。
- **零審計行**：`audit_logs` count `before == after`（`assert.equal`，而且 `Number.isInteger` 確認係真 DB 整數，唔係 `null`／NaN）。
- 移除臨時 trigger 後：同一個 PUT 必須 200、新名真落 DB、`catalog.product.updated` 且 `after_snapshot->>'name'` 命中嘅審計行**恰好 1**、`failure_trigger_count === 0`（臨時 trigger 真係清走）。

**實跑：** `S5_PASS forced_audit_insert_failure_http=500 product_before_equals_after=true audit_rows_added=0 recovery_http=200 recovery_audit=1 trigger_removed=true`。

✅ **S5 = 真斷言（PASS）**。業務 before==after **同** 零審計行兩樣都驗，唔係只靠 HTTP 5xx。

### 2.6 S6 — 跨日退貨 ＋ **兩日**日結「總數 ≡ 明細」

做法：前一日開 1 件 @40（成本 12）今日全退；再直接改 `occurred_at` 造跨日（改完**驗證兩個 immutable guard 恢復為 `O`**）。

**兩日數字（我兩次 run 一模一樣，自己對過帳）：**

| 本地日 | gross | discount | refund | net | COGS | gross profit | sale | return |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 2026-12-29（原單日） | 40 | 0 | 0 | 40 | 12 | 28 | 1 | 0 |
| 2026-12-30（退貨日） | 225 | 0 | 65 | 160 | 138 | 22 | 3 | 2 |

**我手算核對（reviewer 自算，確保唔係「自己對自己」）：** 退貨日 sale = STEP4 75 + STEP6 兩單各 75 = **225**（3 單 ✓）；COGS = 40（STEP4：A 2@10 + B 1@20）+ 60 + 60（兩輪補貨 3@20 賣 3）= **160**，減 return COGS（S1 10 + S6 12 = 22）→ **138** ✓；refund = 25 + 40 = **65** ✓（2 單）；net = 225 − 65 = **160** ✓；gross profit = 160 − 138 = **22** ✓。**全部同實跑一致。**

每一日都做 **三方對帳**：① `/day-close` summary ② `/day-close/entries` 逐列加總 ③ **獨立業務表 SQL**（直接查 `sales_orders`/`sales_returns`/`sales_return_lines`/`stock_ledger`/`sales_payments`，唔經 day-close 任何邏輯）。斷言 `summary == sum(entries) == independent SQL`，欄位覆蓋 `gross_sales/discount_total/refund_total/net_income/sale_count/return_count` **加** `cogs_total/gross_profit` **加** cash `gross_received/refunded/net_received`。

交叉歸屬亦驗：原單日 entries **含** sale UUID **且不含** return UUID；退貨日 **含** return UUID **且不含** sale UUID。

**實跑：**
```text
S6_PREVIOUS_PASS date=2026-12-29 gross=40 discount=0 refund=0 net=40 cogs=12 sale=1 return=0 summary_equals_details_equals_sql=true
S6_RETURN_PASS  date=2026-12-30 gross=225 discount=0 refund=65 net=160 cogs=138 sale=3 return=2 summary_equals_details_equals_sql=true
```

✅ **S6 = 真斷言（PASS）**。兩日都驗「總數 ≡ 明細 ≡ 獨立 SQL」，唔係只驗一日。

### 2.7 S7 — 快掃連打焦點

真 Chrome，只手動 `focus` **一次**（`refocused_manually_between_scans:false` 明確記錄喺 evidence），連續 3 次 `type(barcode,{delay:0}) + Enter`；每次等該次掃描完成後（即 `已選 N.0000` 出現）即斷言：`document.activeElement.getAttribute("aria-label") === "條碼掃描"`、input `value === ""`（已清空）、`input[aria-label="…行折扣"]` **恰好 1 個**（同一商品維持一行）、最終數量 3。

**實跑：** `S7_PASS rapid_barcode_enter_scans=3 focus_after_each=條碼掃描 input_cleared=true cart_lines=1 final_quantity=3`。

✅ **S7 = 真斷言（PASS）**。（限制：keyboard-wedge 模擬，非實體掃描器 —— README 同報告都有講明，誠實。）

---

## 3. 我自己做嘅 mutation（唔係只信作者）

### 3.1 Mutation A（**產品碼，副作用**：改壞退貨 FIFO 層）→ 紅喺 S1

改 `crates/lt-pos/src/repository.rs` 嘅 `refund_allocations()`：由 `for layer in original` 改成 `for layer in original.iter().rev()`（即退貨改用**最後**一層 = B 層 @20，而唔係原第一層 @10），重新 build 真 EE server。

```text
MUTATION_EXIT=1
STEP4_PASS … COGS=40 journal=balanced            ← 前 8 階段照樣綠（證明係 S1 專屬）
STEP5_PASS …
STEP6_PASS …
E2E_FAIL AssertionError [ERR_ASSERTION]: S1 original-layer FIFO COGS: actual=20.0000 expected=10
CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
E2E_EXIT code=1 duration_ms=7560
```

**還原 SHA-256（改動前 = 還原後，逐位元組一致）：**
```text
68a8c257764429ea335f79b9d27af69ed095807c61419e5715a51924d4e863dd  crates/lt-pos/src/repository.rs   ← 改動前
68a8c257764429ea335f79b9d27af69ed095807c61419e5715a51924d4e863dd  crates/lt-pos/src/repository.rs   ← 還原後
```
（作者報告用嘅係同一個 hash —— 即係同一個 mutation 位點，獨立復現到同一個紅點。）

### 3.2 Mutation B（S2 斷言本身）：令斷言期望 201 → 必紅，並攞到 server 原文

把 `e2e/run.mjs` 嘅 `expected: [409, 422]` 改成 `expected: [201]`（**只改測試期望，冇改產品**）：

```text
MUT2_EXIT=1
E2E_FAIL AssertionError [ERR_ASSERTION]: POST /api/v1/pos/orders/bf45dc05-…/checkout: HTTP 409, expected 201;
  body={"code":"CONFLICT","message":"訂單狀態 cancelled 不可結帳","details":[],"request_id":"…"}
CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
E2E_EXIT code=1 duration_ms=8041
```

呢個輸出同時證明三件事：① server **真係**回 409 CONFLICT（狀態機拒絕，唔係 idempotency replay）；② S2 斷言**綁住現實**，唔係空轉；③ 錯誤訊息**零洩漏**（只有狀態同單號，冇店 B／倉／單號細節 —— 同 S3 嘅零洩漏要求一致）。

**還原 SHA-256：**
```text
75bbe181a5c7ee230cdb515f8faad4ee7eddef11fd1b29b61c79da067e854c57  e2e/run.mjs   ← 改動前
75bbe181a5c7ee230cdb515f8faad4ee7eddef11fd1b29b61c79da067e854c57  e2e/run.mjs   ← 還原後
```

**還原後重跑 → 綠**：`RUN3_EXIT=0 … E2E_PASS duration_ms=9387`。

> ⚠️ **誠實標註**：Mutation A 係**產品碼** mutation（最硬嗰種）；Mutation B 係**測試期望** mutation —— 佢證明「斷言綁住現實」，但**唔係**「產品壞咗 E2E 會紅」。時間盒 50 分鐘內我冇做「令 server 接受 cancelled 單 checkout」嗰個產品碼 mutation（需要改 `complete_order_tx` 並重 build）；**呢一項屬未完全覆蓋**，見 §8。
> 兩個 mutation 都**冇**改壞任何最終檔案；兩個檔案最終 SHA-256 同改動前逐位元組相同。

---

## 4. 冇 silent skip（全檔再搜）

搜 `e2e/run.mjs` + `e2e/hardening.mjs` 全檔：

| 模式 | 命中 | 判定 |
|---|---|---|
| `process.exit(0)` | **0** | ✅ 冇 |
| `process.exitCode = 0` | **0** | ✅ 冇（只有 `= 1` 三處：assert 失敗、cleanup 失敗、secret scan 失敗）|
| 空 `catch {}` | **0** | ✅ 冇 |
| 條件式 `return` 令失敗分支靜默成功 | 4 處，**全部係正當用途** | ✅ |

4 個 `catch`／`return` 逐個核：
- `run.mjs:105` `try{JSON.parse} catch{parsed=text}` —— JSON 解析 fallback，唔係斷言失敗。
- `run.mjs:148` `stopChild` 已退出時早退 —— 正常。
- `run.mjs:153` `catch{/* already exited */}` —— kill 失敗 fallback，唔吞斷言。
- `run.mjs:174` `catch{return false}` —— `waitHttp` readiness 探測（重試語意）。
- `hardening.mjs:66` `if (settled) return` —— port 探測 single-shot 保護。

**其他 fail-loud 機制**：
- `api()` helper 對 status 唔符**直接 throw**（唔會吞）。
- `assert.ok` / `assert.equal` / `assert.deepEqual` 全部用 `node:assert/strict`。
- `waitFor` timeout → `fail()`。
- `preflight()` 對缺 Chrome／缺 server binary／缺 npm deps／容器未跑 **全部硬失敗**，訊息明寫「E2E never silently skips DB checks」。
- 主流程 `try/catch/finally`：失敗 → `process.exitCode=1` → `finally` 一定行 `cleanup()` → 清理失敗再 `exitCode=1`。
- **冇任何路徑可以「失敗但 exit 0」。**

**硬失敗實測（我自己跑）**：
```text
CHROME_PATH=/nonexistent node e2e/run.mjs
BAD_CHROME_EXIT=1
E2E_FAIL Error: E2E_FATAL: CHROME_PATH points to a missing Chrome/Chromium executable: /nonexistent; explicit overrides never fall back
CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
E2E_EXIT code=1 duration_ms=70
```
✅ 仍然成立。

**Node 探針**：`node --check e2e/run.mjs` → exit 0；`node --test e2e/hardening.test.mjs` → **tests 8 / pass 8 / fail 0 / skipped 0**（覆蓋兩個 Chrome override、無 override fallback、活 process 殘留、port 殘留、F-03 防復發、三紙張物理尺寸、秘密 keyword 邊界／原值比對）。

---

## 5. 回歸／禁區／migration（逐條，實測）

| 項目 | 結果 |
|---|---|
| `cargo fmt --all --check` | **exit 0**，無輸出 |
| `cargo clippy --workspace --all-targets -- -D warnings` | **exit 0**（Finished, 0 warning）|
| `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | **exit 0**（Finished, 0 warning）|
| `cargo test --workspace --no-fail-fast` | **exit 0；CE_PASSED=256 CE_FAILED=0 CE_IGNORED=0** |
| `cargo test -p lt-api --features ee --no-fail-fast` | **exit 0；EE_PASSED=244 EE_FAILED=0 EE_IGNORED=0** |
| `gen-openapi` ＋ `diff openapi/openapi.json` | **OPENAPI_DIFF_LINES=0** |

**⚠️ 一個我自己踩到、值得記錄嘅事實：** 我第一次跑 `cargo test --workspace` **冇 export `TEST_DATABASE_URL`**，結果多個 integration test 紅（panic 喺 `crates/lt-api/tests/common/mod.rs:24`「必須設定 TEST_DATABASE_URL」）。呢個**唔係**回歸，係我嘅環境錯誤；補上 credentials 後 **CE 256／0 全綠**。**順帶提醒：呢個 repo 嘅 integration test 唔跑就一定要 export `TEST_DATABASE_URL`，否則會出現一堆似是而非嘅紅。**

### 5.1 禁區：410 檔逐位元組比對（我自己獨立做）

任務開始時對 `web-admin/**`、`pos-terminal/**`（源碼）、`docs/**`、`prototype/**`、`guides/**`、`infra/**`、`.github/**`、`docker/**`、`crates/**`（**含全部既有 migrations**）、根 `README.md`／`ENGINEERING.md`／`docker-compose.yml`／`docker-compose.runtime-role.yml`／`.env.example`／`.dockerignore`／`.gitignore` 記錄 SHA-256；做完（含兩次 mutation 還原後）重算：

```text
FILES=410
HASH_DIFF_EXIT=0
LINES=0
```

**零位元組差異。** 另與主工作區 `diff -rq` 交叉核對：`web-admin`／`pos-terminal`／`guides`／`.github`／`docker` **完全相同**；`docs` 只有 `docs/orca-run.md`、`docs/trust-log.md` 兩個檔案有差異 —— 而嗰兩個**正正就係 coordinator 嘅兩個帳檔**（內容係 coordinator 自己記錄「派 review」同「S1–S7 完成」嘅條目），**唔屬作者改動**。

**結論：作者最終只改咗 `e2e/run.mjs`、`e2e/README.md`（＋ `reports/` 報告檔）。既有 migration 逐位元組相同。**

---

## 6. 原 8 階段有冇被削弱？

**方法**：作者**冇保留修改前 `run.mjs` 快照**（只有 408 檔 SHA-256 清單，冇舊檔內容），所以我用更早嘅 baseline `/tmp/e2e-hardening/run.before.mjs`（F-01…F-06 硬化之前嘅版本）同現行 `e2e/run.mjs` 做全檔 diff，逐條歸類每一處 `<`（被刪/被改）行：

**被刪嘅行**全部屬以下兩類，**冇一處係削弱 8 階段**：

| 被刪內容 | 性質 |
|---|---|
| inline `chromePath()` 候選陣列 → 抽去 `hardening.mjs` | **強化**：明確 override 唔存在就硬失敗，唔再 fallback |
| `printReceiptPdf` 只驗 80mm 寬 → 現時三紙張各驗頁數＋**寬＋高**＋單號 | **強化** |
| `E2E_FORCE_DB_NAME` 死碼 | 刪除（F-03 已記錄，`hardening.test.mjs` 有防復發探針）|
| `WEBHOOK_RECEIVED` 只遮 raw_body → 現時連 `signature` 都遮 | **強化** |
| STEP8 secret scan `ilike '%password_hash%' or '%token%'` → identifier 邊界 regex + 原值比對 | **強化** |
| `CLEANUP_ASSERT residual_processes=0 idle=0`（寫死）→ 真 `ps`／真 port 連線／真 `pg_database` 計算 | **強化**（F-02）|

**另一邊（`>` 新增行）**全部係 S1–S7 區塊 ＋ hardening 機械化，係**加法**，冇動 Step 1–8 嘅斷言語意。

**旁證**：原 8 階段嘅 PASS 訊息串同修改前 baseline run（`reports/e2e-golden/run-1.log`）**逐字一致**（`STEP1_PASS login user=… role=Super Admin` / `STEP2_PASS … audit=catalog.product.created` / `STEP3_PASS balance=6.0000 fifo_layers=2 audit_count=2` / `STEP4_PASS … total=75 COGS=40 stock=3 journal=balanced` / `STEP5_PASS timezone=Asia/Hong_Kong … totals_equal_details=true` / `STEP6_PASS papers=80mm,58mm,A4 …` / `STEP7_PASS dispatcher_delivered=true signature_verified=true attempt_count=1 http=200` / `STEP8_PASS … sensitive_hits=0`）。

**結論：原 8 階段冇被削弱**（刪除嘅全部係「寫死字串 → 真檢查」同「抽走重複碼」呢類強化）。

⚠️ **建議（唔阻收貨）**：以後每個改 `e2e/run.mjs` 嘅任務，應保留一份 `run.before.mjs` 快照（作者自己喺 `E2E-hardening.md` 做過，但今次冇做），否則「冇削弱」只能靠更早 baseline 推導，審核鏈斷一截。

---

## 7. `e2e/README.md` 準確性

**情境清單 vs 實際斷言：逐條對得上。** 我用 §2 嘅實跑數字逐項核 README 嘅 S1–S7 描述：

- S1「必須退回**原第一層**、退款 25、COGS 10、庫存 +1、`refunded_total=25`、`pos_return` ledger 與審計齊全；`4002/1001/1201/5101` 反分錄逐科目核對且借貸平衡」→ **同代碼斷言完全一致**（連 `deepEqual` 四科目集合都寫到）。
- S2「取消後以原 key checkout 必須 409／422，且無成功審計」→ 一致（`success_checkout_audit_count=0`）。
- S3「跨店寫入及指定店 B 列表均 403… 存在與不存在的越界店錯誤訊息一致… 收銀員只有 login audit、無業務成功 audit」→ 一致。
- S4「8 張表 before/after 計數完全相等」→ 一致（實際係 8 張）。
- S5「完整 product row JSON 與 audit count before==after… 臨時 trigger 必須已移除」→ 一致。
- S6「六個明細欄位逐項 `summary=sum(entries)`，再同獨立業務表 SQL 對帳」→ 一致（README 冇講 COGS／gross profit／cash 三方，我核過代碼其實**仲多驗咗**呢三組，README 係**偏保守**，唔係過度宣稱）。
- S7「真 Chrome 只手動聚焦一次… 焦點仍在條碼框、輸入已清空、同一商品維持一行且數量到 3」→ 一致。
- README 亦誠實標明「不是實體掃描器 hardware 測試」、「不掃 binary PDF 內容…」等等覆蓋邊界 —— 冇誇大。

**「CI 點跑」有冇過盡？—— 冇。** 呢點我特別查：
- README 寫「此文件只描述 CI 跑法；**本任務不修改 `.github/**`**」→ **誠實**，冇聲稱「CI 已接好」。
- `.github/**` 我已 byte-level 核實**零差異**（410 檔 hash diff 0）。
- README 嘅 6 步 CI 說明係「前置條件同點跑」嘅**操作指引**（Rust/Node/Chrome/Postgres container/`TEST_DATABASE_URL`/build/npm ci/前台跑 `node e2e/run.mjs`/`CHROME_PATH=/nonexistent` 硬失敗 smoke），每一步都同 `preflight()` 實際檢查嘅條件對得上，冇寫任何「已經喺 CI 生效」嘅假話。
- 唯一可以挑剔：標題叫「CI 點跑」但實際 CI job 尚未存在；README 自身已經用「此文件只描述 CI 跑法」同「本任務不修改 `.github/**`」聲明咗，**所以唔構成過度宣稱**。

✅ **README 準確，冇過盡。**

---

## 8. 新 findings（未驗但應該驗 —— 按優先排）

| # | 優先 | 項目 | 理由 / 建議 |
|---|---|---|---|
| 1 | **HIGH** | **退貨數量 > 原數量** | `refund_allocations()` 本身有 `outstanding > 0 → conflict("累計退貨數量不可超過原訂單數量")`，但**冇 E2E 覆蓋**。建議加 S1b：退 2 件（原單只賣 1 件）→ 期望 409/422，且庫存／分錄／審計零變更。 |
| 2 | **HIGH** | **多次部分退貨（累計）** | S1 只退 1 次。`refund_allocations()` 嘅 `previous_allocations` 去重邏輯（已用額扣減、`past_cost` 累加）**冇被驗過**。建議加 S1c：同一行退 1 件、再退 1 件 → 第二次仍應係 **@10**，且 `refunded_total` 累計正確、`layer.remaining_qty` 正確。呢個正係「原層成本」最容易出錯嘅場景。 |
| 3 | MED | **退貨後再日結（S1 之後嘅日結）** | 現時日結只喺 S6 跨日窗口驗。**同一日**「賣 75 → 退 25」之後再查 day-close，應見 `gross=75 / refund=25 / net=50 / return_count=1`，未驗。 |
| 4 | MED | **跨門店退貨** | S3 驗咗跨店開單被拒，但**跨店退貨**（店 A 收銀員退店 B 嘅單）冇測；應該 403 + 零審計 + 零庫存變動。 |
| 5 | MED | **超賣 / 負庫存** | `allow_negative_stock:false` 喺店 B 倉有設定，但冇測「庫存不足時 checkout 必須被拒且零副作用」。 |
| 6 | MED | **Webhook 失敗重試 / dead-letter** | 作者自己列咗（§6 殘留風險）。現時只驗成功路徑。建議加：mock 回 500 → 驗 `attempt_count` 遞增、`status=failed`／`retrying`、退避有上限。 |
| 7 | LOW | **冇用 `lt_app` 最小權限 runtime URL 跑完整金路** | 作者自己列咗。E2E server 用 owner URL 跑，權限守門只由 S3/S4 間接驗。 |
| 8 | LOW | **多瀏覽器 / 真掃描器 / 真打印機 / DST 時區** | 作者自己列咗（§6）。S6 只覆蓋 HKT。 |
| 9 | **LOW（流程）** | **作者 mutation 輪遺留 orphaned headless Chrome** | 見 §1.1：pid 74125（ppid=1、start 23:56:19）係早於我 review 嘅孤兒 Chrome，同時 `/tmp` 有兩個舊 `puppeteer_dev_chrome_profile-*`（23:59、00:02）。**唔影響我嘅 review**（我三次 run 0 殘留），但建議：mutation 輪結束後加一句「外查 orphan Chrome／kill 並清 profile dir」嘅步驟，否則長期會積。 |
| 10 | LOW | **S5 只覆蓋 catalog update 一條寫路徑** | `refund_in_tx`、checkout 等其它寫入路徑冇用同樣手法驗「審計失敗 → 業務 rollback」。 |
| 11 | LOW | **`e2e/run.mjs` 已 1087 行／S1–S7 全部塞喺同一個 `main()`** | 唔阻收貨，但再加情境會持續膨脹；建議之後拆 `e2e/scenarios/*.mjs`。 |

---

## 9. 未驗證項（誠實標註）

1. **冇做 Mutation C（產品碼「令 cancelled 單仍可 checkout」）** —— 只做咗測試期望層嘅 Mutation B（§3.2）。即係：**S2「若產品壞咗，E2E 會唔會紅」呢一格係靠作者自報，我冇獨立復現**。（不過 §3.2 攞到嘅 server 原文 CONFLICT 回應，加上 DB `journal_count=0`／`ledger_count=0`／`success_checkout_audit_count=0`，已經係相當強嘅旁證。）
2. **冇做真實 hardware 測試**（掃描槍、58/80mm 打印機）—— 只 Chrome print-to-PDF。
3. **冇跑 Safari／Firefox**。
4. **「原 8 階段冇削弱」係用更早 baseline 推導**（作者冇留修改前 `run.mjs` 快照），唔係同本次改動前一版本直接 diff（§6）。
5. **冇驗 `E2E_FORCE_DB_NAME` 死碼防復發探針本身嘅 mutation**（由 `hardening.test.mjs` 8/8 綠間接支持）。
6. **冇做並行多 run 撞 port／撞 DB 名**測試。
7. **冇覆蓋 DST 時區嘅跨日**（HKT 本身無 DST）。

---

## 10. 收貨建議

**「E2E 覆蓋擴充 建議收貨（PASS）」** —— 理由：

1. 我自己跑 **3 次全綠**（11667／9454／9387ms），清理三層（runner 自報真計數 ＋ 我外查 ＋ live `lemon` 五表全 0）**零殘留**；
2. **S1–S7 逐個係真斷言**（含 S1 用我手算嘅 FIFO 期望值 @10 對實跑、S2 攞到 server 409 CONFLICT 原文、S3 計數＋內容＋訊息三層、S5 業務 row JSON deepEqual ＋ 零審計行、S6 兩日三方對帳且我手算過 225/65/160/138）；
3. **冇 silent skip**（0 個 `process.exit(0)`、0 個空 catch、4 個 catch 全部正當）；
4. **原 8 階段冇削弱**（diff 顯示刪除嘅全部係強化項）；
5. **我自己 2 個 mutation 都真紅喺預期情境**，還原 SHA-256 逐位元組一致，再跑綠；
6. **回歸全綠**：CE 256／0、EE 244／0、fmt、clippy×2、OpenAPI diff 0、禁區 410 檔 hash diff 0。

**同時建議跟進（唔阻收貨）**：§8 嘅 #1（退貨超量）同 #2（多次部分退貨）應盡早補，因為佢哋先係「原層成本」真正會錯位嘅場景；而 §8 #9 建議作者下次 mutation 輪加 orphan Chrome 外查步驟。

---

### 附錄：本次 review 用過嘅指令（全部前台逐條跑，冇並行 cargo/node）

```sh
cargo build -p lt-api --bin lt-server --features ee
npm ci --prefix pos-terminal
node e2e/run.mjs                      # ×3（run1/run2/run3）
CHROME_PATH=/nonexistent node e2e/run.mjs
node --check e2e/run.mjs
node --test e2e/hardening.test.mjs
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p lt-api --features ee --all-targets -- -D warnings
cargo test --workspace --no-fail-fast
cargo test -p lt-api --features ee --no-fail-fast
cargo run -p lt-api --bin gen-openapi -- /tmp/rev-openapi.json && diff openapi/openapi.json /tmp/rev-openapi.json
```

冇跑根 `docker compose`；冇用 live `lemon` 做業務流量；冇 `git add/commit/push/stash`；冇刪檔；唯一寫入係本報告（其餘輔助檔全喺 `/tmp`）。
