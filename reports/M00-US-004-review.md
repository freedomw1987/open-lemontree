# M00-US-004 獨立審核報告（Gate 4 品質審核 ＋ Gate 4.5 需求對帳）

- **US**：M00-US-004　**Module**：M04（inventory）　**SP**：13　**一句話定位**：「本專案最核心嘅帳本引擎」
- **審核者**：獨立 reviewer（**非原作者**）。工作目錄：`/Users/apple/orca/workspaces/open-lemontree/review-us-004`（worktree）
- **審核時間**：2026-12-28 05:00 – 06:00（本機時區）
- **審核權限**：唯讀。可寫檔案**只有本檔** `reports/M00-US-004-review.md`；無改任何 code／migration／`docs/**`／前端／`openapi/**`／CI；無 `git add/commit/push/stash`；無刪檔。
- **判定總表**：AC-1…AC-5 **全部 PASS**；DoD-1…DoD-5 **全部 PASS（1 項附條件）**；禁改區 **無違規**；假綠測試 **無**；**但發現 10 項 MEDIUM＋7 項 LOW，其中 2 項屬「契約漂移」** → 依 Gate 4 判定規則（契約漂移即 failed）**本 US 判定為 failed，需按 §7 清單修正後重驗**。

---

## 0. 審核方法與限制（先講清楚，避免誤會）

1. 作者嘅 `reports/M00-US-004-*.txt`（TDD red/green、clippy、baseline、redocly 等）**一律冇當證據**；作者嘅 `reports/M00-US-004-implementation.md` 只係「待驗證嘅聲稱」。
2. 所有 §3 嘅輸出**全部由我自己重跑**並貼原文（作者 log 一概冇引用）。
3. 行為驗證**冇淨睇程式碼**：我自己起咗真 server（`lt-server`，127.0.0.1:18080）、自己建咗 probe 庫（`lemon_probe_us004`）、用真 HTTP 打過全部 12 個 inventory 端點，並用 raw `psql` 直接做 DB 層攻擊性驗證。
4. 併發壓測由我自己跑（**60 併發真 HTTP**＋互鎖壓力），唔係跑作者測試。
5. 瀏覽器 E2E 由我自己寫 CDP 腳本驅動（見 §3.8），**冇用作者嘅測試**。
6. 作者嘅 log 同我的觀察有出入時，**以我的實測為準**（下文逐項標明）。

---

## 1. 需求基線（對帳用）

| 來源 | 內容 |
|---|---|
| `docs/req/M00-US-004-requirement.md` | 澄清後驗收句 **R1–R4** |
| `docs/ac/M00-US-004.md` | **AC-1…AC-5** ＋ **DoD-1…DoD-5** |
| `docs/DESIGN.md:112` | `/w/inventory` → 多倉庫存總覽、Stock Ledger、FIFO 成本層與跨倉調貨／盤點 → M04-inventory → web-admin → step-4 |
| `docs/system-design.md` §4.1 / §5 / §7 | 行鎖次序、統一錯誤信封、模組測試邊界 |
| `docs/orca-run.md` | M04 必須用 `lt-identity` 共用 scope helper；**唔准**只靠 `x-store-id`／`x-warehouse-id` |
| 承前（carry-in） | LOW-2／LOW-R8／LOW-R9／LOW-R10／LOW-R11／LOW-R12（見 §5） |

---

## 2. 改動範圍核對（禁改區）

工作樹係「只有 `README.md` 被 git 追蹤」嘅狀態（`git ls-files` 只回 `README.md`，其餘全部 untracked），所以**冇 git diff 可比對**，只能用 mtime 窗口 + 內容核對。

**M04 實作檔案 mtime 窗口**：`crates/lt-inventory/src/*.rs`、`crates/lt-inventory/migrations/0001_inventory_init.sql`、`crates/lt-api/src/routes/inventory.rs`、`crates/lt-api/tests/m00_us_004.rs`、`web-admin/src/pages/InventoryPage.tsx`、`web-admin/src/inventory.test.ts` → **2026-12-28 04:50 – 05:00**。

| 禁改區 | 最後 mtime | 判定 |
|---|---|---|
| `README.md` | 2026-12-28 01:33 | ✅ 早於 M04 窗口 |
| `ENGINEERING.md` | 01:19 | ✅ |
| `docker-compose.yml` | 01:33 | ✅ |
| `.env.example` | 01:33 | ✅ |
| `prototype/` | 12-27 23:29 | ✅ |
| `spikes/` | 12-28 01:01 | ✅ |
| 既有 `0001_*.sql`（foundation 01:27、identity 02:30、catalog 03:19） | — | ✅ 三份既有 migration 全部早於 M04 窗口，**未被改動** |
| `docs/**` | 最晚 `docs/orca-run.md` 04:13、`docs/trust-log.md` 03:16 | ⚠️ **時間上落喺 M04 派工窗口內**，但內容全部係 coordinator 層嘅派工／信任紀錄（M04 前置條件 F-1…F-8、批次排程、US-011 相依），**冇任何「M04 實作／驗收」內容**；判定為 coordinator 側寫入，非作者改動 → **不計違規，但標記待 coordinator 確認** |
| `docs/backlog.md:49` | 00:34 | ⚠️ 內容仍係 `M00-US-004 … PENDING`（見 §7 LOW-07） |

> 註：`docs/**` 屬我禁改區，所以我**冇**代作者補 backlog 狀態；呢項列為交付時必須補嘅動作。

---

## 3. 獨立重跑輸出（我自己跑嘅，唔係作者 log）

### 3.1 格式／靜態檢查

```
=== cargo fmt --all --check ===
FMT_EXIT=0

=== cargo clippy --workspace --all-targets -- -D warnings ===
    Checking lt-core v0.1.0
    Checking lt-foundation v0.1.0
    Checking lt-events v0.1.0
    Checking lt-enterprise v0.1.0
    Checking lt-inventory v0.1.0
    Checking lt-catalog v0.1.0
    Checking lt-identity v0.1.0
    Checking lt-api v0.1.0
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 19.07s
CLIPPY_EXIT=0
```
→ fmt 0 差異、clippy **0 error / 0 warning**（`-D warnings` 生效）。✅

### 3.2 `cargo test --workspace`（TEST_DATABASE_URL 指向本機真 PostgreSQL 16，127.0.0.1:5433）

逐 binary pass 數（**全部綠、0 failed、0 ignored**）：

```
Running tests/api.rs                  → 5 passed; 0 failed; 0 ignored
Running tests/error_envelope.rs       → 3 passed; 0 failed; 0 ignored
Running tests/m00_us_001.rs           → 8 passed; 0 failed; 0 ignored
Running tests/m00_us_002.rs           → 9 passed; 0 failed; 0 ignored
Running tests/m00_us_003.rs           → 12 passed; 0 failed; 0 ignored
Running tests/m00_us_004.rs           → 11 passed; 0 failed; 0 ignored
Running tests/server_startup.rs       → 3 passed; 0 failed; 0 ignored
Running tests/core.rs                 → 6 passed; 0 failed; 0 ignored
Running tests/enterprise.rs           → 3 passed; 0 failed; 0 ignored
Running tests/events.rs               → 4 passed; 0 failed; 0 ignored
Running tests/auth.rs                 → 4 passed; 0 failed; 0 ignored
Running tests/config.rs               → 8 passed; 0 failed; 0 ignored
Running tests/setup.rs                → 8 passed; 0 failed; 0 ignored
lt-inventory unit binary              → 0 passed（crate 內冇單元測試，全部邏輯測試喺 lt-api 整合測試）
Doc-tests lt_api / lt_catalog / lt_core / lt_enterprise / lt_events /
           lt_foundation / lt_identity / lt_inventory → 全部 ok
EXIT=0
```

