# TECH-402b / M00-US-007-fix3 — 獨立審查報告

> **審查者**：獨立 reviewer worker（**未參與實作**；由 Orca coordinator 派發）
> **審查日期**：2026-12-29
> **審查工作區**：`/Users/apple/orca/workspaces/open-lemontree/review-tech-402b`（git worktree，branch `freedomw1987/review-tech-402b`）
> **審查對象**：
> - **交付 A（文件）**：`guides/plugin-quickstart.md`（新，373 行）、`guides/enterprise-support.md`（新，139 行）、`guides/README.md`（更新，19 行）
> - **交付 B（程式）**：`crates/lt-api/src/dispatcher.rs`（新，159 行）、`crates/lt-api/src/bin/server.rs`（接線）、`crates/lt-plugins/src/dispatcher.rs`（新增 `spawn_worker_with_shutdown`）、`crates/lt-api/tests/m00_us_007_dispatcher_startup.rs`（新，235 行）
>
> **本報告所有數字均為 reviewer 自己重跑所得**，作者報告（`reports/TECH-402b-verification-report.md`、`reports/M00-US-007-fix3-*.md`）只用來核對「聲稱」與「實測」是否一致，**不作為證據**。
>
> **本人未修改任何受禁區檔案**（`guides/**`／`crates/**`／`docs/**`／`README.md`／`plugins/**`／`docker/**`），未 `git add`／`commit`／`push`／`stash`，未刪檔，未跑根 `docker compose`。本輪唯一寫入 repo 的檔案就是本報告。

---

## 0. 結論（先講結果）

| 交付 | 判定 | 理由摘要 |
| --- | --- | --- |
| **A — 文件（plugin-quickstart / enterprise-support / guides README）** | **FAIL（窄範圍、機修可解）** | 作者的所有誠實性要求（連結 0 斷、SLA 全 placeholder、官方插件不存在之明文、`lt_app` 可讀 `plugin_secrets` 之揭露）**全部成立**；但三份指南描述的是**修復前的產品現況**，B 落地後其中 **6 處陳述已與程式事實相反**（含 `guides/README.md` 這個入口索引）。文件交付的 DoD 是「準確描述現行產品」，故判 FAIL。修法很小（見 §5.2），不需重寫。 |
| **B — 程式（dispatcher 接線）** | **PASS（就其自述 DoD 而言）** | B 自述的 4 項 DoD 我**全部在真實 shipping path 上獨立重現**：原裝 `e2e.sh` EXIT 0（`signature_verified=true`／DB `gia_status=valid`／delivery `delivered|attempt_count=1`／壞簽名 401）；新測試走真啟動路徑（**無**自呼叫 `spawn_worker`／`run_once`）；實測退避 **1023／2052／4030 ms** → `dead_letter` → 手動重送 #5 **HTTP 200**、`final delivered`、**原 `event_id` 保留**。無 fake-green、無回歸（CE 231/231、EE 186/186、fmt、clippy、OpenAPI 0 diff、Redocly valid、frontend 25/25）。 |
| **B 的『完整性聲稱』** | **FAIL** | `reports/M00-US-007-fix3-dispatcher.md` 聲稱「今次實跑未發現其他『只有測試會做』的 M07 出貨 gap」。**此聲稱被本 reviewer 推翻**（見 **H-1**：停用插件會令整個組織的 Webhook 派送永久停止）。 |
| **整體出貨建議** | **Conditional go** | B 可以合入，但**必須同時**：(a) 修 H-1（否則 plugin 停用＝全組織 Webhook 停擺）；(b) 重發 A 的 6 處過期陳述。 |

**新發現問題總表**：1 × HIGH、3 × MEDIUM、3 × LOW（§5）。**沒有**發現作者有「未跑就話跑過」的造假；所有被抽查的作者數字我都獨立重現過。

---

## 1. 審查方法與環境

### 1.1 環境

| 項目 | 值 |
| --- | --- |
| Rust toolchain | `cargo` via `/Users/apple/Sites/localhost/open-lemontree/target`（共享 `CARGO_TARGET_DIR`） |
| PostgreSQL | 既有 container `open-lemontree-postgres-1`，`lemon` 角色，**共享叢集**（多人／多 Orca session 共用） |
| Node | v22.23.1（示範插件用） |
| DB 隔離 | 每次測試自建獨立 schema（`lt_rev402b_*` / `lt_e2e_gia_*`），**測完全部 `drop ... cascade`**（§7 已核實 `pg_namespace` 內無我方殘留） |
| 憑證 | 一律由 `/Users/apple/Sites/localhost/open-lemontree/.env`（mode 600）`source` 取得，**未寫入任何 `/tmp` 檔案、未印出、未提交** |

### 1.2 我自己寫的驗證工具（全部在 `/tmp`，未入 repo）

| 檔案 | 用途 |
| --- | --- |
| `/tmp/lt-rev402b-links.py` | **自己寫**的 Markdown 相對連結 + anchor 檢查器（§2.1） |
| `/tmp/lt-rev402b-e2e/e2e.sh` | 原裝 `plugins/examples/jewelry-gia/e2e.sh` 的副本（6 處改動已於 §7.2 全數披露） |
| `/tmp/lt-rev402b-e2e/guide-steps.sh` | 逐節執行指南第 1–9 節（§2.3） |
| `/tmp/lt-rev402b-e2e/retry-receiver.mjs` + `retry-e2e.sh` | 真實 4 次 500 → dead_letter → 手動重送（§3.3） |
| `/tmp/lt-rev402b-e2e/startup-probe.sh` | 啟動行為 4 個 case（§3.4） |
| `/tmp/lt-rev402b-e2e/deactivate-probe.sh`、`blast-probe.sh` | **H-1 的重現腳本**（§5.1） |

### 1.3 指令預算使用

| 指令 | 上限 | 實際 |
| --- | --- | --- |
| `cargo test --workspace` | 2 | **2**（第 1 次因 §4.3 的叢集污染失敗；第 2 次 `--no-fail-fast` 完整跑完） |
| `cargo test -p lt-api --features ee` | 1 | **1** |
| `npm ci`（web-admin） | 1 | **1** |
| 任何指令 > 10 分鐘 | 放棄 | 無 |

---

## 2. 交付 A 驗證（文件）

### 2.1 連結與 anchor（我自己寫的檢查器，非作者工具）

```
=== guides markdown files scanned ===
   guides/README.md
   guides/aws-cdk-deploy.md
   guides/enterprise-support.md
   guides/plugin-quickstart.md
   guides/self-host-5min.md

total markdown links found      : 54
  external (skipped)            : 0
  relative path links checked   : 54
anchor references checked       : 5
BROKEN (path)                    : 0
BROKEN (anchor)                  : 0
BROKEN total                     : 0

--- NO BROKEN LINKS ---

--- per-file link counts ---
  guides/README.md: 6
  guides/aws-cdk-deploy.md: 9
  guides/enterprise-support.md: 20
  guides/plugin-quickstart.md: 13
  guides/self-host-5min.md: 6
```

**結論**：作者宣稱「54 relative links / 0 broken / 5 anchors OK」→ **完全相符（54 / 5 / 0）**。連結目標會解析到實際檔案、anchor 會比對目標檔案內文標題。

### 2.2 與 source 的一致性（scopes / events / endpoints）

我逐項把指南的敘述對回原始碼行號：

| 指南宣稱 | 核對位置 | 結果 |
| --- | --- | --- |
| 4 個 plugin scope：`catalog:read` / `catalog:custom_fields:write` / `orders:read` / `accounting:post` | `crates/lt-plugins/src/scopes.rs:6-9`（scope 字串）、`:19-31`（→ core permission 映射） | **4/4 相符** |
| 17 個事件（`client.created`…`stock.transfer.completed`） | `plugins/EVENTS.md` + `crates/lt-plugins/src/events.rs` 對照 | **17/17 相符**，順序與指南 §8 輸出逐一相同 |
| 24 個 endpoint | `crates/lt-api/src/routes/*.rs` 逐行比對 | **24/24 相符** |

實跑 `GET /api/v1/plugins/scopes`（scoped token 取得）輸出：
```
catalog:read
catalog:custom_fields:write
orders:read
accounting:post
```
與指南一致；未授權 endpoint 實測 `pos_orders_http=403`、`accounting_journals_post_http=403`，與指南所述 RBAC 邊界一致。

### 2.3 逐節執行指南（literally follow）

我用 `/tmp/lt-rev402b-e2e/guide-steps.sh` 由第 1 節跑到第 9 節。**每一步都成功執行，沒有一步失敗**；但**三處「文件記載的輸出」與實際輸出不符**：

| 節 | 文件記載 | 實測 | 判定 |
| --- | --- | --- | --- |
| §6 觸發核心事件 | `CORE_DISPATCH_BLOCKED: no verified record after 20s`（L166-171） | **收到** `{"...","signature_verified":true,"action":"verified","result":"valid","reason":"format_ok"}` | **過期**（指南 script 本身正確，是「期望輸出」錯） |
| §7 直接 POST 示範插件 | `"action":"verified"`（L247-251） | **`"action":"already_checked"`** | **過期**，見 M-2 |
| §9 dead-letter 演練 | `dead_letter_total=0` / `RESEND_NOT_RUN: no dead_letter`（L347） | 同樣輸出（因該 run 無失敗插件） | 輸出相符，但 L347 的**解釋**（「因 dispatcher 阻塞所以驗不到」）已過期 |

HMAC 驗證兩條路徑實跑結果：
```
node_signature_verified=true
python_signature_verified=true
```
Scoped token 實跑：
```
scoped_read_gia_status=valid
scoped_merge_patch_gia_status=valid
revoke_http=204
scoped_read_after_revoke_http=403
```
→ 與指南一致，**真的用真 secret 跑**（secret 沒有被印出，記錄檔只寫 `<saved; not printed>`）。

### 2.4 誠實性檢查（四項全部成立）

| 要求 | 指南位置 | 我的核實 | 判定 |
| --- | --- | --- | --- |
| blanket grant → `lt_app` 可讀 `plugin_secrets` 之揭露 | `guides/plugin-quickstart.md:370` | 原文確實點名「`lt_app` 目前可讀 `plugin_secrets`（已知高風險限制）」，並指向 `docker/runtime-role-grants.sql`；該檔 L21 確為 `grant select, insert, update, delete on all tables in schema %I to %I` 的全表 blanket grant（migration 本身只 grant 給 `lt_plugins_definer`）→ **揭露與事實一致** | ✅ 成立 |
| SLA 模板必為明確 placeholder | `guides/enterprise-support.md:24-45` | P1–P4 表格所有 SLA 欄位均為 `<待承諾>`／`<例如…>`；L45 明文「**目前沒有在上述表格填入任何真實 SLA 數字。**」 | ✅ 成立 |
| 「官方企業行業插件」必須明文說明不存在 | `guides/enterprise-support.md:69` | 「**目前 repository 沒有任何官方企業行業插件，`official_plugins` feature flag 仍為 `available=false`／`enabled=false`。**」；程式端 `crates/lt-api/src/routes/enterprise.rs` 對 `EnterpriseFeature::OfficialPlugins` 確實回 `available=false`／`enabled=false` | ✅ 成立 |
| `webhook.failure_rate=null` 不可當零失敗 | `guides/enterprise-support.md:55` | 明文「**診斷回應中的 `webhook.failure_rate=null` 不是零失敗**」；程式端 `routes/enterprise.rs` 的 diagnostics 確實回 `failure_rate: None`／`failed: None` | ✅ 成立 |

**「沒有聲稱未做過的工作」** 這一項：作者在報告裡主動揭露「原裝 `e2e.sh` 失敗」「未啟動 dispatcher」——**屬如實揭露，非造假**。我未發現任何「聲稱跑過但實際沒跑」的項目（§3 逐一重現）。

