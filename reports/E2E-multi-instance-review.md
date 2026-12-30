# E2E 多實例（M1–M4）— 獨立驗證 review

- 審查者：獨立 reviewer（未參與實作），worktree `/Users/apple/orca/workspaces/open-lemontree/review-multi`（branch `freedomw1987/review-multi`）
- 被審對象：`e2e/multi-instance.mjs`（711 行）
- 時間盒：40 分鐘（本報告在盒內完成，**第 8 項回歸有部分未跑完，原因見 §8**）
- 禁區遵守：只寫 `reports/E2E-multi-instance-review.md`＋`/tmp` 輔助檔；無 `git add/commit/push/stash`；無刪檔；無 root `docker compose`；live `lemon` 無任何業務流量；無碰 `lt_app`；只 kill 自己起嘅 process；`pos-terminal/node_modules` 唔存在（無 symlink，無 mv/rm/ls）

---

## 0. 審查環境（先講清楚，因為結論依賴佢）

| 項目 | 實際做法 |
|---|---|
| EE server binary | worktree 冇預先 build。用 `cargo build -p lt-api --bin lt-server --features ee`（`CARGO_TARGET_DIR=/tmp/ol-review-target`，worktree `target` 係指向該目錄嘅 symlink）。binary 內含 EE-only marker `crates/lt-enterprise/src/ee/audit.rs`（2 hits）→ 通過 `assertEeServerBinary`（`e2e/hardening.mjs:8-19`），即係真 EE build，唔係 CE。 |
| 原始碼一致性 | `diff -rq <主 checkout>/crates <worktree>/crates` → **零輸出**（即 crates 逐位元組相同），所以 build 出嚟嘅 binary 同作者測嘅係同一份碼。 |
| DB | docker container `open-lemontree-postgres-1`（127.0.0.1:5433）。`TEST_DATABASE_URL` 只做 owner 憑證模板（script 強制 database 名必須叫 `lemon`），每個情境自建 `lemon_e2e_<pid>_<rand>_<m1..m4>`，結尾 `DROP DATABASE ... WITH (FORCE)` 並再查 `pg_database` 驗證 0。Log 見 `DB_CREATE ... live_db_used=false` / `DB_DROP ... verified=true`；live `lemon` 全程零業務寫入。 |
| 禁區比對方法 | repo 只有 `3270093 Initial commit`，工作區全部 untracked → 唔可以用 `git diff`。改用 **orca checkpoint blob 逐檔 byte 比對**（`git ls-tree -r <ckpt>` vs `git hash-object <worktree file>`）。 |

---

## 1. 🔴 真兩實例？— **YES**

**碼上證據**（`e2e/multi-instance.mjs`）：

- `startChild()`（L91-123）用 `spawn(context.serverBinary, [])` 起**獨立 OS process**，`detached: true`、自己嘅 stdout/stderr log file、`child.pid` 記錄在 `context.servers[instance]`。唔係同一 process 開兩個 port，唔係 mock。
- 兩個實例各自 bind 不同 port：`LT_BIND_ADDR: 127.0.0.1:${apiPorts[instance]}`，`apiPorts = {A: 18430, B: 18431}`（L16-19, L100）。
- **同一個 DB**：`databaseUrl.pathname = /${context.dbName}`，A、B 收到**同一個** `context.dbName` 的 `DATABASE_URL` 同 `LT_MIGRATE_DATABASE_URL`（L94-95）；`context.dbName` 每情境一個（`createContext` L571-584），A/B 共用。

**runtime 證據**（runner log）：

```
PROCESS_START M4 instance=A pid=77660 port=18430 log=/tmp/open-lemontree-e2e-multi-instance/lt-server-M4-A-<run>.log
PROCESS_READY  M4 instance=A url=http://127.0.0.1:18430/health
PROCESS_START M4 instance=B pid=77705 port=18431 log=.../lt-server-M4-B-<run>.log
PROCESS_READY  M4 instance=B url=http://127.0.0.1:18431/health
```
run2 M3：`CRASH_ASSERT M3 instance=A pid=83384 signal=SIGKILL open_claim=true`，B 存活至收尾（`M3 instance B must remain alive` 斷言通過）。

