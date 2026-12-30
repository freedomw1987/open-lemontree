# E2E 程序重啟／崩潰（R1–R4）驗收報告

日期：2026-12-29　環境：macOS、真 EE `lt-server`、真 PostgreSQL container、Node 22、真 HTTP mock webhook

## 0. 結論與交付

**PASS。** 新增 `e2e/crash-restart.mjs`，以獨立 runner 實現 R1–R4；沒有把 crash mode 塞入 `run.mjs`，因此原 8 階段、S1–S7、W1–W4 與其 process lifecycle 逐位元組不變。另更新 `e2e/README.md` 的執行說明；本報告是唯一新增 report。

- 最終完整 crash E2E 連跑 **2 次全綠**：**82084 ms／78471 ms**，每次 4 個情境都真 `SIGKILL`，無 flaky。
- 原 `node e2e/run.mjs`：**22500 ms，全綠**；8 階段、S1–S7、W1–W4、cleanup 全部通過。
- mutation：**claim 不持久化 → R3 exit 1**；還原後 SHA-256 與整個 `crates/**` manifest 完全一致，再跑綠。
- 最終 `crates/**`、既有 migration、禁區、根文件、`run.mjs`、`plugin-failures.mjs`：**零差異**。

執行方式：

```sh
TEST_DATABASE_URL='postgres://lemon:<password>@127.0.0.1:5433/lemon' node e2e/crash-restart.mjs
# 單情境開發：--only=R1／R2／R3／R4；完整驗收不加 --only
```

每次執行只使用 `lemon_e2e_<run>_<rN>`，不使用 live `lemon` 承載業務流量，不呼叫根 `docker compose`。預設 port `18330/18332`；artifact 在 `/tmp/open-lemontree-e2e-crash`。

## 1. 方法與共同業務 fixture

每個 R 都用真 HTTP 完成：setup/login → 建商品 → 三批收貨 `10@100 + 10@30 + 1@1` → POS 賣 2 件（COGS 200）→ 退 1 件（COGS 100）。因此共同起點為：

- FIFO layers：`9×100 + 10×30 + 1×1 = 1201`；庫存 20 件。
- `stock_ledger.total_cost` 永遠是正成本欄，所以獨立不變式按 `quantity` 方向計算：`receipt - sale + return = 1301 - 200 + 100 = 1201`。
- 銷售及退貨各一份平衡分錄；R2/R4 的額外 checkout 在成功重試後再全退，令最終 FIFO 回到 1201。

所有崩潰點都是對**本次 runner 自己啟動的 PID** 送 `SIGKILL`，沒有 graceful shutdown，沒有 kill 其他 process。重啟 readiness 同時要求 server log 已到 `Open LemonTree API 已就緒` 且 `/health` 成功，避免 migration 未完成就打 API。

### 1.1 每個情境都實跑的共同 SQL 不變式

以下為 runner 實際 SQL 的核心（organization／warehouse／product ID 由該次 fixture 代入；完整帶 ID SQL 與 JSON 存在每次 evidence 的 `invariants_*`）：

