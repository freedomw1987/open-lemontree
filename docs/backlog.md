# Open LemonTree Backlog

> 專案定位：將舊 PHP 專案（`~/www/lemontree`，MARS Tree ERP）以 Rust 重寫為開源輕量通用 ERP 核心（**Open Core** 模式：CE 開源吸客 ＋ EE 企業支援服務與官方行業插件變現）。
> 建立日期：2026-12-27 ｜ 規劃狀態：Plan Gate 已通過 ｜ Module 與 Story Point 已由 `dav-designer` 完成切割與 Fibonacci 估算（總計 101 SP，9 個獨立 Module 批次）。
> **實作狀態（2026-12-30 更新）**：**15 項全部完成**（每項經獨立 reviewer 檢查）；CE `259 passed / 0 failed`、EE `247 passed / 0 failed`、`fmt` / `clippy -D warnings` 全綠、OpenAPI `IDENTICAL`、live `/health` 200。完成證據、Backlog 以外嘅硬化、未決事項同未覆蓋範圍見文末「實作完成狀態」一節。

---

## 專案規劃摘要

### 目標用戶（Persona）
1. **企業 IT／管理員**：負責以 Docker Compose 或 AWS CDK 自託管部署、初始化門店／倉庫、管理 RBAC 權限與資料匯入。
2. **門店前線店員與倉管人員**：日常執行 POS 掃碼結帳、退貨、入出庫、調貨與盤點，依賴帳目零誤差。
3. **外部 SI 與開源開發者**：透過標準 Plugin API、Event Webhook 與 Custom Fields，以任意語言快速開發垂直行業插件（如珠寶、中醫診所）。
4. **企業支援付費客戶**：採購 EE 企業版與 SLA 支援合約，重視審計合規（Audit Log）、SSO 掛載、AWS 生產部署、高可用備份與官方行業插件。

### v1.0 成功標準（可量度）
1. **極速部署**：乾淨環境以 Docker Compose **≤ 5 分鐘**啟動並完成首位管理員與門店／倉庫初始化；AWS CDK 支援 `cdk synth` 通過安全基線測試並可一鍵部署至 AWS。
2. **貨流＋金流雙帳本零誤差閉環**：POS 結帳與退貨 100% 原子性更新訂單、收據、不可變 Stock Ledger 與借貸平衡之 Double-Entry Journal；全帳 Trial Balance 總借方與總貸方 100% 相等；併發結帳具冪等防重且預設不產生未授權負庫存。
3. **免改核心跨行業擴展**：零修改 Rust 核心程式碼的前提下，透過 Custom Fields + Plugin API（含記帳 API）+ Webhook 成功跑通 **1 個參考行業示範插件**。
4. **企業支援就緒**：CE／EE 邊界清晰、離線 License 驗證、不可篡改 Audit Log、運維診斷與 AWS CDK 生產參數化全部就緒，可直接交付企業 SLA 支援服務。

### Non-goals（v1.0 明確不做）
- ❌ **CMS 網站管理系統**（排入 v2+ 或外部對接）
- ❌ **進階法定財務報表與稅務申報系統**（如各國 VAT/GST 報稅、固定資產折舊、薪資與多會計期間結帳審批；留作後期或 EE／外部會計插件；v1.0 CE 核心僅納入複式分錄記帳引擎、科目表與試算表）
- ❌ **原生共享資料庫多租戶 SaaS**（v1.0 採單組織多門店獨立自託管實例）
- ❌ **直接兼容舊版 PHP `lemontree` 237 張 MySQL 表與 80+ 舊客戶定制視圖**（改為標準 CSV／JSON 匯入，舊庫深度遷移列為 `SPIKE-502` 與企業付費遷移服務）

### 主要風險與緩解
- **大型重寫範圍失控**：透過嚴格鎖定通用核心 ＋ Non-goals，將行業差異全部移出核心交給插件層。
- **開源與商業邊界模糊**：於 v1.0 初期即建立 `M00-US-008`（Open Core 邊界與優雅降級），CE 完整可用吸社群，EE 聚焦企業合規／運維／行業插件。
- **庫存併發超賣與帳實不符**：透過 `SPIKE-501` 驗證 PostgreSQL 行鎖與不可變 Stock Ledger，並全程使用定點十進位運算。

### 需求成熟度評估（dav-planner §5）
- **涵蓋率**：3 / 3（核心 4 維度 ＋ 觸發補充維度：Non-goals、Persona、Risks、業務邏輯與依賴 全數覆蓋）
- **清晰度**：3 / 3（各項成功標準與 AC 均具體、可觀察且可量度）
- **可行性**：2 / 3（採主流 Rust API + PostgreSQL JSONB + 現代 Web 前端 + AWS CDK，並安排 `SPIKE-501` 先行驗證併發與框架選型）

---

## Backlog 總表（US / DE / TECH / Spike）

> 依規範：Module 代碼與 Fibonacci Story Point 已於設計階段回填。**狀態欄已按實際進度更新（2026-12-30）**；所有項目於 2026-12-30 前已完成並通過獨立 review。

