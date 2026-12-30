# M00-US-011 採購（M09）— 獨立驗證 Review

| 項目 | 內容 |
|---|---|
| 任務 | `task_fa5f3f146aa0` / dispatch `ctx_afe8f151839d` |
| 審查者 | 獨立 reviewer（**非作者**） |
| worktree | `/Users/apple/orca/workspaces/open-lemontree/review-us-011`（branch `freedomw1987/review-us-011`） |
| 被審對象 | 作者 worktree 內容（`crates/lt-purchasing/**`、`crates/lt-inventory/migrations/0006_purchase_fifo.sql`、`crates/lt-api/src/routes/purchasing.rs`、`crates/lt-api/tests/m00_us_011.rs`、`web-admin/src/{purchasing.ts,purchasing.test.ts,pages/PurchasingPage.tsx}`、`openapi/openapi.json`） |
| 作者報告 | `reports/M00-US-011-implementation.md`（**只當線索**，以下每項結論都係我自己重跑／自己造 fixture 得到） |
| 日期 | 2026-12-28 |
| DB | `TEST_DATABASE_URL` → `lemon@127.0.0.1:5433/lemon`；我用**獨立 schema `lt_rv11`**（`PGOPTIONS='-c search_path=lt_rv11'`）＋ `target/debug/lt-server` 行 `127.0.0.1:18099`，收尾已 `drop schema` |
| 禁區 | 我**冇改過任何** code／migration／test／docs／prototype／openapi／web-admin／docker-compose／.env／guides／infra；**冇** `git add/commit/push/stash`；只寫咗本檔案 |

---

## 1. 一句話結論

**AC-1～AC-4 嘅功能行為，我逐項用自己造嘅資料驗過，全部成立**（原子性、FIFO 層、退貨原層成本、冪等、軟刪除保護、篩選分頁、9 個 API、前端 16/16、DoD-3 對帳喺 API 路徑上 100% 吻合）。

**但我另外揭到 1 個 HIGH 同一個 MEDIUM 嘅「受控通道無條件信任 caller」缺陷（同 `M00-US-005a-review.md` §12／§15.9 同一類，今次係第二次再犯，而且今次係令到 DoD-3「100% 吻合」喺 DB 層真係可以被打破）**：runtime 身分 `lt_app` 有一個被 `grant execute` 嘅 `append_purchase_return()`，**完全唔檢查 `p_reference_id` 對唔對應真實 `purchase_returns`／journal**，我用佢寫咗一條**冇任何單據**嘅 stock ledger，FIFO 餘額同 `1201` 即刻差 **7.7777**（淨偏差 2.7777）。

**判定：`succeeded`（附 2 個發佈前必修項：F-HIGH-1、F-MED-1）。**
理由：AC／DoD 嘅**產品行為**全部實測成立，冇任何回歸、冇假綠、冇越權 API；但 **F-HIGH-1 必須修**，因為佢證明「庫存 × 會計」嘅不變式喺 DB 權限層可以被打破（DoD-3 寫住「100% 吻合」）——即係話呢個 story 嘅核心賣點目前只喺「經 API」時成立，唔喺「持 runtime 憑證」時成立。

---

## 2. 我點驗（自己造嘅 fixture／自己寫嘅 SQL）

| 我做嘅嘢 | 內容 |
|---|---|
| 獨立 schema | `lt_rv11`（唔碰 `public`、唔碰其他 story 嘅 `lt_test_*`），收尾 `drop schema lt_rv11 cascade` |
| 自己造嘅資料 | 供應商 `SUP-RV-1`；商品 `RV-P4`～`RV-P7`；無權限帳號 `rv-noperm@rv.test`、只得讀權限 `rv-reader@rv.test`；自己接觸過嘅入貨單／退貨單／併發批次 |
| 自己寫嘅 SQL | 對帳、殘留計數、FIFO 層明細、journal 借貸、`has_function_privilege`、直插／直改／TRUNCATE、GUC 掃描，全部係我自己寫嘅 query（作者報告冇一條係我自己嘅證據來源） |
| 自己嘅腳本 | `/tmp/lt-rv11/lib.sh` ～ `lib13.sh`（13 個場景，唔喺 repo 內） |

---

## 3. AC-1～AC-4 ＋ 5 條 DoD 對照表

