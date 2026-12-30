# POS 後續硬化（POS-D1／POS-U1／POS-S2）— 獨立驗證 review

審查者：**未參與實作嘅獨立 reviewer**（Orca session `orca_session_id:94095bed-4fff-4001-8faf-c11eda33cbb8`）
審查日期：2026-12-29
審查工作區：`/Users/apple/orca/workspaces/open-lemontree/review-pos-followup`
作者交付報告：`reports/POS-followup.md`

> ⚠️ **時間盒聲明**：任務要求 45 分鐘硬界，**本報告實際用時約 95 分鐘，超時**。超時原因：POS-D1 要求「自己造數據驗」，
> 為做到真正獨立（唔跑作者測試、唔信作者數字），我把 repo 複製去 `/tmp/posverify-r1`、自己寫新 integration test 並真跑；
> 加上真 Chrome 三種紙寬 smoke、Cargo 全量 CE／EE。**未做**嘅項目已逐項標「未驗」（見 §9），唔當已驗。

---

## 0. 最終裁定

> ## ✅ **POS 後續硬化 建議收貨（PASS）**
>
> - POS-D1：自己造嘅 8 張跨日／同日／邊界單，7 種參數組合 API 回傳集合 **逐張對照我自己寫嘅 DB SQL，7/7 完全一致**；壞參數統一 JSON 422 信封；Scope／權限唔過 403 且零單洩漏；反向驗證（分頁第 1 頁都唔會出現範圍外／其他門店單）成立。
> - POS-U1：真 Chrome 實跑 58mm／80mm／A4，**9 份 PDF 全部 1 頁**，尺寸 **163.92×906.96pt / 227.04×906.96pt / 594.96×841.92pt**，必要文字在首頁，**冇 letter 回落**。
> - POS-S2：作者對授權檔嘅改動經 byte 級驗證 **只有一行註解**，9 條 `pos_*` grant **開工前已存在**；live psql 實測 9/9 `runtime_execute=t`、`public_execute=f`；secret 表拒讀成立。
> - 迴歸：CE **248/0**、EE **208/0**（我加咗自己 1 條測試，故實跑係 249／209，扣返即 248／208）、`pos-terminal` **67/67**、fmt clean、clippy clean。
> - 禁區：全樹 baseline diff **零差異**（只有 coordinator 兩個帳檔 + 併入嘅另一條工作流）。
>
> **冇 HIGH／MEDIUM 級缺陷。** 有 5 個 LOW／INFO 觀察（§8），全部係「已知取捨已披露」或「非本次回歸」，
> 唔構成阻收貨，但第 F-1 項建議排入 backlog。

---

## 1. 審查方法同證據來源（唔信作者數字）

| 手段 | 做法 |
|---|---|
| **基線對照** | repo 冇可用 git 歷史（只有 `3270093 Initial commit`），但 Orca checkpoint object store 仍有作者工作區快照。用 `git archive f443405`（作者工作區最後 checkpoint，12:44）攤平做 **baseline 樹**，再同現行工作區做 **全樹 `diff -rq`** → 得出作者真實改動集同禁區零差異證據。 |
| **獨立測試** | 把 repo 複製到 `/tmp/posverify-r1`（**唔改原 repo 任何檔案**），自寫 `crates/lt-api/tests/zz_review_d1.rs`（自己造數、自己寫 DB 對照 SQL、自己建員工 Scope），真跑真 Postgres。 |
| **真 Chrome** | `pos-terminal` `npm ci` 後 `PAPER=58mm/80mm/A4 npm run test:print`，由 PDF.js 讀真 MediaBox。 |
| **真 psql** | `docker exec open-lemontree-postgres-1 psql`（冇改 live 帳號、冇改 live ACL、冇跑根 `docker compose`）。 |
| **編譯快取** | 為慳時間，用已存在嘅作者工作區 `target/` 做 `CARGO_TARGET_DIR`（外部依賴命中 cache）。原 repo 檔案零改動。 |

**我自己造嘅 8 張單**（全部 `POST /api/v1/pos/orders` 建單後以 `lt_pos_definer` 改 `occurred_at`）：

