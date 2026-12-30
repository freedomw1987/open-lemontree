# M00-US-005a — Runtime 受控通道內容不變式交付

## 結論

NEW-MEDIUM-1、NEW-LOW-1／2／3 全部修妥，無 waive。新增 `crates/lt-pos/migrations/0003_pos_write_invariants.sql`，不再信任 runtime caller 傳入嘅金額、journal link 或 FIFO 狀態；保留上一輪 7 個 reviewer hunk，今輪 reviewer 測試檔**零新增改動**。全 workspace **186 passed／0 failed／0 ignored**（baseline 181＋5 個新探針）。

## 1. Finding 對照

| Finding | DB／API 修改 | 新測試與實測 |
|---|---|---|
| NEW-MEDIUM-1 受控通道可造零帳 completed 單 | `pos_complete_sales_order` 要求非 NULL journal、同單同 org、借貸平衡、逐科目金額正確，並新增 FIFO ledger 數量／成本對單行檢查。 | `m06a_new_medium1_runtime_cannot_forge_completed_order_and_leaves_zero_residue`：runtime 偽造 `999999`＋NULL journal → `POS completion requires non-null journal_entry_id`；不存在 journal → `must belong to order and organization`；rollback 後 orders／je／ledger 全 0。 |
| NEW-LOW-1 journal 跨單／跨 org 掛鈎 | `id + source_id + source_type=pos_sale + organization_id` 四者同時匹配才准完成。 | 同一測試 `INVARIANT_CROSS_LINK`：拿第二張單 journal 完成第一張 → `POS completion journal must belong to order and organization`。 |
| NEW-LOW-2 order total／payment 無一致性 | `pos_insert_order` 逐行驗 `quantity×unit_price=gross`、`gross−行折扣−整單折扣=line_total`；再驗 Σgross=subtotal、Σdiscounts=discount_total、Σtax／shipping、`Σline_total+tax+shipping=total`、`payment.amount=total`。 | `m06a_new_low2_insert_order_rejects_bad_totals_and_payment`：total mismatch → `POS order total does not equal discounted lines plus tax and shipping`；payment mismatch → `POS payment amount must equal order total`；零殘留。 |
| NEW-LOW-3 413 prefix 過寬 | middleware predicate 由全 `/api/v1/pos/` POST 收窄到 exactly `/checkout`、`/orders`、`/orders/{id}/returns` 三條有 body extractor 路由。 | `m06a_new_low3_body_prefilter_only_covers_three_body_routes`：三條路由 3 MiB 全 413；complete 大 body 仍 201、cancel 大 body 仍 200；兩者 OpenAPI 無 413，契約一致。 |

`line_total` 喺現有 schema 係扣除行折扣＋整單折扣後淨額，因此 insert 端採用等價且更完整嘅 `Σline_total+tax+shipping=total`，而唔係會重複扣折扣嘅字面公式；呢個係按實際資料語意收緊，唔係放寬。

## 2. `pos_complete_sales_order` 逐條不變式

| 檢查 | 實際落點／規則 | 測試輸出 |
|---|---|---|
| 1 非 NULL | `p_journal_entry_id IS NOT NULL` | `RUNTIME_FORGE_NULL ERROR: POS completion requires non-null journal_entry_id` |
| 2 單據歸屬 | `id + source_id=order.id::text + source_type=pos_sale + organization_id=order.org` | `RUNTIME_FORGE_UNKNOWN`／`INVARIANT_CROSS_LINK`：`journal must belong to order and organization` |
| 3 借貸平衡 | `Σdebit=Σcredit` | `INVARIANT_03_unbalanced ERROR: POS completion journal is not balanced` |
| 4 資金 | `Σdebit(1001/1002/1101)=order.total` | `INVARIANT_04_funding ERROR: funding debit does not equal order total` |
| 5 總額收入 | `Σcredit(4001)=order.total+discount−tax−shipping`（即 order.subtotal；稅／運費另有獨立科目） | `INVARIANT_05_gross ERROR: 4001 gross revenue does not equal net plus discount` |
| 6 折扣 | `Σdebit(4002)=order.discount_total`；零折扣即金額 0、不可有正數 4002 行 | `INVARIANT_07_discount ERROR: 4002 discount does not equal order discount` |
| 7 COGS | `Σdebit(5101)=Σsales_order_lines.cogs_total=Σcredit(1201)` | `INVARIANT_06_cogs ERROR: COGS does not match order lines` |
| 8 聚合交叉核對 | `Σdebit=order.total+discount+Σcogs` | `INVARIANT_08_aggregate ERROR: aggregate debit does not match order totals` |
| 額外稅 | `Σcredit(2002)=order.tax_total` | `INVARIANT_TAX ERROR: 2002 tax credit does not match order tax` |
| 額外運費 | `Σcredit(4003)=order.shipping_total` | `INVARIANT_SHIPPING ERROR: 4003 shipping credit does not match order shipping` |
| 額外 FIFO | ledger 行數＝單行數、`Σtotal_cost=Σcogs`、`Σquantity=−Σline.quantity` | `INVARIANT_09_fifo ERROR: FIFO ledger does not match order lines` |

第 5 條按實際稅／運費科目落點調整為 `total+discount−tax−shipping`，與 coordinator 指定嘅「按實際科目落點寫等價嚴格檢查」一致；另以 2002／4003 明確驗稅／運費，無靜默放寬。額外 FIFO 檢查封住「砌到合法 journal、但完全無庫存流水」嘅變種。

三種正路全部 201：

```text
STRICT_COMPLETION_plain http=201 total="200.0000"
STRICT_COMPLETION_discount http=201 total="180.0000"
STRICT_COMPLETION_tax_shipping http=201 total="197.8800"
```

