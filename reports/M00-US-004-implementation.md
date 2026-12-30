# M00-US-004 實作與驗證報告

## 交付內容

- 新增 `lt-inventory`：append-only Stock Ledger、由 DB trigger 投影的倉庫結餘、FIFO 成本層、按倉負庫存政策、跨倉調貨與盤點狀態機。
- 結餘只可由 ledger trigger 更新；直接 UPDATE／INSERT／DELETE 結餘會被 guard trigger 拒絕。Stock Ledger 的 UPDATE／DELETE 一律失敗。
- 所有寫入在單一 PostgreSQL transaction 完成；倉庫及 `(warehouse_id, product_id)` 結餘鎖嚴格升序，事件同事務寫入 Outbox（`schema_version=1.0`）。
- API：多倉總覽、單品流水／FIFO 層分頁、入出庫、調貨建立／完成／取消、盤點建立／提交／核准／取消。全部在中央 `PROTECTED_ROUTES` 登錄並以 M02 scope helper 驗證實際目標倉庫。
- `web-admin #/w/inventory`：總覽、明細分頁、FIFO 層、入出庫、調貨及盤點操作；金額與數量使用 `tabular-nums`。
- 事件：`stock.ledger.created`、`stock.negative_alert`、`stock.transfer.completed`、`stock.count.approved`，對齊 system-design §5 的領域．動作命名慣例。

## Gate 證據

### Gate 1（TDD）

- 紅：`cargo test -p lt-api --test m00_us_004` → `E0432 unresolved import rust_decimal`；見 `reports/M00-US-004-tdd-red.txt`。
- 綠：同測試 binary 最終 `11 passed; 0 failed`；見 `reports/M00-US-004-tdd-green-backend.txt`。
- 前端紅：`npm test` → `api.ts does not provide an export named inventoryListPath`；見 `reports/M00-US-004-frontend-tdd-red.txt`。
- 前端綠：6 tests passed；見 `reports/M00-US-004-frontend-tdd-green.txt`。

### Gate 2（fmt／lint）

- `cargo fmt --all` 後 `cargo fmt --all --check`：`cargo_fmt_exit=0`。
- `cargo clippy --workspace --all-targets -- -D warnings`：`Checking lt-api`、`Finished`，0 error／0 warning；見 `reports/M00-US-004-clippy.txt`。
- `npm run typecheck`：`tsc --noEmit` 通過。
- `npm run lint`：`oxlint` 通過。

### Gate 3（regression）

- Baseline：`api 5／error_envelope 3／M01 8／M02 9／M03 12／server 3／core 6／enterprise 3／events 4／foundation 4+8+8` 全綠；見 `reports/M00-US-004-baseline-tests.txt`。
- 最終 `cargo test --workspace`：以上數字完全不變，新增 `M04 11 passed`，`lt-inventory` 單元 binary 0 tests，Doc-tests 全過；見 `reports/M00-US-004-final-workspace-tests.txt`。
- Diff：沒有既有 binary pass 數下降或失敗；唯一測試數增幅為 M04 11 個新探針。
- 前端最終：`typecheck` 通過、`lint` 通過、`npm test` 6/6、`vite build` 24 modules、297.79 kB JS（gzip 83.94 kB）。

## AC 對照

| AC | 測試／實測 |
|---|---|
| AC-1 | `m04_ac1_ledger_drives_receipt_issue_and_database_immutability`：10 + 5 − 3 = 12；兩筆新流水；真 SQL UPDATE／DELETE ledger 皆失敗；直接 UPDATE balance 被 `stock ledger` guard 拒絕。 |
| AC-2 | `m04_ac2_negative_policy_rejects_atomically_and_allowed_warehouse_emits_alert`：W1 409 `INV_INSUFFICIENT_STOCK`、ledger count 不變；W2 結餘 -3、`stock.negative_alert` v1.0。 |
| AC-3 | `m04_ac3_transfer_is_atomic_conserved_fifo_and_idempotent`：W1 6／W2 4／總量 10；只有一對同 reference_id 流水；目標層 4@7000；重複完成零額外扣帳。 |
| AC-4 | `m04_ac4_stock_take_approval_appends_difference_with_actor_and_idempotency`：一筆 -2 `count_adjustment`，reference_id=盤點單、actor_id=管理員；原歷史 row 不變；重複核准冪等。 |
| AC-5 | `m04_ac5_fifo_exact_cost_layer_transfer_and_valuation_conservation`：出庫成本精確 21600.0000；A 剩 0、B 剩 3；再調貨 2 件目標層 2@7600；組織 FIFO 總值前後均 22800。 |

