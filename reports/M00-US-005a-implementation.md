# M00-US-005a — M06 POS 後端交付證據

## 結論

已完成 M06 後端：銷售開單、單一原子結帳（M04 FIFO → M05 複式）、冪等、部分／全額退貨回原 FIFO 層、收入／COGS 反分錄、HTML 收據、日結單、領域事件、RBAC／Scope、DB 護欄與有界分頁。全 workspace 實跑 **158 passed／0 failed／0 ignored**；相對 baseline **145** 淨新增 **13**（M06 integration 10＋unit 3），既有測試零下跌。前端（5b）未做，亦未改任何 `web-admin/src`；現有前端四項檢查全綠。

## 1. TDD／lint／回歸實際輸出

| Gate | 指令與實際結果 | 證據 |
|---|---|---|
| Baseline | `TEST_DATABASE_URL=… cargo test --workspace` → **145 passed，0 failed** | `reports/M00-US-005a-baseline.txt` |
| Gate 1 紅 | `cargo test -p lt-api --test m00_us_005a` → runnable **0 passed／9 failed**；POS route 404、`sales_orders` 不存在、新權限未註冊 | `reports/M00-US-005a-tdd-red.txt` |
| Gate 1 綠 | M06 **9 passed**＋unit **3 passed**；其後補折扣退貨測試，最終 M06 **10 passed** | `reports/M00-US-005a-tdd-green.txt`、`reports/M00-US-005a-workspace-final.txt` |
| Gate 2 | `cargo fmt --all` → `cargo fmt --all --check` exit 0；`cargo clippy --workspace --all-targets -- -D warnings` → `Finished dev profile`，**0 error／0 warning** | `reports/M00-US-005a-clippy-final.txt` |
| Gate 3 | 最終 `TEST_DATABASE_URL=… cargo test --workspace` → **158 passed／0 failed／0 ignored** | `reports/M00-US-005a-workspace-final.txt` |

逐 binary（非零）：accounting domain 3；api 5；error_envelope 3；M01 8；M02 9；M03 12；M04 18；**M06-POS 10**；M06-import 18＋review_fixes 1；M05 14＋2＋10＋1；server 3；catalog csv_io 3；core 6；enterprise 3；events 4；foundation 4＋8＋8；inventory unit 2；**pos unit 3**。其餘 binary 0，Doc-tests 全過。

## 2. 前端與 OpenAPI

- `npm ci` 1 次（worktree 本來無 `node_modules`），其後：
  - `npm run typecheck` exit 0
  - `npm run lint` exit 0
  - `npm test` → **12 pass／0 fail**
  - `npm run build` exit 0（29 modules transformed）
  - 證據：`reports/M00-US-005a-frontend-final.txt`
- `cargo run -q -p lt-api --bin gen-openapi -- /tmp/m06a-openapi.json` 成功。
- `diff -u openapi/openapi.json /tmp/m06a-openapi.json` → **0 差異**。
- Redocly：`openapi/openapi.json: validated in 55ms` → **Woohoo! Your API description is valid.**
- 11 個 POS operation 全部有 `security=[{'bearerAuth': []}]` 與相符 `x-permission`；金額 schema 為 string，optional 欄位未列 required。完整逐 operation 輸出：`reports/M00-US-005a-openapi-final.txt`。

## 3. AC 對照表

