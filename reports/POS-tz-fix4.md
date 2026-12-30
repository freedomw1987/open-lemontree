# POS 日結退貨政策單一來源＋索引修復（POS-TZ fix4）

日期：2026-12-29  
工作區：`/Users/apple/orca/workspaces/open-lemontree/pos-tz`  
測試 DB：`TEST_DATABASE_URL=postgres://lemon:***@127.0.0.1:5433/lemon`（獨立 `lt_test_*` schema）

## 0. 結果

- M-1 已修：退貨歸屬由 5 條 SQL／13 個 textual occurrences 收成的 **1 個表達式定義**；政策開關是 `DAY_CLOSE_REFUND_ATTRIBUTION`。
- **政策單一位置：`crates/lt-pos/src/repository.rs:1253`**。
- 正向實測：同一批跨日數據改用原單日政策，總數及明細三日窗口仍全部逐欄一致；source assertion 證明 `r.occurred_at` 只剩 1 處。
- LOW-1 已修：0007 改為 runner 每次必執行的 idempotent repair，不受 version gate 阻擋；實測 drop 兩索引後重跑 migrate 全部補回。
- LOW-2 已按 **(a) 真正清走**：新增正式 `DayCloseEntryPage`，其 `items` 以 `$ref` 引用 `DayCloseEntry`；預設 Redocly 由 **9 warnings 降至 8**，repo config 則因既有 suppression 顯示 0 warning。
- CE **251/0**、EE **211/0**、前端 **68/68**；fmt、clippy、typecheck、lint、build、OpenAPI repeat diff、Redocly、禁區 hash 全通過。

## 1. M-1：政策單一來源

### 1.1 改動前實際位置

`rg -n "r\.occurred_at" crates/lt-pos/src/repository.rs` 顯示五條 SQL：

```text
1308: day-close Journal scoped_documents
1347: day-close Ledger scoped_documents
1357: return_count
1417: entries total
1427: entries items
```

共 13 個 textual occurrences（select＋各 filter）。任何一處漏改都會重建總數／明細矛盾。

### 1.2 改動後單一定義

`crates/lt-pos/src/repository.rs:1253`：

```rust
pub const DAY_CLOSE_REFUND_ATTRIBUTION: RefundAttribution = RefundAttribution::ReturnDate;
```

封閉 enum 只定義兩種合法政策：

```rust
Self::ReturnDate => "r.occurred_at",
Self::OriginalOrderDate => "ro.occurred_at",
```

所有 Journal／COGS／return count／entries total／entries items SQL 使用 `{{REFUND_ATTRIBUTION}}` placeholder，再由同一 `attribution.render(...)` 注入。`day_close()` 及 `list_day_close_entries()` 都只讀上述 const。

改動後實際 `rg`：

```text
1264:            Self::ReturnDate => "r.occurred_at",
```

整合測試直接 `include_str!("../../lt-pos/src/repository.rs")`，斷言：

```rust
repository_source.matches("r.occurred_at").count() == 1
```

因此「改一處、其他 SQL 唔跟」會直接令測試轉紅，不只靠人工搜尋。動態 SQL 僅替換封閉 enum 的兩個固定欄位表達式，沒有外部輸入，並以 `audited_dynamic` 明確審計，不是接受任意 SQL 字串。

## 2. 正向政策變體實測

測試：`m06a_pos_day_close_entries_are_self_consistent_across_returns_and_posted_only`。

除原有退貨日政策的三方對帳外，同一批 DB 改以 `RefundAttribution::OriginalOrderDate` 呼叫整條總數＋明細鏈，等同把單一 const 改成原單日。每個窗口逐欄比較：

- summary 四個金額 == entries 合計 == 原單日政策期望值；
- summary sale／return count == entries 合計 == 期望筆數。

實際輸出（summary／details）：

```text
POS_TZ_POLICY_VARIANT label=original-previous gross=100.0000/100.0000 discount=0.0000/0 refund=100.0000/100.0000 net=0.0000/0.0000 sale=1/1 return=1/1 (summary/details; original-order-day)
POS_TZ_POLICY_VARIANT label=original-current gross=950.0000/950.0000 discount=20.0000/20.0000 refund=180.0000/180.0000 net=750.0000/750.0000 sale=4/4 return=1/1 (summary/details; original-order-day)
POS_TZ_POLICY_VARIANT label=original-next gross=0.0000/0 discount=0.0000/0 refund=0.0000/0 net=0.0000/0 sale=0/0 return=0/0 (summary/details; original-order-day)
```

