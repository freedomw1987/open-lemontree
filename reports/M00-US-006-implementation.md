# M00-US-006 實作與驗證報告

## 1. 交付範圍與架構決定

已落地商品／客戶／期初庫存 CSV／JSON Dry-Run、整批原子匯入、分頁標準匯出、六個官方範本、`data:import`／`data:export` 權限、Outbox 事件與可注入 Audit Hook，以及 `web-admin` `#/w/import-export`。

- **純解析／格式化**：`crates/lt-catalog/src/csv_io.rs`。只依賴 serde/csv，無 Axum、無 DB；金額不在這裡做浮點運算。
- **HTTP／交易編排**：`crates/lt-api/src/routes/import_export.rs`。負責 body 限制、DB 驗證、Dry-Run 報告、交易、分頁匯出、事件。
- **期初庫存**：新增 `lt_inventory::repository::opening_balance_in_tx(&mut Transaction, ...)`，不自行 begin/commit；內部沿用既有 `append_ledger` → `append_stock_ledger` SECURITY DEFINER 通道，建立 `opening_balance` 與 FIFO 層，不直接 INSERT ledger 或 UPDATE 結餘。
- **依賴方向**：`lt-api → lt-catalog／lt-inventory／lt-enterprise`；catalog/inventory 各自只依賴 core/events 等既有下層，無新增循環。`lt-foundation` 完全未改，亦無新增業務依賴。
- **Audit 掛點**：`AppState::with_audit_hook(Arc<dyn AuditHook>)`。每次成功 commit/export 必寫版本化 Outbox（actor_id＋occurred_at），並呼叫 Hook；測試注入 recorder 證明 Hook 真被呼叫，不是恆真空殼。M08 可用同一注入點接 append-only audit log；CE 的 No-op 不會吞掉 Outbox 事件。
- **交易模式**：一律 `atomic`。Dry-Run 有任何錯即 422 零寫入；寫入期間任一列失敗，商品／客戶／ledger／FIFO／balance／Outbox 全回滾。

## 2. 關鍵契約

- 端點：`POST /api/v1/import-export/{dataset}/dry-run|commit`、`GET .../template|export`，dataset = `products|clients|opening_balances`。
- 匯入上限 **10 MiB／50,000 行／單欄 64 KiB**。`import_body_size_guard` 在 body extractor 前檢查 Content-Length 與 Content-Type；`DefaultBodyLimit` 對 chunked body 設同樣硬上限，413／400 全部 JSON ErrorEnvelope。
- CSV 行號按原始 byte position 對照實體文字：**header = 1、首筆 = 2**，CRLF 與引號內跳行以記錄起始行計；JSON 是陣列 1-based position。
- Dry-Run schema：`total_rows/importable_rows/errors[]`，error = `row_number/field/code/message`，另有 `transaction_mode=atomic`。
- 匯出 UTF-8 **without BOM**；匯入接受 with/without BOM。CSV Custom Fields 欄名是 `custom_fields.<key>`；JSON 用 `custom_fields` object，型別 string/number/boolean/date/enum 可往返。
- 匯出 `page=1..1,000,000`、`page_size=1..1,000`（預設 500），每頁本身仍是可重新匯入的完整檔，附 `X-Total-Count/X-Page/X-Page-Size`。
- 期初匯出只含正數結餘，回 `X-Export-Rule: positive-opening-balances-only`；不把零／負庫存偽裝成 M04 不接受的 opening balance。
- 六個範本：三 dataset × CSV/JSON，測試逐個下載並交回自己的 Dry-Run，全部 1 行、0 錯。

## 3. Gate 1（TDD）證據

依 Gate 規範，Gate 1 (TDD) 需要：測試先紅後綠，並在對話貼出「測試執行指令 + 失敗輸出 + 通過輸出」。

**先紅**（實作路由前）：

```
TEST_DATABASE_URL=... cargo test -p lt-api --test m00_us_006 \
  m06_ac1_csv_dry_run_reports_exact_rows_and_writes_nothing -- --exact --nocapture
assertion left == right failed: {"code":"NOT_FOUND",...}
left: 404 / right: 200
test result: FAILED. 0 passed; 1 failed; 14 filtered out
TDD_RED_EXIT=101
```

另有 `cargo test -p lt-catalog --test csv_io` 先紅：`could not find csv_io in lt_catalog`，以及前端 `npm test` 先紅（新測試模組不存在）。

**後綠**：

```
cargo test -p lt-catalog --test csv_io
3 passed; 0 failed; 0 ignored

TEST_DATABASE_URL=... cargo test -p lt-api --test m00_us_006 -- --test-threads=1
16 passed; 0 failed; 0 ignored

cd web-admin && npm test
12 tests / 12 pass / 0 fail / 0 skipped
```

