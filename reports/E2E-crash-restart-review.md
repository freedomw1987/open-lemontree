# E2E 崩潰重啟（R1–R4）— 獨立驗證 review

> **Reviewer**：獨立 reviewer（未參與實作）
> **日期**：2026-12-30
> **被審對象**：`e2e/crash-restart.mjs`（694 行）、`crates/lt-plugins/migrations/0001_plugins_init.sql`
> **基線 commit**：`8262db145dcec6a38893e1cf7fdb6c635a34ccea`（作者交付 checkpoint，內含 `e2e/crash-restart.mjs`，確認係正確基線）
> **裁定**：**E2E 崩潰重啟 建議收貨（PASS）** — 但附 1 個 MEDIUM 級未驗證路徑（見 §9-F1），建議作者補做或列為已知缺口。

---

## 0. 我做過乜（執行摘要）

| 項目 | 結果 |
|---|---|
| 自己跑 `node e2e/crash-restart.mjs` | **PASS**，`duration_ms=71803`（`E2E_PASS`） |
| 真崩潰核對（SIGKILL vs graceful） | **PASS** — 4 次崩潰全部 `signal=SIGKILL`，無 silent skip |
| R1 `snapshot_byte_equivalent` | **真對照**（逐欄 deepEqual，9 張表全行），唔係「行數一樣」 |
| R2 原子 rollback + 同 key 重試 | **PASS** — 真 HTTP、真 pg_sleep 崩潰窗口、DB 斷言全 0 |
| R3 at-least-once | **PASS** — 真 HTTP 次數支撐，DB 真 COUNT，成功投遞 **恰好 1** |
| R4 兩個並發同時崩潰 | **PASS** — `post_restart_500=0 stuck=0 retries=2 distinct_orders=2` |
| 自己做 mutation | **已做 M1 → 對應情境紅**（R3 RED），還原後 **SHA-256 完全一致** |
| `cargo fmt --all --check` | **PASS** |
| clippy CE + EE | **PASS**（0 warning，`-D warnings`） |
| `cargo test --workspace`（CE） | **PASS** — 65 binaries／**258 passed**／0 failed（exit 0） |
| `cargo test -p lt-api --features ee`（EE） | **PASS** — 33 binaries／**246 passed**／0 failed（exit 0） |
| `gen-openapi` diff | **PASS** — `OPENAPI_DIFF_0`（生成到 /tmp 再 diff，repo 檔案零改動） |
| 禁區零差異 | **PASS** — 244 個禁區檔案逐 blob 比對 **0 diff** |
| `crates/**` 零改動 | **PASS** — 169 個檔案逐 blob 比對 **0 diff** |
| 原 E2E `node e2e/run.mjs` | **未跑**（見 §7，環境受阻，非代碼問題） |

---

## 1. 🔴 真崩潰核對（核心）

### 1.1 係真 `SIGKILL`，唔係優雅 shutdown

`e2e/crash-restart.mjs:193-203`：

```js
async function crashServer(context, crashPoint) {
  const server = context.currentServer;
  assert.ok(server && !server.exited, `${context.name}: crash target must be this run's live lt-server`);
  const pid = server.child.pid;
  process.kill(pid, "SIGKILL");
  await server.exitPromise;
  assert.equal(server.signal, "SIGKILL", `${context.name}: crash must be SIGKILL, not graceful shutdown`);
  context.evidence.crashes ??= [];
  context.evidence.crashes.push({ point: crashPoint, pid, signal: server.signal, exit_code: server.exitCode });
  log(`CRASH_ASSERT ${context.name} point=${crashPoint} pid=${pid} signal=SIGKILL graceful=false`);
}
```

判定：**PASS**

- 係 `process.kill(pid, "SIGKILL")`，唔係 `SIGTERM`／唔係關 socket。
- **有真斷言**：等 `exitPromise` 後 `assert.equal(server.signal, "SIGKILL")`。
  - `signal` 來自 Node child_process `exit` 事件嘅第二個參數；只有真正被 `SIGKILL` 訊號殺先會係 `"SIGKILL"`（自行 `exit()` 就係 `code=null, signal=null`）。
  - 即係話：**如果 runner 用咗任何優雅路徑（SIGTERM／stdin close／`exit()`），呢個 assert 一定紅**。呢個斷言係真嘅「唔准偷換」保險。
- **每次真有 kill、有 pid 有 signal**：我實跑 log 每個場景都有 `CRASH_ASSERT` 行，四個 pid 各自獨立：

```
CRASH_ASSERT R1 ... pid=6436 signal=SIGKILL graceful=false
CRASH_ASSERT R2 ... pid=6531 signal=SIGKILL graceful=false
CRASH_ASSERT R3 ... pid=7059 signal=SIGKILL graceful=false
CRASH_ASSERT R4 ... pid=7212 signal=SIGKILL graceful=false
```

- **有冇 silent skip？冇。**
  - `crashServer` 冇 `try/catch`、冇 `if (kill 失敗) return`。
  - `process.kill` 若果目標唔存在會 throw（ESRCH）→ 直接 fail，唔會靜靜哋跳過。
  - `assert.ok(server && !server.exited, ...)` 防止「kill 一個已死嘅 process」冒充崩潰。
  - `assert.equal(server.signal, "SIGKILL")` 防止「kill 咗但 signal 唔對」。
  - 四個場景各自都有 `crashServer()` 呼叫（`runR1:440`、`runR2:463`、`runR3:508`、`runR4:566`），冇任何場景跳過崩潰。
  - 對照：`stopChild()`（`e2e/crash-restart.mjs:204-219`）先 SIGTERM 再 5 秒後 SIGKILL —— 呢個係**清理**路徑（`PROCESS_STOP`），唔會污染 `CRASH_ASSERT` 嘅 `signal=SIGKILL` 證據（清理行嘅 `signal` 係另外 log）。

### 1.2 補註：崩潰嘅係「自己起嘅」server

`startChild()`（`:146-178`）以 `detached: true` 起 `target/debug/lt-server`，記錄 `child.pid`；`crashServer` 只殺 `context.currentServer.child.pid`。唔會殺到容器內嘅 api（`open-lemontree-api-1`）或者任何外部程序。✔

---

## 2. 🔴 R1 嘅 `snapshot_byte_equivalent=true` 係咩意思

### 2.1 結論：**真對照**，唔係「行數一樣」 → **PASS**（唔使報 MEDIUM）

`businessSnapshot()`（`:326-338`）對 org 逐張表抽 **全行 `row_to_json`**：

```sql
select json_build_object(
  'orders',          (select coalesce(json_agg(row_to_json(o) order by o.id),'[]')   from sales_orders o where o.organization_id='...'),
  'order_lines',    (... from sales_order_lines l join sales_orders o ...),
  'payments',       (... from sales_payments p join sales_orders o ...),
  'returns',        (... from sales_returns r ...),
  'return_lines',   (... from sales_return_lines l join sales_returns r ...),
  'stock_ledger',   (... row_to_json(s) order by s.sequence ...),
  'fifo_layers',    (... row_to_json(f) order by f.sequence ...),
  'journal_entries',(... row_to_json(j) order by j.sequence ...),
  'journal_lines',  (... row_to_json(l) order by l.entry_id,l.line_no ...));