| # | 驗證咗咩 | 我點驗 | 實際輸出（節錄） | 結論 |
|---|---|---|---|---|
| **AC-1** | 供應商 CRUD ＋ 唯一代碼 ＋ 軟刪除保護 ＋ 歷史可追溯 | API 重複 code、刪除有關聯 PO 嘅供應商（API 同 DB 兩層）、停用後落新單、歷史 PO／AP 仍可讀 | 重複 code → `409`；DB 直刪 → `ERROR: supplier with purchase orders can only be soft deleted`；停用後落單 → `422 供應商已停用，不可建立新入貨單`；歷史 PO 仍 `GET 200`，AP 往來仍有供應商 party row | ✅ PASS |
| **AC-2** | 多商品入貨單：原子性、FIFO 層、複式過帳 | 自己寫「中途失敗」場景（停用 1201 科目）＋ 3 行不同 `unit_cost` 收貨 ＋ 3 次同商品收貨 | 中途失敗 → `422 account 1201 not found or inactive`，`purchase_orders/purchase_order_lines/stock_ledger/fifo_cost_layers/journal_entries/journal_lines/outbox(purchase.*)` **全部殘留 = 0**；3 行 `2@10.0001 / 3@12.3456 / 1@0.3333` → 總額 `57.3703` == Σline_cost；每行 `+qty` ledger 精確；3 個層 `unit_cost` = `10.0001 / 7.7777 / 3.3333`（**冇合併**），`remaining_qty` 正確；journal `1201 debit 57.3703` ＋ `2001 credit 57.3703 party_type=supplier` | ✅ PASS |
| **AC-3** | 入貨退貨：原層成本、FIFO 扣減、沖回、禁超退、狀態機 | 自己落退貨（同一商品有 10.0000 同 20.0000 兩張 PO）、分數退貨、累計退貨、超退（API ＋ DB） | 退貨用**原 PO 行 `unit_cost` = 20.0000**（唔係另一張 PO 嘅 10.0000 層）；FIFO 層 `2.0000 → 1.0000`，另一張 PO 嘅層**完全不動**；ledger `-1.0000 / cost 20.0000`；沖回 `2001 debit 20.0000 (supplier)` ＋ `1201 credit 20.0000`；狀態 `received → partially_returned → returned`；超退 → `409`（DB trigger 亦擋） | ✅ PASS（但見 F-HIGH-1：同一個 DB 層保線有漏） |
| **AC-4** | 列表篩選／分頁／總成本／可追溯 | keyword / supplier / status 篩選、極端分頁值、逐單 DB 交叉核對 | 篩選全部命中；`page_size=99999` → 收窄到 **100**；`page=9223372036854775807` → 收窄到 **1000000**；`page=-999…` → `400`；`page=abc` → `400`（**冇 panic**）；每單 `total_cost` 與 DB 一致；`ledger_ids` / `journal_entry_id` 逐個查證存在且屬於該單（每單 2 行 journal） | ✅ PASS |
| **DoD-1** 精確十進位、零浮點 | 睇 `rust_decimal` / `NUMERIC(19,4)` / 前端 BigInt | grep + 實測 | 後端 `NUMERIC(19,4)` ＋ `rust_decimal`；前端 `BigInt` 定點（**冇 `parseFloat` / `Number(`** 落喺 M09 檔案）。**但三方 rounding 唔一致 → F-MED-2** | ⚠️ PARTIAL |
| **DoD-2** 冪等 ＋ 單一交易原子一致 | 同 key 同 payload／異 payload／冇 key；30 併發同 key | 自己 30 併發 | 同 key 同 payload → **同一 PO id**（201）；同 key 異 payload → `409 同一 Idempotency-Key 不可重用於不同入貨內容`；冇 key → `422`；30 併發 → **1 單 / 1 ledger / 1 layer / 1 event** | ✅ PASS |
| **DoD-3** FIFO 總值 == `1201` 餘額 100% 吻合 | 混合收貨＋退貨後逐倉 SQL 對帳 | 自己 SQL | `bal1201 = 139.7586`；`Σ remaining_value = 136.9809`；`Σ round(remaining_qty*unit_cost,4) = 136.9810`；全量 ledger 重算 `recv 198.3142 − ret 61.3333 = 136.9809`；`Σdebit = Σcredit = 246.8698`（34 行）。**API 路徑下吻合；但我偽造嘅 ledger 令偏差 = 2.7777 → F-HIGH-1；且 `remaining_qty*unit_cost` 口徑本身差 0.0001 → F-MED-3** | ⚠️ PARTIAL |
| **DoD-4** Filter/Pagination ＋ 完整 CRUD 測試 | API ＋ 前端 ＋ 測試掃描 | 見 §4.15／§4.16 | 供應商 CRUD 齊（新增／編輯／停用／啟用／刪除未用）；入貨單＋退貨列表有 filter + pagination；測試係真斷言 | ✅ PASS |
| **DoD-5** Transactional Outbox ＋ EE Audit Log | 查 outbox 內容；讀 EE Audit Log 實作同作者措辭 | 自己 SQL ＋ 讀碼 | `purchase.received` / `purchase.returned` 同交易寫入，`schema_version=1.0`，payload 有 `actor_id / warehouse_id / purchase_order_id / po_no / ledger_ids / total_cost / supplier_id / journal_entry_id`；中途 abort → **0 事件**；EE Audit Log **只呼叫現有 `audit_hook.record()`（CE No-op）**，作者報告亦明寫「CE 目前 No-op，沒有假稱有 audit row」——**冇假陳述** | ✅ PASS（EE 持久化本身仍未實作，屬後續 scope） |

---

## 4. 強制檢查項 1–18 逐項結果

### 4.1 全量重跑（我自己跑）

| 檢查 | 指令 | 結果 |
|---|---|---|
| Rust 格式 | `cargo fmt --all --check` | **exit 0** |
| Rust lint | `cargo clippy --workspace --all-targets -- -D warnings` | **exit 0**，0 warning |
| Rust 全量測試 | `cargo test --workspace --no-fail-fast` | **exit 0**，**49 個 test binary，`passed=198 / failed=0 / ignored=0`** |
| 前端 typecheck | `npm run typecheck` | **exit 0** |
| 前端 lint | `npm run lint`（oxlint） | **exit 0** |
| 前端 test | `npm test`（`node --test src/*.test.ts`） | **exit 0**，`# tests 16 # pass 16 # fail 0` |
| 前端 build | `npm run build` | **exit 0**，`✓ 31 modules transformed`／`dist/assets/index-*.js 350.70 kB` |
| OpenAPI 重生成 | `cargo run -q -p lt-api --bin gen-openapi -- /tmp/m09-review-openapi.json` | **exit 0** |
| OpenAPI 漂移 | `diff -q openapi/openapi.json /tmp/m09-review-openapi.json` | **完全一致（diff = 0）** |
| Redocly | `npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json` | **exit 0**：`validated in 45ms` → `Your API description is valid. 🎉` |

