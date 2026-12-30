# M00-US-011 — M09 Purchasing 實作與驗證證據

## 1. 完成範圍

- 新增 `lt-purchasing`：供應商 CRUD／唯一代碼／軟刪除保護、多商品入貨收貨、原 PO FIFO 層退貨、查詢分頁與雙帳本追溯。
- 收貨與退貨均在單一 PostgreSQL transaction 內先 M04 後 M05；新增 M04 `append_purchase_return`，退貨只能扣原 PO 批次，不會錯吃其他批次成本。
- 9 個 API operations 全部登錄中央 `PROTECTED_ROUTES`，有 `security`／`x-permission`；四個權限碼全部有實際端點。
- `/w/purchasing`：供應商 CRUD、Filter／Pagination、動態多行收貨、精確總成本、退貨上限、收貨／退貨／停用／刪除二次確認 Dialog、Ledger／Journal 追溯連結。
- Outbox `purchase.received`／`purchase.returned` 與雙帳本同事務。EE Audit Hook 已呼叫；目前沿用既有 CE No-op hook，**沒有假稱持久化 EE Audit Log**。

## 2. Gate 1 — TDD 先紅後綠

依 Gate 規範，Gate 1 (TDD) 需要：測試先紅後綠，並在對話貼出「測試執行指令 + 失敗輸出 + 通過輸出」。

紅燈（實作前）：

```text
cargo test -p lt-api --test m00_us_011 m09_openapi_permissions_are_live_not_dead_codes -- --exact
死權限碼：purchasing:receive
test result: FAILED. 0 passed; 1 failed

cd web-admin && npm test
ERR_MODULE_NOT_FOUND: web-admin/src/purchasing.ts
# pass 12
# fail 1
```

綠燈（最終定向）：

```text
cargo test -p lt-api --test m00_us_011
running 8 tests
test result: ok. 8 passed; 0 failed; 0 ignored

cargo test -p lt-purchasing --lib
test result: ok. 2 passed; 0 failed; 0 ignored

cd web-admin && npm test
# tests 16
# pass 16
# fail 0
```

## 3. Gate 2 — fmt／clippy／frontend lint

依 Gate 規範，Gate 2 (lint / syntax) 需要：對應語言的 linter 0 error / 0 warning，並在對話貼出 linter 完整 output。

```text
cargo fmt --all                 exit 0
cargo fmt --all --check         exit 0（無 diff）
cargo clippy --workspace --all-targets -- -D warnings
    Checking lt-purchasing v0.1.0
    Checking lt-api v0.1.0
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 3.33s

cd web-admin && npm run typecheck
> tsc --noEmit                   exit 0
npm run lint
> oxlint                         exit 0，0 warning
npm run build
✓ 31 modules transformed.
✓ built in 179ms
```

前端 lint 首輪曾發現一個 array-index key warning，改用穩定 UUID 後重跑為 0 warning。

## 4. Gate 3 — baseline 與最終全量

依 Gate 規範，Gate 3 (regression) 需要：探針埋好 + 改動範圍內測試套件跑過，並在對話貼出「修改前 baseline + 修改後 output + Diff 對比」。

- Baseline：**188 passed**。
- 全量次數：2/2。第一次發現新 OpenAPI description 缺失及測試 savepoint 問題；修後第二次全綠。
- `npm ci`：1/2。
- 最終：**198 passed / 0 failed / 0 ignored**（188 + M09 integration 8 + unit 2），既有 binary 零下跌。

| Binary | 最終 passed | Binary | 最終 passed |
|---|---:|---|---:|
| lt-accounting domain | 3 | lt-api api | 5 |
| error_envelope | 3 | m00_us_001 | 8 |
| m00_us_002 | 9 | m00_us_003 | 12 |
| m00_us_004 | 18 | m00_us_005a | 20 |
| m00_us_005a_review | 18 | m00_us_006 | 18 |
| m00_us_006_review_fixes | 1 | m00_us_010 | 14 |
| m00_us_010_provisioning | 2 | m00_us_010_review_fixes | 10 |
| m00_us_010_shell_provisioning | 1 | **m00_us_011** | **8** |
| server_startup | 3 | lt-catalog csv_io | 3 |
| lt-core core | 6 | lt-enterprise | 3 |
| lt-events | 4 | lt-foundation lib | 2 |
| foundation auth | 4 | foundation config | 8 |
| foundation setup | 8 | lt-inventory unit | 2 |
| lt-pos unit | 3 | **lt-purchasing unit** | **2** |
| **TOTAL** | **198** | failed／ignored | **0／0** |

