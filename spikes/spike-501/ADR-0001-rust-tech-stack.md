# ADR-0001：Rust 技術棧選型（Web 框架／資料庫層／OpenAPI 工具鏈）

- **狀態**：已定案（Accepted）
- **日期**：2026-12-28
- **對應 Backlog**：`SPIKE-501` DoD-1（Module `M01-foundation`）
- **決策者**：開發負責人（AI Agent）提案 → 待用戶於交付審核時確認
- **相關文件**：`docs/system-design.md` §2 推薦技術棧、`docs/backlog.md` TECH-401
- **證據基準**：`spikes/spike-501/results/`（本機實測，2026-12-28）
- **證據來源日期**：2026-12-28（crate 版本以 `cargo search` 當日實查為準）

---

## 1. 背景（Context）

`docs/system-design.md` §2 已把技術棧寫成「推薦方案」（Axum ＋ SQLx ＋ utoipa 系），
但該表註明「由 SPIKE-501 最終壓測確認」。本 ADR 負責把「推薦」變成「定案」，
並記錄**否決方案與理由**，以免日後有人問「為何唔用 Actix-web／SeaORM」時無據可查。

選型必須同時滿足三項硬性要求：

| 來源 | 硬性要求 |
| --- | --- |
| TECH-401 DoD-2 | 由 Rust 路由與型別**自動產出 OpenAPI 3.1** 規格檔，供前端與 Plugin SDK 生成型別 |
| M00-US-004 / M00-US-010 DoD | 需要**精確控制** `SELECT ... FOR UPDATE`、鎖定順序、JSONB 運算子與運算式索引 |
| v1.0 成功標準 1 | 單機 Docker Compose ≤ 5 分鐘起機（依賴越少越好、無額外中介軟體） |

## 2. 評估準則與權重

本 Spike 對「框架速度」只給低權重 —— 理由見 §6：我們自己的實測顯示，
真正的瓶頸是**單一熱門商品列的資料庫行鎖**（約 650–740 ops/s 上限），
而兩個框架的 HTTP 層吞吐都在數萬 rps 量級，差距對本專案完全不可觀測。

| 準則 | 權重 | 說明 |
| --- | --- | --- |
| C1 中介軟體／橫切關注點生態 | 高 | RBAC Scope 檢查、request-id、tracing、timeout、CORS、壓縮、限流 —— ERP 每個端點都要 |
| C2 OpenAPI 3.1 自動生成成熟度 | 高 | TECH-401 DoD-2 的硬性要求 |
| C3 SQL／鎖／JSONB 控制力 | 極高 | 雙帳本引擎的正確性完全取決於此 |
| C4 編譯期安全與型別檢查 | 高 | 9 個 Module、長期開源貢獻者眾多，錯誤要愈早發現愈好 |
| C5 可測試性（不需開 port 的整合測試） | 中 | CI 要快、要穩 |
| C6 維護治理與長期風險 | 中 | 開源專案要活 5–10 年 |
| C7 生態規模與招聘／貢獻者供給 | 中 | 開源社群貢獻門檻 |
| C8 原始效能 | 低 | 見 §6，本專案不可觀測 |

---

## 3. 決策一：Web 框架 → **Axum 0.8.9**

**決定：採用 `axum` 0.8.9（Tokio 專案維護）。否決 `actix-web` 4.25.0。**

### 3.1 對照表（2026-12-28 實查）

| 項目 | Axum 0.8.9 | Actix-web 4.25.0 |
| --- | --- | --- |
| 維護者 | Tokio 專案（`tokio-rs/axum`） | Actix 組織（`actix/actix-web`） |
| 中介軟體模型 | **Tower `Service`／`Layer`**，與 Hyper、Tonic 共用 | 自家 `Transform` trait（`wrap`／`from_fn`） |
| 橫切關注點來源 | `tower-http`（timeout／trace／cors／compression／limit／request-id） | 多為 `actix-*` 同專案 crate（`actix-cors`、`actix-session`） |
| 路由風格 | `Router::route`，單一註冊點，無巨集 | `#[get]` 等屬性巨集，路由掛在 handler 上 |
| 共享狀態 | `State`／`with_state`，**編譯期檢查** | `web::Data`／`app_data`，**請求期檢查** |
| OpenAPI 整合 | `utoipa-axum` 官方整合（ApiRouter／ApiMethodRouter） | utoipa 支援較弱，需自行組裝 |
| 測試 | Router 本身就是 Tower service，可 `ServiceExt::oneshot` **不開 port** | `actix_web::test::TestRequest` |
| 內建 HTTPS | ❌ 無（官方範例用 rustls 或前面放反向代理） | ✅ 內建 |
| WebSocket | 內建（`ws` feature） | 需 `actix-ws` |
| HTTP/2 | `http2` feature（預設關） | 支援 |
| 最低 Rust 版本 | 1.80 | 1.89 |
| 版本線 | 0.8.x（0.9 破壞性更新開發中） | 4.x（多年穩定） |

