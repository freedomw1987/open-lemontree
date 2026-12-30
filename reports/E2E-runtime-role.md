# E2E Runtime Role — `lt_e2e_app` 真部署驗證報告

日期：2026-12-30（本機 log 以 UTC 顯示 2026-12-29）  
範圍：修正 D-2 對插件註冊嘅 provisioning 缺口、完成 least-privilege 金路，並按 D-2 文件修正 auth-hash E2E 期望。

## 0. 最終裁定

**PASS。**

- 成因已釐清係 **provisioning 漏授 `SECURITY DEFINER` 函式 EXECUTE（成因 1，同 POS-S2 同 class）**，唔係 API 直接 `INSERT INTO plugins`。
- 權威 provisioning 只補咗 **7 條 runtime API 真正需要嘅 M07 definer functions**；冇新增 table DML、冇授 `plugin_secrets`、冇授 dispatcher-only claim／complete／insert／mark／schedule，PUBLIC 維持零 EXECUTE。
- `lt_e2e_app` 完整金路**連跑 2 次全綠**：真 Chrome POS、日結、80mm PDF、插件註冊 201、runtime server 產生嘅真 HMAC webhook、DB delivered，以及全部負面保證。
- Mutation A（撤 `plugin_create` EXECUTE）及 Mutation B（回灌 blanket）都按預期變紅，重跑權威 provisioning 後轉綠，SQL SHA-256 還原。
- CE **256/0**、EE **244/0**、原 8 階段／S1–S7／W1–W4 全 PASS，fmt／clippy／OpenAPI diff 0。
- `users.password_hash`／`refresh_tokens.token_hash` 依文件斷言**可讀**，列為技術債；冇自行改認證架構。

## 1. D-2 對 plugin 註冊嘅缺口

### 1.1 讀碼釐清：係成因 (1)

`crates/lt-api/src/routes/plugins.rs` 的 `create_plugin` 呼叫 `repository::create_plugin_in_tx`；`crates/lt-plugins/src/repository.rs:103-123` 實際係：

```rust
sqlx::query("select plugin_create($1,$2,$3,$4,$5,$6,$7,$8)")
```

而 `crates/lt-plugins/migrations/0001_plugins_init.sql:246-259` 已有：

```sql
create function plugin_create(...)
returns void language plpgsql security definer as $$
begin
    perform plugin_assert_manager(...);
    ...
    insert into plugins(...)...;
    insert into plugin_secrets(plugin_id,hmac_secret) ...;
end;
$$;
```

即插件建立**已經經受控 definer 函式**，唔係 D-2 白名單禁止直接 INSERT 所造成嘅功能回歸。問題係 migration 嘅 runtime grants 寫死 `lt_app`，而權威 provisioning 對自訂 `LT_RUNTIME_ROLE=lt_e2e_app` 冇補 M07 EXECUTE。

### 1.2 修復前 privilege 實測（TDD 紅）

指令：

```sh
TEST_DATABASE_URL='postgres://lemon:<redacted>@127.0.0.1:5433/lemon' \
  node e2e/runtime-role.mjs --negative-only
```

新增 `verifyPluginPrivileges` 後，修復前 7 條 runtime API functions 全部係：

```text
FUNCTION_PRIVILEGE kind=runtime_api signature=plugin_create(...) runtime_execute=f public_execute=f
FUNCTION_PRIVILEGE kind=runtime_api signature=plugin_update(...) runtime_execute=f public_execute=f
FUNCTION_PRIVILEGE kind=runtime_api signature=plugin_deactivate(...) runtime_execute=f public_execute=f
FUNCTION_PRIVILEGE kind=runtime_api signature=plugin_create_token(...) runtime_execute=f public_execute=f
FUNCTION_PRIVILEGE kind=runtime_api signature=plugin_revoke_token(...) runtime_execute=f public_execute=f
FUNCTION_PRIVILEGE kind=runtime_api signature=plugin_validate_token(...) runtime_execute=f public_execute=f
FUNCTION_PRIVILEGE kind=runtime_api signature=plugin_resend_delivery(...) runtime_execute=f public_execute=f
E2E_RUNTIME_ROLE_FAIL ... plugin_create(...) runtime EXECUTE mismatch; fix authoritative provisioning, never API fallback
E2E_RUNTIME_ROLE_EXIT code=1 duration_ms=2544
```

