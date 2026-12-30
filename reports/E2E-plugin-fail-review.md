# E2E 插件失敗路徑（W1–W4）— 獨立驗證 review

> 審查者：獨立 reviewer（未參與實作）　審查日期：2026-12-30　時間盒：45 分鐘（實際約 30 分鐘內完成）
> 審查對象：`e2e/run.mjs` 新增 W1–W4（`e2e/plugin-failures.mjs`）
> 禁區遵守：本次只寫本檔；`crates/**` 為唯一臨時改動（PLG-S6 mutation），已 byte-for-byte 還原並以 SHA-256 驗證。

---

## 0. 最終裁定

**「E2E 插件失敗路徑 建議收貨（PASS）」— 附 1 個 MEDIUM（唔阻收貨，但建議下一輪補實）＋ 6 個 LOW。**

| 裁定條件 | 結果 |
|---|---|
| W1–W4 係真斷言（唔係自己寫 DB 自己讀） | ✅ PASS（W1–W4 全部靠真 HTTP + 真 DB row，見 §3） |
| W2 真守得住（我嘅 mutation 紅） | ✅ PASS（mutation A → `E2E_EXIT code=1`，紅喺 W2） |
| 冇 silent skip | ✅ PASS（0 個 `catch{}`／`process.exit(0)`／條件式 return） |
| 原 8 階段 ＋ S1–S7 冇被削弱 | ✅ PASS（byte-level diff：純 additive） |
| `crates/**` 零改動 | ✅ PASS（git blob 級比對，全部 checkpoint 一致） |

**唯一 MEDIUM（M-01）**：W2 聲稱守住「壞插件唔會卡住同組織 claim batch」，但我用 DB 快照證實**壞 delivery 從來冇同健康 delivery 落喺同一個 claim batch**（壞嗰筆喺健康 event 存在之前已經 dead_letter 咗）。即係話 W2 目前守住嘅係「`raise` 呢類會令成個 dispatcher 停擺嘅 bug」，而**唔係**「同一 batch 入面壞行唔會令後面嘅健康行出唔到」。mutation A 證明前者真係守得住；後者未證。

---

## 1. 我自己跑嘅結果（3 次綠 + 1 次刻意紅）

環境：`cargo build -p lt-api --bin lt-server --features ee`；`npm ci --prefix pos-terminal`；
Chrome = `/Applications/Google Chrome.app/Contents/MacOS/Google Chrome`（hardening.mjs 自動偵測）；
`TEST_DATABASE_URL` 由 `docker exec open-lemontree-postgres-1 printenv POSTGRES_PASSWORD` 取得（live `lemon` 庫**完全冇**承載業務流量；每次 run 自建 `lemon_e2e_*` 並 `DROP ... WITH (FORCE)`）。
冇跑根 `docker compose`；冇 kill 任何非本次 run 嘅 process。

### 1.1 Run #1（作者原樣）

```
2026-12-29T17:35:45.329Z W1_PASS statuses=pending(1),pending(2),dead_letter(3),delivered(manual-resend attempt=1) http_attempts=4 terminal_status=dead_letter final_status=delivered event_preserved=true
2026-12-29T17:35:46.693Z W2_PASS bad_status=dead_letter bad_http=1 good_status=delivered,delivered good_http=2 good_pending=0 new_bad_deliveries=0
2026-12-29T17:35:47.689Z W3_PASS request_signature_verified=true response_signature_verified=false product_status=delivered replay_http=201 same_event_delivery_rows=1 replay_http_attempts=1
2026-12-29T17:35:48.514Z W4_PASS org2_pos_http=201 org1_pos_http=201 org1_requests=1 org2_requests=1 cross_org_http_leaks=0 cross_org_delivery_rows=0
2026-12-29T17:35:48.830Z DB_DROP name=lemon_e2e_32705_7020eb5276c1 verified=true
2026-12-29T17:35:48.853Z ORPHAN_ASSERT orphans=0 killed=0 remaining=0 scope=current_run
2026-12-29T17:35:48.910Z CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
2026-12-29T17:35:48.912Z E2E_PASS duration_ms=19521
```

### 1.2 Run #2

```
2026-12-29T17:36:39.273Z W1_PASS …（同上）
2026-12-29T17:36:40.629Z W2_PASS …
2026-12-29T17:36:41.627Z W3_PASS …
2026-12-29T17:36:42.492Z W4_PASS …
2026-12-29T17:36:42.772Z DB_DROP name=lemon_e2e_33595_b1539f54c200 verified=true
2026-12-29T17:36:42.793Z ORPHAN_ASSERT orphans=0 killed=0 remaining=0 scope=current_run
2026-12-29T17:36:42.846Z CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
2026-12-29T17:36:42.848Z E2E_PASS duration_ms=16121
```

### 1.3 Run #3（PLG-S6 mutation 還原 + 重新 build 之後）

