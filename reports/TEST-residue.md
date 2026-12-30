# TD-TEST1：測試洩漏共享環境資源 — 審計、清理與 teardown

- 工作目錄：`test-residue`
- 範圍：共享 PostgreSQL cluster 的 `lemon` DB；只用 catalog 唯讀查詢及白名單測試殘留 DDL，沒有對 live `public` 做業務流量。
- 結果：**482 個 `lt_test_*` schema ＋ 11 個 `lt_m08_*` role 已清走；最終殘留 0。CE 259/0、EE 247/0；`lt_app`／6 個 definer／`public` 完全未變。**
- 交付檔：`e2e/cleanup-test-residue.mjs`、`e2e/cleanup-test-residue.test.mjs`、兩個 Rust 測試檔 teardown 修正、本報告。

## 1. A — 開工審計（真實數字）

### 1.1 按前綴分類

| 前綴／對象 | 數量 | 擁有者／屬性 | object／dependency 數 | 最早／最遲可推斷時間（UTC） | 判定 |
| --- | ---: | --- | ---: | --- | --- |
| `lt_test_*` schema | **482** | 全部 `lemon` | **243,503** 個 distinct catalog objects | `2026-12-27 18:33:53.24622` → `2026-12-29 19:18:05.92233` | **全部真殘留**；審計時無測試 process／active test role |
| `lt_m08_*` role | **11** | 全部 LOGIN；nosuperuser／nocreatedb／nocreaterole／noinherit | **819 ACL dependencies**；每個各連 1 個 `lt_test_*` schema | 由關聯 schema migration 推斷：`2026-12-28 18:34:29.885141` → `18:51:37.272726` | **全部真殘留** |
| `lt_shell_probe_*` | 0 | — | 0 | — | coordinator 先前已清；本輪無新增 |
| `lt_test_app_*`／`lt_runtime_op1_*`／`lt_runtime_probe_*`／`lt_m06_least_*`／`lt_panic_guard_*`／`lt_accounting_probe_*`／`lt_provision_probe_*`／`lt_acl_probe_*` | 各 0 | — | 0 | — | 無殘留 |
| `lemon_e2e_*`／`lemon_test_*`／`lemon_perf*` DB | 0 | — | — | — | 最終亦為 0 |
| `lt_e2e_*` role | 0 | — | — | — | 最終亦為 0 |
| `public` schema | 1 | live 正常 schema | 190 `pg_class`／133 `pg_proc`／116 `pg_type` | 不適用 | **合法，非殘留；禁止觸碰** |
| `lt_app` | 1 | 正式 runtime role | 0 owned object | 不適用 | **合法，禁止 create／alter／drop** |
| 6 個 `lt_*_definer` | 6 | 正式 migration definer roles | 只讀審計，不作清理目標 | 不適用 | **合法，禁止觸碰** |

時間來源：PostgreSQL 不保存 schema／role creation time；以上取各 schema `_sqlx_migrations.installed_on` 的最早／最遲值，**是 migration 時間推斷，不冒充 DDL creation timestamp**。482 個 schema 的 foundation migration row 均為 1；這不代表其後 module migration 數，因各 module 另有 migration ledger。

`pg_depend` distinct object 類型合計：table 21,609、index 47,396、table constraint 101,419、function 27,461、type 43,628、composite type 205、sequence 1,785，共 243,503。

### 1.2 M08 審計修正：不是「擁有 77–79 個 object」

實查 `pg_shdepend`：

```text
M08_OWNED (deptype='o') = 0
M08 ACL   (deptype='a') = 819
```

即 11 個 role **沒有 owned object**；不能 drop 的原因是 **ACL dependencies**。每個 role 對應一個 schema 的 schema／table／sequence／function 權限。先 `DROP SCHEMA ... CASCADE` 清掉這些權限，再 `DROP ROLE` 才是正確次序。

