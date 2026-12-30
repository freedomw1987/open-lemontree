# M00-US-008 交付與實測證據

## 0. 結論與範圍

已完成 M08 CE／EE Cargo feature 邊界、Ed25519 離線 License、即時匯入與寬限降級、append-only Audit Log、去敏診斷／備份指引、`/w/enterprise`，以及 M08-1 資金綁定、M08-2 runtime grants 對照。

本 base 沒有 M07／M09：**插件註冊 Audit 未接、Webhook 失敗率未接**；回應及 `crates/lt-enterprise/README.md` 均明確標示，沒有假 0。M07 `*_plugin*`／`*_webhook*`、M09 `*_purchas*` grants 留待對應 crate 合入後補，沒有猜函式名。

## 1. Gate 1–3 與全量回歸

- Gate 1 紅：`reports/M00-US-008-gate1-red-license.log`（`lt-enterprise` 無 `ee` feature）；`gate1-red-ce.log`（enterprise features 實得 404）；`gate1-red-frontend.log`（`enterprise.ts` 不存在）。
- Gate 1 綠：License `3 passed`、CE `1 passed`、前端 `15 passed / 0 failed`。
- Gate 2 最終：`cargo fmt --all --check` exit **0**；`cargo clippy --workspace --all-targets -- -D warnings` exit **0**；`cargo clippy -p lt-api --all-targets --features ee -- -D warnings` exit **0**；前端 typecheck／oxlint 均 exit **0**。
- Gate 3：POS `m00_us_005a` **20/20**、import `m00_us_006` **18/18**、M04 `m00_us_004` **18/18**，無既有測試下跌。全量 `cargo test --workspace` 額度共用 2 次：第一次因自新增 405 description 漂移停止；第二次 `--no-fail-fast` 跑完，**191 passed / 1 failed**，唯一失敗係 checked-in OpenAPI 尚未重生。重生後 `m00_us_004` 18/18 單獨重跑全綠，因此最終 default workspace 有效結果 **192/192**（baseline 188＋CE 1＋hardening 3）。沒有進行第三次全量。
- `cargo test -p lt-api --features ee --test m00_us_008`：**5 passed / 0 failed**；`cargo test -p lt-enterprise --features ee`：enterprise 3＋license **3 passed**，全部全綠。
- 前端 `npm run build`：31 modules，exit 0。

## 2. AC／DoD 對照

| 條目 | 結果與直接證據 |
| --- | --- |
| AC-1 CE／EE flag 與即時授權 | CE 下 catalog／inventory／accounting 三模組 200；EE export／diagnostics 402 `EE_LICENSE_REQUIRED`；同一 Router 匯入真簽 License 後即時 200，無需重啟；篡改回 422 且 CE 正常。`m00_us_008_ce.rs`、`m08_ac1_*` |
| AC-2 append-only Audit | 已接 5 類：`auth.login`、`identity.role.updated`、`catalog.product.price_changed`、`inventory.stock_take.approved`、`pos.return.completed`。**未接：插件註冊（M07）**。actor／時間／IP／entity／before-after 落 DB；actor/time filter、分頁上限、CSV 匯出全過。API 無改刪；owner direct INSERT／UPDATE／DELETE／TRUNCATE 全 ERROR；CE／過期 License 零 row。 |
| AC-3 去敏診斷與備份 | `ops:read` 正路 200，缺權限 403；pending 真值 3，migration versions、connections 實值；failed／webhook 明示未接。敏感字串掃描 `ZERO_HITS`。備份含 `pg_dump`、`pg_restore --list`、SHA-256，`destructive_command_executed=false`。 |
| AC-4 過期優雅降級 | 超寬限 License 下 POS checkout 201、refund 201、stock／accounting／orders history 200、EE 402、Audit 0；前端 `renewalMessage` 顯示續約且 CE 照常。真 `lt-server --features ee` 以無效 key＋tampered License 啟動仍 `/health 200`。 |
| DoD-1 物理／邏輯隔離 | `default=[]`、`ee=[dep:base64,dep:ed25519-dalek,dep:rand_core]`、`src/ee/**` cfg；CE tree 無 `ed25519-dalek`，`lt-enterprise` dependency tree 無 `lt-api`。 |
| DoD-2 Ed25519 離線 | 真 binary 簽發後 verifier Active；篡改 `license signature verification failed`；過期前 1 秒 Active、後 1 秒 Grace、超寬限 Expired；local listener `M08_OFFLINE_NETWORK_CONNECTIONS=0`。 |
| DoD-3 Audit table＋整合測試 | migration 新檔，DB trigger＋單一 SECURITY DEFINER 通道；action allowlist、active actor 屬 org、actor_email 對帳、entity 歸屬檢查；偽造 action/email 亦真 ERROR。查詢／匯出整合測試全過。 |
| DoD-4 去敏測試 | `M08_DIAGNOSTIC` 實際 JSON＋`M08_SENSITIVE_SCAN=ZERO_HITS`；AppState Debug 只有 `<redacted>`。 |
| DoD-5 邊界與 SLA 文件 | `crates/lt-enterprise/README.md` 含 CE/EE 邊界、旗標、已接／未接事件、SLA 收集清單、15 條 grants 對照及 M07/M09 未覆蓋。 |

