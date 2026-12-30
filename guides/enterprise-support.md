# 企業支援服務說明頁模板

> **模板，不是現行報價或服務承諾。** 所有 `<尖括號>` 欄位都必須由商務、法務及技術負責人填寫並簽核後才可對外發佈；未填寫前不得解讀為已有支援團隊、服務時間、修復承諾、官方插件或固定價格。產品邊界以 [LICENSE](../LICENSE) 與 [crates/lt-enterprise/README.md](../crates/lt-enterprise/README.md) 為準。

## 1. 服務基本資料（發佈前填寫）

| 欄位 | 待確認內容 |
| --- | --- |
| 客戶／組織 | `<客戶法定名稱、組織 ID、部署環境識別>` |
| 方案名稱 | `<例如 Enterprise Support—名稱只作佔位，不是既有方案>` |
| 合約期間 | `<開始日期> 至 <結束日期；續約審查日>` |
| 支援窗口 | `<時區、工作日、每日服務時間、公眾假期安排>` |
| 受理渠道 | `<工單 URL／專用電郵／電話；安全事件專線>` |
| 支援範圍 | `<已部署版本、模組、插件、雲端／自託管邊界>` |
| 雙方負責人 | `<客戶技術／業務／安全負責人>；<供應方支援／升級負責人>` |
| 不包含項目 | `<客製開發、第三方系統、客戶網絡等逐項列明>` |

## 2. 服務層級（SLA）欄位模板

### 2.1 事故分級與目標

以下數值全部留空；「回應」只代表開始處理，不等同已修復。「恢復」可以是經雙方確認的 workaround，「根本修復」則另列目標，避免把兩者混為一談。

| 級別 | 客觀定義（由雙方確認） | 首次回應目標 | 恢復／workaround 目標 | 根本修復目標 | 更新頻率 |
| --- | --- | --- | --- | --- | --- |
| P1 | `<例如全組織核心交易停止；須列明判定及證據>` | `<待承諾>` | `<待承諾>` | `<待承諾或另列版本計劃>` | `<待承諾>` |
| P2 | `<例如主要功能嚴重受損且無合理替代>` | `<待承諾>` | `<待承諾>` | `<待承諾或另列版本計劃>` | `<待承諾>` |
| P3 | `<例如局部功能問題，有替代流程>` | `<待承諾>` | `<待承諾>` | `<待承諾或另列版本計劃>` | `<待承諾>` |
| P4／諮詢 | `<使用問題、文件、非事故請求>` | `<待承諾>` | `<通常不適用；待確認>` | `<不適用或另排需求>` | `<待承諾>` |

### 2.2 計時、排除與升級路徑

| 欄位 | 合約待填內容 |
| --- | --- |
| SLA 計時 | `<只計支援窗口或 7×24；由工單何種狀態起計／暫停>` |
| 客戶等待時間 | `<等待客戶提供存取、去敏資料或決策時如何停錶>` |
| 服務抵扣／補救 | `<是否適用、計算方式、上限；未簽核不得寫成已有承諾>` |
| 維護窗口 | `<通知期、核准流程、緊急維護定義>` |
| L1 | `<客戶 Service Desk／供應方第一線；受理與初步診斷>` |
| L2 | `<產品支援工程師；升級條件與最長停留時間>` |
| L3 | `<核心維護者／插件維護者；升級條件與最長停留時間>` |
| 管理升級 | `<雙方服務經理／緊急聯絡人；何時啟動>` |
| 安全事件 | `<依 SECURITY.md 私下通報及合約指定安全渠道，不在公開 issue 貼秘密>` |

**目前沒有在上述表格填入任何真實 SLA 數字。** 對外版本必須另附雙方簽核紀錄；GitHub issue、社群討論或 CE Apache-2.0 授權本身不產生付費 SLA。

## 3. 支援受理與診斷資料

支援受理時建議收集：

