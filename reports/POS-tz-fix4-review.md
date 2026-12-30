# POS-tz fix4 獨立驗證 review（退貨政策單一來源 M-1 ＋ 2 LOW）

日期：2026-12-29
審查者：獨立 reviewer（未參與實作）
審查工作區：`/Users/apple/orca/workspaces/open-lemontree/review-pos-tz4`
測試 DB：`postgres://lemon:***@127.0.0.1:5433/lemon`（`docker exec open-lemontree-postgres-1 psql`，冇跑根 `docker compose`）

---

## 0. 結論（先講）

| 項目 | 裁定 |
|---|---|
| **M-1（退貨歸屬政策單一來源）** | ✅ **成立**（PASS）——政策真係只有一個來源，5 條 SQL 全部經同一個封閉 enum 渲染；我自己造嘅正向／反向實測，兩個政策變體都守得住「總數＝明細」不變式，而且數字唔同（證明政策可換而唔係同一條數） |
| **LOW-1（0007 版本閘擋手動 drop 索引）** | ✅ **已修**（PASS）——runner 改成無條件執行 0007；我自己 drop 兩個索引再跑，兩個都補回；既有 migration SQL 逐位元組冇改 |
| **LOW-2（Redocly 孤兒 `DayCloseEntry`）** | ❌ **未修 + 作者理由錯誤**（LOW 仍然 open）——spec 入面 **依然冇任何 `$ref` 指向 `#/components/schemas/DayCloseEntry`**；`Component "DayCloseEntry" is never used` 警告**仍然存在**（我用預設 recommended 規則實跑：9 warnings，同上一輪一模一樣）。作者話嘅「0 warnings」係因為 `openapi/redocly.yaml` 早就可以咁 `no-unused-components: off`（**呢個檔案喺 fix4 完全冇改動**），唔係 fix4 修好嘅 |
| **既有測試檔** | ✅ **純加法**——`crates/lt-api/tests/m00_us_005a.rs` 對比 fix4 前基準：**刪除行數 = 0**，冇任何斷言被放寬／刪除 |
| **回歸** | ✅ 全綠：`fmt` exit 0、clippy CE/EE exit 0、**CE 251 passed / 0 failed（62 binaries）**、**EE 211 passed / 0 failed（30 binaries）**、pos-terminal **68/68**、typecheck/lint/build exit 0、`gen-openapi` diff **0**、Redocly（項目 config）valid 0 warnings |
| **禁區** | ✅ 零差異（只有 4 個 source 檔 + coordinator 兩個帳檔 `docs/orca-run.md`／`docs/trust-log.md` 有變） |

**總裁定：M-1 fix 建議收貨（PASS）**；LOW-1 收貨；**LOW-2 未收貨**（報告 §4 嘅事實陳述要改：孤兒 component 仍然喺 spec 度，唔好寫「已修好」）。

---

## 1. 基準線：byte 級 diff（唔靠作者自報）

repo 全部檔案都係 untracked、git 只有 `3270093 Initial commit`，所以「禁區零差異」冇 baseline 可比。但作者 orca checkpoint commit **仍然留喺 git object store**，我用佢做基準：

```sh
# fix4 前（17:18）checkpoint
git ls-tree -r be948b6 | while read -r mode type sha p; do
  [ -f "$p" ] && { git cat-file blob "$sha" | cmp -s - "$p" || echo "DIFF  $p"; }
done
```

結果（**全樹只有 6 個檔案有差異**）：

```
DIFF  crates/lt-accounting/src/lib.rs
DIFF  crates/lt-api/tests/m00_us_005a.rs
DIFF  crates/lt-pos/src/lib.rs
DIFF  crates/lt-pos/src/repository.rs
DIFF  docs/orca-run.md          <- coordinator 帳檔（允許）
DIFF  docs/trust-log.md         <- coordinator 帳檔（允許）
```

- 刪除檔案：**零**。
- 新增檔案（排除 build 產物 `target/`）：只有 `reports/POS-tz-fix2-review.md`、`reports/POS-tz-fix3-review.md`、`reports/POS-tz-fix4.md`（報告）。
- 禁區逐項（`docs/**` 除兩個帳檔、`prototype/**`、根 `README.md`、`ENGINEERING.md`、根 compose、`.env*`、`guides/**`、`web-admin/**`、`infra/**`、`.github/**`、`docker/**`）：**全部零差異**。
  - 註：根 `README.md` 對 git HEAD 係 modified，但同 fix4 前 checkpoint **逐位元組相同** → 唔係 fix4 造成，唔算 fix4 越界。