### 2.5 禁區零差異

作者用 924 檔 SHA-256 manifest 得出 `FORBIDDEN_HASH_DIFF=0`。**該 manifest 未留檔，故我無法逐位元重現其 before/after 比對**；我改以兩種獨立方式核實：

**(a) 我的 worktree vs 主工作區 全量內容比對**（`diff -rq`，排除 `target/`、`.git/`、`node_modules/`、`reports/`）：

```
Only in <main>/crates/lt-api/tests: d2_least_privilege.rs
Files crates/lt-api/tests/m00_us_008_hardening.rs            → differ
Files crates/lt-api/tests/m00_us_010_shell_provisioning.rs    → differ
Files docker/RUNTIME_ROLE.md                                 → differ
Files docker/runtime-role-grants.sql                         → differ
Files docs/orca-run.md                                       → differ
Files docs/trust-log.md                                      → differ
Only in <main>/infra/aws-cdk: cdk.context.json / cdk.out      (build artifacts)
Only in <main>/{pos-terminal,prototype/open-lemontree,web-admin}: dist   (build artifacts)
```

→ **所有差異都屬另一個併行 Orca session 的 D-2 least-privilege 工作**（它正在改 `docker/runtime-role-grants.sql`、新增 `d2_least_privilege.rs`），**與 A/B 交付無關**。`guides/**` 與 `crates/**`（含 B 新增的 `dispatcher.rs`、`server.rs`、新測試）在兩個工作區**位元組完全相同**。

**(b) `README.md`（唯一 tracked 且 modified 的檔案）**：`git diff -- README.md` 內容是 M01/M00-US-001 的 README 重寫（150 行），與 A/B 無關 → 與作者「README 改動為工作前既有」的聲稱一致。

**(c) `openapi/openapi.json`**：我從**當前 source** 重生並 diff → **0 行差異**（§4.4），即該檔與現行程式碼一致，無殘留舊版。

→ **禁區無 A/B 造成的實質差異**（唯一無法 100% 重現的是作者那 924 檔 manifest 的「before」狀態）。

---

## 3. 交付 B 驗證（程式）

### 3.1 原裝 `e2e.sh` 真實 E2E（shipping path）

在**真實 `lt-server` binary**（`target/debug/lt-server`，由我 worktree source 建出）上跑原裝 `plugins/examples/jewelry-gia/e2e.sh`：

```
TRIGGER product.updated ef26d03d-3930-40ab-9a3b-7f1d2a8e032e
valid
{"recorded_at":"2026-12-28T19:36:39.433Z","event_id":"43e773c3-...","product_id":"ef26d03d-...","certificate":"GIA-24891022","signature_verified":true,"action":"verified","result":"valid","reason":"format_ok"}

RAW DB RESULT
 ef26d03d-3930-40ab-9a3b-7f1d2a8e032e | {"gia_status": "valid", "gia_certificate": "GIA-24891022"}

DELIVERY LOG
   event_type    |  status   | attempt_count
 product.updated | delivered |             1

REPLAY/BAD SIGNATURE HTTP=401 BODY={"error":"invalid_signature_or_replay"}
E2E PASS: signature verified; scoped read/write; DB gia_status=valid; record=...
```

→ **EXIT 0**。作者宣稱的 `signature_verified=true` / `gia_status=valid` / `delivered`／`attempt_count=1` **全部獨立重現**。

### 3.2 測試真實性（是否自測自call）

`crates/lt-api/tests/m00_us_007_dispatcher_startup.rs`：

```
16:use lt_api::dispatcher::{start_dispatcher, DispatcherSettings};
158:    let worker = start_dispatcher(
171:        .expect("production startup helper must start the dispatcher");
```

- **沒有** `spawn_worker`、**沒有** `run_once`（全檔 grep 確認，L3-4 註釋亦自述）
- 走的是 `bin/server.rs:125` 用的**同一個 helper** `lt_api::dispatcher::start_dispatcher_from_env` 的底層 `start_dispatcher`
- 真實 PostgreSQL、真實 axum HTTP receiver、真實 HMAC 驗簽
- 斷言是強斷言（不是弱斷言）：`assert_eq!(status, StatusCode::CREATED)`、`assert_eq!(delivery.2, 1)`（attempt_count == 1）、`assert_eq!(records.len(), 1)`、`assert_eq!(envelope["id"], delivery.0.to_string())`、真 HMAC 驗簽 `assert!(...)`

**→ 判定：真啟動路徑，非 harness 自 call。不構成 HIGH finding。**

**我補的缺口**：該測試測的是 helper，不是 `bin/server.rs` 這個**真正的 binary**。我另外用真 `lt-server` binary 補測（§3.1／§3.3），確認 binary 層面同樣通電。

### 3.3 退避 → dead_letter → 手動重送（真實量度）

用真 `lt-server`（`LT_PLUGIN_DISPATCH_BASE_DELAY_SECONDS=1`／`MAX_DELAY=8`／`MAX_ATTEMPTS=4`）＋ 真 receiver（先回 4 次 500）：

```
attempt_no | status_code |         completed_at          | manual
          1 |         500 | 2026-12-28 19:43:58.757802+00 | f
          2 |         500 | 2026-12-28 19:43:59.779464+00 | f
          3 |         500 | 2026-12-28 19:44:01.831316+00 | f
          4 |         500 | 2026-12-28 19:44:05.860812+00 | f

ACTUAL_INTERVAL_1_TO_2_MS=1023
ACTUAL_INTERVAL_2_TO_3_MS=2052
ACTUAL_INTERVAL_3_TO_4_MS=4030
```

→ 實測間隔 **1023 / 2052 / 4030 ms**，與作者聲稱的 `1035/2046/4022 ms` 同一量級（毫秒級差異屬排程抖動），指數退避 `base·2^(n-1)` 公式成立。

第 4 次後：

```
MANUAL_RESEND delivery_id=d974cf6e-... original_event_id=b674fe1b-70e8-4bd0-aad8-c86ed9a90fed
RESEND_RESPONSE.event_id=b674fe1b-70e8-4bd0-aad8-c86ed9a90fed
RESEND_RESPONSE.resend_count=1
FINAL DB delivery row: delivered | 1
                  id |               event_id               |  status   | attempt_count | resend_count | last_status_code
 d974cf6e-8c75-...  | b674fe1b-70e8-4bd0-aad8-c86ed9a90fed | delivered |             1 |            1 |              200
receiver attempt 5: {"attempt":5,"http_status":200,"event_id":"b674fe1b-70e8-4bd0-aad8-c86ed9a90fed"}
```

→ **HTTP 200、`final delivered`、原 `event_id` 保留、`resend_count=1`**：與作者聲稱**完全相符**。

額外：重送尚在 `pending` 時做 batch resend → **HTTP 409** `{"code":"CONFLICT","message":"only failed or dead-letter deliveries can be resent"}` — 誠實、可辯護。

### 3.4 啟動行為（要求 9）

四個 case，全部用真 binary 起真 server：

| Case | 設定 | 結果 |
| --- | --- | --- |
| `invalid-combination` | `BASE_DELAY=100`、`MAX_DELAY=1` | server **正常啟動**（`/health` ok）；dispatcher **未啟動**，只有一行 ERROR：`webhook dispatcher could not start; core API will continue, check LT_PLUGIN_DISPATCH_* settings error=InternalError: retry policy requires 3..=20 attempts and max_delay >= base_delay` |
| `invalid-scalar` | `MAX_ATTEMPTS=abc` | WARN `invalid dispatcher setting; using default env_var="LT_PLUGIN_DISPATCH_MAX_ATTEMPTS" value="abc" minimum=3 maximum=20` → 以預設啟動 |
| `below-min-poll` | `POLL_INTERVAL_MS=1` | WARN（min 50）→ 以 1000ms 預設啟動 |
| `default` | — | `webhook dispatcher started with migration pool poll_interval_ms=1000` |

- **worker 失敗不會殺死 server** ✅（要求的核心；`server.rs:125` 之後仍 bind/serve）
- **無 busy loop** ✅：8 秒 wall time，process CPU time `0:00.19 → 0:00.19`（invalid-combination）、`0:00.15 → 0:00.16`（正常 case）——**沒有** 1 秒 poll 打轉成 busy loop
- **graceful shutdown** ✅：SIGTERM → `INFO lt_plugins::dispatcher: webhook dispatcher stopped` → process 正常退出（`SERVER EXITED AFTER SIGTERM`）
- **pool 選擇正確** ✅：`server.rs:125` 用 `migration_pool`（`security definer` pool），與 `crates/lt-plugins/src/dispatcher.rs:253` 的註釋一致（不能用受限 HTTP runtime pool）

**唯一問題**：dispatcher 起不來時，**API 層面完全無感**——`/health` 一樣回 ok，enterprise diagnostics 一樣回 `failure_rate=null`（見 M-4）。

### 3.5 程式碼審查

- `crates/lt-api/src/dispatcher.rs:35-85` `from_env()`：逐項 `parse + range 檢查`，越界／解析失敗 → WARN + 回落預設（poll 50..60000/1000、timeout 1..60000/5000、base 1..86400/60、max 1..86400/3600、attempts 3..20/4）。**合理**。
- `crates/lt-plugins/src/dispatcher.rs:275-303` `spawn_worker_with_shutdown`：`tokio::select!` 同時等 shutdown signal，**在 work loop 與 sleep 兩處都有** → 停機不會等到下一個 poll 才生效（實測 stop log 與 SIGTERM 同時）。
- `DispatcherWorker::shutdown().await`（`dispatcher.rs:86`）＋ `Drop` abort → 冪等收尾。

---

## 4. 無回歸閘門（全部我自己跑）

### 4.1 Rust gates

```
CARGO_FMT_CHECK=PASS
CLIPPY_EXIT=0        (cargo clippy --workspace --all-targets -- -D warnings)
```

### 4.2 CE `cargo test --workspace`（第 2 次，`--no-fail-fast`）

```
TOTAL passed=231 failed=0 ignored=0
```

**231/231，與 baseline 231 完全相符。** 逐 binary 明細（節錄關鍵者）：

| binary | 結果 |
| --- | --- |
| `m00_us_001` … `m00_us_011_review_fixes` | 8 / 9 / 12 / 18 / 20 / 18 / 18 / 1 / 17 / **1** / 0 / 1 / 6 / 14 / **2** / 10 / 1 / 8 / 4 全 ok |
| **`m00_us_007_dispatcher_startup`**（B 新測試） | **1 passed; 0 failed** |
| `server_startup` | 3 ok |
| `m07_unit`（lt-plugins） | 4 ok |
| `enterprise` / `license_ee` | 3 / 0 ok |
| `events` | 4 ok |
| 其餘 lib/單元測試 | 全 ok |

### 4.3 第 1 次 workspace run 的失敗＝**環境污染，非回歸**（已排除）

第 1 次 run 在 `m00_us_010_provisioning` 失敗：

```
---- m05_role_guard_drops_temporary_role_and_schema_even_when_test_panics stdout ----
panicked at crates/lt-api/tests/m00_us_010_provisioning.rs:158:9: intentional panic to prove TestRoleGuard cleanup
panicked at crates/lt-api/tests/m00_us_010_provisioning.rs:172:5:
assertion `left == right` failed
  left: 37
 right: 36
```

- 該測試斷言的是 **`select count(*) from pg_roles`（叢集層級全域計數）**（`m00_us_010_provisioning.rs:140-175`），對共享叢集上其他 session 的臨時 role 極度敏感。
- 我單獨重跑該 binary（無併行 cargo 時）：**2 passed / 0 failed**，`M05_ROLE_COUNT before=36 after=36 temporary_role_dropped=true` → **斷言本身沒問題，失敗純屬併行 session 干擾**。
- 叢集現況佐證：`pg_roles` 內殘留 11 個 `lt_m08_*` ＋ 3 個 `lt_shell_probe_*`（其他 session 的產物）。
- 第 2 次 `--no-fail-fast` 完整跑完：**231 passed / 0 failed**。

