# M00-US-005a — Review hardening 交付（2 MEDIUM＋2 LOW）

## 結論

四項 finding 全部修妥，無 waive。新增 `crates/lt-pos/migrations/0002_pos_hardening.sql`，以 `lt_pos_definer`＋`current_user` 建立唯一受控單據寫入通道，無 client 可設定 GUC 後門；既有 migration 零改動。全 workspace **181 passed／0 failed／0 ignored**，包括作者 POS **15／15**、reviewer **18／18**；Clippy、fmt、OpenAPI drift／Redocly、前端四項全綠。

## 1. Finding 對照

| Finding | 修改 | 新測試 | 實測 |
|---|---|---|---|
| MEDIUM-1 幽靈退貨推高 refunded_total | `sales_returns`／`sales_return_lines` BEFORE INSERT 只准 `lt_pos_definer`；正路改經 9 個 SECURITY DEFINER 函式。`refunded_total` 只等於同時有退貨行、FIFO ledger、journal 的有效退貨總和；直接 UPDATE 會被拒。 | `m06a_medium1_ghost_return_and_refunded_total_tampering_are_rejected`；reviewer `rv_db_guard_gap_ghost_return_can_inflate_refunded_total` 改為新安全預期 | `direct POS return writes are forbidden`；`refunded total must equal posted returns`；幽靈零殘留，API 退貨 201、`refunded_total=100.0000` |
| MEDIUM-2 直插假 completed 單 | `sales_orders` BEFORE INSERT 只准 definer，且強制 `pending`、`paid_total=0`、`refunded_total=0`、無 journal link；UPDATE 狀態／金額同樣只准 definer，原狀態機與不可變錯誤保持。 | `m06a_medium2_fake_completed_order_insert_is_rejected_without_residue`；reviewer 兩個 fake-order 測試改為新安全預期 | `direct POS order writes are forbidden`；零殘留，正路 checkout 201 |
| LOW-1 死權限碼 | **移除** `pos:return`／`pos:summary`：全 repo 無端點使用，且 POS 第一次上線，無既有部署需要兼容；保留 `pos:create/refund/read/day_close` 為單一真相。 | `m06a_low1_permission_catalog_removes_dead_pos_codes`；reviewer `rv_permission_catalog_pos_legacy_codes_are_dead` | catalog 不再公開舊碼；`is_known=false`；有效碼員工實際退貨 201、日結 200 |
| LOW-2 超大 body 非 413 | POS 三條 JSON 寫路由 per-route `DefaultBodyLimit=1 MiB`；中介層 Content-Length 預檢；stream rejection 映射 `PAYLOAD_TOO_LARGE`；OpenAPI 加 413。 | `m06a_low2_pos_oversized_body_is_413_and_login_limit_is_unchanged`；reviewer `rv_contract_oversized_body_is_json_not_plain_text` | POS 3 MiB → **413 PAYLOAD_TOO_LARGE**、零落單；login 1.15 MiB 正常 200，證明非 POS 行為不變；三個寫 operation 有 413 契約 |

原始 SQL／ACL 輸出見 `reports/M00-US-005a-hardening-sql-evidence.txt`：

```text
MEDIUM1_SQL ghost_insert=DENIED::direct POS return writes are forbidden; use SECURITY DEFINER POS functions
MEDIUM1_SQL refunded_total_update=DENIED::refunded total must equal posted returns
MEDIUM2_SQL fake_completed_insert=DENIED::direct POS order writes are forbidden; use SECURITY DEFINER POS functions
M06_OVER_REFUND_SQL quantity=1_after_fully_refunded=DENIED::refund quantity exceeds original order quantity
POS_DEFINER_ACL functions=9 public_execute=0 runtime_controlled_execute=true runtime_raw_insert=DENIED::direct POS order writes are forbidden
```

## 2. 受控函式與測試可達性