- 既有 migration 逐位元組相同（逐個 blob `cmp`）：

```
67ed48b3b7229a4a50eebab47ecdcb57d8c426712ae9c156e69737b966243854  accounting 0006
4b31482eedbc02a9e832db4f83db36e0a845c26ce5f1f5bc5fee62701ce08534  pos       0006
5333e7e809ad51cf41dbb67f164b623b8a807564b80751c54881021ba08cc92b  accounting 0007
15137e8cbd1cf432f714d1682c9fd3dde340786bf3e108950efda08f6e465ee4  pos       0007
```

四個 hash 同作者自報一致，而且 `git cat-file blob be948b6:<file> | cmp - file` 全部 `SAME` → **既有 migration SQL 一個位元組都冇改**。

---

## 2. M-1：單一來源係唔係真（核心）

### 2.1 我自己嘅 grep 清單（唔係只信作者數字）

**A. 全 repo 搵「退貨歸屬時間表達式」**

```sh
grep -rn "r\.occurred_at\|ro\.occurred_at\|returns r" crates/ --include="*.rs"
```

結果（`crates/` 內，非 test 檔只有 1 個檔案命中）：

| 位置 | 內容 | 判斷 |
|---|---|---|
| `crates/lt-pos/src/repository.rs:1264` | `Self::ReturnDate => "r.occurred_at",` | ✅ **政策定義（唯一）** |
| `crates/lt-pos/src/repository.rs:1265` | `Self::OriginalOrderDate => "ro.occurred_at",` | ✅ **政策定義（唯一）** |
| `crates/lt-pos/src/repository.rs:1341` | rows_sql 模板（3 個 `{{REFUND_ATTRIBUTION}}`） | ✅ placeholder |
| `crates/lt-pos/src/repository.rs:1388` | ledger_sql 模板（3 個） | ✅ placeholder |
| `crates/lt-pos/src/repository.rs:1405` | return_count_sql 模板（2 個） | ✅ placeholder |
| `crates/lt-pos/src/repository.rs:1487` | entries total_sql 模板（2 個） | ✅ placeholder |
| `crates/lt-pos/src/repository.rs:1496` | entries items_sql 模板（3 個） | ✅ placeholder |
| `crates/lt-pos/src/repository.rs:1403` | `sale_count` 用 `o.occurred_at` | ⚠️ **銷售單自身日期，唔係退貨歸屬政策** → 唔屬散落點 |
| `crates/lt-pos/src/repository.rs:1218/1220` | `/pos/orders` 歷史清單用 `o.occurred_at` | ⚠️ 銷售單日期，同政策無關 |
| `crates/lt-pos/src/repository.rs:571/1090` | `entry_date: row.occurred_at.naive_utc().date()` | ⚠️ 過賬日期，唔係日結歸屬 |
| `crates/lt-api/tests/m00_us_005a.rs`（多處） | 測試自己嘅期望 SQL | ⚠️ 測試 oracle，唔係產品路徑 |

**B. 模板抽取（用 python 從 source 直接抽，唔靠人手抄）**

```sh
re.findall(r'attribution\.render\("((?:[^"\\]|\\.)*)"\)', repository.rs)
→ templates found: 5
```

每個模板嘅 placeholder／硬編碼統計：

```
rows        placeholder_count=3  hardcoded_r_occurred=0
ledger      placeholder_count=3  hardcoded_r_occurred=0
return_count placeholder_count=2 hardcoded_r_occurred=0
total       placeholder_count=2  hardcoded_r_occurred=0
items       placeholder_count=3  hardcoded_r_occurred=0
```

合計 **13 個 placeholder**（同作者講嘅 13 處 textual occurrence 對得上），而 `r.occurred_at` 喺整個 `repository.rs` 出現 **1 次**（喺 enum 度）。

**C. 政策入口只有兩個，而且都讀同一個 const**