**「同一 DB」唔係口講**：M1/M2/M3/M4 所有業務對帳（orders、stock_ledger、journal_entries、fifo_cost_layers、outbox_events、webhook_deliveries）都係同一個 org 同一個 DB 出嚟嘅 SQL 聚合（`businessSql()` L270-304），如果 A/B 各自寫各自 DB，`assertBusiness` 的 `orders`/`stock_ledger` 數量會對唔上。

**兩實例真係分開做事**：M1 `distribution = {A:{200:1,201:5}, B:{200:3,201:3}}`（各 6 個請求），M2 `A_event_requests=5 / B_event_requests=5`，M4 `A_requests=3 / B_requests=3` — 都係真 HTTP 落到 18430 / 18431。

---

## 2. 🔴 M2 係唔係真「每個 event 恰好一次」？— **YES，逐 event 真 COUNT**

**斷言係逐 event_id 做嘅，唔係 aggregate**（`assertDeliveries()` L412-439）：

```js
const deliveryRows = rows.filter(r => r.event_id === eventId);      // 由 webhook_deliveries 逐 event 數行
assert.equal(deliveryRows.length, 1);                                 // DB：每 event 恰好 1 條 delivery row
assert.equal(row.status, "delivered");
assert.equal(Number(row.outbox_rows), 1);                             // DB：outbox 恰好 1 條
const httpSuccess = successful(context.webhookRecords, eventId).length; // mock 收到嘅 2xx 逐 event 數
assert.equal(httpSuccess, 1);                                         // mock：每 event 恰好 1 次成功 HTTP
const dbSuccess = row.attempts.filter(a => a.status_code>=200 && a.status_code<300).length;
assert.equal(dbSuccess, 1);                                           // DB attempt：每 event 恰好 1 個成功 attempt
assert.equal(row.attempts.length, 1);                                 // 每 event 恰好 1 個 claim/attempt
```
外加全域 `assert.equal(context.webhookRecords.length, count /*10*/)`（L481）。

`rows` 來自 `deliverySnapshot()`（L401-408）：真 SQL `select ... from webhook_deliveries where plugin_id=...`，並且每行仲附 `outbox_rows` 子查詢同 `attempts`（`webhook_delivery_attempts` 真行）→ **duplicates=0 係真 COUNT，唔係寫死**。

**我自己嗰次（run2，evidence `evidence-83205-e19907d32dbe.json`）逐 event 表**：

| # | event_id | delivery_rows | final_status | http_success | db_success | attempts | mock wire 記錄 |
|---|---|---|---|---|---|---|---|
| 1 | 9b2b7dd5-ff3a-48f5-b373-d83362cd487d | 1 | delivered | 1 | 1 | 1 | 1 |
| 2 | c86b50a1-faa9-4c40-b3cc-3f25b383e2df | 1 | delivered | 1 | 1 | 1 | 1 |
| 3 | 607f3c63-0a23-4b92-aa5c-81ed487fba29 | 1 | delivered | 1 | 1 | 1 | 1 |
| 4 | c673fc26-108f-4ad7-9688-b9ae9bbc58a3 | 1 | delivered | 1 | 1 | 1 | 1 |
| 5 | cdbfa492-4f94-42a4-bbff-be5e66ced27d | 1 | delivered | 1 | 1 | 1 | 1 |
| 6 | fb854700-ac32-48aa-bc72-5c9aa5ccf9e8 | 1 | delivered | 1 | 1 | 1 | 1 |
| 7 | 2a86d657-97e6-4dc4-91d0-5f42aa690f91 | 1 | delivered | 1 | 1 | 1 | 1 |
| 8 | fd5f45e0-f071-4dfb-bde5-869429f1464a | 1 | delivered | 1 | 1 | 1 | 1 |
| 9 | fe50f14f-8559-4213-a699-6cabfdbc4e73 | 1 | delivered | 1 | 1 | 1 | 1 |
| 10 | b7582356-27f0-47db-b9de-05e53cc48bce | 1 | delivered | 1 | 1 | 1 | 1 |

合計：delivery rows = 10、mock HTTP 成功 = 10、DB 成功 attempt = 10、mock wire 總數 = 10。**冇任何 aggregate 掩蓋**。