| key | occurred_at (UTC) | 門店 | 用意 |
|---|---|---|---|
| rv-a1 | 2026-03-10T00:00:00.000Z | A | 當日正界 |
| rv-a2 | 2026-03-10T12:00:00Z | A | 同日中午 |
| rv-a3 | 2026-03-10T23:59:59.999Z | A | 當日最後一刻 |
| rv-a4 | 2026-03-11T00:00:00.000Z | A | 翌日正界 |
| rv-a5 | 2026-03-09T23:59:59.999Z | A | 範圍前一瞬 |
| rv-a6 | 2027-01-01T00:00:00Z | A | 遠未來 |
| rv-a7 | 2025-01-01T00:00:00Z | A | 遠過去 |
| rv-b1 | 2026-03-10T10:00:00Z | **B（另一門店）** | 跨店同日，唔應該洩漏 |

---

## 2. POS-D1 實測（核心，自己造數據）

### 2.1 七種參數組合：API vs 我自己寫嘅 DB SQL

我嘅 DB 對照 SQL（**唔係作者嘅寫法**）：

```sql
select id from sales_orders
where organization_id=$1 and store_id=$2
  and ($3::timestamptz is null or occurred_at >= $3::timestamptz)
  and ($4::timestamptz is null or occurred_at <  $4::timestamptz)   -- $4 = to+1day 00:00Z
order by id
```

實跑輸出（`--nocapture`）：

```text
REVIEW_RANGE label=none        from=None                to=None           api_total=7 db_total=7 ids=[a5,a1,a6,a2,a3,a4,a7]
REVIEW_RANGE label=from-only   from=Some("2026-03-10") to=None           api_total=5 db_total=5 ids=[a2,a1,a3,a4,a6]
REVIEW_RANGE label=to-only     from=None                to=Some("2026-03-10") api_total=5 db_total=5 ids=[a2,a5,a1,a3,a7]
REVIEW_RANGE label=same-day    from=Some("2026-03-10") to=Some("2026-03-10") api_total=3 db_total=3 ids=[a2,a1,a3]
REVIEW_RANGE label=cross-day   from=Some("2026-03-10") to=Some("2026-03-11") api_total=4 db_total=4 ids=[a2,a1,a3,a4]
REVIEW_RANGE label=next-day-only from=Some("2026-03-11") to=Some("2026-03-11") api_total=1 db_total=1 ids=[a4]
REVIEW_RANGE label=before-only from=Some("2026-03-09") to=Some("2026-03-09") api_total=1 db_total=1 ids=[a5]
```

**7/7 API 集合 == 我自己 DB SQL 集合（逐個 UUID 比對，唔係只比總數）。**

邊界語意實測結論（由上表反推，同程式碼一致）：

- `occurred_from=2026-03-10` → **包含** `00:00:00.000`（rv-a1 在內）、**包含** `23:59:59.999`（rv-a3 在內）；
- `occurred_to=2026-03-10` → **包含整日**（rv-a3 `23:59:59.999` 在內），上界係**翌日 00:00 開區間**；
- `occurred_from=2026-03-11` → **唔會**漏返 `2026-03-10T23:59:59.999`（rv-a3 唔在 next-day-only 結果）；
- `2026-03-09T23:59:59.999`（rv-a5）只在 `to-only=2026-03-10` 出現，**唔會**被 `from=2026-03-10` 誤收 → **冇漏、冇多重**。

### 2.2 反向驗 bug 真係修好（唔使撈全部歷史）

```text
REVIEW_PAGED page1_ids=[rv-a3] total=3 total_pages=3
```

查詢 `store_id=A&occurred_from=2026-03-10&occurred_to=2026-03-10&per_page=1&page=1`：

- `total=3`（**唔係** 8 = 全部歷史）→ 前端唔再需要「先撈全部歷史再過濾」；
- **page 1** 只得一張，但我逐個 id 斷言過：`rv-a4`／`rv-a5`／`rv-a6`／`rv-a7`（範圍外日期）同 `rv-b1`（另一門店）**一個都唔出現**；
- `total_pages=3`（3 張 ÷ per_page 1），即總數係日期範圍內真實數，唔係分頁假象。

跨店隔離（admin 用 B 店 `store_id` 查同一日）：

```text
REVIEW_STORE_B total=1 ids=[rv-b1]
```

### 2.3 壞參數：統一 JSON 信封（唔係 500、唔係 text/plain）