```
2026-12-29T17:47:33.860Z W1_PASS …
2026-12-29T17:47:35.129Z W2_PASS …
2026-12-29T17:47:36.057Z W3_PASS …
2026-12-29T17:47:36.895Z W4_PASS …
2026-12-29T17:47:37.177Z DB_DROP name=lemon_e2e_47027_e6bb37d18eb9 verified=true
2026-12-29T17:47:37.199Z ORPHAN_ASSERT orphans=0 killed=0 remaining=0 scope=current_run
2026-12-29T17:47:37.260Z CLEANUP_ASSERT residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true
2026-12-29T17:47:37.263Z E2E_PASS duration_ms=17558
```

**耗時**：19521 / 16121 / 17558 ms（作者宣稱 17301／16571，同一量級 ✅）。
**清理**：每次都係真數字 —— `orphans=0 killed=0 remaining=0`、`residual_processes=0 occupied_ports=0 unknown_ports=0 idle_in_transaction=0 database_dropped=true`、DB drop `verified=true`。
**我自己收尾檢查（3 次 run + 1 次紅 run 全部之後）**：`select count(*) from pg_database where datname like 'lemon_e2e%'` = **0**；`ps` 搵唔到任何 `lt-server`／`vite`／`chrome-headless` 殘留；18130/18131/18132 三個 port **冇 listener**。→ **0 殘留 ✅**

---

## 2. 🔴 PLG-S6 mutation（我自己做嘅產品破壞實驗）

### 2.1 Mutation A：還原歷史 PLG-S6 bug（`raise` 作廢成個 claim batch）

`crates/lt-plugins/migrations/0001_plugins_init.sql` → `plugin_claim_deliveries()`：

```diff
         if not found then
-            -- 單筆停用／缺 secret 唔可以 raise 作廢成個 claim batch；唔發 HTTP，直接結算該筆。
-            update webhook_deliveries set status='dead_letter',
-                last_status_code=null,last_error='plugin is inactive or signing secret is missing',
-                next_attempt_at=now(),updated_at=now()
-            where id=v_delivery.id;
-            continue;
+            -- REVIEW-MUTATION-A: 還原歷史 PLG-S6 bug：停用插件令成個 claim batch raise。
+            raise exception 'plugin % is inactive or signing secret is missing', v_delivery.plugin_id;
         end if;
```

（mutation 後 `cargo build -p lt-api --bin lt-server --features ee` 重新編譯；migration 係 `include_str!` 內嵌，必須 rebuild。）

**結果（紅 ✅）**：

```
2026-12-29T17:42:19.103Z W1_PASS …                      ← W1 仍然綠，證明紅係專屬「停用插件」路徑
2026-12-29T17:42:39.99Z ERROR lt_plugins::dispatcher: webhook dispatcher database failure error=plugin fe7f3e07-… is inactive or signing secret is missing
2026-12-29T17:42:39.99Z ERROR lt_plugins::dispatcher: webhook worker iteration failed error=InternalError: Webhook 派送資料庫操作失敗
   （同一 error 每 50ms 重覆一次）
2026-12-29T17:42:40.259Z E2E_FAIL Error: E2E_FATAL: W2 healthy second event despite disabled bad plugin timed out after 20000ms
    at async runW2 (…/e2e/plugin-failures.mjs:186:22)
2026-12-29T17:42:40.569Z E2E_EXIT code=1 duration_ms=35005
```

**解讀**：壞插件嘅失敗真係「傳染」—— 一個停用插件令**成個 dispatcher iteration** 失敗（唔止壞插件嗰筆，健康插件嗰筆一樣出唔到），W2 就係紅喺「健康插件喺壞插件失敗之後仍然出得去」。**PLG-S6 mutation → W2 紅 ✅**

### 2.2 還原 + SHA-256 驗證

```
$ cp /tmp/0001_plugins_init.sql.orig crates/lt-plugins/migrations/0001_plugins_init.sql
$ shasum -a 256 crates/lt-plugins/migrations/0001_plugins_init.sql
0932748be5c303a1d47bf4327c17cb8655a8c892e00f8b14876ea503c876df26   ← 同 mutation 前完全一致
（整棵 crates/ tree 以 git blob hash 比對：CRATES_TREE_IDENTICAL_TO_PRE_MUTATION）
$ cargo build -p lt-api --bin lt-server --features ee   → Finished dev profile in 3.65s
$ node e2e/run.mjs                                          → E2E_PASS duration_ms=17558（Run #3）
```

**還原後 SHA-256 逐位元組一致 ✅**，還原後再跑綠 ✅。

---

## 3. 必查項逐項

### 3.1 🔴 W2 真實性（核心）— 有守得住，但斷言硬度不足 → **MEDIUM M-01**

**(a) Mutation 層面：守得住。** 見 §2，Mutation A → W2 紅。

**(b) 斷言硬度層面：唔夠硬。** W2 目前斷言嘅係「最終狀態」，唔係「次序／同批」：

- `rows.good_rows.every(status === 'delivered')`（plugin-failures.mjs:201）
- `recordsFor('/w2-good').length === 2`（:205）
- `badFinal.last_status_code === null`（:206）