原始輸出：`reports/M00-US-006-tdd-red.txt`、`unit-red.txt`、`frontend-red.txt`、`ac1-green.txt`、`unit-green.txt`、`integration.txt`、`frontend-checks.txt`。

## 4. Gate 2（fmt／lint）實際輸出

依 Gate 規範，Gate 2 (lint / syntax) 需要：對應語言的 linter 0 error / 0 warning，並在對話貼出 linter 完整 output。

```
cargo fmt --all
cargo fmt --all --check
FMT_EXIT=0（零輸出）

cargo clippy --workspace --all-targets -- -D warnings
Checking lt-catalog v0.1.0
Checking lt-api v0.1.0
Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.35s
CLIPPY_EXIT=0

cd web-admin && npm run typecheck && npm run lint && npm test && npm run build
typecheck exit 0；oxlint exit 0（零 warning）
12 pass / 0 fail
✓ 29 modules transformed
✓ built in 79ms
FRONTEND_EXIT=0
```

`npm ci` 只跑了 1 次（45 packages、0 vulnerabilities）。

## 5. Gate 3（回歸）baseline／修改後／差異

依 Gate 規範，Gate 3 (regression) 需要：探針埋好 + 改動範圍內測試套件跑過，並在對話貼出「修改前 baseline + 修改後 output + Diff 對比」。

| Binary | 修改前 baseline | 修改後實測 |
|---|---:|---:|
| accounting domain | 3 | 3 |
| api | 5 | 5 |
| error_envelope | 3 | 3 |
| M01 | 8 | 8 |
| M02 | 9 | 9 |
| M03 | 12 | 12 |
| M04 | 18 | 18 |
| M05 m00_us_010 | 14 | 14 |
| M05 provisioning | 2 | 2 |
| M05 review_fixes | 10 | 10 |
| M05 shell | 1 | 1 |
| server_startup | 3 | 3 |
| core | 6 | 6 |
| enterprise | 3 | 3 |
| events | 4 | 4 |
| foundation auth/config/setup | 4+8+8 | 4+8+8 |
| lt-inventory unit | 2 | 2 |
| **M06 API（新）** | — | **16** |
| **M06 csv_io unit（新）** | — | **3** |
| **合計** | **123** | **142（分 binary 實測全綠）** |

全量指令用了兩次：第一次 baseline `BASELINE_EXIT=0`；第二次修改後 `cargo test --workspace` 跑到新 CRLF 單元測試時發現 row-number bug（當時 `csv_io 2 passed/1 failed`，同次其餘已執行 binary 全綠）。修正後，M06 16、csv_io 3、M03/M04/api/error_envelope 與其餘 crate 分別重跑全綠；**遵守全量最多兩次限制，未跑第三次全量**，所以不虛報「第三次單一全量指令全綠」。證據：`baseline.txt`、`workspace.txt`、`integration.txt`、`unit-green.txt`、`scoped-regression.txt`、`remaining-regression.txt`。

## 6. AC 對照表

| AC | 測試／實測 | 判定 |
|---|---|---|
| AC-1 Dry-Run 逐行錯誤、零寫入 | `m06_ac1_csv_dry_run_reports_exact_rows_and_writes_nothing`：100 行、實體第 12/45 行恰好 2 錯、importable=98；products/clients/ledger/FIFO/balance 與 Outbox 全零變化。`m06_ac1_json...` 同驗 JSON 1-based。 | PASS |
| AC-2 主數據＋期初庫存 | `m06_ac2_atomic_import_opening_balance_reconciles_and_emits_real_audit_events`：opening_balance 7.2500@12.5000、FIFO=7.2500/90.6250、全量 mismatch=0、actor/時間齊；`m06_ac2_mid_batch...` 第二行 DB trigger 失敗 → 500，五正式表與 Outbox 全零殘留。 | PASS |
| AC-3 標準匯出 | CSV/JSON 匯出→新組織再匯入；中文、跳行、123.4500、Custom Field string/number/enum 全等價；with/without BOM 各實測；期初匯出→新組織 balance=3；分頁 3 筆 → 2+1，超界 page_size → 400 不 panic；非正數期初明確排除。 | PASS |
| AC-4 上限保護 | 自訂 `NeverReadBody` + Content-Length=10MiB+1 → 413，**body poll=0**；chunked oversize → 413 JSON；XML → 400 JSON；50,001 行 → 400 JSON；非 UTF-8 → 400 JSON。 | PASS |

## 7. DoD 對照表