→ **判定：不是 TECH-402b／fix3 造成的回歸。** 但它暴露一個**既有技術債**（見 §6 TD-1）：叢集層級 role 計數斷言在共享叢集上不可靠。

### 4.4 OpenAPI / Redocly

```
$ cargo run -p lt-api --bin gen-openapi -- /tmp/lt-rev402b-e2e/openapi-regen.json
wrote /tmp/lt-rev402b-e2e/openapi-regen.json
$ diff -u openapi/openapi.json /tmp/lt-rev402b-e2e/openapi-regen.json
DIFF_EXIT=0  DIFF_LINES=0
paths: committed 79 / regen 79 / identical_json True
```

→ **regen diff = 0**（B 新增 dispatcher 沒有新增 route，spec 不變，符合預期）。

Redocly（本機 npx cache 內既有 `@redocly/cli@2.99.0`，無新下載）：

```
validating openapi/openapi.json...
openapi/openapi.json: validated in 66ms
Woohoo! Your API description is valid. 🎉
```

→ **valid，errors = 0**。

### 4.5 EE

`cargo test -p lt-api --features ee` → **186 passed / 0 failed**（與 baseline 186 相符）。

### 4.6 前端

`npm ci`（web-admin，1 次上限）clean；`npm test` → **25/25 pass**。

### 4.7 Fake-green 掃描

```
# 交付 B 四個檔案
crates/lt-api/src/dispatcher.rs                     → 無 #[ignore] / .only / todo! / expect(true)
crates/lt-api/src/bin/server.rs                     → 同上
crates/lt-api/tests/m00_us_007_dispatcher_startup.rs → 同上
crates/lt-plugins/src/dispatcher.rs                 → 只有 self.skip(...)（業務語意：跳過不支援事件），非測試 skip
# 全 workspace
grep -rnE '#\[ignore\]|\.only\(|todo!\(|unimplemented!\(' crates/ → 0 命中
grep -rnE 'expect\(true\)|assert!\(true\)' crates/ → 0 命中
```

→ **無 fake-green。**

---

## 5. 新發現的問題

### 5.1 【HIGH】H-1：停用一個插件，會令**全組織**的 Webhook 派送永久停止

**位置**：`crates/lt-plugins/migrations/0001_plugins_init.sql:424`（`plugin_claim_deliveries` 的 `raise exception`）與 `:436`（`next_attempt_at` bump）順序顛倒；配合 `plugin_deactivate`（同檔 `:273-281`）**不清理**該插件的 pending／failed delivery。

**根因**：

```sql
-- plugin_claim_deliveries()
for v_delivery in
  select * from webhook_deliveries
  where status in('pending','failed') and next_attempt_at<=now()
  order by next_attempt_at,id for update skip locked limit p_limit
loop
  select p.endpoint_url,s.hmac_secret into v_target from plugins p
    join plugin_secrets s on s.plugin_id=p.id where p.id=v_delivery.plugin_id and p.is_active;
  if not found then raise exception 'claimed plugin is inactive or secret is missing'; end if;   -- ← L424
  ...
  update webhook_deliveries set next_attempt_at=now()+interval '5 minutes' where id=v_delivery.id; -- ← L436
  return next v_claim;
end loop;
```

- `raise exception` **在 bump 之前** → 該 poison row 的 `next_attempt_at` 永遠停在過去，**每次 poll 都重新到期、每次都 raise**。
- PL/pgSQL 的 `raise` 會中止**整個函式**→ **整個 claim batch 作廢**，同一 batch 內**其他健康插件**的 delivery 一個都領不到。
- `plugin_deactivate` 只做 `update plugins set is_active=false`，**不**把該插件的 pending／failed delivery 轉入終態 → 該 row 永遠卡在 `pending`。

**重現**（我自己的腳本 `/tmp/lt-rev402b-e2e/blast-probe.sh`，真 `lt-server` binary、真 DB、真 HTTP receiver）：

```
### EVENT 1: A fails (500), B succeeds
### deactivate A
deactivate_http=204
### deliveries right before EVENT 2
 plugin_id               |  status   | attempt_count |        next_attempt_at
 616179f6-8897-4a58-... | pending   |             2 | 2026-12-28 19:58:25.197161+00   ← A（已停用），next_attempt_at 沒有被推後
 b84df6ed-27a3-42c3-... | delivered |             1 | 2026-12-28 20:03:16.126091+00   ← B 的舊 delivery

### EVENT 2（只有健康插件 B 應該收到）
### deliveries after EVENT 2
 616179f6-8897-4a58-... | pending   | 2 | 2026-12-28 19:58:25.197161+00 | 500   ← A：永遠 pending
 b84df6ed-27a3-42c3-... | delivered | 1 | ...                                          | 200
 b84df6ed-27a3-42c3-... | pending   | 0 | 2026-12-28 19:58:25.250096+00 |          ← B 的**新** delivery：永遠 pending，從未送出

### receiver B records
{"attempt":1,"received_at":"2026-12-28T19:58:16.136Z","event_id":"e3df273c-...","http_status":200}
                                       ↑ 只有 1 筆；EVENT 2 完全沒有送達

### worker errors (count)
9
2026-12-28T19:58:31.304860Z ERROR lt_plugins::dispatcher: webhook worker iteration failed error=InternalError: Webhook 派送資料庫操作失敗
2026-12-28T19:58:31Z ERROR lt_plugins::dispatcher: webhook dispatcher database failure error=error returned from database: claimed plugin is inactive or secret is missing at line 3913
```

**影響**：

1. **單一停用插件 → 整個組織的 Webhook 派送全停**（不只是被停用那個插件）。1 秒 poll 之下每分鐘 60 次 ERROR，CPU 正常但 log 暴增。
2. 卡住的 row 是 `status='pending'`，**永遠不會變 `dead_letter`** → **指南 §9 的 dead-letter 運維手冊查不到它**（`GET /api/v1/webhooks/deliveries?status=dead_letter` 回 0）。
3. `plugin_resend_delivery` 只接受 `status in ('dead_letter','failed')`（`0001_plugins_init.sql:496-499`）→ **沒有任何 API 可以手動放走這張卡住的 pending row**（連手動 resend 都做不到）。
4. 這**推翻** `reports/M00-US-007-fix3-dispatcher.md` 的完整性聲稱「今次實跑未發現其他『只有測試會做』的 M07 出貨 gap」。

**歸屬說明（要講清楚）**：缺陷本體在**既有 migration**（`0001_plugins_init.sql`，非本次新增），在 fix3 之前**不可達**（因為根本沒有 dispatcher 在跑）。**是 B 把這條 latent bug 放上 shipping path**。因此 B 的作者有責任在接線時發現它。

**建議修法（三項都要做）**：

1. `plugin_claim_deliveries`：把 `raise exception` 改成 **`continue`**，並在 `continue` 前先 `update webhook_deliveries set next_attempt_at=now()+interval '5 minutes', last_error='plugin inactive or secret missing' where id=...`（讓該 row 不再每 poll 重新到期，同時不影響同 batch 其他 row）。若要保留「不靜默丟棄」，可把該 row 轉 `status='failed'`。
2. `plugin_deactivate`：停用時把該插件 `status in ('pending','failed')` 的 delivery 一併轉入終態（例如 `status='failed', last_error='plugin deactivated'`），並讓 `plugin_resend_delivery` 接受 `failed`（已接受），使運維可手動重送或至少可在 UI 見到。
3. 加回歸測試：建立「停用插件 + 到期 pending delivery + 另一個健康插件」三方場景，斷言 **健康插件仍能收到事件**、且卡住 row 最終進入可見狀態。

### 5.2 【MEDIUM】M-2：指南 §7 的「實測輸出」與實跑不符（`verified` vs `already_checked`）

**位置**：`guides/plugin-quickstart.md:247-251`。

**事實**：按指南順序執行（§3 建產品 → §6 觸發核心事件 → §7 直接 POST），**§6 現在會真的經 dispatcher 派送**，示範插件因而把 `gia_status` 寫入產品；§7 再對**同一個產品**手動 POST 時，`plugins/examples/jewelry-gia/server.mjs:42-45` 走 `if (product.custom_fields.gia_status)` 分支 → 回 **`"action":"already_checked"`**，而非指南記載的 `"action":"verified"`。

**實測**（我的 guide-steps run）：
```
### SECTION 7 direct webhook POST to demo receiver
{"event_id":"00000000-0000-4000-8000-000000000402","product_id":"9ec8fcbd-...","action":"already_checked","signature_verified":true}
```

**影響**：讀者照抄會以為自己環境有問題；`already_checked` 其實是**正確**行為（避免重覆寫 `gia_status`），但文件未解釋。

**建議修法**：§7 的實測輸出改為 `already_checked`，並加一句「若產品已有 `gia_status`，插件會回 `already_checked`；要看 `verified` 請用未處理過的產品或先清空 `gia_status`」。

### 5.3 【MEDIUM】M-3：三份指南仍聲稱「核心 server 未啟動 dispatcher」——與現行程式相反

**位置**：

| 檔案:行 | 原文（節錄） |
| --- | --- |
| `guides/plugin-quickstart.md:5` | 「現行 [lt-server](…/server.rs) **沒有呼叫** `lt_plugins::dispatcher::spawn_worker`… 原裝 `e2e.sh` 亦在觸發事件後等不到紀錄而失敗」 |
| `guides/plugin-quickstart.md:166-173` | 期望輸出 `CORE_DISPATCH_BLOCKED: no verified record after 20s`；「修復 dispatcher 啟動後，本節才應出現 `signature_verified:true`」 |
| `guides/plugin-quickstart.md:347` | 「目前由於第 6 節的核心 dispatcher 阻塞，實測只能得到 `dead_letter_total=0`…**成功重送尚未完成端到端驗證**」 |
| `guides/plugin-quickstart.md:372` | 「但目前 server 更完全沒有啟動 dispatcher（第 6 節），所以不可將『非同步』誤當成『稍後一定送達』」 |
| `guides/enterprise-support.md:56` | 「**目前核心 server 未啟動 dispatcher**，且文件化 blanket grant 令 `lt_app` 可讀 `plugin_secrets`」 |
| `guides/README.md:17` | 「文件驗證時發現現行 `lt-server` 未啟動插件 dispatcher，因此核心 Webhook E2E 仍受阻」 |

**事實**：`crates/lt-api/src/bin/server.rs:125` 已 `start_dispatcher_from_env(migration_pool)`，dispatcher **確實**在跑（我實測 §3.1／§3.3 均經真 binary 派送成功）。

**影響**：`guides/README.md` 是入口索引，它對讀者說「核心 E2E 仍受阻」＝**文件層面否定了本輪真正交付的成果**；支援模板第 3 節第 6 點也會把「待修復事項」錯列給客戶。

**建議修法**：以上 6 處改寫為「dispatcher 已接上（`server.rs:125`），核心 E2E 已通過（見 §6 實測輸出）；重試／dead-letter／重送的實測結果見 §9」；`plugin-quickstart.md:347` 的 dead-letter／resend 段應改用我實測的真實數字（1023/2052/4030 ms → `dead_letter` → 重送 #5 HTTP 200 → `delivered`，原 `event_id` 保留）。

### 5.4 【MEDIUM】M-4：dispatcher 靜默死亡，API 層面無任何可觀測訊號

**位置**：`crates/lt-api/src/dispatcher.rs:129-140`（`start_dispatcher_from_env` 於錯誤時回 `None`）；`crates/lt-api/src/routes/health.rs`（`/health` 只有 status/version/database）；`crates/lt-api/src/routes/enterprise.rs`（diagnostics 仍回 `webhook.failure_rate=None`、status「未接入（M07 未落地）」）。