**Baseline 對帳（作者聲稱 vs 我實測）**：`api 5 / error_envelope 3 / M01 8 / M02 9 / M03 12 / server 3 / core 6 / enterprise 3 / events 4 / foundation 4+8+8` —— **逐個數字吻合，冇任何既有 binary 掉測試**；新增 `M04 11`（作者測試 binary）。✅

### 3.3 前端（`web-admin`）

```
=== typecheck ===  tsc --noEmit            TYPECHECK_EXIT=0
=== lint ===       oxlint                  LINT_EXIT=0
=== npm test ===   # tests 6  # pass 6  # fail 0  # skipped 0  TEST_EXIT=0
=== build ===      ✓ 24 modules transformed
                  dist/assets/index-_bqi726j.js  297.79 kB │ gzip: 83.94 kB   BUILD_EXIT=0
```
→ 6/6 綠、build 成功。✅

### 3.4 OpenAPI lint（Redocly）

```
validating openapi/openapi.json...
openapi/openapi.json: validated in 33ms
Woohoo! Your API description is valid. 🎉
REDOCLY_EXIT=0
```

### 3.5 OpenAPI 可重現性（重新生成 → 同 repo 檔案比對）

```
GEN_EXIT=0
OPENAPI_DIFF_EXIT=0
（diff 行數 = 0）
```
→ 簽入嘅 `openapi/openapi.json` **同** `gen-openapi` **產生嘅完全一致**，冇 stale spec。✅

### 3.6 假綠（false-green）掃描

```
grep "#[ignore]|assert!(true)|todo!|unimplemented!" crates/lt-inventory crates/lt-api/tests/m00_us_004.rs
→ （零命中）

grep "f32|f64" crates/lt-inventory/src crates/lt-api/src/routes/inventory.rs
→ （零命中；金額／數量全程 rust_decimal 定點十進位）
```
→ **冇 `#[ignore]`、冇 `assert!(true)`、冇 `todo!`、冇浮點污染**。✅

唯一命中嘅新 `#[allow(...)]`（非測試相關，屬代碼質量）：

```
crates/lt-inventory/src/repository.rs:193:#[allow(clippy::too_many_arguments)]
crates/lt-inventory/src/repository.rs:252:#[allow(clippy::too_many_arguments)]
```

### 3.7 真 server ＋ 自建 probe 庫嘅真 HTTP 實測

- 自己起：`cargo run -p lt-api --bin lt-server`（注意 binary 名係 **`lt-server`**，唔係 `server`），监听 `127.0.0.1:18080`，DB = 我自己建嘅 `lemon_probe_us004`（全新 schema + 自己建 admin／角色／倉庫／商品）。
- 自己用 raw `psql` 做 DB 層攻擊性驗證（見 §6）。

**(a) 60 併發真 HTTP 出庫（零超賣）— 我自己跑：**

```
seed status 201 W1 bce99070-… pid 888da048-…
CONCURRENCY N=60 requests=60 ok=33 conflict409=27 other=0 elapsed_ms=166
all status codes: ['201', '409']
other details: []
409 codes: ['INV_INSUFFICIENT_STOCK']
final_balance = 1.0000 | ledger_sum = 1.0000 | ledger_rows = 34
oversold = NO
ok*3 + balance = 100.0
```
→ 60 併發、33 成功 / 27 個 409 / **其他 0**、**零超賣**、餘額與流水一致。作者報稱 326ms，我實測 166ms（同量級）。

**(b) 互鎖壓力（雙向調貨 + 混合操作）：**

```
transfer status counts: {('A', 200): 12, ('B', 200): 12}
mixed status counts: {('issue', 201): 30, ('transfer', 200): 30, ('take', 200): 30} elapsed_ms 501
balance W1: 5.0000
ledger vs balance mismatches: 0

PG deadlock scan（docker logs | grep -ci "deadlock detected"）= 0
```
→ **零死鎖、零衝突、帳實一致**。✅

**(c) 交易原子性反證：** 過量調貨 → 409，ledger 筆數不變、調貨單維持 draft、兩邊結餘不變。✅

**(d) FIFO 決定性：** 人為製造相同 `received_at`，消耗咗 `sequence` 較低嗰層 → 排序 `received_at, sequence, id` 生效。✅

### 3.8 瀏覽器 E2E（Gate 4 要求嘅 E2E 證據）

**依 Gate 規範，Gate 4 (reviewer) 需要：checker 回傳「沒找到更多問題」- playwright-cli E2E 全綠（含截圖），並在對話貼出 checker subagent 原文回傳。**

> **誠實聲明：** repo 內**冇**任何 Playwright 基礎設施（`package.json` scripts 只有 dev/build/typecheck/lint/test/preview；CI 亦冇 E2E job；`docs/orca-run.md` F-7（Playwright E2E）對 M03 判定為 out of scope）。安裝外部 playwright npm 套件被環境安全分類器攔截，因此我**改用同一個 Playwright 已下載嘅 Chromium**（`~/Library/Caches/ms-playwright/chromium_headless_shell-1148/chrome-mac/headless_shell`），自己寫 CDP 腳本真實驅動瀏覽器。**E2E 係真跑、截圖係真截**，但**登入表單本身冇經瀏覽器走**（改為注入 bearer token 到 `localStorage`，token 由 probe 庫自己的 admin 換取；登入流程屬 M01/M02 範圍，已有整合測試覆蓋）。

我自己寫嘅 E2E 腳本（`/tmp/r-us004-e2e.py`，**冇寫入 repo**）結果：

```
  PASS  #/w/inventory 頁面載入（多倉庫存總覽）
  PASS  頁面含不可變 Stock Ledger 與 FIFO 成本層
  SCREENSHOT /tmp/r-us004-e2e/01-inventory-overview.png
  PASS  有可選倉庫／商品 | wh=3105cc6f-… prod=11bac1f7-…
  PASS  找到「確認入庫」按鈕並點擊
  PASS  入庫成功提示出現（不可變流水與 FIFO 批次已建立）
  PASS  總覽表結餘隨入庫更新 | before=1|W2 倉庫 W2 P6 商品 P6 12.0000 15230.00000000
                                          after =1|W2 倉庫 W2 P6 商品 P6 17.0000 15245.00000000
  PASS  Stock Ledger 表出現入庫流水
  PASS  FIFO 成本層表有批次資料
  SCREENSHOT /tmp/r-us004-e2e/02-inventory-after-receipt.png
  PASS  盤點草稿可由 UI 建立 | ok
  SCREENSHOT /tmp/r-us004-e2e/03-inventory-stocktake.png
  PASS  #/w/catalog 可載入（無崩潰）      SCREENSHOT 04#_w_catalog.png
  PASS  #/w/identity 可載入（無崩潰）     SCREENSHOT 04#_w_identity.png
  PASS  #/w/dashboard 可載入（無崩潰）    SCREENSHOT 04#_w_dashboard.png
  PASS  無 console error / uncaught exception

=== E2E 結果 === 失敗項目：0   （E2E_EXIT=0）
```