**逐 binary（49 個 binary，只列非 0）**：`domain 3`／`api 5`／`error_envelope 3`／`m00_us_001 8`／`m00_us_002 9`／`m00_us_003 12`／**`m00_us_004 18`（M04）**／**`m00_us_005a 20`＋`m00_us_005a_review 18`（M05）**／**`m00_us_006 18`＋`m00_us_006_review_fixes 1`（M06）**／**`m00_us_010 14`＋`m00_us_010_provisioning 2`＋`m00_us_010_review_fixes 10`＋`m00_us_010_shell_provisioning 1`（M05 組）**／**`m00_us_011 8`＋`lt_purchasing` lib `2`（M09 新增）**／`server_startup 3`／`csv_io 3`／`core 6`／`enterprise 3`／`events 4`＋`2`／`auth 4`／`config 8`／`setup 8`＋`2`＋`3`＋`2`／`lt_foundation 2`／`lt_inventory 2`／`lt_pos 3`／其餘 0。

> **基線對帳**：198 = 188（baseline）＋ 10（M09：`m00_us_011` 8 ＋ `lt_purchasing` lib 2）。**M04／M05／M06 一個都冇跌** ✅
>
> **誠實補充（預算）**：全量 `cargo test --workspace` 跑了 **2 次**：第一次因為背景 shell 冇帶 `TEST_DATABASE_URL`，`error_envelope` 2 個測試 panic「必須設定 TEST_DATABASE_URL」（**純環境變數問題，唔係產品缺陷**；補返環境變數後全部綠）。`npm ci` **1 次**（worktree 無 `node_modules`）。

### 4.2 AC-2 原子性（中途失敗 → 逐表零殘留）

我嘅失敗注入：收貨交易中途令科目 `1201` 失效 → API 回 `422 account 1201 not found or inactive`，之後逐表數殘留：
`purchase_orders = 0`、`purchase_order_lines = 0`、`stock_ledger = 0`、`fifo_cost_layers = 0`、`journal_entries = 0`、`journal_lines = 0`、`outbox_events(purchase.*) = 0`、`suppliers` 不變。✅

### 4.3 AC-2 FIFO 層

- 3 行、3 個唔同 `unit_cost`（`10.0001` / `12.3456` / `0.3333`）→ 每行一條 `+qty` ledger，數量／成本逐行精確；層 `unit_cost` **完全等於提交值**（4dp，冇飄移）；`remaining_qty` 正確。
- **同一商品連續 3 次收貨 → 3 個獨立層**（`10.0001` / `7.7777` / `3.3333`），**冇靜默合併** ✅
- 其他商品／倉庫嘅層同 ledger **完全冇受影響** ✅

### 4.4 AC-2 Journal

`Σdebit == Σcredit`；`1201 debit == Σ line_cost`（`57.3703`）；`2001 credit == total_cost`；`2001` 行帶 `party_type='supplier'` ＋ `party_id = <PO.supplier_id>` ＋ `party_name='供應商一'`（我自己 `select` 出嚟）；付款方式 `bank` → `1201 debit 2.5000` ＋ `1002 credit 2.5000` ✅；`journal_entries.source_type='purchase_receipt'` ＋ `source_id = PO.id` 可追溯 ✅。

### 4.5 AC-2 冪等

同 key 同 payload → 同一 PO id（201）；同 key 異 payload → `409`；冇 key → `422`；**30 條真併發連線同 key → 1 單 / 1 ledger / 1 layer / 1 event** ✅（跨 org 同 key 未驗 → 見 §6）。

### 4.6 AC-3 退貨

見 §3 AC-3 行。**退貨金額用原 PO 行 `unit_cost`**（我特登令同一商品有兩個唔同成本嘅 PO，確認佢拎 `20.0000` 而唔係另一張 PO 嘅 `10.0000`）；FIFO 扣減咗正確嗰層（`2.0000 → 1.0000`），另一張 PO 嘅層不動；`-qty` 出庫 ledger；沖回分錄 `Debit 2001(保留供應商 party)` ＋ `Credit 1201` == 原層成本；**超退**：API `409` ＋ DB 層擋；**同 key 重放冪等**（回同一張退貨單）；**累計上限**：分數退貨後再退唔可以超；狀態機 `received→partially_returned→returned`，非法轉移有明確錯誤 ✅

### 4.7 AC-1

見 §3 AC-1 行。**API 同 DB 兩層都驗過**（DB 層直刪 → `ERROR: supplier with purchase orders can only be soft deleted`）。

### 4.8 AC-4

見 §3 AC-4 行。**分頁上限係明文**：page ≤ 1,000,000、page_size ≤ 100（後端 `page_offset` clamp，前端 `purchaseListPath` 亦 clamp 1..1_000_000 / 1..100）。**極端值唔 panic**（負數／非數字 → `400` JSON）。每單總成本與 DB 交叉核對一致；`ledger_ids` / `journal_entry_id` 真實存在且屬於該單 ✅

### 4.9 DoD-3 對帳（核心）

我自己混合操作（多張收貨 ＋ 多次退貨）之後 SQL 實測：

```
bal1201 = 139.7586 | Σ remaining_value = 136.9809 | Σ round(remaining_qty*unit_cost,4) = 136.9810
ledger 重算（全量，無過濾）：recv 198.3142 − ret 61.3333 = 136.9809
journal：Σdebit = Σcredit = 246.8698（34 行）
```

