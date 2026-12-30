# M00-US-011 Review 必修修正 — runtime reference／雙帳本不變式

## 1. 判定與修法

**F-HIGH-1、F-MED-1 均已修，AC-1～AC-4／DoD 回歸全綠。**

新 migration：`crates/lt-purchasing/migrations/0002_dual_write_invariants.sql`；既有 `0001`～`0006` 全部逐位元組不變。

採用「**即時文件驗證 ＋ COMMIT 前雙向閉合**」，而不是單純 revoke：

1. `stock_ledger` BEFORE INSERT 驗證 reference 存在、同組織、同類型，並核對倉庫／商品／數量／適用成本。
2. purchase／POS 貨流的 DEFERRED constraint trigger 要求 COMMIT 前文件已完成且連到同 source journal；因此先造 pending 單再繞過 M05 亦會全回滾。
3. `journal_entries` BEFORE INSERT 驗證 purchase／POS source 文件；DEFERRED trigger 要求文件實際連到該 journal，防止只寫金流不寫貨流。
4. M04 普通 receipt／issue／opening 原本沒有文件表，新增受控 `inventory_movement_documents` 與 `register_inventory_movement`；正常 API 先註冊再寫 ledger，所以**毋須撤銷正路 runtime 能力，亦沒有 GUC 後門**。
5. F-MED-1：completed `fifo_allocations` 不可變；新函式 `(organization_id,line_id,allocations)` 強制 org＋pending；舊 signature 對 runtime／PUBLIC 停用。

另外為滿足強制對帳公式，分數退貨改用「原 FIFO 層現值差額」，`remaining_value = round(remaining_qty*unit_cost,4)`；Rust／PG／前端 rounding 統一 half-away-from-zero。`status_after_return` 已接入實際退貨完成後的狀態核對，不再是只供測試的死碼。

## 2. F-HIGH-1 全掃描表

掃描指令：`rg -n -i 'grant\s+(execute|all)(\s+on\s+function)?\s+.*to\s+(lt_app|public)|grant\s+execute' crates/*/migrations/*.sql`。