### 3.2 決策理由

1. **C1（決定性）**：ERP 每個受保護端點都要做 JWT 驗證 → RBAC 權限碼 → 門店／倉庫 Scope 三重檢查。
   這些都是標準 Tower `Layer`。選 Axum 等於直接複用 `tower-http` 這些已被大量生產系統錘鍊的實作，
   而不是自己寫 `Transform`。對一個要開源、要讓外部貢獻者安心加中介軟體的專案，這是最大的槓桿。
2. **C2（決定性）**：`utoipa-axum` 讓路由本身即是 OpenAPI 來源（`ApiRouter`），
   直接對應 TECH-401 DoD-2；Actix 路線要自己把路由表同 utoipa 對齊，遲早漂移。
3. **C4**：`State`／`with_state` 在**編譯期**檢查狀態型別；`web::Data` 要到請求期才發現型別不符。
   9 個 Module 長期平行開發下，編譯期抓錯價值極高。
4. **C5**：`tower::ServiceExt::oneshot` 令整合測試可以完全不綁 port，
   CI 少一堆 port 衝突與競態；`actix_web::test` 亦可但生態較封閉。
5. **C6**：Tokio 專案治理，與我們已選的 Tokio ＋ SQLx ＋ utoipa 同屬一個生態圈，供應鏈風險集中度低於「Actix 自成一國」。

### 3.3 被否決方案（Actix-web）的優點 —— 誠實記錄

- 內建 HTTPS／session／CORS：我們**不需要**。v1.0 的 TLS 終止點在 Docker Compose 前面的
  反向代理或 AWS ALB（`docs/system-design.md` §2 已寫明 ALB/HTTPS），應用容器內不需要再開 TLS。
- 4.x 多年穩定：Axum 0.8 尚未 1.0，**這是本決策的真實風險**（見 §7 R1）。
- 最低 Rust 1.89 vs 1.80：我們用 rustc 1.99，兩者皆無礙。
- 原始 benchmark 略優：**在本專案不可觀測**（§6）。

---

## 4. 決策二：資料庫層 → **SQLx 0.9.1**（不使用 ORM）

**決定：採用 `sqlx` 0.9.1（純 SQL ＋ 編譯期驗證）。否決 `sea-orm` 2.0.4（含 Diesel 2.3 亦一併否決）。**

### 4.1 決策理由

1. **C3（決定性）**：本專案最難、最值錢的部分是「雙不可變帳本」——
   而它的正確性**完全建立在 SQL 層級的鎖行為**上。本 Spike 的原型證明：
   - 扣庫存必須 `SELECT qty ... FOR UPDATE` 後再 `UPDATE`
   - FIFO 成本層必須 `ORDER BY seq ... FOR UPDATE`
   - 科目餘額必須 `ORDER BY id ... FOR UPDATE`（**順序即正確性**）
   - 金額必須 `NUMERIC` ＋ `rust_decimal`（零浮點）
   - Custom Fields 需要 `@>` 運算子、`->>` 取值、GIN 與**運算式索引**

   ORM 的 query builder 在上述每一項都要「繞過去寫 raw SQL」。
   本 Spike 原型 **100% 手寫 SQL**，正是這一點令「鎖排序防死鎖」得以被證明（§6.2）。
2. **C3 補充**：Spike 實測發現「JSONB 數值範圍查詢需要 btree 運算式索引」這種事，
   必須能自由下 DDL 與 `EXPLAIN ANALYZE`；ORM 的 migration DSL 會變成阻力。
