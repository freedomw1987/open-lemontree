# M00-US-010 / M05 Accounting — Gate 4 品質審核 ＋ Gate 4.5 需求對帳（獨立覆核）

> 覆核者：Orca 獨立 reviewer（非作者）。工作區：`/Users/apple/orca/workspaces/open-lemontree/review-us-010`（`us-010-accounting` 的唯讀副本，兩者 `diff -rq` 完全一致）。
> 覆核日期：2026-12-28。本文件為本 US 唯一允許寫入的產出；另附 4 張瀏覽器 E2E 截圖（`reports/M00-US-010-review-*.png`）。
> 所有結論均以「reviewer 自己重跑的輸出」為準；作者報告 `reports/M00-US-010-worker-report.md` 只作對照，不作證據；`reports/m05-*.txt` 一律未採信。

---

## 1. 總結判定

**`--outcome failed`**

功能骨幹是紮實的：4 條 AC 的核心行為全部實作，110 個 workspace 測試全綠（基線 93 無下跌），我自跑的 60 並發過帳 100% 一致、0 deadlock、0 5xx，作者未做的瀏覽器 E2E 我補做亦通過。

但依本 US 的判定準則（`AC／DoD 有任何一條未達、禁區被改、測試假綠、契約漂移、DB 護欄有可繞破口 → failed`），以下三項成立：

| # | 觸發項 | 實測證據 | 等級 |
|---|---|---|---|
| F1 | **DB 護欄有可繞破口** | 以**現行 app 憑證本身**（`lemon` = cluster superuser ＋ 資料表 owner）可執行 `SET session_replication_role='replica'` 或 `ALTER TABLE journal_entries DISABLE TRIGGER …`，**成功改寫已過帳分錄的 memo**（實測 `JE-1000001` memo 由 `plugin` 變 `replica-bypass` 再變 `trigger-off-bypass`）。作者報告 §6 只申報了「owner／superuser 仍有 DDL 能力」的一般性邊界，**沒有測也沒有點名這個向量**；而部署上 app 就是用 superuser（`docker-compose.yml:41` + `.env.example:19`），故現時護欄對 app 本身無效力。 | MEDIUM |
| F2 | **契約漂移／AC-4 部分未達** | 試算表「期末餘額」在有日期區間時其實是**區間淨發生額**（實測 1001 期末 = `71.0000`，但全期累計 = `1000000000015711.9538`）；試算表的 `party_type`／`party_id` 篩選**只作用於 `sub_ledgers`**，`items` 與 `total_debit/total_credit` 完全不受影響，且 OpenAPI 對這兩個參數**零描述**。 | MEDIUM |
| F3 | **M06／M09 銜接缺口** | `append_journal`／`reverse_journal` 對 `public` 全部 revoke，**沒有任何 grant 給應用角色**（`0001_accounting_init.sql:378-379`）。今日能跑只因 app 以 superuser 連線（superuser 無視 ACL）。一旦照作者報告 §6 自己建議的「日常 app 憑證與 superuser 分離」，**所有過帳會全線 `permission denied for function append_journal`**（我用一個全新無授權角色實測過）。 | MEDIUM |

沒有 BLOCKER：不存在「功能整個做錯」「測試假綠」「禁區被改」的情況。但 F1–F3 都是**低成本可修**且**會在 M06／M07 立刻咬人**的項目，故本輪判 failed，建議修復後再進 round-2。

---

## 2. 環境與基線

- Postgres 16（docker `open-lemontree-postgres-1`），測試庫 `lemon`，reviewer 自建 probe 庫 `lt_probe_us010`（已刪）。
- 覆核副本 = `us-010-accounting` 逐檔一致（`diff -rq -x node_modules -x target -x dist -x .git` → 空輸出），故本報告等同覆核作者最終狀態。
- 基線（`main` 工作區 `/Users/apple/Sites/localhost/open-lemontree`）= 93 tests；M05 新增 = 17（`m00_us_010` 14 ＋ `lt-accounting` domain 3）。

---

## 3. 命令重跑（reviewer 自己貼輸出）

### 3.1 fmt / clippy

```
$ cargo fmt --all --check ; echo "FMT_EXIT=$?"
FMT_EXIT=0            （輸出 0 行）

$ cargo clippy --workspace --all-targets -- -D warnings ; echo "CLIPPY_EXIT=$?"
CLIPPY_EXIT=0
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.52s
```

### 3.2 全量回歸（`cargo test --workspace`，第 2 次；第 1 次因 pipe 截斷輸出而重跑）

```
TEST_DATABASE_URL=postgres://…@127.0.0.1:5433/lemon cargo test --workspace
TEST_EXIT=0
```

| Binary | passed | 基線 | 判定 |
|---|---:|---:|---|
| lt-accounting `tests/domain.rs` | 3 | 新增 | — |
| lt-api `tests/api.rs` | 5 | 5 | ✅ |
| lt-api `tests/error_envelope.rs` | 3 | 3 | ✅ |
| M01 `tests/m00_us_001.rs` | 8 | 8 | ✅ |
| M02 `tests/m00_us_002.rs` | 9 | 9 | ✅ |
| M03 `tests/m00_us_003.rs` | 12 | 12 | ✅ |
| M04 `tests/m00_us_004.rs` | 18 | 18 | ✅ |
| **M05 `tests/m00_us_010.rs`** | **14** | 新增 | — |
| lt-api `tests/server_startup.rs` | 3 | 3 | ✅ |
| lt-core `tests/core.rs` | 6 | 6 | ✅ |
| lt-enterprise `tests/enterprise.rs` | 3 | 3 | ✅ |
| lt-events `tests/events.rs` | 4 | 4 | ✅ |
| lt-foundation `tests/auth.rs` | 4 | 4 | ✅ |
| lt-foundation `tests/config.rs` | 8 | 8 | ✅ |
| lt-foundation `tests/setup.rs` | 8 | 8 | ✅ |
| lt-inventory unit | 2 | 2 | ✅ |
| **合計** | **110 passed / 0 failed / 0 ignored** | 93 既有 + 17 新增 | ✅ 基線零下跌 |

### 3.3 前端

```
$ npm run typecheck ; echo TYPECHECK_EXIT=$?   → TYPECHECK_EXIT=0
$ npm run lint      ; echo LINT_EXIT=$?        → LINT_EXIT=0
$ CI=1 npm test     ; echo TEST_EXIT=$?        → TEST_EXIT=0
   # tests 10   # pass 10   # fail 0   # skipped 0
$ npm run build     ; echo BUILD_EXIT=$?       → BUILD_EXIT=0
   dist/assets/index-*.js 320.43 kB │ gzip: 88.38 kB
   dist/assets/index-*.css 18.01 kB │ gzip: 4.39 kB
```

M05 新增的 2 個前端測試（實名，非佔位）：