**事實**：`invalid-combination` case 之下，server 照常啟動、`/health` 回 ok，但 **dispatcher 根本沒起**，所有 Webhook 靜默停派；唯一線索是一行 ERROR log，且 enterprise diagnostics（該欄位本來就 null）完全無法反映。

**影響**：這正是「最需要被監察的失敗」被設成「最難被發現的失敗」。多租戶環境下 plugin 派送停擺數小時都不會有人知道。

**建議修法**：(a) `DispatcherWorker` 持有 `Arc<AtomicBool>`（或 `watch` channel）狀態旗標，`/health` 或新增 `/health/ready` 暴露 `dispatcher: running|degraded|stopped` 與最後一次成功輪詢時間；(b) enterprise diagnostics 的 `webhook` 欄位補 `dispatcher_running`／`last_success_at`，讓 `failure_rate=null` 不再是唯一的資訊；(c) `start_dispatcher_from_env` 的 ERROR 訊息加上「Webhook 將不會派送」的字樣，避免被當成無害警告。

### 5.5 【LOW】L-5：live 資料庫憑證被硬編碼在 repo 內

**位置**：`plugins/examples/jewelry-gia/e2e.sh:6-7`

```
export TEST_DATABASE_URL=${TEST_DATABASE_URL:-'postgres://lemon:<redacted>@127.0.0.1:5433/lemon'}
PGPASSWORD_VALUE=${PGPASSWORD:-<redacted>}
```

該密碼與本機 dev 叢集 `.env` 的 `POSTGRES_PASSWORD` **相同**，即為**真實可用**憑證；且 `docs/orca-run.md:58` 與多份 `reports/*.md` 亦有同一字串。

**影響**：此檔是 `guides/plugin-quickstart.md` §6 與支援模板會導引讀者去跑的腳本；憑證入 repo 一旦外洩即等於 dev 叢集被接管。屬**既有**問題（非 A/B 引入），但 A 把該腳本的路徑寫進了對外指南，等同**提高了它的曝光率**。

**建議修法**：改為 `${TEST_DATABASE_URL:?必須由環境提供}`，並在 `docs/`／`reports/` 一併改用佔位符；如需示例值，用 `postgres://lemon:<password>@127.0.0.1:5433/lemon` 這類明文佔位。

### 5.6 【LOW】L-6：指南 §9 的運維參數表未說明可配置性

**位置**：`guides/plugin-quickstart.md:319-325`（表：4 attempts／base backoff 60s／120s／240s／cap 3600s／HTTP timeout 5s）。

該組數字是 `DispatcherSettings::from_env()` 的**預設值**，但指南全文**未出現** `LT_PLUGIN_DISPATCH_*` 任何一個變數名；讀者會以為不可調，也無從知道 §9 的 4 次／60s 退避在生產意味著最長約 1 小時才 dead_letter。

**建議修法**：§9 加一段列出 5 個 env 變數（poll / timeout / base delay / max delay / max attempts）、合法範圍與「越界會被拒並回落預設」的行為。

### 5.7 【LOW】L-7：worker log 未帶 plugin／delivery 識別碼

**位置**：`crates/lt-plugins/src/dispatcher.rs:249-252`（`database()` 對所有 DB 錯誤統一記 `webhook dispatcher database failure` + sqlx 原始訊息）。

好處：原始 DB 錯誤**有**被記下來（`error returned from database: claimed plugin is inactive or secret is missing`），可診斷。缺點：**沒有 plugin_id／delivery_id**，多租戶環境下要自己去 DB 查才知道是哪個插件。

**建議修法**：在 `deliver_due` 的 `map_err(database)` 前先 `tracing::error!(plugin_id=…, delivery_id=…, %error, …)`。

---

## 6. 技術債（不是本次交付造成，但應排期）

| # | 內容 | 依據 |
| --- | --- | --- |
| TD-1 | `m00_us_010_provisioning.rs:140-175` 用 **叢集層級** `count(*) from pg_roles` 做斷言，在共享叢集上對併行 session 極度敏感（第 1 次 workspace run 即因此失敗）。應改為「本測試自建 role 的有／無」或用 `pg_roles` 的 `oid` 快照比對。 | §4.3 |
| TD-2 | `crates/lt-plugins/migrations/0001_plugins_init.sql:508` 只把 `plugin_secrets` grant 給 `lt_plugins_definer`，但 `docker/runtime-role-grants.sql:21` 的 blanket grant 又把全表權限授給 runtime role → `lt_app` 可讀 HMAC secret。**併行 session 的 D-2 least-privilege 工作已在主工作區改掉這點**（改為 per-table whitelist，`plugin_secrets` 零 table grant），一旦該改動落地，**指南 §10.1（L370）的「`lt_app` 目前可讀 `plugin_secrets`」即變成過期陳述**，需同批更新。 | §2.4、§5.3 同類 |
| TD-3 | 共享叢集殘留大量 `lt_test_*` schema（我實測時數百個）與 `lt_m08_*`／`lt_shell_probe_*` cluster role。這些是 repo 自己的整合測試留下的，不是本次交付造成；但會持續干擾 TD-1 類斷言。 | §4.3 |
| TD-4 | `openapi/openapi.json` 在主工作區的 mtime 落在 A 的工作窗口內（推測 A 曾重生規格檔）。**內容經我重生成比對為 0 差異**，故無實質影響；但「驗證時不要寫回受控產物」的做法應寫入 worker 規範。 | §2.5(c) |

---

## 7. 未驗證／未能獨立確認清單（如實聲明）

| # | 項目 | 原因 |
| --- | --- | --- |
| U-1 | 作者的 **924 檔 SHA-256 manifest before/after** 是否真的 0 差異 | manifest 未留檔、無 baseline 目錄（coordinator 已確認未建立）。我改以 worktree↔主工作區內容比對＋README diff＋openapi regen diff 間接核實（§2.5），**未能逐位元重現其 before 狀態**。 |
| U-2 | `cargo test --workspace` 第 1 次 run 的**全部** binary 結果 | 第 1 次因 §4.3 失敗而提早中止（cargo 遇錯即停），僅跑到 22 個 binary。第 2 次 `--no-fail-fast` 已完整覆蓋全部 binary 並達 231/231。 |
| U-3 | **Redocly** 的「無新下載」執行 | `npx --yes @redocly/cli@2` 被 auto-mode classifier 以「外部套件下載」攔截；改用本機 npx cache 內既有 `@redocly/cli@2.99.0` 直接執行，**未下載任何新套件**，結果 valid。 |
| U-4 | `web-admin` `npm ci` 前的乾淨安裝基線 | `npm ci` 只跑 1 次（上限），結果 clean；25/25 測試通過。 |
| U-5 | B 在**多節點／多實例**部署下的行為 | 只驗過單實例。多實例下 `plugin_claim_deliveries` 的 `for update skip locked` 應可安全並行，但**未實測**。 |
| U-6 | `LT_PLUGIN_DISPATCH_REQUEST_TIMEOUT_MS` 的實際生效 | 只讀碼確認會傳入 HTTP timeout；未做「timeout 真的切斷」的獨立量測。 |
| U-7 | 指南 §7 的 Python 片段在**非本機** Python 上的行為 | 本機已實跑 `python_signature_verified=true`。 |
| U-8 | `enterprise-support.md` 第 4 節「官方插件」四項判準是否與 `lt-enterprise` 實作一致 | 已核 `official_plugins` 的 `available=false`／`enabled=false`；其餘三條為流程定義，程式端無對應實作可核。 |

---

## 8. 我自己造成的副作用（如實披露）

1. **repo 內殘留一個目錄**：`tmp/lt-rev402b-e2e/records.jsonl`（1 個檔案，258 bytes）。
   原因：執行原裝 `e2e.sh` 副本時，腳本內 `ROOT` 指向我的 worktree，而 `RECORD` 相對路徑在第 3 次執行前被我改成絕對路徑；**第一次／第二次執行**因此在 `worktree/tmp/` 下留了檔。任務禁止刪檔，故保留原狀。影響：`tmp/` 本來就是 repo 內未被 `.gitignore` 排除的目錄（`git status` 顯示 `?? tmp/`），屬低風險髒檔，但**出貨前應清掉**（我無權刪）。
2. **`/tmp/lt-rev402b-e2e/e2e.sh` 的 6 處改動**（副本，不影響 repo 檔案）：
   `ROOT` 改為 worktree 絕對路徑／`CORE_PORT` 18107→18117／`PLUGIN_PORT` 19100→19117／`CORE_LOG`/`PLUGIN_LOG`/`RECORD`/`EVIDENCE` 改寫到 `/tmp`／`target/debug/lt-server` 改為 `"$CARGO_TARGET_DIR"/debug/lt-server`／`RECORD_FILE="$ROOT/$RECORD"` 改為 `RECORD_FILE="$RECORD"`。
   **repo 內的 `plugins/examples/jewelry-gia/e2e.sh` 未被修改**（已 diff 確認）。
3. **共享 DB**：我建立的 schema 全部 `drop ... cascade`（已查 `pg_namespace` 確認無 `lt_rev402b%`／`lt_e2e_gia%` 殘留）；我**沒有**建立任何 cluster role。
4. **未動** `git add`／`commit`／`push`／`stash`；未刪任何檔案；未跑根 `docker compose`（只用既有 `open-lemontree-postgres-1` container）。

---

## 9. 逐項對照表（任務要求 → 我的實測結果）

| # | 要求 | 我的結果 | 判定 |
| --- | --- | --- | --- |
| 1 | 自己寫連結＋anchor 檢查器，貼**自己**的輸出 | 54 links / 5 anchors / **0 broken**（§2.1） | ✅ |
| 2 | 對 `scopes.rs`／`EVENTS.md`／`routes/*.rs` 行號一致性 | scopes 4/4、events 17/17、endpoints 24/24（§2.2） | ✅ |
| 3 | 逐節執行指南；任何一步照做即失敗 = finding | 沒有任何一步**失敗**；但 3 處「文件記載輸出」過期（M-2、M-3） | ⚠️ |
| 4a | blanket grant → `lt_app` 可讀 `plugin_secrets` 之揭露 | 揭露在 L370，與 `runtime-role-grants.sql:21` 一致 | ✅ |
| 4b | 無「聲稱未做過的工作」 | 未發現造假；作者主動揭露失敗 | ✅ |
| 4c | SLA 模板必為明確 placeholder | 全部 `<待承諾>`，L45 明文說明 | ✅ |
| 4d | 「官方企業插件」須明文說明不存在 | L69 明文；程式端 flag 亦為 false | ✅ |
| 5 | 禁區零差異 | worktree↔主工作區差異只屬併行 D-2 session；README／openapi 佐證（§2.5） | ✅（U-1 保留） |
| 6 | 真實 E2E 走 shipping path | 原裝 `e2e.sh` EXIT 0，signature/DBA/delivery 全部相符（§3.1） | ✅ |
| 7 | 測試真實性（不得自 call） | 用 `lt_api::dispatcher::start_dispatcher`，全檔無 `spawn_worker`／`run_once`；強斷言（§3.2） | ✅ 非 harness |
| 8 | 退避／dead-letter／resend，實測間隔 | 1023/2052/4030 ms → `dead_letter` → 重送 #5 HTTP 200 → `delivered`，原 `event_id` 保留（§3.3） | ✅ |
| 9 | 啟動行為（失敗不殺 server／無 busy loop／優雅關機／非法組合） | 全部滿足；API 層不可觀察列為 M-4（§3.4） | ✅／⚠️ |
| 10 | 無回歸 | fmt PASS、clippy 0、CE **231/231**、EE **186/186**、openapi **0 diff**、Redocly valid、frontend **25/25**（§4） | ✅ |
| 11 | Fake-green 掃描 | 0 命中（§4.7） | ✅ |
| 12 | 自己找新問題（含 severity／file:line／重現指令／實際輸出／影響／修法） | H-1、M-2、M-3、M-4、L-5、L-6、L-7（§5） | ✅ |
| 13 | A／B 分開 PASS/FAIL＋技術債／未驗證清單 | §0 結論、§6 技術債、§7 未驗證（U-1…U-8） | ✅ |