| 函式 | 檔案／行號 | caller 提供的主要參數 | 驗證與風險判斷 | 處置 |
|---|---|---|---|---|
| `append_stock_ledger` | inventory `0003:10`、`0004:16`、`0005:159` | movement／reference type+id、qty、layers、cost | 舊版不驗 reference；現由 `inventory_validate_ledger_reference` 逐類核對，purchase／POS COMMIT 再核對完成文件＋journal | **已修** |
| `set_stock_transfer_status` | inventory `0003:11`、`0004:17` | transfer id、status | 無 caller 自報 reference 金額；原函式要求雙邊流水才可完成，狀態機仍在 | 唔需要改 |
| `set_stock_take_status` | inventory `0003:12`、`0004:18` | take id、status | 無 caller 自報 reference 金額；有差異時必須已有 count adjustment ledger | 唔需要改 |
| `append_purchase_return` | inventory `0006:64-70` | original PO、return reference、qty、layers | 舊版只驗原層；現同時驗真 return 行、原 PO、數量成本，COMMIT 必須 completed＋journal | **已修** |
| `append_journal` | accounting `0003:13` | source type/id、org、lines、amount | 舊版接受假 source；現即時驗 source 文件，COMMIT 驗文件反向 link；原有平衡／party／幣種檢查保留 | **已修** |
| `reverse_journal` | accounting `0003:14` | original journal、key、hash | 原函式已驗原分錄存在、同 org、不可重複紅沖，caller 不能自報金額 | 唔需要改 |
| `pos_insert_order` | pos `0002:134`、`0003:143` | order/lines/payment JSON、金額 | `0003` 已逐行核對 gross／discount／tax／shipping／total／payment；完成交易另驗帳本 | 唔需要改 |
| `pos_complete_sales_order` | pos `0002:135`、`0003:144` | order id、journal id | `0003` 已驗非 NULL、同單同 org、平衡、金額、聚合及 FIFO；COMMIT guard 再加反向 link | 唔需要改 |
| `pos_set_sale_line_cogs` | pos `0002:136` | line id、cogs、allocations | completed 後不可改；`pos_complete_sales_order` 核對 COGS／ledger／journal 聚合 | 唔需要改 |
| `pos_cancel_sales_order` | pos `0002:137` | order id | 只准 pending→cancelled，沒有自報金額或外部 reference | 唔需要改 |
| `pos_insert_sales_return` | pos `0002:138` | original order、return JSON、金額 | 原本只有 FK，org 可不一致；新函式鎖原單並強制同 org | **已修** |
| `pos_insert_sales_return_line` | pos `0002:139` | return/original line、qty、成本 | 原有防超退／原行對應；新 guard 再驗原銷售單與退貨單同 org | **已修** |
| `pos_restore_sale_line_quantity` | pos `0002:140` | line id、qty | DB guard 要求 refunded_quantity 精確等於退貨行合計 | 唔需要改 |
| `pos_set_return_journal` | pos `0002:141` | return id、journal id | journal source trigger＋COMMIT 雙向 link；原單更新只承認有行／ledger／journal 的退貨 | 唔需要改 |
| `pos_update_order_refunded` | pos `0002:142` | order id、status、amount | 原 guard 驗金額等於有效退貨、狀態與數量、必須有 FIFO＋journal | 唔需要改 |
| `purchasing_create_supplier` | purchasing `0001:488` | supplier JSON、org | 非帳本 mutation；既有長度／org／unique 檢查 | 唔需要改 |
| `purchasing_update_supplier` | purchasing `0001:489` | org、supplier id、JSON | 已有 org＋欄位檢查；軟刪除不改寫歷史 | 唔需要改 |
| `purchasing_delete_supplier` | purchasing `0001:490` | org、supplier id | 已有 org 檢查；有 PO 只准 soft delete | 唔需要改 |
| `purchasing_insert_receipt` | purchasing `0001:491` | PO/lines JSON、成本 | 已驗 supplier／warehouse／product／total；新 COMMIT guard 要求 received＋journal | 唔需要改（已由新 guard 加強） |
| `purchasing_complete_receipt` | purchasing `0001:492` | PO、journal | 原有非 NULL／同單同 org／平衡／金額／party／ledger／FIFO 交叉核對 | 唔需要改 |
| `purchasing_insert_return` | purchasing `0001:493` | original PO、return/lines、成本 | 新函式直接由原 FIFO 層計算並核對 allocation 數量與現值差額，不能自報另一成本 | **已修／加強** |
| `purchasing_set_return_allocations` | purchasing `0001:494`；新 `0002` | line、allocations；新版加 org | 舊版可改 completed 且無 org；新版只准同 org pending，舊 signature 對 runtime／PUBLIC 停用，guard 保護 completed | **已修** |
| `purchasing_complete_return` | purchasing `0001:495` | return、journal | 原有同單同 org／平衡／原 supplier／逐行及聚合 ledger／原層 allocations 核對 | 唔需要改 |
| `register_inventory_movement` | 新 purchasing `0002` | movement document、qty、cost | 新受控入口本身驗類型、正負號、org／warehouse／product；正路 receipt／issue／opening 必須先註冊 | **新增並已驗證** |

註：inventory `0002:311-313` 的歷史 PUBLIC grant 已由後續 migration revoke；最終 PUBLIC EXECUTE 仍為 false。沒有用 client 可設定的 GUC 作交易標記。

## 3. F-HIGH-1 偽造與零殘留實證

測試：`m09_f_high1_runtime_fake_references_and_commit_bypass_leave_zero_residue`，全部以 `SET SESSION AUTHORIZATION lt_app`。

