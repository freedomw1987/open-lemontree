# M00-US-011 R2 — F-HIGH-2 收口證據

## 1. 判定與方案 A

**F-HIGH-2 已關閉：runtime 不能再自行簽發 `inventory_movement_documents` 作為自證憑證。**

直接修改本輪新增、未入 main 的 `crates/lt-purchasing/migrations/0002_dual_write_invariants.sql`，不另開 0003，因為這是同一個未發佈硬化檔的最終形態，可避免留下「先開放、再收回」的多餘 migration 路徑。

方案 A 的具體實作：

1. `REVOKE EXECUTE register_inventory_movement(jsonb) FROM lt_app`；PUBLIC 同樣無權。
2. 原 `append_stock_ledger` 改名為只供 definer 使用的 `append_stock_ledger_engine`，runtime／PUBLIC 不可執行。
3. 新 `append_stock_ledger` wrapper 是唯一的 marker 簽發入口：
   - 正路以 nil UUID 請求內部簽發；wrapper 產生 reference UUID、建立 marker、呼叫 engine，再把 `ledger_id` 綁到真實流水。
   - caller 自帶非 nil reference 時，必須已有 `issued_by='append_stock_ledger'` 且 org／type／warehouse／product 相符的 marker，否則 raise。
   - `register_inventory_movement` 只由 definer 在 wrapper 內呼叫；application repository 不再預先註冊。
4. marker 的 `issued_by` 是 DB 固定值，不是 caller 參數；`ledger_id` 有 unique FK。
5. COMMIT 守衛對 receipt／issue／opening_balance 改為要求 `issued_by='append_stock_ledger'` **且 `ledger_id == 實際 stock_ledger.id`**，不再 `else v_ok := true` 無條件放行。

沒有使用任何 client 可設定的 GUC。

### M04 是否需要強制 journal？

**沒有擅自把 M04 receipt／issue 改成開 1201 journal。** M04 正路本來就不屬雙帳本過帳範圍；貿然加分錄會改變其他 story 的會計語意。今輪第二道閉合是「內部 marker ↔ 實際 ledger UUID」的一對一閉合，而不是虛構 M04 journal。API 的 `stock:adjust` RBAC 與倉庫 scope 維持原實作；DB definer append 仍是受控寫入原語，不能被誤當成 API 權限層。

## 2. Gate 1 — 先紅後綠

依 Gate 規範，Gate 1 (TDD) 需要：測試先紅後綠，並在對話貼出「測試執行指令 + 失敗輸出 + 通過輸出」。

紅燈（未修實作）：

```text
cargo test -p lt-api --test m00_us_011_review_fixes \
  m09_f_high2_runtime_cannot_self_issue_movement_credentials -- --exact --nocapture

called `Result::unwrap_err()` on an `Ok` value: PgQueryResult { rows_affected: 1 }
test result: FAILED. 0 passed; 1 failed
```

即 runtime 的 `register_inventory_movement` 當時確實成功自簽一筆。

綠燈（最終）：

```text
running 4 tests
test m09_f_high1_runtime_fake_references_and_commit_bypass_leave_zero_residue ... ok
test m09_f_high2_runtime_cannot_self_issue_movement_credentials ... ok
test m09_dod3_fractional_valuation_and_midpoint_ties_stay_exact ... ok
test m09_f_med1_completed_allocations_and_cross_org_updates_are_rejected ... ok
test result: ok. 4 passed; 0 failed; 0 ignored
```

## 3. 必修測試 1 — 自簽／直插／隨機 reference 全擋且零殘留

`SET SESSION AUTHORIZATION lt_app` 實測：

```text
F_HIGH2_SELF_REGISTER ERROR: permission denied for function register_inventory_movement
F_HIGH2_DIRECT_MARKER ERROR: permission denied for table inventory_movement_documents
F_HIGH2_RANDOM_REFERENCE ERROR: stock ledger reference document not found or inconsistent: receipt
```

`has_function_privilege` 實測：

```text
lt_app.register_inventory_movement(jsonb) EXECUTE = false
PUBLIC.register_inventory_movement(jsonb) EXECUTE = false
```

攻擊後以下五表全部 **0 殘留**：`inventory_movement_documents`、`stock_ledger`、`fifo_cost_layers`、`journal_entries`、`journal_lines`。

正路額外斷言：API receipt 回 201；DB 恰有一張 `issued_by='append_stock_ledger' AND ledger_id IS NOT NULL` 的內部 marker，證明 COMMIT 閉合所需綁定真實存在。

## 4. 必修測試 2–4 — 正路、對帳、權限面

### 正路測試名與數字

| 範圍 | 測試 | 結果 |
|---|---|---|
| M04 收貨／出貨／期初／調撥／盤點 | `m00_us_004` 全 18 項 | **18/18** |
| M06 POS 結帳／退貨 | `m00_us_005a`＋`m00_us_005a_review` | **20＋18 全綠** |
| M09 收貨／退貨 | `m00_us_011` | **8/8** |
| Review hardening（含 F-HIGH-2） | `m00_us_011_review_fixes` | **4/4** |
| M03 期初匯入 | `m00_us_006`＋`m00_us_006_review_fixes` | **18＋1 全綠** |