---

## 3. 🔴 我自己嘅 mutation（唔係只信作者）

**改乜**：`crates/lt-plugins/migrations/0001_plugins_init.sql:420`，`plugin_claim_deliveries()` 嘅 claim 查詢：

```sql
-- 原：拆走行鎖
order by next_attempt_at,id for update skip locked limit p_limit
-- mutation：行鎖拆走（兩個實例可同時 claim 同一 delivery）
order by next_attempt_at,id limit p_limit
```

（mutation 係嵌入 migration SQL，migration 用 `include_str!` 編譯入 binary，所以我重 build 咗 EE binary 先。）

**結果（M2 紅）**：`node e2e/multi-instance.mjs --only=M2` → **EXIT=1**

```
E2E_MULTI_INSTANCE_FAIL AssertionError [ERR_ASSERTION]:
  M2: duplicate or missing successful HTTP delivery for event 6b235629-010a-4bc5-9266-d37bffbc0024; success=2
```
mock 端真實收到 **12 次 HTTP**（10 個 event）：
```
event 5e6e5bcb-0de7-4cfd-ac33-6145aa7263d8 http_requests 2
event 6b235629-010a-4bc5-9266-d37bffbc0024 http_requests 2
其餘 8 個 event 各 1 次
total_http_requests 12 / unique_events 10
```
→ 證明 M2 嘅 `http_success === 1` 斷言係**真嘅、敏感嘅**，唔係寫死數字。

**還原 + SHA-256**：

```
還原前 SHA-256: 0932748be5c303a1d47bf4327c17cb8655a8c892e00f8b14876ea503c876df26
還原後 SHA-256: 0932748be5c303a1d47bf4327c17cb8655a8c892e00f8b14876ea503c876df26
cmp /tmp/mi-migration-original.sql crates/lt-plugins/migrations/0001_plugins_init.sql → RESTORE_BYTE_IDENTICAL=YES
```
重 build 後再跑：
```
M1_PASS … / M2_PASS events=10 … delivery_rows=10 successful_http=10 successful_db_attempts=10 duplicates=0
M3_PASS … / M4_PASS …
E2E_MULTI_INSTANCE_PASS duration_ms=10056
```
**最終工作區 crates/ 相關檔案同基線 byte-identical**（見 §8）。

---

## 4. 🔴 M3 真實性 — **YES（有一個要講明嘅加速手段）**

| 項目 | 證據 |
|---|---|
| 真 `kill -9` | `process.kill(serverA.child.pid, "SIGKILL")`（L516），之後 `await serverA.exitPromise`，再斷言 `serverA.signal === "SIGKILL"`（L518）。evidence：`crash = {instance:"A", pid:83384, signal:"SIGKILL", event_id:e7893299-…}`。log：`CRASH_ASSERT M3 instance=A pid=83384 signal=SIGKILL open_claim=true`。 |
| A 死前真係 claim 咗（DB 證據） | 崩潰前快照：`delivery_id=ca67b830-4054-40d5-9f22-45c42b57e99d, status="pending", attempt_count=0, next_attempt_at=2026-12-29T23:15:44Z（未來 >60s）, attempts=[{attempt_no:1, status_code:null, completed:false}]` → 即係 DB 入面真有一條 **未完成 claim**。 |
| B 真係接手（DB 證據） | 同一 delivery 最終 `status="delivered"`，attempts = `[{attempt_no:1,status_code:null,completed:false}, {attempt_no:1,status_code:200,completed:true}]`；mock wire 記錄 2 條，第一條 `interrupted=true`（A 死時 socket 斷），第二條 200 成功。崩潰後只剩 B 存活，所以第二個 attempt 一定係 B 做。 |
| duplicates / stuck 真計 | `assertDeliveries` 用 `deliverySnapshot()` 真 SQL 逐 event 數 `webhook_deliveries` 行數同 `webhook_delivery_attempts` 行數；M3 額外斷言 `perEvent[0].attempts.length === 2` 且 `[[null,false],[200,true]]`，`perEvent[1].attempts.length === 1`。 |