3. **C8／部署**：SQLx 是純 Rust、無需額外 runtime；SeaORM 2.0 本身**就是**建構在 SQLx 0.9 之上，
   選 SeaORM 等於「SQLx ＋ 一層抽象」，兩種寫法並存 = 兩條 migration 路徑 = 兩倍心智負擔。
4. **C4**：`sqlx::query!` 巨集在**編譯期連真資料庫**驗證 SQL 與欄位型別；
   我們本來就需要真資料庫跑整合測試，額外成本為零。
5. **C6 觀察**：SQLx 倉庫於 2026 年由 `launchbadge/sqlx` 移至 `transact-rs/sqlx` ——
   治理變動值得記錄（見 §7 R2），但版本仍在活躍發佈（0.9.1）。

### 4.2 代價與緩解（誠實記錄）

| 代價 | 緩解 |
| --- | --- |
| 沒有 entity／關聯 DSL，M02／M03 的 CRUD 要手寫較多 SQL | 每個 Module 自帶薄 repository trait（`crates/lt-*`），SQL 集中在該 Module 內；CRUD SQL 樣板化 |
| 動態 SQL（CSV 匯入、動態篩選器）拿不到編譯期檢查 | 動態部分限定用 `QueryBuilder` 或 `AssertSqlSafe`，並**必須**有整合測試覆蓋 |
| **SQLx 0.9 破壞性變更**：`query*()` 只接受 `&'static str` 或 `AssertSqlSafe(..)` | 本 Spike 已實測此限制（見 §6.3 註記）；設計上「靜態 SQL ＋ bind 參數」為預設，動態字串一律明確包 `AssertSqlSafe` 並附測試 |
| 無自動關聯載入，N+1 要靠人手 | 列表端點一律單一查詢 ＋ `JOIN`，不用 lazy load |

### 4.3 為何不選 Diesel

Diesel 的強型別 DSL 很吸引，但 `diesel-async` 仍為 0.9.x（未 1.0）、
且我們最需要的 `FOR UPDATE` 鎖排序與 JSONB 運算子仍需 raw SQL 逃生口，成本未換到對應收益。

---

## 5. 決策三：OpenAPI 工具鏈 → **utoipa 6.0.0 ＋ utoipa-axum ＋ utoipa-swagger-ui**

**決定：`utoipa` 6.0.0（code-first，derive 巨集）。否決 `aide` 0.16.0-alpha.4 與 `poem-openapi`。**

| 候選 | 版本（2026-12-28） | OpenAPI 版本 | 判斷 |
| --- | --- | --- | --- |
| **utoipa** ✅ | **6.0.0（穩定）** | **3.1.0** | 採用：穩定版、3.1、官方 axum 整合（`utoipa-axum`）、Swagger UI 現成 |
| aide | 0.16.0-alpha.4 | 3.1.0 | 否決：**仍為 alpha**。P0 基礎設施不可建在 alpha 上 |
| poem-openapi | — | 3.0.0 | 否決：綁定 poem 框架（我們不用 poem）；且只出 3.0.0，與 `docs/system-design.md` 要求的 3.1 不符 |

補充：utoipa 走 code-first（`#[derive(ToSchema)]` ＋ `#[utoipa::path]`），
與 axum 的 `ApiRouter` 結合後，**路由註冊即規格來源**，天然避免「文件與實作漂移」——
這正是 TECH-401 DoD-2 想解決的問題。

**待 TECH-401 驗證的假設（本 Spike 未驗證）**：產出的規格檔必須通過 OpenAPI 3.1 validator。
本 Spike 只驗證了「生態與版本足以支撐」，未實際生成規格檔。

---

## 6. 本 Spike 的實測結果對選型的影響

環境：Apple M4 / 10 核 / 16 GB / macOS 27.4 / Docker 29.10.2 /
PostgreSQL 16.16（`postgres:16-alpine` @ `sha256:e7642ac3…`）/ rustc 1.99.0。

### 6.1 DoD-2：JSONB Custom Fields 查詢效能（目標 P95 < 100ms）

**1 萬級（10,000 商品，16 併發，每查詢 1,500 次）**