```sql
with entry_balance as (
  select je.id,
    coalesce(sum(jl.amount) filter(where jl.side='debit'),0) as debit,
    coalesce(sum(jl.amount) filter(where jl.side='credit'),0) as credit
  from journal_entries je left join journal_lines jl on jl.entry_id=je.id
  where je.organization_id=:org group by je.id
) select json_build_object(
  'fifo_remaining_value',(select coalesce(sum(remaining_value),0)::text
    from fifo_cost_layers where organization_id=:org),
  'stock_ledger_total_cost',(select coalesce(sum(
    case when quantity<0 then -total_cost else total_cost end),0)::text
    from stock_ledger where organization_id=:org),
  'stock_quantity',(select quantity::text from warehouse_stock_balances
    where warehouse_id=:warehouse and product_id=:product),
  'journal_debit',(select coalesce(sum(debit),0)::text from entry_balance),
  'journal_credit',(select coalesce(sum(credit),0)::text from entry_balance),
  'unbalanced_entries',(select count(*) from entry_balance where debit<>credit),
  'journal_entries_without_lines',(select count(*) from journal_entries je
    where je.organization_id=:org and not exists(select 1 from journal_lines jl where jl.entry_id=je.id)),
  'journal_lines_without_entry',(select count(*) from journal_lines jl
    where not exists(select 1 from journal_entries je where je.id=jl.entry_id)),
  'pos_sale_ledger_without_order',(select count(*) from stock_ledger sl
    where sl.organization_id=:org and sl.movement_type='pos_sale'
      and not exists(select 1 from sales_orders o where o.id=sl.reference_id and sl.reference_type='pos_sale')),
  'pos_return_ledger_without_return',(select count(*) from stock_ledger sl
    where sl.organization_id=:org and sl.movement_type='pos_return'
      and not exists(select 1 from sales_returns r where r.id=sl.reference_id and sl.reference_type='pos_return')),
  'receipt_source_mismatch',(select count(*) from stock_ledger sl
    where sl.organization_id=:org and sl.movement_type='receipt'
      and (sl.reference_type<>'inventory_receipt' or sl.reference_id is null
        or not exists(select 1 from fifo_cost_layers f where f.source_ledger_id=sl.id))),
  'fifo_layer_without_ledger',(select count(*) from fifo_cost_layers f
    where f.organization_id=:org and not exists(select 1 from stock_ledger sl where sl.id=f.source_ledger_id)),
  'pos_order_status_mismatch',(select count(*) from sales_orders o
    where o.organization_id=:org and (
      (o.status in('completed','partially_refunded','refunded') and
        (o.journal_entry_id is null or not exists(select 1 from stock_ledger sl
          where sl.reference_type='pos_sale' and sl.reference_id=o.id)))
      or (o.status in('pending','cancelled') and
        (o.journal_entry_id is not null or exists(select 1 from stock_ledger sl
          where sl.reference_type='pos_sale' and sl.reference_id=o.id))))),
  'pos_return_without_journal',(select count(*) from sales_returns r
    where r.organization_id=:org and r.status='completed'
      and (r.journal_entry_id is null or not exists(select 1 from journal_entries je where je.id=r.journal_entry_id)))
);
```

實際結果（所有 `*_without_*`、`*_mismatch`、`unbalanced_entries` 均為 **0**）：

| 情境／階段 | FIFO | 帶方向 ledger 成本 | 數量 | 借方＝貸方 | 半寫入／孤兒 |
|---|---:|---:|---:|---:|---:|
| R1 before／after restart | 1201.0000／1201.0000 | 1201.0000／1201.0000 | 20 | 750＝750 | 0 |
| R2 after crash | 1201.0000 | 1201.0000 | 20 | 750＝750 | 0 |
| R2 after retry＋return | 1201.0000 | 1201.0000 | 20 | 1250＝1250 | 0 |
| R3 after redelivery | 1201.0000 | 1201.0000 | 20 | 750＝750 | 0 |
| R4 after crash | 1201.0000 | 1201.0000 | 20 | 750＝750 | 0 |
| R4 after concurrent retries | 1201.0000 | 1201.0000 | 20 | 1750＝1750 | 0 |

## 2. R1 — 重啟後資料一致

**崩潰點**（最終 run）：收貨＋checkout＋部分退貨全部 commit 後，`kill -9 PID 93763`；重啟同一 DB。重啟後重新 login 成功，`GET /api/v1/pos/orders/{id}` 為 200。

實際 snapshot SQL（同一條在 crash 前後各跑一次）：

```sql
select json_build_object(
  'orders',(select coalesce(json_agg(row_to_json(o) order by o.id),'[]')
    from sales_orders o where o.organization_id='6832d6e7-4f3b-452c-8b1c-510046dbea19'),
  'order_lines',(select coalesce(json_agg(row_to_json(l) order by l.id),'[]')
    from sales_order_lines l join sales_orders o on o.id=l.order_id
    where o.organization_id='6832d6e7-4f3b-452c-8b1c-510046dbea19'),
  'payments',(select coalesce(json_agg(row_to_json(p) order by p.id),'[]')
    from sales_payments p join sales_orders o on o.id=p.order_id
    where o.organization_id='6832d6e7-4f3b-452c-8b1c-510046dbea19'),
  'returns',(select coalesce(json_agg(row_to_json(r) order by r.id),'[]')
    from sales_returns r where r.organization_id='6832d6e7-4f3b-452c-8b1c-510046dbea19'),
  'return_lines',(select coalesce(json_agg(row_to_json(l) order by l.id),'[]')
    from sales_return_lines l join sales_returns r on r.id=l.return_id
    where r.organization_id='6832d6e7-4f3b-452c-8b1c-510046dbea19'),
  'stock_ledger',(select coalesce(json_agg(row_to_json(s) order by s.sequence),'[]')
    from stock_ledger s where s.organization_id='6832d6e7-4f3b-452c-8b1c-510046dbea19'),
  'fifo_layers',(select coalesce(json_agg(row_to_json(f) order by f.sequence),'[]')
    from fifo_cost_layers f where f.organization_id='6832d6e7-4f3b-452c-8b1c-510046dbea19'),
  'journal_entries',(select coalesce(json_agg(row_to_json(j) order by j.sequence),'[]')
    from journal_entries j where j.organization_id='6832d6e7-4f3b-452c-8b1c-510046dbea19'),
  'journal_lines',(select coalesce(json_agg(row_to_json(l) order by l.entry_id,l.line_no),'[]')
    from journal_lines l join journal_entries j on j.id=l.entry_id
    where j.organization_id='6832d6e7-4f3b-452c-8b1c-510046dbea19'));
```