| role | ACL dependencies | 關聯 `lt_test_*` schema | schema migration 時間（UTC） |
| --- | ---: | --- | --- |
| `lt_m08_01e7c3d226f74d87` | 77 | `lt_test_b1aa08816daa44a6af24b68b82d9c8cd` | 2026-12-28 18:51:15.346121 |
| `lt_m08_0aa420db490145e4` | 77 | `lt_test_7f17e128b61241d3bba0afe116f949d8` | 2026-12-28 18:50:58.612388 |
| `lt_m08_2063b3d426e14052` | 77 | `lt_test_30e3e039d57246f2982e8d34965b3a48` | 2026-12-28 18:51:37.272726 |
| `lt_m08_5a332b6b58754976` | 62 | `lt_test_106ee0c692fe4570847bf2966dfe150e` | 2026-12-28 18:36:46.466462 |
| `lt_m08_5c2a158794264fe9` | 77 | `lt_test_4404f287ed8d4804837f75adbcf30105` | 2026-12-28 18:48:36.40151 |
| `lt_m08_633e4aa8384e4026` | 77 | `lt_test_c0826ad264c04ec6bfc42e5bc8c6931c` | 2026-12-28 18:47:34.1501 |
| `lt_m08_8afcc113d3b84de9` | 77 | `lt_test_67de2e40a95c4bb3a946505cf69b52c8` | 2026-12-28 18:51:34.278286 |
| `lt_m08_91162dd7c1f6452e` | 79 | `lt_test_88c2fb7b88b448bb91b560b32dd1dd1b` | 2026-12-28 18:40:11.862118 |
| `lt_m08_ceac48d08d3e4a1c` | 77 | `lt_test_2da5d3157b2848e5932e4a4fd4ab2d62` | 2026-12-28 18:50:08.718405 |
| `lt_m08_e4a7e1a6d3784d07` | 77 | `lt_test_8c20a04281eb4518825303e2feaeef1e` | 2026-12-28 18:39:08.32603 |
| `lt_m08_f499f0e665e14c19` | 62 | `lt_test_6ddf3acf234c4d4980df9fcdb423ddec` | 2026-12-28 18:34:29.885141 |

482 個 schema 由 dry-run 逐一列名及逐一判為白名單殘留；完整清單在 `/tmp/test-residue-dry-run.log`（493 個計劃動作），不是只憑 aggregate 猜測。

### 1.3 源頭定位：檔案＋測試名＋洩漏類型

| 檔案 | 測試名 | 可產生的殘留 | 開工時生命週期 |
| --- | --- | --- | --- |
| `crates/lt-api/tests/m00_us_008_hardening.rs` | `m08_2_provisioning_matches_every_migration_grant_and_runtime_stays_restricted` | `lt_m08_*` role＋關聯 `lt_test_*` schema | **只有正常結尾 drop；panic／early return 會漏；本輪已修** |
| `crates/lt-api/tests/m00_us_010.rs` | `m05_dod_database_append_only_acl_guc_truncate_and_non_owner_bypass_probes` | `lt_accounting_probe_*` role＋schema | **只有正常結尾 revoke／drop；本輪已修** |
| `crates/lt-api/tests/m00_us_010_provisioning.rs` | `m05_op1_existing_nologin_role_is_repaired_idempotently_and_can_connect` | `lt_runtime_op1_*`＋schema | 已有 `TestRoleGuard` |
| 同上 | `m05_role_guard_drops_temporary_role_and_schema_even_when_test_panics` | `lt_panic_guard_*`＋schema | 故意 panic，由既有 guard 清走 |
| `crates/lt-api/tests/m00_us_010_review_fixes.rs` | `m05_review_c_least_privilege_role_posts_but_cannot_bypass_ledger_guards` | `lt_runtime_probe_*`＋schema | 已有 guard |
| 同上 | `m05_runtime_role_provisioning_sql_is_idempotent_on_existing_schema` | `lt_provision_probe_*`＋schema | 已有 guard |
| 同上 | `m05_review_l06_m04_and_m05_definer_functions_have_no_public_execute_and_runtime_grant` | `lt_acl_probe_*`＋schema | 已有 guard |
| `crates/lt-api/tests/m00_us_010_shell_provisioning.rs` | `m05_shell_wrapper_provisions_new_and_existing_nologin_roles` | `lt_shell_probe_*`＋schema | 已有 guard；無明確 target 時 SKIPPED |
| `crates/lt-api/tests/m00_us_006_review_fixes.rs` | `m06_review_low_7_lt_app_execute_grants_and_least_privilege_inventory_write` | `lt_m06_least_*`＋schema | 已有 guard |
| `crates/lt-api/tests/d2_least_privilege.rs` | `d2_provisioning_revokes_blanket_grants_and_preserves_six_module_paths` | `lt_test_app_*`＋schema | 已有 guard；不碰 live `lt_app` |