| AC | 測試（`crates/lt-api/tests/m00_us_005a.rs`） | 實測重點 |
|---|---|---|
| AC-1 | `m06a_ac1_checkout_is_atomic_fifo_balanced_traceable_and_receipt_matches` | P1=1@10＋4@20，售出 2：ledger `pos_sale=-2`、COGS `30.0000`、結餘 3；分錄逐行 `D1001 200／C4001 200／D5101 30／C1201 30`；HTML 含兩層 FIFO 成本與 `@media print`；`order.completed` schema 1.0 |
| AC-1 原子失敗 | `m06a_ac1_failed_checkout_rolls_back_every_pos_inventory_journal_and_outbox_row` | 庫存不足 409 `INV_INSUFFICIENT_STOCK`；orders／ledger／journal／outbox 前後完全同數，結餘不變；credit 缺客戶 422 |
| AC-2 | `m06a_ac2_concurrent_replay_returns_original_and_different_payload_conflicts` | 兩個真同時請求同 key → 兩個 response 完全相同；只 1 order／1 pos_sale ledger／1 journal；不同 payload 同 key → 409 |
| AC-3 | `m06a_ac3_partial_refund_restores_exact_fifo_layers_and_balances_reversal` | 首次退 1 回原層 `remaining=1,value=10`；收入／COGS 分錄逐行正確，AR 保留原 client；再退 1 用第二層成本 20，狀態 `partially_refunded→refunded`；第 3 件 API 與 raw SQL 均拒絕；兩個真併發退貨同 key 只 1 退貨單；兩個 `order.refunded` 事件 |
| AC-4 | `m06a_ac4_mixed_discount_tax_shipping_are_exact_and_receipt_reconciles` | 手算：subtotal `299.9900`、discount `31.1240`、tax `13.4433`、shipping `8.8800`、total **291.1893**；Journal 借貸相等；收據逐項吻合；定額折扣與超額折扣亦驗 |
| AC-4 退貨折扣 | `m06a_ac4_refund_reverses_gross_discount_tax_and_shipping_consistently` | 退 1／2：gross 100、discount reversal 10、tax 4.5、shipping 5、net refund 99.5、COGS 15；七行 Journal 逐行相等 |
| AC-5 | `m06a_ac5_day_close_is_derived_from_journal_and_ledger_exactly` | cash／bank／credit 各 200＋cash 退 100：gross 600、discount 0、refund 100、net 500、COGS 50、毛利 450、3 成交／1 退貨；實收拆分 100／200／200；與 Journal、ledger 精確相等；HTML 日結可列印 |
| 狀態機 | `m06a_state_machine_pending_cancel_checkout_and_terminal_guards` | `pending→cancelled`、`pending→completed`；cancelled 不可 checkout；completed 金額 raw UPDATE 與 GUC 後門均被 DB 拒絕 |
| 併發 | `m06a_dod_50_concurrent_checkouts_zero_oversell_zero_deadlock_and_full_reconciliation` | **50 併發、25 成功、25 拒絕、0 超賣、0 死鎖、760ms、最終結餘 0**；全量 ledger／balance 與借貸對帳 0 mismatch |
| 權限／輸入 | `m06a_permission_scope_and_input_guards_never_panic_or_write` | 缺 `pos:create`／`pos:refund` 403；無標頭跨店／倉 403；quantity 0／負數／超大金額／JSON number／極端分頁均 400 或 422 JSON，無 panic |

## 4. 全量對帳與併發原始輸出

`reports/M00-US-005a-reconciliation-concurrency.txt`：

```text
M06_RECONCILE balance_sum=35.0000 ledger_sum=35.0000 journal_debit=770.0000 journal_credit=770.0000 mismatches=0 day_net_income="500.0000" day_cogs="50.0000" day_gross_profit="450.0000"
M06_CONCURRENT=50 created=25 rejected=25 balance=0 elapsed_ms=760 deadlocks=0
```

## 5. 折扣／稅／運費會計落點

- 總額法：`Credit 4001=gross`；有折扣才 `Debit 4002=discount`；資金／AR `Debit 1001/1002/1101=net total`。無折扣沒有 4002 行。
- 稅：`Credit 2002 應付銷售稅`（liability），由稅後前折後商品淨額乘稅率、4dp；**沒有**塞入 4001。
- 運費：`Credit 4003 運費收入`（income），獨立披露；**沒有**塞入 4001。
- 成本：`Debit 5101 / Credit 1201`。
- 退貨按**原行累計比例－已退累計**計 gross／行＋整單折扣／稅／運費，避免多次部分退貨捨入漂移：`Debit 4002=gross`、`Credit 4002=discount reversal`（有才出）、`Debit 2002=tax`、`Debit 4003=shipping`、`Credit 原付款科目=net refund`；`Debit 1201 / Credit 5101` 使用原 FIFO 層成本。
- 日結淨收入＝4001 收入－銷售 4002 折扣－退貨 gross＋退貨折扣沖回；毛利＝淨收入－全量 ledger FIFO COGS。稅與運費不混入商品毛利。

## 6. 狀態機

| From | 允許 To | 其他 |
|---|---|---|
| pending | completed、cancelled | 開單只存定價快照，不扣庫存／不記帳 |
| completed | partially_refunded、refunded | 金額、付款、追溯欄位不可直接 UPDATE |
| partially_refunded | refunded | 累計退貨由原行及 DB trigger 限量 |
| cancelled／refunded | 無 | 非法轉換回 409，不靜默 |

## 7. DoD