```
ok 1 - M05 amount fields never silently coerce blank, zero, negative or excess scale
ok 2 - M05 accounting query keeps exact date and party filters with bounded pagination inputs
```

其餘 8 個為 M01–M04 既有測試 → 「10 passed = 既有 8 ＋ M05 2」屬實。

### 3.4 OpenAPI

```
$ cargo run -q -p lt-api --bin gen-openapi -- /tmp/openapi-r-us010.json   → GEN_EXIT=0
$ diff /tmp/openapi-r-us010.json openapi/openapi.json
OPENAPI_DIFF_CLEAN (identical)

$ npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json
REDOCLY_EXIT=0
openapi/openapi.json: validated in 44ms
Woohoo! Your API description is valid. 🎉
```

### 3.5 假綠掃描（reviewer 自己 grep 全 repo）

| 檢查項 | 結果 |
|---|---|
| `#[ignore]` | **0 處**（全 repo；測試輸出亦為 `0 ignored`） |
| `assert!(true)` | **0 處** |
| 新增 `#[allow(…)]` | **0 處**（僅 `crates/lt-foundation/tests/common/mod.rs:79`、`crates/lt-api/tests/common/mod.rs:157` 兩處 `#[allow(dead_code)]`，皆為基線既有） |
| `unwrap_or_default()` / `let _ = sqlx…` / `if let Ok(…)` 吞 DB 錯誤 | **0 處**（新程式碼） |
| 弱斷言 `assert!(x.is_ok())` | **0 處** |
| 斷言密度 | `m00_us_010.rs` 115 個 `assert`、`lt-accounting/tests/domain.rs` 11 個、`web-admin/src/accounting.test.ts` 12 個 |

**判定：無假綠。** 作者報告的「110 全綠、M05 14＋3、前端 10、Redocly valid、gen-openapi diff clean」全部經我獨立重跑確認屬實。

---

## 4. AC 逐條判定（code ＋ test code ＋ reviewer 自跑 live probe 三方對照）

### AC-1 預設 CoA 與自訂科目管理 — **PASS（1 項 LOW 附帶）**

| 條目 | reviewer 實測 |
|---|---|
| 內建 10 科目 | 新裝 setup 後 DB：`select count(*) from accounts` → **10**，codes = `1001,1002,1101,1201,2001,3001,4001,4002,5001,5101` ✅ |
| 五大類 | `asset/liability/equity/income/expense` 全部可建 ✅ |
| 自訂子科目 | `POST /accounting/accounts` 201 ✅（建立後可在分錄中使用，實測 8801 科目成功過帳） |
| 重複 code | 內建 `1001` → **409 CONFLICT**；自訂 `7799` → **409 CONFLICT** ✅（DB 層 `unique (organization_id, code)`） |
| 已過帳科目不可物理刪除 | API → **409**；**DB 層** `delete from accounts where code='8801';` → `ERROR: posted account cannot be physically deleted; deactivate it instead` ✅ |
| 系統科目不可物理刪除 | API → **409**；DB 層 → `ERROR: system account cannot be physically deleted; deactivate it instead` ✅ |
| 停用 | `PUT /accounts/{id} {"is_active":false}` → 200；DB 層 `update accounts set is_active=false` → 允許 ✅ |
| 已過帳科目改名 | DB 層 → `ERROR: system or posted account only allows activation state changes` ✅（`guard_account_update`） |
| **舊安裝（已初始化但未 seed）路徑** | 我在 probe 庫手動建一個無 CoA 的 `Legacy Co Ltd.` 組織（帳戶數 = 0）→ 第一次 `GET /accounting/accounts` → **自動 seed 10 科目**；第二次讀取 → 仍 10 筆且 **UUID 完全穩定**（`ids stable: True`）；該組織 `trial-balance` → 10 items、`0.0000/0.0000`；該組織過帳 → **201** ✅ |

### AC-2 不可變複式分錄 ＋ 強制借貸平衡 — **PASS**

`POST /accounting/journals` 負面（同一組連續送出，並以 SQL 計數確認「零寫入」）：

| 個案 | HTTP | error code |
|---|---:|---|
| 只有 1 行 | 422 | VALIDATION_ERROR |
| 0 行 | 422 | VALIDATION_ERROR |
| 負數金額 | 422 | VALIDATION_ERROR |
| 0 金額 | 422 | VALIDATION_ERROR |
| 超過 4dp（`10.00001`） | 422 | VALIDATION_ERROR |
| 借貸不平 | 422 | **ACC_UNBALANCED_JOURNAL** |
| 3 行仍不平 | 422 | ACC_UNBALANCED_JOURNAL |
| `1101` 無 client | 422 | VALIDATION_ERROR |
| `2001` 無 supplier | 422 | VALIDATION_ERROR |
| 金額送 JSON number（`10.25`） | **201** | ⚠️ 契約只宣告字串，見 L1 |

零寫入驗證：9 個 422 個案送出前後 `journal_entries/journal_lines/account_balances/party_balances/outbox_events` 計數 **完全不變**（唯一變化來自上表唯一 201 的 JSON number 個案：entries 93→94、lines 186→188、events 93→94）。

其他 AC-2 要點：
- 單一基準幣種：`base_currency` ≠ 組織 `base_currency` → DB 層 `ERROR: journal base currency must equal the organization base currency` ✅
- 單一原子交易：成功過帳後 `journal_entries` + `journal_lines` + `account_balances` + `outbox_events` 同時存在且 `outbox_events` 行數 == 分錄數（60 併發 → 60 events）✅
- `orig_currency char(3)` / `exchange_rate numeric(30,10)` 確實存在於 `journal_entries` ✅
- 金額型別：DB 全為 `numeric(19,4)` / `numeric(30,4)`，**無字串金額欄**；`lt-accounting` 內 **0 處 `f64`** ✅

### AC-3 已過帳分錄不可改 ＋ 紅沖 — **PASS**

```
POST /accounting/journals                     → 201 (JE-…/d99bb7b8…)
PUT    /accounting/journals/{id} {"memo":…}   → 405 METHOD_NOT_ALLOWED ✅
DELETE /accounting/journals/{id}              → 405 METHOD_NOT_ALLOWED ✅
POST   /accounting/journals/{id}/reverse      → 201
   reversal lines: [('1001','credit','12.0000'), ('4001','debit','12.0000')]  ← 方向互換、金額相同 ✅
   reversal_of_entry_id == 原分錄 id ✅   source_type == 'reversal' ✅
POST   同原分錄再紅沖                         → 409 CONFLICT（「同一冪等鍵不可重用於不同內容，或原分錄已完成紅沖」）✅
紅沖後 trial-balance total_debit == total_credit ✅
```

### AC-4 試算表 ＋ AR/AP Sub-ledger — **PARTIAL（MEDIUM ×2，見 F2 / M1 / M2）**