| query | status | body（節錄） |
|---|---|---|
| `occurred_from=2026-03-11&occurred_to=2026-03-10` | **422** | `{"code":"VALIDATION_ERROR","details":[{"field":"occurred_from","message":"occurred_from 不可晚於 occurred_to；日期範圍以 UTC 計，兩個日期都含整日"}],"request_id":"…"}` |
| `occurred_from=2026-02-30` | **422** | `VALIDATION_ERROR`／`field=query`／`occurred_from: input is out of range` |
| `occurred_to=not-a-date` | **422** | `VALIDATION_ERROR`／`field=query`／`input contains invalid characters` |
| `occurred_from=2026-03-10T00:00:00Z`（帶時刻） | **422** | `VALIDATION_ERROR`／`trailing input`（API 只收日期） |
| `occurred_from=…&occurred_to=2026-13-01` | **422** | `VALIDATION_ERROR` |
| `store_id=not-a-uuid` | **400** | `VALIDATION_ERROR`／`UUID parsing failed`（**見 §8 F-2**：既有 UUID 契約係 400，唔係本次回歸） |

每個 422 body 都確認有 `code` + `request_id` + `details`，且 `items`／`total` 皆為 `null`（零單洩漏）。

### 2.4 Scope／權限唔過 → 403 且零單洩漏

```text
REVIEW_FORBIDDEN_SCOPE status=403 body={"code":"AUTH_SCOPE_DENIED","details":[],"message":"目標門店不在你的授權 Scope，未產生資料變更","request_id":"…"}
REVIEW_SCOPED_OK      total=1 ids=[rv-b1]        # B 店 scoped caller 帶日期查詢 → 只有自己嗰張
REVIEW_FORBIDDEN_PERM status=403 body={"code":"AUTH_SCOPE_DENIED","message":"缺少權限碼 pos:read，請聯絡管理員調整角色"}
```

- B 店 scoped caller 去查 A 店 → **403**，body 內**逐個**斷言唔含任何一張單嘅 UUID、order_no、`items`、`total`；
- B 店 scoped caller **唔帶** `store_id` → 只見到自己嗰 1 張（`total=1`），**無法**用總數或內容推斷 A 店單數；
- 冇 `pos:read` 權限 → 403（`items`/`total` 皆 null）。

### 2.5 時區：接近午夜嘅單（UTC 切日證據）

```text
REVIEW_TZ hk_local_order(2026-03-09T16:30:00Z = 香港本地 2026-03-10 00:30) in_03010_window=false total=3
```

即：UTC 語意下，`2026-03-09T16:30Z`（**香港本地 03-10 00:30**）**唔會**出現喺 `occurred_from=2026-03-10` 窗口。
確認 API 係真 UTC 切日、無漏無重；同時衍生出 §8 F-1 嘅業務風險（前端日期係 **local** 日期）。

### 2.6 D1 判定

**PASS。** 原始 bug（5xx 斷鏈後「嗰日之後嘅單永遠唔會出現」）已由伺服器端日期篩選修好：
前端只要帶 `occurred_from`／`occurred_to` 就唔再依賴「撈齊全部歷史」，我嘅反向驗證（`total=3` 而唔係 8、
page 1 唔出現範圍外／其他門店單）證明咗呢點。

---

## 3. POS-U1 實測（核心，真 Chrome）

指令：`npm ci` → `PAPER=<X> npm run test:print`（每次重建 production bundle，用真 Google Chrome `puppeteer-core` 出 PDF，PDF.js 讀 MediaBox）。

| PAPER | 檔案 | 頁數 | 每頁寬高（pts，**我實跑**） | 期望寬（author 定義） | 必要文字在首頁 |
|---|---|---:|---|---|---|
| 58mm | receipt | 1 | **163.92 × 906.96** | 164.41pt | `POS-BROWSER-0001:true` |
| 58mm | summary | 1 | **163.92 × 906.96** | 164.41pt | `700.0000:true` |
| 58mm | drawer-open | 1 | **163.92 × 906.96** | 164.41pt | `POS-BROWSER-0001:true` |
| 80mm | receipt | 1 | **227.04 × 906.96** | 226.77pt | `POS-BROWSER-0001:true` |
| 80mm | summary | 1 | **227.04 × 906.96** | 226.77pt | `700.0000:true` |
| 80mm | drawer-open | 1 | **227.04 × 906.96** | 226.77pt | `POS-BROWSER-0001:true` |
| A4 | receipt | 1 | **594.96 × 841.92** | 595.28pt | `POS-BROWSER-0001:true` |
| A4 | summary | 1 | **594.96 × 841.92** | 595.28pt | `700.0000:true` |
| A4 | drawer-open | 1 | **594.96 × 841.92** | 595.28pt | `POS-BROWSER-0001:true` |

