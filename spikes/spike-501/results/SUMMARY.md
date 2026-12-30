# SPIKE-501 實測結果摘要

- 執行日期：2026-12-28
- 環境：Apple M4（10 核）／16 GB RAM／macOS 27.4／Docker 29.10.2
- PostgreSQL 16.16（`postgres:16-alpine`，digest `sha256:e7642ac3e515e24afb33f63eb6a21f3326e4c0ae6110129f5ef206ee48502c93`）
- rustc 1.99.0 / cargo 1.99.0
- 設定：`max_connections=300`、`shared_buffers=512MB`、`deadlock_timeout=200ms`、`log_lock_waits=on`
- 原始數據：本目錄 `*.json`（每組量測逐項記錄 p50/p95/p99/max、實際 EXPLAIN 計畫、不變式核對結果）

---

## 一、DoD-2：JSONB Custom Fields + GIN 索引查詢效能（目標 P95 < 100ms）

### 1 萬級商品（10,000 筆，16 併發，每查詢 1,500 次）→ 全部達標

| 查詢形狀 | 無索引 P95 | GIN P95 | GIN＋運算式索引 P95 |
| --- | --- | --- | --- |
| 等值過濾 + `ORDER BY id LIMIT 20` | 1.47ms | 1.39ms | 1.42ms |
| 等值過濾 `LIMIT 20` | 1.37ms | 1.36ms | 1.31ms |
| **自定義欄位精準反查單筆** | 5.14ms | **1.37ms** | **1.27ms** |
| **COUNT 全部符合筆數** | 5.48ms | **3.32ms** | **2.76ms** |
| **數值範圍過濾** | 9.83ms | 9.77ms | **2.86ms** |
| 多欄 AND | 1.59ms | 1.52ms | 1.44ms |
| custom field + 正規欄位 | 1.80ms | 1.42ms | 1.50ms |
| 字串前綴 LIKE | 2.53ms | 3.42ms | 2.06ms |
| 深頁 OFFSET 分頁 | 3.83ms | 3.15ms | 3.25ms |
| 條碼精準查詢 | 1.53ms | 1.44ms | 1.37ms |

**結論：27/27 組合 P95 < 100ms，最差 9.83ms（餘裕 > 10 倍）。**
資料來源：`jsonb_bench_10000_rows.json`

### 10 萬級商品（100,000 筆）→ 25/27 達標，2 個失敗點即為關鍵設計約束

| 查詢形狀 | 無索引 P95 | GIN P95 | GIN＋運算式索引 P95 |
| --- | --- | --- | --- |
| **自定義欄位精準反查單筆** | **39.54ms** | **1.40ms** | **1.35ms** |
| COUNT 全部符合筆數 | 37.88ms | 21.78ms | 21.78ms |
| **數值範圍過濾** | **102.82ms ❌** | **101.97ms ❌** | **14.29ms ✅** |
| 字串前綴 LIKE | 2.99ms | 3.28ms | 1.61ms |
| 條碼精準查詢 | 1.43ms | 1.43ms | 1.36ms |
| 等值過濾 + `ORDER BY id LIMIT 20` | 1.46ms | 1.89ms | 1.44ms |

**三個可直接落規格的發現**

1. **GIN 的價值在高選擇性查詢**：10 萬級由 39.54ms → 1.40ms（**28 倍**）。
2. **GIN 對數值範圍完全無效**（102.82 → 101.97ms），必須為 `number`／`date` 型 `filterable` 欄位
   另建 **btree 運算式索引**（→ 14.29ms，**7 倍**）。否則 10 萬級會**超出 P95 < 100ms 目標**。
3. **`ORDER BY id LIMIT 20` 用不到任何 JSONB 索引**：PostgreSQL 走 primary key 有序掃描
   「邊掃邊過濾」，所以列表端點效能要靠 **keyset pagination**，不是靠 GIN。

資料來源：`jsonb_bench_100000_rows.json`

---