---

## 10. 建議的下一步（按優先次序）

1. **必修（H-1）**：改 `plugin_claim_deliveries`（L424 raise → skip + bump／轉 failed）＋ `plugin_deactivate` 清理 pending delivery ＋ 加回歸測試。這是目前唯一會令**生產事件全停**的缺陷。
2. **必修（M-3）**：重發三份指南的 6 處過期陳述；特別是 `guides/README.md:17`（入口索引，最影響讀者）。
3. **應修（M-2）**：指南 §7 的實測輸出改為 `already_checked` 並加解釋。
4. **應修（M-4）**：`/health` 或 enterprise diagnostics 暴露 dispatcher 狀態。
5. **應修（L-6）**：指南 §9 列出 `LT_PLUGIN_DISPATCH_*` 變數與範圍。
6. **可修（L-5／L-7）**：移除 repo 內硬編碼 DB 憑證；worker log 帶 plugin_id／delivery_id。
7. **清場**：刪除 `tmp/lt-rev402b-e2e/`（我無權刪，請由出貨者處理）。

---

# 附錄：第二輪「A 部分微型複核」（2026-12-29）

> **任務**：`task_0d0922531a77`／dispatch `ctx_01e54ef5f7ac`（coordinator session `orca_session_id:7161096a-9c9a-400c-be88-82d3c6ff4959`）
> **範圍**：**只複核交付 A**（`guides/plugin-quickstart.md`、`guides/enterprise-support.md`、`guides/README.md`）。交付 B 上一輪已判 PASS，本輪依指示「唔需要再驗」。
> **額外加項**（coordinator 中途郵件 `msg_64fc840b13e6`）：核實 US-007 **fix4** 嘅 **H-1** 修正（停用插件唔會拖垮全組織派送）。
> **禁區遵守**：本輪**唯一**寫入 repo 嘅檔案仍然係本報告；冇改 `guides/**`／`crates/**`／`docs/**`／`README.md`／`plugins/**`／`docker/**`；冇 `git add`／`commit`／`push`／`stash`；冇刪檔；冇跑根 `docker compose`（只用 `docker exec … psql`）。
> **本輪預算使用**：冇跑 `cargo test --workspace`；EE 側**冇**跑 `cargo test`（只直接執行作者已編譯好嘅 test binary，見 §11.7 披露）；`npm ci` 冇跑；所有指令 < 10 分鐘。

## 11.1 6 處指定陳述：逐處判斷（全部 ✅）

我先由 worktree（03:09–03:10 嘅**上輪版本**）對主工作區（04:14–04:15 版本）做 `diff -u`，確認作者本輪**實際改咗乜**（共 4 個 hunk 檔、6 處指定陳述），再逐處對回程式事實同我自己嘅實跑。

| # | 位置 | 現況陳述重點 | 我點樣核實 | 判定 |
| --- | --- | --- | --- | --- |
| 1 | `guides/plugin-quickstart.md:5` | 「核心派送已接通（2026-12-28 實測）…原裝 `e2e.sh` 已真跑至 EXIT 0，得到 `signature_verified=true`、`gia_status=valid` 及 `delivered|attempt_count=1`；壞簽名會回 HTTP 401」 | 上輪我已用**原裝** `plugins/examples/jewelry-gia/e2e.sh` 重跑得 EXIT 0，並逐項核對 signature／DB 欄位／delivery 狀態（§3.1）；本輪再確認 `crates/lt-api/src/bin/server.rs` 仍經 `lt_api::dispatcher::start_dispatcher` 啟動 worker（無新改動） | ✅ 與程式事實一致 |
| 2 | `guides/plugin-quickstart.md:146,166-173` | §6 標題由「修復前後都要跑的驗收」改為「核心派送驗收」；刪走 `CORE_DISPATCH_BLOCKED`，改列真實 JSON 紀錄 | 我重跑第 6 節，實得同格式 `{"recorded_at":…,"event_id":…,"product_id":…,"certificate":"GIA-…","signature_verified":true,"action":"verified","result":"valid","reason":"format_ok"}`；`action":"verified"` grep 保留 | ✅ |
| 3 | `guides/plugin-quickstart.md:236-259` | §7 改為 `already_checked` 並解釋「照 6 → 7 順序會係重複檢核」 | 我照 6 → 7 順序**真跑**：回應 `{"event_id":"00000000-0000-4000-8000-000000000402","product_id":"ae8c5989-f57c-4cf4-ab8c-e8c43fc6ba32","action":"already_checked","signature_verified":true}`；紀錄檔 `{"recorded_at":"2026-12-28T22:03:11.036Z","event_id":"00000000-…-402","product_id":"ae8c5989-…","signature_verified":true,"action":"already_checked","result":"valid"}`——**欄位名、次序、值同文件所寫完全一致**（文件用 `product_id` `5030cfff-…` 佔位，實際值每次執行不同，屬合理） | ✅ §7 如實（上輪 M-3 已關閉） |
| 4 | `guides/plugin-quickstart.md:347` | §9 由「實測只能得到 `dead_letter_total=0`、成功重送尚未端到端驗證」改為「核心真 server 已完成端到端驗證：四次 500 → 有界退避 → `dead_letter`；恢復後重送第 5 次 HTTP 200，最終 `delivered`，保留原 `event_id`」 | 我上輪實測退避 **1023／2052／4030 ms** → `dead_letter` → 重送 #5 **HTTP 200** → `delivered`、**原 `event_id` 保留**（§3.3） | ✅ |
| 5 | `guides/enterprise-support.md:56` | 「核心 server 已啟動 dispatcher，D-2 權威 provisioning 亦已撤走 blanket grant 並禁止 `lt_app` 讀 `plugin_secrets`；舊 volume 必須重跑 provisioning 才會撤走既有 ACL」 | 我做咗**獨立 A/B**（§11.5）：舊 ACL → `has_table_privilege=true`、`hmac_secret` 讀得到；套用主工作區現行 `docker/runtime-role-grants.sql` → `plugin_secrets` **無 table grant**、讀取報 `permission denied for table plugin_secrets`，`products`／`users` 仍可讀 | ✅ 與現況一致 |
| 6 | `guides/README.md:17` | 「現行 `lt-server` 已啟動插件 dispatcher，核心 Webhook E2E 已真跑綠：原裝 `e2e.sh` EXIT 0…」 | 同 #1／#4；並確認入口索引冇再講「未啟動 dispatcher」 | ✅ |

**小結**：任務指定嘅 6 處陳述 **6/6 全部 PASS**（上輪 M-2／M-3 已關閉）。

## 11.2 §7 與「照做實跑」逐欄比對

| 欄位 | 文件所寫（`guides/plugin-quickstart.md:250-256`） | 我實跑（2026-12-28T22:03:11Z） | 一致？ |
| --- | --- | --- | --- |
| 回應 `event_id` | `00000000-0000-4000-8000-000000000402` | 同 | ✅ |
| 回應 `product_id` | `5030cfff-…`（佔位） | `ae8c5989-f57c-4cf4-ab8c-e8c43fc6ba32`（每次執行不同） | ✅ 合理 |
| 回應 `action` | `already_checked` | `already_checked` | ✅ |
| 回應 `signature_verified` | `true` | `true` | ✅ |
| 紀錄 `action` | `already_checked` | `already_checked` | ✅ |
| 紀錄 `result` | `valid` | `valid` | ✅ |
| 紀錄 `signature_verified` | `true` | `true` | ✅ |
| grep 指令 | `grep '"action":"already_checked"' "$RECORD_FILE"` | 一致 | ✅ |

**註**：文件嘅 `verified` 路徑仍然保留在 §6（核心 dispatcher 路徑），兩段唔會混淆——呢個係上輪 M-3 建議嘅「解釋兩者用途」寫法，做得啱。

## 11.3 已知限制保留檢查（任務第 3 項）

| 限制 | 文件位置 | 現況 | 判定 |
| --- | --- | --- | --- |
| blanket grant／`plugin_secrets` 可讀 | `plugin-quickstart.md:370`（§10.1）、`enterprise-support.md:56`、`enterprise-support.md:127` | 冇刪走；改寫為「D-2 已落地，但**舊 volume 必須重跑** provisioning」，與 `docker/runtime-role-grants.sql` 現行內容一致 | ✅ 保留且與現況一致 |
| HMAC secret at rest 非應用層加密 | `plugin-quickstart.md:371`（§10.2） | 完整保留（並新增「尚未完成 D-2 權限撤收的舊 runtime 身份」） | ✅ |
| 非同步派送 | `plugin-quickstart.md:372`（§10.3） | 保留，並補上「仍須監察 worker／outbox／退避／死信」 | ✅ |
| SLA 佔位 | `enterprise-support.md` §2（`<待承諾>`）＋§4 表格 `<…>` | 全部仍為 placeholder；§7 遷移／SLA 數字仍然係佔位 | ✅ |
| 官方插件未有 | `enterprise-support.md:69`（首句）、`:86`、`:91`、`:136` | 「repository 冇任何官方企業行業插件」仍然真（repo 只有 Apache-2.0 示範插件） | ✅（但旗號陳述過期，見 §11.6） |
| 診斷 `null` 唔可以當 0 | `plugin-quickstart.md:373`、`enterprise-support.md:55` | 保留咗「null ≠ 零失敗」嘅原則 | ⚠️ 但「未接入」嘅前提已過期（§11.6） |

## 11.4 Link-check（我自己重跑）

工具：`/tmp/lt-rev402b-links-main.py`（我自己寫嘅相對連結＋anchor 檢查器，ROOT 指向主工作區 `guides/**`）。

```
total markdown links found      : 54
  relative path links checked   : 54
anchor references checked       : 5
BROKEN (path)                    : 0
BROKEN (anchor)                  : 0
BROKEN total                     : 0
--- NO BROKEN LINKS ---
--- per-file link counts ---
  guides/README.md: 6
  guides/aws-cdk-deploy.md: 9
  guides/enterprise-support.md: 20
  guides/plugin-quickstart.md: 13
  guides/self-host-5min.md: 6
```

**`guides/**` 相對連結 0 broken ✅**（54 條連結、5 條 anchor 全部逐條解析過目標存在／anchor 存在）。

## 11.5 D-2 授權陳述：獨立 A/B（唔靠作者測試）

為核實 `plugin-quickstart.md:370` 同 `enterprise-support.md:56` 嘅「D-2 已撤走 blanket grant、`plugin_secrets` 對 `lt_app` 零 grant、舊 volume 要重跑」，我喺共享叢集用**一次性 role＋一次性 schema**做 A/B（跑完 `drop schema cascade`＋`drop role`，已核實零殘留）：

```
STEP 1 — OLD VOLUME（先模擬歷史 blanket grant）
  has_table_privilege(plugin_secrets, SELECT) = true
  probe as role -> READABLE hmac_secret=deadbeef…（讀得到）
STEP 2 — 套用主工作區現行 docker/runtime-role-grants.sql
  provisioning apply exit=0
STEP 3 — AFTER NEW PROVISIONING（同一 role、同一 schema）
  NEW_has_table_privilege_plugin_secrets = false
  NEW_has_table_privilege_users           = true
  NEW_has_table_privilege_products        = true
  probe as role -> ERROR: permission denied for table plugin_secrets
  probe as role（白名單表）-> READABLE product=X-1
```