1. 部署版本、環境、最近 migration version，以及去敏的 `GET /api/v1/enterprise/diagnostics` JSON。
2. 事故時間範圍、request ID、重現步驟、影響範圍；Audit 相關個案附 actor／entity 篩選條件。
3. 最近備份 manifest、SHA-256 與恢復演練結果；不要提交密碼、私鑰、JWT、API token、HMAC secret 或完整 DB URL。
4. 離線授權客戶只提供 License tier／state／到期／寬限資訊；不必開放外網授權連線。
5. Webhook 問題附 `GET /api/v1/webhooks/deliveries` 的狀態、attempt count 與錯誤摘要；**診斷回應中 `webhook.failure_rate=null` 唔係零失敗**。企業診斷已按**已完成**嘅 Webhook 嘗試計算 failure rate（未有完成嘗試時回 `null`）；outbox 本身冇 `failed` 狀態，其 `failed=null` 同樣不可當 `0`。
6. 插件上線前先讀 [插件快速上手的安全限制](plugin-quickstart.md)：核心 server 已啟動 dispatcher，D-2 權威 provisioning 亦已撤走 blanket grant 並禁止 `lt_app` 讀 `plugin_secrets`；舊 volume 必須重跑 provisioning 才會撤走既有 ACL。Webhook 仍是非同步、secret at rest 仍非應用層加密，這些運維邊界不是 SLA 可以掩蓋的產品現況。

`GET /api/v1/enterprise/backup-guide` 只回 `pg_dump` custom-format、`pg_restore --list` 與 SHA-256 **指引**，`destructive_command_executed=false`；API 不會代客執行備份、還原或破壞性指令。實際 RPO／RTO、備份保留及恢復演練頻率請填入第 2 節合約欄位。

## 4. 「官方行業插件」定義與目前供應狀態

對外只有同時符合以下條件，才可稱為「官方企業行業插件」：

- 由 `<官方發佈主體待填>` 明確署名、版本化並提供兼容矩陣；
- 在獨立、可識別的 EE 目錄或 repository 發佈，附專有授權及第三方 notices；
- 有支援範圍、升級／安全修復政策及對應有效 EE License feature；
- 不把社群、合作夥伴或客戶自行開發插件重新包裝成「官方」。

**目前 repository 冇任何官方企業行業插件**（示範插件唔算官方插件）。`official_plugins` 旗號目前 `available=true`；`enabled` 由即時 License 決定（License 未含該 feature 時為 `false`）。CE 已有標準插件框架；[Jewelry GIA 示範插件](../plugins/examples/jewelry-gia/) 是 Apache-2.0 CE 示例，用來展示 Webhook、HMAC、Scoped Token 與 Custom Fields，**不是官方企業插件，也不附商業支援承諾**。插件安裝與現行派送／安全限制請以 [插件快速上手](plugin-quickstart.md) 為準。

| 插件服務欄位 | 發佈前填寫 |
| --- | --- |
| 插件名稱／版本 | `<目前沒有可填的官方企業插件；未來逐項列出>` |
| 行業及功能邊界 | `<明確不包含的核心改造／業務承諾>` |
| 兼容版本 | `<Core API、event schema、資料庫 migration>` |
| 授權及費用 | `<另簽 EE／插件條款；不得引用 Apache-2.0 取代>` |
| 支援與升級 | `<維護者、支援窗口、EOL／安全修復政策>` |

## 5. CE vs EE 能力對照

下表是目前邊界摘要；Cargo feature、實作接線與限制以 [lt-enterprise README](../crates/lt-enterprise/README.md) 為完整真相源。

