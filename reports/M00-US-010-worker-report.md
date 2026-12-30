# M00-US-010 / M05 Accounting — Worker 驗證報告

## 1. 交付內容

- 新增 `lt-accounting`：五大類 CoA、十個內建科目、自訂子科目、已過帳／系統科目停用而非物理刪除。
- 不可變 `journal_entries`／`journal_lines`：至少兩行、正數四位定點小數、借貸完全平衡、`1101` client／`2001` supplier、單一基準幣種、冪等鍵與 payload fingerprint。
- DB 收斂寫入：`append_journal`／`reverse_journal` SECURITY DEFINER；PUBLIC 無 EXECUTE；append-only、餘額寫入、TRUNCATE trigger 護欄；無 GUC 後門。
- `account_balances`／`party_balances` 僅由過帳函式更新；先建列再按 `account_id` 及 `account_id, party_type, party_id` 升序 `FOR UPDATE`。
- 紅沖方向互換、金額與 party 不變、關聯原分錄、同一原分錄只允許一次紅沖；同交易寫 `journal.posted`／`journal.reversed`（`schema_version=1.0`）。
- 試算表、日期／party 精確篩選、科目明細帳、AR/AP Sub-ledger；空集合金額亦統一 4dp。
- `POST /api/v1/accounting/journals` 為版本化手動／內部模組／插件入口；中央 RBAC 配合真 `AccountingPostScope` trait 檢查點。
- 新裝 setup 在同一交易 seed CoA；舊組織各會計入口 ensure-on-first-use。
- `#/w/accounting`：CoA、分錄列表／詳情、獨立借貸金額欄、AR/AP party 輸入、紅沖二次確認、試算表及 Sub-ledger、日期／party 篩選；金額右對齊 `tabular-nums`，借貸色標。

## 2. Gate 1：先紅後綠

- Rust 紅：`cargo test -p lt-accounting --test domain`
  - `cannot find module or crate lt_accounting`（實作前；完整輸出 `reports/m05-gate1-red-unit.txt`）。
- Rust 綠：同指令實作後 `3 passed; 0 failed`（`reports/m05-gate1-green-unit-initial.txt`）。
- 前端紅：`CI=1 npm test -- --watchAll=false`
  - `ERR_MODULE_NOT_FOUND .../src/accounting.ts`（`reports/m05-frontend-red.txt`）。
- 前端綠：實作後 `10 passed; 0 failed`（`reports/m05-frontend-test-final.txt`）。
- API 測試初跑曾發現一個測試 harness 的跨 connection `SET ROLE` 問題；修正測試連線使用方式後全綠，沒有放寬斷言。

## 3. Gate 2：fmt / lint / typecheck

- `cargo fmt --all`：exit 0。
- `cargo fmt --all --check`：exit 0，無 diff。
- `cargo clippy --workspace --all-targets -- -D warnings`：exit 0；最後輸出：
  - `Finished dev profile [unoptimized + debuginfo] target(s) in 1.35s`（`reports/m05-clippy-final.txt`）。
- `cd web-admin && npm run typecheck`：exit 0，無錯誤。
- `npm run lint`（oxlint）：exit 0，無 warning。

## 4. Gate 3：全量回歸與最終 M05 探針

指令：`TEST_DATABASE_URL=postgres://lemon:***@127.0.0.1:5433/lemon cargo test --workspace`

全 workspace 結果（`reports/m05-workspace-final.txt`）：

| Binary | passed | 基線 |
|---|---:|---:|
| api | 5 | 5 |
| error_envelope | 3 | 3 |
| M01 | 8 | 8 |
| M02 | 9 | 9 |
| M03 | 12 | 12 |
| M04 | 18 | 18 |
| M05 | 14 | 新增 |
| server | 3 | 3 |
| core | 6 | 6 |
| enterprise | 3 | 3 |
| events | 4 | 4 |
| foundation auth/config/setup | 4 + 8 + 8 | 4 + 8 + 8 |
| lt-inventory unit | 2 | 2 |
| lt-accounting domain | 3 | 新增 |
| **合計** | **110** | **93 既有 + 17 新增** |

全量回歸後再收緊 M05 的 Sub-ledger 精確集合與 `accounts` TRUNCATE／raw INSERT 護欄；最終 scoped 重跑：