| US ID | 類型 | Module | 標題 | AC | 優先級 | Story Point | 狀態 | 依賴 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| M00-US-001 | US | M01 | 單組織一鍵自託管與基礎系統初始化（Docker Compose） | 4 條 BDD + DoD ([md](ac/M00-US-001.md) / [html](ac/M00-US-001.html)) | P0 | 5 | ✅ 完成 | TECH-401, SPIKE-501 |
| M00-US-002 | US | M02 | 門店／倉庫範圍 RBAC 權限與認證（含角色矩陣與門店／倉庫 CRUD，預留 EE SSO 介面） | 5 條 BDD + DoD ([md](ac/M00-US-002.md) / [html](ac/M00-US-002.html)) | P0 | 8 | ✅ 完成 | M00-US-001 |
| M00-US-003 | US | M03 | 商品目錄、條碼與客戶主數據管理（含動態自定義欄位） | 4 條 BDD + DoD ([md](ac/M00-US-003.md) / [html](ac/M00-US-003.html)) | P0 | 8 | ✅ 完成 | M00-US-002 |
| M00-US-004 | US | M04 | 不可變倉存流水帳引擎、FIFO 批次成本層與完整跨倉調貨單管理 | 5 條 BDD + DoD ([md](ac/M00-US-004.md) / [html](ac/M00-US-004.html)) | P0 | 13 | ✅ 完成 | M00-US-003 |
| M00-US-005 | US | M06 | POS 銷售開單、原子性扣庫存、FIFO COGS 複式過帳、退貨與當日結帳總結 | 5 條 BDD + DoD ([md](ac/M00-US-005.md) / [html](ac/M00-US-005.html)) | P0 | 8 | ✅ 完成 | M00-US-004, M00-US-010 |
| M00-US-006 | US | M03 | 標準 CSV／JSON 主數據與期初庫存匯入匯出 | 4 條 BDD + DoD ([md](ac/M00-US-006.md) / [html](ac/M00-US-006.html)) | P1 | 5 | ✅ 完成 | M00-US-003, M00-US-004 |
| M00-US-007 | US | M07 | 開放插件框架（Event Webhook ＋ Plugin API ＋ 參考示範插件） | 4 條 BDD + DoD ([md](ac/M00-US-007.md) / [html](ac/M00-US-007.html)) | P0 | 8 | ✅ 完成 | M00-US-003, M00-US-005, M00-US-010 |
| M00-US-008 | US | M08 | Open Core 企業版邊界（License／Feature Flag ＋ Audit Log ＋ 運維診斷） | 4 條 BDD + DoD ([md](ac/M00-US-008.md) / [html](ac/M00-US-008.html))；SWOT(Open Core): S 免費核心吸客，企業插件與維運穩收費 / W 初期須設計好插件與企業功能邊界 / O SI 與同行開發者共建各行業插件生態 / T 開源版若太弱難起量，太強則轉付費慢 | P1 | 8 | ✅ 完成 | M00-US-002, M00-US-007 |
| M00-US-009 | US | M08 | AWS CDK 雲端部署範本（生產級自託管與企業交付） | 4 條 BDD + DoD ([md](ac/M00-US-009.md) / [html](ac/M00-US-009.html)) | P1 | 8 | ✅ 完成 | M00-US-001, M00-US-008 |
| M00-US-010 | US | M05 | 會計複式分錄記帳基礎引擎（Chart of Accounts 含存貨／COGS ＋ 不可變 Debit/Credit Journal ＋ AR/AP 往來分拆試算表） | 4 條 BDD + DoD ([md](ac/M00-US-010.md) / [html](ac/M00-US-010.html)) | P0 | 8 | ✅ 完成 | M00-US-002 |
| M00-US-011 | US | M09 | 供應商 CRUD、多商品入貨單收貨（FIFO 成本入帳）與入貨退貨管理 | 4 條 BDD + DoD ([md](ac/M00-US-011.md) / [html](ac/M00-US-011.html)) | P0 | 8 | ✅ 完成 | M00-US-004, M00-US-010 |
| TECH-401 | TECH | M01 | Rust Workspace 工程骨架、OpenAPI 契約自動生成與 CI 品質閘門 | DoD（見下方詳細段） | P0 | 5 | ✅ 完成 | SPIKE-501 |
| TECH-402 | TECH | M07 | 開源發佈與社群治理套件（授權說明、安全政策、插件開發文件） | DoD（見下方詳細段） | P1 | 3 | ✅ 完成 | M00-US-007, M00-US-008 |
| SPIKE-501 | Spike | M01 | Rust 技術棧選型（Axum／SQLx）與 JSONB 索引／庫存併發行鎖驗證 | 研究產出報告＋壓測數據（見下方詳細段） | P0 | 5 | ✅ 完成 | — |
| SPIKE-502 | Spike | M03 | 舊版 PHP `lemontree` MySQL 結構映射與企業付費遷移服務可行性評估 | 映射報告＋工作量估算（見下方詳細段） | P2 | 3 | ✅ 完成 | M00-US-003, M00-US-006 |

### Module 批次規劃（設計階段產出 — `dav-designer`）

> 唯一批次單位：1 批次 = 1 完整 Module；按依賴關係排序，無直接依賴之批次標記「可平行」。

| 批次 | Module | 涵蓋項目 | 合計 SP | 對應 Surface | DoD 深度 | 執行順序與依賴 |
| --- | --- | --- | --- | --- | --- | --- |
| 批次 1 | M01-foundation | SPIKE-501, TECH-401, M00-US-001 | 15 | `web-admin`, `ops-cli` | DoD-Lite | 1（最先） |
| 批次 2 | M02-identity | M00-US-002 | 8 | `web-admin` | DoD-Lite | 2（依賴 M01） |
| 批次 3a | M03-catalog | M00-US-003, M00-US-006, SPIKE-502 | 16 | `web-admin` | DoD-Lite | 3（依賴 M02；**與 M05 可平行**；註：`M00-US-006` 期初庫存串接於 M04 完成後閉環） |
| 批次 3b | M05-accounting | M00-US-010 | 8 | `web-admin` | DoD-Lite | 3（依賴 M02；**與 M03 可平行**） |
| 批次 4 | M04-inventory | M00-US-004 | 13 | `web-admin` | DoD-Lite | 4（依賴 M03） |
| 批次 5a | M06-pos | M00-US-005 | 8 | `pos-terminal` | DoD-Lite | 5（依賴 M04 + M05；**與 M09 可平行**） |
| 批次 5b | M09-purchasing | M00-US-011 | 8 | `web-admin` | DoD-Lite | 5（依賴 M04 + M05；**與 M06 可平行**） |
| 批次 6 | M07-plugins | M00-US-007, TECH-402 | 11 | `web-admin`, `ops-cli` | DoD-Lite | 6（依賴 M03 + M05 + M06） |
| 批次 7 | M08-enterprise | M00-US-008, M00-US-009 | 16 | `web-admin`, `ops-cli` | DoD-Lite | 7（依賴 M01 + M02 + M07） |