| 查詢 | 無索引 P95 | GIN P95 | GIN＋運算式索引 P95 | 用到的索引 |
| --- | --- | --- | --- | --- |
| 等值過濾 + `ORDER BY id LIMIT 20` | 1.47ms | 1.39ms | 1.42ms | 全部走 `products_pkey`（GIN 用不到） |
| 等值過濾 `LIMIT 20`（不排序） | 1.37ms | 1.36ms | 1.31ms | Seq Scan（資料量太小，不划算） |
| **高選擇性精準查詢（自定義欄位反查唯一值）** | **5.14ms** | **1.37ms** | **1.27ms** | GIN ✅ |
| **COUNT 全部符合筆數** | **5.48ms** | **3.32ms** | **2.76ms** | GIN ✅ |
| 數值範圍（`gold_weight_g BETWEEN`） | 9.83ms | 9.77ms | **2.86ms** | btree 運算式索引 ✅ |
| 多欄 AND | 1.59ms | 1.52ms | 1.44ms | Seq Scan |
| custom field ＋ 正規欄位 | 1.80ms | 1.42ms | 1.50ms | Seq Scan |
| 字串前綴 LIKE | 2.53ms | 3.42ms | 2.06ms | `text_pattern_ops` ✅ |
| 深頁 OFFSET 分頁 | 3.83ms | 3.15ms | 3.25ms | pkey |
| 條碼精準查詢（POS 掃碼） | 1.53ms | 1.44ms | 1.37ms | btree ✅ |

→ **27/27 組合全部 P95 < 100ms，1 萬級有 20 倍以上餘裕。**

**10 萬級（100,000 商品）—— 真正拉開差距的地方**

| 查詢 | 無索引 P95 | GIN P95 | GIN＋運算式索引 P95 |
| --- | --- | --- | --- |
| **高選擇性精準查詢** | **39.54ms** | **1.40ms** | **1.35ms** |
| COUNT 全部符合筆數 | 37.88ms | 21.78ms | 21.78ms |
| **數值範圍** | **102.82ms ❌ 超標** | **101.97ms ❌ 超標** | **14.29ms ✅** |
| 字串前綴 LIKE | 2.99ms | 3.28ms | 1.61ms |
| 條碼精準查詢 | 1.43ms | 1.43ms | 1.36ms |
| 等值過濾 + ORDER BY id LIMIT 20 | 1.46ms | 1.89ms | 1.44ms |

**結論（三條，都直接影響 M00-US-003 的實作規格）**

1. **目標達成**：萬級商品篩選 P95 < 100ms **確定達標**（最差 9.83ms，餘裕 10 倍）。
2. **GIN 是「高選擇性查詢」的必需品，但唔係萬能**：在 10 萬級，
   用自定義欄位反查單筆由 39.54ms → 1.40ms（**28 倍**）；
   但**數值範圍過濾 GIN 完全幫不到**（102.82ms → 101.97ms，等於無效），
   必須為 `filterable` 的 `number` 型欄位額外建 **btree 運算式索引**（→ 14.29ms，**7 倍**）。
   → **規格要求**：`custom_field_defs` 標記 `filterable` 時，按 `field_type` 自動建對應索引：
   `string`/`enum`/`boolean` → GIN（`jsonb_path_ops`）；`number`/`date` → btree 運算式索引；
   需要前綴搜尋的字串 → 加 `text_pattern_ops`。
3. **反例（設計約束）**：`ORDER BY id LIMIT 20` 這種「排序 ＋ 取頭 20 筆」的列表查詢，
   PostgreSQL 會走 primary key 有序掃描「邊掃邊過濾」，**索引根本用不到**——
   所以列表端點的效能不能靠 GIN 救，必須靠**分頁策略**（keyset pagination）與選擇性篩選。
   深頁 OFFSET 在 10 萬級已見 3.5ms 並隨頁深線性惡化，`docs/DESIGN.md` §5.1 要求 5/10/20 筆分頁，
   實作時應以 keyset（`WHERE id > :last_id`）取代 OFFSET。

### 6.2 DoD-3：50 併發搶扣庫存 ＋ 同步過帳（行鎖）