### 對帳實測

```text
M09_FRACTIONAL_RECON fifo_formula=0.2781 account_1201=0.2781
                     balances=3.7500 signed_ledger=3.7500
                     unbalanced=0 mismatch=0
```

即混合收貨／退貨後 `Σround(remaining_qty*unit_cost,4) == 1201`、結餘 == 全量 ledger 重算、journal Σdebit == Σcredit。

### 權限面

自簽函式對 `lt_app`／PUBLIC 均為 false；正路 `append_stock_ledger` 仍可執行，但內部 `append_stock_ledger_engine` 不再開放 runtime，自帶隨機／自造 reference 會被 raise。

## 5. Gate 2／Gate 3 與全量逐 binary

依 Gate 規範，Gate 2 (lint / syntax) 需要：對應語言的 linter 0 error / 0 warning，並在對話貼出 linter 完整 output。

```text
cargo fmt --all --check                     exit 0（無 diff）
cargo clippy --workspace --all-targets -- -D warnings
    Checking lt-api v0.1.0
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.94s
```

依 Gate 規範，Gate 3 (regression) 需要：探針埋好 + 改動範圍內測試套件跑過，並在對話貼出「修改前 baseline + 修改後 output + Diff 對比」。

**Baseline 201 → 202 passed / 0 failed / 0 ignored**（只新增 F-HIGH-2 一個測試，既有無下跌；全量使用 1/2 次額度）。

| Binary | passed | Binary | passed |
|---|---:|---|---:|
| domain | 3 | api | 5 |
| error_envelope | 3 | m00_us_001 | 8 |
| m00_us_002 | 9 | m00_us_003 | 12 |
| m00_us_004 | 18 | m00_us_005a | 20 |
| m00_us_005a_review | 18 | m00_us_006 | 18 |
| m00_us_006_review_fixes | 1 | m00_us_010 | 14 |
| m00_us_010_provisioning | 2 | m00_us_010_review_fixes | 10 |
| m00_us_010_shell_provisioning | 1 | m00_us_011 | 8 |
| **m00_us_011_review_fixes** | **4** | server_startup | 3 |
| csv_io | 3 | core | 6 |
| enterprise | 3 | events | 4 |
| foundation lib | 2 | auth | 4 |
| config | 8 | setup | 8 |
| lt-inventory unit | 2 | lt-pos unit | 3 |
| lt-purchasing unit | 2 | **TOTAL** | **202** |

```text
OpenAPI regen → diff = 0
Redocly：validated in 58ms → Your API description is valid. 🎉
前端 typecheck / oxlint：exit 0，0 warning
前端 tests：16/16，0 fail
前端 build：31 modules transformed，exit 0
```

## 6. 其他 story 測試檔改動（逐項）

本輪只改兩個其他 story 測試檔；沒有放寬任何斷言：

1. `crates/lt-api/tests/m00_us_005a_review.rs`（約 1488–1503 行）
   - 原「runtime 受控函式可成功」fixture 使用自帶 `pos_sale`／隨機 reference；現改為合法 `receipt`＋nil reference，由 wrapper 內部簽發，並提供真實一層成本 JSON。
   - 理由：新契約禁止 caller 自簽／自帶假 reference。原斷言 `lt_app` 受控成功路徑必須成功、raw INSERT 必須被拒完全保留，且新 fixture 更符合正式 M04 正路。
2. `crates/lt-api/tests/m00_us_006_review_fixes.rs`（輸出行約 147 行）
   - 只把輸出文字加 `register_inventory_movement=denied`；grant arrays 回復為原本三個函式，沒有改任何 assertion。
   - 理由：新設計不再要求 runtime 擁有自簽函式 grant；正路 least-privilege receipt 由 definer 內部簽發，既有數量／成本／結餘斷言不變。

`m00_us_011_review_fixes.rs` 新增 `m09_f_high2_runtime_cannot_self_issue_movement_credentials`，含攻擊零殘留及正路 marker 綁定斷言。

## 7. 禁區與操作紀律

- 既有 migration `0001`～`0006`：逐檔 `cmp` byte-identical；只修改本輪未發佈的 `0002_dual_write_invariants.sql`。
- `docs/**`、`prototype/**`、`README.md`、`ENGINEERING.md`、根 compose、`.env*`、`.github/**`、`guides/**`、`pos-terminal/**`、`infra/**` 及指定治理檔：全部與 baseline 相同。
- 未跑 `docker compose`，未 `git add/commit/push/stash`，未刪檔；無指令超過 10 分鐘。
- 未做真瀏覽器 E2E／GitHub Actions 實跑；本地完整品質閘已實跑。

## 8. 本輪修改檔案

```text
crates/lt-api/tests/m00_us_005a_review.rs
crates/lt-api/tests/m00_us_006_review_fixes.rs
crates/lt-api/tests/m00_us_011_review_fixes.rs
crates/lt-inventory/src/repository.rs
crates/lt-purchasing/migrations/0002_dual_write_invariants.sql
reports/M00-US-011-review-high2.md
```