三條都**冇**斷言「健康嗰筆同壞嗰筆喺同一個 claim batch」，亦**冇**斷言「健康 HTTP 發生喺壞 delivery 被結算之後」。

**(c) 我用 DB 快照（run #3 期間每 ~120ms 抽一次 `webhook_deliveries` + `webhook_delivery_attempts`）證實：兩筆從來冇同批。**

```
w2-bad  (event 425acf0d)  created 33.903947
   attempt1 signed_at 33.906388  completed 33.910483   ← 真 HTTP 500
   → pending, naa = 33.910483 + 1s = 34.910483
   → 插件被 DELETE
   → dead_letter 於 updated_at = 34.917156, naa = 34.917156   ← 壞嗰筆喺 34.917156 已經結算完
w2-good (event 425acf0d)  attempt1 signed_at 33.906388 completed 33.909588   ← 同壞嗰筆同一 claim tx（event1）
w2-good (event c3c73cf7 = 、健康第二個 event)  created 34.971842
   attempt1 signed_at 34.975209  completed 34.978509   ← 喺壞嗰筆 dead_letter 之後 54.7ms 先建立
```

即係：壞 delivery 被 dead_letter（34.917156）**早過**健康第二個 event 嘅 delivery row 建立（34.971842），
所以健康嗰筆 claim（34.975209）嘅 batch **根本冇包含壞嗰筆**（壞嗰筆 status 已經係 dead_letter，唔再入 `status in('pending','failed')` 嘅 claim 集合）。

作者原意（plugin-failures.mjs:179 註釋「等到壞 delivery 與下一個健康 event 會同批到期；否則健康 event 可能在壞 retry 前已送完，考唔到 PLG-S6」）
——**呢個同步係失敗嘅**：dispatcher poll interval = 50ms，而 E2E 自己 `waitFor` 都係 50ms，dispatcher 贏咗 ~7ms 將壞嗰筆結算掉。

**結論**：
- W2 **真係**守住「停用插件唔可以 `raise` 令成個 dispatcher 停擺」呢類 regression（mutation 實證紅）。
- W2 **未**證明「同一 claim batch 入面，壞行唔會令後面嘅健康行出唔到」。
- 兩者唔等价：若將來有人將 `continue` 改成 `break`（放棄成個 batch 但唔 raise），W2 仍然綠（壞行照樣 dead_letter、健康行下一個 poll 照樣出到）。

**建議（可執行）**：令壞筆同健康筆**確定性**同時到期 ——
1. 令「好插件」第一次都回 500（新增 `retryThenOk` mock behavior），令兩筆喺同一個 event 都變 pending、退避時間相同 → 同時 due；
2. 停用壞插件；
3. 等兩筆都 `next_attempt_at <= now()`，**再**觸發健康插件嘅下一次送達；
4. 加硬斷言：健康嗰筆嘅 `webhook_delivery_attempts.signed_at` **必須等於**壞嗰筆 dead_letter 嘅 `updated_at`
   （同一 postgres transaction timestamp ⇒ 同一個 `plugin_claim_deliveries` 呼叫），並且健康 delivery `attempt_count = 2`；
5. 若兩者唔等（= 未同批），**測試必須紅**（唔好靜靜 pass）。

### 3.2 🔴 W1 真實性 — **PASS（真斷言）**

| 檢查點 | 結論 | 證據 |
|---|---|---|
| `next_attempt_at` 有冇真被驗 | ✅ 真被驗，唔係只睇 status | E2E 斷言 `Date.parse(next_attempt_at) > Date.parse(latest_completed_at)`（:115）；我 DB 快照見到真實指數退避：attempt1 completed 30.362403 → naa 31.36；attempt2 completed 31.386499 → naa 33.38（= base×2¹）；下一次 attempt 嘅 `signed_at` 31.383461 / 33.419828 都落喺排程時間之後 → 排程真係驅動重試 |
| `attempt_count` 遞增係咪由真 HTTP 次數支撐 | ✅ 係 | 雙重計數：mock 端真實 HTTP 記錄數（`recordsFor(...).length === 3`）＋ DB `webhook_delivery_attempts` 行數（`attempt_log_count`），兩者互相對數；DB 快照見到 4 條 attempt（no 1/2/3 + manual 1） |
| `dead_letter` 係咪產品定義嘅終態 | ✅ 係 | `0001_plugins_init.sql`：`v_status=case when p_status_code between 200 and 299 then 'delivered' when v_attempt.attempt_no>=p_max_attempts then 'dead_letter' else 'pending' end;`；E2E 用 `LT_PLUGIN_DISPATCH_MAX_ATTEMPTS=3`（run.mjs:383）令 attempt 3 成終態 |
| 「手動重送 → delivered」係咪真產品功能 | ✅ 係，**唔係** E2E 直接改 DB | 走真 HTTP `POST /api/v1/webhooks/deliveries/{id}/resend`（crates/lt-api/src/routes/plugins.rs:402，`PLUGIN_MANAGE` 權限、寫 audit `plugins.delivery.resent`）→ `plugin_resend_delivery()`（resend_count+1、attempt_count 歸零、event_id 保留）。DB 快照：第 4 次 attempt `manual = true`、`attempt_no = 1`、`resend_count = 1`、`event_id` 不變、`last_status_code = 200` |
| `event_preserved` | ✅ | 4 次 attempt 全部同一 `event_id`（同一 `webhook_deliveries` row） |