| 條目 | reviewer 實測 | 判定 |
|---|---|---|
| 回傳所有科目 | 12–13 筆（含零發生額科目）✅ |
| 借貸發生額 | 精確 4dp ✅ |
| 期末餘額（無日期篩選） | = 全期累計（1001 = `1000000000015711.9538`）✅ |
| **期末餘額（有日期篩選）** | = **區間淨發生額**（2026-07-01..07-31 → 1001 = `71.0000`），與「期末餘額」語意不符 | ❌ M1 |
| `1101` 按客戶、`2001` 按供應商分拆 | `sub_ledgers` 逐客戶／供應商列示 ✅ |
| 全帳總借 = 總貸 | `1000000000016411.2038` == 同值 ✅；紅沖後、60 併發後仍 100% 相等 ✅ |
| 日期／往來對象精確篩選 | 科目明細帳端點 `GET /accounts/{id}/ledger` **有** `party_type`/`party_id` 精確篩選 ✅ |  |
| **試算表端點的 party 篩選** | 只影響 `sub_ledgers`；`items` 12 筆與 `total_debit/total_credit` 完全不變 | ❌ M2 |

---

## 5. DoD 逐條判定

| DoD | 判定 | 依據 |
|---|---|---|
| D1 精確十進位、無浮點、無字串金額 | **PASS** | `numeric(19,4)` / `numeric(30,4)` / `numeric(30,10)`；`lt-accounting` 內 0 處 `f64`；回應 `amount` 為字串；試算表空集合亦 `0.0000` |
| D2 DB ＋ 服務層強制 append-only、併發 100% 一致 | **PARTIAL** | 一致性部分 PASS（60 併發全量對帳零差異）；append-only 部分**對 superuser 可繞破**（F1） |
| D3 `Idempotency-Key` ＋ 單一基準幣種 ＋ 預留外幣欄位 | **PASS** | 同 key 同 payload → 201 且 **同一 entry_no / 同一 id**；同 key 異 payload → **409**；缺 `Idempotency-Key` → **422**；`orig_currency`/`exchange_rate` 存在且型別正確 |
| D4 版本化插件記帳 API ＋ 細粒度 `accounting:post` Scope | **PASS（附 M4 部署前提）** | `AccountingPostScope` 是真檢查（`self.can("accounting:post")`），非恆真；實測見 §8 |
| D5 測試覆蓋借貸不平／併發／紅沖防重／試算表總平衡 | **PASS（前端部分見 M8）** | 14 整合 ＋ 3 單元，四項主題皆有獨立測試 |

---

## 6. DB 層護欄繞過矩陣（reviewer 自測，全部在真 Postgres）

### 6.1 以**現行 app 憑證**（`lemon`＝cluster superuser ＋ 表 owner）操作

| 嘗試 | 結果 |
|---|---|
| `UPDATE journal_entries SET memo='tampered'` | ✅ **DENIED** — `journal entries and journal lines are append-only; UPDATE and DELETE are forbidden` |
| `DELETE FROM journal_lines …` | ✅ **DENIED** — 同上 |
| `UPDATE account_balances SET balance = balance + 1` | ✅ **DENIED** — `account and party balances may only be changed by the SECURITY DEFINER posting function` |
| `UPDATE party_balances SET balance = balance + 1` | ✅ **DENIED** — 同上 |
| `TRUNCATE journal_entries` | ✅ DENIED（FK 限制：`cannot truncate a table referenced in a foreign key constraint`） |
| `TRUNCATE journal_entries CASCADE` | ✅ **DENIED** — `TRUNCATE is forbidden on accounting ledger and balance tables` |
| `TRUNCATE account_balances CASCADE` | ✅ **DENIED** — 同上 |
| `SET LOCAL accounting.journal_write='on'` + UPDATE | ✅ **DENIED** — GUC 不構成後門（與 M04 教訓一致） |
| raw `INSERT INTO journal_entries …` | ✅ **DENIED** — `direct accounting writes are forbidden; use the SECURITY DEFINER posting function` |
| **`SET session_replication_role='replica'` + UPDATE** | ❌ **繞破成功** — `UPDATE 1`，memo 實測由 `plugin` → `replica-bypass`（trigger 被停用） |
| **`ALTER TABLE journal_entries DISABLE TRIGGER journal_entries_immutable` + UPDATE** | ❌ **繞破成功** — `UPDATE 1`，memo → `trigger-off-bypass`（需表 owner） |

> 兩個繞破都需要 superuser / 表 owner，而**現行 app 就是用這個身分成**（`docker-compose.yml:41` `DATABASE_URL: postgres://${POSTGRES_USER:-lemon}:…`；`.env.example:19` `POSTGRES_USER=lemon`；實測 `select rolsuper from pg_roles where rolname='lemon'` → `t`）。
> 作者報告 §6 表格只列「非 owner role `ALTER TABLE … DISABLE TRIGGER` → DENIED」，並在段末泛稱「owner／superuser 本身仍有 DDL 管理能力」，**未實際測 `session_replication_role`**——這是本輪新增的繞破向量。

### 6.2 以**最小權限角色**（無 superuser、非 owner）操作

| 嘗試 | 結果 |
|---|---|
| 全新角色（無任何 grant）`SELECT append_journal(...)` | ✅ **DENIED** — `permission denied for function append_journal`（證實 **PUBLIC 無 EXECUTE**，M04 的 R-03 漏洞未重演） |
| 該角色 `UPDATE journal_entries` | ✅ DENIED — `permission denied for table journal_entries` |
| 已被授權的最小權限角色 `UPDATE journal_entries` | ✅ **DENIED** — append-only trigger 生效（即使角色有 UPDATE 權限） |
| 已被授權的最小權限角色 `DELETE journal_lines` | ✅ DENIED — 同上 |
| 已被授權的最小權限角色 `UPDATE account_balances` | ✅ DENIED — `reject_balance_direct_write` |
| 已被授權的最小權限角色 `TRUNCATE journal_entries CASCADE` | ✅ DENIED — `permission denied for table journal_entries` |
| 已被授權的最小權限角色 raw `INSERT journal_lines` | ✅ DENIED — `direct accounting writes are forbidden` |
| **已被授權的最小權限角色 `append_journal` 借貸不平** | ✅ DENIED — `unbalanced journal: debit 1.0000 credit 2.0000` |
| **已被授權的最小權限角色 `append_journal` `1101` 無 client** | ✅ DENIED — `1101 requires a client party` |
| **已被授權的最小權限角色 `append_journal` 錯基準幣種** | ✅ DENIED — `journal base currency must equal the organization base currency` |
| **已被授權的最小權限角色 `append_journal` 合法分錄** | ✅ 201 成功寫入 |