```text
F_HIGH1_M04_FAKE_RECEIPT ERROR: stock ledger reference document not found or inconsistent: receipt
F_HIGH1_M04_FAKE_ISSUE ERROR: stock ledger reference document not found or inconsistent: issue
F_HIGH1_PURCHASE_FAKE_RETURN ERROR: purchase return reference document not found or inconsistent
F_HIGH1_FAKE_JOURNAL ERROR: journal source reference document not found or inconsistent: purchase_receipt
F_HIGH1_PENDING_COMMIT ERROR: stock ledger reference document is not completed with a matching journal: purchase_return
```

每次攻擊後，攻擊前後計數完全一致：`stock_ledger`、`fifo_cost_layers`、`purchase_orders`、`purchase_order_lines`、`purchase_returns`、`journal_entries`、`journal_lines` **殘留增加 = 0**。pending return＋真原層但未過帳的 COMMIT 路徑亦全回滾，不是只擋隨機 UUID。

正路回歸：M04 收貨／出貨／期初／調貨／盤點、M09 收貨／退貨、M06 POS 結帳／退貨全部通過（M04 18、M06 20＋18、M09 8）。

## 4. F-MED-1 實證

測試：`m09_f_med1_completed_allocations_and_cross_org_updates_are_rejected`。

```text
F_MED1_DIRECT_UPDATE ERROR: direct purchasing writes are forbidden; use SECURITY DEFINER purchasing functions
F_MED1_CONTROLLED_DIRECT_UPDATE ERROR: completed purchase return FIFO allocations are immutable
F_MED1_OLD_SIGNATURE ERROR: permission denied for function purchasing_set_return_allocations
F_MED1_CROSS_ORG ERROR: purchase return line organization mismatch
```

攻擊前後 `fifo_allocations` JSON 完全相同；正常 API 退貨流程成功，使用新版 org 參數在 pending 階段寫入實際 M04 allocations。

## 5. 對帳重驗（分數成本）

測試：`m09_dod3_fractional_valuation_and_midpoint_ties_stay_exact`，包含 `3 @ 0.1111` 退 `0.5` 及 tie `1.25 × 0.0002 = 0.0003`。

```text
M09_FRACTIONAL_RECON fifo_formula=0.2781 account_1201=0.2781
                     balances=3.7500 signed_ledger=3.7500
                     unbalanced=0 mismatch=0
```

即 `Σround(remaining_qty*unit_cost,4) == 1201`（4dp 精確）、全量 ledger 重算 == 結餘、每張 journal Σdebit == Σcredit。`remaining_value` 與公式亦一致。

## 6. 全量品質閘

依 Gate 規範，Gate 1 (TDD) 需要：測試先紅後綠，並在對話貼出「測試執行指令 + 失敗輸出 + 通過輸出」。

- 紅：新測試首跑 `0 passed / 3 failed`（fake reference、跨組織函式不存在、rounding tie 422）。
- 綠：最終 `m00_us_011_review_fixes: 3 passed / 0 failed`。
- 全量 `cargo test --workspace`：2/2 次。第一次兩個舊測試 fixture 需配合新契約（補 register grant、共享交易 fixture 用合法 `manual` source）；修正 fixture 後第二次全綠。

依 Gate 規範，Gate 2 (lint / syntax) 需要：對應語言的 linter 0 error / 0 warning，並在對話貼出 linter 完整 output。

```text
cargo fmt --all --check                    exit 0（無 diff）
cargo clippy --workspace --all-targets -- -D warnings
    Checking lt-api v0.1.0
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.23s
```

依 Gate 規範，Gate 3 (regression) 需要：探針埋好 + 改動範圍內測試套件跑過，並在對話貼出「修改前 baseline + 修改後 output + Diff 對比」。

**Baseline 198 → 最終 201 passed / 0 failed / 0 ignored**（新增 3，既有無下跌）。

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
| **m00_us_011_review_fixes** | **3** | server_startup | 3 |
| csv_io | 3 | core | 6 |
| enterprise | 3 | events | 4 |
| foundation lib | 2 | auth | 4 |
| config | 8 | setup | 8 |
| lt-inventory unit | 2 | lt-pos unit | 3 |
| lt-purchasing unit | 2 | **TOTAL** | **201** |