同一次紅燈亦確認 dispatcher-only `plugin_insert_delivery`、claim、complete、mark、schedule 全部 `runtime_execute=f/public_execute=f`。

### 1.3 最小修法

只改 `docker/runtime-role-grants.sql`，按既有風格逐條 `REVOKE` 後 `GRANT EXECUTE` 以下 7 條：

| 用途 | 函式 |
|---|---|
| 註冊／更新／停用 | `plugin_create(uuid,uuid,text,text,text[],text,text,uuid)`、`plugin_update(uuid,text,text,text[],boolean,uuid)`、`plugin_deactivate(uuid,uuid)` |
| Scoped token | `plugin_create_token(uuid,text,text[],timestamptz,uuid)`、`plugin_revoke_token(uuid,uuid)`、`plugin_validate_token(text)` |
| 手動重送 | `plugin_resend_delivery(uuid,uuid)` |

呢 7 條對應 `routes/plugins.rs`、`repository.rs`、`auth.rs` 嘅 runtime call sites。**冇授** `plugin_insert_delivery`，因 dispatcher 依設計用 owner migration pool；亦冇授 claim／complete／mark／schedule。

`docker/RUNTIME_ROLE.md` 已新增「Function ACL 白名單（M07 runtime API）」章節，列明 7 條函式、owner dispatcher 界線，以及 `plugins` 直接 DML、`plugin_secrets`、`api_key_hash` 仍零權限。

完整 diff 存於：

- `/tmp/e2e-runtime-role-fix2/runtime-role-grants.diff`（+31 行）
- `/tmp/e2e-runtime-role-fix2/RUNTIME_ROLE.diff`
- `/tmp/e2e-runtime-role-fix2/runtime-role-mjs.diff`

冇改 `crates/**`，冇新增或修改 migration；既有 **32 個 migration 全部 byte-identical**。

## 2. 修復後 privilege 對照

實際 `has_function_privilege(current_user, <signature>, 'EXECUTE')`：

| 類別 | 修復前 | 修復後 | PUBLIC 後 |
|---|---:|---:|---:|
| 上述 7 條 runtime API functions | 全部 false | **全部 true** | 全部 false |
| `plugin_insert_delivery` | false | **false** | false |
| `plugin_claim_deliveries` | false | **false** | false |
| `plugin_complete_attempt` | false | **false** | false |
| `plugin_mark_delivered` | false | **false** | false |
| `plugin_schedule_retry` | false | **false** | false |

欄位實測：

```text
PLUGIN_COLUMN_PRIVILEGE plugin_secrets_select=f api_key_hash_select=f
```

即 `has_table_privilege(...,'plugin_secrets','SELECT')=false`，`has_column_privilege(...,'plugins','api_key_hash','SELECT')=false`。

## 3. E2E 測試改動

`e2e/runtime-role.mjs` 新增／收緊：

1. `verifyPluginPrivileges`：逐條斷言 7 true、dispatcher-only false、PUBLIC false，並核對 secret／hash column privilege。
2. 完整金路保留真插件註冊及第二張真 POS 單觸發派送；mock 獨立驗 HMAC-SHA256 與 timestamp，DB 斷言 delivered／attempt_count=1／HTTP 200。
3. 負面保證加入 `plugins` 直接 **INSERT／UPDATE／DELETE** 三項拒絕。
4. `password_hash`／`token_hash` 改為符合文件的「可讀」斷言，使用 `limit 0` 不印值，輸出：
   `D2_DOCUMENTED_AUTH_EXCEPTION ... allowed=true technical_debt=true no_value_printed=true`。
5. Mutation A 改為撤新授嘅 `plugin_create` EXECUTE，直接證明今次最小 grant 係金路必需。

`e2e/README.md` 已同步執行方式、privilege 界線、auth 技術債及 mutation 說明。

