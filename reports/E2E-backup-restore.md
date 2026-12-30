# E2E 備份／還原驗收報告

日期：2026-12-29（ runner log 使用 UTC）  
範圍：`e2e/backup-restore.mjs`（新增）、`e2e/README.md`（使用說明）  
結果：**B1–B4 連跑 2 次全綠；skip-provisioning mutation 全綠；原有金路回歸全綠。**

## 1. 方法與安全界線

- 使用 `hardening.mjs` 的 `assertEeServerBinary`，確認真正 EE `lt-server`；每次自建自刪三個 `lemon_e2e_*` DB，沒有使用 live `lemon` 做業務流量，沒有呼叫根 `docker compose`。
- 真 HTTP fixture：三批收貨 `10@100 + 10@30 + 1@1`、兩張各售 1 件（單價 150）的 POS 單、其中一單退 1 件；另建立兩條真 `webhook_deliveries`，避免只比較空表。
- 停止來源 server 後，以 `pg_dump --format=custom` 備份；`createdb` 新 DB 後以 `pg_restore --exit-on-error` 還原。正常還原保留物件 ownership；B4 專用 `--no-acl` 建立未 provisioning 反證環境。
- 還原後三次呼叫**未修改的** `scripts/provision-runtime-role.sh` ＋ `docker/runtime-role-grants.sql`，沒有自寫 grant。
- 測試 role 是 **`lt_e2e_br_app`**。共享叢集已有 live `lt_app`（`canlogin=true`、`superuser=false`、`createdb=false`、`createrole=false`）；依 coordinator 決定，runner 只讀取並記錄，**永不 create／alter／adopt／drop `lt_app`**。字面 `lt_app` 的驗收意圖由「同一權威 provisioning 路徑產生的等價 least-privilege role」滿足，並非改用 owner 或自寫權限。另實跑 `E2E_RUNTIME_ROLE=lt_app node e2e/backup-restore.mjs`，在任何 DB／role 操作前以防衛斷言 exit 1。
- 權威 SQL SHA-256 在每次前後均為 `7f4dd33003e9ab6cdf1b2969e3eb0731eaba2b46268908e8bb0fd5ce9703118e`，完全未變。

執行指令：

```sh
export TEST_DATABASE_URL='postgres://lemon:<redacted>@127.0.0.1:5433/lemon'
node e2e/backup-restore.mjs
node e2e/backup-restore.mjs
node e2e/backup-restore.mjs --mutation=skip-provisioning
```

## 2. B1 — 備份 → 還原 → 資料一致（PASS）

### 2.1 逐表行數（兩次正常 run 及 mutation 完全相同）

| Table | Source | Restored | Equal |
|---|---:|---:|---|
| `sales_orders` | 2 | 2 | ✅ |
| `sales_order_lines` | 2 | 2 | ✅ |
| `journal_entries` | 3 | 3 | ✅ |
| `journal_lines` | 12 | 12 | ✅ |
| `stock_ledger` | 6 | 6 | ✅ |
| `fifo_cost_layers` | 3 | 3 | ✅ |
| `audit_logs` | 13 | 13 | ✅ |
| `webhook_deliveries` | 2 | 2 | ✅ |

### 2.2 不變式

| 檢查 | Source | Restored | 結果 |
|---|---:|---:|---|
| 全庫 FIFO `remaining_value` | 1201.0000 | 1201.0000 | ✅ |
| 原商品 FIFO `remaining_value` | 1201.0000 | 1201.0000 | ✅ |
| 原商品 FIFO 數量 | 20.0000 | 20.0000 | ✅ |
| 有方向 stock ledger 成本 | 1201.0000 | 1201.0000 | ✅ |
| Journal debit | 750.0000 | 750.0000 | ✅ |
| Journal credit | 750.0000 | 750.0000 | ✅ |
| 不平衡分錄 | 0 | 0 | ✅ |

完整 invariant JSON 在來源與還原庫 `deepEqual`，不只是分別檢查總數。

### 2.3 隨機兩單逐欄抽驗（final run 1）

每單比較 `sales_orders` 整行、所有 order lines、payment、journal entry、按 `line_no,id` 排序的 journal lines，以及 POS stock ledger；全部以 `row_to_json` 產生並 `deepEqual`。

| Order | Lines | Journal lines | Ledger rows | 全欄位 equal |
|---|---:|---:|---:|---|
| `SO-BA30AF87F0A9` (`ba30af87-f0a9-41a1-8e0a-35b71b17d5d9`) | 1 | 4 | 1 | ✅ |
| `SO-3C9D638C062A` (`3c9d638c-062a-46d9-8ca7-195852a71c43`) | 1 | 4 | 1 | ✅ |