**結論（誠實版）**：
- 護欄本身**對任何非 superuser／非 owner 角色都有效**，且**業務規則在 SECURITY DEFINER 內強制執行**——一個有 EXECUTE 的外部角色**無法繞過借貸平衡／AR-AP party／單一幣種規則偽造分錄** ✅
- 兩個繞破向量（`session_replication_role`、`DISABLE TRIGGER`）**只限 DBA／表 owner**，但由於現行部署把 app 憑證設定為同一個 superuser，**「DBA-only」在今天等於「app 自己的憑證就能做」**。作者已誠實申報了 owner/superuser 邊界，但**未申報 `session_replication_role` 這個更具體的向量**。
- 建議（見 M-01/M-04）：部署把 app 連線改成**非 superuser、非 owner 的專用角色**，並在 migration 內 `grant execute on function append_journal(...) to <app_role>`；如此護欄才真正生效。

---

## 7. 併發實測（reviewer 自跑，60 並發）

```
setup -> 201（organization c115a00b-ea5a-4242-84af-b4fb592a4a5d）
CoA after setup: 10 codes: 1001,1002,1101,1201,2001,3001,4001,4002,5001,5101

CONCURRENCY concurrent=60 requests=60 elapsed_ms=307 status_counts={201: 60}
5xx: 0   timeouts: 0   max_latency_ms: 300
DB 連線數（pg_stat_activity idle）：10          ← 真多連線並行，非單連線假併發

--- FULL RECONCILIATION（無任何過濾）---
account_balances vs 由 journal_lines 全量重算 的差異集合： (none)
party_balances   vs 由 journal_lines 全量重算 的差異集合： (none)
Σdebit / Σcredit（全表）：615.0000 | 615.0000
journal entries / lines：60 / 120
outbox journal.posted：60
trial balance（API）：total_debit 615.0000 == total_credit 615.0000
```

- 對帳方式為 `full join` + `is distinct from`，**沒有任何 where 過濾掩蓋差異**（作者 §7 同樣聲明，我獨立確認）。
- 每次過帳 10.2500 × 60 = 615.0000，Σ借 == Σ貸 **精確相等**。
- **行鎖順序（讀碼確認）**：
  - `crates/lt-accounting/migrations/0001_accounting_init.sql:296` — 先按 `order by account_id` 建立缺失的 `account_balances` 列；
  - `:301` — `order by b.account_id for update`（**帳戶餘額鎖：account_id 升序**）；
  - `:313` — party 列按 `order by account_id, party_type, party_id`；
  - `:320` — `order by b.account_id, b.party_type, b.party_id for update`（**往來餘額鎖**）。
  - 與 `docs/system-design.md` §4.1「M04 先鎖 `warehouse_id, product_id` 升序，再 M05 鎖 `account_id` 升序」一致 ✅
- 冪等鍵以 `pg_advisory_xact_lock(hashtext(org || ':journal:' || key))` 序列化（同 key 併發不重複過帳）。

---

## 8. 冪等 / 分頁 / 精度 / 事件 / 權限負面（reviewer 自跑）

### 8.1 冪等

| 情境 | 結果 |
|---|---|
| 同 key 同 payload 重送 | 201，**同一 `entry_no`、同一 `id`** ✅ |
| 同 key 異 payload（改 memo） | **409 CONFLICT** ✅ |
| 缺 `Idempotency-Key` | **422** ✅ |

### 8.2 分頁 / 溢位守衛（不 panic）

| 輸入 | 結果 |
|---|---|
| `page=999999999999999999999` | 400（query 反序列化錯誤）✅ 不 panic |
| `page=abc` / `per_page=abc` | 400 ✅ |
| `page=0` / `page=-1` | 200（**靜默視為第 1 頁**）⚠️ L3 |
| `per_page=0` / `per_page=-5` | 200（回 1 筆）⚠️ L3 |
| `per_page=999999999999` | 200（**回 91 筆 = 全量**，無上限）⚠️ M6 |
| `GET /accounting/accounts` | 回傳**無分頁陣列**（OpenAPI 宣告 `type: array`）⚠️ L2 |

### 8.3 事件（outbox）

`journal.posted` / `journal.reversed` 與分錄**同交易**寫入（`append_journal` 內 `insert into outbox_events`），`schema_version = '1.0'`；實測 60 併發 → 60 筆 `journal.posted`，紅沖 → `journal.reversed` 1 筆 ✅

### 8.4 權限負面（真登入、真角色、真 HTTP）

| 角色 | 動作 | 結果 |
|---|---|---|
| `accounting:read` only | `POST /accounting/journals` | **403 AUTH_SCOPE_DENIED**（「缺少權限碼 accounting:post」），DB 五表計數 **完全不變** ✅ |
| `accounting:read` only | `POST /accounting/accounts` | **403**（缺 `accounting:manage`）✅ |
| `accounting:read` only | `GET /accounting/trial-balance` | 200 ✅ |
| `accounting:post` only | `POST /accounting/journals` | **201**，分錄／餘額／事件全部落地 ✅ |
| `accounting:post` only | `POST /accounting/accounts` | **403** ✅ |
| 無 token | 任何寫入 | 401 ✅ |

→ `accounting:post` 是**真檢查**（非恆真 guard），且 `AccountingPostScope` trait 可由 M07 以 Scoped Token principal 接入（作者 §11 已聲明 M07 職責）。

---

## 9. 前端與瀏覽器 E2E（作者未做，reviewer 補做）

作者報告 §11 明確寫「未跑瀏覽器 Playwright 視覺 E2E」。repo 無 Playwright，我用**本機快取 Chromium（headless_shell 131.0.6778.33）＋ Chrome DevTools Protocol**（無新增 npm 套件）補做真瀏覽器 E2E：

```
CDP: HeadlessChrome/131.0.6778.33
填表（借 1001 / 貸 4001 / 100.2500 / 2026-12-28 / memo）→ 送出
NOTICE: JE-1000007 已過帳：分錄、餘額與 Outbox 事件已在同一交易寫入。
分錄列表首行：JE-1000007 / 2026-12-28 · CDP-E2E verify / manual / ＋借 Dr 1001 100.2500 / －貸 Cr 4001 100.2500
UI 紅沖 → NOTICE: JE-1000008 紅沖完成，關聯 JE-1000007
   JE-1000008 source_type=reversal、方向互換（1001 credit / 4001 debit）、金額相同
CONSOLE：僅 [vite] connecting/connected ＋ React DevTools 提示 —— 無 error / 無 exception
```

DB 側交叉確認：

```
 JE-1000007 | 2026-12-28 | CDP-E2E verify | manual    |            | posted | 1001 debit 100.2500 | 4001 credit 100.2500
 JE-1000008 | 2026-12-28 | Reversal of … | reversal  | <原分錄 id> | posted | 1001 credit 100.2500 | 4001 debit 100.2500
全表 Σdebit = Σcredit = 1000000000016411.2038（紅沖後仍 100% 平衡）
```