**API 路徑下三個口徑一致（淨額）**；但我自己用 runtime 身分偽造嘅兩條「無單據」ledger 造成偏差，正正就係 **F-HIGH-1**（見 §5.1）：

```
purchase_return|c20c5a1b-1586-4ab3-a429-d81ecbace76f|-1.0000|7.7777| po_cnt=0 pr_cnt=0 je_cnt=0
purchase_receipt|1e98478d-ae08-4c28-b876-76dc3afec3bc| 1.0000|5.0000| po_cnt=0 pr_cnt=0 je_cnt=0
未對應 ledger 淨額 = -2.7777 ；bal1201 − Σremaining_value = 2.7777
```

### 4.10 DB 層防線（唔係裝飾）

| 防線 | 我嘅測試 | 實際輸出 |
|---|---|---|
| runtime 身分直插 `purchase_orders` / `purchase_returns` / `stock_ledger` | `set session authorization lt_app` 後直寫 | `ERROR: permission denied for table purchase_orders`（trigger 亦擋） |
| owner 直插 / 直改 | `insert into purchase_orders(... status='received' ...)`、`update ... set total_cost=1`、`delete ...` | `ERROR: direct purchasing writes are forbidden; use SECURITY DEFINER purchasing functions` |
| TRUNCATE | `truncate purchase_orders, purchase_order_lines, purchase_returns, purchase_return_lines, suppliers cascade` | `ERROR: TRUNCATE is forbidden on purchasing tables`（`purchasing_guard_truncate`） |
| ① `journal_entry_id = NULL` | `purchasing_complete_receipt(po, null)` | `ERROR: purchase receipt requires non-null journal_entry_id`；殘留 0 |
| ② 跨單／跨 org journal | 另一張 PO 嘅 journal | `ERROR: purchase receipt journal must belong to order and organization`；殘留 0 |
| ③ 金額／行明細／付款不符 | journal 金額 9.0000 vs PO 總額 10.0000 | `ERROR: purchase receipt journal is unbalanced or does not match total cost`；殘留（PO 仍 `pending`、ledger 0、layer 0、事件 0） |
| ④ ledger 成本／數量 ≠ 行明細 | 先寫一條 q=1 cost=999 嘅 ledger，再過帳 | `ERROR: purchase receipt stock ledger does not match order lines`；PO 仍 `pending`、**冇** `purchase.received` 事件 |
| GUC 後門 | grep `current_setting` / `set_config`（新 migration） | **0 命中**；守衛用 `current_user`（`purchasing_assert_controlled_write`） |
| runtime 身分提權 | `set session authorization lt_app; set role lemon;`／`set_config('role','lemon',false)` | 兩者都 `ERROR: permission denied to set role "lemon"` |
| 函數授權 | `has_function_privilege` | `append_purchase_return`(owner `lt_inventory_definer`) `lt_app=t / PUBLIC=f`；`purchasing_insert_receipt` / `purchasing_complete_receipt` / `purchasing_insert_return` / `purchasing_set_return_allocations` / `purchasing_delete_supplier` 全部 owner = `lt_purchasing_definer`、`lt_app=t / PUBLIC=f` ✅ |

**→ ①②③④ 四種偽造全部 raise，殘留 0；但同一個「受控通道」設計留咗兩個缺口（F-HIGH-1、F-MED-1）。**

### 4.11 併發（我自己的 30 併發）

- **30 併發同 key 收貨** → HTTP `30 × 201`，DB：**1 單 / 1 ledger / 1 layer / 1 event**（冇超收）。
- **30 併發退貨（可用量 10）** → HTTP **`10 × 201` ＋ `20 × 409`**，倉庫結存 `0.0000`，**0 超退**，冇 deadlock（`pg_stat_database.deadlocks` 測試前後不變 = 15；`grep -ci deadlock server.log` = **0**）。
- **30 併發退貨（可用量 1）** → `1 × 201` ＋ `29 × 409`。

### 4.12 契約（OpenAPI）

9 個 M09 operation **全部**有 `security=[{bearerAuth:[]}]` ＋ `x-permission`：

| method | path | x-permission | 聲稱回應碼（我實測命中） |
|---|---|---|---|
| GET | `/api/v1/purchasing/suppliers` | `purchasing:read` | 200／**400**／**401**／**403**／422 |
| POST | `/api/v1/purchasing/suppliers` | `purchasing:manage` | 201／**401**／**403**／**409**／422 |
| GET | `/api/v1/purchasing/suppliers/{id}` | `purchasing:read` | 200／400／**401**／**403**／**404** |
| PUT | `/api/v1/purchasing/suppliers/{id}` | `purchasing:manage` | 200／400／**401**／**403**／404／422 |
| DELETE | `/api/v1/purchasing/suppliers/{id}` | `purchasing:manage` | 204／400／**401**／**403**／404／**409** |
| GET | `/api/v1/purchasing/purchase-orders` | `purchasing:read` | 200／**400**／**401**／**403**／422 |
| POST | `/api/v1/purchasing/purchase-orders` | `purchasing:receive` | 201／**401**／**403**／**409**／422 |
| GET | `/api/v1/purchasing/purchase-orders/{id}` | `purchasing:read` | 200／400／**401**／**403**／404 |
| POST | `/api/v1/purchasing/purchase-orders/{id}/returns` | `purchasing:return` | 201／400／**401**／**403**／404／**409**／422 |