### DE（Defects）分類說明
- 本專案為全新 Rust 重寫（Greenfield），目前無存量 Defect（`0` 筆）。進入開發與回歸測試階段後，發現之跨模組或單模組缺陷將依規範以 `DE-3XX`／`M<NN>-DE-3XX` 登記至本表。

---

## M00-US-001 詳細（單組織一鍵自託管與基礎系統初始化）

- **對應 Module**: M01（foundation）
- **負責 dev**: （派工後填入）
- **預估時間**: 5 SP
- **AC**: [docs/ac/M00-US-001.md](ac/M00-US-001.md) ｜ [列印版 HTML](ac/M00-US-001.html) ｜ 需求錨點：[docs/req/M00-US-001-requirement.md](req/M00-US-001-requirement.md)
- **業務規則**: 系統採單組織多門店自託管模型；首次初始化端點於建立首位管理員後永久鎖定（不可重入）；必要環境變數缺失時啟動期 fail-fast 報錯。
- **依賴**: TECH-401, SPIKE-501
- **驗收方式**: 乾淨環境實測 `docker compose up -d` ≤ 5 分鐘進入 healthy，並通過啟動／初始化冪等與持久化整合測試。
- **為什麼這個優先**: P0；所有後續模組與開源社群第一印象皆依賴可 5 分鐘跑起的自託管基座。

## M00-US-002 詳細（門店／倉庫範圍 RBAC 權限與認證）

- **對應 Module**: M02（identity）
- **負責 dev**: （派工後填入）
- **預估時間**: 8 SP
- **AC**: [docs/ac/M00-US-002.md](ac/M00-US-002.md) ｜ [列印版 HTML](ac/M00-US-002.html) ｜ 需求錨點：[docs/req/M00-US-002-requirement.md](req/M00-US-002-requirement.md)
- **業務規則**: 密碼必須以 Argon2id 雜湊儲存；提供員工帳號、角色 RBAC 權限矩陣（系統保護 `Super Admin` 且禁刪使用中角色）、門店（含綁定 POS 預設倉庫）與倉庫（含按倉負庫存開關）4 大主檔完整 CRUD（附 Filter 與 Pagination）；所有受保護端點強制檢查角色權限碼與門店／倉庫資料 Scope（越權必回 HTTP 403）；認證提供者以抽象介面設計，預留 EE SSO（OIDC／LDAP）掛載點。
- **依賴**: M00-US-001
- **驗收方式**: 通過登入、角色授權、跨門店／跨倉越權負面測試及外部 Auth Provider Stub 驗證。
- **為什麼這個優先**: P0；權限與門店／倉庫範圍隔離是商品、倉存與 POS 的安全前置條件。

## M00-US-003 詳細（商品目錄、條碼與客戶主數據管理）

- **對應 Module**: M03（catalog）
- **負責 dev**: （派工後填入）
- **預估時間**: 8 SP
- **AC**: [docs/ac/M00-US-003.md](ac/M00-US-003.md) ｜ [列印版 HTML](ac/M00-US-003.html) ｜ 需求錨點：[docs/req/M00-US-003-requirement.md](req/M00-US-003-requirement.md)
- **業務規則**: SKU 與條碼具資料庫級唯一約束；Custom Fields 必須先註冊完整 Schema（含 `entity`、5 種型別＋枚舉選項、預設值、必填、`filterable`、`showInPos` 與中文名稱 `label`）並於寫入時做型別與必填驗證（存於 PostgreSQL JSONB），所有列表與 POS 畫面一律以「中文名稱: 值」呈現；已有訂單關聯之商品與客戶僅允許軟刪除／停用，不可物理刪除。
- **依賴**: M00-US-002
- **驗收方式**: 通過商品／條碼／客戶 CRUD、重複 SKU/條碼衝突、Custom Fields Schema 驗證與軟刪除整合測試。
- **為什麼這個優先**: P0；主數據與動態自定義欄位是倉存、POS 及跨行業擴展的資料基礎。

## M00-US-004 詳細（不可變倉存流水帳引擎與 FIFO 批次成本層）

- **對應 Module**: M04（inventory）
- **負責 dev**: （派工後填入）
- **預估時間**: 13 SP
- **AC**: [docs/ac/M00-US-004.md](ac/M00-US-004.md) ｜ [列印版 HTML](ac/M00-US-004.html) ｜ 需求錨點：[docs/req/M00-US-004-requirement.md](req/M00-US-004-requirement.md)
- **業務規則**: 所有庫存變動（入庫、出庫、調貨、盤點差異、期初餘額、採購收退）皆由不可變 Stock Ledger 驅動，禁止直接改餘額；倉存成本嚴格採用先進先出法（FIFO），每批入庫建立含 `unit_cost` 之 FIFO 成本層，出庫依最舊批次扣減成本，跨倉調貨單在單一交易內保持總庫存與存貨總估值雙重守恆；預設禁止負庫存，可按倉庫個別開啟並告警。
- **依賴**: M00-US-003
- **驗收方式**: 通過不可變流水重算核對、併發扣庫存壓力測試（零超賣）、調貨雙邊守恆與盤點調整整合測試。
- **為什麼這個優先**: P0；帳實一致的倉存引擎是 ERP 核心價值與企業客戶信任基石，亦為 POS 的前置依賴。

