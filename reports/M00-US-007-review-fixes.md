# M00-US-007 — Review 修正交付（3 HIGH／4 MEDIUM／4 LOW）

- Task：`task_19f3d8027f4f` / Dispatch：`ctx_d0a73eaba665`
- 結論：全部 finding 已修並有獨立紅→綠證據；AC-1…AC-4、DoD-1…DoD-5 回歸全綠。
- 主要證據：`reports/M00-US-007-fix-security-evidence.txt`、`...-workspace-test.txt`、`...-web-final.txt`、`...-e2e-run.txt`。

## 1. Finding 對帳

| Finding | 修正 | 新測試／實際輸出 | 判定 |
| --- | --- | --- | --- |
| **F-HIGH-1** runtime 自稱送達 | 舊 `plugin_mark_delivered`／`plugin_record_failure` 停用且 **不 grant `lt_app`**；claim 發一次性 nonce＋attempt row，complete 綁 nonce／HTTP status；worker 改用 migration/dispatcher pool | `m07_fix_high1...`：`permission denied for function plugin_mark_delivered`；即使偷到 nonce，`permission denied for function plugin_complete_attempt`；status 仍 pending、HTTP 數不變、殘留 0；正路 delivered | PASS |
| **F-HIGH-2** 跨組織外洩 | 新增 `plugin_event_organization`：store／actor／payload 推導並檢查衝突；插件查詢按 event org；DB insert 再驗三方一致 | 真 org1/org2/store/plugin：`org1_received=0 org2_received=1`；再發 org1 後雙方各 1；envelope 的 `id/type/version/store_id/organization_id/payload` 全對；A event+B plugin 零派送 | PASS |
| **F-HIGH-3** runtime 直寫 plugins | `plugins` 只 grant SELECT 俾 `lt_app`；CRUD 改走 `plugin_create/update/deactivate`，並由 `plugin_assert_manager` 驗同 org `plugin:manage` | `m07_fix_high3...`：INSERT／跨 org UPDATE／DELETE 全 `permission denied for table plugins`，attacker 殘留 0；API 建立／更新正路成功 | PASS |
| **F-MED-1** 只驗簽名格式 | `plugin_insert_delivery` 用 pgcrypto＋`plugin_secrets` 內部重算 HMAC；caller 傳空值時由 DB 簽，傳值不符即拒 | `m07_fix_med1_med2...`：正確 body＋`sha256=ffff…` 被拒；錯 body 亦拒；正路 wire 200 | PASS |
| **F-MED-2** DB signature 非 wire | 每次 claim 即建立 attempt，存實際 `signature/signed_at/claim_token`；complete 只准填結果，wire 欄不可改 | 實測 `stored_signature == wire_signature`、`stored_ts == wire_ts`（輸出於 security-evidence） | PASS |
| **F-MED-3** runtime 可讀 secret | secret 移至 `plugin_secrets`；`lt_app` 無任何表權限；Rust worker 不再 SELECT secret，DB definer 內簽名 | `permission denied for table plugin_secrets`；API list 無 secret、建立後無讀回；正路 HMAC／E2E 全綠 | PASS |
| **F-MED-4** 報告數字不一致 | 更正 `reports/M00-US-007-delivery.md` 與 `plugins/QUICKSTART.md` | 文件明確：**生產 60/120/240s、cap 3600s、timeout 5s**；1/2/4s 只係注入 test config；reviewer 生產實測 59.7/118.9/239.0s 與預設一致 | PASS |
| **F-LOW-1** unsupported 靜默吞 | 新增 `webhook_dispatch_skips`；unsupported／org unresolved／no subscribers 明示原因後結算 published_at，另有 tracing warning | `m07_fix_low1_low2...`：`catalog.import.completed / unsupported_event_type`，非靜默 | PASS |
| **F-LOW-2** definer 無 search_path pin | 所有 `plugin_*` definer `SET search_path = <schema>, public, pg_catalog`（public 供 pgcrypto） | 同測試：`unpinned=0` | PASS |
| **F-LOW-3** 只測 helper | 加 `react-test-renderer` 真 render 頁面＋fake client；非假冒瀏覽器 | 新增 `pluginsPage.test.ts` 2 測試：事件白名單、Secret 關閉消失、未確認零 mutation、確認後重送；**18/18** | PASS |
| **F-LOW-4** 角色殘留 | function owner 改回 lemon、逐 schema revoke 本 role ACL、drop role；image `open-lemontree-jewelry-gia:m07` 刪除 | `remaining_plugin_definer_roles=0`（`...-cleanup.txt`）；無刪既有 schema | PASS |