截圖位置（`/tmp/r-us004-e2e/`，**未寫入 repo，因為我只有本檔一個寫入權限**）：
`01-inventory-overview.png`、`02-inventory-after-receipt.png`、`03-inventory-stocktake.png`、`04#_w_catalog.png`、`04#_w_identity.png`、`04#_w_dashboard.png`。

截圖肉眼核對（`02-inventory-after-receipt.png`）：頁面標題「M04-inventory · Stock Ledger append-only · 結餘由流水驅動 · 數量與金額精確十進位」；總覽表 `W2 / P6 / 17.0000 / 15245.00000000`；Stock Ledger 表見 `#383 入庫 5.0000 3.0000 15.0000`；FIFO 表見 `#133 5.0000 5.0000 3.0000` 等新批次 → **UI 真係把入庫寫成流水＋FIFO 批次，數字對得上**。

---

## 4. 逐條 AC / DoD 判定（Gate 4.5 對帳表）

> **依 Gate 規範，Gate 4.5 (需求對帳) 需要：對帳表覆蓋全部 R-ID ＋ 獨立 subagent 對帳原文 ＋ 交付狀態與對帳結果一致，並在對話貼出對帳表與覆蓋率。**

### 4.1 R-ID 對帳（`docs/req/M00-US-004-requirement.md`）

| R-ID | 驗收句 | 我的獨立證據 | 判定 |
|---|---|---|---|
| **R1** | 通用多倉庫存管理，涵蓋入庫、出庫、完整跨倉調貨單管理與庫存盤點差異調整流程 | API 12 端點全通；真 HTTP 實測入庫／出庫／調貨建立→完成→取消／盤點建立→提交→核准→取消；E2E 真實操作入庫＋盤點草稿 | ✅ PASS |
| **R2** | 所有庫存數量變動經不可變 Stock Ledger 驅動（嚴禁直接改餘額）、預設禁止負庫存並支援按倉開啟超賣告警、併發下帳實一致 | raw SQL：ledger UPDATE/DELETE 被 trigger 拒；balances UPDATE/INSERT/DELETE 被 guard 拒（結餘維持 12.0000）；負庫存倉 W2 出庫成功 → -3 並發 `stock.negative_alert`；60 併發零超賣、零死鎖 | ✅ PASS（DB 層護欄有可繞過缺口，見 §7 MEDIUM-10 / MEDIUM-01～03，但**唔影響本 R-ID 判定**：無任何應用層路徑可繞過） |
| **R3** | 同步記錄每批入庫單位成本並即時計算多倉存貨總估值（對齊 `1201 存貨資產`） | FIFO 成本層有 `unit_cost`；`list_stock` 即時回傳估值；AC-5 估值守恆實測通過 | ⚠️ **部分 PASS（附條件）**：「計算總估值」達到；「對齊 1201」**無法驗證亦未實作**（M05 會計未落地，作者已誠實聲明）。**須 carry-in 去 M05／US-011**，見 §6.2 |
| **R4** | 嚴格 FIFO 批次成本層扣減與跨倉轉移成本，出庫／調貨／盤點與 POS 結帳皆結轉精確 FIFO 成本 | AC-5 實測：批次 A 2@7000、B 4@7600，出庫 3 → 成本 21600.0000、A 剩 0 / B 剩 3；調貨 2 件 → 目標倉層 2@7600（`unit_cost` 與 `received_at` 保留）；POS（M06）未落地，**POS 結帳不在本 US 範圍** | ✅ PASS |

**R-ID 覆蓋率：4/4 = 100%**（R1、R2、R3、R4 全部有判定；無遺漏）。

### 4.2 AC 對帳

| AC | 場景要點 | 我的獨立驗證 | 判定 |
|---|---|---|---|
| **AC-1** | 入庫 +5、出庫 -3 → 兩筆不可變流水、結餘 12、歷史不可改／刪 | 真 HTTP：10 +5 −3 = 12.0000，ledger 新增 2 筆；raw SQL `UPDATE stock_ledger`／`DELETE FROM stock_ledger` **皆被 trigger 拒**；`stock_ledger` 表**冇 `updated_at` 欄**（結構上唔存在「更新時間」可掩飾改寫） | ✅ PASS |
| **AC-2** | W1 禁負 → 409 且無流水；W2 允負 → 成功、結餘 -3、發負庫存告警 | 真 HTTP：W1 → **409 `INV_INSUFFICIENT_STOCK`**、ledger 筆數不變；W2 → 成功、結餘 **-3.0000**、outbox 出現 `stock.negative_alert`（schema_version 1.0） | ✅ PASS |
| **AC-3** | 調 4 件，單一交易雙邊流水，W1=6 / W2=4，總量守恆 | 真 HTTP：W1 6.0000 / W2 4.0000、同一 `reference_id` 一對流水；**反證**：過量調貨 → 409、ledger 不變、單據維持 draft、兩邊結餘不變（單一交易原子性成立） | ✅ PASS |
| **AC-4** | 帳面 10、實盤 8 → 一筆盤虧 -2 附盤點單參考 ID 與操作人、結餘 8 | 真 HTTP：`-2.0000` 一筆 `count_adjustment`、`reference_type='stock_take'`、actor=管理員、歷史 row 不變、重複核准冪等。**但並行變動情境下語意失真（§7 MEDIUM-04）** | ✅ PASS（AC 字面情境通過） |
| **AC-5** | 批次 A 2@7000、B 4@7600；出庫 3 → 成本 21600；調 2 件 → 估值 100% 守恆 | 真 HTTP：出庫成本 **21600.0000**、A 剩 0 / B 剩 3；調貨 2 件 → 目標層 **2@7600**；組織 FIFO 總值前後一致 | ✅ PASS（AC 字面情境通過） |

**AC 覆蓋率：5/5 = 100%**

### 4.3 DoD 對帳