結論：**指南 §10.1／`enterprise-support.md:56` 嘅 D-2 描述與程式事實一致**；「舊 volume 必須重跑」嘅提醒亦係必要而且真確（只改 SQL 檔唔會撤走已存在嘅 ACL）。✅

## 11.6 【本輪新發現】M-8（MEDIUM）：EE 對照表 7 處陳述已過期 —— 呢個係 A 判 FAIL 嘅唯一理由

### 問題描述

作者本輪更新咗 6 處「core dispatcher／D-2」陳述，但**同一批指南嘅 EE 對照表**（`guides/enterprise-support.md` §5 CE vs EE 能力對照、§2 SLA 收集清單、§6 入口表）同 `guides/plugin-quickstart.md:373` 仍然寫住**併行 US-008 fix3 重構之前**嘅 EE 事實。而 `guides/enterprise-support.md:81` 本身就寫明「實作接線與限制以 [lt-enterprise README] 為完整真相源」——而該 README（05:13 更新）已經同表格**互相矛盾**。

### 證據（我自己跑，唔係讀作者報告）

**(a) EE audit 事件由 5 類變 9 類，插件生命週期審計已接入**

主工作區新增 `crates/lt-enterprise/migrations/0002_posting_and_plugin_audit.sql`（05:35），
`create or replace function append_audit_log` 嘅 allowlist 已由 5 個 action 擴到 **9 個**：

```
'auth.login','identity.role.updated','catalog.product.price_changed',
'inventory.stock_take.approved','pos.return.completed','accounting.journal.posted',
'plugins.plugin.registered','plugins.token.created','plugins.token.revoked'
```

`crates/lt-api/src/routes/plugins.rs:88` 亦已發 `plugins.plugin.registered`（並且 audit 寫入失敗會令整個 request 失敗）。
我**直接執行作者已編譯好嘅 EE test binary**（`target/debug/deps/m00_us_008_review_fix3-87ee260464a6dff8`，05:38 編好；我冇重新 build）：

```
$ m08_fix3_plugin_lifecycle_audit_and_real_webhook_failure_rate --nocapture
M08_FIX3_PLUGIN_LIFECYCLE=[("plugins.plugin.registered","plugin","e84b6e2c-…"),
                           ("plugins.token.created","plugin_token","dd66b347-…"),
                           ("plugins.token.revoked","plugin_token","dd66b347-…")];
M08_FIX3_DIAGNOSTIC={… "migration_versions":{…,"enterprise":2,…},
  "outbox":{"failed":null,"failed_tracking":"outbox 本身沒有 failed 狀態；Webhook 失敗另行按已完成嘗試計算，絕不以假 0 表示"},
  "webhook":{"failure_rate":"0.500000","status":"已接入；2 次已完成嘗試，1 次失敗"}}
test result: ok. 1 passed; 0 failed
```

→ **插件註冊／Token 建立／Token 撤銷審計行真係寫咗入 `audit_logs`**，EE migration version = 2（0002 已上線）。

**(b) Webhook failure rate 已接入並真係計數**

`crates/lt-api/src/routes/enterprise.rs:487-503` 新增以 `webhook_delivery_attempts.completed_at` 為基礎嘅失敗率計算（`failure_rate` ＋ `status` 筆數）；上面實跑回 `"failure_rate":"0.500000"`、`"status":"已接入；2 次已完成嘗試，1 次失敗"`。

**(c) `official_plugins` 旗號 `available` 已改成 `true`**

`crates/lt-api/src/routes/enterprise.rs`（05:35）由 `available: !m07_pending` 改成**無條件** `available: true`，`enabled` 改為純粹由即時 License 決定；note 改成「M07 插件框架已接入；官方行業插件能力仍由 EE License 控制」。我**直接跑作者已編譯好嘅 EE test binary**：

```
$ m08_review_medium2_connect_info_is_authoritative_and_low1_official_plugins_not_enabled --nocapture
M08_MEDIUM2 source_ip=198.51.100.77; M07 official_plugins.enabled=true available=true
test result: ok. 1 passed; 0 failed
```

### 受影響嘅 7 處陳述（同今日 tree 事實相反）

| # | 檔案:行 | 今日指南寫住 | 今日 tree 事實 |
| --- | --- | --- | --- |
| 1 | `guides/plugin-quickstart.md:373` | 「企業診斷**仍未接入** Webhook failure rate」 | 已接入（實跑 `failure_rate="0.500000"`） |
| 2 | `guides/enterprise-support.md:55` | 「目前企業診斷**仍標示** Webhook failure rate 未接入」 | 同上 |
| 3 | `guides/enterprise-support.md:69` | 「`official_plugins` feature flag **仍為 `available=false`／`enabled=false`**」 | `available=true`（無條件）；`enabled` 由即時 License 決定，有 License 且含該 feature 時 = `true` |
| 4 | `guides/enterprise-support.md:88` | 「有效 EE 下提供**五類**已接事件…；**插件註冊審計尚未接入**」 | 9 類已接事件；`plugins.plugin.registered`／`token.created`／`token.revoked` 已接入並有實測審計行 |
| 5 | `guides/enterprise-support.md:89` | 「`ops_diagnostics` 已接；**Webhook failure rate 仍未接入**」 | 已接入並回傳真實失敗率＋筆數 |
| 6 | `guides/enterprise-support.md:91` | 「只有 `official_plugins` 邊界；目前 **`available=false`**」 | `available=true` |
| 7 | `guides/enterprise-support.md:100` | 「`ops:read`；**目前官方插件明確不可用**」 | 旗號 `available=true`；「可用」與否由 License feature 決定 |

**方向性**：7 處全部係**低報**（話未接、話不可用），唔係高報——即係唔會令讀者以為有原來冇嘅功能，亦唔構成「假稱已交付」。但佢哋係**事實相反**嘅陳述，而且落喺一份**對外發售嘅企業能力／SLA 對照表**入面（`:88`／`:89`／`:91` 三行直接係 EE 能力表），足以令讀者以為「插件審計冇做」「失敗率冇做」「官方插件旗號都唔開」，同 `lt-enterprise/README.md`（指南自己指定嘅真相源）直接打架。

### 時序與責任（對作者公平）

- 指南寫成時間：`plugin-quickstart.md` 04:14:47、`enterprise-support.md` 04:15:07、`guides/README.md` 04:14:55。
- 推翻上述陳述嘅 EE 重構落地時間：`crates/lt-enterprise/README.md` 05:13、`crates/lt-enterprise/migrations/0002_posting_and_plugin_audit.sql` 05:35、`crates/lt-api/src/routes/enterprise.rs` 05:35、`crates/lt-api/tests/m00_us_008_review_fix3.rs` 05:35。
- 即係話：**呢 7 處陳述在 04:15 寫成嗰刻係真嘅**，係之後併行嘅 US-008 fix3 session 令佢哋過期。**唔係作者造假，亦唔係作者「明知而唔改」**。同一個道理，本輪 6 處指定陳述嘅更新係必要而且做得好。
- 但**今日 tree 收貨就會帶住 7 處同程式相反嘅陳述**，而且指南 §5 自己指明 README 為真相源 → 兩份文件互相矛盾，屬交付品質問題。

### 建議修正文字（作者可直接貼；我只提供文字，**冇改任何檔案**）

| 位置 | 建議改成 |
| --- | --- |
| `plugin-quickstart.md:373` | 「4. **診斷不可把 `null` 當零**：企業診斷已接入 Webhook failure rate（只計**已完成**嘅嘗試；未有完成嘗試時回 `null`，唔代表零失敗）；請同時查投遞日誌及核心 worker 狀態，詳見 [企業支援說明](enterprise-support.md)。」 |
| `enterprise-support.md:55` | 「…**診斷回應中 `webhook.failure_rate=null` 唔係零失敗**。企業診斷已按**已完成**嘅 Webhook 嘗試計算 failure rate（未有完成嘗試時回 `null`）；outbox 本身冇 `failed` 狀態，其 `failed=null` 同樣不可當 `0`。」 |
| `enterprise-support.md:69` | 「…**目前 repository 冇任何官方企業行業插件**（示範插件唔算官方插件）。`official_plugins` 旗號目前 `available=true`；`enabled` 由即時 License 決定（License 未含該 feature 時為 `false`）。」 |
| `enterprise-support.md:88` | 「有效 EE 下提供**九類**已接事件（含會計過帳與插件生命週期：註冊／Token 建立／Token 撤銷）、查詢、CSV／JSON 匯出及 append-only 防線。」 |
| `enterprise-support.md:89` | 「`ops_diagnostics` 已接，並回報**已完成** Webhook 嘗試嘅 failure rate 與完成／失敗筆數（未有完成嘗試時為 `null`）。」 |
| `enterprise-support.md:91` | 「只有 `official_plugins` 邊界；目前 `available=true`，`enabled` 由即時 License 決定。」 |
| `enterprise-support.md:100` | 「`ops:read`；官方插件旗標 `available=true`，`enabled` 由即時 License 決定。」 |

**修完呢 7 行後，A 即刻 PASS。**

### 為何唔判 PASS（我嘅取態）

任務第 5 項要求「冇新過期／假陳述 → 要報」。我報咗，但**冇辦法簽一份今日會講錯 7 個事實嘅文件**。考慮到呢份文件係**企業能力／SLA 對照表**（`:88`／`:89`／`:91` 直接就係 EE 能力表），錯誤方向雖然係低報，但會直接影響對外承諾與 EE 授權邊界嘅描述，亦令指南同佢自己指定嘅真相源（`lt-enterprise/README.md`）自相矛盾。所以 **A 判 FAIL（窄範圍）**，但要講清楚：

- 呢個 FAIL **唔係**因為作者本輪改壞咗嘢——佢本輪 6 處更新全部正確；
- 呢個 FAIL **係**因為同一份交付今日有 7 處陳述同程式相反；
- 修法係**一個檔案、7 行、10 分鐘內**；修完就 PASS。

**如果 coordinator 決定呢 7 行屬併行 US-008 fix3 嘅文件跟進（而非 TECH-402b 範圍），我接受「A 就 6 項指定檢查而言 PASS」嘅判法**——但我唔會喺報告寫「TECH-402b 建議收貨（PASS）」，因為今日 tree 收貨就係帶住 7 處相反陳述。

## 11.7 加項：US-007 **fix4** 嘅 H-1 核實（實際 DB 輸出）

作者已修 H-1（`crates/lt-plugins/migrations/0001_plugins_init.sql`）：`plugin_claim_deliveries` 遇到停用插件／缺 secret 時，唔再 `raise exception`（令成個 claim batch 作廢），而係**只結算嗰筆** → `status='dead_letter'`、`last_error='plugin is inactive or signing secret is missing'`、`next_attempt_at=now()` 然後 `continue`。我**自己起咗隔離 server + 兩個接收端**（自己 schema、自己插件、自己接收端，跑完清理）實測：

**場景**：插件 A（endpoint 恆回 500）＋ 插件 B（正常）；事件 1 → A 失敗／B 成功；然後 `DELETE /api/v1/plugins/A`（停用，`http=204`）；事件 2 → 派送。

