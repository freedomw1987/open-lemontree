# M00-US-008 企業版邊界／Audit Log／運維診斷（M08）— 獨立驗證 review

- **Reviewer**：Orca 獨立 reviewer（**未參與實作**）
- **Branch / Worktree**：`freedomw1987/review-us-008` ／ `/Users/apple/orca/workspaces/open-lemontree/review-us-008`
- **Baseline**：`/tmp/lt-base-us-008/`
- **環境**：`TEST_DATABASE_URL=postgres://lemon:***@127.0.0.1:5433/lemon`（照抄，未改）
- **Reviewer 唯一寫入**：`reports/M00-US-008-review.md`；輔助檔全部喺 `/tmp`（`/tmp/lt-rev008-*`）。**冇改任何 code／migration／測試／docs／prototype／openapi.json／web-admin／README／ENGINEERING／docker-compose／.env／guides／pos-terminal／infra**；**冇 `git add`／`commit`／`push`／`stash`；冇刪檔**（`git status` 與開工時一致）。

---

## 0. 結論

**outcome = failed（有條件）**

交付嘅骨架同大部分機制係真嘅、可以落地：CE／EE 真係分開編譯、Ed25519 離線簽名真係由**我自己嘅 keypair** 簽出並被真 `lt-server` 接受、Audit Log 五類事件真係寫入真 DB、append-only 喺 owner 同 runtime 兩個層面都真係 raise、去敏掃描零命中、診斷數字全部對得返真 DB、授權匯入真係即時生效。

但有 **2 條 HIGH** 令 DoD 唔能夠簽收：

1. **EE 授權過期後永不降級** — `EeLicenseValidator` 只喺 `install()` 評估一次並快取，過期嘅 License 喺 process 生命週期內**永遠**保持 `active`，EE 端點繼續 200、Audit Log 繼續寫入。AC-4「超過寬限期只停用 EE 進階功能」同 README §1/§5 嘅承諾都唔成立。**呢個係商業授權 enforcement 嘅核心失效。**
2. **M08-1 只守住「單據完成」，守不住「分錄」** — runtime DB 身份可以提交一筆**已過帳、冇對應單據**嘅 journal（1101 借 200／4001 貸 200），令應收同收入賬真係多咗一筆。DoD 講明「現金單不得經 runtime 受控通道偽記到 1101 應收」，實際上應收賬真係多咗 200。

另有 3 條 MEDIUM（審計通道可偽造行、來源 IP 從來唔係真實 IP 且可由 client 填寫、runtime 可寫壞 POS 單行使整個訂單列表 500）同 3 條 LOW。

---

## 1. 全量測試（我自己重跑）

`cargo test --workspace`（預設 CE build，第 1 次／上限 2 次）：

```
test result: ok. 192 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

逐 binary（節錄，完整喺 `/tmp/lt-review-008-workspace-tests.log`）：

| binary | passed | binary | passed |
|---|---|---|---|
| lt-api `api` | 5 | `m00_us_005a` | 20 |
| `error_envelope` | 3 | `m00_us_005a_review` | 18 |
| `m00_us_001` | 8 | `m00_us_006` | 18 |
| `m00_us_002` | 9 | `m00_us_006_review_fixes` | 1 |
| `m00_us_003` | 12 | `m00_us_008` | 0（CE build，`#![cfg(feature="ee")]`） |
| `m00_us_004` | **18** | `m00_us_008_ce` | 1 |
| `m00_us_010` | 14 | `m00_us_008_hardening` | 3 |
| `m00_us_010_provisioning` | 2 | `m00_us_010_review_fixes` | 10 |
| `m00_us_010_shell_provisioning` | 1 | `role_guard` / `server_startup` | 0 / 3 |
| lt-core `core` | 6 | lt-catalog `csv_io` | 3 |
| lt-enterprise `enterprise` | 3 | lt-events `events` | 4 |
| lt-foundation `auth`/`config`/`setup` | 4/8/8 | lt-inventory / lt-pos / lt-accounting | 2/3/3 |

**無回歸驗證（比數字更硬嘅證據）**：逐檔 `cmp` 全部既有測試檔 vs baseline — **唯一有差異嘅係 `crates/lt-api/tests/common/mod.rs`（+3 行，加 `lt_enterprise::migrate`）**；其餘既有測試檔 **逐位元組相同** → 既有測試數不可能改變。實測對得上既有基準：M04 `m00_us_004` = **18** ✅、M05 `m00_us_010` 組 = 14+2+10+1 = **27** ✅、M06 `m00_us_005a` 組 = 20+18 = **38** ✅、M06-import `m00_us_006` 組 = 18+1 = 19 ✅。**M09（lt-purchasing）唔喺呢個 worktree，無法核對 → 見 §5 未核對清單。**