Schema 類的共同源頭是 `TestDb::new()`＋只在正常尾段 `teardown()`：**28 個測試檔、205 個 `TestDb::new` call sites**。任何 assertion panic、migration panic、early return、runner 中止都可能留下隨機 UUID schema。

目前 M01–M04 正常路徑 teardown 數已齊：M01 5/5、M02 8/8、M03 10/10、M04 15/15；舊 F-8 的正常路徑缺口在開工 baseline 已不存在。482 個歷史 schema 沒有嵌入 test name，**不能誠實地逐個 UUID 歸給某一條測試**；可確認的是上述共同 harness 的異常路徑家族，以及 M08 role→schema 的一對一 ACL 證據。

## 2. B — opt-in 清理工具

### 2.1 使用方式與安全設計

```bash
export TEST_DATABASE_URL='postgres://lemon:***@127.0.0.1:5433/lemon'
node e2e/cleanup-test-residue.mjs          # 預設 dry-run
node e2e/cleanup-test-residue.mjs --apply  # 唯一會 mutate 的形式
```

- 只接受 `lemon`；在 parse DSN 及連線後 `current_database()` 兩處硬斷言。
- schema 只接受 `lt_test_`；role 只接受第 1.3 節審計出的測試前綴。
- `public`、`lt_app`、6 個 definer 明列保護；role 有任何非 `lemon` 或非 `lt_test_*` dependency 即拒絕。
- apply 時若有 test role active connection 即拒絕；乾跑會報告但不改。
- 每個動作獨立 log；先全部 schema `CASCADE`，再全部 role。
- apply 前後比對 `pg_authid` 屬性＋密碼 fingerprint（只輸出 MD5，不輸出密碼原文）、`public` object 數與 identity fingerprint；不同即 fail。

硬斷言實碼（`e2e/cleanup-test-residue.mjs:48,60-76,86-91,186`）：

```js
assert.equal(database, "lemon", "hard assertion: cleanup only targets the lemon database");
assert.notEqual(name, "public", "hard assertion: public schema is protected");
assert.ok(name.startsWith(SCHEMA_PREFIX), `schema is outside the lt_test_ whitelist: ${name}`);
assert.ok(!PROTECTED_ROLES.includes(name), `hard assertion: protected role must not be touched: ${name}`);
assert.equal(String(dependency.dbid), String(current.databaseOid),
  `role dependency is outside lemon / in another database: ${dependency.role}`);
assert.ok(dependency.schema?.startsWith(SCHEMA_PREFIX),
  `role dependency is outside lt_test_ schemas or protected: ...`);
assert.deepEqual(current.activeRoles, [], `refusing active connection to test role(s): ...`);
// plan order
sql: `drop schema if exists ${quoteIdentifier(name)} cascade`,
// 然後才
sql: `drop role if exists ${quoteIdentifier(name)}`,
// apply 後
assert.equal(protectedAfter, protectedBefore,
  "hard assertion: lt_app/definer/public changed during cleanup");
```

### 2.2 乾跑輸出樣本（完整：`/tmp/test-residue-dry-run.log`）

```text
BEFORE database=lemon lt_test_schemas=482 test_roles=11 role_dependencies=819 active_test_roles=0
MODE dry-run; protected roles=lt_app,lt_accounting_definer,lt_enterprise_definer,lt_inventory_definer,lt_plugins_definer,lt_pos_definer,lt_purchasing_definer; protected schemas=public
DRY_RUN schema "lt_test_003c13d14bf9471ca8dfcfba3e621bdb" sql=drop schema if exists "lt_test_003c13d14bf9471ca8dfcfba3e621bdb" cascade
...
DRY_RUN role "lt_m08_01e7c3d226f74d87" sql=drop role if exists "lt_m08_01e7c3d226f74d87"
...
PROJECTED_AFTER lt_test_schemas=0 test_roles=0 actions=493
DRY_RUN_ONLY no database objects were changed; rerun with --apply to mutate
```

### 2.3 真跑輸出（完整：`/tmp/test-residue-apply.log`）