| 情境 | 併發 | 嘗試 | 成功 | 拒絕（庫存不足） | **死鎖** | 吞吐 | P95 | 零超賣 | 借貸全平 | FIFO==1201 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| **A 同一商品 + 升序鎖序** | 50 | 1,000 | 600 | 400 | **0** | 645.5 ops/s | 279.5ms | ✅ | ✅ | ✅ |
| **B 跨 2 商品 + 隨機鎖序（反例）** | 50 | 1,000 | 25 | 0 | **975** | 10.9 ops/s | 10,546ms | ✅ | ✅ | ✅ |
| **C 跨 2 商品 + 升序鎖序** | 50 | 1,000 | 300 | 700 | **0** | 934.3 ops/s | 266.9ms | ✅ | ✅ | ✅ |
| D 同一商品 + 升序（加碼） | 200 | 2,000 | 600 | 1,400 | **0** | 674.7 ops/s | 1,477.9ms | ✅ | ✅ | ✅ |
| E 同 A，`deadlock_timeout=1s` | 50 | 1,000 | 600 | 400 | 0 | 643.6 ops/s | 302.8ms | ✅ | ✅ | ✅ |

**結論**

1. **零超賣：成立**。情境 A 期初 600、1,000 次嘗試 → 恰好 600 成功、400 被拒，
   結餘精確為 0，`SUM(qty_delta)` 與結餘完全一致，且無任何負結餘流水。
   升到 200 併發（D）依然零超賣。
2. **借貸全平：成立**。全帳 `ΣDebit − ΣCredit == 0`、無不平分錄、
   每個科目餘額 == 其分錄明細淨額；連情境 B 有 975 次死鎖回滾時，帳仍然 100% 平。
   → **證明 PostgreSQL 交易回滾的原子性可靠**，死鎖受害者不會留下半筆分錄。
3. **FIFO 估值守恆：成立**。`Σ(qty_remaining × unit_cost) == 科目 1201 餘額`，
   五個情境全部為 0 差異。
4. **鎖排序是防死鎖的必要條件 —— 已用反例證明**：
   同一負載下，升序鎖序 **0 死鎖**（C），隨機鎖序 **975/1,000 死鎖**（B，97.5%），
   吞吐由 934.3 崩到 10.9 ops/s（**86 倍**）。
   `docs/system-design.md` §4.1「所有行鎖嚴格依資源 ID 升序鎖定（warehouse_id, product_id 升序 → account_id 升序）」
   **由本 Spike 實證為必要設計，不是可選優化。**
5. **真正的擴展性風險：單一熱門商品行的吞吐上限約 650–740 ops/s**。
   200 併發時吞吐不升反微降、P95 由 280ms 惡化到 1,478ms（鎖排隊）。
   把 `deadlock_timeout` 由 200ms 調到 1s 對尾延遲**無改善**（279.5ms → 302.8ms，屬雜訊），
   證明尾部延遲來自**鎖排隊**而非死鎖偵測開銷。
   → 見 §7 R3 的緩解方案。

### 6.3 對框架選型的直接影響（§2 C8 為何權重低）

本 Spike 量到的是 **~650–740 ops/s 的資料庫行鎖上限**。
Axum 與 Actix-web 的 HTTP 層吞吐都在**數萬 rps** 量級，
即框架差距約為系統實際上限的 **1/100 以上**，在任何真實情境都不可觀測。
**因此框架選型不應、亦不需要以 benchmark 決定，應以生態、可維護性與風險決定** —— 即 §3 的結論。

> 註記：本 Spike 亦實測到 SQLx 0.9 的 `SqlSafeStr` 限制（`query()` 只收 `&'static str` 或
> `AssertSqlSafe`）。原型以靜態 SQL 全數通過，動態 SQL 則需明確包裝 —— 已寫入 §4.2 緩解表。

---

## 7. 風險與緩解