EE feature 測試（另計）：
- `cargo test -p lt-enterprise --features ee` → `enterprise` 3/3、`license_ee` 3/3（`m08_offline_verification_makes_no_network_connection`、`m08_license_issue_verify_tamper_and_grace_boundaries`、`m08_issuer_binary_emits_a_real_license_accepted_by_the_offline_verifier`）✅
- `cargo test -p lt-api --features ee` → `m00_us_008` **5/5**、`m00_us_008_ce` 1/1、`m00_us_008_hardening` 3/3 ✅（完整輸出 `/tmp/lt-review-008-ltapi-ee.log`）
- `cargo fmt --all --check` → exit 0；`cargo clippy --workspace --all-targets -- -D warnings` → 0 warning；clippy 加 `--features ee` → 0 warning
- 前端：`npm ci`（1 次）→ `npm test` 15/15、`npm run typecheck` / `lint` / `build` 全綠

---

## 2. AC／DoD 對照表

| # | 條目 | 判定 | 實測依據 |
|---|---|---|---|
| AC-1 | CE／EE 授權驗證與 Feature Flag | ⚠️ **部分** | CE build 實測：EE 端點 402 `EE_LICENSE_REQUIRED`、features 全 `enabled=false`、CE 審計 **0 行**；EE build 匯入有效 License → **即時** `state=active`、`/diagnostics` 由 402 變 200。但**過期唔會自動降級**（見 HIGH-1） |
| AC-2 | 不可篡改 Audit Log | ⚠️ **部分** | 五類事件全部真寫入真 DB（actor／email／UTC 時間／source IP／entity／before-after／request_id 齊）；`from`/`to`/`actor_id` 篩選正確；CSV 匯出與 DB **逐 id 完全一致**；owner 同 runtime 嘅 INSERT/UPDATE/DELETE/TRUNCATE 全部真 `ERROR:`。**但受控通道可偽造審計行**（MEDIUM-1），**source IP 唔係真實 IP**（MEDIUM-2） |
| AC-3 | 運維診斷與安全備份指引 | ✅ **通過** | 診斷數字全部對得返真 DB（migration_versions 逐個 module 對得上、outbox pending=24 = 真實未 publish 行數、connections 對得上 `pg_stat_activity`）；`webhook.failure_rate = null`、`outbox.failed = null`（**冇假 0**）；備份指引 `destructive_command_executed=false`，只出 `pg_dump`／`pg_restore --list`／sha256 指引字串，**冇執行任何指令**；去敏掃描零命中 |
| AC-4 | 過期優雅降級不鎖死核心業務 | ❌ **不通過** | 過期 License 下：POS 開單 **201** ✅、歷史查詢 200 ✅、審計零寫入 ✅、啟動唔中止 ✅、EE 端點 402 ✅。**但安裝時有效嘅 License 過期後唔會降級**（HIGH-1）——即係 AC-4 嘅「停用 EE」一半係假嘅 |
| DoD-1 | CE／EE 隔離、零循環依賴 | ✅ **通過** | `default = []`、`ee = ["dep:base64","dep:ed25519-dalek","dep:rand_core"]`；CE `cargo tree -e features` **冇** `ed25519-dalek`（只有其他依賴帶嘅 transitive `base64`，README §1 已誠實註明）；EE build 先有；`lt-enterprise` **零** `lt-api` 依賴 |
| DoD-2 | 非對稱簽名離線驗證 | ✅ **通過** | **我自己**用 Python `cryptography` 生成 Ed25519 seed → 交作者嘅 `lt-license-issue` 簽 → 簽出嘅 License 用**我自己獨立推導**嘅 public key 驗過 → 真 `lt-server`（EE build）用我簽嘅 License 啟動，`/health` 200、`/enterprise/status` 回 `tier=EE / state=active`。篡改／過期／錯公鑰三種都 fail-closed（422 + 保持 CE）。`lt-enterprise` 依賴表**冇任何 HTTP client** |
| DoD-3 | append-only 審計表＋服務層＋查詢／匯出整合測試 | ⚠️ **部分** | 表與服務層、測試齊全；但 append-only **只擋 direct DML**，受控通道可偽造（MEDIUM-1） |
| DoD-4 | 診斷端點敏感資訊過濾測試 | ✅ **通過** | 見 §3.6 |
| DoD-5 | CE vs EE 邊界與 SLA 接入文件 | ⚠️ **部分** | `crates/lt-enterprise/README.md`（109 行）確實係一份可交嘅邊界＋SLA 清單，**冇假稱六類事件全部完成**（明寫「未接：插件註冊」）。但 §1／§5 嘅降級承諾、§7 嘅護欄描述同實測有落差（LOW-2／LOW-3） |

---

## 3. 十五項必查項目逐項結果

### 3.1 全量測試重跑 → ✅（見 §1）
### 3.2 AC-1 CE/EE Cargo-feature isolation（402/403、`EE_LICENSE_REQUIRED`、即時匯入）→ ✅（過期自動降級部分 ❌，見 HIGH-1）

實測（真 `lt-server`，唔係 unit test）：

