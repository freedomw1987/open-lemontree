# M08 Open Core：CE／EE 邊界、離線授權與企業支援接入

本文件是 M00-US-008 的邊界與企業支援 SLA 接入清單。TECH-402b 可引用本文件；不需要讀取 `docs/**` 才能理解交付內容。

## 1. 物理與邏輯隔離

| 層面 | CE（Apache-2.0，預設） | EE 擴展 |
| --- | --- | --- |
| 程式碼 | `src/{lib,features,license,audit}.rs` 的介面、`CeLicenseValidator`、`CeAsyncAuditHook` | `src/ee/**`、簽發工具 `src/bin/lt-license-issue.rs` |
| Cargo | `default = []`；不啟用本 crate 可選的 Ed25519／base64／rand_core，亦不編譯 `src/ee/**`（其他基礎依賴可能帶同名 transitive package） | 明確 `lt-enterprise --features ee`；`lt-api --features ee` 只轉發 `lt-enterprise/ee` |
| 業務依賴 | `lt-enterprise` 只依賴 `lt-core` 與基礎 library，**不依賴 `lt-api`** | `lt-api` 依賴介面；沒有反向／循環依賴 |
| 啟動 | 無 License、無公鑰、無效公鑰、無效 License 均照常進入 CE | `EnterpriseRuntime::from_env` 驗證後即時驅動旗標；失敗不中止啟動 |
| 降級 | POS、倉存、會計、歷史查詢不受影響 | 每次 `status/tier/require/is_feature_enabled` 都按當前時間重評；超過寬限期立即停用 EE（無背景延遲），`EE_LICENSE_REQUIRED` HTTP 402，API Audit Hook 立即停寫；會計強制過帳審計仍保留 |

驗證：`cargo tree -e features -p lt-enterprise`（CE 不含 `ed25519-dalek`），`cargo tree -e features -p lt-enterprise --features ee`（EE 才包含），`cargo tree -p lt-enterprise` 無 `lt-api`。

## 2. 功能旗標清單與可用性

| `EnterpriseFeature`／payload key | 邊界 | 目前可用性 |
| --- | --- | --- |
| `OfflineLicense`／`offline_license` | 離線簽發、驗證、即時匯入 | 已接（EE build） |
| `AuditLog`／`audit_log` | 敏感事件、會計過帳、插件生命週期、查詢與匯出 | 已接；見第 4 節 |
| `OpsDiagnostics`／`ops_diagnostics` | 去敏診斷、備份指引 | 已接；含 M07 Webhook 真實嘗試失敗率 |
| `SsoProvider`／`sso` | SSO 授權旗標與既有 `AuthProvider` 掛點 | 只有邊界；沒有假稱已有 OIDC／LDAP 實作 |
| `OfficialPlugins`／`official_plugins` | 官方行業插件屬 EE 能力 | M07 框架已接入；`available=true`，`enabled` 由即時 License 決定 |

CE build 的 EE endpoint 回 `402 EE_LICENSE_REQUIRED`；不會因 route 存在而把 EE 實作編進 CE。

## 3. Ed25519 離線 License

Payload JSON `version=1`，包含 `tier`、`features[]`、`organization`、`issued_at`、`expires_at`、`license_id`。簽名對原始 payload bytes 做 Ed25519；傳輸格式是 `base64(JSON { payload: base64(payload), signature: base64(signature) })`。

- `LT_EE_LICENSE_PUBLIC_KEY`：base64 或 hex 的 32-byte public key。
- `LT_EE_LICENSE` 或 `LT_EE_LICENSE_FILE`：base64 License；與 AWS CDK 既有 `LT_EE_LICENSE` Secret 名一致。
- `LT_EE_LICENSE_GRACE_DAYS`：預設 14，合法範圍 0–3650。
- `LT_AUDIT_HMAC_SECRET`：至少 32 字元，只由 migration owner 設入 definer-only `audit_context_secrets`；不得由 runtime 讀寫，亦不進 response／log。
- `LT_TRUSTED_PROXY_IPS`：可選、逗號分隔；只有真實 peer 在清單內才採信 `X-Forwarded-For`，否則一律使用 `ConnectInfo<SocketAddr>` 真實 peer。
- 私鑰只用於簽發工具的 `LT_EE_LICENSE_PRIVATE_KEY`，永不進 API response、AppState Debug 或日誌。
- 驗證為純 CPU／本地檔案工作；沒有授權伺服器、HTTP client 或外網呼叫。