- `cargo test -p lt-accounting --test domain`：`3 passed`。
- `cargo test -p lt-api --test m00_us_010 -- --nocapture`：`14 passed; 0 failed`（`reports/m05-integration-final.txt`）。
- 所有既有測試數字沒有下跌；沒有 `#[ignore]`、恆真斷言或 `#[allow]` 混入新測試。

## 5. OpenAPI 契約

- `cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json`：成功。
- 10 個 accounting operations 全部有 `security` 與正確 `x-permission`；optional `source_id`／`orig_currency`／`exchange_rate` 未列 required。
- Redocly：`openapi/openapi.json: validated in 46ms`、`Woohoo! Your API description is valid.`，0 error／0 warning。
- 再生成 `/tmp/m05-openapi-regenerated.json` 與已生成檔 `diff`：`reports/m05-openapi.diff` 為 0 bytes。
- PUT／DELETE `/journals/{id}` 不偽裝成可成功 operation；由既有統一 405 ErrorEnvelope fallback 處理，避免不可達 2xx 契約漂移。

## 6. DB 層繞過實測

測試：`m05_dod_database_append_only_acl_guc_truncate_and_non_owner_bypass_probes`，真 Postgres 獨立 schema；最終結果 `ok`。

| 嘗試 | 實際結果 |
|---|---|
| raw `INSERT INTO journal_entries ...` | DENIED：只可由 SECURITY DEFINER posting function 寫入 |
| raw `INSERT INTO journal_lines ...` | DENIED |
| raw `INSERT INTO party_balances ...` | DENIED |
| `UPDATE journal_entries SET memo='tampered'` | DENIED：append-only |
| `DELETE FROM journal_entries` | DENIED：append-only |
| `UPDATE journal_lines SET amount=1` | DENIED：append-only |
| `DELETE FROM journal_lines` | DENIED：append-only |
| `UPDATE/DELETE account_balances` | DENIED：posting function only |
| `UPDATE/DELETE party_balances` | DENIED：posting function only（包括空表 statement） |
| `SET LOCAL accounting.journal_write='on'` 後改餘額 | DENIED；GUC 不構成後門 |
| `TRUNCATE accounts/journal_entries/journal_lines/account_balances/party_balances CASCADE` | 全部 DENIED |
| `aclexplode(append_journal/reverse_journal ACL)` | PUBLIC EXECUTE grants = 0 |
| 非 owner role `ALTER TABLE journal_entries DISABLE TRIGGER ...` | DENIED：must be owner |
| 已完成上述攻擊後讀原分錄 | memo 保持 `hardening`，未被篡改 |

實際摘要輸出：

```text
M05_DB_HARDENING update_delete=DENIED balances=DENIED guc=DENIED truncate=DENIED public_execute=0 non_owner_disable_trigger=DENIED
test result: ok. 14 passed; 0 failed
```

邊界申報：PostgreSQL table owner／superuser 本身仍有 DDL 管理能力（例如停 trigger／drop schema）；測試證明非 owner 無法繞過。production 應把日常 app DB credential 與 migration owner／superuser 分離，這屬部署權限治理，未假稱資料庫管理員也受 trigger 限制。

## 7. 併發實測

最終 `m05_dod_50_concurrent_posts_zero_deadlock_and_full_reconciliation`：

```text
M05_CONCURRENCY concurrent=50 requests=50 succeeded=50 rejected=0 lines=100 debit=5012.5000 credit=5012.5000 elapsed_ms=920 deadlocks=0 server_5xx=0
```

- 50 併發、50 獨立冪等鍵、60 秒 timeout；全部 201。
- 全量 `account_balances` 與 journal lines FULL JOIN 對帳，無過濾掩蓋；差異集合為空。
- 100 行明細，總借貸精確相等，0 deadlock、0 5xx。

## 8. AC / DoD 對照