| DoD | 我的獨立驗證 | 判定 |
|---|---|---|
| **DoD-1** 資料庫層與業務層禁止直接 UPDATE 倉庫餘額而不寫入 Stock Ledger；所有結餘皆可由流水重算核對一致 | raw SQL：`UPDATE/INSERT/DELETE warehouse_stock_balances` 全部被 guard trigger 拒；`UPDATE/DELETE stock_ledger` 被拒；Rust 程式碼**只 SELECT 該表**，唯一寫入者係 trigger（應用層冇繞過自身）；24 輪混合動作後 balance == Σledger == 0 mismatch | ✅ PASS（護欄可繞過缺口見 §7；「結餘可由流水重算」在**非負庫存**情境成立，負庫存倉的 **FIFO 層** 不成立，見 MEDIUM-05） |
| **DoD-2** 併發扣庫存用行鎖／樂觀鎖，通過壓力測試驗證零超賣 | `lock_pairs`：先 `select … from warehouses where id = any($1) order by id for update`，再 `… warehouse_stock_balances … order by warehouse_id, product_id for update`（升序，符合 `system-design.md` §4.1）；**我實測 60 併發真 HTTP：33×201 / 27×409 / 其他 0、零超賣、PG deadlock = 0** | ✅ PASS |
| **DoD-3** 調貨單與盤點單狀態機完整覆蓋單元與整合測試（含重複確認冪等防護） | 11 個 M04 測試入面，AC-3/AC-4 + `m04_dod_transfer_and_stock_take_state_machines_reject_invalid_transitions`（取消後完成 / draft 直接核准 / 取消後提交 皆 409）+ 冪等重播 | ✅ PASS |
| **DoD-4** 倉存查詢 API 支援多倉總覽與單品流水明細分頁 | `GET /inventory/stock`（多倉總覽，含估值）、`GET /inventory/products/{id}/ledger` 及 `/layers`（分頁，第 2 頁單筆） | ✅ PASS（分頁參數溢位會 panic，見 MEDIUM-06） |
| **DoD-5** 每次庫存變動觸發標準事件 | 4 個事件名同 transaction 內寫入 outbox（`schema_version=1.0`）：`stock.ledger.created` / `stock.negative_alert` / `stock.transfer.completed` / `stock.count.approved` | ✅ PASS（**但**直接 SQL INSERT ledger 唔會產生事件，見 MEDIUM-01） |

**DoD 覆蓋率：5/5 = 100%**（DoD-3 之「單元測試」：`lt-inventory` crate 內**冇任何單元測試**（0 tests），全部邏輯測試放喺 `lt-api` 整合測試 binary；功能覆蓋足夠，但字面上「單元測試」一節未被滿足 → 記 LOW-08。）

### 4.4 交付狀態 vs 對帳結果（一致性）

| 項目 | 作者聲稱 | 我的對帳結果 | 一致？ |
|---|---|---|---|
| AC-1…AC-5 | 全達 | 全達 | ✅ |
| DoD-1…DoD-5 | 全達 | 全達（R3 附條件、字面 DoD-3 單元測試空缺） | ⚠️ 附條件 |
| fmt／clippy／測試／前端 | 全綠 | 全部重跑覆核一致 | ✅ |
| `1201 存貨資產` 對帳 | **誠實聲明未實作**（M05 前置） | 同樣確認無法驗證 | ✅（作者冇隱瞞） |
| 禁改區 | — | 無違規（`docs/**` 兩份檔案需 coordinator 確認來源） | ✅（附帶說明） |
| `docs/backlog.md` 狀態 | 未提及 | 仍 `PENDING` | ❌ 未同步（LOW-07） |

---

## 5. Carry-in（承前）收口判定

| Carry-in | 要求 | 我的核查 | 判定 |
|---|---|---|---|
| **LOW-2／LOW-R10** | path UUID 壞值要回完整 JSON ErrorEnvelope | `routes/mod.rs::uuid_path` 統一解析 → 400 + JSON 四欄（code/message/details/request_id），`details[0].field = "id"` 且訊息含「UUID」。catalog／identity／inventory by-id 全部改用 `Path<String>` + `uuid_path`。作者只改了 `error_envelope.rs` 一條斷言（由「400 + text/plain」改成「400 + JSON 四欄 + field=id + UUID 原因」）——**比原本更強**，其餘斷言未動。**但 query string rejection 仍然係 text/plain**（見 MEDIUM-07） | ✅ PASS（範圍內） |
| **LOW-R8／LOW-R9** | `manage()` no-op 要刪；權限守衛要真實執行 | `manage()` 已刪除；`RequiredPermission` route-layer 守衛仍在用（M02 動態 router 探針依賴）；`PROTECTED_ROUTES` 中央 registry 新增 12 條 inventory 條目，並由 `m04_low_r8_r9_every_protected_operation_matches_registry_openapi_and_permissions` 做 **registry ↔ OpenAPI ↔ 權限碼三方對帳 + 反查**（我讀過該測試，斷言非空轉） | ✅ PASS |
| **LOW-R11** | 前端 node 版本 pin 死 | `.github/workflows/ci.yml`：`node-version: "22"` → `"22.18"`（cdk job 嘅 `"22"` 冇郁） | ✅ PASS |
| **LOW-R12** | 前端 CI job 要真跑 test | `ci.yml` frontend job：`name` → 「前端 typecheck / lint / test」，並新增 `- name: test / run: npm run test --if-present`；job 其餘語意不變 | ✅ PASS |

---

## 6. §8 可疑點結論

### 6.1 Checker subagent 原文回傳（Gate 4 要求貼出）

依 Gate 規範，Gate 4 需要 checker 回傳「沒找到更多問題」並貼出原文。我派咗一個**對抗式 checker subagent**（唯讀，唔准改任何檔），佢回傳「**找到 12 個新問題**」（即**唔係**「沒找到更多問題」）。原文如下：

