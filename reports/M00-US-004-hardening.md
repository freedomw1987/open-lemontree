# M00-US-004 Review 修補報告（M-01…M-10＋指定 LOW）

## 實作策略

保留 `0001_inventory_init.sql` 作為已落地版本，新增 `0002_inventory_hardening.sql`，由 `lt-inventory` migration version 2 套用。0002 以 `lt_inventory_definer` 角色的 `SECURITY DEFINER` 函式作為內部寫入通道，舊 GUC 判斷由新 trigger function 取代；即使 table owner 在 raw SQL session 設定 `inventory.ledger_write='on'` 也無效。所有 ledger、FIFO、結餘及狀態寫入由 trigger 檢查 `current_user`，並另有 TRUNCATE trigger，非僅依賴 REVOKE（避免 owner 繞過權限）。

`append_stock_ledger()` 在 DB 內完成 FIFO 扣減／建立、結餘投影、精確成本、負庫存政策與 ledger／negative alert Outbox；狀態函式亦會檢查雙邊調貨流水或盤點差異流水確實存在，不能只呼叫函式假完成。Rust repository 改用 `LedgerInput`／`LayerInput` 參數結構體，兩個 `#[allow(clippy::too_many_arguments)]` 已移除。

## 逐條實測證據

| 項目 | 修補 | 可重跑測試與實際輸出 |
|---|---|---|
| **M-01** | raw ledger INSERT 被唯一函式通道拒絕；合法函式同時寫 ledger、FIFO、balance、outbox | `m04_m01_m02_m03_m10_raw_sql_cannot_forge_ledger_layers_status_or_truncate`：`raw_ledger_insert=DENIED balance=10.0000 events=1`，結餘不再憑空增加。 |
| **M-02** | FIFO INSERT／UPDATE／DELETE 全由 DB guard 拒絕外部寫入；函式內才可變更 | 同一測試：`fifo_insert_update_delete=DENIED`。 |
| **M-03** | 單據 UPDATE 由 state-machine guard 拒絕；狀態函式另驗證必要流水 | 同一測試：`fake_status=DENIED fake_status_function=DENIED`；直接呼叫 completed／approved 亦因缺雙邊／差異流水而失敗。 |
| **M-04** | 核准先比對目前結餘與 `book_quantity`，不同即 409 要求重新盤點；差異用 book snapshot | `m04_m04_stock_take_rejects_book_quantity_changed_after_submission`：`http=409 count_adjustments=0 balance=15.0000 message="提交後帳面結餘已變動，請取消並重新盤點"`。 |
| **M-05** | 負庫存缺口建立 `deficit` 層（負 remaining_qty／remaining_value）；全量對帳不再以 `quantity >= 0` 過濾 | `m04_m05_negative_deficit_layers_reconcile_quantity_and_value_to_zero`：`before_qty=-3.0000 before_value=-30.0000 after_qty=0 after_value=0 mismatches=0`；原 24 輪混合測試亦改為全量並全綠。 |
| **M-06** | `page` 上限 1,000,000、`checked_mul` offset，三個查詢共用安全函式 | `m04_m06_m07_m08_pagination_and_openapi_rejections_are_safe_and_exact`：`huge_page=200`，空頁、無 panic／500；crate 單元測試驗證 `i64::MAX` 有界。 |
| **M-07** | 四個 JSON POST 改宣告 422；自訂 `EnvelopeQuery<T>` 把 Query rejection 轉 400 JSON ErrorEnvelope | 同一測試：`query_bad_type=400_JSON malformed_json=422`；OpenAPI issues POST 不再宣告不可達 400。 |
| **M-08** | optional Decimal 改 `Option<String>` schema；Query params 明確 `parameter_in=Query` | 同一測試：`optional_unit_cost=true`；三個 schema 的 required 均不含 unit_cost。Redocly 38ms 通過。 |
| **M-09** | 盤點使用獨立可留白成本欄位；留白不送 unit_cost，讓 server 最近 FIFO fallback 生效 | `inventoryCost.test.ts`：blank／whitespace → `undefined`，精確輸入保留；`npm test` 8/8，typecheck／lint／build 全綠。 |
| **M-10** | 新 trigger 不依賴 GUC；balances／ledger／FIFO／單據禁止 TRUNCATE | M-01 測試：`guc_bypass=DENIED truncate=DENIED`；測試實際先 `set_config(...,'on',true)` 再 UPDATE，仍失敗。 |

## 指定 LOW

| 項目 | 修補與證據 |
|---|---|
| **L-01** | CI 生成 OpenAPI 後新增 `git diff --exit-code openapi/openapi.json`；`m04_l01_checked_in_openapi_matches_generated` 直接比對簽入 JSON 與生成結果。二次生成 `/tmp` diff：`openapi_reproducible_diff_exit=0`。 |
| **L-03** | 調貨比對 source／destination／完整商品數量集合；盤點比對 warehouse／actual_quantity／unit_cost；同 key 不同 payload 409。輸出：`transfer_same_key_different_qty=409 stock_take_same_key_different_actual=409`。 |
| **L-04** | `LedgerInput`／`LayerInput` 取代多參數函式；全 crate 無 `#[allow]`，clippy `-D warnings` 通過。 |
| **L-05** | `stock:adjust` 標籤改為「入出庫與盤點調整」；M02 9 tests 繼續全綠。 |
| **L-06** | 每層新增 `remaining_value numeric(19,4)`，扣減與調貨以同一 4dp cost 移轉，API valuation 直接彙總此值。輸出：`layer_remaining_value=2.2220 signed_ledger_value=2.2220 scale=4 exact=true`。 |
| **L-08** | crate 內新增 2 個純單元測試：page offset 邊界／溢位、調貨及盤點狀態轉換；最終 `lt-inventory` unit binary `2 passed`。 |

## 最終回歸

- `cargo fmt --all --check`：exit 0。
- `cargo clippy --workspace --all-targets -- -D warnings`：`Finished`，0 error／0 warning。
- `cargo test --workspace` 全綠；原基線完全不變：api 5、error_envelope 3、M01 8、M02 9、M03 12、server 3、core 6、enterprise 3、events 4、foundation auth/config/setup 4/8/8。
- M04 原 11 個測試全部保留並通過，新增 7 個硬化／契約測試，現為 **18 passed**；`lt-inventory` **2 passed**；Doc-tests 全過。
- 60 併發真 tasks／真 pool／45 秒 timeout：**60 requests、33 成功、27 個 409、最終結餘 1.0000、326ms、0 deadlock**。
- 前端 typecheck／oxlint 通過，**8/8 tests**，build 25 modules，JS 298.15 kB（gzip 84.07 kB）。
- Redocly：`validated in 38ms`、`Woohoo! Your API description is valid.`；二次生成 diff exit 0。
- 詳細 raw SQL／HTTP 輸出：`reports/M00-US-004-hardening-evidence.txt`；全量輸出：`reports/M00-US-004-hardening-final-workspace.txt`。

## Out of scope（按 coordinator 判定）

- **L-02**：出入庫單冪等鍵留待 M06／US-005 POS，不在本輪增加。
- **L-07**：遵守禁區，沒有修改 `docs/backlog.md` 或任何 `docs/**`。
- M05 accounting 尚未落地；與會計科目 1201 的總帳對帳仍是 M05／US-011 前置條件。本輪已令 FIFO 層估值與 signed stock ledger 在 4dp 精確相等。