### HIGH-1 為何唔再係「caller 自報成功」

1. `plugin_claim_deliveries` 先鎖 delivery、發隨機 `claim_token`、以 DB 內 secret 產生當次 wire signature/timestamp，並插入未完成 attempt。
2. Rust worker 只取得 endpoint、raw body、當次 headers、nonce；**唔知 secret**，只負責實際 HTTP。
3. `plugin_complete_attempt` 要同一個未完成 nonce 同 pending delivery，先可填 HTTP status/error 並轉狀態。
4. `lt_app` 對 claim／complete／舊自報函式無 EXECUTE，亦不能直插 attempt／delivery；所以不能再零 HTTP 自稱 200。

## 2. 第二輪追加（NEW-1…NEW-4）

| 項目 | 修正與實測 | 判定 |
| --- | --- | --- |
| **NEW-1** blanket provisioning | **冇改 `docker/**`**；在 `plugins/QUICKSTART.md` 與 `reports/M00-US-007-delivery.md` 明確披露：`docker/runtime-role-grants.sql` 對全 schema 表 blanket grant，文件化部署後 `lt_app` 仍可讀 `plugin_secrets`，屬未修限制，需另案 least-privilege。migration 自身 ACL 保留有效。 | 文件披露完成，**唔係修復聲明** |
| **NEW-2** pgcrypto schema | migration 先查 `pg_extension`：不存在 → `CREATE EXTENSION pgcrypto SCHEMA public`；存在於其他 schema → `ALTER EXTENSION ... SET SCHEMA public`。`m07_fix_new2_fresh_database_and_other_schema_extension_are_supported` 真正 `CREATE DATABASE`，fresh A 無 extension、fresh B 先放 `ext_elsewhere`，兩者最終 `extension_schema=public`。 | PASS |
| **NEW-3** 報告過期 | 本檔與 delivery 更新為 **209 tests／M07 17／web 18**；ACL 更新為 schedule/claim/complete/舊自報函式 denied，secret 陳述加 blanket provisioning 限制，三個 primitive 保持 `plugin_claim_deliveries`／`plugin_complete_attempt`／`plugin_event_organization`。 | PASS |
| **NEW-4** schedule retry | 由 `lt_app` grant 名單移除（生產 retry 已由 complete 排程，無需暴露提前到期原語）。`m07_fix_new4...`：`has_function_privilege_lt_app=false`、直叫 `permission denied`；受控身份提前到期後 `delivered=1`。 | PASS |
| **建議：權限碼自動化** | `m07_permission_plugin_read_is_read_only_and_manage_can_write`：真角色 `plugin:read` GET=200，POST/PUT/DELETE/token 全 403 `AUTH_SCOPE_DENIED`；`plugin:manage` POST=201。 | PASS |
| **建議：RLS** | 未加；目前 migration ACL＋definer＋HTTP RBAC 已覆蓋本 story，倉促 RLS 會影響共用 schema 其他 story，成本／回歸風險不合理。 | 有意不做，非遺漏 |

最新 runtime function ACL：`plugin_create/update/deactivate/create_token/revoke_token/validate_token/insert_delivery/resend_delivery` 只限 API 必要；`plugin_schedule_retry`、`plugin_claim_deliveries`、`plugin_complete_attempt`、舊 `plugin_mark_delivered`／`plugin_record_failure` 均不向 `lt_app` 開放，PUBLIC 全撤。

## 3. 回歸輸出

- `cargo fmt --all --check`：exit 0。
- `cargo clippy --workspace --all-targets -- -D warnings`：exit 0，0 warning（`...-clippy.txt`）。
- `cargo test --workspace`：**209 passed / 0 failed / 0 ignored（50 binaries）**（`...-new-workspace-test.txt`），即前次 baseline 206＋3 新測試；M00-US-007=17、M07 unit=4，其餘 binary 與 206 baseline 無下跌。
- `cargo test -p lt-plugins`：**4 passed / 0 failed**（`...-lt-plugins-tests.txt`）。
- 修正安全探針：**5/5**（`...-security-evidence.txt`）；M07 全部：**17/17**（`...-new-integration.txt`）。
- 前端：typecheck 0、oxlint 0 warning、**18/18**、production build 成功（`...-web-final.txt`）。
- OpenAPI：重新生成 `/tmp` diff **0**（`...-openapi-diff.txt` 空檔）；Redocly `Woohoo! Your API description is valid.`，0 error／0 warning。
- 真 GIA E2E：`signature_verified=true`、`action=verified`、API／raw DB `gia_status=valid`、錯簽名 401（`...-e2e-run.txt`）。
- 禁區：`docs/**`、`prototype/**`、`README.md`、`ENGINEERING.md`、根 compose、`.env.example`、`guides/**`、`pos-terminal/**`、`infra/**`、`.github/**` 全零差異；除本 story 自己 migration 外，既有 migration 逐位元組相同。
- 假綠掃描：`#[ignore]`／`assert!(true)`／`todo!`／`unimplemented!`／新增 `#[allow]` 全 0。