| 情境 | 端點 | 結果 |
|---|---|---|
| CE build（新 schema `lt_rev008_ce`） | `/enterprise/diagnostics` | **402** `EE_LICENSE_REQUIRED`「CE build 不包含 EE License 實作；核心功能不受影響。」 |
| CE build | `/enterprise/audit-logs`、`/backup-guide` | **402** 同上 code |
| CE build | `/enterprise/status`、`/features` | 200，`tier=CE / state=unlicensed`，features 全 `enabled=false` |
| CE build | 登入後 `audit_logs` 行數 | **0**（CE Hook 零寫入 ✅） |
| CE build | `POST /enterprise/license`（有效 License） | 402「CE build 不包含 EE License 實作」——CE build 根本冇編入 Ed25519 |
| EE build + 過期 License | `/diagnostics`、`/audit-logs`、`/backup-guide` | **402** `EE_LICENSE_REQUIRED` ✅ |
| EE build + 過期 License | `/status` | 200 `tier=CE / state=expired` ✅ |
| EE build + **無效** License（篡改／錯公鑰） | 啟動 | `WARN EE License 無效，按 CE 模式繼續啟動`，`/health` 200，**process 唔中止** ✅ |
| EE build + 篡改／錯公鑰 | `POST /enterprise/license`（有效 License） | **200**、`state=active` 即時啟用 ✅（無「未授權就無法授權」死鎖） |
| EE build + 錯公鑰 | 匯入同一張 License | **422**「License 驗證失敗，已維持 CE 模式：license signature verification failed」 ✅ fail-closed |
| 有效 License（admin） | `POST /enterprise/license` | 200 `verified=true`、`state=active`、`features` 齊 → `/diagnostics` 由 402 變 **200** ✅ **即時生效，唔使重啟** |

### 3.3 Ed25519（DoD-2，自己簽、自己驗）→ ✅

- **我自己嘅 keypair**：`/tmp/lt-rev008-seed.bin`（0600，32 bytes，由 Python `cryptography` 產生，**從未印出過**）→ 派生 public key `2yRO+vC6hjU19ox6lzbl2vcffWEwx1jD1UUCNOYsGr4=`。
- 用我個 seed 餵作者嘅 `lt-license-issue` binary → 佢簽出嘅 License，**用我自己獨立推導嘅 public key** 驗得過（作者冇可能偷看過我個 seed）。
- 真 `lt-server`（EE build）用**我簽嘅 License** 啟動：`/health` 200；`/enterprise/status` → `tier=EE / state=active / license_id=LIC-REVIEW-TOOL-001`。
- **Payload 欄位**：`version=1, tier, features[], organization, issued_at, expires_at, license_id` — 我自己簽嗰張同 server 讀到嘅完全一致。
- **±1 秒邊界**（API 層，用我簽嘅 License、grace=0）：過期前 1.4 秒匯入 → `state=active`；過期後 2.6 秒再匯入同一張 → `state=expired` ✅ 邊界邏輯正確。
- **篡改**：base64 payload 中段改一個字元 → 匯入 422、保持 CE；啟動時同一張 → WARN + 繼續 ✅
- **零網絡**：`lt-enterprise` 嘅依賴表 **冇** `reqwest`／`hyper`／`isahc`／`ureq`／任何 HTTP client；`src/ee/**` 亦冇 socket 呼叫 ✅
- **私鑰不入回應／AppState Debug／日誌**：`AppState` 手寫 `Debug`（`crates/lt-api/src/state.rs:83-96`）恆印 `"<redacted>"` ✅

### 3.4 AC-4 優雅降級（含真 `lt-server` 啟動）→ ⚠️（過期安裝嘅 License ❌ / 其餘 ✅）

過期 License（`expires_at` = 60 日前，`LT_EE_LICENSE_GRACE_DAYS=0`）server（真 binary、真 schema `lt_rev008`）實測：

| 檢查 | 結果 |
|---|---|
| 啟動 | ✅ 唔中止、`/health` 200 |
| `POST /pos/checkout`（現金） | ✅ **201**（核心業務冇被鎖死） |
| `GET /pos/orders/{id}`、`/accounting/trial-balance`、`/inventory/stock`、`/catalog/products` | ✅ 全部 200 |
| 審計寫入 | ✅ 過期狀態下登入**冇**新增 audit 行（行數維持 7） |
| EE 端點 | ✅ 402 `EE_LICENSE_REQUIRED` |
| **安裝時有效、之後過期** | ❌ **唔降級** → HIGH-1 |

### 3.5 AC-2 Audit Log → ⚠️（見 MEDIUM-1／MEDIUM-2）

**五類事件（全部真寫入真 DB，唔係 mock）**：

```
 action                        | entity_type   | count
 auth.login                    | user          | 9
 catalog.product.price_changed | product       | 2
 identity.role.updated         | role          | 2
 inventory.stock_take.approved | stock_take    | 1
 pos.return.completed          | sales_return | 1
```

**每行欄位**（實測一條 `auth.login`）：`actor_id`、`actor_email`、`occurred_at`（UTC）、`source_ip`、`entity_type`/`entity_id`、`before_snapshot`／`after_snapshot`、`request_id` 齊全；`auth.login` 嘅 snapshot **冇** password／hash（只有 id/name/role/email/organization_id）。

**篩選**（用正確參數名）：`from=…&to=…` 收窄到 1 分鐘 → total=1；`actor_id=<admin uuid>` → 16；`actor_id=00000000-…` → **0**；`from=2027-01-01` → 0；`to=2020-01-01` → 0 ✅

**CSV 匯出 == DB**：匯出 CSV（`content-type: text/csv; charset=utf-8`、`content-disposition: attachment; filename=audit-logs.csv`）逐 id 同 `select … from audit_logs where occurred_at between …` 對帳 → **ids match: True**、行數一致 ✅