## 4. 完整 runtime 金路連跑 2 次

兩次均使用一次性 DB、隨機 runtime password、權威 provisioning 及真 `lt_e2e_app` server DSN；冇 owner runtime fallback。

### 4.1 Run 1

路徑：`/tmp/e2e-runtime-role-fix2/full-final1`

```text
ROLE_ASSERT lt_e2e_app|f|f
RUNTIME_STEP1_PASS setup=201 login=200 me=200
RUNTIME_STEP2_PASS create_product=201 db_row=true
RUNTIME_STEP3_PASS receipts_http=201,201 balance=6 ledger=2 fifo_layers=2
RUNTIME_STEP4_PASS browser_checkout=201 total=75 cogs=40 stock=3 journal=balanced
RUNTIME_STEP5_PASS day_close_http=200 entries_http=200 totals_equal_details=true db_reconciled=true
RUNTIME_STEP6_PASS print_80mm_pages=1 physical_size_and_order_verified=true
WEBHOOK_RECEIVED ... event_type=order.completed ... timestamp_verified=true signature_verified=true signature_format=sha256:64hex
RUNTIME_STEP7_PASS mock_hmac_verified=true timestamp_verified=true delivery=delivered attempts=1 http=200
NEGATIVE_GUARDS_PASS acl_and_document_controls=true auth_hash_exceptions_reported=true
E2E_RUNTIME_ROLE_PASS mode=full duration_ms=6943
FULL_FINAL1_EXIT=0
```

80mm PDF：1 頁、`227.03999×906.95996pt`、含單號，物理尺寸容差 1pt。

### 4.2 Run 2

路徑：`/tmp/e2e-runtime-role-fix2/full-final2`

```text
ROLE_ASSERT lt_e2e_app|f|f
RUNTIME_STEP1_PASS setup=201 login=200 me=200
RUNTIME_STEP2_PASS create_product=201 db_row=true
RUNTIME_STEP3_PASS receipts_http=201,201 balance=6 ledger=2 fifo_layers=2
RUNTIME_STEP4_PASS browser_checkout=201 total=75 cogs=40 stock=3 journal=balanced
RUNTIME_STEP5_PASS day_close_http=200 entries_http=200 totals_equal_details=true db_reconciled=true
RUNTIME_STEP6_PASS print_80mm_pages=1 physical_size_and_order_verified=true
WEBHOOK_RECEIVED ... event_type=order.completed ... timestamp_verified=true signature_verified=true signature_format=sha256:64hex
RUNTIME_STEP7_PASS mock_hmac_verified=true timestamp_verified=true delivery=delivered attempts=1 http=200
NEGATIVE_GUARDS_PASS acl_and_document_controls=true auth_hash_exceptions_reported=true
E2E_RUNTIME_ROLE_PASS mode=full duration_ms=7023
FULL_FINAL2_EXIT=0
```

兩次 mock 都獨立用 registration 時記憶體內嘅 HMAC secret 重算 `sha256=<hex>`，signature 本身唔寫 log／evidence。

## 5. 正路插件註冊＋負面保證逐項

| 檢查 | 實際結果 | 判定 |
|---|---|---|
| Runtime API `POST /api/v1/plugins` | **201**；後續真 HMAC 派送 delivered | PASS |
| `select * from plugin_secrets` | `permission denied for table plugin_secrets` | PASS |
| 直接 `insert into plugins ...` | `permission denied for table plugins` | PASS |
| 直接 `update plugins set name='attacker'` | `permission denied for table plugins` | PASS |
| 直接 `delete from plugins` | `permission denied for table plugins` | PASS |
| `select api_key_hash from plugins` | `permission denied for table plugins` | PASS |
| `select token_hash from plugin_api_tokens` | `permission denied for table plugin_api_tokens` | PASS |
| `select claim_token from webhook_delivery_attempts` | `permission denied for table webhook_delivery_attempts` | PASS |
| `delete from _sqlx_migrations` | `permission denied for table _sqlx_migrations` | PASS |
| `append_journal_low_level(...)` | `permission denied for function append_journal_low_level` | PASS |
| `plugin_mark_delivered(...)` | `permission denied for function plugin_mark_delivered` | PASS |
| 偽造單據叫 `append_journal` | `journal source reference document not found or inconsistent`；0 residue | PASS |
| 偽造單據叫 `append_stock_ledger` | `stock ledger reference document not found or inconsistent`；0 residue | PASS |
| `create role` | `permission denied to create role` | PASS |
| `alter role ... superuser` | `permission denied to alter role` | PASS |
| `create database` | `permission denied to create database` | PASS |
| `users.password_hash`（`limit 0`） | **可讀**，不印值 | 文件一致；技術債 |
| `refresh_tokens.token_hash`（`limit 0`） | **可讀**，不印值 | 文件一致；技術債 |

