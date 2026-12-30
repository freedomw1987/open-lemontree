# Open LemonTree — 系統架構設計（system-design.md）

> 專案：Open LemonTree（Rust 開源通用 ERP 核心 ＋ Open Core 企業支援服務）
> 原則：本檔聚焦技術棧、系統組成、Module／Surface 邊界與互動契約；**不包含實作程式碼**（僅含純文字資料結構與契約描述）。
> 術語基準：嚴格遵循 [docs/glossary_list.md](glossary_list.md)。

---

## 1. 架構目標與設計原則

1. **雙不可變帳本骨架（Double Spine）**：貨流由不可變 **Stock Ledger（M04）** 驅動，金流由不可變 **Double-Entry Journal（M05）** 驅動；POS 結帳與退貨（M06）在單一資料庫原子交易內同步更新雙帳本，杜絕爛帳與超賣。
2. **單組織多門店自託管優先**：每間企業獨立實例部署（Docker Compose 5 分鐘起機，或 AWS CDK 生產部署），避免多租戶共享庫複雜度，讓社群與中小企極速上手。
3. **跨行業零改核心擴展**：透過 **Custom Fields Schema + JSONB（M03）**、**版本化 Event Webhook + Scoped Plugin API（M07）** 與 **插件記帳 API（M05）**，令 SI 與開源開發者可用任意語言撰寫行業插件（如珠寶、診所）。
4. **Open Core（CE／EE）物理與邏輯隔離**：核心業務與標準插件框架位於 CE（Apache-2.0），EE 企業級能力（離線 License、Audit Log、SSO 擴展點、AWS 企業生產參數與官方行業插件）透過明確 Trait／Feature Flag 邊界接入，授權過期優雅降級不鎖死核心。

---

## 2. 推薦技術棧（由 `SPIKE-501` 最終壓測確認）

| 層級 | 選型方案 | 選型理由 |
| --- | --- | --- |
| **後端核心 API** | Rust（Cargo Workspace）＋ Axum ＋ Tokio ＋ SQLx ＋ `rust_decimal` | 強型別記憶體安全、低資源佔用（適合單機與 Fargate）、編譯期 SQL 檢查、定點十進位零浮點誤差 |
| **API 契約** | OpenAPI 3.1（由 Rust Schema 自動生成） | 自動衍生給前端 TypeScript 與外部多語言 Plugin SDK，避免文件漂移 |
| **主資料庫** | PostgreSQL 16+（`NUMERIC` 金額 ＋ `JSONB` + GIN 索引 Custom Fields） | 強 ACID 交易、行鎖控制併發扣庫存與科目餘額、原生效能優異的 JSONB 查詢 |
| **非同步任務／Webhook 派送** | PostgreSQL Transactional Outbox ＋ Rust 背景 Worker | 與業務交易同庫寫入 Outbox 事件（絕不掉事件），零額外 Redis／MQ 依賴，維持 5 分鐘單機部署簡潔度 |
| **現代 Web 前端** | React 19 ＋ TypeScript ＋ Vite ＋ Tailwind CSS ＋ shadcn/ui | 生態普及、元件可控、易吸引開源社群貢獻；與 `web-admin` / `pos-terminal` 共用組件與 Design Tokens |
| **本機／單機部署** | Docker Compose（Rust API ＋ Web 前端靜態資源 ＋ PostgreSQL） | 單一指令 5 分鐘啟動、持久化 Volume、自動執行 Migration |
| **雲端生產部署（IaC）** | AWS CDK v2（TypeScript，`infra/aws-cdk`） | 程式化管理 VPC、ECS Fargate、私網加密 RDS PostgreSQL、ALB/HTTPS、Secrets Manager、CloudWatch 與可選 S3 備份 |

---

## 3. 系統總覽與 Surface 邊界（純文字拓撲）