**append-only（真 ERROR，唔係我轉述）**：
- runtime 身份 `SET SESSION AUTHORIZATION lt_app`：`INSERT` → `ERROR: permission denied for table audit_logs`；`UPDATE`／`DELETE`／`TRUNCATE` 同樣被拒
- owner 身份（`lemon`）：`INSERT` → `ERROR: direct audit log writes are forbidden; use append_audit_log(jsonb)`；`UPDATE`／`DELETE` → `append-only`；`TRUNCATE` → `append-only` ✅
- ACL 實測：`audit_logs` relacl = `lt_app=r`（**只有 SELECT**）✅

**⚠️ 但「冇假行」呢點唔成立**：runtime 身份成功呼叫 `append_audit_log(jsonb)`，寫入一條**完全捏造**嘅 `catalog.product.price_changed`（source_ip `6.6.6.6`、after `{"price":"999999.00"}`、冒認 `admin@lemon.test`）→ 表由 6 行變 7 行。詳見 MEDIUM-1。

**CE 零行** ✅（CE build 新 schema，登入後 `audit_logs` = **0** 行）

### 3.6 AC-3 診斷與去敏 → ✅

**診斷數字全部對得返真 DB**：
- `migration_versions` = accounting 3 / catalog 1 / enterprise 1 / foundation 1 / identity 1 / inventory 5 / pos 4 → 同 `max(version)` 逐個 module 對得上 ✅
- `outbox.pending` = 24 → 真實 `select count(*) from outbox_events where published_at is null` = **24** ✅
- `outbox.failed` = **null**（附 `failed_tracking`：明講「絕不以假 0 表示」）✅
- `webhook.failure_rate` = **null**、`status` = 「未接入（M07 未落地）」✅ **冇假 0**
- `database.connections` = 8 → 對得上 `pg_stat_activity`（我 psql 連線時變 9）✅

**去敏掃描（自己跑，唔係轉述）**：對 8 個 EE／核心端點嘅 response + header（`/health`、`/status`、`/features`、`/diagnostics`、`/audit-logs`、CSV export、`/backup-guide`、`/auth/me`、401／403 錯誤信封）做形狀掃描：

```
連線字串 postgres(ql)://…          hits = 0
password / api_key / apikey / api-key / argon2 / $2b$   hits = 0
"secret" / "hmac"                              hits = 1 / 1  → 只係 sensitive_fields 說明字串
DATABASE_URL                                   hits = 1      → 只係備份指引嘅 "$DATABASE_URL" 佔位符
長度 ≥ 24 嘅不透明字串                                → 全部係 UUID
```

6 個 server log 一掃：`connstr=0 password=0 secret=0` ✅

**備份指引非破壞性**：`destructive_command_executed=false`；steps 只係 `pg_dump --dbname="$DATABASE_URL" --format=custom`、`pg_restore --list`、`sha256sum` 指引字串，**API 冇執行任何指令** ✅

### 3.7 DoD-1 README 誠實 → ⚠️

`crates/lt-enterprise/README.md` 逐條對：
- §1 Cargo 隔離表：「其他基礎依賴可能帶同名 transitive package」——**誠實**（我實測 CE tree 真係有 transitive `base64`，但冇 `ed25519-dalek`）✅
- §2 `OfficialPlugins` 標明 `available=false`、M07 未接入 ✅（但 API 實際回 `enabled=true` → LOW-1）
- §4 **明寫**「未接：插件註冊（待 M07 成果接入）」「本交付沒有假稱六類全部完成」✅ **誠實**
- §5 `failed=null`／`failure_rate=null`「不以假 0 冒充」✅ 誠實
- §6 grant 表與 DB **逐項對得上**，並明寫 M07／M09 函式「不在本 worktree，沒有臆測函式名或寫入假 grant」✅ **誠實**
- ❌ §1「降級：超過寬限期只停用 EE」、§4「CE／過期 License 的 Hook 是零寫入 No-op」同實測不符（HIGH-1）
- ❌ §7 只寫「單據保持 pending」，冇講偽造分錄已過帳（HIGH-2）

### 3.8 M08-1 POS 資金綁定 → ⚠️（守住了單據，冇守住分錄）

**① runtime 身份偽造成「現金單記成 1101」→ 真 ERROR**（我自建 SQL，`/tmp/lt-rev008-m081.sql`，`SET SESSION AUTHORIZATION lt_app`）：

```
=== M08-1 D: 以 runtime 身份嘗試完成該筆現金單（必須 raise） ===
ERROR:  POS funding debit must use only payment account 1001 for total 200.0000
CONTEXT:  PL/pgSQL function pos_assert_funds_binding() line 41 at RAISE
SQL statement "update sales_orders set status='completed',paid_total=total,journal_entry_id=p_journal_entry_id where id=p_id"
PL/pgSQL function pos_complete_sales_order(uuid,uuid) line 68 at SQL statement
```
單據 `status` 保持 `pending`、`journal_entry_id` 保持 NULL ✅

**② 正路三種付款方式仍然成功**（真 HTTP API）：cash **201**、bank **201**、credit **201**；DB 對帳：