## 3. 關鍵實際輸出

### 3.1 License

`reports/M00-US-008-license-evidence.log`：

```text
M08_ISSUER_OUTPUT={"license":"eyJwYXlsb2Fk...","payload":{"expires_at":"2027-01-27T15:49:32.311879Z","features":["offline_license","audit_log","ops_diagnostics","sso","official_plugins"],"organization":"Binary Signed Org","tier":"EE","version":1},...}
M08_VERIFY_STATUS=LicenseStatus { tier: Ee, state: Active, organization: Some("Binary Signed Org"), ... }
M08_TAMPER=ERROR:license signature verification failed; EXPIRED_STATE=Expired
M08_OFFLINE_NETWORK_CONNECTIONS=0
test result: ok. 3 passed; 0 failed
```

### 3.2 Audit SELECT／篩選／匯出／DB 錯誤

`reports/M00-US-008-audit-evidence.log`、`hardening-evidence.log`：

```text
M08_AUDIT_SELECT_ACTIONS=["auth.login", "identity.role.updated", "catalog.product.price_changed", "inventory.stock_take.approved", "pos.return.completed"]
M08_AUDIT_SELECT_ACTOR_IP_SNAPSHOTS=[(Some(<actor uuid>), "203.0.113.8", Object <before>, Object <after>, <request id>), ...]
M08_AUDIT_FILTER_PAGE={"items":[...],"page":1,"page_size":1,"total":5,"total_pages":5}
M08_AUDIT_EXPORT_CONTENT_TYPE=text/csv; charset=utf-8 ROWS=5
M08_AUDIT_DB UPDATE=ERROR:... audit_logs are append-only; UPDATE and DELETE are forbidden
M08_AUDIT_DB DELETE=ERROR:... audit_logs are append-only; UPDATE and DELETE are forbidden
M08_AUDIT_CONTROLLED_CHANNEL forged_action=ERROR:... unsupported audit action: forged.action
M08_AUDIT_CONTROLLED_CHANNEL forged_email=ERROR:... audit actor_email does not match actor_id
M08_AUDIT_OWNER INSERT=ERROR:... direct audit log writes are forbidden; use append_audit_log(jsonb)
M08_AUDIT_OWNER TRUNCATE=ERROR:... audit_logs are append-only; TRUNCATE is forbidden
```

### 3.3 去敏診斷

`reports/M00-US-008-diagnostic-evidence.log`：

```text
M08_DIAGNOSTIC={"database":{"connections":16,"migration_versions":{"accounting":3,"catalog":1,"enterprise":1,"foundation":1,"identity":1,"inventory":5,"pos":4},"status":"ok"},"outbox":{"failed":null,"pending":3},"webhook":{"failure_rate":null,"status":"未接入（M07 未落地）"},"system_version":"0.1.0",...}
M08_SENSITIVE_SCAN=ZERO_HITS
```

測試秘密包括 `JWT_SECRET_NEVER_LEAK_*`、DB password／API key／HMAC secret 標記與 `postgres://lemon:`；response、backup guide、Debug 均零命中。

### 3.4 降級與真啟動

```text
M08_EXPIRED pos_checkout=201 pos_refund=201 history=200 EE=402 audit_rows=0
WARN lt_enterprise::ee::runtime: EE License 無效，按 CE 模式繼續啟動
INFO lt_server: Open LemonTree API 已就緒（/health） addr=127.0.0.1:18088
{"status":"ok","version":"0.1.0","database":{"status":"ok","latency_ms":3,"applied_migrations":1}}
```