**LOW-01**：dead_letter 之所以喺 attempt 3 發生，靠 E2E env `LT_PLUGIN_DISPATCH_MAX_ATTEMPTS=3`；**產品預設係 4**（`DispatcherConfig::default().max_attempts = 4`）。即係「上限」呢條規則本身未被驗（只驗咗「設咗 3 就 3 死」）。建議另跑一組 `MAX_ATTEMPTS=2`（或直接對 `plugin_complete_attempt` 做 integration test）確認上限真係由參數決定而唔係寫死 3。

**LOW-02**：退避只斷言「next_attempt_at > completed_at」，冇斷言**具體**延遲（base×2ⁿ⁻¹）。我實測數值啱（1s→2s），但斷言本身容錯鬆（例如 0.1s 延遲都會過）。建議直接斷言 `next_attempt_at` 落在 `completed_at + expected_delay ± ε`。

### 3.3 🔴 W3 — **PASS（語意清楚，response signature 有正確標示）**

**`response_signature_verified=false` 係咩意思？**
產品**根本冇**驗 response 簽名。`crates/lt-plugins/src/dispatcher.rs:210-221` 只睇 HTTP status：
```rust
Ok(response) if response.status().is_success() => (Some(...), None)   // 2xx = delivered
Ok(response) => { /* 任何非 2xx 一律當可重試失敗 */ }
```
所以 `false` 係 **E2E 自己**嘅量度：mock 故意回一個錯嘅 `x-lt-signature`（64 個 0），E2E 用自己嗰條 HMAC secret 重算期望值再比對 → 唔相符 → `false`。
E2E 註釋同 evidence 都寫得好清楚（:229 `E2E itself must reject the mock response signature and must never label it verified`；evidence `product_semantics: "dispatcher accepts any 2xx HTTP status; it does not validate response signatures"`）。
**⇒ 語意清楚、冇誤導，PASS。**
（延伸觀察見 LOW-03：產品層面「插件回應簽名」係一個**冇實作**嘅契約 —— 即係話插件可以任意改回應 body 而 delivery 仍然 `delivered`。）

**`replay_http=201` 同 `same_event_delivery_rows=1` 有冇矛盾？冇。**
- `replay_http=201` = **第二次** `POST /api/v1/pos/checkout`（同一 `Idempotency-Key`）嘅 HTTP status。產品喺 idempotent replay 時回 **201 Created + 原 order**（`assert.equal(replayed.body.id, original.body.id)` 已經釘死語意：係「同一張單」，唔係新單）。
- `same_event_delivery_rows=1` = 對 (plugin, event_id) 嘅 delivery row 數。replay 冇產生新 order → 冇新 outbox event → 冇新 delivery → 維持 1。
- 互補證據（DB）：`outbox_rows=1`、`all_plugin_delivery_rows=1`、`attempt_rows=1`、mock 端 `/w3-replay` 真實 HTTP 數 = 1。

**⇒ PASS**（語意已釘死，唔會誤讀）。
**LOW-04**：`replay_http=201` 而唔係 200，係產品 idempotent replay 嘅真實行為（值得寫入文件，但唔構成缺陷）；另外 `replay_http_attempts=1` 同 `attempt_rows=1` 講嘅係 HTTP 次數，命名可以更直白。

### 3.4 🔴 W4（跨組織零洩漏）— **PASS，但冇第三個 org 對照**

- **真計？** 底層斷言係真計：
  - HTTP 層：`recordsFor('/w4-org1').length === 0`（org2 落單後，org1 插件收到 **0** 個真 HTTP）；`recordsFor('/w4-org2').length === 1`（org1 落單後，org2 插件 **冇**多收）。
  - DB 層：`org2_plugin_delivery_rows = 0`（org1 插件因 org2 事件而產生嘅 delivery = 0）、`wrong_org_rows = 0`（該 event 嘅 delivery 若屬另一 org 就係 0）、`org2_event_delivery_rows = 0`。
  - 我 DB 快照交叉驗證：org2 事件只去 `/w4-org2`（1 條 delivery）；org1 事件去 `/events`＋`/w4-org1`＋`/w3-replay`（3 條，全部 org1），**冇一條落到 org2 插件**。
