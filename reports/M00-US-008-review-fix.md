# M00-US-008 獨立 review 修正交付

## 0. 結論

已修正 HIGH-1／HIGH-2、MEDIUM-1～3、LOW-1～3，沒有改變貨流—金流模型。最終 CE workspace **195 passed / 0 failed**；`lt-api --features ee` **156 passed / 0 failed**；`lt-enterprise --features ee` **6 passed / 0 failed**；M04 18、M05 27、M06 38 全綠；前端 15/15；OpenAPI diff 0、Redocly valid、fmt／CE＋EE clippy 全綠。M09 不在本 worktree，未假稱已驗。

## 1. 逐條 finding 修正與實際輸出

### HIGH-1 — 同一 process 過期即時降級

`EeLicenseValidator` 現在保存**已驗簽 payload**，`status/tier/require/is_feature_enabled` 每次都以 `Clock::now()` 重評 `evaluate_payload_at`；沒有 install-time-only cache，沒有背景 task，**過期窗口為 0**。`SystemClock` 用於生產，`ManualClock` 用於可控測試。

新測試：`m08_review_high1_same_process_rechecks_clock_and_stops_audit`

```text
M08_HIGH1 active->grace_period(EE,audit=2)->expired(CE,402,audit=2,same process)
test result: ok. 1 passed; 0 failed
```

寬限期內仍 EE／可寫 Audit 並有續約提醒；超寬限即 CE／402／Audit 停寫，庫存查詢仍 200。

### HIGH-2 — 低階原語收窄＋文件型過帳，零殘留

新增：
- `lt-accounting/migrations/0004_high_level_runtime_posting.sql`：原低階函式改名 `append_journal_low_level` 並撤銷 runtime EXECUTE；對外 `append_journal` 成為高階分派器。manual／plugin 必須有 memo reason，plugin 另要 source document id；POS 強制走文件型函式；reversal 與既有高階路徑保持可用。
- `lt-pos/migrations/0005_documented_posting_and_fifo_shape.sql`：`post_pos_sale_journal`／`post_pos_return_journal` 驗 pending sale／return、同 org、付款方式、資金科目與 AR party，再呼叫 definer-only 低階原語。
- `docker/runtime-role-grants.sql`：保留高階 grant，明確 revoke 低階，加入兩個 POS 文件型 grant。沒有改 M05／M04 模型。

新測試：`m08_review_high2_documented_journal_forgery_is_rejected_with_zero_residue`

```text
M08_HIGH2 post_pos_sale_journal=ERROR:error returned from database: POS funding debit must use only payment account 1001 for total 200.0000
append_journal_low_level=ERROR:error returned from database: permission denied for function append_journal_low_level
residue=0/0/0
test result: ok. 1 passed; 0 failed
```

原 M08-1 測試亦新增 `forged_journals=0`。正路 M05 27／M06 38／M04 18 全綠，插件 scoped 記帳仍走高階 `append_journal`，沒有封死。

### MEDIUM-1 — Audit HMAC attestation 防偽造

`append_audit_log` 除 action allowlist、active actor 屬 org、actor_email 對帳、entity 歸屬外，還要求 server HMAC-SHA256 attestation（org／actor／action／entity／peer IP）。秘密由 migration owner 用 `configure_audit_context_secret` 設定，放在 definer-only `audit_context_secrets`，runtime 無讀寫權，亦不進 response／log。API handler 由可信 auth context 取 actor，由 ConnectInfo 取 IP，runtime 無法自行捏造有效行。

新測試：`m08_review_medium1_unattested_audit_event_is_rejected`

```text
M08_MEDIUM1 unattested_runtime_audit=ERROR:error returned from database: audit attestation missing or invalid; residue=0
test result: ok. 1 passed; 0 failed
```

既有五類 Audit 測試仍全綠，證明正路 attested 寫入有效。

### MEDIUM-2 — 真實 ConnectInfo peer IP＋trusted proxy 白名單

`lt-server` 改用 `into_make_service_with_connect_info::<SocketAddr>()`；middleware 將 peer IP 放入 request task-local。預設一律使用真 peer；只有 `LT_TRUSTED_PROXY_IPS` 明確包含 peer 時才採信 `X-Forwarded-For`。oneshot fallback 只填 unspecified，不覆寫測試／server 已有 ConnectInfo；request body 完全不用作 IP 來源。

新測試：`m08_review_medium2_connect_info_is_authoritative_and_low1_official_plugins_not_enabled`

```text
M08_MEDIUM2 source_ip=198.51.100.77; LOW1 official_plugins.enabled=false
test result: ok. 1 passed; 0 failed
```

即使 body 帶 `source_ip=6.6.6.6`、header 帶另一值，入帳仍是 ConnectInfo 的 `198.51.100.77`。

### MEDIUM-3 — FIFO shape DB 護欄＋歷史列表容錯

`pos_set_sale_line_cogs` 現在要求 `layer_id/quantity/unit_cost/cost/received_at`，逐層對帳成本、時間及 COGS 合計。`allocations()` 讀到 legacy 壞行時回空拆解並記 warning，不再令全 org 列表 500。

新測試：`m08_review_medium3_bad_fifo_shape_is_rejected_and_list_stays_available`

```text
M08_MEDIUM3 invalid_allocation=ERROR:error returned from database: fifo_allocations requires layer_id, quantity, unit_cost, cost and received_at
legacy_bad_row_list=200
test result: ok. 1 passed; 0 failed
```