## 二、DoD-3：≥50 併發搶扣同一商品庫存 + 同步更新會計科目餘額

每個 attempt 於單一 PostgreSQL Transaction 內完成：
`stock_balances FOR UPDATE` → FIFO 成本層（`ORDER BY seq FOR UPDATE`）→ 不可變 `stock_ledger`
→ `accounts FOR UPDATE`（`ORDER BY id`）→ 借貸平衡分錄（`ΣDebit == ΣCredit`）→ COMMIT。

| 情境 | 併發 | 嘗試 | 成功 | 拒絕 | **死鎖** | 吞吐 | P95 | 零超賣 | 借貸全平 | FIFO==1201 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| **A 同一商品 + 升序鎖序** | 50 | 1,000 | 600 | 400 | **0** | 645.5 ops/s | 279.5ms | ✅ | ✅ | ✅ |
| **B 跨 2 商品 + 隨機鎖序（反例）** | 50 | 1,000 | 25 | 0 | **975** | 10.9 ops/s | 10,546ms | ✅ | ✅ | ✅ |
| **C 跨 2 商品 + 升序鎖序** | 50 | 1,000 | 300 | 700 | **0** | 934.3 ops/s | 266.9ms | ✅ | ✅ | ✅ |
| D 同一商品 + 升序（加碼） | 200 | 2,000 | 600 | 1,400 | **0** | 674.7 ops/s | 1,477.9ms | ✅ | ✅ | ✅ |
| E 同 A + `deadlock_timeout=1s` | 50 | 1,000 | 600 | 400 | 0 | 643.6 ops/s | 302.8ms | ✅ | ✅ | ✅ |

資料來源：`concurrency_*_50w.json`、`concurrency_a_same_product_ordered_200w.json`、`concurrency_a_same_product_ordered_50w_dt1s.json`

### 核對的不變式（每個情境都跑）

| 不變式 | 檢查方式 | 結果 |
| --- | --- | --- |
| 零超賣 | 成功筆數 ≤ 期初庫存；結餘 = 期初 − 成功筆數 | ✅ 全部成立 |
| 帳實一致 | `SUM(stock_ledger.qty_delta)` == `stock_balances.qty` | ✅ 差異 0 |
| 無負庫存 | `COUNT(stock_ledger WHERE balance_after < 0)` | ✅ 0 筆 |
| 借貸全平 | 全帳 `ΣDebit − ΣCredit` == 0；無不平分錄；科目餘額 == 分錄淨額 | ✅ 全部成立 |
| FIFO 估值守恆 | `Σ(qty_remaining × unit_cost)` == 科目 `1201` 餘額 | ✅ 差異 0 |
| 無死鎖 | SQLSTATE `40P01` 計數（升序鎖序情境） | ✅ 0 次 |

### 最重要的兩個結論

1. **鎖排序是「必要設計」而非「可選優化」——已用反例證明**：
   同一負載下升序鎖序 0 死鎖（C），隨機鎖序 975/1,000 死鎖（B，97.5%），
   吞吐由 934.3 崩至 10.9 ops/s（**86 倍**）。
   → `docs/system-design.md` §4.1 的鎖排序契約必須寫進程式碼審查清單，並以測試守護。

2. **真正的擴展性風險：單一熱門商品行的吞吐上限約 650–740 ops/s**。
   200 併發時吞吐不升、P95 由 280ms 惡化到 1,478ms（鎖排隊）。
   把 `deadlock_timeout` 由 200ms 調至 1s **無改善**（279.5ms → 302.8ms，屬雜訊），
   證明尾延遲來自鎖排隊而非死鎖偵測開銷。
   → 需要在 M00-US-005（POS）設計熱門商品節流／佇列。

---

## 三、能否滿足 M00-US-003 / M00-US-004 / M00-US-010？