## DoD 對照

| DoD | 測試／實測 |
|---|---|
| 不可直接改結餘、流水可重算 | AC-1 真 SQL 防護；`m04_dod_repeated_mixed_movements_always_reconcile_ledger_and_layers` 連續 24 輪，每輪 balance=Σledger、正庫存=ΣFIFO remaining。 |
| 併發零超賣 | `m04_dod_60_concurrent_issues_never_oversell_or_deadlock`：60 併發真 tasks／真 pool，60 requests，33 成功、27 個 409、最終 1.0000、326ms、0 deadlock；45 秒 timeout 保護。 |
| 單據狀態機＋冪等 | AC-3／AC-4，加 `m04_dod_transfer_and_stock_take_state_machines_reject_invalid_transitions`：取消後完成、draft 直接核准、取消後提交皆 409。 |
| 總覽＋明細分頁 | `m04_dod_permission_scope_exact_overview_and_ledger_pagination`：精確集合與第二頁單筆 3@30；越界倉庫無標頭仍 403。 |
| 標準事件 | AC-1／2／3／4 分別驗證 ledger、negative alert、transfer completed、count approved；每次 ledger 皆同事務 append outbox。 |
| 權限／scope | 同上：缺 `stock:adjust` 403 且零變更；只有 W1 scope 的總覽精確排除 W2；無 client scope 標頭仍由 DB scope 拒絕越界。 |

## OpenAPI

- `cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json` 成功。
- Redocly：`validated in 38ms`、`Woohoo! Your API description is valid.`；見 `reports/M00-US-004-redocly.txt`。
- 再生成至 `/tmp/M00-US-004-openapi.json` 後 `diff -u`：`openapi_reproducible_diff_exit=0`。
- 12 個 inventory operations 均有 Bearer `security`、合法 `x-permission`、400／401／403 JSON ErrorEnvelope；by-id operations 亦有 405。
- `m04_low_r8_r9_every_protected_operation_matches_registry_openapi_and_permissions` 對全部受保護 operations 做 registry ↔ OpenAPI ↔ 權限碼三方對帳，並反查 OpenAPI 沒有漏登錄 operation。

## Carry-in 收口

- **LOW-2／LOW-R10**：catalog／identity／inventory path UUID 改為 handler 內統一解析；bad UUID 回 400 `application/json` 完整 ErrorEnvelope，details 指出 `id` 與 UUID 原因。Catalog by-id 補 400／405，identity by-id 補 400，inventory by-id 補 400／405。
- 原 `error_envelope.rs` 斷言是「400 且 content-type=text/plain」，並註明 LOW-2 out of scope；依 coordinator 授權與 TECH-401 DoD-1「所有錯誤一律 ErrorEnvelope」，只把這條 Path rejection 斷言改為更強的 400＋JSON 四欄＋`details[0].field=id`＋UUID 原因。其他既有斷言未改。
- **LOW-R8／LOW-R9**：刪除 `manage()` no-op；保留並接回真實執行的 `RequiredPermission` route-layer 守衛（既有 M02 動態 router 探針使用），中央 registry 亦由新三方對帳測試守護，沒有死碼或空殼。
- **LOW-R11**：frontend `node-version` 只由 `22` 改為 `22.18`。
- **LOW-R12**：frontend job 名改為「前端 typecheck / lint / test」，job 語意不變。

## 限制（明確聲明）

M05 accounting 尚未落地，因此本 US **沒有**建立或核對會計科目 `1201 存貨資產` 的會計分錄。已實作並驗證的是「FIFO 層剩餘總值可由流水＋成本層精確重算、調貨前後 100% 守恆」；與科目 1201 的會計對帳屬 M05／US-011 前置條件。