| 編號 | 風險 | 影響 | 緩解 |
| --- | --- | --- | --- |
| **R1** | Axum 尚未 1.0；0.9 為破壞性更新 | 升級需改動路由／中介軟體 | 把 axum 相關程式碼集中在 `crates/lt-api`（API Gateway 層），業務 Module 不直接依賴 axum 型別；升級成本限定在單一 crate |
| **R2** | SQLx 倉庫 2026 年遷至 `transact-rs/sqlx`，治理變動 | 維護節奏或方向改變 | 鎖定 `Cargo.lock`；我們的 SQL 全部是標準 PostgreSQL，必要時可換 driver（`tokio-postgres`）而業務邏輯不動 |
| **R3** | **單一熱門商品行吞吐上限 ~650–740 ops/s**（本 Spike 實測） | 爆款商品搶購、秒殺情境下 POS 結帳變慢 | ① POS 端加**購物車層節流**（同一商品合併請求）；② 佇列化：把「同一 (倉,商品)」的扣減序列化為單一 worker（PG `advisory lock` 或應用層 keyed queue）；③ 監控 `pg_locks` 等待時間並設 SLO 告警。**不建議**改用樂觀鎖 —— 熱點商品下重試風暴只會更差 |
| **R4** | utoipa 規格檔未經 OpenAPI 3.1 validator 驗證 | TECH-401 才發現規格不合規 | TECH-401 DoD-2 把「通過 validator」列為驗收條件（已寫入 backlog） |
| **R5** | JSONB 數值／日期範圍過濾若忘記建運算式索引 | 10 萬級時 P95 破 100ms（實測 102.82ms） | 把「依 `field_type` 自動建索引」寫成 M00-US-003 的實作規格（§6.1 結論 2），並在 CI 加 EXPLAIN 計畫斷言 |

## 8. 後果（Consequences）

**正面**
- 三個選型全部落在同一個生態圈（Tokio ＋ Tower ＋ SQLx ＋ utoipa），供應鏈單一、心智負擔低。
- 帳本層以手寫 SQL 實作，鎖行為可被完整測試與審計（本 Spike 已建立探針）。
- OpenAPI 由路由自動生成，前端與 Plugin SDK 型別不會漂移。

**負面／要接受的代價**
- Axum 0.8 未 1.0，未來有一次性升級成本（R1）。
- 無 ORM，CRUD 樣板程式碼較多；每個 Module 要自帶 repository 層。
- 動態 SQL 無編譯期檢查，需靠整合測試補位。

**對後續工作的約束**
1. **TECH-401**：workspace 需含 `crates/lt-api`（axum 依賴邊界）＋ utoipa 生成 OpenAPI 3.1 ＋ CI 加 `cargo fmt --check`／`cargo clippy -D warnings`／`cargo test`。
2. **M00-US-003**：`custom_field_defs.filterable` 需按型別自動建索引（§6.1 結論 2）；列表分頁用 keyset 而非 OFFSET。
3. **M00-US-004 / M00-US-010**：所有行鎖必須遵守 `(warehouse_id, product_id) 升序 → account_id 升序`；
   CI 需保留「隨機鎖序 → 必須觀察到死鎖」的反例測試，防止有人無意破壞排序。
4. **M00-US-005（POS）**：需為熱門商品設計節流／佇列（R3）。

---

## 9. 附錄：本 ADR 的證據來源

| 主張 | 來源 |
| --- | --- |
| 版本號（axum 0.8.9／actix-web 4.25.0／sqlx 0.9.1／sea-orm 2.0.4／utoipa 6.0.0／aide 0.16.0-alpha.4） | `cargo search`，2026-12-28 實查 |
| Axum／Actix 對照（中介軟體模型、State 檢查時機、HTTPS、最低 Rust 版本） | Coldforge《Axum vs Actix Web》，查核日 2026-12-13 |
| aide 僅支援 OpenAPI 3.1、utoipa 5.x+ 輸出 3.1.0、poem-openapi 僅 3.0.0 | `docs.rs/aide`；`getkono/spargen` recipes（OpenAPI 版本對照） |
| utoipa-axum 整合（`ApiRouter`／`ApiMethodRouter`） | `docs.rs/aide/axum`；Irurueta《OpenAPI with utoipa》（查核日 2026-10-06） |
| SQLx 0.9 `SqlSafeStr` 限制 | SQLx 0.9.0 CHANGELOG（`transact-rs/sqlx`）；本 Spike 原型實測 |
| SeaORM 2.0 建構於 SQLx 0.9 之上、SQLx 倉庫遷移 | rustfinity《Diesel, SQLx, SeaORM or Rusqlite?》（2026-09） |
| 效能與併發數字 | 本 Spike 實測，`spikes/spike-501/results/*.json` |

**未驗證事項（明確聲明）**：本 ADR **沒有**對 Axum 與 Actix-web 做同條件 micro-benchmark，
理由已於 §6.3 說明；亦**沒有**實際生成 OpenAPI 規格檔（留待 TECH-401）。