```text
+-----------------------------------------------------------------------------+
|                               Client Surfaces                               |
|  [web-admin (Desktop)]    [pos-terminal (Tablet)]    [ops-cli (Terminal)]   |
|  M01/M02/M03/M04/M05/     M06 (讀 M03 商品/M04 庫存)   Docker / AWS CDK /    |
|  M07/M08/M09 管理介面      掃碼結帳 / 列印 / 退貨 / 日結 示範插件 Webhook 日誌 |
+------------+--------------------------+-------------------------+-----------+
             | HTTPS / REST (/api/v1)   | HTTPS / REST + Idemp.   | CLI / Webhook
             v                          v                         v
+-----------------------------------------------------------------------------+
|                    Open LemonTree Rust API Core (Workspace)                 |
|  [API Gateway Layer: Auth / RBAC+Scope Middleware / OpenAPI / Rate Limit]   |
|                                                                             |
|   +------------------+  +------------------+  +--------------------------+  |
|   | M01 Foundation   |  | M02 Identity     |  | M08 Enterprise Boundary  |  |
|   | Init / Health /  |  | Users / Roles /  |  | CE/EE Feature Flag /     |  |
|   | Config / Migrate |  | Stores / WH /    |  | Ed25519 License /        |  |
|   |                  |  | SSO Hook (EE)    |  | Append-Only Audit / Ops  |  |
|   +------------------+  +------------------+  +--------------------------+  |
|                                                                             |
|   +------------------+  +------------------+  +--------------------------+  |
|   | M03 Catalog      |  | M04 Inventory    |  | M05 Accounting Core      |  |
|   | Products / SKU / |  | Immutable Stock  |  | Chart of Accounts /      |  |
|   | Clients / Custom |  | Ledger / FIFO /  |  | Immutable Debit=Credit / |  |
|   | Fields / CSV IO  |  | Transfer / Count |  | AR-AP Sub-ledger / TB    |  |
|   +--------+---------+  +--------+---------+  +------------+-------------+  |
|            |                     ^                         ^                |
|            +-----------+---------+------------+------------+                |
|                        v                      |                             |
|       +-----------------------+   +-----------------------+ (Scoped Post)   |
|       | M06 POS Orchestrator  |   | M09 Purchasing        |                 |
|       | Sale / Atomic Dual    |   | Suppliers / Multi-Item|                 |
|       | FIFO COGS / Returns   |   | PO Receipt & Return   |                 |
|       +-----------+-----------+   +-----------+-----------+                 |
|                   |  (Domain Events via Outbox)  |                          |
|                   +--------------+---------------+                          |
|                                  v                                          |
|              +---------------------------------------------------+          |
|              | M07 Plugins & Event Dispatcher                    |          |
|              | Event Outbox -> HMAC Webhook -> Retry / DLQ       |          |
|              | Scoped Plugin API Tokens -> 外部行業插件進程        |          |
|              +---------------------------------------------------+          |
+--------------------------------------+--------------------------------------+
                                       | ACID SQL / Row Locks / JSONB
                                       v
+-----------------------------------------------------------------------------+
|               PostgreSQL 16+ (Single-Org Multi-Store Instance)              |
|  [core tables] [stock_ledger + fifo_layers] [journal_entries (append-only)] |
|  [outbox_events] [audit_logs (append-only, EE)]                             |
+-----------------------------------------------------------------------------+
```

---

## 4. Module 切割與邊界定義（Module 邊界 = 測試邊界）