Final run 2 的 `SO-3FF2534368F8`、`SO-AE81D077BEFC` 亦全部 `deepEqual=true`。

Dump 證據：

| Run | Bytes | Dump SHA-256 |
|---|---:|---|
| Normal 1 | 416807 | `0b14aa85bc940d1690b5be07be19c26805a7c1f50fe3e414249f9dd1c6f1511a` |
| Normal 2 | 416793 | `7584f63d9aaa5b5b8d13cb77f4a4762668b8a9af3a33c44618452be3cd31018b` |
| Mutation | 416809 | `b62c155c75cb3b0c4c23a9434f7d1c4528945f62c58715d23f1b26d96b1779bb` |

每次 hash 不同是獨立 fixture 的正常結果；權威 SQL 檔的 hash 則必須且實際保持不變。

## 3. B2 — 還原後重跑權威 provisioning 冪等（PASS）

### 3.1 三次實際輸出

Run 1（建立測試 role）：

```text
RUNTIME_ROLE_PROVISION=START mode=DIRECT host=127.0.0.1 port=5433 role=lt_e2e_br_app schema=public
RUNTIME_ROLE_BOOTSTRAP=DIRECT host=127.0.0.1 port=5433
CREATE ROLE
ALTER ROLE
DO
RUNTIME_ROLE_PROVISION=PASS role=lt_e2e_br_app schema=public (role + schema DML + M04/M05 EXECUTE grants applied; safe to rerun)
NEXT: docker compose -f docker-compose.yml -f docker-compose.runtime-role.yml up -d
```

Run 2（重跑，exit 0、零錯誤）：

```text
RUNTIME_ROLE_PROVISION=START mode=DIRECT host=127.0.0.1 port=5433 role=lt_e2e_br_app schema=public
RUNTIME_ROLE_BOOTSTRAP=DIRECT host=127.0.0.1 port=5433
ALTER ROLE
DO
RUNTIME_ROLE_PROVISION=PASS role=lt_e2e_br_app schema=public (role + schema DML + M04/M05 EXECUTE grants applied; safe to rerun)
NEXT: docker compose -f docker-compose.yml -f docker-compose.runtime-role.yml up -d
```

Run 3（再重跑，exit 0、零錯誤）：

```text
RUNTIME_ROLE_PROVISION=START mode=DIRECT host=127.0.0.1 port=5433 role=lt_e2e_br_app schema=public
RUNTIME_ROLE_BOOTSTRAP=DIRECT host=127.0.0.1 port=5433
ALTER ROLE
DO
RUNTIME_ROLE_PROVISION=PASS role=lt_e2e_br_app schema=public (role + schema DML + M04/M05 EXECUTE grants applied; safe to rerun)
NEXT: docker compose -f docker-compose.yml -f docker-compose.runtime-role.yml up -d
```

### 3.2 Role、function、row-lock、metadata grants

Role：`lt_e2e_br_app` 存在，`LOGIN=true`、`NOSUPERUSER=true`、`NOCREATEDB=true`、`NOCREATEROLE=true`、`NOINHERIT=true`；server 實際 `current_user=lt_e2e_br_app`、`is_superuser=off`。

以下 15 條 function 全部 `runtime_execute=true`、`public_execute=false`：

| 類別 | Function signatures |
|---|---|
| Plugin（7） | `plugin_create(uuid,uuid,text,text,text[],text,text,uuid)`；`plugin_update(uuid,text,text,text[],boolean,uuid)`；`plugin_deactivate(uuid,uuid)`；`plugin_create_token(uuid,text,text[],timestamptz,uuid)`；`plugin_revoke_token(uuid,uuid)`；`plugin_validate_token(text)`；`plugin_resend_delivery(uuid,uuid)` |
| Purchasing（8） | `purchasing_create_supplier(jsonb)`；`purchasing_update_supplier(uuid,uuid,jsonb)`；`purchasing_delete_supplier(uuid,uuid)`；`purchasing_insert_receipt(jsonb,jsonb)`；`purchasing_complete_receipt(uuid,uuid)`；`purchasing_insert_return(jsonb,jsonb)`；`purchasing_set_return_allocations(uuid,uuid,jsonb)`；`purchasing_complete_return(uuid,uuid)` |

Row-lock 單欄：