| 條目 | 測試與實測 |
|---|---|
| AC-1 預設 CoA／自訂／停用與刪除 | `m05_ac1_default_coa_custom_types_duplicate_deactivate_and_delete_guards`：10 codes 精確集合、五大類建立、重複 409、停用 200、API/DB 刪除拒絕；`m05_ac1_legacy_organization_is_seeded_idempotently_on_first_use`：舊組織兩次讀取均 10 科目且 IDs 穩定 |
| AC-2 平衡／正數／AR/AP／原子 | `m05_ac2_unbalanced_is_422_with_zero_writes`、`...line_count_positive_amount_scale_and_overflow_guards`、`...ar_ap_require_exact_party_type_and_zero_writes`：全部 422 且五類表零變化；`...post_is_exact_atomic_idempotent_and_emits_versioned_event`：201、4dp、event 1.0 |
| AC-3 不可變與紅沖 | `m05_ac3_posted_is_http_immutable_reversal_is_auditable_single_and_balanced`：PUT/DELETE 405、反分錄方向與金額精確、關聯原 ID、第二次 409、紅沖後總帳平衡、`journal.reversed`=1 |
| AC-4 試算表／Sub-ledger | `m05_ac4_trial_balance_party_subledgers_and_exact_date_party_filters`：日期內借貸各 90.0000；client A=20、client B=30、supplier 精確集合；party A 全期=30；科目明確只有 1 行 20；區間外 subledger 空集合且總額 0.0000 |
| DoD-1 精確十進位 | `rust_decimal` + `NUMERIC(19,4)/(30,4)`；`m05_ac2_post...` 驗證 `100.2500`；trial 空集合亦 `0.0000`；沒有浮點金額或字串金額落 DB |
| DoD-2 append-only／行鎖 | 上節所有 raw mutation 實測；50 併發全量對帳，0 deadlock |
| DoD-3 冪等／單幣種／預留欄位 | `m05_ac2_post...`：同 key 同 payload 回同 ID 且只有一筆；同 key 不同 payload 409；migration 有 `base_currency`、`orig_currency`、`exchange_rate` |
| DoD-4 版本化插件 API／Scope | `m05_dod_permission_negatives...`：read-only POST=403 零變更、缺 manage=403、真 post-only credential=201；`AccountingPostScope` 非恆真，M07 可對 Scoped Token 實作 |
| DoD-5 測試覆蓋 | 3 個純單元（方向、4dp、紅沖、分頁）＋14 個 API/DB 整合；包含借貸不平、50 併發、紅沖防重、試算表總平衡 |

## 9. 前端最終證據

- `npm run typecheck`：PASS。
- `npm run lint`：PASS。
- `CI=1 npm test`：`10 passed; 0 failed`（既有 8 + M05 2）。
- `npm run build`：27 modules transformed，成功；JS 320.43 kB（gzip 88.38 kB），CSS 18.01 kB（gzip 4.39 kB）。
- `parseMoneyInput` 測試拒絕空白、0、負數、超過 4dp、非數字與科學記數法；借／貸輸入互不預填，不會靜默送 0。

## 10. M06／M09 介面契約

```rust
pub async fn post_journal_in_tx(
    tx: &mut sqlx::PgConnection,
    request: PostJournalRequest,
) -> Result<JournalEntry, ApiError>
```

- caller 開交易並決定 commit／rollback；本函式不自行 begin／commit。
- `PostJournalRequest` 由可信 caller 提供 `organization_id`、`actor_id`、entry metadata、base currency、idempotency key 及 `PostJournalLine[]`。
- M06／M09 必須先完成 M04 流水（其鎖序 `warehouse_id, product_id` 升序），再呼叫 M05；M05 鎖 `account_id` 升序，party 再按 `account_id, party_type, party_id` 升序。
- `m05_dod_post_journal_in_tx_shares_caller_commit_and_rollback` 實證：caller rollback 後分錄數=0；caller commit 後=1。

## 11. 未完成／未驗證項

- 功能範圍內沒有已知未完成項。
- M07 Scoped Plugin Token 的签发／儲存／認證不在本 US；本 US 只交付真權限檢查點與 post-only credential 實測，M07 需將 token principal 接入 `AccountingPostScope` 或等價 AuthContext。
- 未跑瀏覽器 Playwright 視覺 E2E；前端已跑純函式測試、typecheck、lint 與 production build。
- 未聲稱 PostgreSQL owner／superuser 也受 append-only trigger 限制；其 DDL 能力須由部署角色分離控制。