## M00-US-005 詳細（POS 銷售開單、原子性扣庫存、複式過帳與退貨閉環）

- **對應 Module**: M06（pos）
- **負責 dev**: （派工後填入）
- **預估時間**: 8 SP
- **AC**: [docs/ac/M00-US-005.md](ac/M00-US-005.md) ｜ [列印版 HTML](ac/M00-US-005.html) ｜ 需求錨點：[docs/req/M00-US-005-requirement.md](req/M00-US-005-requirement.md)
- **業務規則**: 金額運算全程使用定點十進位（禁浮點數）；結帳與退貨 API 強制校驗 `Idempotency-Key` 防重複開單與重複扣庫存／記帳；結帳於單一交易原子完成銷售單、依 FIFO 扣減出庫 Stock Ledger、過帳借貸平衡 Double-Entry Journal（收入分錄：`Debit 1001/1002/1101` 含 AR 客戶往來對象 / `Credit 4001`；成本分錄：`Debit 5101 COGS` / `Credit 1201 存貨資產`）與收據生成；退貨同步寫入 FIFO 庫存回沖與收入＋COGS 退貨分錄，累計退貨量不可超過原訂單購買量；當日結帳總結須即時核算總銷售額、折扣、退貨、淨收入、當日 FIFO COGS、毛利與按付款方式實收且與會計科目 100% 吻合；POS 列表全面採用 Infinite-Scrolling Pagination 並支援手機版底部懸浮購物車抽屜與可調高齡友善字級（標準／大字／特大）；訂單狀態機遵循 `pending` → `completed` / `cancelled` / `partially_refunded` / `refunded`。
- **依賴**: M00-US-004, M00-US-010
- **驗收方式**: 通過 POS 結帳原子交易（貨流＋金流雙帳本核對）、冪等重放併發測試、部分／全額退貨回沖測試及前端掃碼列印收據 E2E 測試。
- **為什麼這個優先**: P0；POS、倉存與複式記帳三者串成的原子閉環是系統最核心的業務與財務價值所在。

## M00-US-006 詳細（標準 CSV／JSON 主數據與期初庫存匯入匯出）

- **對應 Module**: M03（catalog）
- **負責 dev**: （派工後填入）
- **預估時間**: 5 SP
- **AC**: [docs/ac/M00-US-006.md](ac/M00-US-006.md) ｜ [列印版 HTML](ac/M00-US-006.html) ｜ 需求錨點：[docs/req/M00-US-006-requirement.md](req/M00-US-006-requirement.md)
- **業務規則**: 匯入前須支援 Dry-Run 驗證並回報逐行錯誤（不寫入正式資料）；期初庫存必須透過 Stock Ledger 建立 `opening_balance` 流水；單批檔案大小與行數設硬上限防資源耗盡；匯出格式與匯入範本雙向相容且支援 UTF-8 中文與 Custom Fields。
- **依賴**: M00-US-003, M00-US-004
- **驗收方式**: 通過 Dry-Run 錯誤定位、批次匯入期初庫存帳本一致性、及「匯出→再匯入」往返測試。
- **為什麼這個優先**: P1；讓新企業客戶不依賴舊系統表結構即可快速上線使用，且不阻塞 P0 核心閉環開發。

## M00-US-007 詳細（開放插件框架與參考行業示範插件）

- **對應 Module**: M07（plugins）
- **負責 dev**: （派工後填入）
- **預估時間**: 8 SP
- **AC**: [docs/ac/M00-US-007.md](ac/M00-US-007.md) ｜ [列印版 HTML](ac/M00-US-007.html) ｜ 需求錨點：[docs/req/M00-US-007-requirement.md](req/M00-US-007-requirement.md)
- **業務規則**: Webhook 派送全程非同步、絕不阻塞核心交易（如 POS 結帳）；Payload 具版本號與 HMAC-SHA256 簽名＋時間戳防重放；失敗採指數退避重試並留存死信紀錄可手動重送；Plugin API Token 強制細粒度 Scope 檢查並可隨時撤銷。
- **依賴**: M00-US-003, M00-US-005, M00-US-010
- **驗收方式**: 通過 Webhook 簽名／重試／死信測試、Scoped Token 越權測試（含插件記帳 Scope），以及「零修改 Rust 核心」跑通隨附參考行業示範插件之 E2E 驗證。
- **為什麼這個優先**: P0；直接解決舊系統「行業差異大、複製客戶慢」的核心痛點，也是開源生態與企業插件變現的關鍵槓桿。

## M00-US-008 詳細（Open Core 企業版邊界、Audit Log 與運維診斷）

- **對應 Module**: M08（enterprise）
- **負責 dev**: （派工後填入）
- **預估時間**: 8 SP
- **AC**: [docs/ac/M00-US-008.md](ac/M00-US-008.md) ｜ [列印版 HTML](ac/M00-US-008.html) ｜ 需求錨點：[docs/req/M00-US-008-requirement.md](req/M00-US-008-requirement.md)
- **業務規則**: CE（Apache-2.0）與 EE 擴展在程式碼與 Feature Flag 層嚴格解耦；採用非對稱離線簽名 License（支援私網斷網部署）；License 過期採優雅降級——絕不鎖死 CE 核心業務與歷史資料；Audit Log 採 append-only 禁止 API 竄改／刪除；運維診斷端點強制去敏，嚴禁輸出密碼與密鑰。
- **依賴**: M00-US-002, M00-US-007
- **驗收方式**: 通過 CE 無授權啟動、EE License 載入與過期降級測試、Audit Log 防竄改驗證與診斷去敏安全測試。
- **為什麼這個優先**: P1；落實 Open Core 商業模式與企業支援 SLA 服務交付基礎，確保開源推廣可轉化為穩定企業收入。

## M00-US-009 詳細（AWS CDK 雲端部署範本）