```

R1 然後做（`:447-448`）：

```js
const after = await businessSnapshot(context, "r1_after");
assert.deepEqual(after, before, "R1 every completed order/return/payment/ledger/FIFO/journal row must survive restart byte-for-byte");
```

判定點：

1. **`row_to_json` 帶齊每一欄**（包括 `created_at`／`updated_at`／`request_hash`／`idempotency_key`／`fifo_allocations` 等），唔係 `count(*)`、唔係 `count(distinct id)`。
2. **`assert.deepEqual` 來自 `node:assert/strict`**（`:4` `import assert from "node:assert/strict"`）→ 等於 `deepStrictEqual`，對巢狀物件／陣列逐欄遞歸比對，型別都要一致。
3. 對比對象係**整棵 9 張表**（order / line / payment / return / return_line / ledger / FIFO / JE / JL），任何一格值唔同（多一行、少一行、時間戳差一微秒、金額差一厘）都會紅。
4. 所以 `snapshot_byte_equivalent=true` 嘅意思係：**「崩潰＋重啟之後，org 嘅業務資料逐行逐欄同崩潰之前完全一樣」** —— 真對照。

### 2.2 但要講清楚嘅限制（LOW，非阻收）

- **R1 嘅崩潰點係「交易之間」**：`:440` 註明 `point="R1 after receipt + checkout + partial return committed"` —— 即係所有交易**已 commit** 之後先殺。R1 證明嘅係「**已提交**資料喺 SIGKILL＋重啟後唔會消失／唔會變」，**唔係**「寫到一半嗰筆會唔會變半寫入」。
  - 「寫到一半」嘅情況由 R2／R4 覆蓋（見 §3、§5），分工合理。
- **snapshot 範圍未包**：`outbox_events`、`webhook_deliveries`、`webhook_delivery_attempts`、`plugin_secrets`、`users`／`roles`、以及 `sales_orders` 以外嘅 `inventory_receipts` 母表行。R1 嘅「持久化」結論**只適用於上列 9 張業務表**。
  - 注意：`stock_ledger` 有入（reference_type=inventory_receipt），但 `inventory_receipts` 母表本身唔喺 snapshot 入面。

---

## 3. 🔴 R2 真實性（崩潰中 transaction ＋ 原子 rollback ＋ 同 key 重試）

### 3.1 「請求已送出、回應未收到」 — **PASS**

`crashingRequest()`（`:100-130`）用 raw `http.request`：

```js
request.once("finish", () => { state.sent = true; markSent(); log(`REQUEST_SENT ... response_received=false`); });
request.once("response", (response) => { state.responseReceived = true; ... });
```

- `finish` = request body 已完全交俾 socket（真送出）。
- `response` = 收到 HTTP 回應。

`assertRequestCrashed()`（`:401-408`）斷言：

```js
assert.equal(request.state.sent, true, `${label}: HTTP request body must have been sent before SIGKILL`);
assert.equal(request.state.responseReceived, false, `${label}: response must not have been received before SIGKILL`);
assert.ok(outcome.error, `${label}: killed request must end in a transport error, ...`);
```

我實跑 log：

```
REQUEST_SENT R2 /api/v1/pos/checkout response_received=false
CRASH_WINDOW R2 sleeping_journal_transactions=1 request_sent=true response_received=false
CRASH_ASSERT R2 point=R2 checkout sent; transaction sleeping before journal_entries INSERT; no response pid=6531 signal=SIGKILL graceful=false
REQUEST_CRASH_ASSERT R2 r2_request sent=true response_received=false transport_error=true
```

→ **真送出、真無回應、被殺後以 transport error 收尾**。唔係「請求根本冇發出去」嘅假崩潰。

### 3.2 交易**喺寫入中途**被殺 — **PASS**（SQL 證據）

崩潰點係用一個 temporary trigger 製造嘅，唔係靠 sleep 撞彩：

`installCrashTrigger()`（`:378-382`）：

```sql
create function e2e_crash_pause_<ctx>() returns trigger language plpgsql as $$
  begin if new.source_type='pos_sale' then perform pg_sleep(30); end if; return new; end; $$;
create trigger e2e_crash_pause before insert on journal_entries
  for each row execute function e2e_crash_pause_<ctx>();
```

→ trigger 係 **BEFORE INSERT ON journal_entries**，即係 transaction 已經寫咗 `sales_orders`（同埋 `stock_ledger`／`fifo_cost_layers`），正要 INSERT 分錄時卡死。**寫入中途** ✔

`waitCrashWindow()`（`:389-400`）唔係靠日誌，而係**查 `pg_stat_activity` 證明真有一個 backend 睡喺度**：

```sql
select ... from pg_stat_activity
 where datname='<db>' and state='active' and wait_event_type='Timeout' and wait_event='PgSleep';