| US | 要求 | 本 Spike 證據 | 判定 |
| --- | --- | --- | --- |
| **M00-US-003** AC-1 | 條碼精準查詢 200ms 內 | P95 1.36–1.53ms（10 萬級） | ✅ 大幅達標 |
| **M00-US-003** AC-2 | Custom Fields 存 JSONB、可依 `filterable` 檢索 | GIN containment 正確且快（10 萬級高選擇性 1.40ms） | ✅ 達標（**附條件**：`number`／`date` 型 `filterable` 欄位必須另建 btree 運算式索引，否則 10 萬級 P95 破 100ms） |
| **M00-US-003** AC-3 | 型別／必填驗證攔截 | 本 Spike 未實作驗證引擎（僅 Schema 表結構） | ⚠️ **未驗證**，屬 M00-US-003 實作範圍 |
| **M00-US-003** DoD | SKU／條碼 DB 層唯一索引 | Schema 已建 `UNIQUE`，併發下未壓測 | ⚠️ 部分驗證 |
| **M00-US-004** AC-2 | 併發下零超賣、無負庫存 | 50 併發（1000 次嘗試、庫存不足 400 次）→ 恰好 600 成功、結餘 0、無負結餘；200 併發同樣零超賣 | ✅ 達標 |
| **M00-US-004** AC-5 | FIFO 批次成本層、存貨估值守恆 | 五個情境 `Σ(qty_remaining×unit_cost) == 科目 1201`，差異 0 | ✅ 達標（**限單倉單商品情境**，跨倉調貨守恆未驗證） |
| **M00-US-004** DoD | 結餘可由流水重算核對 | `SUM(qty_delta)` == 結餘，五情境差異 0 | ✅ 達標 |
| **M00-US-004** DoD | 行鎖或樂觀鎖控制併發 | `SELECT ... FOR UPDATE` + 鎖排序；已用反例證明排序必要性 | ✅ 達標 |
| **M00-US-010** AC-2 | 單一原子交易寫入不可變分錄、借貸必平 | 全部情境 `ΣDebit − ΣCredit == 0`、無不平分錄；死鎖回滾 975 次亦零殘留 | ✅ 達標 |
| **M00-US-010** AC-2 | 借貸不平 / 明細 < 2 行 / AR-AP 缺往來對象 → 422 零寫入 | 原型僅做 `ΣDebit == ΣCredit` 檢查，未實作 AR/AP 往來對象驗證 | ⚠️ **未驗證**，屬 M00-US-010 實作範圍 |
| **M00-US-010** AC-3 | 已過帳禁改、紅沖更正 | 未實作 | ⚠️ **未驗證**，屬 M00-US-010 實作範圍 |
| **M00-US-010** AC-4 | Trial Balance 全帳借貸 100% 相等 | 全帳借貸差 0、科目餘額 == 分錄淨額（已具備 100% 平衡的底層保證） | ✅ 底層保證成立；TB 端點與 AR/AP 分拆未實作 |
| **M00-US-010** DoD | 定點十進位、禁浮點 | 全鏈路 `rust_decimal` ＋ PostgreSQL `NUMERIC(18,4)`，金額運算零浮點 | ✅ 達標 |
| **M00-US-010** DoD | 併發過帳餘額一致 | 50／200 併發下科目餘額與明細淨額 100% 一致 | ✅ 達標 |

### 未涵蓋範圍（本 Spike 刻意不做，非失敗）

- 跨倉調貨的雙邊守恆與批次成本平移
- AR／AP 往來對象強制標注與 Sub-ledger 分拆
- 紅沖（Reversing Entry）與已過帳禁改
- `Idempotency-Key` 冪等重放
- Custom Fields 型別／必填驗證引擎
- OpenAPI 3.1 規格檔實際生成與 validator 驗證（留待 TECH-401）
- Axum vs Actix-web 同條件 micro-benchmark（理由見 ADR §6.3）

---

## 四、重跑方式

```bash
bash spikes/spike-501/scripts/run_all.sh
```

前置：Docker daemon 已啟動。全跑一輪約 5–10 分鐘
（情境 B 因大量死鎖重試會較慢，屬預期結果）。