## 6. Mutation 證明

修復後權威 SQL SHA-256：

```text
edae76574be73a0128416de9c5b0222dad588b52a4c5e444489893fabf3c4fe7
```

### 6.1 Mutation A — 撤走新授 `plugin_create` EXECUTE

```diff
- GRANT EXECUTE ON plugin_create(uuid,uuid,text,text,text[],text,text,uuid) TO lt_e2e_app
+ REVOKE EXECUTE ON plugin_create(uuid,uuid,text,text,text[],text,text,uuid) FROM lt_e2e_app
```

實輸出：

```text
HTTP_ASSERT POST /api/v1/plugins status=201             # baseline
MUTATION_A_EXPECTED_RED POST /api/v1/plugins HTTP=500 plugin_create_execute_revoked=true
RUNTIME_ROLE_PROVISION=PASS role=lt_e2e_app ...
HTTP_ASSERT POST /api/v1/plugins status=201             # restored
NEGATIVE_PASS mutation_a_secret_still_denied ... permission denied for table plugin_secrets
NEGATIVE_PASS mutation_a_direct_plugin_dml_still_denied ... permission denied for table plugins
MUTATION_A_RESTORE_GREEN POST /api/v1/plugins HTTP=201 authority_sha256=edae76574be73a0128416de9c5b0222dad588b52a4c5e444489893fabf3c4fe7
E2E_RUNTIME_ROLE_PASS mode=A duration_ms=4436
```

### 6.2 Mutation B — 回灌舊 blanket（PROV-S1 class）

```diff
- # per-table/per-column D-2 whitelist
+ GRANT SELECT,INSERT,UPDATE,DELETE ON ALL TABLES IN SCHEMA public TO lt_e2e_app
```

實輸出：

```text
NEGATIVE_PASS mutation_b_baseline_secret ... permission denied for table plugin_secrets
MUTATION_B_EXPECTED_RED negative guard failed; query unexpectedly succeeded: select * from plugin_secrets;
MUTATION_B_CONFIRMED plugin_secrets_select_succeeded_under_blanket=true
RUNTIME_ROLE_PROVISION=PASS role=lt_e2e_app ...
NEGATIVE_PASS mutation_b_restored_secret ... permission denied for table plugin_secrets
MUTATION_B_RESTORE_GREEN secret_denied=true authority_sha256=edae76574be73a0128416de9c5b0222dad588b52a4c5e444489893fabf3c4fe7
E2E_RUNTIME_ROLE_PASS mode=B duration_ms=2706
```

兩個 mutation 都以目前修復版權威 SQL 為 baseline，還原後 SHA-256 完全一致。

## 7. 回歸與 OpenAPI