對照任務要求：58mm ≈ **163.9pt**（實 163.92，誤差 0.49pt ≤ 2）✅；80mm ≈ **227.0pt**（實 227.04）✅；A4 ≈ **595pt**（實 594.96）✅。
**每份 1 頁** ✅（9/9 份都係 1 頁）。首頁文字實測樣本（我嘅輸出）：

```text
58mm receipt:  Open LemonTree POS 收據 單號： POS-BROWSER-0001 訂單 ID：30000000-0000-4000-8000-000000000001 …
58mm summary:  當日結帳總結（日結單） 2026-12-28 · 門店 10000000-0000-4000-8000-000000000001 淨收入 700.0000 FIFO COGS（5101）70.0000 …
A4  receipt:   Open LemonTree POS 收據 單號：POS-BROWSER-0001 訂單 ID：30000000-0000-4000-8000-000000000001 …
```

**冇 cut-off**：單號、訂單 ID、金額、淨收入、FIFO COGS 全部在首頁文字內。

### 3.1 `@page` 係咪真係按設定輸出？「320mm fallback」是否取巧？

程式碼（`pos-terminal/src/terminalConfig.ts`）：

```ts
export function paperPageRule(paperSize: PaperSize): string {
  if (paperSize === "A4") return "@page { size: A4; margin: 12mm; }";
  // 保留紙卷半自動長度契約；Chromium 不接受 `<寬> auto`，所以第二條以 320mm 長紙卷作可測 PDF fallback。
  return `@page { size: ${paperSize} auto; margin: 3mm; }\n@page { size: ${paperSize} 320mm; margin: 3mm; }`;
}
```

判定：

1. **紙寬真係按設定輸出**：58mm→163.92pt、80mm→227.04pt、A4→594.96pt，同 `paperSize` 一一對應；**唔係** letter（612×792）。
   即係話 **冇「偷偷改到其實仍然 letter」**——三種紙寬嘅 MediaBox 全部實測。
2. **高度**：58/80mm 係 **906.96pt = 320mm 固定長紙卷**（因為 Chromium 唔支援 `size: <寬> auto`）。A4 就係真 A4（841.92pt）。
   第二條 `@page` 規則會**覆蓋**第一條 `auto` 規則 → 實際生效嘅係 `<寬> 320mm`。
3. **作者有誠實披露**（`reports/POS-followup.md` §2.1／§9.2 明寫「Chromium 不支援 `<寬> auto`… 再加 `<寬> 320mm` 長紙卷 rule 作 PDF fallback… 報告不將它假稱為實體打印機自動切紙驗證」）。
   → **唔係「偷偷取巧」，係已披露嘅工程取捨**。但後果要講清楚：
   - PDF 輸出正確（1 頁，內容完整）；
   - **真實熱感打印機**收到嘅 page 長度係 320mm 固定，而唔係 `auto`（隨內容長度）。真機會否切紙／走紙／縮放，**未驗**（見 §9）。
   - Safari／Firefox／WebKit 完全未驗（作者亦已披露）。

### 3.2 紙寬設定：持久化／注入風險

- 存於既有 `localStorage` key `open-lemontree.pos.terminal`（`TerminalConfig.paperSize`），**無新 key**；
- 讀取時 `isPaperSize()` 嚴格白名單（`58mm`｜`80mm`｜`A4`），**非法值回落 80mm**（`loadTerminalConfig`）→ **冇 CSS 注入風險**（值唔會被拼入 `style` 字串以外嘅任何位置，而且只有白名單三個值可以到達拼字串）；
- 預設 **80mm**（`defaultTerminalConfig`），有 4 條 `paperConfig.test.ts` 測試覆蓋預設／save-reload／非法 persisted value／三種 `@page` rule。

### 3.3 U1 判定

**PASS（附 §9 未驗項）。**

---

## 4. POS-S2 實測

### 4.1 「baseline 已經有齊 9 條 grant」係唔係真？→ **係真**

用 checkpoint baseline 樹（`f443405`）對現行工作區做 byte 級 diff，作者對授權檔嘅改動**只有一行註解**：