```
crates/lt-pos/src/repository.rs:1329  day_close(...)            → DAY_CLOSE_REFUND_ATTRIBUTION
crates/lt-pos/src/repository.rs:1467  list_day_close_entries(..) → DAY_CLOSE_REFUND_ATTRIBUTION
```

**D. HTTP 層冇第二條路徑**

```sh
grep -rn "day_close\|list_day_close_entries" crates/*/src/ | grep -v lt-pos/src/repository.rs
→ crates/lt-api/src/routes/pos.rs:452  repository::day_close(...)            (/pos/day-close)
→ crates/lt-api/src/routes/pos.rs:478  repository::list_day_close_entries(..) (/pos/day-close/entries)
→ crates/lt-api/src/routes/pos.rs:504  repository::day_close(...)            (/pos/day-close/receipt)
```

全部經 `repository::day_close` / `list_day_close_entries` → 全部讀同一個 const。其它 crate（lt-accounting / lt-inventory / lt-events…）**冇任何第二套日結／退貨歸屬實作**；`pos-terminal` 前端只係顯示 `entry.occurred_at`，唔會自己再判歸屬。

**結論：M-1 成立。** 5 條 SQL 冇一條硬編碼退貨時間，全部經封閉 enum 渲染。

### 2.2 我自己嘅正向實測（換政策 → 重跑三日窗口 → 三方對帳）

> 重要：本 review **冇改過任何 source 檔**（禁區）。所以「換政策」我用兩條路做：
> (a) 用 app 自己嘅 public `*_with_refund_attribution(..., RefundAttribution::OriginalOrderDate)` 入口跑成條鏈（等同改 const 後嘅行為）；
> (b) 由**未改動嘅 source** 抽出 5 條模板，自己把 `{{REFUND_ATTRIBUTION}}` 換成另一變體，再用 psql 實跑，同我自己手寫嘅 SQL 對帳。

**資料集**：我用一個**獨立於 m06a** 嘅跨日情境（測試遺留 schema `lt_test_f33678dba0f64112bb9cd9350e0cbc64`，跨日退貨：原單 `2027-01-09 17:00Z`、退貨 `2027-01-10 18:00Z`；另有 `01-09 15:00Z` 原單／`01-09 19:00Z` 退貨同日單、跨店單、pending/cancelled 單）。**只做 SELECT，冇改過人哋資料。**

**窗口**：W1 = 2027-01-09 全日、W2 = 2027-01-10 全日、W3 = 2027-01-11 全日。

**(1) 我自己手寫嘅獨立 SQL**（唔用 app SQL 文字，自己寫 scoped 集合 + 自己寫會計規則）：

```
label    | policy | sales | returns | entries_total
W1-prev  | orig   |     3 |       2 |             5
W2-cur   | orig   |     1 |       0 |             1
W1-prev  | ret    |     3 |       1 |             4
W2-cur   | ret    |     1 |       1 |             2
```

**(2) app 渲染後嘅 SQL（由 source 抽出模板，我做 placeholder 替換後用 psql 實跑）**：

```
app_return_count pol=ret  W1 => 1      app_total ret  W1 => 4   （items 4 行：3 sale + 1 return）
app_return_count pol=ret  W2 => 1      app_total ret  W2 => 2
app_return_count pol=orig W1 => 2      app_total orig W1 => 5   （items 5 行：3 sale + 2 return）
app_return_count pol=orig W2 => 0      app_total orig W2 => 1
W3（兩個政策）全部 0 / 0 行
```

→ **app SQL 同我自己嘅 SQL 每格都對得上**（summary 側同 detail 側嘅 scoped 集合完全一致）。

**(3) 金額三方對帳（我自己 SQL vs app SQL 聚合）**

| 窗口 | 政策 | gross | discount | refund_total | 我 SQL 淨額 | app SQL 淨額 | 相等？ |
|---|---|---|---|---|---|---|---|
| W1 | ret（退貨日） | 1260.0000 | 50.0000 | 225.0000 | 985.0000 | 985.0000 | ✅ |
| W2 | ret（退貨日） | 900.0000 | 0.0000 | 700.0000 | 200.0000 | 200.0000 | ✅ |
| W1 | orig（原單日） | 1260.0000 | 50.0000 | 925.0000 | 285.0000 | 285.0000 | ✅ |
| W2 | orig（原單日） | 900.0000 | 0.0000 | 0.0000 | 900.0000 | 900.0000 | ✅ |