| 能力 | CE（Apache-2.0，預設） | EE／商業邊界 |
| --- | --- | --- |
| POS、倉存、會計、歷史資料查詢 | 可用；License 無效或過期不鎖死核心業務。 | 不因 EE 到期而停用。 |
| 標準插件框架、自訂 Webhook 接收端 | CE 能力；使用方法及目前限制見插件指南。 | 官方企業插件另屬 EE，但目前沒有供應。 |
| 離線 Ed25519 License | CE fallback，無 License 仍啟動。 | EE build 可本地驗證及即時匯入，不需外連授權伺服器。 |
| Audit Log | CE hook 為 no-op。 | 有效 EE 下提供**九類**已接事件（含會計過帳與插件生命週期：註冊／Token 建立／Token 撤銷）、查詢、CSV／JSON 匯出及 append-only 防線。 |
| 去敏診斷／備份指引 | EE endpoint 回 `402 EE_LICENSE_REQUIRED`。 | `ops_diagnostics` 已接，並回報**已完成** Webhook 嘗試嘅 failure rate 與完成／失敗筆數（未有完成嘗試時為 `null`）。 |
| SSO | 有 AuthProvider 抽象與掛點。 | 只有 `sso` 授權邊界；**沒有現成 OIDC／LDAP 實作**，不可列入已交付功能。 |
| 官方企業插件 | 不包含。 | 只有 `official_plugins` 邊界；目前 `available=true`，`enabled` 由即時 License 決定。 |

CE build 不會因 route 存在就包含 EE 實作。EE License 每次查詢按當前時間重評；預設寬限期 14 日（可由合法設定調整），超過後 EE 停用並回 HTTP 402，CE 與歷史查詢繼續。License payload／簽發工具及私密部署注意事項見 [lt-enterprise README 的離線授權說明](../crates/lt-enterprise/README.md)。

## 6. 授權、續約與運維 API 入口

| 用途 | 方法與端點 | 權限／狀態 |
| --- | --- | --- |
| 查目前授權與續約提醒 | `GET /api/v1/enterprise/status` | `ops:read`；回 tier、state、到期、寬限及 `renewal_required`。 |
| 查功能旗標與實際可用性 | `GET /api/v1/enterprise/features` | `ops:read`；官方插件旗標 `available=true`，`enabled` 由即時 License 決定。 |
| 匯入／續約離線 License | `POST /api/v1/enterprise/license` | `identity:manage`＋EE build；有效簽名即時替換、不需重啟；無效／篡改回 422 並 fail-closed 至 CE。 |
| 去敏診斷 | `GET /api/v1/enterprise/diagnostics` | `ops:read`＋有效 EE；不回秘密。 |
| 安全備份指引 | `GET /api/v1/enterprise/backup-guide` | `ops:read`＋有效 EE；只回指引。 |
| Audit 查詢 | `GET /api/v1/enterprise/audit-logs` | `audit:read`＋有效 EE；支援時間／actor 篩選與有界分頁。 |
| Audit 匯出 | `GET /api/v1/enterprise/audit-logs/export` | `audit:export`＋有效 EE；CSV／JSON，沒有修改／刪除 API。 |

續約服務模板：`<續約通知日>` 由 `<雙方負責人>` 確認新 License 的 organization、tier、features、有效期及 public key 對應關係；先在 `<測試環境>` 驗證，再由有權管理員匯入並保存去敏 status 證據。私鑰只用於簽發工具，不進 API response、AppState Debug、工單或日誌。

## 7. 舊系統遷移服務（入口模板）

SPIKE-502 已完成 **13 表／479 個唯一欄位**的 code-only 映射、R01–R10 清洗規則、標準交付手冊及人天模型。本頁只作入口，不重複複製規則：