- **對應 Module**: M08（enterprise）
- **負責 dev**: （派工後填入）
- **預估時間**: 8 SP
- **AC**: [docs/ac/M00-US-009.md](ac/M00-US-009.md) ｜ [列印版 HTML](ac/M00-US-009.html) ｜ 需求錨點：[docs/req/M00-US-009-requirement.md](req/M00-US-009-requirement.md)
- **業務規則**: 採 TypeScript AWS CDK v2 管理基礎架構（`infra/aws-cdk`）；與 Docker Compose 共用同一容器映像與環境變數契約（零 AWS 業務硬編碼）；`prod` 模式強制啟用私網 RDS 加密、自動備份與刪除保護，資料庫與密鑰絕不暴露公網；支援掛載 EE License Secret 與企業備份 S3 Bucket；`dev`/`staging` 支援完整 `cdk destroy`。
- **依賴**: M00-US-001, M00-US-008
- **驗收方式**: CI 執行 `cdk synth` 與 CDK Assertions 安全基線單元測試全綠，並於測試 AWS 帳戶實測 `cdk deploy` → `/health` 200 → `cdk destroy` 完整閉環。
- **為什麼這個優先**: P1；企業客戶與企業支援服務最常要求正式雲端部署交付，AWS CDK 可大幅降低每間企業的部署與維運人力成本。

## M00-US-010 詳細（會計複式分錄記帳基礎引擎）

- **對應 Module**: M05（accounting）
- **負責 dev**: （派工後填入）
- **預估時間**: 8 SP
- **AC**: [docs/ac/M00-US-010.md](ac/M00-US-010.md) ｜ [列印版 HTML](ac/M00-US-010.html) ｜ 需求錨點：[docs/req/M00-US-010-requirement.md](req/M00-US-010-requirement.md)
- **業務規則**: 科目表涵蓋五大類並內建基礎科目（現金 `1001`、銀行／電子支付 `1002`、應收 `1101`、存貨資產 `1201`、應付帳款 `2001`、業主權益 `3001`、銷售收入 `4001`、銷售退貨 `4002`、營運費用 `5001`、銷貨成本 COGS `5101`），已過帳科目不可物理刪除；每筆 Double-Entry Journal 強制至少 2 行且 `Σ Debit == Σ Credit`（全程定點十進位，單一基準幣種並預留外幣／匯率欄位）；凡涉及 `1101 應收帳款` 強制標注客戶、`2001 應付帳款` 強制標注供應商（缺往來對象回傳 HTTP 422）；已過帳分錄不可修改刪除，錯帳僅可發起 Reversing Entry（紅沖反分錄）；記帳 API 強制校驗 `Idempotency-Key` 並開放 `accounting:post` Scope 供插件安全入帳；試算表（Trial Balance）將 `1101` 按個別客戶、`2001` 按個別供應商分別列示往來餘額（Sub-ledger），且全帳總借貸 100% 平衡。
- **依賴**: M00-US-002
- **驗收方式**: 通過借貸不平攔截、已過帳禁改／紅沖防重、併發過帳餘額一致、插件 Scoped 記帳與試算表總平衡整合測試。
- **為什麼這個優先**: P0；繼承舊系統能長期穩定運作的複式帳本精髓，與 Stock Ledger 構成「貨流＋金流」雙核心骨架，亦為 POS、採購與未來行業插件的統一財務底座。

## M00-US-011 詳細（供應商 CRUD、入貨單收貨與入貨退貨管理）

- **對應 Module**: M09（purchasing）
- **負責 dev**: （派工後填入）
- **預估時間**: 8 SP
- **AC**: [docs/ac/M00-US-011.md](ac/M00-US-011.md) ｜ [列印版 HTML](ac/M00-US-011.html) ｜ 需求錨點：[docs/req/M00-US-011-requirement.md](req/M00-US-011-requirement.md)
- **業務規則**: 供應商代碼唯一且支援軟刪除保護；同一張入貨單支援動態新增／移除多項入貨商品（Multi-item）與各自單位進貨成本 `unit_cost`，確認收貨強制校驗 `Idempotency-Key` 並於單一原子交易內寫入各商品 Stock Ledger（`+qty`）、建立對應倉庫 FIFO 成本層，並合併過帳借貸平衡分錄（`Debit 1201 存貨資產` / `Credit 2001 應付帳款` 強制標注供應商往來對象，或資金科目）；入貨退貨防重複與防超退，原子寫入出庫流水、扣減 FIFO 成本層並沖回 `Debit 2001`（保留供應商往來對象）/ `Credit 1201`。
- **依賴**: M00-US-004, M00-US-010
- **驗收方式**: 通過供應商 CRUD、入貨收貨與退貨雙帳本原子測試，及「FIFO 存貨層剩餘總值 == 科目 `1201` 餘額」核對測試。
- **為什麼這個優先**: P0；打通「採購進貨成本 → 存貨資產 → POS 銷貨成本（COGS）→ 毛利」完整企業進銷存財務閉環，完整覆蓋舊系統核心價值。

## TECH-401 詳細（Rust Workspace 工程骨架、OpenAPI 契約自動生成與 CI 品質閘門）

- **對應 Module**: M01（foundation）
- **負責 dev**: （派工後填入）
- **預估時間**: 5 SP
- **AC**:
  - **DoD-1**: 建立模組化 Rust Cargo Workspace 骨架（區分核心域、API 層、事件層、EE 擴展介面），統一錯誤回應格式與結構化日誌（tracing）
  - **DoD-2**: 由 Rust 路由與型別自動產出 OpenAPI 3.1 規格檔，供現代 Web 前端與外部 Plugin SDK 自動生成型別
  - **DoD-3**: 設定 CI 流程（`cargo fmt --check`、`cargo clippy -D warnings`、`cargo test`、前端 typecheck/lint 與 CDK synth 檢查）