**實際對照**：`orders=1`、`returns=1`、`stock_ledger=5`、`journal_entries=2`，連同 order lines、payments、return lines、FIFO layers、journal lines 的 JSON **crash 前後 deep-equal／byte-equivalent**。三個 receipt source 各有 1 個 FIFO layer；所有 source 檢查 0。輸出：

```text
R1_PASS restart=true completed_documents_persist=true snapshot_byte_equivalent=true FIFO=1201 balanced=true
```

## 3. R2 — 崩潰中的 checkout 無半寫入＋同 key 重試

**確定性崩潰窗口**：一次性 DB trigger 在 `journal_entries` 的 `pos_sale` INSERT 前 `pg_sleep(30)`。真 HTTP body 已 flush，未收到 response；`pg_stat_activity` 實測：

```json
[{"wait_event_type":"Timeout","wait_event":"PgSleep",
  "query":"select append_journal($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12::jsonb, null)"}]
```

此時 `kill -9 PID 93875`；client 實際結果 `sent=true / response_received=false / ECONNRESET`。重啟後先移除暫停 trigger，再對帳。

crash 前後完整業務 snapshot deep-equal；該 idempotency key 的實際 SQL 結果：

```sql
select count(*) from sales_orders
where organization_id='4fd2688e-40bd-46dd-b987-36a00895aa32'
  and idempotency_key='e2e-r2-crash-93729-2dcb9519fdb0';
-- after crash: 0（整筆不存在，不是有單冊無 journal／有 journal 冇 ledger）
```

同 key 真 retry＋再 replay 均 HTTP 201、返回同一 order；實際 SQL：

```sql
select json_build_object(
  'order_id',o.id,
  'order_count',(select count(*) from sales_orders
    where organization_id=o.organization_id and idempotency_key=o.idempotency_key),
  'journal_count',(select count(*) from journal_entries
    where source_type='pos_sale' and source_id=o.id::text),
  'ledger_count',(select count(*) from stock_ledger
    where reference_type='pos_sale' and reference_id=o.id),
  'outbox_count',(select count(*) from outbox_events
    where event_type='order.completed' and payload->>'order_id'=o.id::text))
from sales_orders o
where o.organization_id='4fd2688e-40bd-46dd-b987-36a00895aa32'
  and o.idempotency_key='e2e-r2-crash-93729-2dcb9519fdb0';
```

```json
{"order_id":"407ccce1-784c-44e9-a7a4-f4ceb782decc",
 "order_count":1,"journal_count":1,"ledger_count":1,"outbox_count":1}
```

退貨後最終 FIFO 1201、借貸 1250＝1250、所有半寫入計數 0。

## 4. R3 — webhook at-least-once，不漏、同一 event 只一次成功

**序列**：同一 `product.updated` event 的真 HTTP 依次為 **500 → 第二 attempt 永久 held → SIGKILL → 重啟 → 200**。第一次 500 已持久化 `pending/attempt_count=1`；第二次 claim row 已持久化但 response 未完成時 `kill -9 PID 94150`，mock socket 實測 interrupted。

產品 claim 會把 `next_attempt_at` 延後 5 分鐘。為免驗收等 5 分鐘，重啟後只執行：

```sql
select plugin_schedule_retry('1dd1c360-9582-4c70-944d-ad4b3da1b262',now());
```

這只把既有 pending row 提前到期，**沒有**改 status、attempt count、attempt row 或結果；其餘走真 dispatcher。

最終實際 SQL：

```sql
select json_build_object(
  'delivery_id',d.id,'event_id',d.event_id,'status',d.status,
  'attempt_count',d.attempt_count,'next_attempt_at',d.next_attempt_at,
  'last_status_code',d.last_status_code,
  'delivery_rows',(select count(*) from webhook_deliveries
    where plugin_id=d.plugin_id and event_id=d.event_id),
  'outbox_rows',(select count(*) from outbox_events where event_id=d.event_id),
  'secret_row_count',(select count(*) from plugin_secrets where plugin_id=d.plugin_id),
  'attempts',(select coalesce(json_agg(json_build_object(
      'attempt_no',a.attempt_no,'status_code',a.status_code,
      'completed',a.completed_at is not null) order by a.attempted_at,a.id),'[]')
    from webhook_delivery_attempts a where a.delivery_id=d.id))
from webhook_deliveries d
where d.plugin_id='4dff891b-bca6-4c02-932a-418334f32595'
  and d.event_id='de40cced-a197-461e-8007-869500ed656f';
```