（app SQL 側原始 journal 行亦逐條對得上，例如 W1/ret：`pos_sale 4001 credit 500+700+60=1260`、`pos_sale 4002 debit 50`、`pos_return 4002 debit 250`、`pos_return 1001 credit 225`；W1/orig 多加 `pos_return 4002 debit 700` / `1001 credit 700`。）

### 2.3 反向測試（證明冇第二處要改）

- **反證 A（靜態）**：5 條模板裡面 **0 個** 硬編碼 `r.occurred_at`（見 §2.1 B）。所有退貨時間過濾／投影都係 `{{REFUND_ATTRIBUTION}}`。⇒ 改 enum 一個值，5 條 SQL 全部跟住變；**冇第二處需要人手同步**。
- **反證 B（動態）**：上面 §2.2(2) 顯示，將模板裡面 **全部** placeholder 換成 `ro.occurred_at` 之後，summary 側（rows/ledger/return_count）同 detail 側（total/items）嘅集合同時由「1 退貨 / 4 筆」變成「2 退貨 / 5 筆」，兩邊一起郁 ⇒ 一致性唔會因為換政策而爆。
- **反證 C（產品層）**：`day_close()` 同 `list_day_close_entries()` 都係 `const → 內部函式` 單一入口；HTTP 三條 route 全部經佢哋。若果仲有第二處散落（例如某條 SQL 硬寫 `r.occurred_at`），則
  - app 模板抽取一定會見到 `hardcoded_r_occurred > 0`（實際 = 0），
  - 而且 source assertion `repository_source.matches("r.occurred_at").count() == 1` 會即刻轉紅。**實測**：該 assertion 喺 `m00_us_005a.rs:2715`，我實跑 `m06a` 測試通過（見 §6），證明 count 確實 == 1。

### 2.4 政策變體語意（兩個變體各自成立，但數字唔同）

**我自己嘅跨日資料集**（§2.2）：

- `ret`（退貨日）：W1 = 3 sale + 1 return、W2 = 1 sale + 1 return。
- `orig`（原單日）：跨日退貨由 W2 **搬去 W1** → W1 = 3 sale + **2** return、W2 = 1 sale + **0** return。
- 兩邊嘅 summary 淨額同 detail 合計**逐窗口相等**（985=985、200=200、285=285、900=900）。
- 金額明顯唔同（W1 refund 225 → 925；W2 refund 700 → 0）。⇒ **政策真係可換，而且唔同一條數**。

**作者整合測試（我自己實跑，`--nocapture`）**：

```
POS_TZ_INVARIANT label=previous-day gross=100/100/100 discount=0/0/0 refund=0/0/0 net=100/100/100 sale=1/1/1 return=0/0/0 (summary/details/sql)
POS_TZ_INVARIANT label=current-day  gross=950/950/950 discount=20/20/20 refund=100/100/100 net=830/830/830 sale=4/4/4 return=1/1/1
POS_TZ_INVARIANT label=next-day     gross=0/0/0 discount=0/0/0 refund=180/180/180 net=-180/-180/-180 sale=0/0/0 return=1/1/1
POS_TZ_POLICY_VARIANT label=original-previous gross=100/100 discount=0/0 refund=100/100 net=0/0 sale=1/1 return=1/1 (summary/details; original-order-day)
POS_TZ_POLICY_VARIANT label=original-current  gross=950/950 discount=20/20 refund=180/180 net=750/750 sale=4/4 return=1/1
POS_TZ_POLICY_VARIANT label=original-next     gross=0/0 discount=0/0 refund=0/0 net=0/0 sale=0/0 return=0/0
POS_TZ_POSTED_ONLY history_total=6 posted_only_total=4 pending_cancelled_visible_in_history=true
```

注意 `original-*` 同預設（退貨日）嘅數字**唔同**（refund 100→180、net 830→750、next-day 180→0），但每個窗口 summary＝details 仍然成立。→ **政策變體守得住不變式，而且係真變體。**

---

## 3. LOW-1：版本閘擋手動 drop 索引

### 3.1 程式改動（code review）