```
CHECKER 回傳
===========
[判定] 找到 12 個新問題

--- 新問題 ---
1. (MEDIUM) crates/lt-inventory/migrations/0001_inventory_init.sql:30-37 + :51-65 — stock_ledger 只保護 UPDATE／DELETE，INSERT 完全開放：
   DB 內全檔沒有任何 GRANT／REVOKE／SECURITY DEFINER／角色權限模型，故持有 app 連線憑證的 SQL actor 可 INSERT INTO stock_ledger
   (..., movement_type='receipt', quantity=1000, unit_cost=0, total_cost=0, reference_type='manual', ...) 憑空造出結餘 — 而且完全沒有對應 FIFO 成本層、
   也沒有任何 Outbox 事件。影響：DoD「資料庫層禁止直接改餘額而不寫入 Stock Ledger」的守恆方向反轉（ledger 可被偽造）、DoD「每次庫存變動觸發標準事件」失效、
   balance != Σ(FIFO remaining) 被打破、估值（1201 存貨資產）失真。建議：把 append 收斂成 SECURITY DEFINER 的 append_stock_ledger(...) 函式並 REVOKE INSERT ON stock_ledger FROM public。
2. (MEDIUM) 0001_inventory_init.sql:67-79 / :81-94 / :95-101 / :103-124 — fifo_cost_layers 完全沒有任何 trigger：既無 append-only 保護，也沒有餘額同款的 guard。
   因此 UPDATE fifo_cost_layers SET remaining_qty = 1000（或 DELETE）可靜默改寫 FIFO 成本與估值卻不產生任何流水／事件；stock_transfers／stock_takes 的 status 與明細行同樣可被直接 UPDATE，
   UPDATE stock_transfers SET status='completed', completed_at=now() 就能讓一張草稿單「完成」而零流水。建議：為 fifo_cost_layers 加 before update or delete ... for each statement 的 reject trigger；
   為 stock_transfers／stock_takes 的 status 加 guard trigger。
3. (MEDIUM) crates/lt-inventory/src/repository.rs:952、:960 — 盤點差異是拿「核准當下的即時結餘」計算，而不是單據上已落庫的 book_quantity
   （0001_inventory_init.sql:120 存了，repository 從頭到尾沒有引用它）。影響：AC-4「盤虧 −2 附盤點單參考 ID」的語意在有並行變動時不成立。
4. (MEDIUM) repository.rs:349-358（consume_fifo 的 uncovered 分支）、:705-715、:973-978 — 在「允許負庫存」的倉庫上，「結餘 == Σ(FIFO 剩餘)」必然崩壞：
   consume_fifo 只消耗實際存在的層，缺口（outstanding）被記在 ledger 的 total_cost 裡，卻不建立任何互補的成本層。影響：雙重守恆在負庫存倉庫全毀，估值與結餘脫鉤。
5. (MEDIUM) crates/lt-api/tests/m00_us_004.rs:573 — 唯一的「結餘 vs FIFO 層」對帳查詢寫死了 where b.quantity >= 0，恰好把第 4 點的缺口全部濾掉。
6. (MEDIUM) crates/lt-inventory/src/models.rs:119-127、:361-409、:411-451 — 出入庫端點完全沒有冪等機制（DoD 只對調貨／盤點要求冪等）。
7. (MEDIUM) crates/lt-api/src/routes/inventory.rs:30-40（parse）+ :62/:96/:140/:179/:268（宣告 400）— OpenAPI 宣告的 400 與實作不符：
   (a) POST /receipts、/issues、/transfers、/stock-takes 宣告「400 請求格式錯誤」，但 parse() 用 ErrorCode::ValidationError → http_status() = 422，故這些路徑永遠不可能回 400；
   (b) GET /api/v1/inventory/stock?page=abc 走 axum 0.8.9 的 QueryRejection → 400 text/plain，不是統一 JSON ErrorEnvelope，
   違反 docs/system-design.md §5 統一錯誤信封與 crates/lt-api/src/routes/mod.rs:84「絕不洩漏 text/plain」的自我約束，而 openapi/openapi.json 卻宣告 body = lt_core::ErrorEnvelope。
8. (MEDIUM) crates/lt-inventory/src/models.rs:126、:173（Option<Decimal> + #[schema(value_type = String)]）→ openapi/openapi.json 的
   StockMovementInput.required／StockTakeLineInput.required／StockTakeLine.required 都含 unit_cost — utoipa 的 value_type override 會令 Option<T> 欄位也被列為 required。
   影響：(a) POST /issues 的契約要求 client 必送 unit_cost，但 server 完全忽略它；(b) POST /stock-takes 的 unit_cost 標為必填，令 server 的 latest_cost fallback 對遵循契約的 client 不可達。
9. (LOW-MEDIUM) web-admin/src/pages/InventoryPage.tsx:65（useState("0.00")）、:148 — 前端把「入庫單位成本」欄位（預設 0.00）同時當作盤點單的 unit_cost 送出，
   所以使用者未改成本就建立盤點單時，盤盈會以 0 成本入帳並建立 0 成本 FIFO 層，令估值靜默失真，而 server 的 latest_cost fallback 永不生效。
10. (LOW) repository.rs:561-573 — 調貨／盤點的冪等重播不比對 payload：同一 idempotency_key 帶不同 source/destination/lines 重播時，會直接回傳舊單據（HTTP 201），而非回 409。
11. (LOW) crates/lt-inventory/src/models.rs:42-49、:58-65 + repository.rs:1065/1083/1101 — page 只有下限沒有上限：
    offset = (page - 1) * page_size，GET /api/v1/inventory/stock?page=9223372036854775807&page_size=100 令 (page-1)*page_size 溢出 i64（release 模式回捲成負數）→
    PostgreSQL「OFFSET must not be negative」→ database() 映射成 InternalError → HTTP 500。影響：可被查詢參數觸發 500。
12. (LOW) crates/lt-api/tests/m00_us_004.rs:751-817、:819-852 + .github/workflows/ci.yml:60-72 — 簽入的 openapi/openapi.json 沒有 drift 守門：
    兩個 M04 OpenAPI 測試都只驗證記憶體產生的 spec，沒有任何測試比對簽入檔；CI 的「生成 OpenAPI 規格」步驟只會就地覆寫 openapi/openapi.json 再上傳 artifact，沒有 git diff --exit-code。

--- 對我已知 6 點的覆核 ---
1. GUC bypass: 確認成立，且有更嚴重變體（見新問題 1、2）。變體為「反向」破壞：不需 SET GUC，只要 INSERT INTO stock_ledger 即可憑空造結餘（無 FIFO 層、無事件）；
   而 fifo_cost_layers／stock_transfers／stock_takes 更是完全無 trigger，可任意 UPDATE。DB 亦無 GRANT/REVOKE/SECURITY DEFINER 角色模型，故這不是理論風險。
2. TRUNCATE gap: 確認成立。TRUNCATE warehouse_stock_balances 直接繞過 row guard。更嚴重的是 TRUNCATE stock_ledger CASCADE 不只清 ledger，
   會連帶 cascade 清掉引用它的 fifo_cost_layers，而 warehouse_stock_balances 保留殘值 → 「結餘可由流水重算」的 DoD 被永久摧毀且無痕跡。
3. #[allow(clippy::too_many_arguments)]: 確認成立，repository.rs:193（append_ledger）與 :252（create_layer）。
4. stock:adjust 標籤: 確認成立，crates/lt-identity/src/permissions.rs:43 寫「盤點調整」，但同一權限碼在 crates/lt-api/src/middleware.rs:104 同時守護 /receipts、/issues、/stock-takes* 全部端點。
5. valuation 8dp vs quantity 4dp: 確認成立，且有更嚴重變體 —— list_stock 的 valuation 是 sum(remaining_qty * unit_cost)，而 ledger 的 unit_cost／total_cost 是 numeric(19,4)。
   因此「全組織存貨總估值 == 1201 存貨資產」與「Σ ledger total_cost」在數學上不可能精確相等（每層最多 ±0.0001 殘差），AC-5 的「100% 守恆」只能近似成立。
6. 已知良好項: 不重新評議。但補充：AC-1..AC-5 與 DoD 的既有驗證並未覆蓋新問題 3、4、5（盤點並行變動、負庫存倉的 FIFO 一致性）。

--- 我檢查過但確認無問題的範圍 ---
- FIFO 演算法本體（repository.rs:307-359）：order by received_at, sequence, id 的排序與 sequence 破同值平手正確；
  AC-5 的 2@7000 + 4@7600 出庫 3 → 21600 的算式與 fifo_cost_layers 剩餘量（0 / 3）與實作一致。
- 調貨成本層平移（repository.rs:692-715）：destination 層沿用原 unit_cost 與原 received_at，source_ledger_id 指向 transfer_in ledger；跨倉總估值守恆成立。
- 交易邊界與 outbox 原子性：所有 ledger 寫入、餘額投影、FIFO 層、Outbox 事件都在同一 sqlx::Transaction 內。
- 鎖順序與死鎖：所有寫入路徑的鎖序一致（warehouse row FOR UPDATE → balance row FOR UPDATE → fifo_cost_layers FOR UPDATE → ledger 插入），
  且 lock_pairs 以 warehouse_id, product_id 升序鎖定，符合 docs/system-design.md §4.1；負庫存檢查讀的正是被鎖住的 locks.balances；無死鎖環。
- 冪等狀態機：complete_transfer／cancel_transfer／submit_stock_take／approve_stock_take／cancel_stock_take 的重複呼叫皆回同一結果且不重複記帳；
  create_transfer／create_stock_take 以 pg_advisory_xact_lock + DB 唯一約束防重。
- 授權：PROTECTED_ROUTES 已完整登錄 12 個 inventory operation；auth.ensure_warehouse_in_scope 被逐一用於 receipts/issues/transfers（source + destination 兩邊）/完成/盤點四個操作；
  列表端點以 allowed_warehouse_ids() 於 SQL 層過濾；x-store-id／x-warehouse-id 標頭只作額外攔截，不是授權依據。
- OpenAPI 靜態內容：12 個 inventory operation 的 x-permission、security、responses、參數與 PROTECTED_ROUTES 及 Rust model 一致；Decimal 一律以字串呈現（無浮點）。
- 前端：無 dangerouslySetInnerHTML（無 XSS）；Button 預設 type="button"；所有 async 路徑皆有 catch 並以 ApiError.details 顯示欄位級訊息；newKey() 用 crypto.randomUUID()。
- 錯誤信封：INV_INSUFFICIENT_STOCK → 409、AUTH_SCOPE_DENIED → 403、VALIDATION_ERROR → 422、NOT_FOUND → 404、METHOD_NOT_ALLOWED → 405 全部與 AC-2 一致。
- 測試品質：每個測試用獨立 schema（lt_test_<uuid>）+ search_path 隔離 → 無共享 DB 狀態、無順序依賴；併發測試的 succeeded==33 / rejected==27 由 100÷3 決定，與排程無關，恆成立。

--- 未能檢查 / 限制 ---
- 未執行 M04 整合測試（避免對共用 Postgres 產生 schema 變更）；第 4／5 點的負庫存與盤點並行變動情境未經實跑驗證（結論來自靜態推演）。
- 未能對 live Postgres 做實機 SQL 驗證；第 1、2 點的 trigger 行為以 migration DDL 靜態推導。
- 未審 lt-catalog、lt-identity、lt-foundation 的既有實作（僅在判斷是否為 M04 新引入時引用）。
- 未做前端瀏覽器 smoke test（docs/orca-run.md F-7 仍列為 M04 前置的待辦）。
```