簽發（只用測試私鑰）：

```sh
export LT_EE_LICENSE_PRIVATE_KEY='<base64 32-byte Ed25519 seed>'
cargo run -p lt-enterprise --features ee --bin lt-license-issue -- \
  --organization 'Offline Customer' --days 365
```

輸出包含 `license`、`public_key`、實際 `payload`。測試不是硬編碼「已驗證」：`license_ee.rs` 會執行真 binary，再將輸出交給 verifier；另有篡改、過期前／後 1 秒與超寬限測試。

有效 License 可透過 `POST /api/v1/enterprise/license` 即時替換，**不需重啟**。格式錯、簽名錯或篡改回 422 並標記 CE/invalid；啟動時遇到同類輸入只記 warning 並繼續 CE。已驗證 payload 不只快取於安裝時狀態：每次查詢都以當前時間重評，實測可注入時鐘證明 active → grace → expired 於同一 process 立即生效。

## 4. Audit Log：已接事件與寫入通道

**CE 限制（必須保留）**：`CeAsyncAuditHook` 是 no-op；identity 及其他 API 寫入審計只在 **EE build＋有效 Audit Log License** 下成立，不能宣稱「CE 所有寫入全有審計」。唯一例外是既有會計 `journal_entries` deferred constraint trigger：它由 DB 內部通道寫 `accounting.journal.posted`，不依賴 EE License。CE／License 過期後，API hook 立即停寫。

已接（成功操作才寫入；含 actor、email、UTC 時間、來源 IP、entity、before／after、request ID）：

| 事件 action | 接線點 |
| --- | --- |
| `auth.login`／`auth.refreshed` | 本機或 AuthProvider 登入／Refresh Token 輪換成功；token／hash 永不進 snapshot |
| `identity.role.created`／`updated`／`deleted` | 角色建立、權限矩陣更新、硬刪除；全部與業務同一 transaction |
| `identity.employee.created`／`updated`／`deleted` | 員工建立、角色／Scope／密碼旗標更新、停用；snapshot 不含密碼或 hash |
| `identity.store.created`／`updated`／`deleted` | 門店建立、更新、停用；全部與業務同一 transaction |
| `identity.warehouse.created`／`updated`／`deleted` | 倉庫建立、更新、停用；全部與業務同一 transaction |
| `catalog.product.created`／`updated`／`deleted`／`price_changed` | 商品主檔與 Plugin Custom Fields Patch；價格改變另保留舊事件 |
| `catalog.client.created`／`updated`／`deleted` | 客戶主檔與 Plugin Custom Fields Patch |
| `catalog.custom_field.created`／`updated`／`deleted` | Custom Field Schema 主檔 |
| `inventory.receipt.created`／`issue.created` | 入庫／出庫不可變流水 |
| `inventory.transfer.created`／`completed`／`cancelled` | 調貨草稿、完成、取消；Scope 與寫入同 tx／row lock |
| `inventory.stock_take.created`／`submitted`／`approved`／`cancelled` | 盤點全狀態機及差異調整 |
| `pos.checkout.completed`、`pos.order.created`／`completed`／`cancelled`、`pos.return.completed` | POS 直接結帳、pending 開單／完成／取消、退貨 |
| `purchasing.supplier.created`／`updated`／`deleted` | 供應商主檔；硬刪保留刪除前 snapshot |
| `purchase.received`／`purchase.returned` | 採購收貨與退貨 |
| `accounting.account.created`／`updated`／`deleted` | 會計科目主檔 |
| `accounting.journal.posted` | 任何新增會計分錄；entity=`journal_entry`，與分錄同一交易綁定；不是死 allowlist 條目 |
| `plugins.plugin.registered`／`updated`／`deleted` | M07 插件註冊、更新、停用 |
| `plugins.token.created`／`revoked` | M07 Scoped Token 建立／撤銷；snapshot 不含 credential 或 hash |
| `plugins.delivery.resent` | 單筆及批次死信重送；每筆 delivery 一條事件，移除 signature |
| `catalog.import.completed`／`catalog.export.completed` | 原子匯入與分頁匯出；Outbox 與 Audit 同 tx |
| `setup.initialized` | 首次組織／管理員／門店／倉庫初始化；不含密碼或 hash |
| `enterprise.license.imported` | License 匯入成功狀態；不含 License 原文 |