### LOW-1 — Official Plugins 不再假稱 enabled

API `enabled = available && license_enabled`；M07 未接入時 `available=false/enabled=false`。前端 badge 同樣要求 `available && enabled` 才顯示「EE 已啟用」，否則顯示「M07 未接入」。

### LOW-2／LOW-3 — README 對齊真實行為

`crates/lt-enterprise/README.md` 已更新：每次重評降級、Audit attestation、peer/trusted proxy、低階原語撤權、文件型過帳零殘留、17 條 grants、FIFO shape 與讀取容錯。LOW-2 不再只講「單據 pending」；LOW-3 的過期降級承諾現在有同一 process 實測支撐。

## 2. 最終驗證

| 檢查 | 實際結果 |
| --- | --- |
| CE `cargo test --workspace --no-fail-fast` | **195 passed / 0 failed**，50 binaries，exit 0 |
| EE `cargo test -p lt-api --features ee --no-fail-fast` | **156 passed / 0 failed**，23 binaries，exit 0 |
| `cargo test -p lt-enterprise --features ee` | enterprise 3＋license 3＝**6/6**，exit 0 |
| M04／M05／M06 | **18/18、27/27、38/38** |
| fmt／clippy | `cargo fmt --all --check` 0；CE clippy `-D warnings` 0；EE clippy `-D warnings` 0 |
| 前端 | typecheck 0、oxlint 0、**15/15**、build 31 modules exit 0 |
| OpenAPI | generator 與 `/tmp/m08-review-openapi.json` **diff 0**；Redocly `Woohoo! Your API description is valid. 🎉` |
| 真 server | 無效 public key＋tampered License＋HMAC 配置下仍 `/health 200`，正常 graceful shutdown |
| 禁區 | docs/prototype/README/ENGINEERING/compose/.env/guides/pos-terminal/infra/.github 全零差異；既有 migration `cmp` 全相同；docker 只有 `runtime-role-grants.sql` |

證據檔：
- `M00-US-008-review-fix-high1.log`
- `M00-US-008-review-fix-db.log`
- `M00-US-008-review-fix-medium2.log`
- `M00-US-008-review-fix-workspace-ce.log`
- `M00-US-008-review-fix-ltapi-ee.log`
- `M00-US-008-review-fix-enterprise-ee.log`
- `M00-US-008-review-fix-m04.log`、`m05*.log`、`m06.log`
- `M00-US-008-review-fix-clippy-{ce,ee}.log`、`fmt.log`
- `M00-US-008-review-fix-openapi-diff.log`（0 bytes）、`redocly.log`
- `M00-US-008-review-fix-startup.log`、`startup-health.json`

## 3. 既有／其他 story 測試檔改動對帳

只有以下 shared／M08 自有測試改動；**M04／M05／M06 其他 story 測試檔一個字都沒有改**：

1. `crates/lt-api/tests/common/mod.rs`：加 `lt_enterprise::migrate`、owner-only attestation secret 設定；JSON parse panic 附加實際 body，方便證明 middleware extractor 問題，沒有改任何既有斷言。
2. `crates/lt-api/tests/m00_us_008.rs`（M08 自有）：新增 HIGH-1／MEDIUM-2／LOW-1 probes；測試 request 注入真 ConnectInfo，並把 source IP 預期由可偽造 header 改為真 peer。
3. `crates/lt-api/tests/m00_us_008_hardening.rs`（M08 自有）：新增 HIGH-2／MEDIUM-1／3 probes；原 M08-1 改成斷言高階 append 在過帳前即拒絕且 journal=0；合法 allocation 補齊 `cost/received_at`，是配合新 shape 而非放寬斷言；M08-2 expected grants 加兩個文件型函式。

## 4. 剩餘風險／未驗證

- M09 不在 base，未驗其測試；`purchase_receipt/purchase_return` 型別在高階總入口保留，但 M09 落地時仍應新增自己的文件型 posting validator，不能視為本次已驗採購安全。
- M07 插件註冊 Audit 仍未接；落地時應使用 `AsyncAuditHook`＋attestation，不應直接呼叫 `append_audit_log`。
- 未做真瀏覽器 Playwright；前端驗證為 15 個實際 helper tests、typecheck、lint、build。
- 早期 `ConnectInfo` extractor 實驗曾令 M02 回應非 JSON，已改為 request extensions 手動讀取並重跑 M02 9/9＋CE／EE 全量；沒有把該中間失敗當最終結果。

## 5. 本輪主要修改檔案

- `crates/lt-enterprise/src/ee/{license,runtime,audit,mod}.rs`、`src/lib.rs`、`Cargo.toml`、`migrations/0001_audit_logs.sql`、`README.md`
- `crates/lt-accounting/src/lib.rs`、`migrations/0004_high_level_runtime_posting.sql`
- `crates/lt-pos/src/{lib,repository}.rs`、`migrations/0005_documented_posting_and_fifo_shape.sql`
- `crates/lt-api/src/{app,middleware,audit}.rs`、`src/bin/server.rs`、`src/routes/enterprise.rs`
- `crates/lt-api/tests/common/mod.rs`、`tests/{m00_us_008,m00_us_008_hardening}.rs`
- `docker/runtime-role-grants.sql`
- `web-admin/src/pages/EnterprisePage.tsx`
- `openapi/openapi.json`（generator 產出）
- 上述 `reports/M00-US-008-review-fix-*` 證據檔與本報告