截圖（已存入 `reports/`）：`M00-US-010-review-coa.png`（科目表頁 13 列）、`M00-US-010-review-journal-posted.png`、`M00-US-010-review-reversal.png`、`M00-US-010-review-trial-balance.png`（試算表總借＝總貸、徽章顯示「100% 平衡」、AR/AP Sub-ledger 逐往來對象列示）。

> 第一次 CDP 嘗試以 hash 導航後 React 未重掛載、瀏覽器停在登入頁；改用 `Page.reload` 後正常。**這是自動化腳本問題，非產品缺陷**，已如實記錄。

---

## 10. 第 7 節七條疑點逐條判斷

### 10.1 架構分層：`lt-foundation` → `lt-accounting`（運行期依賴） — **MEDIUM（不是 BLOCKER，也不是 LOW/INFO）**

**事實**
- `crates/lt-foundation/Cargo.toml:15`：`lt-accounting = { path = "../lt-accounting" }`（**運行期**依賴，不是 dev-dependency）
- `crates/lt-foundation/src/setup.rs:361`：`lt_accounting::repository::ensure_default_coa_in_tx(&mut tx, organization.id).await?;`
- `crates/lt-foundation/src/setup.rs:151-152`：新增 `SetupError::Accounting(#[from] lt_core::ApiError)`
- `crates/lt-api/src/routes/setup.rs:121`：新變體併入既有 `InternalError` 分支 → **M00-US-001 語意不變**（`SETUP_ALREADY_COMPLETED` 仍 403、驗證仍 422、其他仍 500）✅

**我的判斷理由**
1. **目前無環、功能全綠**：現有依賴圖 `lt-core → lt-events → lt-accounting → lt-foundation → lt-identity → lt-api` 無循環，110 測試全綠，故不構成 BLOCKER。
2. **但方向確實反了**：`docs/system-design.md` §4 把 M01-foundation 定位為底層；讓底層依賴業務層，等於把「M05 有權決定 CoA」這件事寫進 M01 的編譯期依賴。**風險點非常具體**：M05 現已需要 `organizations.base_currency`（實測由 `organizations` 表讀取）；一旦 M05 之後需要 foundation 的設定／組織主檔／多公司切換（這些都在 foundation 側），就會要求 `lt-accounting → lt-foundation`，與現有 `lt-foundation → lt-accounting` 組成**循環 crate 依賴（Cargo 直接禁止）**，屆時只能靠把介面下沉到 `lt-core` 或重構模組邊界來解，成本遠高於現在。
3. **有更乾淨的做法，而且作者沒提出**：
   - 選項 A（**最推薦**）：**在 `lt-core` 下沉一個極小的 trait／介面**（例：`trait CoaSeeder { fn seed_coa(tx, org_id) }`），由 `lt-api`（已同時依賴 foundation 與 accounting）在 setup 交易中注入實作 → **依賴方向維持 foundation 在底、M05 在上**，且保留「同一交易」原子性。
   - 選項 B：由 `lt-foundation` 的 setup 暴露「可由上層在**同一 tx** 內續寫」的 transaction handle（例如 `setup_in_tx()` + `finalize()`），`lt-api` 負責呼叫 accounting 的 seed → 同樣不需要 foundation 依賴 accounting。
   - 選項 C（不推薦）：維持現狀並補文件說明「foundation 的 setup 契約包含 seeding CoA，accounting 不得反向依賴 foundation」→ 靠紀律而非型別保證，技術債最高。
   - 注意：單純把 seed 搬到 `crates/lt-api/src/routes/setup.rs` **並不夠**——那會失去「setup 與 CoA 同一交易」的原子性（AC-1 的新裝路徑會變成兩段交易），所以搬遷必須配合 A 或 B。
4. **作者有沒有解釋？沒有**：`reports/M00-US-010-worker-report.md` 全文未提及 layering、未說明為何 foundation 需要依賴 accounting、也未列為已知技術債。**隱藏這種架構決定本身就是問題**——覆核者與後續 M06/M07 會誤以為這是既定分層。
5. **為何判 MEDIUM 而非 LOW/INFO**：單看當下不影響功能（→ LOW 不足以描述），但它是**已存在的反向依賴**，且與 M05 往後的擴張方向（要讀 foundation 資料）正面相撞；修復成本現時最低（1 個 trait 下沉）。歸 **MEDIUM**，並要求作者在報告補上理由或按選項 A/B 修復。

### 10.2 `lt-foundation` 加 `lt-catalog` dev-dependency ＋ 改 `crates/lt-foundation/tests/common/mod.rs`

- 變更內容：M01 測試 harness 現在額外跑 `lt_catalog::migrate` ＋ `lt_accounting::migrate`（`crates/lt-foundation/tests/common/mod.rs:64-70`）。
- **M01 語意不變**：M01 `m00_us_001` 8/8、foundation `auth` 4、`config` 8、`setup` 8 **全綠且數字與基線一致** ✅（我自己重跑確認）。
- **harness 是否變脆弱？部分是**：現在 M01 測試會因 M05 的 migration 失敗而紅（跨模組耦合）；且 `lt_catalog` 之所以要進 dev-deps，註解明寫「M05 Outbox 前置」——即 **M05 反向依賴 M01 的 migration 順序**（`outbox_events` 由 lt-catalog 的 migration 建立，M05 的 migration 需要它）。這是 10.1 的同一根源（表由別的 crate 建、編號由 M05 的 `accounting_schema_migrations` 管）。
- 等級：**LOW**（不影響 M01 行為，但建議作者把 outbox 表的歸屬與 migration 順序在文件寫清）。

### 10.3 `crates/lt-api/src/routes/setup.rs` 變更 — **PASS**

唯一改動是把新錯誤變體併入既有分支（見 10.1 事實第 4 點）：`AlreadyInitialized` → `SETUP_ALREADY_COMPLETED`（403）不變、欄位驗證 → 422 不變、其他 → 500 不變；setup 仍為一次性鎖定端點 ✅

### 10.4 `accounting:post` 是否只是權限碼而無 scope 機制 — **確認是，且方向正確**

`crates/lt-api/src/routes/accounting.rs` 的 `trait AccountingPostScope { fn has_accounting_post_scope(&self) -> bool; }`，`AuthContext` 的實作是 `self.can("accounting:post")`（**真檢查**，非恆真）。目前**沒有** Scoped Token／plugin principal 的機制。**M07 必須補**：
1. 簽發 plugin／scoped token（何種 principal、有效期、可用 org 範圍）；
2. 把 token principal（而非僅 role permission）接入 `AccountingPostScope`；
3. 決定 plugin 過帳是否需要額外 scope（例如僅限特定科目 / 僅限 manual 來源 / 僅限特定 org）；
4. `Idempotency-Key` 需與 plugin 身份綁定，避免跨 plugin 撞鍵。
→ 屬**預期留給 M07 的設計缺口**，不判 M05 失分；但 **M4（無 EXECUTE 授權）會直接擋住 M07 的 plugin 呼叫**，兩者必須一起規劃。