假綠掃描：`#[ignore]`／`assert!(true)`／`todo!`／`unimplemented!`／新 `#[allow]` 在 M09 相關檔 0 命中。M09 Rust／前端金額路徑 `f32`／`f64`／`to_f64`／`as f64`／`Number(` 0 命中。

## 5. AC／DoD 對照

| 條目 | 測試與實測結果 | 判定 |
|---|---|---|
| AC-1 | `m09_ac1_supplier_crud_unique_soft_delete_and_history`：CRUD、關鍵字／狀態／分頁、重複代碼 409、API 與 DB 物理刪除均拒絕、停用後新 PO 422、歷史 PO 200、AP party 保留 | PASS |
| AC-2 | `m09_ac2_multi_item_receipt_fifo_journal_party_outbox_and_idempotency`：3 行成本 `20.0002+37.0368+0.3333=57.3703`；3 個 +qty ledger／FIFO 層；D1201=C2001=57.3703；2001 supplier party 正確；bank=C1002；同 key 重放 1 單，異 payload 409 | PASS |
| AC-2 原子／冪等 | `m09_ac2_atomic_rollback_input_guards_and_concurrent_replay`：不存在商品令中途失敗，PO／lines／ledger／layers／journal／outbox／balances 全部 0；30 併發同 key → 30 成功回同單、1 單、3 ledger、1 event | PASS |
| AC-3 | `m09_ac3_original_po_fifo_return_status_reversal_and_overreturn_guards`：先 1@10、再 2@20，退第二張 1 件只扣 20 元層；-1 ledger cost=20；D2001（原 supplier）／C1201；`received→partially_returned→returned`；同 key 冪等；超退 409 | PASS |
| AC-4 | `m09_ac4_filters_pagination_trace_links_and_bad_queries`：關鍵字／供應商／狀態、第 2 頁、總成本、真 ledger UUID／journal UUID；極大／負數／非數字 query 無 panic、無 text/plain | PASS |
| DoD-1 | `rust_decimal`＋PG NUMERIC(19,4)，API 字串；JSON number 422；API total `57.3703` == DB NUMERIC；前端 BigInt 4dp | PASS |
| DoD-2 | 收貨／退貨缺 key 422；request hash＋org unique＋advisory lock；所有雙帳本與事件同一交易 | PASS |
| DoD-3 | `m09_dod_reconciliation_db_guards_acl_and_controlled_overreturn`：多次收貨／退貨混合後 SQL 對帳精確相等 | PASS |
| DoD-4 | 兩類列表 Filter／Pagination；Rust 8 integration＋2 unit；前端 16 tests（含 M09 4 tests） | PASS |
| DoD-5 | 兩類 Outbox `schema_version=1.0`、actor／store／warehouse／payload／journal 齊；既有 Audit Hook 已呼叫，CE No-op 如實標明 | PASS（EE 持久化未宣稱） |

### 狀態機

```text
pending → received → partially_returned → returned
   └──────→ cancelled（DB 合法分支；目前直接收貨 API 不暴露 pending／cancel 操作）
received → returned（一次全退）
terminal returned／cancelled 再退貨或非法轉換 → 409／DB exception
purchase_returns: pending → completed；completed journal 與金額不可變
```

## 6. 對帳與併發實測

```text
M09_RECON fifo_remaining=65.7035 account_1201=65.7035
           balances=8.5000 signed_ledger=8.5000
           unbalanced=0 balance_mismatch=0

M09_REPLAY_CONCURRENT=30 succeeded=30 orders=1 ledger=3
                      elapsed_ms=1068 deadlocks=0
M09_RETURN_CONCURRENT=30 created=10 rejected=20
                      final_balance=0 returned=10.0000
                      elapsed_ms=993 deadlocks=0
```

對帳 SQL 分別全量 SUM `fifo_cost_layers.remaining_value`、1201 借減貸、`warehouse_stock_balances`、全量 `stock_ledger`，並檢查每張 journal Σdebit−Σcredit=0 及 balance/ledger full join mismatch=0；無正負過濾。

## 7. DB 層護欄與真實錯誤

護欄清單：全部五表受控寫入 trigger、append-only PO／return、TRUNCATE 防線、金額與身份不可變、累計退貨 DB 鎖定原行並防超退、狀態機、分錄非 NULL／同單同組織／自身平衡／科目金額／供應商 party、逐行與聚合 ledger／FIFO 對應、退貨 allocations 必屬原 PO；所有 definer `REVOKE FROM PUBLIC`，只 grant definer／`lt_app`。