```

並且 `assert.ok(rows.length >= 1, "at least one real write transaction must be sleeping inside journal INSERT")`。

→ 只有真係有個寫入 transaction 卡喺 journal INSERT 先會過；呢個係**由 DB 側獨立佐證**嘅崩潰窗口，唔係 runner 自己講。**PASS**。

### 3.3 「原子」係真驗定？ — **PASS**（要麼整筆、要麼完全冇）

`assertRolledBack()`（`:409-418`）做兩層斷言：

**第一層 — 全量 snapshot 逐欄對照**（唔係只查 order 數量）：

```js
const after = await businessSnapshot(context, label);
assert.deepEqual(after, before, `${context.name}: crashed writes must roll back atomically; no order/journal/ledger half-write is allowed`);
```

**第二層 — 逐個 idempotency key 查 `sales_orders`（必須 0 行）**：

```sql
select coalesce(json_agg(json_build_object(
  'key',key,
  'order_count',(select count(*) from sales_orders
                   where organization_id='<org>' and idempotency_key=key)
  order by key),'[]')
from unnest(array['<key1>']) as key;
```

→ `assert.equal(Number(row.order_count), 0, "crashed checkout must be entirely absent before retry")`

我實跑 log（**貼 SQL 輸出**）：

```
ROLLBACK_PASS R2 snapshot_byte_equivalent=true orders=0 journals=0 ledger=0 half_writes=0
```

**點解呢個係「真原子」而唔係「睇落冇 order」**：
- 斷言係 `deepEqual(after, before)` —— 崩潰前嘅 snapshot 同崩潰後嘅 snapshot **逐欄一樣**。如果 transaction 係 non-atomic（例如 `sales_orders` commit 咗但 `journal_entries` 未 commit），`after` 就會多一行 order／少幾行 ledger／JE，`deepEqual` 一定紅。
- 再加埋「該 key 嘅 `sales_orders` 行數 = 0」——證明**唔係「order 存在但係 another key」**呢種假象。
- 加上 `assertInvariants()`（`:310-325`）再檢 10 條 half-write 不變式全部 0：
  `unbalanced_entries` / `journal_entries_without_lines` / `journal_lines_without_entry` / `pos_journal_without_source` / `pos_sale_ledger_without_order` / `pos_return_ledger_without_return` / `receipt_source_mismatch` / `fifo_layer_without_ledger` / `pos_order_status_mismatch` / `pos_return_without_journal`。

**補充（技術誠實）**：rollback 係由 **Postgres 放棄被殺 backend 嘅 transaction** 做嘅，唔係應用層自己 rollback。`assertRolledBack` 之前 runner 先做咗 `dropCrashTrigger()`（`:466`），而 `DROP TRIGGER ON journal_entries` 需要該表嘅 lock —— 呢個**隱含地同步咗**「舊 backend 已經 abort 完」，所以唔存在「睇到未 rollback 嘅中間狀態就斷言」嘅 race。呢個係好唔錯嘅設計（我特意確認過，唔係巧合）。

### 3.4 同 key 重試係真 HTTP retry（唔係直接改 DB） — **PASS**

`retryAndReturn()`（`:419-436`）：

```js
const retry  = await api(context, "POST", "/api/v1/pos/checkout", { expected: [201], idempotencyKey: key, body });
const replay = await api(context, "POST", "/api/v1/pos/checkout", { expected: [201], idempotencyKey: key, body });
assert.equal(replay.body.id, retry.body.id, `${label}: same idempotency key must return the same order`);
```

- 兩次都係**真 HTTP POST**（`api()` → `fetch`），都帶 `Idempotency-Key` header（`:85`）。
- 重試同 replay 都期望 **201**（唔係 409／200 假成功）。
- 跟住再用 DB 對數（**讀取**、唔係寫入）：

```sql
select json_build_object(
  'order_id',o.id,
  'order_count',(select count(*) from sales_orders where organization_id=o.organization_id and idempotency_key=o.idempotency_key),
  'journal_count',(select count(*) from journal_entries where source_type='pos_sale' and source_id=o.id::text),
  'ledger_count',(select count(*) from stock_ledger where reference_type='pos_sale' and reference_id=o.id),
  'outbox_count',(select count(*) from outbox_events where event_type='order.completed' and payload->>'order_id'=o.id::text)
) from sales_orders o where o.organization_id='<org>' and o.idempotency_key='<key>';
```

→ 四個 count 全部斷言 `=== 1`。

我實跑 log：

```
IDEMPOTENCY_PASS R2 r2 retry=201 replay=201 orders=1 journals=1 ledger=1 outbox=1
R2_PASS crash_mid_checkout=true atomic_rollback=true idempotent_retry=true duplicate_orders=0 FIFO=1201
```

→ **duplicate_orders=0 有實錨**：崩潰後 0 單，重試後恰好 1 單（order/journal/ledger/outbox 各 1），replay 再唔會多單。✔

---

## 4. 🔴 R3 at-least-once（唔漏、唔重複）

### 4.1 `attempt_count 1→2` 係咪真 HTTP 次數支撐？ — **YES，但語意要講清楚**

**DB 側真實行**（我實跑 `DB_ASSERT R3 r3_final_delivery` 原樣輸出）：

```json
{"delivery_id":"9c1ff68d-b5d9-40f1-af95-214cceabdc06",
 "event_id":"a1b10b7f-35ad-405e-ac26-a14defc7b646",
 "status":"delivered","attempt_count":2,
 "next_attempt_at":"2026-12-29T21:36:26.990346+00:00","last_status_code":200,
 "delivery_rows":1,"outbox_rows":1,"secret_row_count":1,
 "attempts":[{"attempt_no":1,"status_code":500,"completed":true},
             {"attempt_no":2,"status_code":null,"completed":false},
             {"attempt_no":2,"status_code":200,"completed":true}]}
```

**對應 SQL**（`deliverySql()` `:472-482`）：

```sql
select json_build_object(
  'delivery_id',d.id,'event_id',d.event_id,'status',d.status,'attempt_count',d.attempt_count,
  'next_attempt_at',d.next_attempt_at,'last_status_code',d.last_status_code,
  'delivery_rows',(select count(*) from webhook_deliveries where plugin_id=d.plugin_id and event_id=d.event_id),
  'outbox_rows',(select count(*) from outbox_events where event_id=d.event_id),
  'secret_row_count',(select count(*) from plugin_secrets where plugin_id=d.plugin_id),
  'attempts',(select coalesce(json_agg(json_build_object('attempt_no',a.attempt_no,'status_code',a.status_code,
    'completed',a.completed_at is not null) order by a.attempted_at,a.id),'[]')
    from webhook_delivery_attempts a where a.delivery_id=d.id)
) from webhook_deliveries d where d.plugin_id='<plugin>' and d.event_id='<event>';
```

**解讀（我查過 `crates/lt-plugins/migrations/0001_plugins_init.sql` 對過語意）**：

- `plugin_claim_deliveries()`（`:409-447`）claim 一次會做兩件事：
  ```sql
  insert into webhook_delivery_attempts(delivery_id,attempt_no,claim_token,signature,signed_at,manual)
  values(v_delivery.id,v_delivery.attempt_count+1,v_claim.claim_token,v_claim.signature,v_claim.signed_at,v_delivery.resend_count>0);
  update webhook_deliveries set next_attempt_at=now()+interval '5 minutes' where id=v_delivery.id;
  ```
  → **claim 持久化 = 一行 `completed_at IS NULL` 嘅 attempt row + 一個 5 分鐘 lease**。
- `plugin_complete_attempt()`（`:449-485`）完成時先會 `update webhook_deliveries set status=v_status, attempt_count=v_attempt.attempt_no, ...`。
  → **`attempt_count` = 已「完成」嘅嘗試次數，唔係 HTTP 請求次數**。

所以三行 attempt row 對應三次真 HTTP：

| attempt row | 對應 HTTP | 來源 |
|---|---|---|
| `attempt_no=1, status_code=500, completed=true` | 第 1 次 HTTP 500 | mock sequence 1 |
| `attempt_no=2, status_code=null, completed=false` | 第 2 次 HTTP（**崩潰打斷**，claim 已持久化但未完成） | mock sequence 2（hold 唔回） |
| `attempt_no=2, status_code=200, completed=true` | 第 3 次 HTTP 200（重啟後重投） | mock sequence 3 |

- `attempt_count` 1→2：**由 `webhook_deliveries.attempt_count` 真讀出**，而 `attempt_no` 係 claim 時由 `attempt_count+1` 派生 → 所以 crash 前 claim 咗 attempt_no=2 但未完成，`attempt_count` 停喺 1；重投完成後 `attempt_count=2`。**真係由真 HTTP 結果支撐，唔係硬寫**。
- ⚠️ **語意要講清楚（LOW finding）**：`attempt_count`（2）**≠** HTTP 請求次數（3）。中斷嗰次 HTTP 有 persisted attempt row，但唔計入 `attempt_count`。測試同時 assert 咗三行 attempt row，所以「冇漏」係有證據嘅；但如果只睇 `attempt_count` 會以為只發過 2 次。建議作者喺 log 加 `http_attempts=3`（佢 evidence 內其實已經有 `http_attempts: context.webhookRecords`，只有 log 行冇印）。

### 4.2 `successful_event_deliveries=1` 係咪真 COUNT？ — **YES**

唔係寫死字串。實際斷言（`:533-539`）：

```js
assert.equal(finalDb.attempts.filter((attempt) => attempt.status_code >= 200 && attempt.status_code < 300).length, 1,
  "same event must have exactly one successful DB attempt");
assert.equal(context.webhookRecords.length, 3, "R3 HTTP sequence must be 500, interrupted, 200");
assert.deepEqual(context.webhookRecords.map((record) => record.response_status), [500, null, 200]);
assert.equal(context.webhookRecords[1].interrupted, true);
assert.equal(context.webhookRecords.filter((record) => record.response_status >= 200 && record.response_status < 300).length, 1,
  "same event must have exactly one successful HTTP delivery");
```

- DB 側：對 `webhook_delivery_attempts` 做 2xx filter → 必須 **恰好 1**。
- HTTP 側：對 mock 收到嘅 3 個 request 做 2xx filter → 必須 **恰好 1**。
- 兩邊都係真 COUNT（`filter().length`），任何一個變 2 都會紅。

### 4.3 mock 收到幾次？ — **3 次，成功 1 次**（符合「可以多過一次，但只准一個成功」）

Mock 行為（`startMock()` `:220-261`）：sequence 1 → 回 500；sequence 2 → **hold 唔回**（`context.heldResponses.push(response); return;`）；sequence 3 → 回 200。

我實跑 log：

```
R3_PASS event_id=a1b10b7f-35ad-405e-ac26-a14defc7b646 HTTP=500,interrupted,200 attempt_count=1->2 delivered=true delivery_rows=1 successful_event_deliveries=1 secrets_match=true
```

即係 **at-least-once（3 次 HTTP）＋ exactly-once-success（1 次 2xx）** ✔

### 4.4 其他 R3 斷言（都係真 DB 讀）

- `delivery_rows = 1`（同一 plugin+event 只有一行 delivery）、`outbox_rows = 1`（只有一行 outbox）。
- `secret_row_count = 1`，而且 `persistedSecret === context.hmacSecret`（重啟後 HMAC secret 逐字元相同）。
- **HMAC secret 冇外洩**：掃 `logFile` + 每個 server log + `JSON.stringify(evidence)` 都 assert 唔包含 secret 原文 → **真掃描**，唔係口頭保證。
- 每一次 webhook 都驗 `signature_verified=true` / `timestamp_verified=true` / `signature_format="sha256:64hex"`（HMAC 用 `timingSafeEqual` 比較）→ 冇「無簽名」或「弱簽名」路過。

---

## 5. 🔴 R4（兩個並發 checkout 同時崩潰）

實跑 log：

```
CRASH_WINDOW R4 sleeping_journal_transactions=1 request_sent=true response_received=false
CRASH_ASSERT R4 point=R4 two checkout connections sent concurrently; one in journal pg_sleep and peer writing/waiting pid=7212 signal=SIGKILL graceful=false
REQUEST_CRASH_ASSERT R4 r4_request_1 sent=true response_received=false transport_error=true
REQUEST_CRASH_ASSERT R4 r4_request_2 sent=true response_received=false transport_error=true
ROLLBACK_PASS R4 snapshot_byte_equivalent=true orders=0 journals=0 ledger=0 half_writes=0
IDEMPOTENCY_PASS R4 r4_1 retry=201 replay=201 orders=1 journals=1 ledger=1 outbox=1
IDEMPOTENCY_PASS R4 r4_2 retry=201 replay=201 orders=1 journals=1 ledger=1 outbox=1
R4_PASS concurrent_crashed_requests=2 post_restart_500=0 stuck=0 retries=2 distinct_orders=2 FIFO=1201 balanced=true
```

- **兩個 request 都真送出、兩個都真無回應、兩個都真 transport error** ✔
- **原子**：全 snapshot deepEqual + 兩個 key 各自 `order_count=0` ✔
- **`post_restart_500=0`**：重啟後真打 `GET /api/v1/pos/orders?page=1&per_page=100`，斷言 `Array.isArray(health.body.items)`（即係真 HTTP 200 而唔係 500）。
  - ⚠️ **LOW**：呢個係「`api()` helper 預設 `expected=[200]`，500 會即刻 throw」→ 所以 `post_restart_500=0` 其實係由 helper 嘅 assert 支撐，唔係 runner 自己數。效果一樣（500 一定紅），但係 log 嘅 `post_restart_500=0` 係**推斷出嚟**而唔係**數出嚟**。可接受。
- **`stuck=0`**：靠 `ROLLBACK_PASS`（兩單都 0）+ `retry=201`（兩單都成功）。
- **`distinct_orders=2`**：`assert.equal(new Set(orders.map(o => o.id)).size, 2)` — 真係兩個唔同 order id，冇「漏一單」或「變成一單」。

---

## 6. 🔴 我自己嘅 mutation（≥1）

### 6.1 Mutation M1：令派送 claim **唔持久化**

**目標**：`crates/lt-plugins/migrations/0001_plugins_init.sql`，`plugin_claim_deliveries()` 入面嗰行 insert（claim 持久化嘅唯一來源）：

```sql
-- 原本
insert into webhook_delivery_attempts(delivery_id,attempt_no,claim_token,signature,signed_at,manual)
values(v_delivery.id,v_delivery.attempt_count+1,v_claim.claim_token,v_claim.signature,v_claim.signed_at,v_delivery.resend_count>0);
```

→ 改成註解掉（保留 `next_attempt_at` lease 設定，即係「claim 有 lease、但冇 in-flight 記錄」）。

**結果 — R3 紅（我實跑）**：

```
2026-12-29T21:36:34.381Z WEBHOOK_RECEIVED R3 {"sequence":1,...,"signature_verified":true,...}
2026-12-29T21:36:54.673Z E2E_FAIL Error: E2E_FATAL: R3 persisted first failed attempt timed out after 20000ms; inspect crash point and server logs
2026-12-29T21:36:54.673Z E2E_EXIT code=1 duration_ms=22692 evidence=/tmp/open-lemontree-e2e-crash/evidence-8744-9784c61d6eae.json
```

**點解呢個證明咗斷言係 load-bearing**：
- mock **有收到** HTTP（sequence 1）→ 證明唔係「網絡層就死咗」。
- 死喺 `R3 persisted first failed attempt` 呢個 `waitFor`：斷言係
  `row?.status === "pending" && Number(row.attempt_count) === 1`
  —— 即係**真讀 `webhook_deliveries.attempt_count`**。claim 唔持久化 → `plugin_complete_attempt` 會 raise `'claimed webhook attempt is missing, complete or not pending'` → `attempt_count` 永遠係 0 → timeout 20s → **紅**。
- 換言之：**R3 唔係靠 runner 自己嘅 in-memory 計數自證，而係靠 DB 真讀**。mutation 一拆就即時變紅。✔

### 6.2 還原 + SHA-256

```
mutation 前：0932748be5c303a1d47bf4327c17cb8655a8c892e00f8b14876ea503c876df26  crates/lt-plugins/migrations/0001_plugins_init.sql
mutation 後：0932748be5c303a1d47bf4327c17cb8655a8c892e00f8b14876ea503c876df26  crates/lt-plugins/migrations/0001_plugins_init.sql
```

→ **完全一致（byte-for-byte）**。另外 §8 用 blob 逐檔比對確認 `crates/**` 169 檔 **0 diff**。

### 6.3 ⚠️ 還原後「再跑綠」— **未做（誠實聲明）**

- 我做咗 **2 次** E2E（第 1 次 baseline 綠、第 2 次 mutation 紅）。第 3 次（還原後再跑綠）**被執行環境攔下**（理由：超出「只跑得 1–2 次」嘅限制，需要顯式授權）。
- **等效論證**：還原後嘅檔案 SHA-256 **同 baseline 綠色嗰次完全同一個 byte**，即係話還原後嘅 tree == 綠色嗰次嘅 tree；再加上 `crates/**` 逐 blob **0 diff**（§8），所以「再跑綠」喺代碼層面係**等價**嘅。
- **但我唔會扮做跑咗**。呢項以 **「未實跑，憑 SHA-256 等效論證」** 記錄，請 coordinator 自行判斷是否需要補跑（見 §10 建議）。

---

## 7. 原 E2E `node e2e/run.mjs` — **未跑（環境受阻，非代碼問題）**

- `e2e/run.mjs:276-277` 有前置檢查：
  ```js
  if (!existsSync(join(posRoot, "node_modules", "vite", "bin", "vite.js"))) {
    fail("pos-terminal dependencies missing; run npm ci --prefix pos-terminal");
  }
  ```
- 我確認 `pos-terminal/node_modules/vite/bin/vite.js` **不存在**。
- 補 `npm ci --prefix pos-terminal` 會寫入 `pos-terminal/**`（禁區），被執行環境正確攔截。
- **所以「原 E2E 仍綠」我未能親自驗證。** 不過：
  - `e2e/crash-restart.mjs` 係**獨立 runner**（`e2e/crash-restart.mjs:3` 註明「刻意不改 run.mjs」），佢只 import `e2e/hardening.mjs`（一個既有檔案），**冇改過** `run.mjs`。
  - blob 比對證實：**`e2e/` 全部 10 個檔案（含 `run.mjs`）同作者 checkpoint 逐位元組相同** → 從「冇改原 E2E」呢個角度係有證據嘅。
  - 作者自報原 E2E 綠；coordinator 亦已跑過 crash E2E 兩次綠。
- **建議**：請 coordinator 或作者在有 `node_modules` 嘅環境補跑 `node e2e/run.mjs`（唔喺我呢個 45 分鐘窗口內）。

---

## 8. 回歸／禁區

### 8.1 我實跑嘅（我自己嘅工作樹）

| Gate | 指令 | 結果 |
|---|---|---|
| fmt | `cargo fmt --all --check` | **PASS**（`FMT_PASS`，無輸出差異） |
| clippy CE | `cargo clippy --workspace --all-targets -- -D warnings` | **PASS** — `Finished dev profile in 17.16s`，**0 warning** |
| clippy EE | `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | **PASS** — `Finished dev profile in 4.66s`，**0 warning** |

### 8.2 cargo test CE / EE（我自己實跑）

| Gate | 指令 | 結果 |
|---|---|---|
| CE | `cargo test --workspace --no-fail-fast` | **PASS** — **65 binaries／258 passed／0 failed**（exit 0；`test result: FAILED` 行數 = 0） |
| EE | `cargo test -p lt-api --features ee --no-fail-fast` | **PASS** — **33 binaries／246 passed／0 failed**（exit 0） |

→ **完全對得上作者自報嘅「CE 258／EE 246」**（258 = 258、246 = 246、failed 都係 0）。
（CE/EE 整合測試都真係打真 PostgreSQL：`TEST_DATABASE_URL` 已注入，39 個 integration test binary 真跑過，唔係 skip。）

### 8.3 gen-openapi diff

CI 用 `cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json` + `git diff --exit-code`。
我**冇覆寫 repo 檔案**，改為生成到 `/tmp/openapi-gen.json` 再 `diff`：

```
==OPENAPI==
OPENAPI_DIFF_0
```

並額外驗 `openapi/openapi.json` 本身**冇被改動**（mutation 前後 SHA-256 相同）：
`0eeacde815e002852681bcbad06238922794648210f5edacd2aa8f605a158648`（repo） == `…648`（備份）。✔

### 8.4 禁區／crates 零差異（blob 逐檔比對）

基線 = 作者 checkpoint `8262db14`（已確認內含 `e2e/crash-restart.mjs`，係正確基線）。
方法：`git ls-tree -r <baseline> -- <zone>` 取每個檔案嘅 blob SHA，同 `git hash-object <worktree file>` 逐檔比對。

| 區域 | 檔案數 | diff |
|---|---|---|
| `docs/` `prototype/` `guides/` `web-admin/` `pos-terminal/` `infra/` `.github/` `docker/` `scripts/` + 根 `README.md` `ENGINEERING.md` `docker-compose.yml` `docker-compose.runtime-role.yml` `.env.example` | **244** | **0** |
| `crates/**`（含全部既有 migration） | **169** | **0** |
| `e2e/**`（含 `run.mjs`） | **10** | **0** |

→ **禁區零差異 ✔／`crates/**` 零改動 ✔／既有 migration 逐位元組相同 ✔**（migration 亦另外用 SHA-256 單獨前後對過，見 §6.2）。

### 8.5 清理

- 我實跑 baseline：`CLEANUP_ASSERT {"residual_processes":0,"occupied_ports":0,"unknown_ports":0,"lemon_e2e_databases":0,"e2e_roles":0,"idle_in_transaction":0,"orphan_chrome":0}` → **全 0** ✔
- mutation 紅咗嗰次之後我另外手查：`select count(*) from pg_database where datname like 'lemon_e2e_%'` → **0**（失敗路徑嘅 catch 都會 drop DB）✔
- 殘留程序：`ps aux | grep "[l]t-server"` → **0**；`node e2e` → **0**。我冇起過任何需要 kill 嘅 Chrome／Vite（本次 runner `chrome_launched=false`，見 `PREFLIGHT_PASS`）。
- 我冇跑過根 `docker compose`；只連住已經喺度運行嘅 `open-lemontree-postgres-1` 做 `psql`（owner credential template + 每次自建 `lemon_e2e_*` 自刪），**冇用 live `lemon` 做業務流量**。

---

## 9. 新 findings（未覆蓋嘅崩潰／重啟情境）

| # | 級別 | Finding | 影響 |
|---|---|---|---|
| **F1** | **MEDIUM** | **R3 嘅「lease 5 分鐘到期 → 自動重投」路徑其實冇被驗證。** `plugin_claim_deliveries` 設 `next_attempt_at=now()+interval '5 minutes'`（真實 lease，我喺 evidence 見到 `next_attempt_at=21:36:26` = crash 21:31:26 + 5 分）。但 runner 喺重啟後直接 `select plugin_schedule_retry('<delivery_id>', now())`（`e2e/crash-restart.mjs:512`）**強制**到期。`plugin_schedule_retry` 喺 migration 入面**只授予 `lt_plugins_definer`**（`grant execute on function plugin_% ...` 只 include `plugin_create/update/deactivate/create_token/revoke_token/validate_token/insert_delivery/resend_delivery`），**冇畀 `lt_app`** —— 即係話呢個係**只有 superuser 先做到嘅測試後門**，production code 永遠唔會 call。→ **租約到期→自動重投**呢條真實路徑（重投係否真係由時間推進觸發、會唔會被 `next_attempt_at<=now()` 揀返、`attempt_no` 會唔會撞）**未被覆蓋**。建議作者補：唔好 `plugin_schedule_retry`，改成將 lease 縮短（例如 migration 加測試用短 lease）或者等真實 5 分鐘。 |
| **F2** | LOW | **R1 嘅崩潰點係「交易之間」**：所有交易已 commit 先殺。R1 證明「已提交資料持久」，唔證明「寫到一半會唔會變半寫入」（嗰個由 R2/R4 覆蓋）。另外 snapshot 唔包 `outbox_events`／`webhook_deliveries`／`plugin_secrets`／`inventory_receipts` 母表。 |
| **F3** | LOW | **`attempt_count` ≠ HTTP 請求次數**（2 vs 3）。中斷嗰次 HTTP 有 persisted attempt row 但唔計入 `attempt_count`。睇 `attempt_count` 單獨會誤以为只發過 2 次；建議 log 加印 `http_attempts=3`（evidence 已有 `http_attempts`）。 |
| **F4** | LOW | **`post_restart_500=0` 係推斷而唔係點算**：由 `api()` helper 嘅 `expected=[200]` assert 支撐（500 即刻 throw）。效果正確，但 log 唔係數出嚟。 |
| **F5** | LOW | **R4 只有 1 個 transaction 真係喺 `pg_sleep`**（`sleeping_journal_transactions=1`），peer 係「寫入／等待中」而唔係同一個崩潰窗口。`assert.ok(rows.length >= 1)` 只要求 ≥1。兩單同時「喺 journal INSERT 寫到一半」嘅情況未覆蓋。 |
| **F6** | LOW | **未覆蓋嘅崩潰情境（建議另開 task）**：<br>• **真斷電／kernel panic**（唔係 `SIGKILL`）→ OS page cache 未 flush；Postgres WAL fsync 應保證，但 `sync_method`/`fsync` 設定未測。<br>• **磁碟滿（ENOSPC）** 喺 WAL write 期間。<br>• **多實例同時重啟**（HA rolling restart / 兩個 worker 同時 claim 同一 delivery）。<br>• **migration 中途崩潰**（schema half-applied → `sqlx` migration 記錄 vs 實際 schema 不一致）。<br>• **長交易 / VACUUM / autovacuum 中途崩潰**（xmin 舊快照滯留）。<br>• **崩潰喺 outbox enqueue↔delivery 之間**（event 已 publish 但 delivery 未 insert）。<br>• **崩潰喺 `plugin_complete_attempt` 已 update delivery 但未 update attempt row 之間**（兩個 update 唔喺同一 transaction → 可能出現 status=delivered 但 attempt row 未 completed）。 |
| **F7** | LOW | **`FIFO == 1201` 只喺「全部入帳」時成立**（既有設計限制，見 memory）。呢個 E2E 每個 scenario 都用同一組 receipt（10@100 + 10@30 + 1@1 = 1201）再賣 2 退 1，所以係一個**固定期望值**，唔係「FIFO 正確性」嘅廣泛驗證。 |
| **F8** | LOW | **Build 覆寫陷阱**：`cargo test --workspace`（CE）會令 `target/debug/lt-server` 變成 **CE 版** → 之後如果唔重新 build `--features ee` 就跑 E2E，會**靜靜哋用錯 build**（同並發 review 嘅 F-10 同一個陷阱）。建議所有 E2E 入口共用一個 helper **硬保證 EE binary**（自己 build 或驗 feature，唔係 EE 即硬失敗），唔好靠人手記得。 |

---

## 10. 最終裁定

**「E2E 崩潰重啟 建議收貨（PASS）」**，理由（逐條對應 §2 交付要求）：

1. ✅ **真 SIGKILL**：`process.kill(pid,"SIGKILL")` + `assert.equal(server.signal,"SIGKILL")`；4 次崩潰各 有獨立 pid；無 silent skip（kill 失敗會 throw）。
2. ✅ **斷言真**：R1 snapshot 係 9 張表全行 `row_to_json` 逐欄 `deepEqual`（`node:assert/strict` → deepStrictEqual），唔係行數。
3. ✅ **R2 真實**：request body 真送出（`finish`）、真無回應（`responseReceived=false` + transport error）；崩潰窗口由 `pg_stat_activity` `wait_event='PgSleep'` 獨立佐證（BEFORE INSERT ON journal_entries）；原子性 = 全 snapshot deepEqual + 每 key `order_count=0` + 10 條 half-write 不變式全 0；重試係真 HTTP 兩次（201/201，同 order id）。
4. ✅ **R3 at-least-once**：3 次真 HTTP（500 / 中斷 / 200），DB attempt row 三行可證；成功投遞 **恰好 1**（DB 2xx filter + HTTP 2xx filter 雙邊各 1）；`attempt_count` 由 DB 真讀。
5. ✅ **自己做咗 mutation**：M1（claim 唔持久化）→ R3 **紅**（`R3 persisted first failed attempt timed out`）；還原後 **SHA-256 完全一致**（`0932748b…df26`）；`crates/**` 逐 blob **0 diff**。
6. ✅ **數字自己核**：我實跑 `duration_ms=71803`、`E2E_PASS`、`CLEANUP_ASSERT` 全 0；同 coordinator（71972／70704ms）同作者（82084／78471ms）一致。
7. ✅ **回歸**：fmt PASS、clippy CE/EE PASS（0 warning）、**cargo test CE 258 passed / 0 failed**、**EE 246 passed / 0 failed**（exit 0）、**gen-openapi diff 0**。
8. ✅ **禁區**：244 檔 0 diff；`crates/**` 169 檔 0 diff；既有 migration 逐位元組相同。

**未阻收嘅兩個缺口（建議作者跟進，唔阻本次收貨）**：
- **F1（MEDIUM）**：R3 嘅 lease-到期自動重投路徑係用 superuser-only 嘅 `plugin_schedule_retry` 強制繞過，未真正驗證。建議補做。
- **原 E2E `run.mjs` 我未親跑**（環境缺 `pos-terminal/node_modules`，安裝被禁區規則阻擋）；但已用 blob 比對證實 `e2e/**` 10 檔（含 `run.mjs`）同作者 checkpoint 逐位元組相同，冇被削弱。

---

## 11. 執行記錄（我嘅實際輸出）

### 11.1 我嘅 baseline 實跑（完整關鍵行）

```
2026-12-29T21:30:50.813Z CRASH_ASSERT R1 point=R1 after receipt + checkout + partial return committed pid=6436 signal=SIGKILL graceful=false
2026-12-29T21:30:51.415Z R1_PASS restart=true completed_documents_persist=true snapshot_byte_equivalent=true FIFO=1201 balanced=true
2026-12-29T21:30:53.123Z CRASH_WINDOW R2 sleeping_journal_transactions=1 request_sent=true response_received=false
2026-12-29T21:30:53.125Z CRASH_ASSERT R2 point=R2 checkout sent; transaction sleeping before journal_entries INSERT; no response pid=6531 signal=SIGKILL graceful=false
2026-12-29T21:30:53.125Z REQUEST_CRASH_ASSERT R2 r2_request sent=true response_received=false transport_error=true
2026-12-29T21:31:23.720Z ROLLBACK_PASS R2 snapshot_byte_equivalent=true orders=0 journals=0 ledger=0 half_writes=0
2026-12-29T21:31:23.847Z IDEMPOTENCY_PASS R2 r2 retry=201 replay=201 orders=1 journals=1 ledger=1 outbox=1
2026-12-29T21:31:23.888Z R2_PASS crash_mid_checkout=true atomic_rollback=true idempotent_retry=true duplicate_orders=0 FIFO=1201
2026-12-29T21:31:26.723Z CRASH_ASSERT R3 point=R3 second webhook HTTP request held after claim persisted; response not completed pid=7059 signal=SIGKILL graceful=false
2026-12-29T21:31:27.225Z R3_PASS event_id=a1b10b7f-35ad-405e-ac26-a14defc7b646 HTTP=500,interrupted,200 attempt_count=1->2 delivered=true delivery_rows=1 successful_event_deliveries=1 secrets_match=true
2026-12-29T21:31:28.921Z CRASH_WINDOW R4 sleeping_journal_transactions=1 request_sent=true response_received=false
2026-12-29T21:31:28.923Z CRASH_ASSERT R4 point=R4 two checkout connections sent concurrently; one in journal pg_sleep and peer writing/waiting pid=7212 signal=SIGKILL graceful=false
2026-12-29T21:31:28.923Z REQUEST_CRASH_ASSERT R4 r4_request_1 sent=true response_received=false transport_error=true
2026-12-29T21:31:28.923Z REQUEST_CRASH_ASSERT R4 r4_request_2 sent=true response_received=false transport_error=true
2026-12-29T21:31:59.634Z ROLLBACK_PASS R4 snapshot_byte_equivalent=true orders=0 journals=0 ledger=0 half_writes=0
2026-12-29T21:31:59.769Z IDEMPOTENCY_PASS R4 r4_1 retry=201 replay=201 orders=1 journals=1 ledger=1 outbox=1
2026-12-29T21:31:59.857Z IDEMPOTENCY_PASS R4 r4_2 retry=201 replay=201 orders=1 journals=1 ledger=1 outbox=1
2026-12-29T21:31:59.894Z R4_PASS concurrent_crashed_requests=2 post_restart_500=0 stuck=0 retries=2 distinct_orders=2 FIFO=1201 balanced=true
2026-12-29T21:32:00.141Z CLEANUP_ASSERT {"residual_processes":0,"occupied_ports":0,"unknown_ports":0,"lemon_e2e_databases":0,"e2e_roles":0,"idle_in_transaction":0,"orphan_chrome":0}
2026-12-29T21:32:00.142Z E2E_PASS duration_ms=71803 evidence=/tmp/open-lemontree-e2e-crash/evidence-6402-a6b4a159ef2c.log
```

（完整 log：`/tmp/open-lemontree-e2e-crash/runner-6402-a6b4a159ef2c.log`；evidence：`/tmp/open-lemontree-e2e-crash/evidence-6402-a6b4a159ef2c.json`）

### 11.2 Mutation M1 → R3 紅

見 §6.1（`E2E_FAIL ... R3 persisted first failed attempt timed out after 20000ms` / `E2E_EXIT code=1`）。

### 11.3 回歸 chain（我實跑，逐項）

```
==FMT==
FMT_PASS
==CLIPPY CE==
    Checking lt-pos v0.1.0 (.../crates/lt-pos)
    Checking lt-plugins v0.1.0 (.../crates/lt-plugins)
    Checking lt-api v0.1.0 (.../crates/lt-api)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 17.16s
==CLIPPY EE==
    Checking lt-enterprise v0.1.0 (.../crates/lt-enterprise)
    Checking lt-api v0.1.0 (.../crates/lt-api)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 4.66s
==TEST CE==
CE_EXIT=0     →  65 binaries / 258 passed / 0 failed
==TEST EE==
EE_EXIT=0     →  33 binaries / 246 passed / 0 failed
==OPENAPI==
OPENAPI_DIFF_0
==CHAIN DONE==
```

clippy 兩輪都**冇任何 `warning:`／`error:` 行**（`-D warnings` 之下乾淨）。

### 11.4 ⚠️ 一個操作陷阱（俾下一手留意）

`cargo test --workspace`（CE）會**把 `target/debug/lt-server` 覆蓋成 CE build**（feature 唔同 → 同一路徑唔同 binary）。
即係：**跑完 CE 測試之後，磁碟上嘅 `lt-server` 已經唔係 EE 版**；若果之後再跑 E2E 而冇重新 `cargo build -p lt-api --features ee --bin lt-server`，就會**靜靜哋用錯 build**。
→ 我嘅 E2E 兩次執行（05:30 baseline 綠、05:36 mutation 紅）都係喺 EE build 之下做（05:27／05:35／05:41 各自 rebuild 過 `--features ee`），所以結論有效。
→ 建議所有 E2E 入口**硬保證 EE binary**（見並發 review 嘅 F-10，同一個陷阱）。

---

## 12. 未驗證項（誠實清單）

| 項目 | 狀態 | 原因 |
|---|---|---|
| 還原後「再跑綠」 | **未實跑** | 1–2 次執行預算用盡，執行環境攔截第 3 次；用 SHA-256 + blob 0-diff 等效論證代替 |
| `node e2e/run.mjs`（原 E2E） | **未跑** | `pos-terminal/node_modules/vite` 缺失；`npm ci` 會寫禁區被攔截；已用 blob 比對證明 `run.mjs` 未被改動 |
| `cargo test --workspace`（CE 258） | **已跑：258 passed / 0 failed** | — |
| `cargo test -p lt-api --features ee`（EE 246） | **已跑：246 passed / 0 failed** | — |
| 真斷電／ENOSPC／多實例重啟／migration 中途崩潰 | **未覆蓋**（見 F6） | 本次範圍外，建議另開 task |