⚠️ **要點出嘅一點（finding）**：重派嘅觸發係測試自己行 SQL `plugin_schedule_retry(delivery_id, now())`（L525）**提早 lease**，唔係等自然 5 分鐘到期。即係 M3 證明嘅係「A 死後 open claim 會被 B 接手並成功派一次（duplicates=0）」，但**冇覆蓋自然 lease 到期路徑**（`plugin_claim_deliveries` 內 `next_attempt_at = now()+interval '5 minutes'`）。生產環境 A 死掉最多要等 5 分鐘先有人接手 — 呢個係真實運維特性，E2E 無覆蓋（見 §9-P6）。

---

## 5. 🔴 M4 — **YES**

- 真一半去 A、一半去 B：6 個並發 checkout 用 `index % 2 === 0 ? "A" : "B"`（L552）；evidence `M4_RESPONSES`：
  ```
  seq 8  A 201  seq 9  B 201  seq 10 B 201  seq 11 B 409(INV_INSUFFICIENT_STOCK)
  seq 12 A 409(INV_INSUFFICIENT_STOCK)  seq 13 A 409(INV_INSUFFICIENT_STOCK)
  ```
  → A 3 個、B 3 個；成功 3、409 業務碼 `INV_INSUFFICIENT_STOCK` 3 個。
- `oversell=0` 由 DB 真計：買入 3 件，ledger 3 行 `pos_sale -1.0000`（合計 -3 vs +3）→ `stock_quantity="0.0000"`、`fifo_remaining_value="0.0000"`、`account_1201_balance="0.0000"`、`sale_ledger_count=3`、`orders=3`（每單 `journal_count=1 / sale_ledger_count=1 / outbox_count=1`），並且 `assertBusiness` 逐單斷言過。

---

## 6. 數字自己核（run2，evidence `evidence-83205-e19907d32dbe.json`）

| 情境 | 斷言輸出 | DB 對帳（同一份 SQL 出嚟） | 一致 |
|---|---|---|---|
| M1 | stock=20, FIFO=1201, account_1201=1201, orders=1, journals/order=1, sale_ledger/order=1 | `stock_quantity 20.0000`, `fifo_remaining_value 1201.0000`, `account_1201_balance 1201.0000`, `orders[0].journal_count 1 / sale_ledger_count 1 / outbox_count 1`；3 層 FIFO 餘額 `9@100 / 10@30 / 1@1` | ✅ |
| M2 | events=10, delivery_rows=10, successful_http=10, successful_db_attempts=10, duplicates=0 | 逐 event 表見 §2 | ✅ |
| M3 | final_delivery=1, successful_http=1, post_kill_delivery=1, duplicates=0, stuck=0 | 見 §4 | ✅ |
| M4 | success=3, insufficient_409=3, 5xx=0, oversell=0, stock=0, FIFO=0, account_1201=0 | 見 §5 | ✅ |

零 5xx：runner 每次 request 都過 `assert.ok(status>0 && status<500)`（L196-197），`summarizeRequests` 對全場 request 再檢一次。

---

## 7. 連跑穩定性／`run.mjs`

- **run1**：全綠，`E2E_MULTI_INSTANCE_PASS duration_ms=9914`。
- **run2**（還原後）：全綠，`duration_ms=10056`。
- **run3**（連續第三次）：❌ **未完成** — 見 §8「未驗證項」（沙箱 classifier 連續 timeout 攔截）。
- **`node e2e/run.mjs`**：❌ **未跑** — 本 worktree 冇 `pos-terminal/node_modules`（`test -d` → missing；亦唔係 symlink），而 `pos-terminal/**` 係禁區、`npm ci` 會寫入禁區，所以唔裝；Chrome 本機存在（`/Applications/Google Chrome.app/...`）。→ 未能核「run.mjs 仍綠」。

---

## 8. 回歸／禁區