## 3. Runtime 三段偽造實測

測試用 `SET SESSION AUTHORIZATION lt_app`，並斷言 `current_user=session_user=lt_app`、NOSUPERUSER；攻擊交易 rollback 後再數全表：

```text
RUNTIME_FORGE_NULL ERROR: POS completion requires non-null journal_entry_id
RUNTIME_FORGE_UNKNOWN ERROR: POS completion journal must belong to order and organization
RUNTIME_INSERT_MISMATCH ERROR: POS order subtotal does not equal line gross totals
RUNTIME_FORGE_RESIDUE orders=0 je_count=0 ledger_count=0
```

原始輸出：`reports/M00-US-005a-invariants-targeted-green.txt`。

## 4. 點解唔合併成單一 `pos_checkout(...)`

今輪選擇**保留 9 條低階原語＋補內容不變式**，而唔係重寫成單一高階 DB 函式：現有 Rust orchestration 已經證明 M04 FIFO、M05 journal、POS 單據、outbox 同事務且有 186 項測試；搬入單一 PL/pgSQL 會重複 M04／M05 受控邏輯、擴大 migration 與死鎖風險，亦令回歸成本急升。新 DB 檢查直接喺完成點封住偽造路徑，風險較小且正路零回歸；後續若要再收斂權限，可另行設計高階函式，而唔係倉促重寫。

## 5. 全量驗證

| 項目 | 實際結果 | 證據 |
|---|---|---|
| TDD 紅 | runtime NULL complete、total/payment mismatch、逐科目錯誤 journal 全部曾成功；LOW-3 明確 Content-Length 下 complete 錯回 413 | `reports/M00-US-005a-invariants-tdd-red.txt`（LOW-3 紅輸出亦已於對話實跑） |
| 新探針 | 5／5 全綠，含所有逐科目 ERROR 與正路 201 | `reports/M00-US-005a-invariants-targeted-green.txt` |
| Workspace | **186 passed／0 failed／0 ignored**；POS 20／20、reviewer 18／18 | `reports/M00-US-005a-invariants-workspace-final.txt` |
| fmt／Clippy | fmt exit 0；clippy `Finished`、0 error／0 warning | `reports/M00-US-005a-invariants-clippy-final.txt` |
| OpenAPI | `gen-openapi` 到 `/tmp` 後 diff 0；Redocly valid | `reports/M00-US-005a-invariants-openapi-final.txt` |
| 前端 | typecheck／lint／build 全綠、12 tests pass | `reports/M00-US-005a-invariants-frontend-final.txt` |
| 禁區 | `docs/**`、`prototype/**` 0 改動；今輪只有新 `0003_pos_write_invariants.sql`；假綠掃描 0；reviewer diff 仍只有上一輪 7 hunk | 本報告 |

非零 binary：accounting 3；api 5；error 3；M01 8；M02 9；M03 12；M04 18；**POS 20**；**reviewer 18**；M06-import 18＋1；M05 14＋2＋10＋1；server 3；csv 3；core 6；enterprise 3；events 4；foundation 4＋8＋8；inventory 2；pos unit 3。合計 **186**，無 baseline 下跌。

## 6. AC／DoD 回歸表

| 條目 | 結果 |
|---|---|
| AC-1 原子結帳／FIFO／複式 | plain／discount／tax+shipping 全部 201；FIFO、資金、收入、折扣、稅、運費、COGS 逐項對單；失敗零殘留 |
| AC-2 冪等 | 同 key 真併發只 1 單 1 流水；不同 payload 409；跨 org 同 key 隔離 |
| AC-3 退貨回沖 | 原 FIFO 層還原、收入＋COGS 反分錄、超退 API／DB 均拒、partial→refunded |
| AC-4 精確金額／收據 | 4dp 折扣／稅／運費計算與收據全綠；insert 端新增逐行及總額一致性 DB 保證 |
| AC-5 日結 | reviewer gross=800、net=700、COGS=70、毛利=630，與獨立 SQL 全格相等 |
| DoD-1 定點十進位 | 全部 NUMERIC 精確比較，無浮點回歸 |
| DoD-2 Idempotency-Key | 結帳／退貨重放全綠，併發零超賣零死鎖 |
| DoD-4 狀態機 | 合法轉換全過；runtime 無法再跳成無帳 completed |
| DoD-5 事件 | order.completed／order.refunded schema 1.0，同事務與 COMMIT 回滾測試全過 |
| DoD-6 Journal 平衡＋追溯 | 逐科目、聚合、source/org、FIFO 全部驗證；可追溯性較上輪更嚴 |

## 7. 未驗證／剩餘

- 未在 GitHub Actions 實跑；本地同等檢查全過。
- `prototype/**` 舊權限字串屬 coordinator 技術債，本輪依禁區未觸碰。
- 無其他後端未完成項；5b 前端不在本輪範圍。

## 8. 本輪修改檔案

- `crates/lt-pos/migrations/0003_pos_write_invariants.sql`
- `crates/lt-pos/src/lib.rs`
- `crates/lt-api/src/middleware.rs`
- `crates/lt-api/tests/m00_us_005a.rs`
- `reports/M00-US-005a-invariants-tdd-red.txt`
- `reports/M00-US-005a-invariants-targeted-green.txt`
- `reports/M00-US-005a-invariants-workspace-final.txt`
- `reports/M00-US-005a-invariants-clippy-final.txt`
- `reports/M00-US-005a-invariants-frontend-final.txt`
- `reports/M00-US-005a-invariants-openapi-final.txt`
- `reports/M00-US-005a-invariants-implementation.md`