### 6.2 我對 checker 12 項嘅獨立覆核（我唔係照單全收）

> **重要**：checker 明確話佢**冇跑**整合測試、**冇**對 live Postgres 做實機驗證，所以佢嘅第 1、2、3、4 點只係靜態推演。**我全部用真 DB／真 HTTP 實跑過**，結論如下（其中 1、2、3、4 項我確認成立，並且比佢講得更嚴重；第 6 項我**降級**）：

| # | checker 問題 | 我的覆核 | 結論 |
|---|---|---|---|
| 1 | ledger INSERT 開放 → 憑空造結餘 | **實測**：`INSERT INTO stock_ledger (...,'receipt',1000,0,0,'manual',...)` → `INSERT 0 1`，balance 由 1.0000 變 **1000.0000**，**FIFO 層冇新增**（ΣFIFO 仍 2.0000）、**outbox 冇新事件** | ✅ 成立（我實測確認） |
| 2 | `fifo_cost_layers`／`stock_transfers`／`stock_takes` 冇 DB 防護 | **實測**：`UPDATE fifo_cost_layers SET remaining_qty=4` → **UPDATE 1 成功**（9999 被 CHECK 擋，但合法值改得到）；`UPDATE stock_transfers SET status='completed'` → **UPDATE 1**；`UPDATE stock_takes SET status='approved'` → **UPDATE 1** | ✅ 成立（我實測確認） |
| 3 | 盤點差異用核准當下餘額 | **實測**：帳面 10、實盤 8 → 建單（`book_quantity` 落庫 = 10.0000）→ 期間 +5 入庫 → 核准 → **產生 -7.0000**（唔係 -2），靜默吞掉 +5 | ✅ 成立（我實測確認） |
| 4 | 負庫存倉 ΣFIFO ≠ 結餘 | **實測**：W2/P1 balance **-3.0000**、ΣFIFO **0.0000**；再盤點至 0 → 核准 → balance **0.0000** 但 ΣFIFO **3.0000**（2 層，unit_cost 10）→ **結餘同 FIFO 層雙向脫鉤，估值憑空 +30** | ✅ 成立（我實測確認，比佢講得更嚴重：連非負狀態都會被污染） |
| 5 | 測試對帳查詢 `quantity >= 0` 過濾 | **實測核對** `m00_us_004.rs:573` 確為 `where b.quantity >= 0 and b.quantity <> coalesce(l.quantity,0)` | ✅ 成立 |
| 6 | 出入庫冪等 | 核對 `docs/ac/M00-US-004.md`：AC／DoD **只要求調貨同盤點**冪等；出入庫冪等係 M06 POS 結帳先需要 | ⚠️ **降級為 LOW**（非 M04 契約違反，但建議 carry-in 去 M06） |
| 7 | OpenAPI 400 不可達 / query rejection text/plain | **實測**：malformed JSON → **422**；`?page=abc` → **400 text/plain**（對照 `catalog`、`identity` 同一問題 → **平台級舊問題**，非 M04 引入，但 M04 自己把 400 宣告成 JSON ErrorEnvelope，構成 M04 契約漂移） | ✅ 成立（部分屬系統性舊問題） |
| 8 | `unit_cost` 被列為 required | **實測**：解析簽入嘅 `openapi/openapi.json` → `StockMovementInput.required = ['warehouse_id','product_id','quantity','unit_cost']`；`StockTakeLineInput.required = [...,'unit_cost']`；`StockTakeLine.required` 亦含 | ✅ 成立 |
| 9 | 前端盤點沿用入庫成本（預設 0.00） | **實測（截圖）**：`InventoryPage.tsx:65 useState("0.00")`、`:148` 盤點送出同一 `unitCost` → 盤盈 0 成本層；`latest_cost` fallback 對 UI 永遠不可達 | ✅ 成立 |
| 10 | 冪等重播唔比對 payload | 讀碼確認（`repository.rs:562-575` 直接回舊單） | ✅ 成立 |
| 11 | `page` 溢位 | **實測**：server log 顯示 **panic**：`crates/lt-inventory/src/repository.rs:1065: attempt to multiply with overflow`，client 收到 `RemoteDisconnected`（debug）；release 下會回捲成負 OFFSET → 500 | ✅ 成立（實際比佢估計更差：debug 直接 panic） |
| 12 | CI 冇 openapi drift gate | 讀 `ci.yml:61-72` 確認只就地覆寫 + 上傳 artifact，**冇 `git diff --exit-code`** | ✅ 成立 |

### 6.3 其他可疑點嘅結論