| DoD | 結果 |
|---|---|
| 精確十進位 | `rust_decimal`＋PG `NUMERIC(19,4)`；API 只收字串；新 POS／測試 `f32/f64` 掃描 0 |
| 結帳／退貨強制 Idempotency-Key＋併發重放 | 兩條路徑都有真併發測試；缺 key 422；同 key 同 payload 回原結果，不同 payload 409 |
| 完整狀態機測試 | 通過，見上表 |
| 領域事件 | 同事務 outbox：`order.completed`／`order.refunded`，`schema_version="1.0"`，actor／store／payload 齊 |
| Journal 平衡、AR 往來、FIFO COGS、反向追溯 | `source_type/source_id` 對 order／return UUID；逐行測試＋全量 debit=credit；AR `party_id` 原 client |

## 8. DB／架構護欄

- M06 只呼叫 M04 `lock_pos_resources_in_tx/pos_sale_in_tx/pos_return_in_tx` 與 M05 `post_journal_in_tx`；`lt-pos/src` 直接寫 ledger／FIFO／balance／journal 掃描 **0**。
- 新增 M04 `0005_pos_fifo.sql`：POS movement type；退貨必帶原 layer ID，DB 驗原層容量／成本／時間；`REVOKE EXECUTE FROM PUBLIC`，只授 definer 與存在的 runtime role。
- 新增 M06 `0001_pos_init.sql`：completed 金額與追溯不可改、退貨累計 DB trigger 防超退、退款總額／狀態與實際退貨明細對帳、return／payment／line 防篡改、無 GUC 後門；POS trigger functions 非 `SECURITY DEFINER`。
- 鎖序：直接結帳在單據 FK 之前先按 `warehouse_id, product_id` 鎖定，再按 `account_id` 鎖定，消除了實測 FK share→upgrade 死鎖。
- 靜態掃描：`#[ignore]`／`assert!(true)`／`todo!`／`unimplemented!`／新 `#[allow]` 全部 0；`docs/` 自 baseline 後 0 改動；migration 差異只有兩個新檔。見 `reports/M00-US-005a-static-guards.txt`。

## 9. 未做／未驗證

- 前端 POS Terminal 属 M00-US-005b，本 task 未做；本 task 僅證明既有 web-admin 無回歸，無新增瀏覽器 E2E。
- 未在 GitHub Actions 實跑；本地已跑同等 fmt／clippy／workspace tests／OpenAPI drift／Redocly／前端檢查。
- 最後全量 workspace 跑完後只有 OpenAPI `operationId` 契約修正與測試證據輸出補強；其後已再過 clippy、Redocly、drift 及 M04 OpenAPI 對帳測試，無業務邏輯改動。

## 10. 修改檔案

- `Cargo.toml`、`Cargo.lock`
- `crates/lt-pos/Cargo.toml`
- `crates/lt-pos/src/lib.rs`
- `crates/lt-pos/src/models.rs`
- `crates/lt-pos/src/repository.rs`
- `crates/lt-pos/migrations/0001_pos_init.sql`
- `crates/lt-inventory/migrations/0005_pos_fifo.sql`
- `crates/lt-inventory/src/lib.rs`
- `crates/lt-inventory/src/models.rs`
- `crates/lt-inventory/src/repository.rs`
- `crates/lt-accounting/src/repository.rs`
- `crates/lt-identity/src/permissions.rs`
- `crates/lt-api/Cargo.toml`
- `crates/lt-api/src/bin/server.rs`
- `crates/lt-api/src/middleware.rs`
- `crates/lt-api/src/openapi.rs`
- `crates/lt-api/src/routes/mod.rs`
- `crates/lt-api/src/routes/pos.rs`
- `crates/lt-api/tests/common/mod.rs`
- `crates/lt-api/tests/m00_us_005a.rs`
- `openapi/openapi.json`
- `reports/M00-US-005a-baseline.txt`
- `reports/M00-US-005a-tdd-red.txt`
- `reports/M00-US-005a-tdd-green.txt`
- `reports/M00-US-005a-workspace-final.txt`
- `reports/M00-US-005a-clippy-final.txt`
- `reports/M00-US-005a-frontend-final.txt`
- `reports/M00-US-005a-openapi-final.txt`
- `reports/M00-US-005a-reconciliation-concurrency.txt`
- `reports/M00-US-005a-static-guards.txt`
- `reports/M00-US-005a-implementation.md`