- **冇 `text/plain`**：我逐個打 `401 / 400 / 404 / 409 / 422`，全部 `content-type: application/json` ✅
- **`gen-openapi` 重生成 diff = 0** ✅；**Redocly valid** ✅
- **冇權限 → 403 且零變更**：無權限帳號打 GET/POST（purchasing、catalog、identity、accounting）→ 全部 `403`；DB 實況 `suppliers / purchase_orders / products / roles / accounts` 數目 **完全無變** ✅；無 token → `401` ✅
- **413**：purchasing 路由冇 body extractor，唔會觸發 413，OpenAPI 亦冇聲明 413 → 自洽 ✅（見 §6 未核對項 3）

### 4.13 事件 ＋ EE Audit Log

`purchase.received` / `purchase.returned` **同交易**寫入 `outbox_events`（`schema_version='1.0'`，payload 有 `actor_id / warehouse_id / purchase_order_id / po_no / ledger_ids / total_cost / supplier_id / journal_entry_id`）✅；**中途 abort → 0 事件**（§4.2、§4.10 ④ 都係 0）✅。
**EE Audit Log**：讀碼確認 `crates/lt-api/src/routes/purchasing.rs` 只呼叫現有 `state.audit_hook.record(...)`（CE No-op）；作者報告 §9／§11 亦明寫「只呼叫現有 Audit Hook，CE 目前 No-op，沒有假稱有 audit row」——**冇假陳述** ✅（我冇見到任何聲稱已持久化 audit row 嘅文字）。

### 4.14 共用面回歸 ＋ 禁區（逐檔 `cmp` / `diff -rq`）

`diff -rq /tmp/lt-base-us-011 .`（排除 `target` / `node_modules` / `dist` / `.git`）**唯一差異**係 M09 新檔＋下列允許修改檔：

| 檔案 | 差異性質 |
|---|---|
| `crates/lt-inventory/migrations/0001`～`0005*.sql` | **零差異（byte-identical，`cmp` 一致）** ✅ |
| `crates/lt-inventory/src/{lib,models,repository}.rs` | **純新增**（`purchase_receipt_in_tx` / `purchase_return_in_tx` / `PurchaseReceiptInput` 等；`PosMovementResult` 加咗一個欄位）✅ |
| `crates/lt-api/src/middleware.rs` | **純新增** 9 條 `PROTECTED_ROUTES` ＋ 4 個 permission 常數；**冇改動既有守衛邏輯** ✅ |
| `crates/lt-identity/src/permissions.rs` | `M09` 由 1 個 permission 擴到 4 個（`purchasing:manage` 保留）✅ |
| `crates/lt-api/src/{openapi.rs,routes/mod.rs,bin/server.rs,tests/common/mod.rs}` | 純新增（schema 掛載、路由註冊、migration 啟動、測試 harness 加 `lt_purchasing::migrate`）✅ |
| `web-admin/src/{api.ts,components.tsx,App.tsx,pages/Dashboard.tsx}` | 純新增（`purchasingApi`、`ConfirmDialog`、`/w/purchasing` 路由）✅ |
| `openapi/openapi.json` | 只多咗 M09 9 個 operation ＋ schema；重生成 diff = 0 ✅ |

**禁區零差異** ✅：`docs/**`（除協調者兩個會計檔）、`prototype/**`、`guides/**`、`infra/**`、`.github/**`、`README.md`、`ENGINEERING.md`、`LICENSE`、`CODE_OF_CONDUCT.md`、`CONTRIBUTING.md`、`SECURITY.md`、`.env.example`、`docker-compose.yml`、`docker-compose.runtime-role.yml`、`.dockerignore`、`.gitignore` — **全部 `diff` 唔出任何差異**。**冇** `pos-terminal/**`（不存在）。
**M04／M05／M06 全綠**（18 / 20+18 / 18+1）✅

### 4.15 前端 `/w/purchasing`

| 檢查 | 結果 |
|---|---|
| 9 條 API path／欄位對 `openapi/openapi.json` | ✅ 全部一致（`Supplier` / `PurchaseOrder` / `PurchaseOrderLine` / `PurchaseReturn` 欄位逐個對過 schema，OpenAPI 冇多 frontend 用嘅欄位，frontend 亦冇用 schema 冇嘅欄位） |
| 金錢**唔用** JS `number` 浮點 | ✅ `src/purchasing.ts` 用 `BigInt` 定點（`(qty*cost + 5000n)/10000n`），M09 檔案 **零** `parseFloat` / `Number(` / `toFixed` |
| 篩選／分頁組裝 | ✅ `purchaseListPath` 跳過空值、`page` clamp 1..1,000,000、`page_size` clamp 1..100；後端 `status=all` 接受（`SupplierQuery::normalized` / `PurchaseOrderQuery::normalized` 都白名單 `all`），**前端送 `status=all` 唔會 422**（我自己睇碼＋實測 API） |
| **二次確認 Dialog 真實存在** | ✅ **4 個** `ConfirmDialog`（新增供應商表單 Dialog ＋ 停用／物理刪除／確認收貨／確認退貨），`role="dialog" aria-modal="true"` |
| 退貨上限前端先擋 | ✅ `canConfirmReturn(qty, line.quantity, line.returned_quantity)` ＋ input `max` ＋ 按鈕 disabled |
| **冇硬編碼** store／warehouse／product／supplier ID | ✅ 全部由 API 選單帶出（**但 currency 硬編碼 `"HKD"` → F-LOW-2**） |
| Design Tokens | ✅ M09 新頁面用 `var(--color-*)`／`var(--radius-*)`／`var(--shadow-*)`；`bg-red-50` / `bg-emerald-50` / `bg-slate-900/40` 係**全 repo 既有寫法**（`components.tsx:85,112`、`CatalogPage`、`IdentityPage`、`InventoryPage`、`AccountingPage` 都有），**唔係 M09 新造** |
| 錯誤處理唔吞 | ✅ `request()` 對非 2xx `throw new ApiError(status, envelope)`；頁面 `catch` → 401 → `onUnauthorized()`，403／409／422 → `errorMessage()` 顯示（連 `details` 逐欄顯示） |
| 測試係真斷言 | ✅ `purchasing.test.ts` 4 個測試用 `assert.equal` 對**確切字串**（如 `purchaseTotal` → `"57.3703"`、`purchaseListPath` → 完整 query string），唔係 render-only |