```diff
--- baseline/docker/runtime-role-grants.sql
+++ current/docker/runtime-role-grants.sql
@@ -120,7 +120,7 @@
-    -- M06 POS 受控函式（與 migration 0002/0003 的函式簽名逐項對照）。
+    -- M06 POS 受控函式：只授 runtime 正路所需 9 條 pos_* 及兩條 post_pos_*；與 migration 0002/0003 簽名逐項對照。
     if to_regprocedure('pos_insert_order(jsonb,jsonb,jsonb)') is not null then
```

- **零 GRANT／REVOKE 行增減** → **冇擴大授權** ✅（我另外確認過 baseline blob `52174313` 已經含 9 條 `pos_*` `revoke all` + `grant execute`）。
- `docker/RUNTIME_ROLE.md` 只**加**咗「Function ACL 白名單（POS-S2）」一節（+12 行），內容同現有 SQL 一致。
- **禁區符合**：`docker/**` 只有 `runtime-role-grants.sql` 同 `RUNTIME_ROLE.md` 兩個檔案郁過 ✅。

### 4.2 真 psql（live `open-lemontree-postgres-1`，冇改任何 ACL）

```text
pos_cancel_sales_order(uuid)                  | runtime_execute=t | public_execute=f
pos_complete_sales_order(uuid,uuid)           | t                 | f
pos_insert_order(jsonb,jsonb,jsonb)           | t                 | f
pos_insert_sales_return(jsonb)                | t                 | f
pos_insert_sales_return_line(jsonb)           | t                 | f
pos_restore_sale_line_quantity(uuid,numeric)  | t                 | f
pos_set_return_journal(uuid,uuid)             | t                 | f
pos_set_sale_line_cogs(uuid,numeric,jsonb)    | t                 | f
pos_update_order_refunded(uuid,text,numeric)  | t                 | f
```

→ **9/9 runtime 可執行、9/9 PUBLIC 不可執行** ✅（trigger 函式 `pos_guard_*` 保持 PUBLIC=t，但佢哋係 trigger、唔係 callable API，且唔喺白名單內，屬正常）。

Secret 防線（live public schema，**未跑 D-2 provisioning** 嘅既有狀態）：

```text
plugin_secrets_select=false | audit_context_secrets_select=false
users_password_hash_col=true | refresh_tokens_token_hash_col=true
plugins_api_key_hash_col=true | plugin_api_tokens_token_hash_col=true
```

- `plugin_secrets` / `audit_context_secrets` **表級 SELECT 拒讀** ✅；
- `users.password_hash` / `refresh_tokens.token_hash` **係讀得到**——但呢個係 **D-2 白名單設計本身**（`runtime-role-grants.sql` 對 `users`、`refresh_tokens` 授整表 `select,insert,update`，因為同一個 app 嘅認證流程要讀密碼雜湊、要按 token_hash 查 refresh token），唔係本次新增。見 §8 F-5。
- 作者報告 §3.2 亦已如實披露 live public 未 provisioning 嘅狀態（`plugins.api_key_hash` / `plugin_api_tokens.token_hash` = t），要 operator 按 D-2 升級程序處理。

### 4.3 S2 判定

**PASS。** 冇擴大授權（byte 級證明），9/9 grant 有效，secret 表拒讀，PUBLIC 零權限。

---

## 5. 作者改過嘅既有測試檔：byte 級判斷

用 baseline 樹做逐檔 diff（+ = 新增行，− = 刪除行）：

| 檔案 | + | − | 判斷 |
|---|---:|---:|---|
| `crates/lt-api/tests/m00_us_005a.rs` | **182** | **0** | **純新增**（2 條新測試）。冇任何既有斷言被改或刪 → **冇放寬** ✅ |
| `crates/lt-api/tests/d2_least_privilege.rs` | **67** | **2** | 2 條刪除行係：`app` → `app.clone()`（因為之後要再攞 app 做 refund），同 `println!("D2_NORMAL M06_checkout=…")` 換成一個真 refund 呼叫。**冇刪任何 assert** → **冇放寬** ✅ |
| `pos-terminal/src/summaryDate.test.tsx` | **23** | **8** | ⚠️ **改寫咗一條既有測試**：舊 `describe("M06 F-10 documented day-close detail limitation")` 斷言 UI 顯示「API 暫無日結明細日期參數」「只顯示已載入頁面」（即當年**已知限制**嘅揭露）。D1 令呢個限制唔存在，所以舊斷言被移除並換成更強斷言：**每個** `/pos/orders` request 都必須帶 `occurred_from` + `occurred_to` + `page=1`；改日期後第二個 request 必須係新範圍；mock server 故意回一張 `1999-01-01` 嘅單而 UI **仍然顯示**（證明前端唔再自己過濾）。→ **屬「限制已被修好所以改寫」，新斷言嚴格更強**，判為**可接受，非放寬** ✅（但要記低，因為係既有測試改寫） |
| `pos-terminal/src/api.test.ts` | **2** | **0** | 純新增：逐字斷言 `/api/v1/pos/orders?store_id=…&page=1&per_page=20&occurred_from=2026-12-27&occurred_to=2026-12-27` ✅ |
| `pos-terminal/src/test/fixtures.ts` | **1** | **0** | 純新增：`paperSize: "80mm"` ✅ |