```
 method | status   | code | side  | amount  | party_id
 bank   | completed| 1002 | debit | 200.0000|
 cash   | completed| 1001 | debit | 200.0000|
 credit | completed| 1101 | debit | 200.0000| 527087b2-1018-4ccf-8ac6-c8368b9450b1
 credit | completed| 4001 | credit| 200.0000|
```

**③ `credit` 時 `party_id` == 客戶** ✅（order_client == pay_client == 客戶 uuid，`party_type=client`）

**④ 舊 migration `0001`–`0003` 逐位元組相同**（`cmp` + `md5`）：
```
IDENTICAL 0001_pos_init.sql / 0002_pos_hardening.sql / 0003_pos_write_invariants.sql
e3b7e0683809708a8b210fbe7b429bd8 / c9d68481047b2164c0e638340ba02f74 / 8c9a7fbd59e8fc60b06fa1447ddc1dcb（baseline 與現況一致）
```
只有新增 `0004_pos_funds_binding.sql`（56 行）；其他 crate 嘅 migration **零變**（`diff -rq` 只出現 `Only in crates/lt-enterprise: migrations` 同 `0004_pos_funds_binding.sql`）

**⑤ POS 既有測試仍綠** ✅（`m00_us_005a` 20、`m00_us_005a_review` 18、`m00_us_006` 18、`m00_us_006_review_fixes` 1）

**⚠️ 但見 HIGH-2**：上面 ① 嘅 `append_journal` 係**獨立 autocommit** statement，已經 committed。

### 3.9 M08-2 grant sweep／`has_function_privilege`／`SET SESSION AUTHORIZATION lt_app`／無虛構函式 → ✅

我喺真 schema 逐個 SECURITY DEFINER 函式掃：
```
append_audit_log(jsonb)                          lt_enterprise_definer    lt_app EXECUTE = t
append_journal(uuid,uuid,date,...,jsonb,uuid)    lt_accounting_definer   t
reverse_journal(uuid,uuid,uuid,text,text)         lt_accounting_definer   t
append_stock_ledger(uuid,...)                     lt_inventory_definer    t
set_stock_transfer_status(uuid,text)              lt_inventory_definer    t
set_stock_take_status(uuid,text)                  lt_inventory_definer    t
pos_insert_order / pos_set_sale_line_cogs / pos_complete_sales_order /
pos_cancel_sales_order / pos_insert_sales_return / pos_insert_sales_return_line /
pos_restore_sale_line_quantity / pos_set_return_journal / pos_update_order_refunded   lt_pos_definer  全部 t
```
= **15 條，全部存在、全部 runtime 有 EXECUTE**，同 `docker/runtime-role-grants.sql` 逐項對得上，**冇任何 M07／M09 虛構函式名** ✅（README §6 亦係�樣寫）。`docker/**` 對 baseline **只有 `runtime-role-grants.sql` 一個檔案有差異**（其餘 `docker/` 檔案 byte-identical）✅

### 3.10 契約（security／x-permission／狀態碼／401-403 零改動／text/plain／分頁／gen-openapi／Redocly）→ ✅

- 7 條 enterprise operation 全部有 `security: [{bearerAuth: []}]` + `x-permission`（`ops:read`×4、`audit:read`、`audit:export`、`identity:manage`）✅
- **狀態碼可達**：有效 License + 冇權限 → **403 `AUTH_SCOPE_DENIED`**；有效 License + 有權限 → 200；冇 License → **402 `EE_LICENSE_REQUIRED`**；冇 token → **401 `UNAUTHORIZED`**；壞 License → **422 `VALIDATION_ERROR`**。四者互不混淆 ✅
- **401／403 零改動**：無 token 打 `POST /enterprise/license` → 401；非管理員（`Rev Auditor` 角色，只有 product:read/write + stock:read）打 `POST /enterprise/license` → 403，**License 狀態維持不變**（之後仍係 admin 匯入嗰張 active）✅
- **冇 text/plain**：全 repo 只有註解同測試字串提到 text/plain，冇任何回應係 text/plain ✅
- **分頁上限**：`page_size=101`／`page_size=0`／`page=0`／`page=1000001` → 全部 **400 `INVALID_PAGINATION`**；`page=1000000&page_size=100` → 200；`page=abc` → 400 ✅
- **`gen-openapi` diff = 0**（CE build 同 `--features ee` 兩次都係 0）✅
- **Redocly lint**：`Woohoo! Your API description is valid.`（8 個 warning，無 error）✅

### 3.11 共享面回歸（byte-level diff）→ ✅

| 檔案 | 性質 |
|---|---|
| `crates/lt-api/src/middleware.rs` | **純新增**：+3 個權限常數、+7 條 `ProtectedRoute`；**冇放寬任何既有權限**、冇改既有條目 |
| `crates/lt-identity/src/permissions.rs` | **純新增**：admin 角色 +`audit:read`、`audit:export`（並把 `ops:read` 說明改寫）；**冇移除任何權限碼** |
| `crates/lt-api/tests/common/mod.rs` | +3 行（`lt_enterprise::migrate`）——**唯一被改嘅既有測試檔**，只會加表唔會改既有斷言 |
| `crates/lt-api/src/routes/{auth,catalog,identity,inventory,pos}.rs` | 只加 audit hook 接線 |