### 4.16 假綠掃描

M09 相關檔案（`lt-purchasing/src/**`、`lt-purchasing/migrations/**`、`lt-api/src/routes/purchasing.rs`、`lt-api/tests/m00_us_011.rs`、`0006_purchase_fifo.sql`、`purchasing.ts`／`.test.ts`／`PurchasingPage.tsx`）：

- `#[ignore]` / `assert!(true)` / `todo!()` / `unimplemented!()` / 新 `#[allow(...)]` → **全部 0 命中** ✅
- `let _ =` → 2 處，全喺**測試**內：`crates/lt-api/tests/m00_us_011.rs:637`（`let _ = return_po(...)`，刻意忽略「供應商已停用」嘅錯誤回應）同 `:735`（`let _ = return_po(..., "1.5", ...)`）。**屬可控嘅錯誤路徑**，唔係「吞 DB 錯誤」✅（但見 F-LOW-1）
- 弱斷言（`>= 1` 式）→ **0 命中**；斷言係等值／集合比對 ✅
- **邏輯只存在於測試檔**：`crates/lt-purchasing/src/models.rs:246 status_after_return()` 只被 `mod tests`（:420/424/428/431）引用，生產路徑**冇人用** → **F-LOW-1**（單元測試製造「狀態機已驗證」嘅錯覺，實際狀態機只喺 SQL）
- 作者報告有冇聲稱跑過佢冇跑嘅嘢 → **冇**；佢報告入面嘅數字（198、16/16、9 operations、reconciliation）全部同我實測一致（唯一例外係佢用 `remaining_value` 口徑做對帳 → F-MED-3）

---

## 5. 發現（按嚴重度）

### 5.1 F-HIGH-1 — runtime 身分可偽造 `reference_id`，令 FIFO 層與 `1201` 賬面脫鉤（DoD-3「100% 吻合」可被打破）

- **嚴重度**：HIGH
- **位置**：`crates/lt-inventory/migrations/0006_purchase_fifo.sql:3-60`（`append_purchase_return`），授權行 `:64-70`（`revoke ... from public` → `grant execute ... to lt_app`）
- **重現**（以真實 runtime 身分 `lt_app`）：

```sql
set session authorization lt_app;
select * from append_purchase_return(
  '<org_id>', '<warehouse_id>', '<product_id>', '<existing_po_id>',
  '-1', '<隨機 uuid>', '<actor_user_id>',
  jsonb_build_array(jsonb_build_object('layer_id','<該 PO 嘅真實層>','quantity','1')));
```

- **實際輸出**：`SELECT` **成功返回**（無任何例外）。事後對同一 `reference_id` 查單據：

```
reference_type | reference_id                            | qty     | total_cost | purchase_orders | purchase_returns | journal_entries
purchase_return| c20c5a1b-1586-4ab3-a429-d81ecbace76f      | -1.0000 | 7.7777     | 0               | 0                | 0
purchase_receipt|1e98478d-ae08-4c28-b876-76dc3afec3bc      |  1.0000 | 5.0000     | 0               | 0                | 0
未對應 ledger 淨額 = -2.7777 ；bal1201 − Σremaining_value = 2.7777
```

- **影響**：`append_purchase_return` 係 `SECURITY DEFINER` 兼 `lt_app` 可執行，但**完全唔驗證** `p_reference_id` 對應一張真實 `purchase_returns`（亦唔驗證有對應 journal）。任何持有 runtime 憑證嘅程式（本 app 嘅任何一句 SQL、或其他被入侵嘅元件）可以直接扣 FIFO 層／加 FIFO 層而**完全唔經過 PO、journal、狀態機**。結果：庫存賬（`fifo_cost_layers`）同會計賬（`1201`）可以永久分歧 —— 正正就係 DoD-3 寫住要「100% 吻合」嘅那個不變式。**同一個 pattern 喺 baseline M04 嘅 `append_stock_ledger`（0002_inventory_hardening.sql:100`）已經存在**：我用同一招偽造過 `reference_id`，FIFO +5.0000、冇 PO、冇 journal。**即係話 M09 唔係引入呢個 pattern，而係喺新功能上再複制一次。**
- **建議修法**（二選一）：
  1. `append_purchase_return` 入面加 `if not exists(select 1 from purchase_returns where id=p_reference_id and organization_id=p_organization_id) then raise exception 'purchase return document not found'; end if;`，再加「該退貨單必須 `status='completed'`」；同時禁止 `lt_app` 直接呼叫，改由一個更闊權限嘅 definer 角色持有、`lt_app` 只能經 Rust 側呼叫。
  2. 或者：抽一個 `purchasing_append_return`（owner `lt_purchasing_definer`）做唯一入口，`append_purchase_return` 收窄到只畀 definer 呼叫；`lt_inventory` 側改用 `lt_purchasing_definer` 授權鏈。
  - 另外**同一個洞應該順手補埋 baseline M04 `append_stock_ledger`**（否則 M04 嘅 `reference_id` 都可以虛構）。
- **同 005a 嘅關係**：`reports/M00-US-005a-review.md` §12／§15.9 已經兩次記錄「受控通道無條件信任 caller」；今次係**同類第三次**（第三次出現同一個設計病）。

### 5.2 F-MED-1 — `purchasing_set_return_allocations()` 可以改寫**已完成**退貨單嘅 FIFO allocations

- **嚴重度**：MEDIUM
- **位置**：`crates/lt-purchasing/migrations/0001_purchasing_init.sql:386-391`（函數）；守衛 `:187-198`（`purchasing_guard_return_line_update` **冇覆蓋 `fifo_allocations`**）
- **重現**（runtime 身分 `lt_app`）：

```sql
set session authorization lt_app;
select purchasing_set_return_allocations('<已完成退貨行 id>',
  '[{"layer_id":"00000000-0000-0000-0000-000000000001","quantity":"999","unit_cost":"8888","cost":"8888"}]'::jsonb);