```json
{
  "delivery_id":"1dd1c360-9582-4c70-944d-ad4b3da1b262",
  "event_id":"de40cced-a197-461e-8007-869500ed656f",
  "status":"delivered","attempt_count":2,"last_status_code":200,
  "delivery_rows":1,"outbox_rows":1,"secret_row_count":1,
  "attempts":[
    {"attempt_no":1,"status_code":500,"completed":true},
    {"attempt_no":2,"status_code":null,"completed":false},
    {"attempt_no":2,"status_code":200,"completed":true}
  ]
}
```

逐條 HTTP／event 對照：

| HTTP seq | event_id | mock 結果 | HMAC | timestamp | 語意 |
|---:|---|---|---|---|---|
| 1 | `de40cced-a197-461e-8007-869500ed656f` | 500 | verified | verified | completed failure，pending |
| 2 | 同上 | interrupted | verified | verified | claim persisted，SIGKILL |
| 3 | 同上 | 200 | verified | verified | restart 後成功 |

- `attempt_count` **1 → 2**，最終 `delivered`；**同一 event 只有 1 條 delivery row、1 條 outbox row**。
- **同一 event 只有 1 次成功 HTTP（200），亦只有 1 條成功 DB attempt**；500 與 interrupted 都不算成功。
- `plugin_secrets` 原值在重啟後與 registration 時逐字相同（只斷言 boolean，不輸出 secret）；三次 receiver 都獨立驗證 HMAC／timestamp。runner 另硬掃 log／evidence，HMAC secret 0 洩漏。
- 與 W1 一致：500 進 pending＋bounded backoff，`max_attempts=3`；今次最終 200，所以沒有 dead-letter／manual resend。

## 5. R4 — 崩潰時另一條連線正在寫

兩個不同 key 的 checkout **同時 flush**，兩者都未收到 response；其中一條實測停在 `append_journal/PgSleep`，另一條正在寫／等資源鎖。`kill -9 PID 94306` 後兩者皆 `ECONNRESET`。重啟後第一個 `GET /pos/orders` 為 200（無 500／卡住），兩個 key 的 order count 都先為 0，完整 snapshot 與 crash 前一致。

之後兩組 retry＋replay 並發執行，實際 SQL 對照：

| key | order_id | retry／replay | orders | journals | ledger | outbox |
|---|---|---|---:|---:|---:|---:|
| `e2e-r4-a-93729-2dcb9519fdb0` | `6d2a6f85-5d4c-47b1-871c-e2f23796253d` | 201／201，同 ID | 1 | 1 | 1 | 1 |
| `e2e-r4-b-93729-2dcb9519fdb0` | `f2cfd53a-b84b-4769-837a-f44cdbace085` | 201／201，同 ID | 1 | 1 | 1 | 1 |

兩張單 ID 不同（無 lost request），各自只有一份分錄／ledger／outbox（無 duplicate）；各自退貨後 FIFO 1201、借貸 1750＝1750、所有半寫入計數 0。

## 6. Mutation 自證

暫時修改 `crates/lt-plugins/migrations/0001_plugins_init.sql`，把 `plugin_claim_deliveries` 的 `INSERT INTO webhook_delivery_attempts` 兩行註釋，令 claim 不持久化；重新 build 後執行：

```sh
TEST_DATABASE_URL='postgres://lemon:<password>@127.0.0.1:5433/lemon' \
  node e2e/crash-restart.mjs --only=R3
```

**預期紅，實際 exit 1／23012 ms**：

```text
ERROR lt_plugins::dispatcher: webhook dispatcher database failure
  error=error returned from database: claimed webhook attempt is missing, complete or not pending
E2E_FATAL: R3 persisted first failed attempt timed out after 20000ms
E2E_EXIT code=1 duration_ms=23012
```

還原後：

```text
0932748be5c303a1d47bf4327c17cb8655a8c892e00f8b14876ea503c876df26  0001_plugins_init.sql
CRATES_TREE_IDENTICAL_TO_PRE_MUTATION
```

重新 build，最終完整 run 連續兩次綠（見 §7）；最終再核對 `crates/**` 全 tree 與 mutation 前 manifest 零差異，既有 migration 逐位元組相同。

## 7. 最終實跑、耗時與回歸