| 交付 | 真相源 | 商務使用方式 |
| --- | --- | --- |
| 13 表／479 欄映射與機器可讀索引 | [欄位映射報告](../reports/spike-502/01-field-mapping.md)、[mapping.json](../reports/spike-502/mapping.json) | Discovery 時以真 `SHOW CREATE TABLE` 校準，不把 model 掃描當客戶 live DDL。 |
| 髒資料、多態與行業 Custom Fields | [清洗規則](../reports/spike-502/02-cleaning-rules.md) | 在唯讀 replica profiling；逐行例外由業務簽認，不能無證據自動修數。 |
| 標準實施、Dry-Run、對帳、切換及回滾 | [遷移交付手冊](../reports/spike-502/03-migration-handbook.md) | 以「主檔＋Custom Fields＋批准的期初快照」作標準邊界；歷史逐筆需求另做 fit-gap。 |
| 人天、單價假設與排除項 | [人天／報價模型](../reports/spike-502/04-effort-estimate.md) | 先付費 Discovery，再按真變數計算；模型數字不是現行報價或市場實績。 |
| 證據與限制 | [evidence-and-limits](../reports/spike-502/05-evidence-and-limits.md) | 原研究沒有 live MySQL，SQL 未對真 DB 執行；對外方案須重新核實當時部署版本。 |

服務欄位：`<客戶舊版／DDL 基線>`、`<in-scope 表及資料量>`、`<Custom Fields 數>`、`<髒資料及多態量>`、`<rehearsal 次數>`、`<RPO／RTO>`、`<驗收對帳表>`、`<報價與變更單>`。歷史訂單、lot／效期、CMS、支付整合及行業交易引擎不能未經評估就承諾「整個舊 ERP 完整遷移」；如現行新版本已有相關模組，也仍須另做映射與驗收設計。

## 8. 企業部署選項

| 選項 | 適用場景與入口 | 企業待填／必查事項 |
| --- | --- | --- |
| Docker Compose 自託管 | 單組織、自管 PostgreSQL／API／Web；依 [5 分鐘自託管指南](self-host-5min.md)。首次 build 時間與之後啟動時間不同。 | `<主機、網絡、備份、監控、更新責任>`；least-privilege runtime role 是 opt-in，D-2 已提供逐表／逐欄白名單，舊 volume 須重跑 provisioning 撤走既有 blanket ACL。 |
| AWS CDK `stage=prod` | ECS Fargate、私有 RDS、HTTPS ALB、Secrets Manager 與 CloudWatch；依 [AWS CDK 部署指南](aws-cdk-deploy.md) 及 [DEPLOY.md](../infra/aws-cdk/DEPLOY.md)。 | `prod` 預設雙 tasks、RDS Multi-AZ／encryption／7 日 backups、deletion protection 與 RETAIN；映像用 immutable digest。真 AWS 部署須由 operator 驗證，synth 不等同 live deploy。 |
| 離線／私網 EE | EE build＋本地 License 驗證；設定與秘密邊界見 [lt-enterprise README](../crates/lt-enterprise/README.md)。 | `<public key／License 交付、寬限、審計 HMAC secret、trusted proxy>`；不需要外網授權伺服器。 |

AWS 架構、安全基線及 stage presets 見 [infra/aws-cdk/README.md](../infra/aws-cdk/README.md)；部署腳本與修復紀錄屬操作證據，不是額外 SLA。無論哪種部署，支援範圍都須把 Core、官方／第三方插件、客戶客製與雲端帳戶責任分開列明。

## 9. 對外發佈檢查

- [ ] 所有 `<尖括號>` 已填寫並由商務／法務／技術簽核；沒有虛構 SLA、聯絡方式或價格。
- [ ] 沒有把 CE 示範插件稱為官方企業插件，也沒有把 SSO／官方插件邊界稱為已交付功能。
- [ ] 已如實說明插件 dispatcher 已接入、D-2 secret 權限硬化與舊 volume 重跑要求，以及診斷 `null` 限制；後續修復亦要更新而非靜默刪除歷史證據。
- [ ] 遷移範圍以真 DDL、live profiling 與對帳驗收為準，沒有承諾完整歷史遷移。
- [ ] 安全通報連到 [SECURITY.md](../SECURITY.md)；授權條款與 [LICENSE](../LICENSE) 的 CE／EE 邊界一致。
