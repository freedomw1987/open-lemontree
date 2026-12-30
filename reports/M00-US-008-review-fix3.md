# M00-US-008 · 第三輪修正交付（NEW-1／NEW-2／NEW-3＋M07 Audit）

## 結論

四項要求均已完成並實測：每次新增會計分錄都有同事務 Audit row；manual/opening/plugin 有非空白 memo、有效 org/actor 與冪等控制；README 不再作錯誤絕對陳述；診斷接入真 Webhook attempt 失敗率；M07 插件註冊與 token 建立／撤銷已寫 Audit。

最終全量：**CE 233/233、lt-api EE 190/190（baseline 188＋2 條新測試）、lt-enterprise EE 6/6**。M04 18、M05 27、M06 38、M07 18＋1＋4、M09 8＋4 全部綠。沒有修改 M07/M09 實作或測試，沒有改舊 migration，D-2 provisioning 與主工作區最終版本逐位元相同。

## 1. NEW-1：無單據分錄治理與強制審計

### 實作

- 新 migration：`crates/lt-accounting/migrations/0005_governed_posting_audit.sql`
  - `manual`／`opening`／`plugin` 的 `memo` 必須非空白。
  - 高階 `append_journal` 繼續驗 active actor 屬同一 org；低階原語驗非空白 idempotency key、同 org/key 唯一及 payload hash 一致。
  - `plugin` 繼續要求 source document ID；scoped `accounting:post` 合法路徑沒有封死。
- 新 migration：`crates/lt-enterprise/migrations/0002_posting_and_plugin_audit.sql`
  - Audit allowlist 加 `accounting.journal.posted`，entity=`journal_entry`。
  - `journal_entries` 新增 **deferred constraint trigger**，在 commit 前呼叫 definer-only `append_journal_post_audit(uuid)`。
  - Audit snapshot 包含 entry no、memo、source type/id、idempotency key、reversal link 與完整科目／金額／party lines。
  - 外層 POS／採購交易 rollback 時，分錄與 Audit 一齊 rollback；冪等 replay 沒有新 INSERT，因此不重複審計。
  - runtime 對 DB 內部 audit helper **無 EXECUTE**；外部 HMAC 通道仍保留原防線。
- M05 的合法 manual AR/AP 是既有核心路徑，所以最終**沒有**一刀切禁止 `1101`／`2001`；沿用 M05 party 類型與必填欄位，並強制上述治理及審計。初次嘗試全面拒絕後被 M05 回歸捉到，已按任務容許改為保留並披露 D-1，而非改壞既有正路。

### 新測試與實際輸出

測試：`crates/lt-api/tests/m00_us_008_review_fix3.rs`
- `m08_fix3_journal_governance_scoped_plugin_and_atomic_audit`
- `m08_fix3_plugin_lifecycle_audit_and_real_webhook_failure_rate`

TDD 紅證據：`reports/M00-US-008-review-fix3-tdd-red.log`（opening 空白 memo 曾回 201、插件 Audit 為空）。

最終真輸出（`reports/M00-US-008-review-fix3-targeted-green.log`）：

```text
M08_FIX3_BLANK_MEMO source=manual  HTTP=422 ... manual/opening/plugin journal requires an operator reason in memo
M08_FIX3_BLANK_MEMO source=opening HTTP=422 ... manual/opening/plugin journal requires an operator reason in memo
M08_FIX3_BLANK_MEMO source=plugin  HTTP=422 ... manual/opening/plugin journal requires an operator reason in memo

M08_FIX3_NO_DOCUMENT_1101_4001=POSTED_WITH_GOVERNANCE
entry_id=6059b3a5-910e-435a-8a30-db8aaba7e6b2
audit_actor=75c13ce6-814c-4c36-a6a0-3496c90300a2
audit_memo=undocumented AR with mandatory audit

M08_FIX3_SCOPED_PLUGIN_HTTP=201 Created
SQL entries/audit/unaudited=4/4/0
plugin_audit.entity_type=journal_entry
plugin_audit.memo=plugin invoice INV-FIX3
```

即「無外部單據的 1101/4001」在 memo＋actor＋idempotency＋party 齊備時可落帳，但**必有同 entity Audit row**；不是無痕落帳。 scoped plugin 201 與冪等 replay 均通過，replay 沒有增加分錄或 Audit。

對照 SQL：

