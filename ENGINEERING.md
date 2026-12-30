# Open LemonTree — 工程骨架說明（TECH-401 產出）

> 本檔只描述**工程骨架與其約束**；業務規格見 `docs/`（本檔不修改亦不取代 `docs/`）。
> 對應 backlog：`docs/backlog.md` → TECH-401（Module M01-foundation）。

## 1. Workspace 結構（四層）

| Crate | 層 | 職責 | 對應系統設計 Module |
| --- | --- | --- | --- |
| `crates/lt-core` | 核心域 | 統一錯誤契約（Error Envelope）、request-id、結構化日誌、SQLx 安全查詢入口 | 全 Module 共用 |
| `crates/lt-api` | API 層 | Axum Router、中介軟體、fallback、OpenAPI 3.1 自動生成 | M01-foundation（API Gateway Layer） |
| `crates/lt-events` | 事件層 | 版本化事件信封（Payload v1）、HMAC-SHA256 Webhook 簽名、Outbox 寫入介面 | M07-plugins |
| `crates/lt-enterprise` | EE 擴展介面 | `LicenseValidator` / `EnterpriseFeature` / `AuditHook` 邊界與 CE 降級實作 | M08-enterprise |

**Axum 依賴只出現在 `lt-api`**（ADR-0001 §7 R1）：Axum 未 1.0，升級成本限定在單一 crate，
業務 Module 不得直接依賴 axum 型別。

**後續 Module crate**（`lt-foundation` / `lt-identity` / `lt-catalog` / `lt-inventory` /
`lt-accounting` / `lt-pos` / `lt-purchasing`，見 `docs/system-design.md` §4）於對應 story
落地時加入 `Cargo.toml` 的 `members`，一律依賴 `lt-core`。

## 2. 統一錯誤回應格式（Error Envelope）

契約（`docs/system-design.md` §5）：`code` / `message` / `details` / `request_id`。

- 錯誤碼註冊表：`lt_core::ErrorCode`（序列化為 SCREAMING_SNAKE_CASE，
  `as_str()` 與序列化結果一致，有探針 `M01-core-error-code-*` 守護）。
- HTTP 狀態映射：`ErrorCode::http_status`（`EE_LICENSE_REQUIRED` → `402`）。
- `request_id`：由 `lt-api` 的 request-id 中介軟體產生／傳遞（沿用 `x-request-id`），
  經 task-local 注入錯誤信封，同時回寫回應標頭。
- 全域 fallback 亦使用同一信封（`NOT_FOUND`）。

## 3. 結構化日誌（tracing）

`lt_core::logging`：`LT_LOG_FORMAT=json`（生產預設 JSON）／`pretty`（本機）；
`RUST_LOG` 控制級別（預設 `info`）。API 每個請求包 `http_request` span
（`request_id`／`method`／`path`）。

## 4. OpenAPI 3.1 自動生成（DoD-2）

- 工具鏈：`utoipa 6.0.0` ＋ `utoipa-axum 0.3.0`（＋ `utoipa-swagger-ui 10.0.2`）。
- **單一真相**：路由由 `utoipa_axum::routes!` 註冊，型別由 `#[derive(ToSchema)]`；
  `lt_api::openapi::router_and_doc()` 同時產出 Axum Router 與 OpenAPI 文件，永不分歧。
- 產出：`cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json`
- 驗證：`npx @redocly/cli lint --config openapi/redocly.yaml openapi/openapi.json`
  （errors = 0 即通過 OpenAPI 3.1 驗證；Swagger UI 於執行時掛在 `/docs`）。

## 5. SPIKE-501 帶入骨架的硬約束（未實作業務邏輯，只在此立規）

來源：`spikes/spike-501/ADR-0001-rust-tech-stack.md` §6 與 `results/SUMMARY.md`。
以下兩點為**必要設計而非可選優化**，後續 story 必須遵守：

1. **數值／日期型 `filterable` 自定義欄位必須用 btree 運算式索引，唔可以只靠 GIN。**
   - 10 萬級商品實測：數值範圍過濾 GIN 無效（102.82ms → 101.97ms），
     加 btree 運算式索引後 14.29ms；否則 P95 破 100ms 目標。
   - 規則：`string`／`enum`／`boolean` → GIN（`jsonb_path_ops`）；
     `number`／`date` → btree 運算式索引；前綴搜尋字串 → 另加 `text_pattern_ops`。
   - 對應 story：M00-US-003（`custom_field_defs` 依 `field_type` 自動建索引）。
2. **多行鎖必須固定升序鎖序**：`(warehouse_id, product_id)` 升序 → `account_id` 升序。
   - 反例實測：隨機鎖序 975/1000 死鎖（97.5%）、吞吐崩 86 倍；升序鎖序 0 死鎖。
   - 對應 story：M00-US-004 / M00-US-010；CI 應保留「隨機鎖序 → 必然觀察到死鎖」反例測試。

> 另註（非阻塞）：`ORDER BY id LIMIT 20` 用不到 JSONB 索引，列表端點需 keyset pagination。

## 6. SQLx 0.9 查詢限制

`sqlx::query*()` 只接受 `&'static str` 或 `sqlx::AssertSqlSafe`。骨架入口：`lt_core::sql`。

- 靜態 SQL → `sql::static_sql("…")`
- 動態 SQL（CSV 匯入／動態篩選器）→ 必須經 `sql::audited_dynamic(…)` 明確標示已審計，
  且所有值一律用 bind 參數（`$1`, `$2` …），並**必須**有整合測試覆蓋。
- 探針：`M01-core-sqlx-09-query-requires-static-str-or-audited-dynamic`。

## 7. CI 品質閘門（DoD-3）

`.github/workflows/ci.yml`：

| Job | 內容 | 前置條件 |
| --- | --- | --- |
| `rust` | `cargo fmt --check`、`cargo clippy -D warnings`、`cargo test`、生成 ＋ Redocly 驗證 OpenAPI | 無（現已可跑） |
| `frontend` | `npm ci` → `typecheck` → `lint`（`web-admin/`） | `web-admin/package.json` 存在才跑（屬 M00-US-001 批次） |
| `cdk-synth` | `npm ci` → `npx cdk synth`（`infra/aws-cdk/`） | `infra/aws-cdk/package.json` 存在才跑（屬 M08／TECH-402） |

本機等價指令：`bash scripts/ci-local.sh`。

**已知未落地前置**：`web-admin/` 與 `infra/aws-cdk/` 尚未建立（分別屬 M00-US-001 與
M08-enterprise／TECH-402 範圍，TECH-401 不越界建立）。CI 以 `hashFiles` 條件式啟用，
現階段唔會假報通過，亦唔會擋 PR。