- **但 evidence 摘要係硬寫字面量**：`cross_org_http_leaks: 0, cross_org_delivery_rows: 0`（plugin-failures.mjs:393）同 `W4_PASS … cross_org_http_leaks=0 cross_org_delivery_rows=0` 呢行 log 係**寫死嘅 0**，唔係由實際計數算出。因為啲 assert 喺之前跑，唔構成假綠，但係摘要欄位有誤導性 → **LOW-05**：建議改成由 `recordsFor(...).length` 同 DB count 動態填。
- **冇第三個 org（org3）對照** → **LOW-06**：目前只證「org2 唔會漏去 org1」同「org1 唔會漏去 org2」。建議加 org3（只登記插件、唔落單），斷言 org1/org2 任何事件都唔會產生 org3 delivery（`plugin_insert_delivery` 有 `organization_id=v_org` 嘅硬護欄，但事件層冇第三方 org 對照）。
- **LOW-07**：org2 插件係用 raw SQL `plugin_create(...)` 建立（:324），唔係經 API 註冊。呢個係 fixture（唔係斷言），但代表 **W4 唔覆蓋「org2 用 API 註冊插件」嘅組織隔離**（該路徑會經 `plugin_create` 同一個 definer function，所以風險低，但 E2E 層面冇證）。

### 3.5 冇 silent skip — **PASS**

- 全檔 grep：`catch {}` → **0**；`catch (e) {}` 空catch → **0**；`process.exit(0)` → **0**；`process.exitCode` 只喺 4 處出現，全部係 `= 1`（:1124/1132/1143）或讀取（:1150）。
- `e2e/plugin-failures.mjs`（新增 404 行）**完全冇 try/catch** → 任何斷言失敗都會直接 propagate，唔會被吞。
- `e2e/run.mjs` 嘅 catch 全部屬良性（JSON parse 失敗、kill 已死進程、cleanup 收集問題）**或者**會 push 入 `problems` → `fail()`。
- 條件式跳過只有 `E2E_ORPHAN_FIXTURE === "1"`（:524，係**加**測試 fixture，唔係跳過測試）。
- 結論：`W1–W4` **冇任何路徑可以靜靜 skip 而報綠**。

### 3.6 原 8 階段 ＋ S1–S7 有冇被削弱 — **PASS（純 additive）**

用 git object store 嘅 checkpoint 做 byte-level diff（作者工作嘅前一版 `refs/orca/checkpoints/60180ee5…/turn-6a978ce9…` = 2026-12-30 01:15:47，當時**未有** `plugin-failures.mjs`）：

- `e2e/` 差集只有三樣：`e2e/plugin-failures.mjs`（新增）、`e2e/run.mjs`（修改）、`e2e/README.md`（新增說明）。`hardening.mjs` / `hardening.test.mjs` / `orphan-fixture.mjs` **零改動**。
- `e2e/run.mjs` 嘅 diff 全部係「加」，冇一條舊斷言被刪或被放寬：
  1. `import { runPluginFailureScenarios } from "./plugin-failures.mjs";`
  2. mock webhook server 由「全機共用一把 `hmacSecret`」改成「per-path `webhookTargets`（每條 path 有自己 secret + behavior）」，並新增 `webhookTargets.set("/events", { secret: hmacSecret, behavior: "validOnly" })` 令舊 `/events` 路徑行為**等價不變**（原本就係用 `hmacSecret` 驗簽）。
  3. Step 7 之後、Step 8 之前插入 `await runPluginFailureScenarios({...})`。
  4. 舊斷言全部原封不動：`STEP7_PASS … signature_verified=true attempt_count=1 http=200`、S1–S7 嘅 assert 一律冇動。
- 對照組：`run.mjs` 由 00:32 → 01:15 嗰段 diff 係**另一件工作**（孤兒 Chrome fixture：`ORPHAN_ASSERT`／`reapOrphanedChromes`），而且係**加**斷言，唔係減。
- **⇒ 原情境冇被削弱 ✅**

### 3.7 `crates/**` 零改動 — **PASS（git blob 級比對）**

repo 冇可用 git 歷史（全部檔案 untracked），所以用 orca checkpoint object store 做 blob 級比對：

```
find crates -type f | xargs git hash-object      → 167 個 blob
每個 checkpoint（refs/orca/checkpoints/*）嘅 crates/ tree → git ls-tree -r <ref> -- crates/
結果：2026-12-29 23:52 之後嘅**每一個** checkpoint，crates/ 167 個 blob 與工作區**完全相同**
（MATCH）；crates/ 最後一次變動係 2026-12-29 21:31（10 個檔案），早於插件工作（01:15–01:22）。
```

作者嘅 W1–W4 工作窗口 = 2026-12-30 01:15:47（`60180ee5` checkpoint，run.mjs 尚未 import `plugin-failures.mjs`）→ 01:22（`run.mjs` mtime）。
該窗口內 `crates/**` **零 blob 變動** ✅
（既有 migration 亦逐位元組相同 —— 全部 `.sql` 都在 crates tree 內，一致。）

### 3.8 禁區 — **PASS**

以 `60180ee5`（插件工作前）為基準逐個 blob 比對：