```

- **實際輸出**：函數**成功返回**，該行由真實配置 `layer 02be1d59 / qty 1.0000 / cost 20.0000` 變成上面嘅垃圾值；`purchase_return_lines.fifo_allocations` 對 `stock_ledger`／`journal_lines` 之後**自相矛盾**（單據話扣咗某層，配置話扣咗另一層）。
- **影響**：已完成（不可變）嘅退貨單可以被事後篡改成本歸屬，直接影響「扣原 FIFO 層」嘅可追溯性；另外函數**冇 organization 參數**，亦冇做 org 隔離（可跨 org 改寫行內容）。呢個亦係「受控通道無條件信任 caller」嘅同一類。
- **建議修法**：`purchasing_guard_return_line_update` 加入 `fifo_allocations`（同 `status`）不可變檢查；`purchasing_set_return_allocations` 只允許喺退貨單**未完成**時呼叫（`if exists(select 1 from purchase_returns where id=(select return_id from purchase_return_lines where id=p_line_id) and status<>'completed') then raise ...`），並加 `organization_id` 參數＋org 檢查。

### 5.3 F-MED-2 — 三方 rounding 唔一致：Rust（banker's）vs PostgreSQL（half-up）vs 前端（half-up）

- **嚴重度**：MEDIUM
- **位置**：`crates/lt-purchasing/src/models.rs:190-193`（`Decimal::round_dp(4)` = MidpointNearestEven）vs `crates/lt-purchasing/migrations/0001_purchasing_init.sql:301`（`round(qty*unit_cost,4)` = half-away-from-zero）vs `web-admin/src/purchasing.ts:43`（`(+5000n)/10000n` = half-up）
- **重現**（API）：
  - `quantity=1.25, unit_cost=0.0002` → `422 purchase receipt line quantity, unit cost or line cost is invalid`（Rust 算出 `0.00025 → banker's → 0.0002`，而 PostgreSQL `round(1.25*0.0002,4)=0.0003`）
  - `quantity=0.5, unit_cost=0.0001` → `422 數值必須大於零`（Rust `0.00005 → 0.0000`；PostgreSQL `round(0.5*0.0001,4)=0.0001`）
  - `quantity=1.5, unit_cost=0.0001` → 成功（三方一致，`: 0.00015 → 0.0002`）
- **影響**：**合法入貨數值被 API 錯誤拒絕**（用戶見到 422，但同一筆單如果繞過 Rust 直接入 DB 會成功並且總額唔同）；而三方 rounding 規則不同，代表「Rust 算出嘅總額」同「DB 落庫嘅總額」喺 tie 情況下可以差 0.0001 —— 雖然唔係浮點誤差（**冇違反 DoD-1 嘅「零浮點」**），但係同一筆單喺前端顯示、前端送、API 收、DB 記四個地方可能對唔上。
- **建議修法**：統一用 PostgreSQL 語義（half-away-from-zero）做單一真相來源 —— Rust 端用 `round_dp_with_strategy(4, MidpointAwayFromZero)`，前端改用同向嘅 half-up（已係），並喺 `calculate_lines` 嘅 unit test 加 tie case（`1.25×0.0002`）鎖死行為。

### 5.4 F-MED-3 — DoD-3 對帳量度咗**存欄位**（`remaining_value`），唔係 `remaining_qty * unit_cost`；分數退貨後兩者差 0.0001

- **嚴重度**：MEDIUM
- **位置**：`crates/lt-inventory/migrations/0006_purchase_fifo.sql`（`remaining_value` 逐層遞減）＋ 作者報告 `reports/M00-US-011-implementation.md` §5／§6（用 `remaining_value` 對帳）；DoD 原文要求「FIFO 存貨層剩餘總值」
- **重現**（我自己落一張 `3 @ 0.1111` 嘅單，再退 `0.5`）：

```
層 19dea745-49ac-4f77-b9af-a38fe1ab4525 : remaining_qty 2.5000 | unit_cost 0.1111 | remaining_value 0.2777 | round(remaining_qty*unit_cost,4) = 0.2778
全域：Σ remaining_value = 136.9809   vs   Σ round(remaining_qty*unit_cost,4) = 136.9810   （差 0.0001）
```

