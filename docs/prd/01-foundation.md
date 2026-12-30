# PRD — M01-foundation（基礎設施與自託管基座）

> 批次：批次 1（15 SP）｜ 對應 Surface：`ops-cli`、`web-admin`（DoD-Lite）
> 覆蓋項目：`SPIKE-501`、`TECH-401`、`M00-US-001` ｜ 術語基準：[docs/glossary_list.md](../glossary_list.md)

## 1. 模組目標與邊界

讓任何中小企 IT 或開源開發者在乾淨主機上透過 Docker Compose 於 **≤ 5 分鐘**啟動 Open LemonTree（Rust API ＋ PostgreSQL ＋ 現代 Web 前端），完成首次單組織初始化（公司、首位管理員、門店、預設倉庫），並建立全專案共用的 Rust Cargo Workspace、OpenAPI 3.1 契約與 CI 品質閘門。

## 2. 功能需求（FR 清單）

- **FR-01（Docker 一鍵自託管與健康檢查）**：提供 `docker-compose.yml`、`.env.example` 與自動資料庫 Migration；服務啟動後 `/health` 回傳 HTTP 200 與資料庫連線健康狀態；必要環境變數缺失時於啟動期 fail-fast 中止。
- **FR-02（首次系統初始化精靈與防重入鎖定）**：系統未初始化時提供引導表單建立公司名稱、首位超級管理員、首間門店與首個預設倉庫；初始化完成後永久鎖定端點（重呼叫回傳 HTTP 403／409），容器重啟資料完整保留。
- **FR-03（Rust Workspace、OpenAPI 與 CI 閘門）**：建立模組化 Cargo Workspace、統一 Error Envelope、結構化日誌與 OpenAPI 3.1 自動輸出；CI 強制執行格式、Lint、測試與 CDK synth 檢查。
- **FR-04（技術選型與雙帳本併發行鎖驗證 Spike）**：完成 Axum／SQLx 選型 ADR，並以壓測驗證 JSONB Custom Fields 索引與 ≥ 50 併發雙帳本行鎖零超賣、無死鎖。

## 3. 驗收條件（AC）

- 詳見 [M00-US-001 AC](../ac/M00-US-001.md)（AC-1 至 AC-4 ＋ DoD）與 [docs/backlog.md](../backlog.md) 中 `TECH-401`、`SPIKE-501` DoD。

## 4. 依賴關係

- **前置依賴**：無（批次 1 最先執行；內部順序 `SPIKE-501` → `TECH-401` → `M00-US-001`）。
- **下游依賴本模組**：`M02-identity`、`M08-enterprise`（AWS CDK 共用環境變數與 `/health` 契約）。

## 5. 強制追溯矩陣

| FR | User Story | Surface | 畫面路由 | Demo 步驟 | 狀態 |
| --- | --- | --- | --- | --- | --- |
| FR-01 Docker 一鍵啟動與健康檢查 | M00-US-001 | ops-cli | /c/deploy | step-1 | ✅ 已原型 |
| FR-02 首次初始化精靈與健康總覽 | M00-US-001 | web-admin | /w/setup | — | ✅ 已原型 |
| FR-03 Workspace、OpenAPI 與 CI 閘門 | TECH-401 | ops-cli | /c/deploy | — | ✅ 已原型 |
| FR-04 技術選型與雙帳本併發壓測 | SPIKE-501 | ops-cli | /c/deploy | — | ✅ 已原型 |