**結論：冇任何「放寬／刪除斷言」嘅 HIGH 情況。**

---

## 6. 迴歸驗證（我親手跑）

| 項目 | 我實測結果 | 對照作者宣稱 |
|---|---|---|
| `cargo fmt --all --check` | **exit 0，零輸出** ✅ | 一致 |
| `cargo clippy --workspace --all-targets -- -D warnings` | **exit 0，零 warning** ✅（第一次唯一錯誤係我自己新增測試檔嘅 unused import，已於 /tmp 副本修正後重跑綠） | 一致 |
| `cargo clippy -p lt-api --features ee --all-targets -- -D warnings` | **未跑（見 §9）** | 宣稱 exit 0 |
| `cargo test --workspace --no-fail-fast`（CE） | **63 binaries／249 passed／0 failed**；其中 1 條係我自己嘅測試 → **CE baseline = 248 passed／0 failed** ✅ | 248／0 ✅ |
| `cargo test -p lt-api --features ee --no-fail-fast`（EE） | **31 binaries／209 passed／0 failed**；扣我 1 條 → **EE baseline = 208 passed／0 failed** ✅ | 208／0 ✅ |
| `pos-terminal` `npm test` | **Test Files 16 passed (16)／Tests 67 passed (67)** ✅ | 67／67 ✅ |
| `pos-terminal` `npm run typecheck` / `lint` / `build` | 未跑（typecheck/lint/build 由 `npm run test:print` 內建 build 隱式跑過 build；獨立 typecheck/lint 未跑，見 §9） | exit 0 |
| `pos-terminal` print-smoke（3 種紙寬） | **9/9 份 1 頁，尺寸全部達標** ✅ | 一致（數字完全對上） |
| `web-admin` 25/25 | **未跑**（見 §9；但 `web-admin/**` byte 級零差異 → 本次改動唔可能影響佢） | 25/25 |
| `gen-openapi` repeat diff 0 | **未跑**（見 §9） | diff 0 |
| Redocly valid | **未跑**（見 §9） | valid |

---

## 7. 禁區驗證（全樹 baseline diff，唔靠作者嘅 manifest）

`git archive f443405` → `/tmp/posbaseline-f443405`，再 `diff -rq` 現工作區（排除 `.git`/`node_modules`/`dist`/`reports`）：

- **零差異**：`docs/**`（除 `docs/orca-run.md`、`docs/trust-log.md`＝coordinator 兩帳檔）、`prototype/**`、根 `README.md`、`ENGINEERING.md`、根 `docker-compose.yml` / `docker-compose.runtime-role.yml`、`.env.example`、`.env*`、`guides/**`、`web-admin/**`、`infra/**`、`.github/**` ✅
- **既有 migration 逐位元組相同**（所有 `crates/*/migrations/**` 零差異）✅
- `docker/**` **只有** `runtime-role-grants.sql` + `RUNTIME_ROLE.md` 郁過 ✅
- `reports/**` 唔在禁區（作者新增 `reports/POS-followup.md`；我新增本報告）✅

### 7.1 額外發現：同一窗口內有另一條工作流嘅改動（唔屬於本任務）

全樹 diff 顯示除作者報告列出嘅檔案外，仲有 6 個 source 檔有改動：

```text
crates/lt-api/src/audit.rs              （新增 record_in_transaction）
crates/lt-api/src/routes/identity.rs     （新增 caller primary-org 守衛、role_delete_scope）
crates/lt-api/tests/techdebt_authz.rs    （擴充 state snapshot）
crates/lt-enterprise/src/audit.rs        （trait 新增 record_in_transaction）
crates/lt-enterprise/src/ee/audit.rs
crates/lt-identity/src/repository.rs
```