| 禁區 | 差異 |
|---|---|
| `docs/**` | **只有 `docs/orca-run.md` 同 `docs/trust-log.md` 兩份帳檔**（允許清單內） |
| `prototype/**`、`guides/**`、`web-admin/**`、`infra/**`、`.github/**`、`docker/**`、`openapi/**`、`scripts/**`、`spikes/**` | **零差異** |
| 根 `README.md`、`ENGINEERING.md`、`CODE_OF_CONDUCT.md`、`CONTRIBUTING.md`、`LICENSE`、`SECURITY.md`、`Cargo.toml`、`Cargo.lock` | **零差異** |
| `docker-compose.yml`、`docker-compose.runtime-role.yml`、`.env.example` | **零差異** |
| `pos-terminal/**` | **零差異**（`npm ci` 只產生 `pos-terminal/node_modules/`，已被 `pos-terminal/.gitignore:1` 忽略，`git check-ignore` 確認） |

（`git status` 顯示 `M README.md` 係 review worktree 建立時嘅既有狀態，blob 比對顯示與插件工作前嘅 checkpoint **完全一致**，唔係作者改嘅。）

### 3.9 回歸 — 見 §5

---

## 4. W1–W4 逐個判斷

| 場景 | 判斷 | 要點 |
|---|---|---|
| **W1** 重試 → dead_letter → 手動重送 → delivered | ✅ **PASS（硬）** | 全部係真 HTTP + 真 DB row；`next_attempt_at` 真被驗（指數退避 1s→2s，下一次 attempt 落喺排程後）；`attempt_count` 由真 HTTP 次數同 attempt log 雙重對數；`dead_letter` 同 resend 都係產品定義行為（讀碼確認）；4 次 attempt 全同一 `event_id` |
| **W2** 壞插件唔卡住同組織（PLG-S6） | ⚠️ **PASS 但斷言硬度不足（MEDIUM M-01）** | Mutation A 證明 W2 對「停用插件 raise」呢類真係守得住（紅）；但 DB 快照證實壞筆從未同健康筆同批，health 係喺壞筆 dead_letter 之後先建立 → 「同 batch 唔卡」未被驗。建議見 §3.1(b) |
| **W3** 簽名真驗 + 重放唔加倍 | ✅ **PASS** | request 簽名係 receiver 端**獨立**用自己 secret 重算（`assertWire`：`signature_verified`、`timestamp_verified`、格式 `sha256:64hex`）；`response_signature_verified=false` 語意正確並清楚標示為 E2E 自身量度（產品根本不驗 response 簽名）；`replay_http=201` 係 replay 請求自身 status、`same_event_delivery_rows=1` 係 delivery row 數，兩者唔矛盾且有 `body.id` 相等 + outbox/attempt/mock HTTP 數三重佐證 |
| **W4** 跨組織零洩漏（PLG-S2） | ✅ **PASS** | 真 HTTP 計數（org1 mock 收 0 個 org2 請求、org2 mock 只收自己 1 個）＋真 DB 計數（`wrong_org_rows=0`、`org2_event_delivery_rows=0`）＋我獨立 DB 快照交叉驗證（org2 事件只 1 條 delivery、org1 事件 3 條全部 org1）。**冇 org3 對照**（LOW-06） |

---

## 5. 回歸結果

| 項目 | 指令 | 結果 |
|---|---|---|
| fmt | `cargo fmt --all --check` | ✅ `FMT_CLEAN`（exit 0） |
| clippy（CE，workspace） | `cargo clippy --workspace --all-targets -- -D warnings` | ✅ exit 0，零 warning |
| clippy（EE） | `cargo clippy -p lt-api --all-targets --features ee -- -D warnings` | ✅ exit 0，零 warning |
| 測試（CE） | `cargo test --workspace --no-fail-fast` | ✅ **CE_BINARIES=65 passed=256 failed=0**（同作者宣稱「CE 256／0」一致） |
| 測試（EE） | `cargo test -p lt-api --features ee --no-fail-fast` | ✅ **passed=244 failed=0**（33 個 binary，同作者宣稱「EE 244／0」一致） |
| OpenAPI | `cargo run -q -p lt-api --bin gen-openapi -- /tmp/openapi-gen.json` 再 diff | ✅ **OPENAPI_DIFF_0**（兩邊 SHA-256 同為 `0eeacde815e002852681bcbad06238922794648210f5edacd2aa8f605a158648`；生成去 /tmp，**冇**寫入 repo 嘅 `openapi/openapi.json`） |
| 既有 migration | crates tree blob 比對 | ✅ 逐位元組相同（見 §3.7） |

> 註：`crates/**` 本身零改動（§3.7），所以呢啲回歸反映嘅係**基線**狀態，而唔係作者引入嘅風險。
> （第一次跑 CE 時我用 `head -40` 截斷咗輸出，只見到 219；重跑完整版確認係 65 個 binary／256 個 test 全綠。）

---

## 6. 新 findings（未覆蓋嘅插件失敗路徑，按優先次序）