見 `M00-US-008-expired-evidence.log`、`M00-US-008-startup-invalid-ee.log`、`M00-US-008-startup-invalid-health.json`。

## 4. M08-1／M08-2

```text
M08_1_RUNTIME_FORGED_CASH_AS_AR=ERROR:error returned from database: POS funding debit must use only payment account 1001 for total 200.0000; normal cash/bank/credit=201
M08_2 runtime_controlled_write=OK direct_table_insert=ERROR:error returned from database: direct POS order writes are forbidden; use SECURITY DEFINER POS functions
```

M08-2 共 15 條函式逐項輸出 `has_function_privilege(...,'EXECUTE')=true`：M05 2、M04 3、M06 9、M08 1。對照表在 `crates/lt-enterprise/README.md` §6；正路 controlled inventory write 成功，direct table insert 仍 ERROR。

## 5. OpenAPI／CE vs EE build

- `gen-openapi` repo 與 `/tmp/m08-openapi.json`：**diff 0**。
- Redocly：`Woohoo! Your API description is valid. 🎉`，exit 0。
- 新 operations 均有 `security:[{"bearerAuth":[]}]` 與正確 `x-permission`；Audit 無 PUT／DELETE 契約；CSV response 是 `text/csv`，不是 `text/plain`。
- `cargo tree -e features -p lt-enterprise`：CE grep 無 `ed25519-dalek`；EE 才有。其他基礎依賴可帶 base64/rand_core transitive，README 已精確描述，沒有把 transitive 當 EE 實作。
- `cargo tree -p lt-enterprise`：`NO_LT_API_DEPENDENCY`，零循環。

## 6. 未驗證／後續

1. 沒有真瀏覽器 Playwright E2E；前端驗證為真 helper tests（含頁面實際使用的續約函式）、typecheck、lint、production build。
2. M07 插件註冊 Audit／Webhook 失敗率、M09 grants 未接，待 crate 合入；目前 diagnostic 是 `null` 而非 0。
3. 全量測試最後一次命令曾因 OpenAPI 漂移 exit 101；修正後只對失敗 binary 重跑（遵守最多 2 次全量），所以「192/192」是全量其他 binary＋該 binary 最終綠的組合，並非第三次全量命令的單一輸出。
4. 自建 startup database 已 drop；早期失敗儀器留下的 3 個 M08 專用 schema／role 已清理，最終 `lt_m08_%` role 數 0。沒有 git add／commit／push／stash，沒有 docker compose。

## 7. 修改檔案（源碼／契約／文件）

- `Cargo.toml`、`Cargo.lock`
- `crates/lt-enterprise/Cargo.toml`、`README.md`
- `crates/lt-enterprise/migrations/0001_audit_logs.sql`
- `crates/lt-enterprise/src/{lib,features,license,audit}.rs`
- `crates/lt-enterprise/src/ee/{mod,license,audit,runtime}.rs`
- `crates/lt-enterprise/src/bin/lt-license-issue.rs`
- `crates/lt-enterprise/tests/license_ee.rs`
- `crates/lt-api/Cargo.toml`
- `crates/lt-api/src/{lib,audit,state,middleware,openapi}.rs`
- `crates/lt-api/src/bin/server.rs`
- `crates/lt-api/src/routes/{mod,enterprise,auth,identity,catalog,inventory,pos}.rs`
- `crates/lt-api/tests/common/mod.rs`
- `crates/lt-api/tests/{m00_us_008,m00_us_008_ce,m00_us_008_hardening}.rs`
- `crates/lt-identity/src/{permissions,repository}.rs`
- `crates/lt-pos/src/lib.rs`
- `crates/lt-pos/migrations/0004_pos_funds_binding.sql`
- `docker/runtime-role-grants.sql`
- `openapi/openapi.json`
- `web-admin/src/{App,api,enterprise,enterprise.test}.tsx/ts`（實際副檔名：App.tsx、api.ts、enterprise.ts、enterprise.test.ts）
- `web-admin/src/pages/{Dashboard,EnterprisePage}.tsx`
- `reports/M00-US-008-*.log`、`reports/M00-US-008-startup-invalid-health.json`、本報告

禁區比對：`docs/**`、`prototype/**`、`README.md`、`ENGINEERING.md`、根 compose、`.env*`、`guides/**`、`LICENSE` 等、infra、pos-terminal 全零差異；所有既有 migration `cmp` 相同。