## 3. AC／DoD 回歸表

| 條目 | 回歸證據 | 判定 |
| --- | --- | --- |
| AC-1 註冊、訂閱、一次性 credential、簽名派送 | M07 17 tests；兩訂閱者各一次、未訂閱零、17 schema、DB 內部 HMAC | PASS |
| AC-2 非阻塞、retry、DLQ、resend | 4 attempts、test config 0.994/1.996/3.997s；生產 60/120/240s；event_id 保留、再敗回死信；POS 不阻塞 | PASS |
| AC-3 Scoped API／403／revoke | scope 外 403 零變更、`accounting:post` 明示先可寫、撤銷即 403、跨 org token validation 拒 | PASS |
| AC-4 零改核心示範 | GIA 目錄零 Rust、真 Node E2E＋Docker 過往 build 證據、本次再跑仍 valid | PASS |
| DoD-1 v1＋HMAC＋防重放 | 17 schema、±300s 邊界、錯簽名／舊 timestamp 拒 | PASS |
| DoD-2 queue／retry／log／resend | outbox、nonce claim/complete、逐 attempt wire log、單筆／批次重送 | PASS |
| DoD-3 scope／revoke／安全整合 | token hash、DB validation、plugins/secret/DML 權限收窄 | PASS |
| DoD-4 可跑插件＋Docker＋E2E | 真核心＋真 Node，非 mock | PASS |
| DoD-5 非 Rust 指南 | QUICKSTART 補生產配置、審計、secret 隔離與可重跑 E2E | PASS |

## 4. 其他 story 測試檔改動

只有上一輪已存在嘅 `crates/lt-api/tests/m00_us_003.rs` 一個 hunk：route 數 `16→18`，原因係 M07 新增兩條 custom-fields merge patch；原逐條權限集合斷言不變。本修正輪**沒有**再改其他 story 測試。

## 5. 風險、清理與未驗項

- HMAC secret 仍是可用密鑰 at rest（DB owner／備份可讀），但已不由 HTTP runtime `lt_app` 讀取；建議部署保護 DB／備份，後續可 KMS envelope encryption。
- `pgcrypto` 由 migration 明確裝喺 `public`；若已存在於其他 schema，會 `ALTER EXTENSION ... SET SCHEMA public`。fresh DB 兩情境均實測 `extension_schema=public`；`lt_plugins_definer` 已 drop，未來 migrate 會按需要重建。
- 兩次測試 harness 等待曾逾時（一次 600s、一次 180s）：原因均係測試持有 connection 令 `pool.close()` 等待，已 `drop(conn)` 修正並重跑綠；唔係產品 deadlock，冇隱瞞。
- 全量 `cargo test --workspace` 用 1/2；沒有超過 10 分鐘仍繼續等待嘅指令；沒有 `git add/commit/push/stash`、刪檔、根 compose。
- 未做真瀏覽器按壓型 UI E2E（本輪係 component render＋行為測試，唔冒充 browser）；未做 GitHub 遠端 CI（禁止 push）。

## 6. 本輪修改檔

- `crates/lt-plugins/migrations/0001_plugins_init.sql`
- `crates/lt-plugins/src/dispatcher.rs`
- `crates/lt-plugins/src/repository.rs`
- `crates/lt-api/src/bin/server.rs`
- `crates/lt-api/src/routes/plugins.rs`
- `crates/lt-api/tests/m00_us_007.rs`
- `web-admin/package.json`
- `web-admin/package-lock.json`
- `web-admin/src/pages/PluginsPage.tsx`
- `web-admin/src/pluginsPage.test.ts`
- `plugins/QUICKSTART.md`
- `reports/M00-US-007-delivery.md`（更正生產／test config＋secret 隔離）
- `reports/M00-US-007-review-fixes.md`（本檔）
- `reports/M00-US-007-fix-*`、`reports/M00-US-007-e2e-*`（實測輸出）
