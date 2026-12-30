# M00-US-007 — 第二輪收口交付

- Task：`task_8b52a8c7c618` / Dispatch：`ctx_bf4b82ff0a04`
- 結論：NEW-1…NEW-4 全部按要求完成；NEW-1 **只作部署限制披露，`docker/**` 零改動**，沒有冒充修復。

## 1. NEW-1 — blanket provisioning 只限文件披露

已在 `plugins/QUICKSTART.md` 與 `reports/M00-US-007-delivery.md` 明確寫明：

> `docker/runtime-role-grants.sql` 現時對全 schema 表 blanket grant；文件化 provisioning 跑完後，`lt_app` 仍可讀 `plugin_secrets`。呢點係未修限制，需另案 least-privilege 硬化。

migration 的 `plugin_secrets` ACL 保留，在非 blanket-grant 部署下有效。`docker/**` byte diff 為零。

## 2. NEW-2 — pgcrypto fresh DB／other-schema

Migration diff：

```diff
-create extension if not exists pgcrypto;
+do $$
+begin
+  if not exists(select 1 from pg_extension where extname='pgcrypto') then
+    execute 'create extension pgcrypto schema public';
+  elsif not exists(select 1 from pg_extension
+    where extname='pgcrypto' and extnamespace='public'::regnamespace) then
+    execute 'alter extension pgcrypto set schema public';
+  end if;
+end;
+$$;
```

測試：`m07_fix_new2_fresh_database_and_other_schema_extension_are_supported`。

測試自己 `CREATE DATABASE`，不是沿用 `lemon` 現有 extension：

- fresh A：開始前 `pg_extension count=0`，migration 後 `extension_schema=public`。
- fresh B：先 `ALTER EXTENSION pgcrypto SET SCHEMA ext_elsewhere`，migration 將佢移回 `public`。

實際輸出（`reports/M00-US-007-new2-green.txt`）：

```text
M07_NEW2 fresh_database=lt_m07_fresh_a14921bf… schema=lt_fresh_a preexisting_elsewhere=false extension_schema=public
M07_NEW2 fresh_database=lt_m07_fresh_a14921bf… schema=lt_fresh_b preexisting_elsewhere=true extension_schema=public
test result: ok. 1 passed; 0 failed
```

失敗測試留下嘅兩個 fresh DB 已 drop；誤建於 lemon 的 `lt_fresh_a` 亦已清理；最後 `remaining_fresh_databases=0`。

## 3. NEW-3 — 報告更新前後對照

| 位置 | 更新前 | 更新後 |
| --- | --- | --- |
| `delivery.md` 全量數字 | 201 passed | **209 passed**（`new-workspace-test.txt`） |
| `review-fixes.md` 全量數字 | 206 passed | **209 passed**（206＋3） |
| M00-US-007 binary | 14 tests | **17 tests** |
| M07 integration | 14/14 | **17/17**（`new-integration.txt`） |
| 前端 | 18/18 | **18/18**（不變，已重跑） |
| ACL | 舊六個函式全部 runtime executable | `plugin_schedule_retry`／claim／complete／舊自報函式 denied；只保留 API 必要函式，PUBLIC 全撤 |
| secret | 只寫 migration 分表 | 加寫 **blanket provisioning 下仍可讀，未修** |
| pgcrypto | 只寫 cluster dependency | 寫明 public schema＋other-schema relocation＋fresh DB 證據 |
| primitives | claim/complete/org derivation | 保持並核對為 `plugin_claim_deliveries`／`plugin_complete_attempt`／`plugin_event_organization` |

## 4. NEW-4 — `plugin_schedule_retry`

選擇：**移除 `lt_app` EXECUTE**。理由：正常 retry 已由 `plugin_complete_attempt` 按 bounded backoff 排程，提前到期只係測試／運維原語，不需要暴露給 HTTP runtime，較加 org filter 更符合 least privilege。

`reports/M00-US-007-new4-green.txt`：

```text
M07_NEW4 has_function_privilege_lt_app=false
runtime_error=error returned from database: permission denied for function plugin_schedule_retry
delivered=1
test result: ok. 1 passed; 0 failed
```

即 runtime 直叫被拒，受控身份提前到期後正路第二次 HTTP 成功。

## 5. 建議項

- **權限自動化已加**：`m07_permission_plugin_read_is_read_only_and_manage_can_write`。
  - `plugin:read`：GET plugins/events/deliveries 全 200；POST plugin、PUT plugin、POST token、DELETE plugin 全 **403 `AUTH_SCOPE_DENIED`**。
  - `plugin:manage`：POST plugin **201**。
  - 輸出：`M07_PERMISSION plugin:read GET=200 writes=403 AUTH_SCOPE_DENIED; plugin:manage POST=201`。
- **RLS 未加**：現有 migration ACL＋definer＋HTTP RBAC 已覆蓋本 story；在共享 schema 倉促加 RLS 會影響其他 story，成本與回歸風險不合理，屬有意不做而非遺漏。

## 6. 全部驗證

- `cargo fmt --all --check`：exit 0。
- `cargo clippy --workspace --all-targets -- -D warnings`：exit 0。
- `cargo test --workspace`：**209 passed / 0 failed / 0 ignored（50 binaries）**，baseline 206 無下跌；M00-US-007=17。
- `cargo test -p lt-plugins`：**4 passed**。
- 前端：typecheck 0、oxlint 0 warning、**18/18**、build 成功。
- OpenAPI：`gen-openapi` 重生成 diff **0**；Redocly valid，0 error／0 warning。
- 真 GIA E2E：`signature_verified=true`、API／raw DB `gia_status=valid`、錯簽名 401（`reports/M00-US-007-new-e2e-run.txt`）。
- 禁區：`docs/**`、`prototype/**`、`README.md`、`ENGINEERING.md`、根 compose、`.env.example`、`guides/**`、`pos-terminal/**`、`infra/**`、`.github/**`、**`docker/**`** 全零差異；既有 migration 逐位元組相同。
- 清理：`lt_plugins_definer` 已 drop（`remaining_plugin_definer_roles=0`）；fresh DB=0。
- 未做 GitHub 遠端 CI（禁止 push）及真瀏覽器按壓型 UI E2E；本輪 component tests 不冒充 browser。

## 7. 本輪修改檔

- `crates/lt-plugins/migrations/0001_plugins_init.sql`
- `crates/lt-api/tests/m00_us_007.rs`
- `plugins/QUICKSTART.md`
- `reports/M00-US-007-delivery.md`
- `reports/M00-US-007-review-fixes.md`
- `reports/M00-US-007-second-round.md`（本檔）
- `reports/M00-US-007-new-*`、`reports/M00-US-007-permission-first-run.txt`、`reports/M00-US-007-e2e-*`（實測證據）