| 可疑點 | 結論 |
|---|---|
| 作者 log 聲稱 `openapi_reproducible_diff_exit=0` | ✅ 我重跑同樣係 0（spec 冇 stale） |
| 作者聲稱「`1201 存貨資產` 未對帳」 | ✅ **誠實聲明，正確**。但要留意 **AC-5 字面要求**「全組織存貨總估值 … **等於會計科目 1201 存貨資產**」→ 嚴格講 M04 單獨無法自證此句，**必須 carry-in 去 M05／US-011**，並在 M05 完成時補對帳證據 |
| 作者聲稱「結餘只可由 ledger trigger 更新」 | ⚠️ **過度宣稱**：trigger 只保護 UPDATE/INSERT/DELETE；**INSERT ledger 本身開放**、**TRUNCATE 繞過**、**GUC 可繞過**。呢句要改成準確描述 |
| 前端 6 個測試是否足夠 | 測試只覆蓋 `inventoryListPath` 2 個路徑函式；**UI 互動零測試**（本次由我 E2E 補上，但 repo 內仍然冇） |
| `docs/backlog.md` M00-US-004 仍 `PENDING` | 交付時必須同步（我無權改 `docs/**`） |

---

## 7. 問題清單（分級 ＋ 具體修法）

> 分級：**BLOCKER** = 令 US 唔可以收；**MEDIUM** = 核心承諾（帳本不可變／雙重守恆／契約準確）有破口，交付前必修；**LOW** = 品質／一致性，可排下一輪。
> 本次審核 **無 BLOCKER**（5 條 AC、5 條 DoD 全部實測通過、禁改區無違規、冇假綠測試）；**10 條 MEDIUM、7 條 LOW**。

### MEDIUM（10 條 — 建議全部修完再收）

| # | 位置 | 問題 | 影響 | 建議修法 |
|---|---|---|---|---|
| **M-01** | `crates/lt-inventory/migrations/0001_inventory_init.sql:30-37, 51-65` | `stock_ledger` 只保護 UPDATE/DELETE，**INSERT 完全開放**；`stock_ledger_balance_projection` 會把任何 INSERT 投影成結餘 | 實測：raw INSERT → 結餘憑空 +1000、**無 FIFO 層、無 outbox 事件** → 估值失真、DoD-5「每次變動觸發事件」失效、`balance ≠ ΣFIFO` | 改用 `SECURITY DEFINER append_stock_ledger(...)` 唯一寫入通道 ＋ `REVOKE INSERT ON stock_ledger FROM public`；或加與餘額同款 GUC guard |
| **M-02** | `0001_inventory_init.sql:67-79` | `fifo_cost_layers` **完全冇 trigger** | 實測 `UPDATE fifo_cost_layers SET remaining_qty=4` → **UPDATE 1 成功**：可靜默改寫 FIFO 成本／估值而**零流水、零事件** | 加 `before update or delete … for each statement` reject trigger（對齊 ledger 做法） |
| **M-03** | `0001_inventory_init.sql:81-124` | `stock_transfers` / `stock_takes` 嘅 `status` 同明細行可直接 UPDATE | 實測 `UPDATE stock_transfers SET status='completed'` → **UPDATE 1**（零流水嘅「假完成」）、`UPDATE stock_takes SET status='approved'` → UPDATE 1 → **單據狀態機喺 DB 層無護欄** | 為 status 加 guard trigger（只允許由受保護路徑改變）；或收斂成 `SECURITY DEFINER` 狀態轉移函式 |
| **M-04** | `crates/lt-inventory/src/repository.rs:942-955`（核准時用 `current` 而非 `line.book_quantity`） | 盤點差異以「核准當下結餘」計算，`stock_take_lines.book_quantity`（migration:120 有存）**從未被引用** | 實測：帳面 10／實盤 8，期間 +5 入庫 → 核准產生 **-7**（而非 -2），靜默吞掉 +5；盤盈／盤虧歸因失真 | 核准時以鎖定後結餘重算並落 `approved_book_quantity`，或明確拒絕「帳面已變動」的盤點單（回 409 並提示重盤） |
| **M-05** | `crates/lt-inventory/src/repository.rs:349-358, 705-715, 973-978` ＋ `crates/lt-api/tests/m00_us_004.rs:573` | 負庫存倉缺口唔建互補成本層 → **Σ(FIFO 剩餘) ≠ 結餘**；而唯一對帳測試又以 `b.quantity >= 0` 過濾，**掩蓋咗呢個洞** | 實測：W2/P1 -3.0000 而 ΣFIFO 0.0000；盤點至 0 後 **balance 0.0000 但 ΣFIFO 3.0000**（估值憑空 +30）→ 雙重守恆在允許負庫存的倉全毀 | 缺口要補「無成本／估值調整層」令 `Σ(層) ≡ 結餘` 恆成立；並把測試對帳查詢改成全量比對 ＋ 加一個負庫存情境專門測試 |
| **M-06** | `crates/lt-inventory/src/repository.rs:1065`（`offset = (page - 1) * page_size`）、`models.rs:42-49, 58-65` | `page` **冇上限** → i64 溢位 | 實測：`?page=9223372036854775807&page_size=100` → server **panic**（`attempt to multiply with overflow`，debug）；release 下回捲成負 OFFSET → **HTTP 500** | `page` 加上限（例如 `min(1_000_000)`）或 `checked_mul` + saturating；`list_ledger`／`list_layers` 同步 |
| **M-07** | `crates/lt-api/src/routes/inventory.rs:30-40, 62, 96, 140, 179, 268` ＋ `openapi/openapi.json` | **契約漂移（a）**：`POST /receipts`、`/issues`、`/transfers`、`/stock-takes` 宣告 400，但 body parse → **422**（實測），400 **永不可達**；**（b）** `GET /inventory/stock?page=abc` 實測回 **400 text/plain**（非 ErrorEnvelope），但 spec 宣告 body = `lt_core::ErrorEnvelope` | 生成型 client 會按錯誤狀態碼／錯誤 body 分支；`routes/mod.rs:84` 自稱「絕不洩漏 text/plain」喺 M04 端點上不成立 | POST 端點改宣告 422（或將 parse 錯誤拆成獨立 400 碼）；為 `Query` extractor 加 rejection → ErrorEnvelope handler（平台級一次過修 M02/M03/M04） |
| **M-08** | `crates/lt-inventory/src/models.rs:126, 173`（`Option<Decimal>` + `#[schema(value_type = String)]`）→ `openapi/openapi.json` | utoipa `value_type` override 令 **optional 欄位被列為 required**（實測 `StockMovementInput.required` 含 `unit_cost`；`StockTakeLineInput.required` 含 `unit_cost`；`StockTakeLine.required` 含 `unit_cost`） | (a) `POST /issues` 契約逼 client 必送 `unit_cost`，但 server 完全忽略；(b) `POST /stock-takes` 標必填 → server 嘅 `latest_cost` fallback **對合約 client 不可達** | 改 `#[schema(value_type = Option<String>)]`；或喺 `Option` 欄位加 `#[serde(default)]` ＋ 明確排除於 required |
| **M-09** | `web-admin/src/pages/InventoryPage.tsx:65, 148`（`useState("0.00")` → 盤點送出同一 `unitCost`） | 「入庫單位成本」欄位（預設 0.00）**同時**被當作盤點單 `unit_cost` 送出 → 盤盈以 **0 成本**入帳並建 0 成本 FIFO 層 | 估值（1201）靜默低估；server `latest_cost` fallback 永不生效 | 盤點表單改用獨立欄位，未填就**唔送** `unit_cost`（讓 server fallback），或強制盤盈必須填正數成本 |
| **M-10** | `0001_inventory_init.sql:51-65`（`current_setting('inventory.ledger_write', true)`）＋ trigger 只覆蓋 row-level DML | 「資料庫層禁止直接改餘額」護欄**可繞過**：(a) `SET LOCAL inventory.ledger_write='on'` → UPDATE 餘額**成功**（實測 `UPDATE 11`）；(b) **`TRUNCATE warehouse_stock_balances` 成功**（row trigger 唔覆蓋 TRUNCATE）；(c) `TRUNCATE stock_ledger CASCADE` 成功（只係被 `fifo_cost_layers` FK 意外擋住，會 cascade 清掉成本層而結餘殘留 → 「可由流水重算」被永久摧毀且無痕跡） | 護欄對「持有 DB 憑證／SQL 注入」級攻擊者形同虛設；實測 `SET LOCAL` 後 UPDATE 餘額成功 | 收斂寫入權限（最小權限角色 + `REVOKE`）；GUC 改用「由 `SECURITY DEFINER` 函式內部設定、且檢查 `current_user`」；加 `BEFORE TRUNCATE` statement trigger 拒絕 TRUNCATE |