| Module | 職責範圍（包含） | 明確不包含（跨界走介面） | 對應 Workspace Crate 規劃 |
| --- | --- | --- | --- |
| **M01-foundation** | 設定驗證（fail-fast）、資料庫連線與 Migration、首次初始化鎖定、`/health`、Docker Compose 編排 | 業務權限規則、主數據、AWS 雲端資源 | `crates/lt-foundation` |
| **M02-identity** | 帳號密碼認證（Argon2id）、JWT／Session、**角色 RBAC 權限矩陣 CRUD**（保護系統 `Super Admin` 與使用中角色）、**門店 CRUD**（含 POS 預設倉庫綁定）與**倉庫 CRUD**（含負庫存政策）、門店／倉庫 Scope 中介層、外部 SSO Auth Provider 抽象介面 | 具體企業 SSO 協議實作（留 EE）、業務領域表 | `crates/lt-identity` |
| **M03-catalog** | 商品、SKU／條碼唯一約束、客戶主檔、軟刪除、完整 Custom Fields Schema CRUD（`entity`、5 種型別＋枚舉、必填、預設值、`filterable`、`showInPos`、中文 `label` 呈現）與 JSONB 驗證、CSV／JSON Dry-Run 與匯入匯出 | 庫存數量直接寫入（期初庫存須呼叫 M04 介面）、定價促銷引擎 | `crates/lt-catalog` |
| **M04-inventory** | 不可變 Stock Ledger、FIFO 批次成本層（Cost Layers）與存貨總估值、倉庫餘額與行鎖、按倉負庫存政策、出入庫、完整跨倉調貨單（保留批次成本）、盤點調整 | 銷售單價計算、供應商主檔 | `crates/lt-inventory` |
| **M05-accounting** | Chart of Accounts（含 `1201 存貨資產`、`2001 應付帳款`、`5101 銷貨成本 COGS`）、不可變 Double-Entry Journal（強制 `ΣDebit == ΣCredit` 且 `1101` 必標注客戶、`2001` 必標注供應商）、Reversing Entry 紅沖、Trial Balance（AR／AP 按個別客戶與供應商分拆 Sub-ledger）、受控記帳介面 | 法定報稅、固定資產折舊、POS 購物車流程 | `crates/lt-accounting` |
| **M06-pos** | POS 銷售單與退貨單狀態機、定點十進位計價、當日結帳總結（含 FIFO COGS 與毛利）、收據生成、`showInPos` 自定義欄位呈現、無限捲動分頁與行動端購物車抽屜、`Idempotency-Key` 編排 M04（FIFO 扣庫存）與 M05（收入＋AR 客戶往來＋COGS 複式分錄）單一原子交易 | 直接操作庫存表或分錄表（必透過 M04／M05 介面） | `crates/lt-pos` |
| **M09-purchasing** | 供應商（Supplier）CRUD、多商品明細（Multi-item）入貨單（Purchase Order）收貨與入貨退貨（Purchase Return），於單一原子交易編排 M04（建／扣 FIFO 批次層）與 M05（過帳 `1201`/`2001` 並標注供應商往來對象） | 直接修改庫存餘額或繞過記帳介面 | `crates/lt-purchasing` |
| **M07-plugins** | Transactional Outbox 事件派送器、HMAC-SHA256 簽名、指數退避重試與死信重送、Scoped Plugin API Token、參考行業示範插件與開發文件 | 核心帳本修改權、EE 商業授權驗證 | `crates/lt-plugins` ＋ `examples/plugin-jewelry-gia/` |
| **M08-enterprise** | CE／EE Feature Flag 邊界、Ed25519 離線 License 驗證與優雅降級、append-only Audit Log、去敏化運維診斷、TypeScript AWS CDK v2 生產部署範本 | 修改 CE 核心業務規則 | `crates/lt-enterprise` ＋ `infra/aws-cdk/` |

### 4.1 跨 Module 互動契約與防死鎖約定
1. **同步原子編排（共享資料庫 Transaction）**：
   - `M06-pos` 結帳／退貨與 `M09-purchasing` 入貨收貨／退貨皆開啟單一 PostgreSQL Transaction，先後呼叫 `M04-inventory` 寫入 Stock Ledger 及更新 FIFO 成本層、與 `M05-accounting` 過帳複式分錄（含 AR／AP 客戶與供應商往來對象）；為避免併發死鎖，所有行鎖嚴格依資源 ID 升序鎖定（`warehouse_id, product_id` 升序 → `account_id` 升序）。
   - `M03-catalog` 匯入期初庫存時，透過 `M04-inventory` 介面寫入 `opening_balance` 流水與期初 FIFO 層，不直接寫入庫存餘額表。
2. **非同步解耦通知（Transactional Outbox）**：
   - `M03`、`M04`、`M05`、`M06`、`M09` 於各自交易內寫入標準版本化事件（如 `order.completed`、`order.refunded`、`purchase.received`、`purchase.returned`、`stock.negative_alert`、`product.updated`）至 Outbox 表；`M07-plugins` 背景 Worker 消費並派送 Webhook，確保外部插件延遲或斷線**絕不阻塞核心交易**。
   - `M08-enterprise` 訂閱敏感操作 Hook 寫入 append-only `audit_logs`；CE 模式下該 Hook 為無副作用 No-op。

---