```text
前端 typecheck / oxlint：exit 0，0 warning
前端 tests：16/16，0 fail
前端 build：31 modules transformed，exit 0
OpenAPI regen → diff：0
Redocly：validated in 60ms → Your API description is valid. 🎉
```

## 7. AC／DoD 回歸表

| 項目 | 結果 | 證據 |
|---|---|---|
| F-HIGH-1 | PASS | fake M04 receipt／issue、fake purchase return、fake journal、pending COMMIT 全 raise；逐表零殘留 |
| F-MED-1 | PASS | 直改／definer 直改／舊 signature／跨 org 全 raise；正常退貨成功，原 JSON 不變 |
| AC-1 供應商 | PASS | CRUD、409、軟刪除、歷史 AP 追溯，M09 8 tests 全綠 |
| AC-2 原子收貨 | PASS | 多行 4dp、FIFO＋journal＋outbox、中途失敗零殘留、30 併發一單 |
| AC-3 原層退貨 | PASS | 原 PO 原層成本、狀態機、冪等、防超退；分數現值差額精確 |
| AC-4 查詢追溯 | PASS | filter／pagination／總成本／ledger／journal 連結 |
| DoD-1 金額 | PASS | 無浮點；tie rounding 三方一致 |
| DoD-2 冪等原子 | PASS | M04→M05→complete→COMMIT 全閉合；pending 不可繞過 |
| DoD-3 對帳 | PASS | 公式剩餘值 == 1201；ledger == 結餘；借貸平衡 |
| DoD-4 測試／列表 | PASS | 201 Rust＋16 frontend；CRUD／filter／pagination 無回歸 |
| DoD-5 事件／audit | PASS | 原 Outbox 路徑無改動；CE Audit No-op 聲明不變 |

## 8. Deadlocks、禁區與限制

- `pg_stat_database.deadlocks`：修正前後均為 **15**；reviewer 報告中的 15 是 worktree 既有累計值，**本 task 新增 = 0**。
- `docs/**`、`prototype/**`、`README.md`、`ENGINEERING.md`、根 compose、`.env*`、`.github/**`、`guides/**`、`LICENSE`／`CONTRIBUTING.md`／`SECURITY.md`／`CODE_OF_CONDUCT.md`、`pos-terminal/**`、`infra/**`：全部與 baseline 相同。
- 既有 migration `0001`～`0006`：逐檔 `cmp` 全部 byte-identical；硬化只加新 `0002_dual_write_invariants.sql`。
- 未跑 `docker compose`，未 `git add/commit/push/stash`，未刪檔；全量次數 2/2，無指令超過 10 分鐘。
- 未做真瀏覽器 E2E／GitHub Actions 實跑；前端四項及本地完整 Rust 品質閘均已實跑。

## 9. 本輪修改檔案

```text
crates/lt-api/tests/m00_us_005a.rs
crates/lt-api/tests/m00_us_005a_review.rs
crates/lt-api/tests/m00_us_006_review_fixes.rs
crates/lt-api/tests/m00_us_010.rs
crates/lt-api/tests/m00_us_011.rs
crates/lt-api/tests/m00_us_011_review_fixes.rs
crates/lt-inventory/src/repository.rs
crates/lt-purchasing/migrations/0002_dual_write_invariants.sql
crates/lt-purchasing/src/lib.rs
crates/lt-purchasing/src/models.rs
crates/lt-purchasing/src/repository.rs
reports/M00-US-011-review-fixes.md
```

既有測試只調整必要 fixture（合法 source type、補新受控函式 grant、負面 journal fixture 在同一 transaction 連結文件、runtime 正路先註冊文件、舊 signature ACL 預期）；沒有刪除或削弱原有安全斷言。