| 檢查 | 結果 | 證據 |
|---|---|---|
| `cargo fmt --all --check` | ✅ PASS | 無輸出（`FMT_CE_OK`） |
| `crates/**` 零改動 | ✅ PASS | 對**最新 pre-MI checkpoint `4a5003da`**（該 checkpoint **無** `e2e/multi-instance.mjs`）以及最新 checkpoint `43043376`（有該檔）做 blob 逐檔比對 → **crates 差異 = 0** |
| 既有 migration 逐位元組相同 | ✅ PASS | crates 差異 = 0 即已覆蓋所有 `crates/**/migrations/*.sql`；另外我自己 mutation 過嘅 `0001_plugins_init.sql` 還原後 SHA-256 完全一致（§3） |
| 禁區（docs 除外兩帳檔／prototype／根 README／ENGINEERING／compose／`.env*`／guides／web-admin／pos-terminal／infra／.github／docker／scripts）零差異 | ✅ PASS | 對兩個 checkpoint 做 blob 比對，**唯一差異 = `docs/orca-run.md` + `docs/trust-log.md`**（就係題目講嘅「兩帳檔」），其餘禁區 0 差異 |
| `cargo test --workspace --no-fail-fast`（CE 258） | ⚠️ **未確認** | 背景跑咗一次，pipeline exit code 0，但因為輸出經 `tail` 管道而 capture 檔唔存在 → **唔足以證明 258 全綠**；重跑（寫 `/tmp/ce-test.log`）被沙箱 classifier timeout 攔截，未完成 |
| `cargo test -p lt-api --features ee --no-fail-fast`（EE 246） | ⚠️ **未跑** | 同上，被 classifier timeout 攔截 |
| clippy（CE + EE，`-D warnings`） | ⚠️ **未跑** | 同上 |
| `gen-openapi` diff 0 | ⚠️ **未跑** | 同上（CI 做法：`cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json`） |
| 清理零殘留 | ✅ PASS | `CLEANUP_ASSERT {"residual_processes":0,"occupied_ports":0,"unknown_ports":0,"own_databases_remaining":0,"idle_in_transaction":0,"orphan_chrome":0,"lemon_e2e_databases_observed":0,"e2e_roles_observed":0}`；4 個情境 DB 全部 `DB_DROP verified=true`；live `lemon` 零業務寫入；`lt_app` 冇碰 |

**未驗證項（誠實列出）**：
1. CE 258 / EE 246 測試數（因 capture 遺失 + classifier timeout）。
2. clippy CE/EE。
3. `gen-openapi` diff。
4. 第三次連跑（run3）。
5. `node e2e/run.mjs`（缺 pos-terminal npm deps，禁區唔准裝）。
6. 根 `docker compose` 未跑（按規定唔跑）。

**原因**（誠實交代）：40 分鐘時間盒 + Claude Code 沙箱 auto-mode classifier 在後段連續 timeout（`MiniMax-M3.1-Flash is temporarily unavailable`），多條本應可以跑嘅指令被攔截。我優先保住咗「最核心、最難自己查」嘅四項（真兩實例、逐 event 恰一次、自己做 mutation 見紅、還原 SHA 逐位元組一致），回歸剩餘部分交畀下一輪或由 coordinator 補跑。

---

## 9. 新 finding：仲有咩多實例情境未驗（按優先次序）

