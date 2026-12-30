# TECH-402b A 部分過期行修正報告

日期：2026-12-29  
範圍：只修正 `reports/TECH-402b-review.md` §11.6 指定的 7 行；另新增本報告。沒有改程式、其他文件或部署檔。

## 1. 結果

**7/7 指定行已修正，link-check 0 broken。** 所有建議文字均與現行程式、migration 及實跑結果一致，沒有需要偏離 reviewer 建議的項目。仍然保留「repository 沒有官方企業行業插件」、SLA placeholder、SSO 未實作、Webhook 非同步、secret at rest 未做應用層加密，以及 D-2 舊 volume 必須重跑 provisioning 等限制；沒有把旗標可用寫成官方插件已供應。

修改位置：

- `guides/enterprise-support.md:55,69,88,89,91,100`（6 行）
- `guides/plugin-quickstart.md:373`（1 行）

## 2. 逐行對照表

| 指南位置 | 新文字重點 | 程式／migration 證據 | 判定 |
| --- | --- | --- | --- |
| `enterprise-support.md:55` | failure rate 按已完成 Webhook 嘗試計算；無完成嘗試才是 `null`；outbox `failed=null` 不當零 | `crates/lt-enterprise/README.md:80-81`；`crates/lt-api/src/routes/enterprise.rs:490-505` 以 `completed_at` 統計完成／失敗，`:500-501` 產生六位小數，`:519-525` 保留 outbox `failed: None` 與 webhook 結果 | PASS |
| `enterprise-support.md:69` | 仍無官方企業行業插件；`official_plugins.available=true`，`enabled` 由即時 License 決定 | `crates/lt-enterprise/README.md:25`；`crates/lt-api/src/routes/enterprise.rs:116-127`（`enabled` 來自 `is_feature_enabled`，`available: true`） | PASS |
| `enterprise-support.md:88` | 九類已接審計事件，包含會計過帳及插件註冊／Token 建立／撤銷 | `crates/lt-enterprise/README.md:55-67` 列明 9 類；`crates/lt-enterprise/migrations/0002_posting_and_plugin_audit.sql:26-30` allowlist 實數為 9；接線點 `crates/lt-api/src/routes/plugins.rs:88,213,278` | PASS |
| `enterprise-support.md:89` | `ops_diagnostics` 回報已完成嘗試 failure rate 及完成／失敗筆數 | `crates/lt-enterprise/README.md:24,81`；`crates/lt-api/src/routes/enterprise.rs:490-505` | PASS |
| `enterprise-support.md:91` | `official_plugins.available=true`，`enabled` 由即時 License 決定 | `crates/lt-enterprise/README.md:25`；`crates/lt-api/src/routes/enterprise.rs:121-124` | PASS |
| `enterprise-support.md:100` | features endpoint 同樣描述 `available=true`／License 控制 `enabled` | `crates/lt-api/src/routes/enterprise.rs:105-134`；同一路由實作 `:121-124` | PASS |
| `plugin-quickstart.md:373` | 已接入 Webhook failure rate；只計已完成嘗試，`null` 不是零失敗 | `crates/lt-enterprise/README.md:81`；`crates/lt-api/src/routes/enterprise.rs:490-505` | PASS |

## 3. 實跑證據

直接執行既有、已編譯的 EE test binary（沒有重新 build，沒有啟動根 `docker compose`）。首次直接執行時缺少 `TEST_DATABASE_URL`，測試在建立 fixture 前停止；其後由既有 `.env` 的 PostgreSQL 參數組合該環境變數再跑，以下兩項均 PASS。測試使用獨立 `lt_test_<uuid>` schema，teardown 會 drop schema。

### 3.1 Webhook 真失敗率＋插件生命週期審計

指令目標：`m00_us_008_review_fix3-87ee260464a6dff8 m08_fix3_plugin_lifecycle_audit_and_real_webhook_failure_rate --nocapture`

```text
M08_FIX3_PLUGIN_LIFECYCLE=[
  ("plugins.plugin.registered", "plugin", ...),
  ("plugins.token.created", "plugin_token", ...),
  ("plugins.token.revoked", "plugin_token", ...)
]
M08_FIX3_DIAGNOSTIC.webhook={
  "failure_rate":"0.500000",
  "status":"已接入；2 次已完成嘗試，1 次失敗"
}
M08_FIX3_DIAGNOSTIC.database.migration_versions.enterprise=2
test result: ok. 1 passed; 0 failed
```

這同時證明 `failure_rate` 不是常數或假零、三類插件生命週期審計真實落 DB，以及 `0002` migration 已套用。

### 3.2 Official Plugins 旗標

指令目標：`m00_us_008-02d916061a83b5fe m08_review_medium2_connect_info_is_authoritative_and_low1_official_plugins_not_enabled --nocapture`

```text
M08_MEDIUM2 source_ip=198.51.100.77; M07 official_plugins.enabled=true available=true
test result: ok. 1 passed; 0 failed; 0 ignored; 6 filtered out
```

`enabled=true` 是該測試使用含 `official_plugins` 的有效 License 所得；指南沒有寫成無 License 也 enabled。

### 3.3 Audit 類別機械計數

從 `0002_posting_and_plugin_audit.sql` 的 `if v_action not in (...)` allowlist 抽取字串：

```text
MIGRATION_AUDIT_ACTION_COUNT=9
1. auth.login
2. identity.role.updated
3. catalog.product.price_changed
4. inventory.stock_take.approved
5. pos.return.completed
6. accounting.journal.posted
7. plugins.plugin.registered
8. plugins.token.created
9. plugins.token.revoked
```

## 4. Diff 範圍驗證

以修改前複本執行 `diff -u`，完整輸出保存於 `/tmp/tech-402b-rows-fix/guides.diff`。機械逐行比對結果：

```text
enterprise-support: removed=6 added=6 total_lines=139
plugin-quickstart: removed=1 added=1 total_lines=373
```

diff 只有上述指定行，沒有插入或刪除其他行。實際 repo 寫入只有兩份指南及本報告；`docs/**`、`crates/**`、`README.md`、`plugins/**`、`docker/**` 等均零修改。沒有 `git add/commit/push/stash`，沒有刪檔。

## 5. Link-check

重跑 reviewer 的獨立檢查器 `python3 /tmp/lt-rev402b-links.py`：

```text
total markdown links found      : 54
relative path links checked   : 54
anchor references checked       : 5
BROKEN (path)                    : 0
BROKEN (anchor)                  : 0
BROKEN total                     : 0
--- NO BROKEN LINKS ---
```

完整輸出：`/tmp/tech-402b-rows-fix/link-check.txt`。

## 6. D-2 與其他限制保留核對

- `guides/plugin-quickstart.md:370` 仍明寫逐表／逐欄白名單、`plugin_secrets` 對 `lt_app` 零 table grant，以及舊 volume 必須重跑 provisioning。
- `guides/enterprise-support.md:56,127` 同樣保留禁止 `lt_app` 讀 `plugin_secrets` 與舊 volume 重跑要求。
- 對應程式：`docker/runtime-role-grants.sql:20-21` 先撤走舊 table／sequence ACL；`:90` 明確列出 `plugin_secrets` 零 table grant。
- 沒有新增「未驗證」能力；官方插件供應仍寫不存在，SSO OIDC／LDAP 仍寫未實作，SLA 仍全部是待填 placeholder。