- **影響**：本 review 嘅強制項要求「Σ `remaining_qty * unit_cost` == `1201` 餘額（精確 4dp 相等）」；以呢個口徑計，分數退貨之後**唔會** 100% 相等（差 0.0001），因為餘額行數其實追 `remaining_value`（逐層 `原值 − 已退成本`），唔追 `qty × unit_cost`。作者報告用 `remaining_value` 口徑就啱。
- **建議修法**：DoD 對帳口徑喺 spec 層面寫清（用 `remaining_value` 定用 `remaining_qty*unit_cost`）；若要後者，就令 `remaining_value` 定義為 `round(remaining_qty*unit_cost,4)`（即每次扣減後重算），並同步調整 `1201` 餘額嘅衝回金額（否則兩邊永遠差 1 ulp）。

### 5.5 F-LOW-1 — `status_after_return()` 係死碼，單元測試製造「狀態機已驗證」嘅錯覺

- **嚴重度**：LOW
- **位置**：`crates/lt-purchasing/src/models.rs:246`（函數）＋ `:420/424/428/431`（唯一引用者係 `mod tests`）；真正嘅狀態機喺 SQL（`purchasing_insert_return`／`purchasing_guard_return_quantity`）
- **影響**：`m09_unit_return_allocation_state_machine_and_pagination_are_bounded` 呢個 unit test 測緊一個**生產上冇人呼叫**嘅函數，睇落狀態機已驗證，其實只有 SQL 側證明過。屬假綠風險。
- **建議**：刪走個函數＋個 unit test（保留 SQL 側整合測試），或者將狀態機真正喺 Rust 側實作並喺 API 層使用。

### 5.6 F-LOW-2 — 貨幣硬編碼 `"HKD"`（後端 + 前端），唔跟組織 base currency

- **嚴重度**：LOW
- **位置**：`crates/lt-api/src/routes/purchasing.rs:180`（`currency: "HKD"`）；`web-admin/src/pages/PurchasingPage.tsx:180`（`currency: "HKD"`）及 `:174`（`總入貨成本：{total} HKD`）
- **影響**：多組織／多幣種時，UI 同 payload 會硬寫 HKD，而 `append_journal` 會檢查 `journal base currency must equal the organization base currency` → 非 HKD 組織會喺過帳階段先爆，錯誤訊息遠離真正原因。
- **建議**：由供應商／組織資料帶出 `currency`，前端用同一來源顯示。

### 5.7 OBS-1 — 孤兒 `pending` 入貨單冇清理（唔算缺陷，僅記錄）

`purchasing_insert_receipt` 對 `lt_app` 開放，可以起一張永遠唔完成嘅 `pending` PO（我測試期間留低咗 2 張）。冇任何 GC／狀態機收尾。屬技術債／可觀察性項。

---

## 6. 未核對清單（如實標明）

1. **跨組織同 key 冪等碰撞**：我冇起第二個 organization（同一個 `lemon` 實例），所以「跨 org 同 key 唔會撞」只係**代碼層推導**（`pg_advisory_xact_lock` key 包含 `organization_id`），未端到端重現。
2. **瀏覽器 E2E**：`/w/purchasing` 只做咗靜態碼審查 ＋ `vite build` ＋ 16 個純函數單元測試；**冇**真實瀏覽器操作（worktree 冇 Playwright）。
3. **413 body-size 上限**：purchasing 路由冇 body extractor，實測唔會回 413，OpenAPI 亦冇聲明 413 → 自洽，但**冇測過任何 413**。
4. **EE Audit Log 持久化**：CE 版係 No-op，EE 版未實作，**無法驗證**持久化行為。
5. **權限目錄升級**：新加嘅 `purchasing:receive` / `purchasing:return` / `purchasing:read` 係編譯期種子；我**冇驗證**存量安裝升級後既有 role 會自動獲得新 permission（需要真實升級路徑）。
6. **多倉／跨 org 資料隔離**：我只驗證過同一 org 內多倉；跨 org 讀取隔離未實測。
7. **更高併發壓測**（例如 100+ 連線、跨進程）：我只做到 30 併發；`pg_stat_activity` 連線數上限、連線池飽和行為未測。
8. **Redocly warning 級 lint**：今次只跑到 `valid`；`no-unused-components` 類 warning 未逐項分析。
9. **`lt_test_*` schema 殘留**：我全程用獨立 schema `lt_rv11`（已 `drop`），**冇**用共享 `lt_test_*` harness，所以「測試 schema 唔殘留」呢一點我**冇重新驗**（沿用之前觀察）。
10. **DB 以外嘅部署面**（docker-compose、CI、AWS CDK）：禁區零差異已核，但**冇**起過完整 stack 做端到端部署驗證（按任務要求唔准跑 `docker compose`）。

---

## 7. 建議下一輪（作者優先次序）

1. **必修** F-HIGH-1：`append_purchase_return` 加單據存在性 + 狀態檢查；同時收緊授權（`lt_app` 直接呼叫只保留喺「已驗證 document」嘅路徑）；順手補 baseline `append_stock_ledger` 同類洞。
2. **必修** F-MED-1：`fifo_allocations` 加入不可變守衛 ＋ 函式加 org 參數 ＋ 只准未完成退貨單呼叫。
3. **建議** F-MED-3：DoD 對帳口徑寫入 spec（`remaining_value` vs `qty×unit_cost`）並鎖測試。
4. **建議** F-MED-2：統一三方 rounding 策略並加 tie case 測試。
5. **技術債** F-LOW-1 / F-LOW-2 / OBS-1。

---

**報告完。**