原有限制沒有放寬：原有退貨日政策仍為預設；日結只計已入帳；`/pos/orders` 預設歷史行為不變。原有測試仍輸出：

```text
POS_TZ_INVARIANT label=previous-day gross=100.0000/100.0000/100.0000 discount=0.0000/0/0 refund=0.0000/0/0 net=100.0000/100.0000/100.0000 sale=1/1/1 return=0/0/0
POS_TZ_INVARIANT label=current-day gross=950.0000/950.0000/950.0000 discount=20.0000/20.0000/20.0000 refund=100.0000/100.0000/100.0000 net=830.0000/830.0000/830.0000 sale=4/4/4 return=1/1/1
POS_TZ_INVARIANT label=next-day gross=0.0000/0/0 discount=0.0000/0/0 refund=180.0000/180.0000/180.0000 net=-180.0000/-180.0000/-180.0000 sale=0/0/0 return=1/1/1
POS_TZ_POSTED_ONLY history_total=6 posted_only_total=4 pending_cancelled_visible_in_history=true
```

## 3. LOW-1：drop 索引後重跑補建

### 3.1 修法

沒有修改既有 migration SQL：

- `lt-pos/src/lib.rs`：0007 SQL 改為每次 `migrate()` 必執行；版本記錄只用來補寫 version=7，不再阻止修復。
- `lt-accounting/src/lib.rs`：在版本 loop 後無條件再執行 0007 的 `create index if not exists`。

這保留正常 fresh migration，亦令已有 version=7 的部署可修復手動 drop。

### 3.2 實測

整合測試執行：

```text
drop index journal_lines_entry, sales_returns_day_close
pg_indexes count = 0
lt_accounting::migrate(...)
lt_pos::migrate(...)
pg_indexes count = 2
```

實際輸出：

```text
POS_TZ_INDEX_REPAIR dropped=2 after_migrate=2 version_gate_bypassed=true
```

0006／0007 SQL 均沒有改動；本次只改 runner。

## 4. LOW-2：事實更正＋真正 `$ref` 修正

### 4.1 更正前（本報告曾寫錯）

> `DayCloseEntry` 不是孤立契約……`Page_DayCloseEntry.properties.items.$ref = #/components/schemas/DayCloseEntry`……輸出 **0 errors／0 warnings**。

呢段有兩個事實錯誤：

1. `Page_DayCloseEntry.items` 實際係 **inline anonymous object**，根本冇 `$ref` 指向 `DayCloseEntry`；佢的確係孤兒 component。
2. repo config 顯示 0 warning 只係 `no-unused-components: off` 抑制；預設規則其實有 **9 warnings**。不能將 suppression 寫成已清走問題。

### 4.2 採用 (a)：只修今次新增 page，唔大改其他既有 wrapper

新增 `DayCloseEntryPage`，JSON response 形狀不變，但欄位用 `schema_with` 產生正式 reference：

```text
route response = { "$ref": "#/components/schemas/DayCloseEntryPage" }
DayCloseEntryPage.items.items = { "$ref": "#/components/schemas/DayCloseEntry" }
Page_DayCloseEntry 已不再生成
```

整合測試亦逐字斷言上述兩個 `$ref`，避免日後再次退回 inline orphan。冇刪除仍在使用的 schema，冇改其他 route。

### 4.3 兩種 Redocly 實跑（更正後）

**預設規則**：

```text
npx --yes @redocly/cli@2 lint openapi/openapi.json
openapi/openapi.json: validated in 70ms
Woohoo! Your API description is valid. 🎉
You have 8 warnings.
```

即由 9 → **8**：1 個 `no-server-example.com`、2 個 `operation-4xx-response`、5 個其他既有 unused components；`DayCloseEntry` warning 已消失。

**依 repo 既有 config**：

```text
npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json
openapi/openapi.json: validated in 66ms
Woohoo! Your API description is valid. 🎉
```

呢次係 **0 warning**，原因係既有 suppression，唔再當成問題本身已不存在的證據。設定檔冇改：