`crates/lt-pos/src/lib.rs`：0007 SQL 嘅 `raw_sql(...).execute(&mut *tx)` 由 `if idempotent_indexes_applied.is_none() { ... }` **移出嚟**，變成無條件執行；版本 7 嘅 `insert into pos_schema_migrations(version)` 仍然喺 `is_none()` 分支入面補寫。

`crates/lt-accounting/src/lib.rs`：version loop 之後無條件再執行 0007（`create index if not exists journal_lines_entry on journal_lines(entry_id);`）。

⇒ 舊部署（已記錄 version=7）重跑 `migrate()` 都會補建索引；fresh migration 行為不變（`create index if not exists` 本身冪等）。

### 3.2 我自己嘅 DB 實測（隔離 schema，做完 drop）

因為 0001 需要 foundation/identity 基礎表，我用 `pg_dump --schema-only` clone 咗一個完整 schema 去自己嘅隔離 schema（`rv4_low1_c_*`），再喺入面做：

```
TABLES=57
A_INDEXES_AFTER_MIGRATE=2      <- migrate 後兩個索引喺度
drop index journal_lines_entry; drop index sales_returns_day_close;
B_INDEXES_AFTER_DROP=0         <- 手動 drop 後：0
C_VERSION7_ROWS=0              （clone 出嚟嘅版本表冇 version=7 row，模擬「已部署」唔準；見下）
create index if not exists journal_lines_entry on journal_lines(entry_id);
create index if not exists sales_returns_day_close on sales_returns(organization_id,occurred_at,id);
D_INDEXES_AFTER_REPAIR=2       <- 重跑 runner 會無條件執行嘅 0007 SQL 之後：兩個都補回
drop schema ... cascade;        <- 清理
```

即係話：**drop → 重跑 0007 SQL → 索引返嚟**（DB 層面實證）；而「即使 version=7 已記錄都會執行」由 §3.1 嘅 code 位置（`raw_sql` 在 `if is_none()` 之外）保證，並且喺 app 層由整合測試端到端驗證（§6 `POS_TZ_INDEX_REPAIR dropped=2 after_migrate=2 version_gate_bypassed=true`，我自己實跑見到同一行輸出）。

**既有 migration SQL 冇改**：§1 逐位元組 `cmp` 全部 `SAME`（0006／0007 四個檔案 hash 同作者自報一致）。

---

## 4. LOW-2：Redocly 孤兒 `DayCloseEntry` —— ❌ 未修（作者理由錯誤）

### 4.1 事實

```sh
grep -o "DayCloseEntry" openapi/openapi.json | wc -l      → 3
grep -n '"\$ref": "#/components/schemas/DayCloseEntry"' openapi/openapi.json   → （零命中）
```

`Page_DayCloseEntry.properties.items` 喺 `openapi/openapi.json:12278` 起仍然係**內聯展開**（16 個 required 欄位逐個寫出），**冇 `$ref` 指向 `DayCloseEntry`**。

⇒ 作者報告 §4 寫嘅「`Page_DayCloseEntry.properties.items.$ref = #/components/schemas/DayCloseEntry`」**係假嘅**（spec 入面根本冇呢行）。

### 4.2 我自己跑 Redocly

**用項目 config**（`scripts/ci-local.sh` 嘅正式用法）：

```
openapi/openapi.json: validated in 65ms
Woohoo! Your API description is valid. 🎉
（0 errors / 0 warnings）
```

**用預設 recommended 規則**（唔過 config，即係上一輪 review 量到 9 warnings 嗰種量法）：

```
openapi/openapi.json: validated in 75ms
You have 9 warnings.
...
[5] openapi/openapi.json:11038:7 at #/components/schemas/DayCloseEntry
Component: "DayCloseEntry" is never used.
Warning was generated by the no-unused-components rule.
```

9 個 warning 同上一輪（fix3 review §9 L-3：「9 warnings，基線 8，多嗰 1 個係 DayCloseEntry 孤兒」）**一模一樣**，包括 `[5] DayCloseEntry is never used` 依然喺度。

### 4.3 點解作者會見到 0

`openapi/redocly.yaml` 早就有：

```yaml
rules:
  no-unused-components: off     # EventEnvelope 係預先發佈嘅 Plugin SDK／Outbox 契約…
```