### 3.12 審計覆蓋誠實 → ✅（除 LOW-1）
五類已接 + 插件註冊**明寫未接**，UI 亦有 `M07 未接入` 分支 ✅

### 3.13 fake-green 掃描 → ✅
全 repo（排除 `target/`）：`#[ignore]` **0**、`assert!(true)` **0**、`todo!()`／`unimplemented!()` **0**、`#[should_panic]` **0**、`#[allow(...)]` 只有 2 個測試 helper 嘅 `#[allow(dead_code)]`（皆為既有）✅

### 3.14 forbidden-zone diff vs `/tmp/lt-base-us-008/` → ✅
`docs/**`、`prototype/**`、`README.md`、`ENGINEERING.md`、根 `docker-compose*.yml`、`.env*`、`guides/**`、`infra/**`、`.github/**`、`pos-terminal/**` **全部 byte-identical**；`docker/**` 只有 `runtime-role-grants.sql` 差異；`openapi/openapi.json` 有差異但**係 generator 產出（diff=0）**，屬作者合法更新 ✅

---

## 4. Findings（按嚴重度）

### 🔴 HIGH-1 — EE 授權過期後永不降級（`is_feature_enabled` 只讀 install 時快取）

- **位置**：`crates/lt-enterprise/src/ee/license.rs:236-250`（`install`）、`:215-221`（`is_feature_enabled`）、`:198-203`（`snapshot`）
- **重現**：
  1. 我自己簽一張 `expires_at = now + 45s` 嘅 License；
  2. `LT_EE_LICENSE_GRACE_DAYS=0` 起真 `lt-server`（port 18084）；
  3. 等到 `expires_at` 之後 2 分 27 秒再查狀態。
- **實際輸出**：
  ```
  T_check 17:41:59Z  (license expires_at 17:39:32Z, grace_days=0)
  GET /api/v1/enterprise/status  → 200
  {"tier":"EE","state":"active", ... "features":["offline_license","audit_log","ops_diagnostics","sso","official_plugins"]}
  GET /api/v1/enterprise/diagnostics → 200
  GET /api/v1/enterprise/audit-logs   → 200
  audit_logs 行數 8 → 9（過期後仍然寫入新審計行）
  ```
- **根因**：`install()` 用 `verify_license()` 評估一次並把 `LicenseStatus` 存入 `current`；之後 `is_feature_enabled()`／`status()` 只讀呢個快照，**從來唔會再調 `evaluate_payload_at(payload, now, grace_days)`**。`evaluate_payload_at` 純函式本身正確（API 層 ±1 秒邊界實測通過），錯喺 wiring。
- **影響**：
  - AC-4「超過寬限期只停用 EE 進階功能」**唔發生**；
  - 審計日誌喺過期後**繼續寫入**（README §4 宣稱「過期 License 的 Hook 是零寫入 No-op」唔成立）；
  - 續約提示（`renewal_required`）**永遠唔會翻轉**，管理台亦唔會出續約 banner；
  - **商業授權 enforcement 失效**：唔重啟 process 就永遠唔降級（正常部署正正就係長跑）。
- **修正**：`EeLicenseValidator` 保留 `payload` + `public_key`，`is_feature_enabled()`／`status()` 每次（或至少每次 `now` 跨過 `expires_at`／`grace_end` 邊界時）重算 `evaluate_payload_at`；`renewal_required` 亦要跟住重算。

### 🔴 HIGH-2 — M08-1 護欄只擋「單據完成」，runtime 身份仍可提交已過帳嘅偽造分錄（應收／收入被扭曲）

- **位置**：`crates/lt-pos/migrations/0004_pos_funds_binding.sql:41`（trigger 只喺 `sales_orders` pending→completed 觸發）；`docker/runtime-role-grants.sql:24-27`（`lt_app` 持有 `append_journal` EXECUTE）
- **重現**（我自建 SQL，`/tmp/lt-rev008-m081.sql`）：
  1. 正路開一張 pending 現金單；
  2. `SET SESSION AUTHORIZATION lt_app`；
  3. `append_journal(... 1101 debit 200 / 4001 credit 200 / 5101 debit 20 / 1201 credit 20 ...)`（獨立 statement、autocommit）；
  4. `pos_complete_sales_order(order_id, journal_id)` → 被擋。
- **實際輸出**：
  ```
  ERROR:  POS funding debit must use only payment account 1001 for total 200.0000   ← 單據守住 ✅
  但 journal 已 committed：
   id | memo               | source_type | status  | idempotency_key
   ad35dfc7-… | forged cash as AR | pos_sale | posted | rev008-forged-cash-as-ar
   1101 | debit  | 200.0000 | party_id = 527087b2-…（客戶）
  ```
  並在 API 端可見：
  ```
  GET /api/v1/accounting/trial-balance → 1101 應收帳款 period_debit = 400.0000（真單只有 200）
  GET /api/v1/accounting/accounts/1101/ledger → 兩行：JE-1005「POS sale SO-1F9430283CCF」＋ JE-1006「forged cash as AR」
  ```