```
### PLUGIN_A(deactivated later)=45840be8-c1ca-4a3d-b8ca-eeda17db80e4  PLUGIN_B(healthy)=528abc3d-a617-4587-80e6-c4c312136c25
### EVENT 1 -> A fails 500, B succeeds
### deactivate A
deactivate_http=204
### EVENT 2 -> healthy B only
### REQUIREMENT 2+4: full delivery state (status / attempt_count / next_attempt_at / last_error)
              plugin_id               |   status    | attempt_count |        next_attempt_at        | last_status_code |                   last_error
--------------------------------------+-------------+---------------+-------------------------------+------------------+-------------------------------------------------
 528abc3d-a617-4587-80e6-c4c312136c25 | delivered   |             1 | 2026-12-28 22:13:22.469312+00 |              200 |
 45840be8-c1ca-4a3d-b8ca-eeda17db80e4 | dead_letter |             2 | 2026-12-28 22:08:31.604174+00 |                  | plugin is inactive or signing secret is missing
 528abc3d-a617-4587-80e6-c4c312136c25 | delivered   |             1 | 2026-12-28 22:13:27.564554+00 |              200 |
(3 rows)
### REQUIREMENT 3: how many delivery rows does the DEACTIVATED plugin A have?
 a_rows = 1
### REQUIREMENT 1: healthy plugin B rows + receiver B records
  status   | attempt_count | last_status_code
-----------+---------------+------------------
 delivered |             1 |              200
 delivered |             1 |              200
(2 rows)
{"attempt":1,"received_at":"2026-12-28T22:08:22.482Z","event_id":"46ecec3f-0e81-4cac-9e68-d0655400b300","http_status":200}
{"attempt":2,"received_at":"2026-12-28T22:08:27.569Z","event_id":"54079a7d-abcf-47c4-92a9-5129213e29b6","http_status":200}
### worker error count (batch must NOT be voided)
0
### GUIDE §9 remediation visibility: GET /api/v1/webhooks/deliveries?status=dead_letter
dead_letter_total=1
dead_letter_first_id=b20693f2-7a03-477c-8ab7-7877a9a67008
dead_letter_first_attempt_count=2
dead_letter_first_last_error=plugin is inactive or signing secret is missing
### RESEND of a dead_letter row belonging to a DEACTIVATED plugin (must not error-loop)
  resend target=b20693f2-7a03-477c-8ab7-7877a9a67008
resend_http=200
              plugin_id               |   status    | attempt_count | resend_count |        next_attempt_at        |                   last_error
--------------------------------------+-------------+---------------+--------------+-------------------------------+-------------------------------------------------
 45840be8-c1ca-4a3d-b8ca-eeda17db80e4 | dead_letter |             0 |            1 | 2026-12-28 22:08:36.638427+00 | plugin is inactive or signing secret is missing
### worker error count after resend (must stay 0)
0
```

**逐項對照 coordinator 要求**：

| 要求 | 結果 | 證據 |
| --- | --- | --- |
| ① 1 個停用插件 ＋ 1 個健康插件 → 派一個事件 → **健康插件真 `delivered`** | ✅ | 插件 B 兩筆都 `delivered`／`attempt_count=1`／`last_status_code=200`；接收端 B 真收到兩個**不同** `event_id`（事件 1＋事件 2） |
| ② 停用插件嘅 delivery 有**明確終態**（唔准永遠 `pending`） | ✅ | `status='dead_letter'`（唔係 `pending`），`last_error='plugin is inactive or signing secret is missing'`，`attempt_count=2` |
| ③ 停用插件**唔會收新事件** | ✅ | 停用後插件 A 只有 **1** 筆 delivery（事件 1 嗰筆）；事件 2 冇為 A 開新 delivery |
| ④ 失敗嗰筆**唔會**令成個批次作廢（睇狀態分佈 ＋ `next_attempt_at` 有冇 bump） | ✅ | worker error 數 = **0**（修前係 9）；插件 A 死信嘅 `next_attempt_at` 有 bump（22:08:31）；同一批次入面插件 B 照樣 `delivered`；指南 §9 嘅 `GET /api/v1/webhooks/deliveries?status=dead_letter` 查得到（`total=1`、睇得到 `last_error`）；重送 dead_letter 得 **HTTP 200** 且**冇 error loop**（worker error 仍然 0） |

**結論：H-1 fix4 四項要求全部 PASS ✅**（我上輪揪出嘅 HIGH 已關閉；§5 H-1 可改為「已修復並經實測」）。

**披露**：本輪我**冇重新編譯** EE／CE 測試（預算亦無需），係直接執行作者 05:38 編好嘅 test binary；該 binary 嘅測試係作者自己寫嘅，我另外用程式碼 diff ＋ `lt-enterprise/README.md` 對照做獨立佐證，並另外跑自己嘅 D-2 A/B 同 H-1 實測。

## 11.8 第二輪最終裁定

| 檢查項 | 判定 |
| --- | --- |
| 1. 6 處陳述已更新並與現況一致 | ✅ 6/6 PASS（§11.1） |
| 2. §7 如實（`already_checked` vs `verified` 已解釋） | ✅ PASS（§11.2，實跑逐欄比對一致） |
| 3. 其他已知限制冇被刪 | ✅ PASS（§11.3；D-2／HMAC at rest／非同步／SLA 佔位／官方插件全部仍在） |
| 4. `guides/**` 相對連結 0 broken | ✅ PASS（§11.4：54 links / 5 anchors / 0 broken） |
| 5. 冇新過期／假陳述 | ❌ **FAIL**：7 處 EE 陳述同今日程式相反（§11.6 M-8） |
| 6. D-2 授權陳述與現況一致 | ✅ PASS（§11.5 獨立 A/B） |
| （加項）US-007 fix4 H-1 | ✅ PASS 4/4（§11.7） |

### **A 部分裁定：FAIL（窄範圍：只限 `guides/enterprise-support.md` 7 處 EE 陳述＋`guides/plugin-quickstart.md:373` 1 行，合共 8 行；其餘全部 PASS）**

**唔寫「TECH-402b 建議收貨（PASS）」** —— 今日 tree 收貨會帶住 8 處同程式相反嘅陳述。

**收貨路徑（10 分鐘）**：按 §11.6 表格逐行改 `guides/enterprise-support.md`（7 行）同 `guides/plugin-quickstart.md`（1 行）→ 我重跑 link-check ＋ 逐行對回程式 → **A 即轉 PASS**。技術上冇 blocker，純粹係文字對齊。

**我未做／未能做嘅事（如實披露）**：
- 交付 B 本輪依指示**冇再驗**（上輪 PASS）。
- 本輪**冇跑** `cargo test --workspace`／`cargo test -p lt-api --features ee`／`npm ci`（唔需要）。
- EE 結論用作者已編譯嘅 test binary + 程式碼 diff + 指南自指定真相源三方對照；**冇**自己 build EE。
- 上輪遗留嘅髒檔 `tmp/lt-rev402b-e2e/records.jsonl` 仍在（禁刪檔），請出貨者自行清理。

---

# 附錄：第三輪（最後確認）— 2026-12-29

> **任務**：`task_459acaf8269d`／dispatch `ctx_bfb7cf54e7fa`
> **對象**：作者已改嘅 8 行（`guides/enterprise-support.md:55,69,88,89,91,100` ＋ `guides/plugin-quickstart.md:373`），連同我自己嘅 **其他過期行掃描**。
> **worktree 狀態**：已 rsync 最新（`*-review.md` 除外，本報告保留）。`diff` 確認我 worktree 嘅 `guides/**` 與主工作區 **完全一致**（無差異）。
> **禁區遵守**：本輪**唯一**寫入 repo 嘅檔案仍然係本報告；冇改任何 `guides/**`／`crates/**`／`docs/**`／`README.md`／`plugins/**`／`docker/**`；冇 `git add`／`commit`／`push`／`stash`；冇刪檔；冇跑根 `docker compose`。

## 12.1 ① 8 行逐行對回程式（全部一致 ✅）

| # | 位置 | 指南現時寫住 | 程式真相（我逐個開檔核對） | 判定 |
| --- | --- | --- | --- | --- |
| 1 | `enterprise-support.md:55` | 「企業診斷已按**已完成**嘅 Webhook 嘗試計算 failure rate（未有完成嘗試時回 `null`）；outbox 本身冇 `failed` 狀態，其 `failed=null` 同樣不可當 `0`」 | `crates/lt-api/src/routes/enterprise.rs:490-503`：`select count(*) filter(where a.completed_at is not null)::bigint, count(*) filter(where a.completed_at is not null and (a.status_code is null or a.status_code not between 200 and 299))`；`failure_rate = (completed_attempts > 0).then(|| format!("{:.6}", failed/completed))` → **0 次完成嘗試時回 `null`** ✅；`outbox.failed` 仍係 `Option<i64>` = `None`，`failed_tracking` 字串亦寫明「outbox 本身沒有 failed 狀態」✅ | ✅ |
| 2 | `enterprise-support.md:69` | 「**目前 repository 冇任何官方企業行業插件**（示範插件唔算官方插件）。`official_plugins` 旗號目前 `available=true`；`enabled` 由即時 License 決定（License 未含該 feature 時為 `false`）」 | `routes/enterprise.rs:113-127`：`available: true`（無條件）、`enabled: state.license_validator.is_feature_enabled(feature)`；`crates/lt-enterprise/src/license.rs:84`（CE）→ `false`；`crates/lt-enterprise/src/ee/license.rs:280-287` → `Active｜GracePeriod` **且** license `features` 含該 feature 才 `true` ✅；repo 內確實只有 `plugins/examples/jewelry-gia/`（Apache-2.0 示範）✅ | ✅ |
| 3 | `enterprise-support.md:88` | 「有效 EE 下提供**九類**已接事件（含會計過帳與插件生命週期：註冊／Token 建立／Token 撤銷）、查詢、CSV／JSON 匯出及 append-only 防線」 | `crates/lt-enterprise/migrations/0002_posting_and_plugin_audit.sql:26-31` allowlist **9 個 action**：`auth.login`／`identity.role.updated`／`catalog.product.price_changed`／`inventory.stock_take.approved`／`pos.return.completed`／`accounting.journal.posted`／`plugins.plugin.registered`／`plugins.token.created`／`plugins.token.revoked` ✅（＝「五類」舊值已消失）；查詢＝`GET /api/v1/enterprise/audit-logs`、匯出＝`GET /api/v1/enterprise/audit-logs/export`（CSV attachment，enterprise.rs:267/324/392）✅；append-only 防線＝migration 內 `audit_logs_insert_guard`／`update_guard`／`delete_guard`／`truncate_guard` ✅ | ✅ |
| 4 | `enterprise-support.md:89` | 「`ops_diagnostics` 已接，並回報**已完成** Webhook 嘗試嘅 failure rate 與完成／失敗筆數（未有完成嘗試時為 `null`）」 | `routes/enterprise.rs:416-417` `WebhookDiagnostic { failure_rate: Option<String>, status: String }`；`status` 內容＝`「已接入；{completed} 次已完成嘗試，{failed} 次失敗」` 或 `「已接入；暫無已完成 Webhook 嘗試」` ✅（筆數以 status 字串回報） | ✅ |
| 5 | `enterprise-support.md:91` | 「只有 `official_plugins` 邊界；目前 `available=true`，`enabled` 由即時 License 決定」 | 同 #2（`available: true` ＋ License 決定 `enabled`）✅ | ✅ |
| 6 | `enterprise-support.md:100` | 「`ops:read`；官方插件旗標 `available=true`，`enabled` 由即時 License 決定」 | `routes/enterprise.rs:113` `extensions(("permission" = json!(OPS)))`（OPS＝`ops:read`）✅ ＋ 同 #2 ✅ | ✅ |
| 7 | `plugin-quickstart.md:373` | 「企業診斷已接入 Webhook failure rate（只計**已完成**嘅嘗試；未有完成嘗試時回 `null`，唔代表零失敗）」 | 同 #1 ✅ | ✅ |
| 8 | `plugin-quickstart.md:370`（§10.1 D-2，隨 8 行一併複核） | 「D-2 least-privilege 已落地，但舊 volume 必須重跑 provisioning…會先撤走舊 blanket table ACL，再按表／欄授權；`plugin_secrets` 對 `lt_app` 是零 table grant，`plugins.api_key_hash`、token hash 與一次性 claim token 也不可讀。只更新 SQL 檔不會撤走舊資料庫已存在的 ACL，因此未完成重跑的舊部署不可視為已硬化」 | `docker/runtime-role-grants.sql:22-23` `revoke all on all tables/sequences in schema %I from %I` ✅；`:79` `revoke select(api_key_hash)`、`:83` `revoke select(token_hash)`、`:87` `revoke select(claim_token)` ✅；`:90` 註明 `plugin_secrets` 等零 table grant ✅。**「舊 volume 要重跑」屬實**：authority 只喺 `docker/initdb/01-runtime-role.sh`（Postgres **首次**初始化時行一次）+ `docker-compose.runtime-role.yml` 這個 opt-in override（`docker/RUNTIME_ROLE.md:102`），既有 volume 唔會自動重跑 ✅ | ✅ |