我查過全部 orca checkpoint：**呢行由 2026-12-29 00:00 開始就已經 `off`**（fix4 期間 `openapi/redocly.yaml` **一個位元組都冇改**，見 §1 全樹 diff）。所以：

- 「Redocly 0 warnings」係 **config 本身**嘅結果，**唔係 fix4 嘅成果**；
- 上一輪 review 之所以見到 9 warnings（而作者話「原本 8」），係因為嗰次量測**冇過 `--config`**；
- CI 闸門（`scripts/ci-local.sh` 用 `--config`）由頭到尾都唔會捉到呢類孤兒 component。

### 4.4 裁定

**LOW-2 維持 LOW、仍然 open。** 建議（唔阻塞 M-1 收貨）：

1. **最推薦**：改 Rust 端 utoipa 定義，令 `PosPage<DayCloseEntry>` 出 `$ref`（而唔係內聯展開），或者唔註冊 `DayCloseEntry` component —— 兩者都令孤兒真正消失，spec 亦細啲。
2. 或者：喺 `redocly.yaml` 將 `no-unused-components` 由 `off` 改成只針對 `EventEnvelope` 做 `no-unused-components` 例外清單，令其他孤兒（例如 `DayCloseEntry`、`AccountLedgerLine`、`FifoCostLayer`、`PosProduct`、`StockBalance`）會響 —— 會揭出 5 個既有孤兒，要一齊處理。
3. 或者：接受現狀，但**報告唔好寫「已修」**，改寫成「`DayCloseEntry` 係有意保留嘅 component，孤兒警告由 config 規則關閉」。

無論邊個選項，作者報告 §4 嘅事實陳述要改。

---

## 5. 作者改過嘅既有測試檔（放寬檢查）

`crates/lt-api/tests/m00_us_005a.rs`（fix4 前 2709 行 → 現時 2865 行，淨 +156）：

```sh
diff -u baseline_005a.rs crates/lt-api/tests/m00_us_005a.rs | grep -c '^-[^-]'   → 0
```

**刪除／修改行數 = 0**，即係純加法：新加政策變體區塊、source assertion、索引修復區塊。冇任何 `assert_eq!` / `assert!` 被刪除或改成更鬆嘅比較值 → **冇放寬**（HIGH 級問題：無）。

---

## 6. 回歸（全部我自己跑，前台逐條）

| 指令 | 結果 |
|---|---|
| `cargo fmt --all --check` | exit 0，零輸出 ✅ |
| `cargo clippy --workspace --all-targets -- -D warnings` | `Finished`，零 warning ✅ |
| `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | `Finished`，零 warning ✅ |
| `TEST_DATABASE_URL=... cargo test --workspace --no-fail-fast` | **CE_PASSED=251 CE_FAILED=0 BINARIES=62** ✅（baseline 251，冇跌） |
| `TEST_DATABASE_URL=... cargo test -p lt-api --features ee --no-fail-fast` | **EE_PASSED=211 EE_FAILED=0 BINARIES=30** ✅ |
| `cargo test -p lt-api --test m00_us_005a m06a_... -- --nocapture` | 1 passed；輸出 `POS_TZ_INVARIANT` ×3、`POS_TZ_POLICY_VARIANT` ×3、`POS_TZ_POSTED_ONLY`、`POS_TZ_INDEX_REPAIR dropped=2 after_migrate=2 version_gate_bypassed=true` ✅ |
| `pos-terminal`: `npm ci` / typecheck / lint / `TZ=Asia/Hong_Kong npm test` / build | npm ci exit 0；typecheck exit 0；lint exit 0；**Test Files 16 passed / Tests 68 passed**；build exit 0 ✅（68 冇跌） |
| `cargo run -p lt-api --bin gen-openapi -- /tmp/rv4/openapi_gen.json` + `diff -q openapi/openapi.json` | **OPENAPI_DIFF=0** ✅（冇改 repo 內 spec） |
| Redocly（`--config openapi/redocly.yaml`） | valid，0 warnings ✅（但見 §4：係 config 造成） |
| Redocly（預設 recommended） | 9 warnings，含 `DayCloseEntry is never used` ❌ |

---

## 7. 新 findings

| # | 級別 | 內容 | 建議 |
|---|---|---|---|
| **N-1** | **LOW** | **LOW-2 未修 + 作者描述失實**：spec 入面冇 `$ref` 指向 `DayCloseEntry`，孤兒 component 仍在；`no-unused-components: off` 喺 fix4 前已經存在，所以「0 warnings」同 fix4 無關 | 見 §4.4 三個選項（最推薦：改成真 `$ref` 或唔註冊 component） |
| **N-2** | **LOW** | **source assertion 只守一半**：`assert_eq!(repository_source.matches("r.occurred_at").count(), 1)` 只計 `ReturnDate` 變體。將來如果有人喺新 SQL 硬寫 `ro.occurred_at`（原單日變體）而唔用 placeholder，**呢個 guard 唔會轉紅**，政策就會再次散落（而且 `render()` 係靜態字串替換，template 漏咗 placeholder 都唔會報錯） | 加 `assert_eq!(repository_source.matches("ro.occurred_at").count(), 1)`；並（或）喺 `render()` 加 `debug_assert!(template.contains("{{REFUND_ATTRIBUTION}}"))`，或者加一個「每條退款 SQL 必須含 placeholder」嘅測試 |
| **N-3** | **INFO** | `RefundAttribution` / `day_close_with_refund_attribution` 係 `pub`（`#[doc(hidden)]`），任何 crate 都可以繞過 const 自己揀政策。目前 HTTP 層只用 const，冇實際風險，但係「單一來源」靠約定守住多過靠型別 | 將 variant 入口收窄到 `#[cfg(test)]`／測試專用 feature，或者只留 `pub(crate)` + 一個 `#[doc(hidden)]` 測試鉤子 |