| # | 級別 | 發現 | 建議 |
|---|---|---|---|
| **M-01** | **MEDIUM** | W2 冇真正測到「同一 claim batch 內壞行唔會卡住後面健康行」：壞 delivery 喺健康 delivery 建立前已 dead_letter（實測：34.917156 vs 34.971842），兩筆從未同批 | 見 §3.1(b)：令兩插件首次都 500 令退避同時到期 → 停用壞插件 → 斷言健康 attempt 嘅 `signed_at` == 壞筆 dead_letter 嘅 `updated_at`（同一 tx ⇒ 同批），唔等就要紅 |
| **F-02** | MEDIUM | **傳輸層失敗完全冇覆蓋**：連線拒絕 / DNS / TLS 錯誤 / 回應慢過 `request_timeout`（E2E 設 2s）。dispatcher 對 `Err(error)` 會 `status_code=None` → pending + 退避 → 最終 dead_letter，`last_status_code` 留 null、`last_error` 帶 transport 錯誤。呢個係真實世界最常見嘅插件失敗模式，E2E 一格都冇 | 加一個 `connectionRefused` behavior（mock 指向一個關閉 port）＋ 一個 `slowResponse`（> 2s），斷言 delivery 轉 pending/dead_letter 且 `last_status_code IS NULL`、`last_error` 非空 |
| **F-03** | MEDIUM | **非 2xx 一律當可重試**：產品對 401/404/409/429 同 500 一視同仁（dispatcher 只分 `is_success()`），永久性錯誤都會照退避重試到 dead_letter。E2E 只測 500 | 產品層面建議區分可重試（5xx/429）與不可重試（4xx）；E2E 至少加一個 404 場景並把現行行為釘死（否則將來行為改變冇守門） |
| **F-04** | LOW | **delivery 層冇測到「同一 event_id 派兩次」**：W3 嘅重放係 POS 層 idempotency（唔會產生第二個 outbox event），所以 `plugin_insert_delivery` 嘅 `on conflict(plugin_id,event_id) do nothing`（delivery 層去重）**冇被行使** | 加場景：將已 publish 嘅 outbox event 嘅 `published_at` 設回 null（或直接再叫一次 enqueue），斷言 delivery row 仍然 1、HTTP 仍然 1 |
| **F-05** | LOW | `webhook_dispatch_skips`（unsupported_event_type / organization_unresolved / no_subscribers）完全冇覆蓋 | 加一個「冇任何插件訂閱該 event type」場景，斷言 skip 被記錄且**冇**產生 delivery |
| **F-06** | LOW | `POST /api/v1/webhooks/deliveries/resend-batch`（批次重送死信）冇覆蓋；亦冇測「delivery 仲 pending 時 resend 應被拒（409）」 | 加批次重送場景（成功／部分失敗兩種） |
| **F-07** | LOW | 停用插件時**已經 claim 緊**（in-flight）嘅 delivery 仍會照發 HTTP（claim 已經發生）—— W2 只覆蓋「停用前未 claim」嘅情況 | 屬邊界情況，可在 evidence 註明 |
| **F-08** | LOW | 兩個 dispatcher worker 並行 claim（`for update skip locked`）冇覆蓋 | 屬 concurrency 範圍，E2E 難做；建議留給 integration test |
| **LOW-01** | LOW | dead_letter 之所以 attempt 3 係靠 env `LT_PLUGIN_DISPATCH_MAX_ATTEMPTS=3`（產品預設 4）；「上限」規則本身未被驗 | 加一組 MAX_ATTEMPTS=2 或單元測試 `plugin_complete_attempt` |
| **LOW-02** | LOW | 退避只斷言 `next_attempt_at > completed_at`，未斷言具體延遲（實測 1s→2s 啱，但斷言鬆） | 斷言 `next_attempt_at` ≈ `completed_at + expected_delay` |
| **LOW-03** | LOW | **產品冇實作「插件回應簽名」**：dispatcher 只睇 HTTP status，插件可以任意改回應 body 而 delivery 仍然 `delivered`。W3 只係「記錄咗呢個事實」，冇當成缺陷 | 產品層面決定：若要回應簽名，需新增驗證；若唔要，應在 plugin API 文檔寫明「回應內容不受保護」 |
| **LOW-05** | LOW | W4 evidence 嘅 `cross_org_http_leaks` / `cross_org_delivery_rows` 係**寫死 0**（plugin-failures.mjs:393），唔係由實際計數算出；W1 嘅 `W1_PASS statuses=…` 同樣係寫死字面量 | 改成由真實計數動態填充，令 evidence 唔會誤導 |
| **LOW-06** | LOW | W4 冇第三個 org（org3）對照。留意 `wrong_org_rows = 0` 其實係**與 org 數目無關**嘅不變式（任何「事件 org ≠ 插件 org」嘅 delivery 都會計入），所以「派發畀所有 org」呢類 bug 已經守得住；缺嘅係**真實存在**一個 org3 + org3 插件，用嚟證明 fan-out 只揀同事件 org 且已訂閱嘅插件 | 加 org3（只註冊插件、唔落單），斷言 org1/org2 任何事件都唔會產生 org3 delivery |
| **LOW-07** | LOW | org2 插件用 raw SQL `plugin_create` 建立（fixture），冇覆蓋「org2 經 API 註冊插件」嘅組織隔離 | 如時間允許改用 API 註冊 |