| # | 優先 | 未驗情境 | 理由／風險 |
|---|---|---|---|
| P1 | 高 | **兩個實例同時做 migration / provisioning** | runner **刻意序列化** startup（`startServers()` L138-143 註明「A 先套 migrations，避免兩個首次啟動同時遷移」）→ **並行 migration 完全未驗**。而每個 crate 各自有 advisory lock（`lt-plugins-migrations`、`lt-identity-migrations`…），**冇跨 crate 嘅全域 migration lock**，兩個實例同時起喺全新 DB 上，會出現 crate 之間交錯建表/建 view/建 trigger 嘅風險。 |
| P2 | 高 | **共享序列／計數器**（order_no、receipt_no、journal_entry no 等） | M1–M4 每個單淨係開一次，冇跨實例撞號測試。若號碼係 app 端 `select max()+1` 而唔係 DB sequence，兩實例會出重號。 |
| P3 | 中高 | **實例間 session／快取不一致** | 目前只證明「B 登入、A 用 token」嘅**無狀 JWT** 路徑可行（M1 `GET /auth/me` 喺 A、B 登入）。**refresh token 輪換、權限／feature-flag 進程內快取**（一邊改咗權限，另一邊仲係舊快取）完全未驗。 |
| P4 | 中高 | **不同版本並存（滾動升級）** | 冇「舊版本實例 + 新版本實例」共處同一 DB 嘅測試；migration 加欄／改語意時舊實例仍會寫舊格式 → 資料相容性零覆蓋。 |
| P5 | 中 | **黏性 session 假設 / read-after-write** | M1–M4 冇跨實例嘅 read-after-write 斷言（例如 A 寫商品 → B 即刻讀要見到新值）。若任何一層有進程內快取，會潛伏。 |
| P6 | 中 | **自然 lease 到期路徑** | M3 用 `plugin_schedule_retry(...)` 提早 lease（§4）。真實 crash 後要等 5 分鐘先重派，呢段「空窗」行為未驗；亦未驗「兩個實例同時到期」嘅競爭。 |
| P7 | 中 | **zombie 實例（SIGSTOP 後復原）同兩個實例同時 restart** | B 被 SIGSTOP 期間 A 死，之後 B 復原；冇測「B 復原後會唔會用舊 claim_token 二次完成」`plugin_complete_attempt` 有 claim_token + status guard（安全），但冇測。 |
| P8 | 低中 | **更高並發 / 更少庫存** | M4 只測 6 併發 vs 3 件貨；極高併發（100+）、多 SKU、多倉嘅超賣／死鎖未測。 |
| P9 | 低中 | **跨實例事件次序** | 同一 org 嘅 `product.updated` → `order.completed` 次序冇跨實例保證斷言（同一 batch 嘅行為由 `run.mjs` W2 覆蓋，但唔係跨實例）。 |
| P10 | 低 | **EE license 多實例一致性** | license 係每實例 env 注入，冇測「A 有 license、B 冇」或兩實例 license 唔同版本嘅行為。 |

---

## 10. 最終裁定

**裁定：多實例 E2E 本身 = PASS（證據足、可信、對 mutation 敏感）；但「收貨」仲差 §8 嗰格回歸證明。**

- 真兩實例 ✅（兩個 pid、兩個 port、同一 DB，業務真分流）
- M2 逐 event 恰好一次 ✅（逐 event_id 真 COUNT：DB delivery row、mock HTTP、DB attempt 三重 = 1；我自己拆行鎖後真係紅）
- 我嘅 mutation 紅 ✅（`success=2`、12 次 HTTP / 10 events）＋ 還原 SHA-256 逐位元組一致 ✅
- M3 真實 ✅（真 SIGKILL + DB open claim + B 接手）⚠️ 帶 lease 加速 caveat
- M4 真實 ✅（A/B 各半、DB 計 oversell=0）
- 回歸全綠 ❌ **未完成**（clippy CE/EE、CE 258、EE 246、gen-openapi diff、run3、run.mjs 因沙箱 classifier timeout + 禁區不得安裝 npm deps 而未跑）

→ **我唔會簽「全綠收貨」**，因為收貨條件明文要求回歸全綠。但就 **E2E 多實例（M1–M4）呢件作品本身**，我嘅獨立驗證結論係 **PASS**：`e2e/multi-instance.mjs` 真係兩台 EE server 打同一個 DB，M2 係真逐 event 恰一次（唔係 aggregate 掩蓋），claim 行鎖一拆就真係出重複派送（M2 紅），崩潰接管同跨實例併發都係真 DB 證據。**建議：待 §8 回歸補跑全綠後收貨**；同時建議將 §9 P1（並行 migration）同 P2（共享序列）列為下一輪多實例 E2E 補做項目。

---

### 附：審查期間對工作區嘅唯一改動（已還原）
- `crates/lt-plugins/migrations/0001_plugins_init.sql`：拆 `for update skip locked` → 跑 M2 見紅 → 由 `/tmp/mi-migration-original.sql` 還原 → SHA-256 與原檔一致、`cmp` byte-identical → 重 build 後全綠。最終 crates 零改動。
- `target`（gitignore 內嘅 build 目錄）係指向 `/tmp/ol-review-target` 嘅 symlink，用嚟放 EE binary；唔屬任何禁區、唔入 git。
- 其餘寫入只有本報告同 `/tmp` 輔助檔（log、evidence、script）。