### 10.5 前端 `web-admin/src/accounting.ts` 是否「為測試而測試」 — **部分是，判 LOW（附 MEDIUM 的 UI 風險已由我補測緩解）**

- `accounting.ts` 是**純函式**模組（`parseMoneyInput`、`moneyEqual`、`accountingListPath`），實質是「金額輸入的驗證／正規化」與「查詢 URL 組裝」，**與實際 API 契約的耦合很薄**。
- `accounting.test.ts` 兩個測試是真斷言（8+4 與 5+2 個 assert），**不是恆真斷言**，但**只測純函式**，沒有任何 `AccountingPage` 的互動測試（表單 → API → 列表更新、紅沖二次確認、試算表篩選）。
- 前端 10 個測試 = 既有 8 ＋ M05 2 →「10 passed」屬實，但**新增的覆蓋比例偏低**（2 個純函式測試支撐一整個會計頁）。
- 風險已被我的 CDP E2E 暫時緩解（UI 全流程通過），但回歸保護仍缺。
- 等級：**LOW**（AC/DoD 未要求前端測試），建議 M05 或後續補一條「表單送出 → 收到 201 → 列表出現新分錄」的元件／E2E 測試。

### 10.6 `docs/trust-log.md` / `docs/orca-run.md` 是否被改 — **無實質違規，如實報告**

- `docs/**` 與 `main` 工作區逐一比對：**只有 `docs/orca-run.md` 不同**，差異是**協調者自己的 dispatch 那一行**（M00-US-010 dispatched 06:59:31），而該行在我拿到副本**之後**才由協調者寫入主工作區。
- `docs/trust-log.md`：**零差異** ✅
- 關鍵佐證：作者工作區 `us-010-accounting` 與我的覆核副本 `diff -rq` **完全無差異**（含 `docs/`）→ **M05 worker 並沒有改過 `docs/**`** ✅

### 10.7 M06 POS / M09 採購能否在同一交易呼叫 `post_journal_in_tx` — **API 形狀 OK，但部署授權有缺口（M4）**

- 簽名：`pub async fn post_journal_in_tx(tx: &mut sqlx::PgConnection, request: PostJournalRequest) -> Result<JournalEntry, ApiError>`（`crates/lt-accounting/src/repository.rs:330-371`）——**不 begin / 不 commit**，由呼叫端決定 commit／rollback ✅（設計 §4.1 要求的「同一交易」成立）。
- 呼叫端可自行開交易、寫 M04 流水（其鎖序 `warehouse_id, product_id` 升序），再呼叫 M05（M05 鎖 `account_id` 升序）→ 全域鎖序一致，無死鎖風險（與我 60 併發實測一致）。
- **但**：M06／M09 會以**自己的應用角色**呼叫 `append_journal`，而該角色**沒有 EXECUTE 授權**（M4）→ 目前只有 superuser 能過帳。**因此這條「可掛接點」在實際部署中尚未打通**，須先補 `grant execute … to <app_role>`。以「可掛接性」角度仍判 **MEDIUM**（API 已就緒、授權未就緒），與 M4 合併處理。

---

## 11. 禁區與變更範圍檢查

以 `main` 工作區為基線 `diff -rq`（排除 node_modules/target/dist）：

| 禁區 | 結果 |
|---|---|
| `docs/**` | 僅 `docs/orca-run.md`（協調者 dispatch 行，非 worker 改動，見 10.6）✅ |
| `prototype/**` | 無原始碼變更（僅 `dist` / `node_modules` 建置產物）✅ |
| `spikes/**` | 無原始碼變更（僅 `target`）✅ |
| `README.md` | **無變更** ✅ |
| `ENGINEERING.md` | **無變更** ✅ |
| `docker-compose.yml` | **無變更** ✅ |
| `.env.example` / `.dockerignore` / `.gitignore` | **無變更** ✅ |
| 既有 migration 檔（lt-catalog / lt-inventory / lt-foundation / lt-identity） | **全部無變更** ✅（M05 只新增 `crates/lt-accounting/migrations/0001_accounting_init.sql`） |
| `openapi/openapi.json` | 有變更（新增 10 個 accounting operation）— 屬本 US 必要交付，且 `gen-openapi` 重新生成**逐位元相同** ✅ |
| `Cargo.toml` | 有變更：**只加一行 workspace member** `"crates/lt-accounting"` ✅（屬新增 crate 必需，非依賴版本變更）；`Cargo.lock` 隨之新增 lt-accounting |
| 前端 | 新增 `accounting.ts` / `accounting.test.ts` / `AccountingPage.tsx`，修改 `App.tsx` / `api.ts` / `Dashboard.tsx` ✅（本 US 範圍） |
| `reports/**` | 新增作者報告與 `m05-*.txt` 日誌（依指示**未採信**為證據）✅ |

---

## 12. 問題清單（分級）

> 沒有 BLOCKER。以下 MEDIUM 皆建議在本 US 修復或明確記入技術債並由 M06/M07 承接。

### MEDIUM

- **M-01｜DB 護欄對現行 app 憑證可繞破（F1）**
  `crates/lt-accounting/migrations/0001_accounting_init.sql:85-88, 134-135`（trigger 定義）；部署面 `docker-compose.yml:41`、`.env.example:19`
  實測：`SET session_replication_role='replica'` + `UPDATE journal_entries` → `UPDATE 1`（memo 被改寫）；`ALTER TABLE … DISABLE TRIGGER` 同樣可繞。
  修法：(a) app 改用**非 superuser、非 owner** 專用角色；(b) migration 明確 `grant execute on function append_journal(...) to <app_role>`；(c) 於部署文件寫明「DB owner／superuser 不受 append-only 約束」（作者 §6 已申報一般邊界，需補上 `session_replication_role` 這個具體向量）。

- **M-02｜試算表「期末餘額」在日期區間下實為區間淨發生額（F2a）**
  `crates/lt-accounting/src/repository.rs:552`（items SQL 只用日期過濾後 `sum(debit-credit)`）、`:561-563`（total 同樣只按日期）
  實測：1001 期末（2026-07-01..07-31）= `71.0000`，全期累計 = `1000000000015711.9538`。
  影響：AC-4 明文要求「借貸發生額**與期末餘額**」，目前把「發生額」與「期內淨額」混在同一組欄位，前端欄名 `期末餘額（借－貸）`（`web-admin/src/pages/AccountingPage.tsx`）會誤導財務判讀。
  修法：拆成 `period_debit / period_credit / period_net` 與 `closing_balance`（= 期初累計 + 區間淨額，或明確標示為「截至期末累計」並在 OpenAPI 描述）。