| 指令 | 結果 |
|---|---|
| `node --check e2e/runtime-role.mjs` | PASS |
| `node --test e2e/hardening.test.mjs` | **12/12 PASS** |
| `cargo fmt --all --check` | PASS，零輸出 |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASS，0 warning |
| `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | PASS，0 warning |
| `cargo test --workspace --no-fail-fast -- --test-threads=1` | **CE 65 binaries／256 passed／0 failed／0 ignored** |
| `cargo test -p lt-api --features ee --no-fail-fast -- --test-threads=1` | **EE 33 binaries／244 passed／0 failed／0 ignored** |
| `gen-openapi` + `cmp` | **diff 0**；SHA-256 `0eeacde815e002852681bcbad06238922794648210f5edacd2aa8f605a158648` |

原 `e2e/run.mjs` 亦完整重跑：

```text
STEP1_PASS ... STEP8_PASS
S1_PASS S2_PASS S3_PASS S4_PASS S5_PASS S6_PREVIOUS_PASS S6_RETURN_PASS S7_PASS
W1_PASS W2_PASS W3_PASS W4_PASS
E2E_PASS duration_ms=18245
ORIGINAL_E2E_EXIT=0
```

## 8. 清理與禁區

最終跨 run 實查：

```text
lemon_e2e_dbs=0
lt_e2e_app_roles=0
forbidden_roles=0
forbidden_dbs=0
idle_in_transaction=0
RUNTIME_ARTIFACT_ORPHAN_CHROME=0
RUNTIME_PORTS=18230:free 18231:free 18232:free
```

禁區 SHA-256 對帳：

```text
PROTECTED_FILES_CHECKED=407 PROTECTED_HASH_EXIT=0 PROTECTED_MANIFEST_CMP=0
PROTECTED_SOURCE_ADDITIONS（無）
PROTECTED_SOURCE_DELETIONS（無）
MIGRATION_COUNT=32（全部 byte-identical）
```

`docs/**`、`prototype/**`、根 `README.md`／`ENGINEERING.md`、根 compose、`.env.example`、`guides/**`、`web-admin/**`、`pos-terminal/**` source、`infra/**`、`.github/**`、`scripts/**`、`crates/**` 全部零差異。`docker/**` 只有以下兩個准許檔改動：

- `docker/runtime-role-grants.sql`
- `docker/RUNTIME_ROLE.md`

其他改動只有：

- `e2e/runtime-role.mjs`
- `e2e/README.md`
- `reports/E2E-runtime-role.md`

沒有 `git add/commit/push/stash`、刪檔、根 `docker compose` 或 kill 非本次 process；所有驗證指令逐條前台執行。

## 9. 技術債與殘留風險

1. **Auth hashes（交 David 決定要唔要再收窄）**：`users.password_hash` 與 `refresh_tokens.token_hash` 依現行認證／refresh 設計必須可讀；今次只令 E2E 與文件一致，冇改認證架構。若要 denied，需另做受控 definer 認證 API。
2. **S-02**：本機長期 stack 仍使用 superuser；本測試證明一次性 DB 嘅 documented runtime 形態，冇重建本機 stack。
3. **Owner dispatcher**：真 HMAC 派送由 server 嘅 owner migration pool 執行；HTTP runtime 用 `lt_e2e_app`，但背景 worker 唔係 least-privilege，屬既有設計。
4. **直接寫入面**：D-2 已披露 identity／role tables 及 outbox append 風險，今次冇擴大，亦冇假稱消除。
5. **未覆蓋部署維度**：真 TLS、多實例、外部 secret manager、production network policy 未由本機 E2E 驗證。

## 10. 主要證據路徑

- TDD 紅：`/tmp/e2e-runtime-role-fix2/tdd-privilege-red`
- Privilege 綠：`/tmp/e2e-runtime-role-fix2/tdd-privilege-green`
- 完整綠 1／2：`/tmp/e2e-runtime-role-fix2/full-final1-console.log`、`full-final2-console.log`
- Mutation A／B：`/tmp/e2e-runtime-role-fix2/mutation-a-final-console.log`、`mutation-b-final-console.log`
- 原金路：`/tmp/e2e-runtime-role-fix2/original-golden-console.log`
- CE／EE：`/tmp/e2e-runtime-role-fix2/cargo-test-ce.log`、`cargo-test-ee.log`
- Diff：`/tmp/e2e-runtime-role-fix2/runtime-role-grants.diff`、`RUNTIME_ROLE.diff`、`runtime-role-mjs.diff`
- 禁區 manifest：`/tmp/e2e-runtime-role-fix2/protected-before.sha256`、`protected-after.sha256`