- **影響**：DoD 講明「現金單不得經 runtime 受控通道偽記到 1101 應收」——**實際上應收同收入真係多咗一筆**，只係冇對應單據（`sales_orders.status` 仍 `pending`）。正路 API 因為成個流程喺同一個 transaction（`crates/lt-pos/src/repository.rs` `checkout_in_tx`）所以會 rollback；但 M08-1 正正新 grant 咗 `append_journal`／`pos_*` 俾 runtime 身份，繞過 API 即可落地。
- **修正**：三者擇一 ——（a）`append_journal` 對 `source_type='pos_sale'` 強制要求對應一張 `pending` 單且 `source_id` 一致；（b）由 `pos_complete_sales_order` 內部自己過帳，唔好分開兩個 statement；（c）把 0004 嘅資金綁定檢查搬入 `append_journal`（或一個兩者都必須行過嘅 definer 函式）。

### 🟠 MEDIUM-1 — Audit Log 受控通道信任 caller：runtime 身份可偽造 append-only 審計行

- **位置**：`crates/lt-enterprise/migrations/0001_audit_logs.sql:62-125`（`append_audit_log` **冇**綁 `session_user` ↔ `actor_id`）、`:35`（trigger 只驗 `current_user = 'lt_enterprise_definer'`）
- **重現**：`SET SESSION AUTHORIZATION lt_app` → `select append_audit_log(jsonb_build_object('action','catalog.product.price_changed','actor_id',<admin>,'actor_email','admin@lemon.test','source_ip','6.6.6.6','before_snapshot',…,'after_snapshot','{"price":"999999.00"}'))`
- **實際輸出**：
  ```
  append_audit_log = 6e8d13e7-04bb-405e-8fab-01b6cfe43ba6   ← 成功
  audit_logs 由 6 行 → 7 行，新行：
   catalog.product.price_changed | product | d0ea3bb7-… | 6.6.6.6 | admin@lemon.test | {"price": "999999.00"}
  ```
- **影響**：AC-2 嘅「不可篡改」只對 direct DML 成立；受控通道可以**捏造任何已生效 org 成員**嘅審計事件（例如假裝 admin 改咗價），令審計軌跡變成「有圖無真相」。同 `reports/M00-US-005a-review.md` §12 NEW-MEDIUM-1（受控通道本身成為後門）同類。觸發條件係 runtime DB 憑證外洩／app 被攻陷——正正係審計日誌要防嘅情境。
- **修正**：`append_audit_log` 用 `session_user`（或由連線層注入、runtime 不可改嘅 actor context）同 `p_event.actor_id` 綁定；actor 來源應由 server 端（連線層）提供，唔好靠呼叫者自己填 `actor_id`。

### 🟠 MEDIUM-2 — Audit Log 嘅 `source_ip` 從來唔係真實來源 IP，而且係 client 可寫入

- **位置**：`crates/lt-api/src/audit.rs:16-32`（只讀 `x-forwarded-for` / `x-real-ip`，否則 `"unknown"`；無 trusted-proxy 判斷）；`crates/lt-api/src/bin/server.rs:121`（`axum::serve(listener, router)` **無** `into_make_service_with_connect_info`，server 根本冇 peer address）
- **重現 / 實際輸出**：
  - 唔帶 header → `source_ip = "unknown"`；
  - 帶 `X-Forwarded-For: 10.9.9.9` → `source_ip = "10.9.9.9"`（逐字保存，無任何可信 proxy 判斷）。
  - 16 行審計實測分佈：`unknown` × 13、`10.9.9.9` × 1、`198.51.100.77` × 1、`6.6.6.6` × 1 —— **冇一行係真實 peer IP**（3 行非 unknown 全部係我自己（或偽造）送入嘅 header）。
- **影響**：AC-2 要求記錄來源 IP，但真實流量記錄唔到；反過來攻擊者可以隨意填 IP，令審計行嘅 IP 欄位失去證據價值。
- **修正**：`axum::serve` 改用 `into_make_service_with_connect_info::<SocketAddr>()`，peer address 做預設值；只有 request 來自已知 trusted proxy 時才採信 `X-Forwarded-For`。

### 🟠 MEDIUM-3 — runtime 身份可寫壞 POS 單行，令**整個** POS 訂單列表 500（核心歷史查詢受阻）

- **位置**：`crates/lt-pos/src/repository.rs:143-148`（`allocations()` 硬 `serde_json::from_value`，失敗即 500）；`docker/runtime-role-grants.sql:50-53`（M08-1 新增 `pos_set_sale_line_cogs` EXECUTE 俾 runtime）
- **重現**：`SET SESSION AUTHORIZATION lt_app` → `select pos_set_sale_line_cogs('<line>', 20, '[{"layer_id":"…","quantity":"2","unit_cost":"10"}]')`（缺 `cost`／`received_at`）
- **實際輸出**：
  ```
  GET /api/v1/pos/orders            → 500 {"code":"INTERNAL_ERROR","message":"FIFO 拆解解析失敗：missing field `cost`"}
  GET /api/v1/pos/orders/{好的單}   → 200
  ```
  即係**一行壞資料打死全 org 嘅 POS 訂單列表**（AC-4 要求「既有歷史資料查詢完全不受阻斷」）。