**8/8 一致 ✅**

## 12.2 ② 有冇由低報變高報（冇 ✅）

逐句檢查 8 行嘅措辭方向，**冇一處由「未做」變成「已交付」而其實未驗證**：

- `enterprise-support.md:88` 講「九類已接事件」——九個 action **逐個對得返** 0002 migration 嘅 allowlist（我逐個數，係 9 個，冇多報）；查詢／匯出／append-only 三項亦各自有 route 或 trigger 對應。**冇誇大成「所有事件都審計」**。
- `enterprise-support.md:69`／`:91`／`:100` 只描述**旗號語義**（`available=true` ＋ `enabled` 由 License 決定），**冇**聲稱「已有官方企業插件」；同一行仍然明文寫「**目前 repository 冇任何官方企業行業插件**（示範插件唔算官方插件）」，`:86` 亦保留「官方企業插件另屬 EE，但目前沒有供應」。**供應面冇被誇大**。
- `enterprise-support.md:55`／`:89`／`plugin-quickstart.md:373` 全部保留「只計**已完成**嘅嘗試」「未有完成嘗試時回 `null`，唔代表零失敗」嘅限定——即係**冇**由「null」變成「已保證 0 失敗」或「已保證有數」。`webhook.failure_rate` 嘅上限語氣亦冇誇大成 SLA。
- `plugin-quickstart.md:370` 講「D-2 **已落地**，但舊 volume **必須重跑**」——準確反映「provisioning SQL 係權威且冪等，但既有 ACL 唔會自動撤」；**冇**由「已硬化」變成「所有部署已硬化」。
- §10.2 HMAC at rest、§10.3 非.async、§9 死信／重送、SLA placeholder、SSO／官方插件邊界——**全部原樣保留**。

**結論：方向正確（由過期／低報修正為準確），冇任何一句由低報變高報。✅**

## 12.3 ③ 其他已知限制仍然保留

| 限制 | 位置 | 現況 | 判定 |
| --- | --- | --- | --- |
| D-2 逐表白名單**已生效**，但**舊 volume 要重跑** | `plugin-quickstart.md:370-371`、`enterprise-support.md:56`、`:127` | 三處都寫明「舊 volume 必須／須重跑 provisioning 才會撤走既有 ACL」 | ✅ 寫法正確 |
| HMAC secret at rest 非應用層加密 | `plugin-quickstart.md:371` | 保留，並指明「尚未完成 D-2 權限撤收的舊 runtime 身份」仍可能接觸明文 | ✅ |
| 非同步唔等即時送達 | `plugin-quickstart.md:372`、`enterprise-support.md:56` | 保留 | ✅ |
| SLA 全 placeholder | `enterprise-support.md:26-29`（P1–P4 全 `<待承諾>`）、§4 表格全 `<…>` | 保留（`grep` 仍見 8 處 placeholder 標記） | ✅ |
| 官方插件未有 | `enterprise-support.md:69`、`:86`、`:91`、`:136` | 保留 | ✅ |
| `null` 唔可以當 0 | `enterprise-support.md:55`、`plugin-quickstart.md:373` | 保留 | ✅ |
| SSO 冇現成 OIDC／LDAP | `enterprise-support.md:90` | 保留 | ✅ |
| 診斷／匯出無修改刪除 API | `enterprise-support.md:105` | 保留；程式只有 `GET …/audit-logs` 同 `GET …/audit-logs/export`（enterprise.rs:267/324），**冇** PUT／DELETE route | ✅ |

## 12.4 ④ 自己重跑 link-check

```
total markdown links found      : 54
  relative path links checked   : 54
anchor references checked       : 5
BROKEN (path)                    : 0
BROKEN (anchor)                  : 0
BROKEN total                     : 0
--- NO BROKEN LINKS ---
  guides/README.md: 6 | guides/aws-cdk-deploy.md: 9 | guides/enterprise-support.md: 20
  guides/plugin-quickstart.md: 13 | guides/self-host-5min.md: 6
```

**0 broken ✅**（工具：`/tmp/lt-rev402b-links-main.py`，我自己寫，ROOT＝主工作區 `guides/**`）

## 12.5 ⑤ 其他過期行掃描（我唔止查呢 8 行）

**方法**：① 對 `guides/**` 全檔跑 stale-prone 語句掃描（`未接入|尚未接入|仍未接入|不可用|沒有供應|阻塞|blanket|available=false|M07 未|未接` 等 17 個 pattern），逐個命中人手判；② 把指南內**每一個可核實嘅事實句**拎去對程式碼／OpenAPI／migration／report。

**掃描命中全部人工判讀結果**：`self-host-5min.md:172`（通用免責聲明，✅）、`enterprise-support.md:56/86/127`、`plugin-quickstart.md:162`（§6 腳本內嘅失敗分支 `CORE_DISPATCH_BLOCKED` printf，✅ 應該保留）、`:173`、`:236`、`:370`、`:371`——**冇一個係新嘅過期陳述**。

**逐項事實抽查（12 組，全部 ✅）**：

| # | 指南事實 | 程式／證據 | 判定 |
| --- | --- | --- | --- |
| 1 | 「17 類 v1 事件 Schema」＋ §8 實測列出的 17 行 | `crates/lt-plugins/src/events.rs:7` `EVENT_TYPES` = **17** 個，**次序同指南清單一模一樣**；`plugins/EVENTS.md` 必填欄位表對得上 | ✅ |
| 2 | Scoped Token 4 個 scope | `crates/lt-plugins/src/scopes.rs:6-9`（`catalog:read`／`catalog:custom_fields:write`／`orders:read`／`accounting:post`） | ✅ |
| 3 | §9「共 4 次；backoff 60s、120s、240s，上限 3600s」 | `crates/lt-api/src/dispatcher.rs:13-15` `DEFAULT_BASE_DELAY_SECONDS=60`／`DEFAULT_MAX_DELAY_SECONDS=3_600`／`DEFAULT_MAX_ATTEMPTS=4` | ✅ |
| 4 | §9「HTTP timeout 5 秒」 | 同檔 `:12` `DEFAULT_REQUEST_TIMEOUT_MS=5_000` | ✅ |
| 5 | §9 狀態四態 `pending／failed／dead_letter／delivered` | `crates/lt-plugins/migrations/0001_plugins_init.sql:85` `check(status in('pending','delivered','failed','dead_letter'))` | ✅ |
| 6 | §9「批次只收 1–100 個不重複 ID；不能重送回 409」 | `crates/lt-api/src/routes/plugins.rs:341` description「每批 1..100 個不重複 ID；每筆保留原 event_id，失敗項目回 409 而不假報成功」 | ✅ |
| 7 | §7「`sha256=<64 個小寫 hex>`」「拒絕超過 ±300 秒」 | `crates/lt-plugins/src/signature.rs:9` `sha256={}`；示範插件 `plugins/examples/jewelry-gia/lib.mjs:4-5` `windowSeconds = 300` | ✅ |
| 8 | §6 權限（`ops:read`／`identity:manage`／`audit:read`／`audit:export`） | `routes/enterprise.rs:98,113,153,269,326,441,550` 權限常數逐一對上 | ✅ |
| 9 | §1「管理員 JWT，帳號須有 `plugin:manage`、`plugin:read`」 | `crates/lt-identity/src/permissions.rs:83-84` 兩個權限真實存在；`middleware.rs:233-234` 對應 | ✅ |
| 10 | §1「Node.js 22+」「示範插件冇第三方 npm 依賴」＋ §1 實測 `v22.23.1 / tests 2 / pass 2 / fail 0` | `package.json` `engines.node >=22`、無 dependencies、`Dockerfile` `node:22-alpine`；我**自己重跑** `npm test` → `v22.23.1`、`# tests 2`、`# pass 2`、`# fail 0` | ✅ |
| 11 | 指南提到嘅 **24 條 API path** | 我把指南內所有 `/api/v1/...` 抽出，逐條對 `openapi/openapi.json` 嘅 79 條 path（正規化 `{param}`）：**全部命中**（4 條「MISS」係 shell 變數前綴如 `/api/v1/plugins/$PLUGIN_ID`，非真實 endpoint） | ✅ |
| 12 | §7「SPIKE-502 已完成 13 表／479 個唯一欄位」 | `reports/spike-502-review.md:19`「13 表／479 條經獨立重算完全吻合」；`reports/spike-502/05-evidence-and-limits.md:164,169`「13 表、479 欄，jq 語法驗證通過」 | ✅ |

**冇搵到第 9 處過期陳述 ✅**

## 12.6 第三輪最終裁定

### **A 部分：PASS**
### **B 部分：PASS**（第二輪判定，本輪依指示唔需要再驗；H-1 fix4 已於第二輪實測 4/4 通過並 reply `msg_f9c11b69e023`）

# **TECH-402b 建議收貨（PASS）**（A＋B 皆 PASS）

**收貨理由**：作者三輪修正後，三份指南喺我逐行對回程式、逐個事實抽查、加上自己重跑 link-check（54 links / 5 anchors / 0 broken）之後，**冇再發現任何與程式相反嘅陳述**；已知限制（D-2 舊 volume 要重跑、HMAC at rest、非同步、SLA placeholder、官方插件未有、`null`≠0）全部保留且寫法正確；冇任何一句由低報變高報。

## 12.7 未驗證清單（如實披露）

1. **冇重跑 `cargo test`**：本輪冇跑 `cargo test --workspace`／`cargo test -p lt-api --features ee`／`npm ci`（唔需要；亦已用盡上兩輪預算）。B 之 PASS 沿用第二輪實測（CE 231/231、EE 186/186、fmt、clippy、openapi 0 diff、Redocly valid、frontend 25/25）。
2. **EE 結論以程式碼＋migration＋README 三方對照為主**，本輪冇重新 build EE；EE 行為嘅動態證據（插件生命週期審計行、`failure_rate="0.500000"`、`available=true`）係第二輪我自己執行作者已編譯嘅 test binary 得出（`msg_f9c11b69e023`／本報告 §11.6）。
3. **冇真實 AWS 部署驗證**：指南只描述 CDK 流程，`synth` ≠ live deploy。
4. **冇真實多實例／request timeout 實際生效實測**（承上輪 U-2／U-3）。
5. **SPIKE-502「13 表／479 欄」係引用獨立 review 報告嘅重算結論**，我本輪冇自己重算 `mapping.json`。
6. **冇跑根 `docker compose`**（明令禁止），所以 `docker/initdb/01-runtime-role.sh` 只喺**全新 volume** 首次初始化時行一次、既有 volume 唔會自動重跑呢點，係由 `docker/RUNTIME_ROLE.md` ＋ initdb 腳本位置推出，**未做真實舊 volume 重建演練**。
7. **SLA 數字仍然係 placeholder**（由商務／法務填寫），唔係我驗證範圍。
8. **指南 §7 嘅 `recorded_at`／`product_id` 每次執行不同**（文件用佔位），第二輪已逐欄比對過欄位名／次序／值一致。