### LOW（7 條）

| # | 位置 | 問題 | 建議 |
|---|---|---|---|
| **L-01** | `.github/workflows/ci.yml:61-72` | 簽入嘅 `openapi/openapi.json` **冇 drift 守門**：CI 只就地覆寫再上傳 artifact，冇 `git diff --exit-code`；M04 兩個 OpenAPI 測試亦只驗記憶體 spec | CI 加 `git diff --exit-code openapi/openapi.json`；加一個測試比對簽入檔 vs 生成結果 |
| **L-02** | `crates/lt-inventory/src/repository.rs:361-451` | 出庫／入庫**冇冪等鍵**（AC／DoD 未要求，係 M06 POS 前置） | carry-in 去 M06 開工前：加 `idempotency_key` + 唯一約束 |
| **L-03** | `repository.rs:562-575`（create_transfer）、`:853-870`（create_stock_take） | 冪等重播**唔比對 payload**：同一 key 帶唔同明細重播 → 回舊單（201）而唔係 409 | 命中既有 key 時比對 source/destination/lines，不一致回 409 |
| **L-04** | `repository.rs:193, 252` | 兩處新 `#[allow(clippy::too_many_arguments)]` | 改用參數結構體（`LedgerInput` / `LayerInput`），移除 allow |
| **L-05** | `crates/lt-identity/src/permissions.rs:43` vs `crates/lt-api/src/middleware.rs:104` | `stock:adjust` 標籤寫「盤點調整」，但同一權限碼守護 `/receipts`、`/issues`、`/stock-takes*` | 標籤改「入出庫與盤點調整」或拆兩個權限碼 |
| **L-06** | `repository.rs:1065`（`sum(remaining_qty * unit_cost)`）vs `stock_ledger.unit_cost/total_cost` `numeric(19,4)` | `valuation` 8dp、數量 4dp；**「全組織估值 == Σ ledger total_cost」在數學上唔可能精確相等**（每層最多 ±0.0001 殘差）→ AC-5「100% 守恆」只能近似 | 明確定義精度規則（統一 numeric scale 或改用 `numeric(19,6)`），並在 M05 對帳容差內說明 |
| **L-07** | `docs/backlog.md:49` | M00-US-004 狀態仍 `PENDING`（作者未更新；`docs/**` 我無權改） | 交付時同步 backlog 狀態（並連同 `reports/M00-US-004-implementation.md` 更新「結餘只可由 ledger trigger 更新」嘅過度宣稱） |
| **L-08** | `crates/lt-inventory/`（crate 內 0 個單元測試） | DoD-3 字面要求「**單元**與整合測試」，實際全部測試集中喺 `lt-api` 整合測試 binary | 把純邏輯（例如 FIFO 分層計算、數量正規化、冪等 payload 比對）抽成 crate 內單元測試 |

---

## 8. 限制與聲明

1. **我只改咗 `reports/M00-US-004-review.md`**。冇改任何 code／migration／docs／前端／openapi／CI；冇 `git add/commit/push/stash`；冇刪檔。
2. 探測環境已清理：停咗自己起嘅 `lt-server`（127.0.0.1:18080）同 vite dev server；**drop 咗自建嘅 probe 庫 `lemon_probe_us004`**；臨時腳本／截圖留在 `/tmp`（見 §3.8）。
3. **冇安裝任何新外部套件**（playwright npm 安裝被環境攔截）；E2E 改用本機已快取嘅 Chromium + 自寫 CDP 腳本。
4. **E2E 未走登入表單**（注入 bearer token）；登入流程屬 M01/M02 範圍。
5. **冇跑作者 log 對應嘅原始指令**（TDD red/green 等），因為作者 log 唔算證據；我改為直接驗現況。
6. **本 worktree 內 `docs/**` 兩份檔案（`orca-run.md` 04:13、`trust-log.md` 03:16）嘅改動者未能百分百判定**（內容判斷為 coordinator 側），已列 §2 待 coordinator 確認。
7. 審核只覆蓋 M04（`lt-inventory`、`routes/inventory.rs`、M04 前端頁、`error_envelope.rs` 一條授權修改、CI 兩行）；M02/M03/lt-catalog 既有實作只在判斷是否 M04 引入時引用。
8. 併發數字係本機單機實測（60 併發真 HTTP ＋ 互鎖壓力），**唔等於**壓測級 soak test。
9. `1201 存貨資產` 對帳 **本次無法驗證**（M05 未落地），必須 carry-in 去 M05／US-011。

---

## 9. 結論

- **需求對帳**：R1 ✅ / R2 ✅ / R3 ⚠️（附條件，carry-in M05）/ R4 ✅ ＋ AC-1…AC-5 全 ✅ ＋ DoD-1…DoD-5 全 ✅（R-ID 覆蓋率 4/4、AC 5/5、DoD 5/5）。
- **品質門檻**：fmt / clippy / 測試 / 前端 / Redocly / OpenAPI 可重現性 / 假綠掃描 **全部我自己重跑並全綠**；瀏覽器 E2E **15 項全綠（含截圖）**；60 併發 **零超賣、零死鎖**。
- **禁改區**：無違規（`docs/**` 兩檔待 coordinator 確認來源）。
- **但**：DB 層「不可變／禁止直接改餘額」嘅保證有 **4 個可實測嘅破口**（ledger 可直接 INSERT 造結餘、FIFO 層可直接改、單據 status 可直接改、TRUNCATE／GUC 繞過）；**負庫存倉嘅 FIFO 雙重守恆實測已被打破**（balance 0 但 ΣFIFO 3）；**盤點差異喺並行變動下語意失真**（-7 而非 -2）；**OpenAPI 有兩處真契約漂移**（不可達的 400、optional 欄位被列 required）；**`page` 溢位可以令 server panic**；**前端盤點會用 0 成本入帳**。
- **判定**：依 Gate 4 規則（**契約漂移即 failed**），本 US 判定 **failed**；請作者按 §7 的 **10 條 MEDIUM** 修補（每條都有檔案:行號 + 修法），LOW 7 條可排下一輪；修完請重跑 §3 全部命令再送覆核。**AC／DoD 本身全部達成，唔需要重做功能，只係補防護、補精度、補契約。**