- **影響**：需要 runtime DB 憑證；無資料外洩，但核心 POS 歷史查詢不可用，而且成因正正係 M08-1 新增嘅 runtime grant。
- **修正**：`pos_set_sale_line_cogs` 驗 `fifo_allocations` JSON shape（必須有 `layer_id`／`quantity`／`unit_cost`／`cost`／`received_at`），並且 `allocations()` 改成容錯 parse（壞行唔好令成個 list 500）。

### 🟡 LOW-1 — `official_plugins` 報 `enabled=true` 但 `available=false`，前端 badge 會顯示「EE 已啟用」

- **位置**：`crates/lt-api/src/routes/enterprise.rs`（features 回傳）；`web-admin/src/pages/EnterprisePage.tsx:162-163`
- **實際輸出**：`GET /api/v1/enterprise/features` → `{"feature":"official_plugins","enabled":true,"available":false,"note":"官方行業插件屬 EE 邊界；M07 框架尚未接入"}`；前端 badge 條件係 `feature.enabled ? "EE 已啟用" : feature.available ? "需有效授權" : "M07 未接入"` → 因為 `enabled` 先判，**顯示「EE 已啟用」**。
- **影響**：README §2 明明寫住 `available=false`（誠實），但 API 同 UI 都對一個未接入嘅能力講「已啟用」。**冇功能影響**（M07 根本唔喺呢個 worktree），但係產品介面上嘅假陳述。
- **修正**：`enabled` 只應反映「已有實作」→ `official_plugins` 應為 `enabled=false`；或者 badge 條件改成 `feature.available && feature.enabled`。

### 🟡 LOW-2 — README §7 冇披露 M08-1 護欄嘅實際邊界
§7 只寫「單據保持 pending」，冇講 runtime 提交嘅偽造分錄**已過帳並影響 1101／4001**（HIGH-2）。交接文件讀者會低估風險。

### 🟡 LOW-3 — README §1／§5 嘅降級承諾同實測不符
「降級：超過寬限期只停用 EE」、「CE／過期 License 的 Hook 是零寫入 No-op」兩句喺安裝時有效、之後過期嘅情況下唔成立（HIGH-1）。建議同 HIGH-1 一齊修。

---

## 5. 未核對項（如實聲明）

1. **M09（lt-purchasing）嘅 8 個測試** — M09 crate／`m00_us_009` 唔喺呢個 worktree（README §6 亦明講 M07／M09 不在本 worktree），**無法核對**。既有測試檔 byte-identical 嘅論證依然成立（見 §1），但數字本身核唔到。
2. **Baseline 嘅完整 `cargo test --workspace`** — 冇喺 `/tmp/lt-base-us-008/` 重跑（避免第 2 次全量重跑同超時風險）；改用**逐檔 `cmp`** 證明除 `tests/common/mod.rs`（+3 行）外所有既有測試檔逐位元組相同 → 數字不可能變。屬等效但非逐個 binary 重跑。
3. **Redocly 嘅 8 個 warning 內容** — 只想抓 warning 細節嗰條命令被 permission classifier 擋（外部 npm 套件），我只確認到 `Woohoo! Your API description is valid.`（0 error）。8 個 warning 屬 style 級，未逐條核。
4. **`npx --yes @redocly/cli@2`** — 安裝外部 npm 套件被 classifier 擋；改用本機已快取嘅 `@redocly/cli` v2.99.0。
5. **openssl Ed25519** — 本機 LibreSSL 3.3.6 唔支援 Ed25519，改用 Python `cryptography` 49.0.0 自己簽。
6. **Multi-org／跨 tenant 邊界** — 只驗過單 org 場景；`append_audit_log` 有 org 檢查但未做跨 org 攻擊面測試。
7. **真實反向代理環境**（trusted proxy 設定）— 倉庫冇 proxy 配置可測，MEDIUM-2 只按現況（`axum::serve` 無 ConnectInfo）判定。
8. **授權私鑰管理、離線簽發流程、SLA 營運流程** — 屬文件／流程範疇，冇對應可執行資產可測。

---

## 6. 建議收尾次序

1. **HIGH-1**：改 `EeLicenseValidator` 為「每次重算」或「跨邊界重算」，並補一個真 server 層嘅過期降級整合測試（`evaluate_payload_at` 嘅純函式測試**唔會**捉到呢個 bug）。
2. **HIGH-2**：將資金綁定檢查搬入 `append_journal`，或收斂 `pos_complete_sales_order` 成單一原子步驟；並喺 `m00_us_008_hardening.rs` 加一條斷言「偽造 journal 後 1101 ledger 唔可以多」。
3. **MEDIUM-1**：`append_audit_log` 綁 `session_user` ↔ `actor_id`。
4. **MEDIUM-2**：`ConnectInfo` + trusted proxy 邏輯。
5. **MEDIUM-3**：`pos_set_sale_line_cogs` 驗 JSON shape + `allocations()` 容錯。
6. **LOW-1/2/3**：UI badge 條件、README §1／§5／§7 對齊實測。

---

*本報告由獨立 reviewer 撰寫；所有數字、ERROR 文字、DB 狀態均由 reviewer 自行重跑測試、自行簽發 License、自行撰寫 SQL 取得，未轉述作者報告。*