- **業務規則**: N/A（工程基礎設施規範）
- **依賴**: SPIKE-501
- **驗收方式**: PR 觸發 CI 全綠且產出可被 OpenAPI Validator 驗證通過之規格檔。
- **為什麼這個優先**: P0；先立工程契約與 CI 閘門，可防止多模組開發與開源貢獻期品質失控。

## TECH-402 詳細（開源發佈與社群治理套件）

- **對應 Module**: M07（plugins）
- **負責 dev**: （派工後填入）
- **預估時間**: 3 SP
- **AC**:
  - **DoD-1**: 補齊 `LICENSE`（CE Apache-2.0 與 EE 授權邊界說明）、`CONTRIBUTING.md`、`SECURITY.md`、`CODE_OF_CONDUCT.md`
  - **DoD-2**: 產出完整「5 分鐘 Docker 自託管指南」、「AWS CDK 部署指南」與「非 Rust 開發者插件快速上手指南」
  - **DoD-3**: 附帶企業支援服務（SLA／官方行業插件／舊系統遷移）說明頁模板，方便潛在企業客戶對接
- **業務規則**: 授權聲明必須清楚區分 CE 程式碼目錄與 EE 擴展邊界，避免社群授權爭議。
- **依賴**: M00-US-007, M00-US-008
- **驗收方式**: 由外部視角走讀全部快速啟動與插件文件，確認無遺漏步驟且連結有效。
- **為什麼這個優先**: P1；開源項目能否吸引 SI 與企業客戶轉化為支援服務，高度依賴清晰的開源治理與文件體驗。

## SPIKE-501 詳細（Rust 技術棧選型與 JSONB／庫存併發行鎖驗證）

- **對應 Module**: M01（foundation）
- **負責 dev**: （派工後填入）
- **預估時間**: 5 SP
- **AC**:
  - **DoD-1**: 對比並定案 Rust Web 框架（Axum vs Actix-web）與資料庫層（SQLx vs SeaORM）及 OpenAPI 工具鏈，產出 ADR 決策記錄
  - **DoD-2**: 建立最小驗證原型實測 PostgreSQL JSONB Custom Fields GIN 索引查詢效能（目標萬級商品篩選 P95 < 100ms）
  - **DoD-3**: 實測高併發（≥ 50 concurrent workers）搶扣同一商品庫存與同步更新會計科目餘額之行鎖（`SELECT ... FOR UPDATE` 與鎖排序防死鎖）行為，驗證零超賣、借貸全平且無死鎖
- **業務規則**: 驗證結果必須直接確認能否滿足 `M00-US-003`、`M00-US-004` 與 `M00-US-010` 的嚴謹雙帳本與效能要求。
- **依賴**: —
- **驗收方式**: 產出技術選型 ADR 與可重現的壓測腳本／結果數據。
- **為什麼這個優先**: P0；屬於架構最高風險點，須在全面開工前用低成本實驗確認技術可行性。

## SPIKE-502 詳細（舊版 PHP `lemontree` MySQL 結構映射與企業付費遷移服務可行性評估）

- **對應 Module**: M03（catalog）
- **負責 dev**: （派工後填入）
- **預估時間**: 3 SP
- **AC**:
  - **DoD-1**: 盤點舊版 `~/www/lemontree` 核心資料表（`product`、`client`、`warehouse_amount`、`stock_entry`、`sale_order`、`account`、`general_ledger`、`account_log`）與 Open LemonTree 新 Schema 的欄位映射表
  - **DoD-2**: 識別舊版髒資料、多態關聯與行業客製欄位（如 `goldtouch`、`clinic`）轉換成 Custom Fields 的清洗規則
  - **DoD-3**: 產出「舊客遷移至 Open LemonTree」標準交付手冊與企業付費遷移服務報價／人天評估模型
- **業務規則**: 評估範圍須嚴格遵守新系統 Stock Ledger 期初匯入規則，不破壞新核心資料庫乾淨度。
- **依賴**: M00-US-003, M00-US-006
- **驗收方式**: 產出欄位映射與遷移評估報告，作為未來開展企業遷移支援服務的規格依據。
- **為什麼這個優先**: P2；不阻塞 v1.0 開源核心發佈，但在 v1.0 成形後能直接為現有 `lemontree` 客戶轉化為付費遷移收入打底。

---

## 實作完成狀態（2026-12-30 更新）

> 本節為如實記錄：狀態欄已按實際進度更新（David 2026-12-30 指示）。所有項目均經**未參與實作嘅獨立 reviewer** 檢查；多數項目經 2–5 輪往返。

### 一、Backlog 項目（15 項，共 101 SP）全部完成