```text
grep -n "no-unused-components" openapi/redocly.yaml
19:  no-unused-components: off
SHA256 f3a9b1bc1dc96ddcd185e1294f5b7eb62e24f8ab1587e951e578107fe51e3628
mtime Dec 28 01:19:26 2026
```

## 5. TDD 紅綠

先加 source assertion 後、改實作前：

```text
TEST_DATABASE_URL=... cargo test -p lt-api --test m00_us_005a \
  m06a_pos_day_close_entries_are_self_consistent_across_returns_and_posted_only --no-fail-fast -- --nocapture

退款歸屬時間表達式散落；只准喺單一政策定義出現一次
left: 13
right: 1
test result: FAILED. 0 passed; 1 failed; 24 filtered out
```

實作後同一測試：

```text
POS_TZ_POLICY_VARIANT ... original-previous/current/next 全通過
POS_TZ_INDEX_REPAIR dropped=2 after_migrate=2 version_gate_bypassed=true
test result: ok. 1 passed; 0 failed; 24 filtered out
```

範圍回歸 `m00_us_005a`：**25 passed／0 failed**。

## 6. 全量驗證

所有 cargo／npm 指令逐條前台跑，沒有 background，沒有指令達 10 分鐘。

| 指令 | 實際結果 |
|---|---|
| `cargo fmt --all --check` | exit 0，零輸出 |
| `cargo clippy --workspace --all-targets -- -D warnings` | `Finished`，零 warning |
| `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | `Finished`，零 warning |
| `TEST_DATABASE_URL=... cargo test --workspace --no-fail-fast` | **CE_BINARIES=62 CE_PASSED=251 CE_FAILED=0 FAILED_MARKERS=0** |
| `TEST_DATABASE_URL=... cargo test -p lt-api --features ee --no-fail-fast` | **EE_BINARIES=30 EE_PASSED=211 EE_FAILED=0 FAILED_MARKERS=0** |
| `cd pos-terminal && npm ci` | added 171 packages，0 vulnerabilities |
| `npm run typecheck` | `tsc --noEmit` exit 0 |
| `npm run lint` | `oxlint` exit 0，零 warning |
| `TZ=Asia/Hong_Kong npm test` | **16 files／68 tests passed** |
| `npm run build` | 42 modules，`✓ built in 72ms` |

OpenAPI 連續重生：

```text
OPENAPI_REPEAT_DIFF_EXIT=0
0 /tmp/pos-tz-fix4-schema-openapi-repeat.diff
REDOCLY_CONFIG_CMP_EXIT=0
```

## 7. 禁區與既有 migration

```text
PROTECTED_CHECK_EXIT=0 PROTECTED_OK=204
```

指定禁區及既有 migration 零差異；0006 hash 保持：

```text
67ed48b3b7229a4a50eebab47ecdcb57d8c426712ae9c156e69737b966243854  accounting 0006
4b31482eedbc02a9e832db4f83db36e0a845c26ce5f1f5bc5fee62701ce08534  pos 0006
```

0007 SQL 亦沒有修改：

```text
5333e7e809ad51cf41dbb67f164b623b8a807564b80751c54881021ba08cc92b  accounting 0007
15137e8cbd1cf432f714d1682c9fd3dde340786bf3e108950efda08f6e465ee4  pos 0007
```

沒有 `git add/commit/push/stash`、刪檔、根 `docker compose` 或新增 `.env*`。本次實際 source 改動只有：

- `crates/lt-pos/src/repository.rs`
- `crates/lt-pos/src/models.rs`（新增正式 `DayCloseEntryPage`）
- `crates/lt-pos/src/lib.rs`
- `crates/lt-accounting/src/lib.rs`
- `crates/lt-api/src/openapi.rs`
- `crates/lt-api/src/routes/pos.rs`
- `crates/lt-api/tests/m00_us_005a.rs`

## 8. 殘留驗證

Production-scale index plan 仍需以真實數據量複驗；這次沒有把小型 fixture 的 Seq Scan 假稱已消失。後端以真 Postgres＋Router／repository integration tests 驗證，未另起 socket E2E。政策單一來源及兩種政策的 DB 一致性已由同一整合測試持續守護。