- **M-03｜試算表的 party 篩選只作用於 sub_ledgers，items/總額不受影響，且 OpenAPI 零描述（F2b）**
  `crates/lt-accounting/src/repository.rs:552`（items 未用 `$4`/`$5`）vs `:557`（sub_ledgers 有用）
  實測：帶 `party_type=client&party_id=…` 時 `items` 仍 12 筆、`total_debit/total_credit` 與不帶篩選完全相同。
  修法：二選一 —— (a) 把 party 篩選真正套用到 items 與總額；(b) 明確把該參數改名／標註為「僅套用 Sub-ledger」並在 OpenAPI 補 description。前端 `AccountingPage.tsx` 亦需同步（目前篩選 UI 會令使用者以為整張試算表已過濾）。

- **M-04｜SECURITY DEFINER 函式沒有任何應用角色可執行（M4）**
  `crates/lt-accounting/migrations/0001_accounting_init.sql:378-379`（只 `revoke all … from public`，**無 grant**）、`:152-165`
  實測：全新無授權角色 → `permission denied for function append_journal`；現行能跑是因 `lemon` 為 superuser（`rolsuper=t`）。
  影響：作者 §6 建議「日常 app 憑證與 superuser 分離」一旦落地，**所有過帳／紅沖會全線失敗**，M06／M09／M07 亦然。
  修法：migration 內 `grant execute on function append_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,text,uuid) to <app_role>`（或 `lt_accounting_app` 角色），並讓 setup/部署建立該角色。

- **M-05｜架構分層反轉：`lt-foundation`（底層）運行期依賴 `lt-accounting`（業務層）**
  `crates/lt-foundation/Cargo.toml:15`、`crates/lt-foundation/src/setup.rs:361`、`setup.rs:151-152`
  詳見 §10.1（選項 A 最推薦：`lt-core` 下沉 CoaSeeder trait，由 `lt-api` 注入）。同時要求作者在 worker report 補上決定理由。

- **M-06｜分頁邊界未宣告、未設上限**
  `crates/lt-accounting/src/models.rs`（`normalized()`）、OpenAPI 對 `page`/`per_page` **未宣告 minimum/maximum**
  實測：`per_page=999999999999` → 一次回 91 筆（無上限）；`page=0`／`per_page=0` 靜默正規化而非 400。
  影響：M04 的「page 溢位 panic」教訓未被承接成「明確邊界 + 契約宣告」；極端 per_page 會放大回應與記憶體。
  修法：服務端 clamp 到上限（例 200）＋ OpenAPI 宣告 `minimum: 1` / `maximum`；非法的 0/負數回 400。

- **M-07｜AR／AP party 規則硬編碼在 `1101` / `2001` 三處**
  `crates/lt-accounting/src/models.rs:244-245`、`crates/lt-accounting/migrations/0001_accounting_init.sql`（`append_journal` 內對應檢查）、`web-admin/src/pages/AccountingPage.tsx`（`partyFor`）
  影響：設計 §4 以 code 表達，但這把「科目代碼」變成業務契約；M06/M07 若引入自訂 AR/AP 科目代碼（例如 `1103`）就無法強制 party 標注，規則亦要改三處。
  修法：改以 `account_type` ＋ 科目旗標（例如 `requires_party` 欄位）或 `roles`（`ar`/`ap`）驅動，並讓 DB 與 Rust 共用同一份對應。

- **M-08｜前端只有 2 個純函式測試，會計頁無任何互動／整合測試**
  `web-admin/src/accounting.test.ts`、`web-admin/src/pages/AccountingPage.tsx`
  影響：回歸無保護（作者 §11 亦承認未做瀏覽器 E2E；本輪由 reviewer 補做並通過，但未成為 CI 防線）。
  修法：補一條「手動過帳 → 201 → 分錄列表出現 → 紅沖 → 試算表仍平衡」的 E2E（可沿用本輪 CDP 手法，或引入 Playwright）。

### LOW

- **L-01｜契約宣告 `amount: string`，實作接受 JSON number**：`crates/lt-accounting/src/models.rs`（`Decimal` 反序列）；實測 `{"amount":10.25}` → **201**。屬「比契約寬鬆」，不會令客戶端壞掉，但建議明確收緊或放寬契約文字。（`openapi/openapi.json` `PostJournalLine.amount` = `type: string`）
- **L-02｜`GET /accounting/accounts` 回傳無分頁陣列**：`crates/lt-api/src/routes/accounting.rs:95-108`（OpenAPI 宣告 `type: array`）；自訂科目多時回應無上限。
- **L-03｜`page=0`／`per_page=0`／負數靜默正規化**（非 400），與 M6 同源但影響小。
- **L-04｜M01 測試 harness 被綁到 M05**：`crates/lt-foundation/tests/common/mod.rs:64-70`（現需跑 catalog ＋ accounting migration，M05 migration 壞會令 M01 紅）；且 `outbox_events` 表由 lt-catalog 建、M05 依賴其存在，migration 順序耦合未文件化。
- **L-05｜測試留下 cluster 級角色與授權**：`crates/lt-api/tests/m00_us_010.rs:535-536` 建立 `lt_accounting_probe` 並 `grant lt_accounting_probe to lemon`（cluster 級、跨庫殘留；本次 review 已 `revoke` 該成員關係，角色本身因仍有殘留測試 schema ACL 而保留）。建議改用 per-test schema 內的角色，或於測試收尾 drop。
- **L-06｜M04 與 M05 的 EXECUTE 政策不一致**：`crates/lt-inventory/migrations/0002_inventory_hardening.sql:311-313` 把 `append_stock_ledger` 等 `grant execute … to public`（M04 的 R-03 類漏洞），M05 反向收緊。屬 M04 範圍，但兩套政策並存會令後續 US 難以取捨；建議 M04 另案收緊。

---

## 13. 未驗證項與限制（如實聲明）