| 項目 | 狀態 | 獨立 review 要點（摘要） |
| --- | --- | --- |
| SPIKE-501（Rust 選型／JSONB／併發行鎖） | ✅ 完成 | 前序批次完成 |
| TECH-401（Workspace 骨架／OpenAPI 自動生成／CI 閘門） | ✅ 完成 | 前序批次完成 |
| M00-US-001（一鍵自託管初始化） | ✅ 完成 | 前序批次完成 |
| M00-US-002（門店／倉庫 Scope RBAC 與認證） | ✅ 完成 | 獨立 review PASS（含越權負面測試） |
| M00-US-003（商品／條碼／客戶＋動態自定義欄位） | ✅ 完成 | 獨立 review PASS |
| M00-US-004（不可變 Stock Ledger ＋ FIFO 成本層 ＋ 調貨） | ✅ 完成 | 獨立 review PASS（含併發零超賣） |
| M00-US-005a／005b（POS 開單／扣庫／複式過帳／退貨／日結） | ✅ 完成 | 拆 5a／5b 兩段，各自獨立 review PASS |
| M00-US-006（CSV／JSON 主數據與期初庫存匯入匯出） | ✅ 完成 | 獨立 review PASS |
| M00-US-007（插件框架：Webhook ＋ Plugin API ＋ 示範插件） | ✅ 完成 | 獨立 review PASS；**review 期間揪出 HIGH：`lt-server` 從未接入 dispatcher（出貨路徑唔派 webhook）→ 已修** |
| M00-US-008（Open Core 邊界／License／Audit Log／運維診斷） | ✅ 完成 | 獨立 review PASS |
| M00-US-009（AWS CDK 雲端部署範本） | ✅ 完成 | 獨立 review PASS（`cdk synth` ＋ CDK Assertions；**真 AWS `cdk deploy` 未驗**，見第五節） |
| M00-US-010（複式分錄記帳基礎引擎） | ✅ 完成 | 獨立 review PASS |
| M00-US-011（供應商 CRUD／入貨收貨／入貨退貨） | ✅ 完成 | 獨立 review PASS；**review 揪出 F-HIGH-1：`append_purchase_return` 冇驗 `p_reference_id`** → 已修 |
| TECH-402a（開源治理套件：LICENSE／CONTRIBUTING／SECURITY／CODE_OF_CONDUCT ＋ 指南） | ✅ 完成 | 獨立 review 3 輪 PASS；**F-1 HIGH**：指南教 `openssl rand -base64 24` → base64 含 `/` 入 URL 會令啟動中止（38.4% 命中）→ 已改 `-hex 24` |
| TECH-402b（插件快速上手 ＋ 企業支援頁） | ✅ 完成 | 獨立 review PASS（54 條連結 0 broken、端點逐個對行號） |
| SPIKE-502（舊 PHP `lemontree` 結構映射與遷移服務評估） | ✅ 完成 | 獨立 review PASS |

### 二、Backlog 以外嘅硬化與驗證（全部已完成並有獨立 review）

- **技術債硬化 A（N-1～N-5、R-01）**：修咗多條**真提權漏洞** —— 例如 `update_employee` 帶 `role_id` 未驗 ⊆ → 受限管理員可自我提權成全能店員；系統「Super Admin」角色 `role_permissions` 空集令 ⊆ **虛空通過** → 受限管理員可 PUT 真 Super Admin 帳號（**完整接管**，已於一次性隔離庫實測）；全部修正並加三層 defence-in-depth。
- **審計（Audit Log）硬化 ＋ 全模組 rollout ＋ 收尾**：identity 四類資源 12 個寫入端點入審計（同業務同一 transaction）；全模組 **60 個寫端點、59 有審計**（1 個零寫入 dry-run 刻意無）；跨 org「先寫入後爆」由根修。
- **POS 日結鏈（時區／自洽／單一來源）**：修香港 8 小時切日錯數；新增日結明細端點；**不變式「總數 ≡ 明細」**（三窗口 × 六欄位三方對帳 18/18）；退款歸屬規則**單一來源**（改政策只需改一處）。
- **POS 效能**：`/pos/orders` N+1 修（20 張由 **62 SQL／20 tx → 5 SQL／1 tx**，實測 7×–15× 改善）；日結 200,000 單實測 p50 0.43ms；並把守門由**字串檢查改成真 sqlx 執行計數**（mutation 真紅）。
- **TEST-FLAKE-1／TEST-FLAKE-2**：flaky 根因（catalog OID race；unscoped `pg_roles` 計數）修好，**唔准**以 ignore／serial／削弱斷言收工。
- **E2E 全套（`e2e/`，14 個檔）**：金路 8 階段（真 Chrome ＋ 真 EE server ＋ 真 Postgres）、覆蓋擴充 S1–S7、插件失敗路徑 W1–W4（含真 dead_letter／手動重送／同 batch 斷言）、least-privilege runtime（`lt_app` 等價 role）**全表面 108 operation 掃描**、並發 C1–C9、崩潰重啟 R1–R4、多實例 M1–M4、**備份還原 B1–B4**、殘留清理工具。每套都有獨立 review，reviewer 會**自己做 mutation** 確認測試真會紅。
- **least-privilege 全表面掃描**：捉到 **10 個 500**（漏授 9 條 `SECURITY DEFINER` 函式 EXECUTE、4 個 timestamp 單欄 UPDATE、6 張 `*_schema_migrations` 唯讀 SELECT）→ 最小面補齊；**零擴大授權**。
- **TD-TEST1（測試殘留；2026-12-30 完成）**：共享 dev DB 積落 **482 個 `lt_test_*` schema ＋ 11 個 `lt_m08_*` role**（來源：測試缺 teardown、panic 路徑漏清）；已**清乾淨**（live 叢集現只剩 7 個合法 `lt_*` role）；新增 `e2e/cleanup-test-residue.mjs`（**預設 dry-run**、要 `--apply` 才做、**硬保護** `lt_app`／6 個 `*_definer`／`public`）＋ 7 個 unit tests；為 M08／M05 兩個建 role 嘅測試補 **panic-safe teardown**；**實測：跑完成套 CE＋EE 之後殘留仍係 0／0**（本輪測試唔再洩漏）。
  - **獨立 review（2026-12-30 09:03）**：**PASS，建議收貨**（0 HIGH）。reviewer 自建 **36 案例對抗矩陣（72 次判斷：51 拒絕／13 允許）**，搵唔到任何可觸碰 `lt_app`／6 個 definer／`public`／非 `lemon` DB 嘅路徑；**12 個 mutation 有 8 個行紅**；DB 端實查全部吻合（殘留 0、`lt_*` role 剛好 7 個、`public` 190／133／116／1），並**現場重跑工具同款 snapshot SQL，同作者最終快照逐位元組相同**；**冇改任何產品／測試碼**（工具 md5 `95aa918e…`、測試檔 md5 `4d470146…` 還原一致）。
  - **review 帶出 2 MED（測試覆蓋問題，非現行漏洞，唔阻塞收貨 → 建議下一輪）**：**F-01** 四條守衛未獨立釘住（M1＋M10 合併 mutant 可產生 `drop role if exists "lt_app"`）；**F-02** 決定入 inventory 嘅查詢零測試覆蓋。另 5 LOW／4 INFO。報告：`reports/TD-TEST1-review.md`。