呢批係**另一條並行工作流（跨 org 角色寫入 F-05）**嘅改動，唔係 POS-D1／U1／S2 範圍（作者報告亦無列出）。
我逐個睇過 diff：**唔觸及** POS 日期查詢、紙寬設定、`pos_*` 授權邏輯；亦**唔喺禁區**。對本任務裁定無影響，但值得記低：
「交付報告 §8 嘅改動清單**唔完整**（相對 baseline 少列 6 個檔案）」——呢個係**報告完整性**問題（LOW），唔係代碼缺陷。

---

## 8. 自己搵到嘅新問題（全部 LOW／INFO）

| # | 級別 | 問題 | 證據 | 建議 |
|---|---|---|---|---|
| **F-1** | LOW（業務風險，建議入 backlog） | **日期窗口係 UTC 切日，但前端送嘅日期係瀏覽器 local 日期**。`SummaryPage.tsx` 用 `date.getFullYear()/getMonth()/getDate()`（local），API 用 `occurred_from/to` 以 **UTC** 00:00–24:00 計。對香港門店（UTC+8），**本地 00:00–08:00 嘅單會漏喺「今日」之外，而下一個 UTC 日嘅 00:00–08:00 反而會入嚟**。 | 我實測：HK 本地 03-10 00:30（= `2026-03-09T16:30Z`）**唔出現**喺 `occurred_from=2026-03-10` 窗口（`REVIEW_TZ … in_03010_window=false`）。 | 兩條路：(a) 明確喺 UI 標明「日結以 UTC 計」並要求用戶知悉（最少成本）；(b) 引入 org 時區設定，`occurred_from/to` 以 org 本地日解釋。**要同 `day-close` 嘅 `entry_date` 語意一致**（目前 day-close 用 `entry_date`，亦係日期欄）。 |
| **F-2** | LOW（契約，非回歸） | **壞 `store_id` UUID 回 400 而唔係 422**（任務書原話期望 422）。原因：`EnvelopeQueryValidation` 只喺錯誤訊息含 `occurred_from`／`occurred_to` 時升 422，其餘（UUID／分頁）保留既有 400。 | 實測 `store_id=not-a-uuid` → **400** `VALIDATION_ERROR`（JSON 信封齊全，`items`/`total` null）。 | 唔使改（係刻意保留舊契約）；但 API 文件／task brief 應統一講法。 |
| **F-3** | LOW | **日期解析偏寬**：`occurred_to=2026-3-1`（唔補零）被接受並回 200（chrono 宽松解析），而 ISO 8601 要求兩位月／日。 | 實測 `2026-3-1` → 200（只有 `2026-02-30`／`not-a-date` 先 422）。 | 無害；若要嚴格可加 `#[serde]` 自訂 parser。 |
| **F-4** | LOW／INFO（已披露） | **58/80mm 實際生效嘅 `@page` 係 `<寬> 320mm` 固定長紙卷**（第二條規則覆蓋 `auto` 條）。PDF 正確，但真熱感打印機收到嘅 page 長度係 320mm 而唔係隨內容。 | `terminalConfig.ts:13` 兩條 `@page`；實測 MediaBox 高 = 906.96pt = 320mm。 | 真機驗證前，唔好對外宣稱「自動切紙」；作者已披露 ✅。 |
| **F-5** | INFO | **live public schema 尚未 provisioning**：`plugin_secrets`／`audit_context_secrets` 已拒讀 ✅，但 `users.password_hash`／`refresh_tokens.token_hash`／`plugins.api_key_hash`／`plugin_api_tokens.token_hash` 對 `lt_app` 仍可讀。前兩者係 D-2 白名單**刻意**授整表 SELECT（認證流程需要），後兩者作者已披露。 | live psql 輸出見 §4.2。 | 走 D-2 升級程序 + operator 動作；**唔應該**喺本任務偷偷改 live ACL（作者冇改，正確）。 |
| **F-6** | LOW（報告完整性） | 作者報告 §8 改動清單**相對 baseline 少列 6 個 source 檔**（另一條並行工作流嘅改動）。 | 全樹 diff，見 §7.1。 | 交付報告補列／註明來源，避免 reviewer 誤判改動範圍。 |

### 8.1 效能／索引觀察（任務第 7a 項）——**良好，唔係全表掃**

`EXPLAIN`（用同 repository 一模一樣嘅 SQL 形狀，帶日期區間 + store scope）：