```sql
select
  (select count(*) from journal_entries),
  (select count(*) from audit_logs where action='accounting.journal.posted'),
  (select count(*)
   from journal_entries e
   left join audit_logs a
     on a.action='accounting.journal.posted'
    and a.entity_type='journal_entry'
    and a.entity_id=e.id::text
   where a.id is null);
-- 4 | 4 | 0
```

## 2. NEW-2：README 誠實度

`crates/lt-enterprise/README.md` §7 已刪除「偽造單據與偽造分錄都無法落帳」的絕對句，改為逐類說明：

- POS／採購來源走單據受控函式。
- manual/opening/plugin 的 memo、org/actor、冪等及 Audit 要求。
- AR/AP 沿用 M05 party 規則，沒有假稱已加入審批模型。
- 明確寫出：**memo 與審計不等同真實外部單據證明**；若所有非單據來源都要審批／附件，需另擴會計模型。

§4 同步列出過帳與三類 M07 Audit；§5 改成真 Webhook 口徑；§1 分清「API Audit Hook 停寫」與「會計強制過帳審計仍保留」。

## 3. NEW-3：真 Webhook 失敗率

`GET /api/v1/enterprise/diagnostics` 現在查 `webhook_delivery_attempts`：

- 分母：`completed_at is not null` 的 attempts。
- 分子：已完成且非 2xx 或沒有 HTTP status 的 attempts。
- `failure_rate` 為六位小數字串；無已完成 attempts 時為 `null`，不假冒零失敗。
- `status` 回報完成與失敗筆數；outbox 說明不再寫「M07 未落地」。

實測先完成一次 HTTP 500，再完成一次 HTTP 200：

```text
webhook.failure_rate="0.500000"
webhook.status="已接入；2 次已完成嘗試，1 次失敗"
```

測試：`m08_fix3_plugin_lifecycle_audit_and_real_webhook_failure_rate`；證據同上 targeted log。

## 4. M07 插件生命週期 Audit

只改 `crates/lt-api/src/routes/plugins.rs` 接線，沒有改 `lt-plugins`：

- `plugins.plugin.registered` → entity=`plugin`，snapshot 只含公開 plugin metadata。
- `plugins.token.created` → entity=`plugin_token`，snapshot 不含明文 token。
- `plugins.token.revoked` → entity=`plugin_token`。
- 三類均使用現有 `crate::audit::event`＋EE HMAC AuditHook；DB 驗 plugin/token 與 org 歸屬。

實際 SQL 輸出：

```text
("plugins.plugin.registered", "plugin",      <plugin UUID>)
("plugins.token.created",     "plugin_token", <token UUID>)
("plugins.token.revoked",     "plugin_token", <token UUID>)
```

## 5. 正路與全量測試

### 指定正路

| Module | Binary 分佈 | 結果 |
|---|---|---|
| M04 | `m00_us_004` 18 | 18/18 |
| M05 | `m00_us_010` 14＋provisioning 2＋review fixes 10＋shell provisioning 1 | **27/27** |
| M06 | `m00_us_005a` 20＋review 18 | **38/38** |
| M07 | `m00_us_007` 18＋dispatcher startup 1＋`lt-plugins/m07_unit` 4 | **18＋1＋4，全綠** |
| M09 | `m00_us_011` 8＋review fixes 4 | **8＋4，全綠** |

### CE workspace — 233/233

`cargo test --workspace --no-fail-fast`；log：`reports/M00-US-008-review-fix3-workspace-ce.log`。

| Binary | Passed | Binary | Passed |
|---|---:|---|---:|
| accounting/domain | 3 | lt-api/api | 5 |
| d2_least_privilege | 1 | error_envelope | 3 |
| m00_us_001 / 002 / 003 | 8 / 9 / 12 | m00_us_004 | 18 |
| m00_us_005a / review | 20 / 18 | m00_us_006 / review fixes | 18 / 1 |
| m00_us_007 / dispatcher | 18 / 1 | m00_us_008_ce / hardening | 1 / 6 |
| m00_us_010 / provisioning / review / shell | 14 / 2 / 10 / 1 | m00_us_011 / review fixes | 8 / 4 |
| server_startup | 3 | catalog/csv_io | 3 |
| core/core | 6 | enterprise/enterprise | 3 |
| events/events | 4 | foundation unit/auth/config/setup | 2 / 4 / 8 / 8 |
| inventory unit | 2 | plugins/m07_unit | 4 |
| pos unit | 3 | purchasing unit | 2 |

其餘 binaries 為 0 tests，全部 0 failed。新 EE-only 測試在 CE binary 顯示 0 tests 屬正常 feature 隔離。