- **TD-D2-4（測試輪換 live 密碼；2026-12-30 修好）**：`crates/lt-api/tests/d2_least_privilege.rs` 原本以**共享叢集真實 `lt_app` 名**行 grants → 任何 `cargo test` 都會**輪換 live `lt_app` 嘅密碼**。已改為測試專用名（`lt_test_app_<uuid>`）＋ 新名守衛（`lt_` 前綴且 ≠ `lt_app`），令測試永遠唔會再碰 live role。**影響如實記錄**：共享叢集 `lt_app` 嘅密碼已被**過往測試**輪換（原值不可知）；**現時冇任何元件用它**（本機 stack 仍用 owner DSN），故冇即時影響；**如日後要切去 `lt_app`，請用自選新密碼重跑權威 provisioning 流程**（文件已有此流程）。
- **備份還原守門硬化**：B4 觀察窗由 15s 延長至 **75s** 並斷言**真終局**（觀察到 `exit(EXIT_STARTUP_ERROR)`，而非窗截斷）；evidence 內嘅聲稱改為**由實際觀察推導**（唔再硬寫字面值）；新增 server 側 runtime-role 驗證。

### 三、未決事項（需 David 決策）

| # | 決策 | 建議（最推薦放第一） | 影響 |
| --- | --- | --- | --- |
| **D-1** | `manual`／`opening`／`plugin` 三類記帳嘅獨立審批／附件模型；M04 貨流是否全部入帳；`append_journal` 是否向 runtime 收窄 | **(a) 加審批／附件模型** | 會計內控；相關技術債 INV-S2／M08-H3 |
| **D-3** | 退貨金額歸屬日（退貨發生日〔現行〕／原單日／兩者分列）；日結是否顯示未入帳單 | **(a) 維持現行：歸退貨發生日** | 機制已單一化，改政策只需改一處 |
| **TD-S7** | `p_actor_id` 綁定要「受控逐請求身份通道」（共享 runtime role 冇可簽名 per-request DB context） | **做** | 審計歸屬可信度 |
| **TD-D2-2** | 本機 stack 由 owner DSN 切去 `lt_app` | **切**（但**先用自選新密碼重跑 provisioning**） | 縱深防禦（見 TD-D2-4 影響） |
| **TD-D2-1** | `users.password_hash`／`refresh_tokens.token_hash` 技術上 runtime 可讀（現列為 by design 例外） | 收窄或明文接受 | 認證資料暴露面 |
| **TD-CR1** | claim 租約 TTL（現硬寫死 5 分鐘）改為可配置，以驗「自然到期自動重投」 | **做** | 關閉 crash-restart review 嘅 MEDIUM（現只用 superuser 後門驗） |
| **TD-E2E3** | E2E 接入 CI（`.github/workflows/ci.yml` 現屬凍結禁區） | 做（需解凍該檔） | 回歸自動化 |
| **F-8 主體** | 28 檔／205 個 `TestDb` call site 嘅 panic 級 schema 防護（共用 `Drop` guard） | 做（一次過） | 徹底消除測試殘留（TD-TEST1 已處理 panic 以外部分） |
| **TD-TEST1-F01／F02** | 清理工具嘅守衛獨立釘樁（F-01）＋ inventory 查詢測試覆蓋（F-02）—— reviewer 判為**非現行漏洞** | 下一輪做 | 令工具嘅安全保證有測試承載 |

### 四、尚未驗證／未覆蓋範圍（需硬件、憑證或額外環境）

- **PITR／WAL 時間點還原**：完全未覆蓋（現只驗邏輯備份／還原）。
- **跨 cluster 還原**（role 唔喺 dump 內）、**跨版本還原**、**真斷電**（非 `kill -9`）、migration 中途崩潰。
- **硬件／瀏覽器**：真熱感應打印機 58／80mm、真掃描器、Safari／Firefox／WebKit（現只以真 Chrome 驗）。
- **真 AWS `cdk deploy`**（冇憑證；只驗 `cdk synth` ＋ CDK Assertions）；**GitHub Actions 從未真跑**。
- **併發量偏細**（現驗 6–30 並發）；退貨／調撥／日結嘅並發未驗。
- `pos-terminal` 未接入 `docker-compose.yml`（該檔凍結）；`journal_lines` production-scale 索引計劃待真數據量複驗。

### 五、目前狀態（David 指示：停）

- **2026-12-30（UTC+8）David 指示**：完成 TD-TEST1 後**停一下**、按實際進度更新本檔狀態欄（**原「唔准改狀態欄」之限制已解除**）。
- **已停止自動派工**：本輪之後**唔會再自動開始新工作**；之前建立嘅兩個 worktree（`lease-ttl`／`residue-guard`）**只係建好同放咗種子檔，從未派 worker**（故冇任何進行中嘅寫入）；兩個 worktree **保留唔刪**，其內容**未同步**入主工作區。
- **全部成果已同步入主工作區並自核**：CE `259/0`、EE `247/0`、共享 DB 殘留 `0`、孤兒 headless Chrome `0`。除 `main` 外，仍保留未派工嘅 `lease-ttl` 同 `residue-guard` 兩個 worktree。
- **其後已按 David 指示 commit 同 push**。公開 `main` 而家係改寫歷史後嘅 `78cf424`；舊 commit `5b0e54c` 已唔喺 `main` 歷史，但用直接連結仍然開到。
- **本檔不含任何密碼或密鑰**。