- 9 個 definer 函式係**正式生產 API 共用入口**，唔係 test-only 後門：建立 pending order／payment／lines、COGS 更新、完成／取消、退貨單／行、FIFO 退貨數量、退貨 journal、退款狀態。
- 所有函式 `REVOKE ALL FROM PUBLIC`，owner=`lt_pos_definer`，只 grant definer 與正式 runtime role；9／9 `proacl` 無 PUBLIC，`SET ROLE lt_app` raw INSERT 仍被 trigger 拒絕。
- Reviewer 跨組織 unique fixture 用同一個正式 `pos_insert_order`，只能建立 pending 單，不可直插 completed；其用途係令 DB unique constraint 可達，唔改變權限邊界。
- `pos_guard_return_quantity` 先驗累計上限，再驗受控通道，所以 reviewer `quantity=999` 仍然命中**原本超退錯誤** `refund quantity exceeds original order quantity`，唔係誤落「未授權直插」路徑。

## 3. Reviewer 測試差分（恰好 7 hunk）

原始快照：`/tmp/m00_us_005a_review_before_hardening.rs`；最終 diff：`reports/M00-US-005a-reviewer-seven-hunks.diff`（`HUNK_COUNT=7`）。其餘 **11 個 reviewer tests 完全 byte 相同**，冇第 8 段改動。

| Hunk | Test（名稱保留） | 新預期／設置 |
|---|---|---|
| 1 | `rv_ac3_refund_restores_original_layer_and_db_blocks_over_refund` | 只改 rogue header 設置為正式 `pos_insert_sales_return`；`quantity=999` 與超退錯誤斷言、FIFO／refunded_total 斷言不變 |
| 2 | `rv_db_guards_block_owner_and_runtime_role` | 假 completed INSERT 由 `is_ok` 改為實際錯誤 `direct POS order writes are forbidden`＋零殘留 |
| 3 | `rv_permission_catalog_pos_legacy_codes_are_dead` | 舊碼不再公開、`is_known=false`；新碼員工實際退貨／日結成功 |
| 4 | `rv_db_guard_gap_ghost_return_can_inflate_refunded_total` | 幽靈退貨拒絕、直改 refunded_total 拒絕、金額保持 0、庫存不變 |
| 5 | `rv_contract_oversized_body_is_json_not_plain_text` | 由舊 422 改為 **413 PAYLOAD_TOO_LARGE**＋零落單 |
| 6 | `rv_db_guard_gap_fake_completed_order_insert_is_accepted` | 假 completed INSERT 拒絕＋零殘留 |
| 7 | `rv_ac2_cross_organization_same_idempotency_key_is_isolated` | fixture 改正式 `pos_insert_order`；org2 同 key 成功／同 org duplicate key 的斷言逐字保留 |

## 4. 全量驗證證據

| 項目 | 實際結果 | 檔案 |
|---|---|---|
| TDD 紅 | 新 MEDIUM 2 tests 均 raw insert `rows_affected=1` 而失敗；LOW-1 舊碼存在；LOW-2 實得 422 | `reports/M00-US-005a-hardening-tdd-red.txt` |
| 針對性綠 | POS 15／15、reviewer 18／18 | `reports/M00-US-005a-hardening-targeted-green.txt` |
| fmt | `cargo fmt --all --check` exit 0 | `reports/M00-US-005a-hardening-clippy-final.txt` |
| Clippy | `cargo clippy --workspace --all-targets -- -D warnings` → Finished，0 error／0 warning | 同上 |
| Workspace | **181 passed／0 failed／0 ignored**；逐 binary 見下段 | `reports/M00-US-005a-hardening-workspace-final.txt` |
| OpenAPI | 重新生成 `diff` 0；Redocly valid；11/11 POS operation 有 security＋x-permission；3 個寫 operation 有 413 | `reports/M00-US-005a-hardening-openapi-final.txt` |
| 前端 | typecheck／lint／build 全綠；12 tests pass | `reports/M00-US-005a-hardening-frontend-final.txt` |
| 禁區 | `docs/**`、`prototype/**` 自本輪起 0 改動；migration 只有新 `0002_pos_hardening.sql`；repository 無直接 `insert/update sales_*`；GUC／假綠掃描 0 | 本報告與 diff |