| Table.column | Runtime UPDATE | PUBLIC UPDATE |
|---|---|---|
| `plugins.updated_at` | true | false |
| `plugin_api_tokens.created_at` | true | false |
| `webhook_deliveries.updated_at` | true | false |
| `suppliers.updated_at` | true | false |

Metadata：

| Table | Runtime SELECT | Runtime DELETE | PUBLIC SELECT |
|---|---|---|---|
| `identity_schema_migrations` | true | false | false |
| `catalog_schema_migrations` | true | false | false |
| `inventory_schema_migrations` | true | false | false |
| `accounting_schema_migrations` | true | false | false |
| `pos_schema_migrations` | true | false | false |
| `enterprise_schema_migrations` | true | false | false |

負面保證：

```text
B2_NEGATIVE_PASS plugin_secrets_select exit=3 error=ERROR: permission denied for table plugin_secrets
B2_NEGATIVE_PASS migration_delete exit=3 error=ERROR: permission denied for table _sqlx_migrations
```

同時以 ACL 斷言 `plugin_secrets` runtime/PUBLIC SELECT=false，以及 `_sqlx_migrations` runtime/PUBLIC DELETE=false。

## 4. B3 — 還原後以 least-privilege role 起 server 行金路子集（PASS）

Server 的 `DATABASE_URL` 只指向 `lt_e2e_br_app`；`LT_MIGRATE_DATABASE_URL` 才保留 owner，沒有 owner runtime fallback。

| 步驟 | HTTP | DB／數字斷言 |
|---|---:|---|
| 還原 admin 登入 | 200 | 使用還原前建立的 admin，非重新 setup |
| 建立新商品 | 201 | 商品寫入成功 |
| 新商品收貨 2 件，成本 5 | 201 | 收貨前庫存 0 |
| POS 售 1 件，單價 30 | 201 | `total=30`、FIFO `cogs=5`、ledger `-1`、新分錄借貸平衡 |
| 日結 summary | 200 | 見下表 |
| 日結 entries | 200 | 各明細欄總和等於 summary |

| 日結欄位 | 數字 |
|---|---:|
| `gross_sales` | 330 |
| `discount_total` | 0 |
| `refund_total` | 150 |
| `net_income` | 180 |
| `cogs_total` | 105 |
| `gross_profit` | 75 |
| `sale_count` | 3 |
| `return_count` | 1 |

其他 DB 斷言：原商品 FIFO 仍 1201／20 件；新商品 FIFO=5／1 件；全庫不平衡分錄=0。Final run 1 新單 ID 為 `420567ec-4e98-4a51-a3de-3cc6b8befcde`；run 2 亦得到相同數字結果。

## 5. B4 — 未 provisioning 反證（PASS，硬失敗）

建立無測試 runtime role、無 ACL 的還原庫，再以該 role DSN 啟動：

- `/health` 在 15 秒觀察窗內**從未 ready**，沒有業務請求成功的機會；
- server log 明確連續出現 8 次 `password authentication failed for user "lt_e2e_br_app"`，顯示 `attempt=1..8 max=30`；
- 觀察窗結束時 process 尚在 bounded retry loop，由 E2E 送 SIGTERM；因此這裡不虛報「process 已自行 exit」；
- 沒有 owner fallback、沒有空資料或靜默降級。

判斷：這是**啟動可用性硬失敗**——DB 認證錯誤明確且 API 不就緒。skip-provisioning mutation 另等待完整 60 秒 readiness，最終觀察到 `restored-runtime exited before ready`，同樣沒有成功請求。

## 6. Mutation — 跳過 B2 provisioning（PASS）

實際 diff：

```diff
- provision(restored) x3
+ skip all authoritative provisioning
```

結果：

```text
MUTATION_EXPECTED_RED skip_provisioning=true B3_red=true
error=E2E_BACKUP_RESTORE_FATAL: restored-runtime readiness timed out after 60000ms:
       E2E_BACKUP_RESTORE_FATAL: restored-runtime exited before ready
B4_MUTATION_PASS hard_failure=true startup_ready=false process_exited=false retry_timeout=true silent_degradation=false
MUTATION_PASS skipped_provisioning_B3_red=true B4_hard_failure=true
E2E_BACKUP_RESTORE_PASS mutation=skip-provisioning duration_ms=79297
```

證明 B3 不是只靠 owner 或空庫假綠；少做 provisioning 會紅。

## 7. 連跑、回歸、lint、OpenAPI