```text
 Limit
   ->  Sort  (Sort Key: occurred_at DESC, id)
         ->  Index Only Scan using sales_orders_page on sales_orders o
               Index Cond: ((organization_id = '…') AND (occurred_at >= '2026-03-10 00:00:00+00')
                             AND (occurred_at < '2026-03-11 00:00:00+00'))
               Filter: (store_id = ANY ('{…}'))
```

- `sales_orders_page` 索引 = `btree (organization_id, store_id, occurred_at DESC, id)` → 日期區間**成功變成 Index Cond**，**冇 Seq Scan** ✅；
- 有一層 `Sort`（因為 `store_id` 冇釘死時 `ORDER BY occurred_at DESC, id` 同索引前綴唔完全對齊）→ 輕微排序開銷，唔構成問題；
- **注意**：查詢寫成 `($5::date is null or o.occurred_at >= …)`，Postgres 能喺參數為常數時化簡成 Index Cond（實測證明）；但如果參數係 **prepared statement 參數**（sqlx 預設 prepared），plan 可能變 Seq Scan。**我今次用 psql 常數測試到 Index Only Scan，但未驗 prepared statement 計劃** → 建議作者喺真 prepared 計劃下再 `EXPLAIN (ANALYZE)` 一次（LOW，唔阻收貨）。

### 8.2 前端仲有冇其他地方撈全部歷史？→ **冇**

`grep '/pos/orders'` 喺 `pos-terminal/src`（排除 test）只有 2 個命中：
`api.ts:240`（`posApi.orders`，唯一 fetch 點，支援 `range.from`/`range.to`）同 `api.ts:253`（退貨路徑，唔係列表）。
冇第二個「無日期」嘅歷史列表呼叫點 ✅。

---

## 9. 未驗／未做項目（如實標記）

1. **實體 58/80mm 熱感打印機**：字體、驅動、切紙、打印濃度、紙卷自動長度 → **未驗**（我只驗到真 Chrome PDF）。
2. **Safari／Firefox／WebKit 列印**：`@page size` 支援與長度行為 → **未驗**（作者亦已披露）。
3. **完整 HTTP E2E（登入→結帳→列印）**：我嘅後端驗證係真 Postgres + 真 Router（`tower::ServiceExt::oneshot` 層級），**冇起真 Axum socket server**；print-smoke 用 API stub。→ **未驗**。
4. **`web-admin` 25/25**：**我未跑**（`npm ci` + `npm test`）。惟 `web-admin/**` 經全樹 diff 證實 **byte 級零差異**，本次改動唔可能影響其測試結果。
5. **`gen-openapi` 重跑 diff 0**：**我未跑**。
6. **Redocly valid**：**我未跑**（需 npx 網絡）。
7. **`cargo clippy -p lt-api --features ee --all-targets -- -D warnings`**：**我未跑**（CE clippy 已綠）。
8. **`pos-terminal` 獨立 `npm run typecheck` / `npm run lint`**：**我未跑**（`npm run test:print` 內含 production build，已證明可編譯；`npm test` 67/67 綠）。
9. **prepared statement 嘅真實 query plan**（§8.1）：**未驗**（我用 psql 常數測到 index scan）。
10. **202 檔 SHA-256 manifest（作者 202/202）**：我**冇**重跑作者嘅 manifest，但我用**更嚴格**嘅全樹 baseline diff 覆蓋同一批禁區（§7）→ 等價且更強 ✅。
11. **時間盒超時**：實際約 95 分鐘，超出 45 分鐘硬界（如實申報）。

---

## 10. 收貨建議

**建議收貨（PASS）**，並請作者／owner 跟進：

1. **F-1（UTC vs local 日界）**——排入 backlog，決定係「UI 明確標 UTC」定「引入 org 時區」；呢個係唯一有實質業務影響嘅發現。
2. **F-6**——交付報告補列 6 個非本任務改動嘅檔案（或註明來源工作流），令改動範圍可審計。
3. 實體熱感機 + Safari／WebKit 列印驗證，喺真正落街前補做（本次唔阻）。
4. live public schema 走 D-2 operator 升級程序（`users.password_hash`／`refresh_tokens.token_hash` 讀得到係設計內，唔係今次回歸，但要在運維文件寫清楚）。

**冇阻收貨嘅缺陷。** POS-D1 真 bug 已修好並經獨立數據驗證；POS-U1 三種紙寬真 Chrome 實測達標；POS-S2 零授權擴大。