API 寫入使用 `AsyncAuditHook::record_in_transaction`／`AuditEvent` 與 HMAC 簽證，業務、Outbox 與 Audit 同一 transaction；審計失敗會令整體 rollback。Plugin 不回寫 API Key、Token、hash 或 HMAC Secret。會計過帳由 deferred constraint trigger 呼叫 DB 內部函式：外層 POS／採購交易若 rollback，審計也一齊 rollback；同 key 冪等重放不重複新增。

`audit_logs` 的外部寫入只能經 `append_audit_log(jsonb)` SECURITY DEFINER 函式；會計過帳另由 definer-only `append_journal_post_audit(uuid)` DB 內部通道寫入，runtime 無 EXECUTE；觸發器對 owner、runtime 的 direct INSERT、UPDATE、DELETE、TRUNCATE 都 `RAISE EXCEPTION`，不接受 client GUC。函式另驗 action allowlist、active actor 屬組織、actor_email、entity 歸屬與 HMAC attestation；attestation 由 server 對 actor/action/entity/peer IP 簽證，runtime 無法冭造。CE／過期 License 的 API Audit Hook 是零寫入 No-op；會計強制過帳審計不依賴 EE 授權。查詢支援 `from`、`to`、`actor_id` 與上限分頁；匯出支援 CSV／JSON，沒有 update／delete API。

## 5. 去敏診斷、備份與企業 SLA 接入清單

`GET /api/v1/enterprise/diagnostics`（`ops:read`＋有效 EE）回：

- 系統版本、License tier／state／到期／寬限。
- DB 健康、七組 migration version、目前資料庫連線數。
- Outbox 真實 `pending`（`published_at is null`）。
- `failed=null`：目前 outbox 沒有 failed 狀態，**不以假 0 冒充**。
- `webhook.failure_rate` 只計算**已完成**的 `webhook_delivery_attempts`：失敗（非 2xx 或無 HTTP status）／完成總數，固定六位小數字串；未有完成嘗試時是 `null`，不冒充零失敗。`status` 同時回報完成與失敗筆數。
- 不回 DB 密碼、JWT Secret、API Key、HMAC Secret、完整連線字串；測試以可識別 secret 掃 response 與 AppState Debug，零命中。

`GET /api/v1/enterprise/backup-guide` 只回 `pg_dump` custom-format、`pg_restore --list` 與 SHA-256 指引，`destructive_command_executed=false`；API 不執行任何備份或破壞性指令。SLA 支援受理時應收集：

1. 去敏診斷 JSON、部署版本與最近 migration version。
2. 時間範圍、request ID、相關 Audit actor／entity（不要提交密碼、私鑰、JWT、完整 DB URL）。
3. 最近備份的 manifest、SHA-256、恢復演練結果；核心雙帳本與 Audit row count 對帳。
4. 私網客戶只需提供 License 狀態與到期資訊，不需要開放外網授權連線。
5. Webhook／插件診斷可附上上述失敗率與筆數；`null` 只代表尚無已完成嘗試，不代表零失敗。

## 6. M08-2 migration grant vs provisioning 對照