```text
M09_SUPPLIER_DB_DELETE ERROR: supplier with purchase orders can only be soft deleted
M09_DB_GUARDS direct_insert=ERROR: direct purchasing writes are forbidden; use SECURITY DEFINER purchasing functions
M09_DB_GUARDS direct_update=ERROR: direct purchasing writes are forbidden; use SECURITY DEFINER purchasing functions
M09_DB_GUARDS direct_return=ERROR: direct purchasing writes are forbidden; use SECURITY DEFINER purchasing functions
M09_DB_GUARDS lt_app_insert=ERROR: permission denied for table purchase_orders
M09_DB_GUARDS null_journal=ERROR: purchase receipt requires non-null journal_entry_id
M09_DB_GUARDS wrong_journal=ERROR: purchase receipt journal must belong to order and organization
M09_DB_GUARDS controlled_overreturn=ERROR: purchase return quantity exceeds original receipt quantity
M09_DEFINER_ACL functions=8 public_execute=0 runtime_execute=all;
                  append_purchase_return lt_app=t PUBLIC=f
```

`lt_app` 測試使用真 `SET SESSION AUTHORIZATION lt_app`，不是 superuser。直插在 table privilege 先被拒；owner 直插則由 trigger 明確 RAISE EXCEPTION，兩層均有效。

## 8. OpenAPI

```text
cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json
cargo run -q -p lt-api --bin gen-openapi -- /tmp/m09-openapi-final.json
diff -q openapi/openapi.json /tmp/m09-openapi-final.json   exit 0（0 差異）
Redocly: openapi/openapi.json: validated in 105ms
Woohoo! Your API description is valid. 🎉
```

9 個 M09 operations 全部有 Bearer security 與 `x-permission`：

- suppliers GET/POST＋`/{id}` GET/PUT/DELETE：read/manage
- purchase-orders GET/POST：read/receive
- purchase-orders `/{id}` GET：read
- purchase-orders `/{id}/returns` POST：return

## 9. 禁區與 baseline 差異

- `docs/**`、`prototype/**`、`README.md`、`ENGINEERING.md`、`docker-compose*.yml`、`.env*`、`.github/**`、`pos-terminal/**`、`infra/**`：全部與 `/tmp/lt-base-us-011` 相同。
- 所有既有 migration 逐檔 `cmp` 相同；只新增 `lt-inventory/migrations/0006_purchase_fifo.sql` 與 `lt-purchasing/migrations/0001_purchasing_init.sql`。
- 未執行 `git add/commit/push/stash`，未刪除任何既有檔案，未跑 `docker compose`。

## 10. 檔案清單

```text
Cargo.lock
Cargo.toml
crates/lt-api/Cargo.toml
crates/lt-api/src/bin/server.rs
crates/lt-api/src/middleware.rs
crates/lt-api/src/openapi.rs
crates/lt-api/src/routes/mod.rs
crates/lt-api/src/routes/purchasing.rs
crates/lt-api/tests/common/mod.rs
crates/lt-api/tests/m00_us_011.rs
crates/lt-identity/src/permissions.rs
crates/lt-inventory/migrations/0006_purchase_fifo.sql
crates/lt-inventory/src/lib.rs
crates/lt-inventory/src/models.rs
crates/lt-inventory/src/repository.rs
crates/lt-purchasing/Cargo.toml
crates/lt-purchasing/migrations/0001_purchasing_init.sql
crates/lt-purchasing/src/lib.rs
crates/lt-purchasing/src/models.rs
crates/lt-purchasing/src/repository.rs
openapi/openapi.json
web-admin/src/App.tsx
web-admin/src/api.ts
web-admin/src/components.tsx
web-admin/src/pages/Dashboard.tsx
web-admin/src/pages/PurchasingPage.tsx
web-admin/src/purchasing.test.ts
web-admin/src/purchasing.ts
reports/M00-US-011-implementation.md
```

## 11. 未驗證／限制

- 未做真瀏覽器 E2E；前端已做 typecheck、oxlint、16 個單元測試與 production build。
- 未在 GitHub Actions runner 實跑；本地完整相同品質閘已通過。
- EE Audit Log 持久化未實作；只呼叫現有 Audit Hook，CE 目前 No-op，沒有假稱有 audit row。