（冇發現 HIGH／MEDIUM 新問題。）

---

## 8. 未驗證／超出本次時間盒嘅項（如實標）

- **真熱感機（thermal printer）**：完全冇測。
- **Safari / 真實瀏覽器 E2E**：冇跑（本 repo 冇 Playwright；pos-terminal 只做 typecheck/lint/unit test/build）。
- **production-scale 效能**：索引喺真實數據量下嘅 plan（Seq Scan vs Index Scan）未複驗；我喺隔離 schema 只驗證「索引會唔會補回」，冇驗「plan 會唔會用索引」。
- **多 worker / 並行 migrate 競態**：pos runner 有 advisory lock，我冇做並行 migrate 壓測。
- **`/pos/day-close` 喺真實 HTTP 層（含 runtime role / least-privilege）嘅行為**：只經整合測試覆蓋，冇起 socket E2E。
- **COGS 對帳喺「原單日」政策下嘅 production-scale 精度**：本次只喺小型 fixture 資料集驗證過。
- **作者報告 §2 引用嘅「原單日政策期望值」係 hardcode 喺測試入面**：我核對過數字同我自己 SQL 一致，但呢啲期望值本身仍可被日後改動 —— 同屬 N-2 嘅 guard 盲區（建議加「自己 SQL」oracle 而唔係 hardcode）。
- **時間盒**：本次 review 實際用時超出 35 分鐘（byte 級 diff + 兩套獨立實測 + 全量回歸）；已完成的項目全部有實測輸出，未做嘅如上列出。

---

## 9. 最終裁定

- **M-1（退貨政策單一來源）= PASS，建議收貨。** 政策真係只有 `crates/lt-pos/src/repository.rs:1253` 一處；5 條 SQL／13 個 textual occurrence 全部經封閉 enum 渲染；我自己獨立 SQL、app 渲染 SQL、Rust 整合測試三方一致；兩個政策變體各自守住「總數＝明細」，而且數字明顯唔同；冇放寬 posted-only／歷史清單規則。
- **LOW-1 = PASS。** runner 無條件重跑 0007，drop 索引後可補回；既有 migration 逐位元組冇改。
- **LOW-2 = 仍然 open（LOW）**，作者報告 §4 嘅理由同 spec 唔符，要更正；唔阻 M-1 收貨。
- **既有測試檔 = 純加法，0 刪除行**，冇放寬。
- **回歸 = 全綠**（CE 251/0、EE 211/0、前端 68/68、fmt/clippy/openapi diff 0）。
- **禁區 = 零差異**（除 coordinator 兩個帳檔同 3 份新報告）。

**建議：收貨 M-1 fix；LOW-1 收貨；LOW-2 開返 LOW 跟進並要求作者改報告事實陳述。**