1. **未使用 Playwright**（repo 無此依賴、安裝被環境阻擋）；瀏覽器證據為本輪自寫 **CDP + 本機快取 Chromium**（headless_shell 131.0.6778.33），覆蓋 CoA 頁、手動過帳、紅沖、試算表四個頁籤；**未覆蓋**權限不足分支、錯誤提示樣式、鍵盤／螢幕閱讀器 a11y、多瀏覽器相容性。
2. **M06／M09 實際整合未驗**（兩 US 未交付）：我只驗證了 `post_journal_in_tx` 的形狀（不自行 begin/commit、與呼叫端共用同一交易）與其鎖序；作者測試已覆蓋 rollback/commit 語意，我另外以併發與全量對帳交叉驗證。
3. **跨組織越權未做端到端實測**：分錄／試算表／科目明細帳的 SQL 均帶 `organization_id` 條件（讀碼確認），但我沒有實測「A 組織 token 讀 B 組織資源」。
4. **`orig_currency` / `exchange_rate` 只驗證存在與型別**（`char(3)` / `numeric(30,10)`），未驗證任何換算邏輯（需求本身只要求預留欄位）。
5. **`lt_accounting_definer` / `lt_accounting_probe` 兩個 cluster 級角色保留未刪**：`lt_accounting_definer` 由 M05 migration 建立、`lt_accounting_probe` 由 `crates/lt-api/tests/m00_us_010.rs` 建立，屬共用狀態且程式會自行 `create role if not exists` 重建；刪除需使用者明確授權（reviewer 環境的自動審批亦已拒絕）。我已刪除自己建立的 `lt_probe_app` / `lt_probe_app2`。
6. **M01–M04 基線測試的「基線 93」**以 `main` 工作區對照與作者報告雙重確認；我沒有逐個重跑 `main` 的測試套件（那會構成第 3 次全量回歸，超出任務允許次數），而是確認 M05 分支上各既有 binary 的 passed 數與基線表逐項一致。
7. **Docker `psql` 走 `docker exec`**（host 無 psql），故所有 SQL 輸出格式與原生 psql 略有差異。

---

## 14. 建議修復順序

1. **M-04 + M-01（同一批）**：migration 補 `grant execute … to <app_role>`；部署把 app 憑證改成非 superuser／非 owner 角色；worker report 補上 `session_replication_role` 這個繞破向量與角色分離方案。→ 兩者互相依賴，必須一起做。
2. **M-02 + M-03**：試算表語義（期末餘額 vs 區間淨額）與 party 篩選範圍；同步更新 OpenAPI 描述與前端欄名／篩選 UI。
3. **M-05**：把 CoA seed 改為 `lt-core` trait 下沉（選項 A）或 `lt-foundation` 開 transaction handle（選項 B），維持 foundation 在底、M05 在上；worker report 補理由。
4. **M-06 + L-01/L-02/L-03**：分頁邊界與契約宣告收緊。
5. **M-07**：AR/AP party 規則改為資料驅動（科目角色／旗標），Rust 與 SQL 共用一份對照。
6. **M-08**：補前端／E2E 回歸（可沿用本輪 CDP 手法）。
7. **L-04/L-05/L-06**：harness 與 migration 順序文件化、測試角色收尾清理、M04 EXECUTE 政策另案收緊。

---

## 15. 清理聲明

- 已刪除：`lt_probe_us010` 資料庫、`lt_probe_app` / `lt_probe_app2` 角色、本輪啟動的 API server（PID 69063 / 76386）與 vite dev server（PID 72693 / 72718）、`/tmp/lt-cdp-profile*`、probe token 檔、probe 腳本。
- 保留：`lt_accounting_definer` / `lt_accounting_probe`（共用 cluster 角色，由程式碼／測試建立並會自行重建）、`lemon` 庫既有的 `lt_test_*` 殘留 schema（既有 harness 行為，依既定慣例不清）、`web-admin/dist`（gitignore 的建置產物，基線工作區亦有）。
- 未執行任何 `git add/commit/push/stash`，未修改任何程式碼、migration、`docs/**`、`Cargo.*`、前端、`openapi/**` 或 CI；唯一寫入為本檔與 4 張 E2E 截圖。

---

**判定：`failed`**（F1 DB 護欄可繞破 ＋ F2 契約漂移／AC-4 部分未達 ＋ F3 M06/M09 銜接授權缺口；無 BLOCKER，功能骨幹可保留）。

---

# 附錄：第五輪 Review（最終收口）— 2026-12-28

> 詳見 **`reports/M00-US-010-review-round5.md`**。本輪只驗 R4-1（shell 層測試令 CI 紅 → 作者加 direct 連線模式）。

- **重跑**：fmt ✔／clippy ✔／`cargo test --workspace` **123 passed、0 failed、0 ignored**（39 binaries）／前端 typecheck・lint・test・build ✔／Redocly ✔／gen-openapi 逐位元組一致（生成到 `/tmp`，**冇覆寫 repo 規格**）／假綠掃描：冇 `#[ignore]`、冇 `assert!(true)`、2 個 `#[allow(dead_code)]` 皆為基線既有。
- **R4-1 真修好**：direct（`LT_PROVISION_PG_TARGET`）與 compose 兩條路徑並存，compose 行為與 Round 4 一致。
  - **CI 語境實測綠**（`CI=true`、零 compose 參與、直連 `host:port`）：`RUNTIME_ROLE_PROVISION=PASS`、`definer_execute=5/5`、`table_dml_grants=132=33×4`、`before=18 after=18`。
  - **本機 compose 語境實測綠**（真 stack）：同上。
  - **對照真紅**（compose 路徑但無 stack）：`service "postgres" is not running` → `test result: FAILED` → 證明唔係恆真、**冇靜默 skip**（全部斷言無條件、冇 `#[ignore]`）。
- **CI 可綠性判斷**：CI rust job 冇 compose step，`TEST_DATABASE_URL` 指 `localhost:5432`，GitHub Actions 設 `CI=true` → 測試自動走 direct，**唔需要 docker CLI／compose／bridge 網絡**；唯一工具前提係 `psql` 喺 PATH —— 由官方來源逐級證實（runner image 裝 `postgresql-16` → `postgresql-client-16` → `postgresql-client-common` → **`/usr/bin/psql`**），**無工具前提缺口**。
- **角色衛生**：`pg_roles` **18 → 18**；`lt_%` 只剩刻意保留嘅 3 個（`lt_app`／`lt_accounting_definer`／`lt_inventory_definer`）；自建 probe 角色 0；`lt_test_*` schema **62 → 62**（零增長）；panic 路徑照樣清乾淨；零自建 container／資料庫。
- **營運安全**：預設 compose 路徑仍係 owner 憑證、**冇新必要環境變數**；`LT_APP_DB_PASSWORD` 未設時 initdb 直接 SKIP（fresh volume 不變）；`.env`（本 worktree 根本冇）與 `docs/**`（與基線逐檔相同）未動；stack 三服務 `running`、`restarts=0`、未 up/down/restart。
- **新問題：全部 LOW（技術債，唔開修正輪）** —— LOW-R5-1 direct 模式 `POSTGRES_USER/POSTGRES_DB` 未設時係 raw `unbound variable`（fail-safe，建議加 `:?`）／LOW-R5-2 本機冇 `CI` 又冇 stack 會紅／LOW-R5-3 `scripts/psql-direct-docker.sh` 嘅 `--network host` 喺 Docker Desktop for Mac 不可靠／LOW-R5-4 live `lt_app` 仍 `canlogin=false`（既有 volume，非回歸）／LOW-R5-5 `lt_test_*` schema 洩漏（既有債，本輪零增長）。
- **判定：`succeeded`**（建議協調者收 US-010）。