`docker/runtime-role-grants.sql` 已逐項覆蓋本 worktree 實際存在的 runtime 函式：

| Module | 函式簽名 |
| --- | --- |
| M05 | `append_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid)`（高階分派；低階 `append_journal_low_level` 不授予 runtime）；`reverse_journal(uuid,uuid,uuid,text,text)` |
| M04 | `append_stock_ledger(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb)`；`set_stock_transfer_status(uuid,text)`；`set_stock_take_status(uuid,text)` |
| M06 | `pos_insert_order(jsonb,jsonb,jsonb)`；`pos_set_sale_line_cogs(uuid,numeric,jsonb)`；`pos_complete_sales_order(uuid,uuid)`；`post_pos_sale_journal(...)`；`post_pos_return_journal(...)`；`pos_cancel_sales_order(uuid)`；`pos_insert_sales_return(jsonb)`；`pos_insert_sales_return_line(jsonb)`；`pos_restore_sale_line_quantity(uuid,numeric)`；`pos_set_return_journal(uuid,uuid)`；`pos_update_order_refunded(uuid,text,numeric)` |
| M08 | `append_audit_log(jsonb)` |

整合測試會套用真 provisioning SQL，逐項 `has_function_privilege(...,'EXECUTE')`，再以 runtime 身份完成合法 controlled write 並驗證 direct table insert 仍被拒。

M07 `lt-plugins` 與 M09 `lt-purchasing` 已合入基線；其 runtime grants 由各自所有者及 D-2 測試維護，本 M08 修正不改寫它們的函式或 provisioning。

## 7. POS 資金綁定與其他分錄來源治理

`lt-pos/migrations/0004_pos_funds_binding.sql` 在 pending→completed 時驗證：

- `cash→1001`、`bank→1002`、`credit→1101`；payment account 必須與 method 一致。
- 預期資金科目借方等於 total，其他資金科目借方必須為 0。
- credit 的 `1101` party 必須等於 payment client（或 order client fallback）。

`0005_documented_posting_and_fifo_shape.sql` 再把 POS 過帳收窄：POS 必項經 `post_pos_sale_journal`／`post_pos_return_journal` 驗文件及資金；低階 `append_journal_low_level` 不授予 runtime。不合法 POS 單據與資金綁定會被拒絕，但這項證明只適用 POS 來源，不再延伸成「所有 source_type 都有真實外部單據」的絕對陳述。

`lt-accounting/0005_governed_posting_audit.sql` 對其他來源的實際約束如下：

- `pos_sale`／`pos_return`／`purchase_receipt`／`purchase_return` 繼續走各自單據受控函式。
- `manual`／`opening`／`plugin` 必須有非空白 `memo`、有效 org／actor 與冪等鍵；`plugin` 還必須有 source document ID。`1101`／`2001` AR/AP 繼續執行 M05 party 規則；合法 manual AR/AP 亦屬核心路徑，本輪不一刀切禁止。
- 這三類仍可過帳到其他科目（例如 `1001`／`4001`），但每筆新增分錄都強制留 `accounting.journal.posted` 審計。**memo 與審計不等同真實外部單據證明**；如果業務要求所有非單據來源也強制審批或附件，需另行擴展會計模型，不在本輪假稱已完成。

`pos_set_sale_line_cogs` 另驗 allocation 必項欄位、FIFO layer 成本與時間；舊壞資料讀取時以空拆解回應，不會拖死全組織訂單列表。

測試先證明 cash／bank／credit 正路各 201，再以 `SET SESSION AUTHORIZATION lt_app` 配齊合法 FIFO／COGS，唯獨把現金單記成 `1101`；真 DB 錯誤為 `POS funding debit must use only payment account 1001`，單據保持 pending，分錄零殘留。第三輪另證明三類空白 memo 都是 HTTP 422、runtime 無單據 `1101`／`4001` 在 memo＋actor＋idempotency＋party 齊備時可過帳且必有 Audit row，以及 scoped plugin 合法過帳與每筆分錄的 Audit row 一一對照。