```text
BEFORE database=lemon lt_test_schemas=482 test_roles=11 role_dependencies=819 active_test_roles=0
MODE apply; protected roles=...; protected schemas=public
APPLY schema "lt_test_003c13d14bf9471ca8dfcfba3e621bdb" sql=drop schema if exists "lt_test_003c13d14bf9471ca8dfcfba3e621bdb" cascade
...482 個 schema 逐項 log...
APPLY role "lt_m08_01e7c3d226f74d87" sql=drop role if exists "lt_m08_01e7c3d226f74d87"
...11 個 role 逐項 log，全部在 schema 之後...
AFTER database=lemon lt_test_schemas=0 test_roles=0 role_dependencies=0 active_test_roles=0
PROTECTED_UNCHANGED lt_app=true six_definers=true public=true
CLEANUP_APPLY_PASS dropped_schemas=482 dropped_roles=11
```

最終再乾跑：

```text
BEFORE database=lemon lt_test_schemas=0 test_roles=0 role_dependencies=0 active_test_roles=0
PROJECTED_AFTER lt_test_schemas=0 test_roles=0 actions=0
DRY_RUN_ONLY no database objects were changed; rerun with --apply to mutate
```

### 2.4 沒有碰 `lt_app`／definer／`public` 的證據

開工、apply 後、CE＋EE 後三份 snapshot 比對均 byte-identical：

| 項目 | 開工 | 最終 |
| --- | --- | --- |
| `lt_app` `pg_authid` 屬性＋密碼 fingerprint | `92ea95ef7e24463603c889b46f45cdc8` | 完全相同 |
| 6 definer `pg_authid` 屬性＋密碼 fingerprint | 各 `7df1074bd6f415369eb335bff3ad1781` | 完全相同 |
| `public` `pg_class`／`pg_proc`／`pg_type`／schema 數 | `190／133／116／1` | 完全相同 |
| `public` object identity fingerprint | `43e64e4eefd3c3f925db44f3d750b3f3` | 完全相同 |

```text
PROTECTED_SNAPSHOT_BYTE_IDENTICAL=true
PROTECTED_FINAL_BYTE_IDENTICAL=true
FINAL_COUNTS|0|0|0   # lt_test schemas / test roles / idle-in-transaction
```

## 3. C — teardown 改動

### 3.1 `m00_us_008_hardening.rs`

```diff
 mod common;
+mod role_guard;
@@
+    let admin_url = std::env::var("TEST_DATABASE_URL").unwrap();
+    let admin = sqlx::PgPool::connect(&admin_url).await.unwrap();
     let db = common::TestDb::new().await;
+    let role = format!("lt_m08_{}", &Uuid::new_v4().simple().to_string()[..16]);
+    let role_guard = role_guard::TestRoleGuard::new(&admin_url, &db.schema, &role);
     let f = fixture(&db).await;
@@
-    let role = format!("lt_m08_{}", &Uuid::new_v4().simple().to_string()[..16]);
@@
-    let admin = sqlx::PgPool::connect(&std::env::var("TEST_DATABASE_URL").unwrap())
-        .await
-        .unwrap();
@@
+    role_guard::assert_role_absent(&admin, &role).await;
+    admin.close().await;
+    role_guard.disarm();
```

效果：guard 在 fixture／provisioning 前武裝；正常路徑先 drop schema、drop role、斷言 absent 再 disarm；panic unwind 由獨立 OS thread drop schema＋role。

### 3.2 `m00_us_010.rs`

```diff
 mod common;
+mod role_guard;
@@
+    let admin_url = std::env::var("TEST_DATABASE_URL").unwrap();
+    let admin = sqlx::PgPool::connect(&admin_url).await.unwrap();
     let db = common::TestDb::new().await;
+    let probe_role = format!("lt_accounting_probe_{}", Uuid::new_v4().simple());
+    let role_guard = role_guard::TestRoleGuard::new(&admin_url, &db.schema, &probe_role);
     let f = fixture(&db).await;
@@
-    let probe_role = format!("lt_accounting_probe_{}", Uuid::new_v4().simple());
@@
-    let admin = sqlx::PgPool::connect(&std::env::var("TEST_DATABASE_URL").unwrap())
-        .await
-        .unwrap();
@@
+    role_guard::assert_role_absent(&admin, &probe_role).await;
+    admin.close().await;
+    role_guard.disarm();
```

其餘 role-creating tests 已有相同 guard；新 Node 跨檔探針硬性要求 7 個 role-creating Rust 檔全部有 `mod role_guard`、`TestRoleGuard::new`、`assert_role_absent`。

### 3.3 未硬改的大範圍 schema 工作（如實交接）