非零 binary：accounting domain 3；api 5；error_envelope 3；M01 8；M02 9；M03 12；M04 18；**M06-POS 15**；**reviewer 18**；M06-import 18＋1；M05 14＋2＋10＋1；server 3；catalog csv 3；core 6；enterprise 3；events 4；foundation 4＋8＋8；inventory 2；pos unit 3。合計 **181**，baseline 無下跌。

## 5. AC／DoD 回歸對照

| 條目 | 結果與實測 |
|---|---|
| AC-1 原子結帳／FIFO／複式 | POS 2 件 COGS 30、結餘 3；D1001 200=C4001 200、D5101 30=C1201 30；reviewer journal-stage＋deferred COMMIT 失敗均全表零殘留 |
| AC-2 冪等 | 真併發同 key 只 1 單 1 流水；不同 payload 409；跨組織同 key 成功、同 org duplicate key 被拒 |
| AC-3 退貨回沖 | 原 FIFO 層還原、AR 保留、partial→refunded、同 key 回原退貨單；API／DB 超退均拒，DB 錯誤仍是 `refund quantity exceeds original order quantity` |
| AC-4 精確金額／收據 | 原 4dp 多項折扣／稅／運費與退貨測試全綠；API 字串＝DB NUMERIC；JSON number 422 |
| AC-5 日結 | reviewer 獨立 fixture：gross 800、refund 100、net 700、COGS 70、毛利 630；1001/1002/1101 逐格與獨立 SQL 相等 |
| DoD-1 精確十進位 | `rust_decimal`＋NUMERIC(19,4)，無浮點回歸 |
| DoD-2 Idempotency-Key＋併發重放 | 結帳／退貨重放全綠，併發 30／50 零超賣零死鎖 |
| DoD-4 狀態機 | pending→completed/cancelled、completed→partially_refunded/refunded；非法轉換與直改均被 DB 拒 |
| DoD-5 事件 | order.completed／order.refunded schema 1.0、actor/store/payload 齊；COMMIT 失敗事件零殘留 |
| DoD-6 Journal 平衡＋追溯 | Σdebit=Σcredit、AR party、FIFO COGS、source_id 對 order/return 全部通過 |

## 6. 未驗證／剩餘

- 未在 GitHub Actions 實跑；本地已跑完整同等檢查。
- 無後端未完成項；5b 前端不在本輪範圍，現有 web-admin 無回歸。

## 7. 本輪修改檔案

- `crates/lt-pos/migrations/0002_pos_hardening.sql`
- `crates/lt-pos/src/lib.rs`
- `crates/lt-pos/src/repository.rs`
- `crates/lt-identity/src/permissions.rs`
- `crates/lt-api/src/middleware.rs`
- `crates/lt-api/src/routes/mod.rs`
- `crates/lt-api/src/routes/pos.rs`
- `crates/lt-api/tests/m00_us_005a.rs`
- `crates/lt-api/tests/m00_us_005a_review.rs`
- `openapi/openapi.json`
- `reports/M00-US-005a-hardening-tdd-red.txt`
- `reports/M00-US-005a-hardening-targeted-green.txt`
- `reports/M00-US-005a-hardening-workspace-final.txt`
- `reports/M00-US-005a-hardening-clippy-final.txt`
- `reports/M00-US-005a-hardening-frontend-final.txt`
- `reports/M00-US-005a-hardening-openapi-final.txt`
- `reports/M00-US-005a-hardening-sql-evidence.txt`
- `reports/M00-US-005a-reviewer-seven-hunks.diff`
- `reports/M00-US-005a-hardening-implementation.md`