| 項目 | 指令／evidence | 結果 |
|---|---|---|
| crash 完整 run #1 | `node e2e/crash-restart.mjs`；`evidence-92292-d0f1254e91ae.json` | **PASS 82084 ms**；R1–R4 全綠 |
| crash 完整 run #2 | 同上；`evidence-93729-2dcb9519fdb0.json` | **PASS 78471 ms**；R1–R4 全綠 |
| 原金路 | `node e2e/run.mjs`；`evidence-94681-9e770f7eef5f.json` | **PASS 22500 ms**；8 階段＋S1–S7＋W1–W4 |
| JS syntax | `node --check` crash／run／plugin-failures | 0 error |
| hardening | `node --test e2e/hardening.test.mjs` | baseline 12/12 → 修改後 12/12 |
| fmt | `cargo fmt --all --check` | exit 0，無輸出 |
| clippy CE | `cargo clippy --workspace --all-targets -- -D warnings` | exit 0，0 warning |
| clippy EE | `cargo clippy -p lt-api --all-targets --features ee -- -D warnings` | exit 0，0 warning |
| CE tests | `cargo test --workspace --no-fail-fast` | **65 binaries／258 passed／0 failed** |
| EE tests | `cargo test -p lt-api --features ee --no-fail-fast` | **33 binaries／246 passed／0 failed** |
| OpenAPI | `gen-openapi` → `/tmp`＋diff | diff 0；兩邊 SHA-256 `0eeacde815e002852681bcbad06238922794648210f5edacd2aa8f605a158648` |

註：第一次 CE 指令漏帶 `TEST_DATABASE_URL`，整合測試如預期拒絕執行；裝上指定環境後重跑即 258/0。這是測試環境輸入錯誤，不是代碼 regression；全量 cargo test 總共只執行 3 次（該次、CE 成功、EE 成功）。

## 8. 清理與禁區

兩次最終 run 都輸出：

```json
{"residual_processes":0,"occupied_ports":0,"unknown_ports":0,
 "lemon_e2e_databases":0,"e2e_roles":0,"idle_in_transaction":0,"orphan_chrome":0}
```

原金路另實測 `ORPHAN_ASSERT orphans=0 killed=0 remaining=0`、`database_dropped=true`。本 crash runner 是 API／DB 測試，不啟動 Chrome／Vite；其 scoped orphan scan 仍為 0，原金路的真 Chrome 已獨立驗證及清理。

最終 SHA-256 manifest 對照：

```text
CRATES_FINAL_ZERO_DIFF
FORBIDDEN_TREES_ZERO_DIFF
ROOT_AND_GOLDEN_ZERO_DIFF
```

即 `docs/**`、`prototype/**`、`guides/**`、`web-admin/**`、`pos-terminal/**`（不含 npm 安裝的 ignored `node_modules`）、`infra/**`、`.github/**`、`docker/**`、`scripts/**`、根 compose／`.env*`／`README.md`／`ENGINEERING.md` 零差異；沒有 git add/commit/push/stash、沒有刪檔。

## 9. 殘留風險（不冒充已覆蓋）

1. **斷電／ kernel panic 不等同 `kill -9`**：本測試覆蓋 process crash，不覆蓋 host 斷電、儲存堆疊故障或資料頁損毀；PostgreSQL durability 仍依賴其 fsync／WAL 部署設定。
2. **單實例**：未覆蓋多個 API／dispatcher 同時競爭、跨機 failover、負載均衡下 retry。
3. **真 TLS／網絡故障**：mock 是 loopback HTTP；未覆蓋 TLS handshake、certificate rotation、DNS、proxy、長途 packet loss。
4. **at-least-once 不是 exactly-once**：本情境在 receiver 回應前 crash，所以成功 HTTP 恰好一次。若 receiver 已處理成功但 server 在記錄結果前 crash，重試可再次到達；receiver 必須以 `event_id` 做 idempotency。
5. **中斷 attempt 留 open row 是現行語意**：最終 DB 保留第二條 `attempt_no=2/completed=false`，第三次成功亦叫 `attempt_no=2`；`attempt_count` 只記 completed attempt。本測試如實釘住這行為，不把它包裝成 exactly-once 或完整 attempt ledger 收尾。
6. **5 分鐘 lease 被測試提前**：R3 用現有 scheduling primitive 縮短等待，沒有實等 5 分鐘；自然 lease 到期的長時間回復未做 soak test。
7. **瀏覽器途中 crash**：R1–R4 針對真 HTTP／DB／dispatcher，不覆蓋 Chrome renderer crash、browser localStorage 或列印途中 crash；原真 Chrome 金路仍獨立必跑。