本輪**沒有**把 28 檔／205 call sites 全部改寫。正常結尾 teardown 已齊，但一般測試 panic／SIGKILL 仍可能留下 schema；全綠時 0 殘留不等於異常路徑已全部消滅。

建議下一輪：在 `lt-api/tests/common` 及 `lt-foundation/tests/common` 做共用、panic-safe、fail-loud 的 `TestDb` Drop guard（複用 `TestRoleGuard` 的獨立 thread 模式），並以「故意 panic 後 schema=0」探針驗收；長遠應把測試搬到每次 run 的 disposable DB，避免與 live stack 共用 `lemon`。

## 4. Gate／回歸證據

### 4.1 Gate 1 — TDD 紅→綠

指令：

```bash
node --test e2e/cleanup-test-residue.test.mjs
```

實作前（`/tmp/test-residue-tdd-red.log`）：**0 pass／7 fail**。除工具不存在外，角色探針真實指出：

```text
m00_us_008_hardening.rs: mod role_guard;
m00_us_008_hardening.rs: TestRoleGuard::new
m00_us_008_hardening.rs: assert_role_absent
m00_us_010.rs: mod role_guard;
m00_us_010.rs: TestRoleGuard::new
m00_us_010.rs: assert_role_absent
```

實作後（`/tmp/test-residue-tdd-green.log`、最終 `/tmp/test-residue-node-final.log`）：**7 pass／0 fail**。

### 4.2 Gate 2 — syntax／lint

| 指令 | 完整結果 |
| --- | --- |
| `node --check e2e/cleanup-test-residue.mjs` | exit 0，無輸出 |
| `node --check e2e/cleanup-test-residue.test.mjs` | exit 0，無輸出 |
| `cargo fmt --all --check` | exit 0，無 diff |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0，16.55s，0 warning（`/tmp/test-residue-clippy-ce.log`） |
| `cargo clippy --workspace --all-targets --features ee -- -D warnings` | exit 0，5.47s，0 warning（`/tmp/test-residue-clippy-ee.log`） |

### 4.3 Gate 3 — 相關測試前後殘留與全量回歸

| 階段 | `lt_test_*` schema | 白名單測試 role | 測試結果 |
| --- | ---: | ---: | --- |
| 開工 | 482 | 11 | — |
| 工具 apply 後 | 0 | 0 | `CLEANUP_APPLY_PASS` |
| 針對性 M08＋M05 後 | 0 | 0 | **6/6＋14/14＝20/20**（`/tmp/test-residue-targeted.log`） |
| CE 全量後 | 0 | 0 | **259 passed／0 failed**（`/tmp/test-residue-ce-full.log`） |
| EE 全量後 | 0 | 0 | **247 passed／0 failed**（`/tmp/test-residue-ee-full.log`） |

逐條前台執行：

```bash
cargo test -p lt-api --test m00_us_008_hardening --test m00_us_010 --no-fail-fast
cargo test --workspace --no-fail-fast
cargo test -p lt-api --features ee --no-fail-fast
```

OpenAPI：

```text
cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json
wrote openapi/openapi.json
OPENAPI_DIFF=0
```

## 5. 禁區與清理

開工前／最後以排序 SHA-256 manifest 比對：

```text
MIGRATIONS_BYTE_IDENTICAL=true
FORBIDDEN_DIRS_BYTE_IDENTICAL=true
ROOT_PROTECTED_BYTE_IDENTICAL=true
POS_SOURCE_BYTE_IDENTICAL=true
```

- `docs/**`（包括 coordinator 兩帳檔）、`prototype/**`、根 `README.md`、`ENGINEERING.md`、根 compose、`.env.example`、`guides/**`、`web-admin/**`、`pos-terminal/**` source、`infra/**`、`.github/**`、`docker/**`、`scripts/**`：零差異。
- 既有 migration 全部逐位元組相同；無新增 migration。
- 無 `git add/commit/push/stash`、無刪 repo 檔、無根 `docker compose`、無 kill 非本 run process。
- 沒有對 `pos-terminal/node_modules` 做 `mv`／`rm`／`ls`；manifest 以 `find ... -prune` 排除。
- 全量 `cargo test` 只跑指定 CE 一次＋EE 一次；另跑一次兩個相關 test binaries。
- 最終 `lt_test_*`／白名單 role／E2E DB／E2E role／idle-in-transaction 全部 0；`lt_app`／definer／`public` 完全未變。