---

## 7. 未驗證項（時間盒內冇做／做唔到）

1. **`E2E_ORPHAN_FIXTURE=1` 模式**：我冇跑注入孤兒 Chrome 嘅分支（只跑正常模式，3 次都 `orphans=0`）。該分支屬另一件工作（e2e-orphan），唔屬 W1–W4。
2. **Redocly OpenAPI lint**（`npx @redocly/cli lint`）冇跑（需網絡下載）。
3. **跨平台／CI 環境**：只喺本機 macOS + 本機 Chrome + 容器 postgres 驗證。
4. **EE license 有效期**：E2E 自簽 24h license，屬 E2E 既有設計，唔在本次範圍。
5. **`docs/orca-run.md` / `docs/trust-log.md` 兩份帳檔嘅內容對帳**：只做咗 blob 差異（確認只係呢兩份改動），未逐行核對內容屬於插件工作。
6. **作者 checkpoint 之後嘅工作**：作者工作喺 01:15–01:22 之間完成，其後只有我自己嘅 checkpoint（`fc557b7…`）；若作者曾改完 crates 再還原，git 無痕跡可追（我只可證「所有 checkpoint 上 crates/ 一致」）。
7. **W3 產品層「response 簽名應否存在」**：我只確認「產品冇實作」，冇查 product spec/PRD 係咪要求過（`docs/**` 只讀到 orca-run/trust-log 兩份帳檔的 blob 差異）。

---

## 8. 附錄：核心證據節錄

### A. W1 交付嘗試（DB 快照，run #3）

```
w1-retry  created 30.359105   status delivered   ac=1  naa=33:52:33.635502
  attempt 1 signed_at 30.360901 completed 30.362403 manual=False   ← HTTP 500
  attempt 2 signed_at 31.383461 completed 31.386499 manual=False   ← HTTP 500（排程後）
  attempt 3 signed_at 33.419828 completed 33.421785 manual=False   ← HTTP 500 → dead_letter
  attempt 1 signed_at 33.635502 completed 33.637124 manual=True    ← 手動 resend → HTTP 200 → delivered
（attempt_no 重設為 1 ＝ `plugin_resend_delivery` 將 attempt_count 歸零；manual=True 證明真係產品 resend 路徑）
```

### B. W2 交付嘗試（DB 快照，run #3）— M-01 嘅關鍵

```
w2-bad  (event 425acf0d)  created 33.903947
   attempt1 signed_at 33.906388 completed 33.910483  → pending, naa=34.910483
   dead_letter 於 updated_at = 34.917156             ← 壞筆已結算
w2-good (event 425acf0d)  attempt1 signed_at 33.906388 completed 33.909588  ← 同 event1 同一 claim tx
w2-good (event c3c73cf7 = 健康第二 event)  created 34.971842
   attempt1 signed_at 34.975209 completed 34.978509  ← 建立時間已晚過壞筆 dead_letter 54.7ms
⇒ 壞筆與健康第二筆從未同批
```

### C. Mutation A（紅）

```
E2E_FAIL Error: E2E_FATAL: W2 healthy second event despite disabled bad plugin timed out after 20000ms
    at async runW2 (…/e2e/plugin-failures.mjs:186:22)
E2E_EXIT code=1 duration_ms=35005
（lt-server log：webhook dispatcher database failure error=plugin … is inactive or signing secret is missing，每 50ms 重覆）
```

### D. 還原驗證

```
mutation 前 / 還原後 SHA-256（crates/lt-plugins/migrations/0001_plugins_init.sql）：
  0932748be5c303a1d47bf4327c17cb8655a8c892e00f8b14876ea503c876df26   （兩次完全一致）
整棵 crates/ tree（167 個 blob）與 mutation 前逐位元組相同：CRATES_TREE_IDENTICAL_TO_PRE_MUTATION
還原後重新 build → node e2e/run.mjs → E2E_PASS duration_ms=17558
```

### E. 收尾狀態（全部工作完成後再驗一次）

```
$ select count(*) from pg_database where datname like 'lemon_e2e%';   → 0
$ ps | grep -E "lt-server|vite|chrome-headless|node e2e/run.mjs"      → 0 行
$ lsof -iTCP:18130 -iTCP:18131 -iTCP:18132 -sTCP:LISTEN              → 0 行
$ shasum -a 256 crates/lt-plugins/migrations/0001_plugins_init.sql   → 0932748b…df26（= 原始）
$ crates/ 167 個 blob vs 原始基線                                     → CRATES_IDENTICAL_TO_ORIGINAL_BASELINE
$ git status                                                        → 只有本 report 檔係新增（README.md 嘅 M 係 review worktree 建立時已有）
```

**0 殘留 ✅**（冇 kill 過任何非本次 run 嘅 process；冇碰 live `lemon` 庫；冇跑根 `docker compose`）。
