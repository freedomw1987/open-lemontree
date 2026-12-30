# SPIKE-501：Rust 技術棧選型與 JSONB／庫存併發行鎖驗證

> Backlog：`SPIKE-501`（Module `M01-foundation`，P0，5 SP，依賴：無）
> 狀態：DoD-1／DoD-2／DoD-3 全部完成，待交付審核（`dav-reviewer`）
> 日期：2026-12-28

本 Spike 係整個專案架構風險最高的一點，目標係喺全面開工前用低成本實驗確認技術可行性。
**本目錄係自足嘅驗證原型，唔屬於正式產品代碼**（正式 Workspace 骨架由 `TECH-401` 建立）。

---

## 一、交付物一覽

| 交付物 | 路徑 | 對應 DoD |
| --- | --- | --- |
| 技術選型 ADR | `ADR-0001-rust-tech-stack.md` | **DoD-1** |
| 實測結果摘要（含達標判定） | `results/SUMMARY.md` | DoD-2、DoD-3 |
| 原始壓測數據（JSON） | `results/*.json` | DoD-2、DoD-3 |
| 可重現腳本 | `scripts/run_all.sh` | DoD-2、DoD-3 |
| 驗證原型（Rust） | `proto/` | DoD-2、DoD-3 |
| 資料庫 Schema | `sql/001_schema.sql` | DoD-2、DoD-3 |
| PostgreSQL 環境 | `docker-compose.yml` | — |

## 二、一鍵重現

```bash
# 前置：Docker daemon 已啟動（macOS: open -a Docker）
bash spikes/spike-501/scripts/run_all.sh
```

腳本會依序：起 PostgreSQL 16 → 建 Schema → 跑 `cargo fmt --check` ＋ `clippy -D warnings`
→ 跑探針測試 → 1 萬級 JSONB 壓測 → 10 萬級 JSONB 壓測 → 50 併發行鎖壓測（3 情境）→ 200 併發加碼。

### 手動分步

```bash
cd spikes/spike-501
docker compose up -d
docker exec -i spike501-pg psql -U lemon -d spike501 -v ON_ERROR_STOP=1 -q < sql/001_schema.sql

cd proto
export DATABASE_URL="postgres://lemon:lemon@127.0.0.1:55432/spike501"
export SPIKE_RESULTS_DIR="$(cd .. && pwd)/results"

cargo test --release -- --test-threads=1          # 探針／回歸
cargo run --release --bin seed -- 10000           # 產生 1 萬商品
cargo run --release --bin bench_jsonb -- 1500 16  # DoD-2 壓測
cargo run --release --bin bench_concurrency -- a_same_product_ordered 50 20   # DoD-3
```

## 三、原型結構

```
proto/
├── src/lib.rs                        # 連線池、百分位數、鎖排序枚舉、死鎖判定
├── src/ops.rs                        # 核心：結帳交易、FIFO 扣減、複式過帳、不變式核對
├── src/bin/seed.rs                   # 產生 N 個商品（含 JSONB Custom Fields）＋ Schema 定義
├── src/bin/bench_jsonb.rs            # DoD-2：JSONB × 索引配置 × 查詢形狀 效能量測
├── src/bin/bench_concurrency.rs      # DoD-3：併發搶扣 + 同步過帳 壓測
└── tests/invariants.rs               # 探針：零超賣／借貸全平／FIFO 守恆／鎖排序必要性
```

### 探針（`tests/invariants.rs`，4 條）

| 測試 | 守護的不變式 |
| --- | --- |
| `given_50_workers_on_same_product_when_stock_scarce_then_no_oversell_and_balanced` | 50 併發搶同一商品 → 零超賣、帳實一致、借貸全平、FIFO==1201、無死鎖 |
| `given_two_products_when_locks_ordered_then_no_deadlock` | 升序鎖序 → 零死鎖（正例） |
| `given_two_products_when_locks_unordered_then_deadlocks_are_observed` | 隨機鎖序 → **必須觀察到死鎖**（反例；若為 0 則實驗無效，測試會紅） |
| `given_gin_index_when_querying_then_results_match_seq_scan` | GIN 索引不得改變查詢結果（正確性） |

> 第 3 條係刻意設計嘅「反例測試」：佢唔係測功能，係測**實驗有效性** ——
> 確保「鎖排序防死鎖」呢個結論唔係因為併發度不足而得出嘅假象。

## 四、關鍵發現（詳見 `results/SUMMARY.md` 與 ADR）

1. **DoD-2 達標**：1 萬級商品篩選 **27/27 組合 P95 < 100ms**（最差 9.83ms，餘裕 > 10 倍）。
2. **GIN 唔係萬能**：10 萬級下，自定義欄位精準反查由 39.54ms → 1.40ms（28 倍），
   但**數值範圍過濾 GIN 完全無效**（102.82ms → 101.97ms），必須另建 btree 運算式索引（→ 14.29ms）。
   → 這是一條**必須寫進 M00-US-003 實作規格**的發現。
3. **鎖排序係必要設計**：同一負載下升序鎖序 0 死鎖、隨機鎖序 **975/1,000 死鎖**，吞吐差 **86 倍**。
4. **零超賣、借貸全平、FIFO 估值守恆全部成立**，連 975 次死鎖回滾下帳仍然 100% 平。
5. **真正風險係熱點商品吞吐上限 ~650–740 ops/s**，需要 POS 層節流／佇列設計。

## 五、明確限制

- 本 Spike 係**最小驗證原型**，唔係產品代碼：無 API 層、無認證、無錯誤信封、無 migration 框架。
- **未做** Axum vs Actix-web 同條件 micro-benchmark —— 理由見 ADR §6.3
  （本 Spike 量到嘅 DB 行鎖上限 ~650–740 ops/s，遠低於任何框架嘅 HTTP 吞吐，框架差距不可觀測）。
- **未生成** OpenAPI 規格檔（留待 `TECH-401` 驗證）。
- 壓測數據係**單機 Docker Desktop** 環境，非生產級硬件；絕對數字唔應直接外推到生產，
  但**相對比較**（有／無索引、升序／隨機鎖序）具參考價值。
- 未涵蓋：跨倉調貨守恆、AR／AP 往來對象驗證、紅沖、冪等重放、Custom Fields 驗證引擎。

## 六、清理

```bash
docker compose -f spikes/spike-501/docker-compose.yml down -v
```