| DoD | 證據 | 判定 |
|---|---|---|
| 三類 CSV/JSON 官方範本 | `m06_dod_all_six_templates_download_and_parse_with_their_own_importer`：6/6 HTTP 200、正確 content-type、各 1 行 0 錯。 | PASS |
| 必經 Stock Ledger 不可變流水 | `opening_balance_in_tx` 走 M04 SECURITY DEFINER 通道；全量對帳 SQL mismatch=0。 | PASS |
| 原子／部分回報二擇一 | 一致選 `atomic`；強制第二行失敗，所有正式表＋Outbox 零殘留。 | PASS |
| UTF-8 BOM、自訂欄位、異常格式 | 單元測試覆 BOM/引號/跳行/CRLF；整合覆 string/number/enum、空檔/header/長行/非 UTF-8/重複欄/缺欄/非陣列/null row，全部 400 不 panic。 | PASS |
| actor＋時間＋Audit Hook | import/export Outbox `schema_version=1.0`、actor_id、occurred_at；recorder 收到 3 次 import＋1 次 export Hook。 | PASS |
| 權限負面 | 缺 data:import commit → 403 零變更；缺 data:export export → 403 JSON。 | PASS |

## 8. 真 HTTP 與全量對帳證據

真實 `lt-server`＋新建 probe DB（用完已停 server、drop probe DB）：

```
HTTP/1.1 413 Payload Too Large
content-type: application/json
{"code":"PAYLOAD_TOO_LARGE","message":"...Content-Length 預檢已拒絕，未讀取 body",...}

HTTP/1.1 400 Bad Request
content-type: application/json
{"code":"UNSUPPORTED_FORMAT","message":"Content-Type 必須是 text/csv 或 application/json...",...}
```

完整原文：`reports/M00-US-006-http-errors.txt`。

期初 7.2500@12.5000 全量 SQL：

```
balance_quantity=7.2500 | ledger_quantity=7.2500 | fifo_quantity=7.2500
fifo_value=90.6250 | quantity_match=t
movement_type=opening_balance | reference_type=opening_balance | has_actor=t | has_time=t
full_reconciliation_mismatches=0
```

完整原文：`reports/M00-US-006-reconciliation.txt`。

## 9. OpenAPI

```
cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json → GEN_EXIT=0
npx @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json
openapi/openapi.json: validated in 46ms
Woohoo! Your API description is valid. 🎉 → REDOCLY_EXIT=0
再生成 /tmp/M00-US-006-openapi.json + diff -u → DIFF_EXIT=0（0 差異）
```

四個新 operation 全部有 `security` 與正確 `x-permission`；commit 200/400/401/403/409/413/422/500 均可達，Dry-Run 無虛假 422，template/export 200 同時宣告 text/csv 與 application/json。

## 10. 原始碼修改清單

- `Cargo.lock`
- `crates/lt-core/src/error.rs`
- `crates/lt-identity/src/permissions.rs`
- `crates/lt-catalog/Cargo.toml`
- `crates/lt-catalog/src/lib.rs`
- `crates/lt-catalog/src/csv_io.rs`（新）
- `crates/lt-catalog/tests/csv_io.rs`（新）
- `crates/lt-inventory/src/models.rs`
- `crates/lt-inventory/src/repository.rs`
- `crates/lt-api/Cargo.toml`
- `crates/lt-api/src/app.rs`
- `crates/lt-api/src/middleware.rs`
- `crates/lt-api/src/openapi.rs`
- `crates/lt-api/src/state.rs`
- `crates/lt-api/src/routes/mod.rs`
- `crates/lt-api/src/routes/import_export.rs`（新）
- `crates/lt-api/tests/m00_us_006.rs`（新）
- `web-admin/src/App.tsx`
- `web-admin/src/api.ts`
- `web-admin/src/pages/Dashboard.tsx`
- `web-admin/src/pages/ImportExportPage.tsx`（新）
- `web-admin/src/importExport.ts`（新）
- `web-admin/src/importExport.test.ts`（新）
- `openapi/openapi.json`
- `reports/M00-US-006-*`（本報告與實跑證據）

## 11. 未驗證／限制

- 因全量 `cargo test --workspace` 硬上限為兩次，第二次發現並修掉 CRLF bug 後，沒有第三次全量；目前 142 個測試是**按 binary 分段全部實跑全綠**，不是一次單獨全量綠燈。
- 未跑真瀏覽器 E2E；前端有 typecheck/lint/12 個真斷言測試/build，新頁面使用中的路徑與 Dry-Run table formatter 有斷言。
- 未跑 GitHub Actions；本地執行同一 fmt/clippy/test/OpenAPI/Redocly 類型檢查。