## 5. 核心資料契約示意（純文字結構，非程式碼）

- **標準事件信封（Outbox / Webhook Payload v1）**：
  - `event_id`（UUID）、`event_type`（如 `order.completed`）、`schema_version`（`"1.0"`）、`occurred_at`（ISO-8601 UTC）、`store_id`、`actor_id`、`payload`（領域快照 JSON）
  - HTTP 簽名標頭：`X-LT-Timestamp`、`X-LT-Signature`（`HMAC-SHA256(secret, timestamp + "." + raw_body)`）
- **複式分錄請求（Double-Entry Journal Posting）**：
  - `idempotency_key`、`entry_date`、`memo`、`source_type`（`opening`／`purchase_receipt`／`purchase_return`／`pos_sale`／`pos_return`／`manual`／`reversal`／`plugin`）、`source_id`、`base_currency`
  - `lines[]`：`account_code`、`side`（`debit`｜`credit`）、`amount`（十進位字串如 `"1280.00"`）、AR／AP 必填往來欄位 `party_type`（`client`｜`supplier`）／`party_id`／`party_name`（凡 `1101` 必帶 `client`、`2001` 必帶 `supplier`）、選填預留欄位 `orig_currency`、`exchange_rate`
- **統一錯誤回應格式（Error Envelope）**：
  - `code`（如 `INV_INSUFFICIENT_STOCK`、`ACC_UNBALANCED_JOURNAL`、`AUTH_SCOPE_DENIED`、`EE_LICENSE_REQUIRED`）、`message`（人類可讀修正建議）、`details`（欄位級驗證錯誤清單）、`request_id`

---

## 6. 為什麼這樣切割（關鍵架構決策 ADR 摘要）

1. **為什麼用 PostgreSQL Transactional Outbox 而非另裝 Redis／Kafka？**
   - 理由：v1.0 成功標準要求單機 Docker Compose ≤ 5 分鐘起機，減少外部中介軟體大幅降低中小企 IT 與 AWS CDK 部署維護成本；同時 Outbox 與雙帳本同屬一筆 ACID 交易，天然保證「交易成功必發事件、回滾絕不誤發」。
2. **為什麼 `M05-accounting` 與 `M04-inventory` 拆成兩個獨立 Module（而非合進 `M06-pos`）？**
   - 理由：倉存（貨流）與會計（金流）各自具備嚴謹的不變式（零超賣 vs 借貸必平），拆分後可平行開發與獨立測試；未來行業插件（如珠寶寄賣結算）亦能直接調用 `M05` 記帳而無須經過 POS。
3. **為什麼 AWS CDK（`M00-US-009`）放在 `M08-enterprise` 且與 Docker Compose 共用同一環境變數契約？**
   - 理由：核心業務程式碼不應感知自己跑在 Docker 還是 AWS ECS；將 AWS CDK 聚焦在 `infra/aws-cdk` 並依賴 `M01`（健康與啟動契約）及 `M08`（EE Secret 與備份掛載），既能直接支援企業支援服務交付，又不污染 CE 核心開發。
4. **為什麼離線 License 採用 Ed25519 非對稱簽名？**
   - 理由：許多企業客戶（如珠寶店、診所私網）環境受限或重視資料主權，不希望 ERP 必須連回原廠授權伺服器才跑得動；離線公鑰驗證兼具防偽與高可用，且過期時優雅降級保留 CE 核心正常運作。

---

## 7. 模組測試邊界與驗證策略

- 每個 Module 皆具備獨立單元測試與資料庫整合測試（透過 Testcontainers／獨立 Postgres Schema），探針僅驗證該 Module 的對外介面與內部不變式。
- 跨 Module 關鍵閉環（`M06-pos` 串聯 `M04-inventory` ＋ `M05-accounting` ＋ `M07-plugins`）列為整合驗證重點，確保併發結帳零超賣、借貸 100% 平衡、重複 `Idempotency-Key` 冪等、Webhook 斷線不影響結帳。
- `M08-enterprise` 的 AWS CDK 範本透過 `cdk synth` ＋ CDK Assertions 驗證安全基線（私網 RDS、加密啟用、無公網資料庫埠、prod 刪除保護），無需在每次 CI 實際花費 AWS 費用。