| 指令 | 結果 | 耗時／計數 |
|---|---|---|
| `node e2e/backup-restore.mjs`（run 1） | PASS | 23.828s |
| `node e2e/backup-restore.mjs`（run 2） | PASS | 22.945s |
| `node e2e/backup-restore.mjs --mutation=skip-provisioning` | PASS（預期紅被捕捉） | 79.297s |
| `node e2e/run.mjs` | `E2E_PASS` | 17.350s |
| `node e2e/runtime-role.mjs` | `E2E_RUNTIME_ROLE_PASS mode=full` | 7.276s |
| `node --check e2e/backup-restore.mjs` | PASS | 0 error／0 warning |
| `node --test e2e/hardening.test.mjs` | PASS | **14 passed／0 failed** |
| `cargo fmt --all --check` | PASS | exit 0，無輸出 |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASS | exit 0 |
| `cargo clippy -p lt-api --all-targets --features ee -- -D warnings` | PASS | exit 0 |
| `cargo test --workspace --no-fail-fast` | PASS | **258 passed／0 failed** |
| `cargo test -p lt-api --features ee --no-fail-fast` | PASS | **246 passed／0 failed** |
| `cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json` | PASS | 前後 SHA-256 `0eeacde815e002852681bcbad06238922794648210f5edacd2aa8f605a158648`，**diff 0** |

TDD／baseline：新 runner 未建立前 `node e2e/backup-restore.mjs` 以 `MODULE_NOT_FOUND` exit 1；完成後上述 B1–B4 轉綠。原 `run.mjs` baseline 26.692s PASS；最終 17.350s PASS。原 `runtime-role.mjs` baseline 業務步驟全通過，但當時全域 cleanup 偵測到另一並行 run 的 DB 而 exit 1；無並行殘留時最終獨立重跑完整 PASS，沒有刪改他人 DB。

## 8. 清理證據

三次最終 run（normal ×2、mutation）全部：

```json
{
  "residual_processes": 0,
  "occupied_ports": 0,
  "unknown_ports": 0,
  "lemon_e2e_databases": "0",
  "runtime_roles": "0",
  "idle_in_transaction": "0",
  "orphan_chrome": 0,
  "dump_removed": true,
  "own_databases_remaining": 0
}
```

Dump 僅置於 `/tmp/open-lemontree-e2e-backup-restore*` 對應 artifact 目錄，並在 `finally` 刪除。Live `lt_app` 是明確例外：它屬現有部署，不屬測試殘留，保持不變。

原始 evidence／console logs：

- `/tmp/e2e-backup-restore-final1/`
- `/tmp/e2e-backup-restore-final2/`
- `/tmp/e2e-backup-restore-final-mutation/`
- `/tmp/e2e-backup-restore-final-original.console.log`
- `/tmp/e2e-backup-restore-final-runtime.console.log`
- `/tmp/e2e-backup-restore-test-ce.log`
- `/tmp/e2e-backup-restore-test-ee.log`
- `/tmp/e2e-backup-restore-clippy-ce.log`
- `/tmp/e2e-backup-restore-clippy-ee.log`

## 9. 殘留風險／未覆蓋範圍

1. **真跨機／新 cluster 還原未測**：這次是同一 PostgreSQL cluster 的新 DB。`pg_dump` 不包含 cluster roles；內部 `SECURITY DEFINER` roles 必須在目標 cluster 预先存在並維持正確 ownership／權限。實驗中曾確認 `--no-owner` 會破壞 audit definer identity，正式跨機 runbook 不可盲目加 `--no-owner`。
2. **大庫時間與資源未測**：fixture dump 約 417 KB；沒有驗證大型 DB 的 dump／restore 時長、I/O、記憶體、lock／downtime、斷點續傳或備份加密。Runner 的 256 MB buffer 是測試工具界線，不是產品備份上限建議。
3. **PITR／WAL archiving 未覆蓋**：這次只有 custom-format 全量邏輯備份；未驗 base backup、WAL 連續歸檔、point-in-time recovery、增量備份、異地副本或災難恢復 RPO／RTO。
4. **B4 不是即時 crash 斷言**：產品實況是明確認證錯＋bounded retry，API 不就緒；15 秒觀察窗內 process 未自行退出。報告沒有把它包裝成即時啟動 exit。
5. **還原後金路是 HTTP 子集**：新 B3 覆蓋登入、商品、收貨、POS、日結；真 Chrome 全金路仍由原有 `run.mjs` 與 `runtime-role.mjs` 獨立驗證，兩者最終均綠。