### lt-api EE — 190/190

`cargo test -p lt-api --features ee --no-fail-fast`；log：`reports/M00-US-008-review-fix3-ltapi-ee.log`。

| Binary | Passed | Binary | Passed |
|---|---:|---|---:|
| api / d2 / error_envelope | 5 / 1 / 3 | m00_us_001 / 002 / 003 | 8 / 9 / 12 |
| m00_us_004 | 18 | m00_us_005a / review | 20 / 18 |
| m00_us_006 / review fixes | 18 / 1 | m00_us_007 / dispatcher | 18 / 1 |
| m00_us_008 | 7 | m00_us_008_ce / hardening | 1 / 6 |
| **m00_us_008_review_fix3** | **2** | m00_us_010 / provisioning / review / shell | 14 / 2 / 10 / 1 |
| m00_us_011 / review fixes | 8 / 4 | server_startup | 3 |

全部 0 failed。`cargo test -p lt-enterprise --features ee` 另為 **6/6**（`reports/M00-US-008-review-fix3-enterprise-ee.log`）。

## 6. 靜態閘、前端與契約

| Gate | 結果 | 證據 |
|---|---|---|
| `cargo fmt --all --check` | PASS | `reports/M00-US-008-review-fix3-fmt.log` |
| CE `cargo clippy --workspace --all-targets -- -D warnings` | PASS | `reports/M00-US-008-review-fix3-clippy-ce.log` |
| EE `cargo clippy -p lt-api --all-targets --features ee -- -D warnings` | PASS | `reports/M00-US-008-review-fix3-clippy-ee.log` |
| Frontend `npm ci` | PASS | `reports/M00-US-008-review-fix3-frontend-npm-ci.log` |
| Frontend tests | **25/25** | `reports/M00-US-008-review-fix3-frontend-tests.log` |
| Frontend typecheck / lint / build | PASS | 對應 frontend logs |
| `gen-openapi` vs checked-in | **zero diff** | `reports/M00-US-008-review-fix3-openapi-diff.log` |
| Redocly | `Woohoo! ... valid` | `reports/M00-US-008-review-fix3-redocly.log` |

OpenAPI 只更新 diagnostics/features 描述；Frontend 同步移除 M07 未落地文字。

## 7. 禁區、migration、M07/M09

- 對 `/tmp/lt-base-us-008` 比較 `docs/**`、`prototype/**`、root `README.md`、`ENGINEERING.md`、root compose、`.env.example`、`guides/**`、`pos-terminal/**`、`infra/**`、`.github/**`：**0 diff**（`reports/M00-US-008-review-fix3-forbidden-baseline-diff.log`）。
- 舊 migration 對主工作區逐位元相同；只有兩個新檔：
  - `0005_governed_posting_audit.sql`
  - `0002_posting_and_plugin_audit.sql`
- `docker/runtime-role-grants.sql` 與 D-2 主工作區最終版本 **byte-identical**，本輪沒有自加 grant。
- `crates/lt-plugins/**`、`crates/lt-purchasing/**` 對主工作區 **0 diff**。
- 全量 CE/EE 最終採 sequential 重跑；早期並行全量曾造成全域 PostgreSQL role count 競態，沒有當作產品 bug 隱瞞，最終結果以 sequential logs 為準。

## 8. D-1 剩餘風險與選項（交 David 決策）

目前無外部單據的 manual/opening/plugin 仍可合法記 `1101`／`2001`（party 必填）或其他科目，並有 memo、actor、冪等及不可變 Audit；但「有 memo」不代表「有獨立審批或附件」。這是任務明確認可保留的模型邊界，不再隱藏。

1. **最推薦：保留現行治理，另立審批／附件模型工作項。** 增加 `approval_status`、reference document／attachment、审批人與時間，再按 source/account 規則強制。效果：M05/M06/M09/插件現有正路不受破壞，未來能補上獨立證明；代價是該新模型完成前仍有上述殘餘風險。
2. **下一個 breaking change 直接要求 AR/AP source_id＋approval。** 可較快收緊 manual/opening/plugin 的 1101/2001，但要同步改 M05 API 契約、既有 client 流程與測試資料；scoped plugin 需產生可驗證 reference，不能只用任意 UUID。
3. **全面禁止 manual/opening AR/AP。** 防偽最強，但會即時破壞已驗證的 M05 合法 AR/AP 核心功能；本輪已用回歸證明代價，不建議。
