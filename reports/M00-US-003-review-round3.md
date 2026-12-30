# M00-US-003 第三輪（最終驗證輪）獨立 Review — Gate 4 品質審核 ＋ Gate 4.5 需求對帳

日期：2026-12-28
Reviewer：獨立 reviewer（**未參與實作**；本輪唯一寫入檔案 = 本報告）
對象：`task_2bb040f635c2` / dispatch `ctx_590cbf59325f`（worktree：`review-us-003`）
前兩輪：`reports/M00-US-003-review.md`（round 1，FAIL）、`reports/M00-US-003-review-round2.md`（round 2，PASS）
作者報告：`reports/M00-US-003-final-remediation.md`

---

## 0. 結論摘要

**總判定：PASS — LOW-R7 真修好（產品碼層），AC-1…AC-4 ＋ DoD-1…DoD-5 全部仍然 PASS，無新契約違反。**

| 項目 | 判定 | 決定性證據（我自己跑） |
| --- | --- | --- |
| **LOW-R7** identity by-id 500 `text/plain` | ✅ **已修（產品碼層）** | 自起真 server 掃 **464 個「namespace × method × 認證狀態」組合：零 500、零非預期 `text/plain`**；`GET /api/v1/identity/{employees\|roles\|stores\|warehouses}/{uuid}` 無 token → **401** JSON 四欄信封、有 token → **405** JSON 四欄信封 |
| **LOW-R1** CI 接 `npm test` | ✅ **已修** | `.github/workflows/ci.yml` 對基線**只 +3 行**（新增一個 step），既有 npm ci／typecheck／lint step 語意一字未改；我本地 `npm test` → **4 pass / 0 fail** |
| **LOW-R2** Node 版本下限 | ✅ **已修** | `web-admin/package.json` 加 `"engines": {"node": ">=22.18.0"}`；我 `npm ci` → 45 packages／**0 vulnerabilities／零 EBADENGINE**（node v22.23.1） |
| **LOW-R3** `listPath` 測試覆蓋 | ✅ **已修** | `api.ts:264` 已 `export function listPath`；`api.test.ts` 新增 2 條**真斷言**（`assert.equal(query.get("status"), "all")` × 4 namespace ＋ `assert.equal(query.has("status"), false)`）；`npm test` 4 pass |
| **LOW-R4** 條碼 SQL 寫法統一 | ✅ **已修** | `PRODUCT_BY_BARCODE_SQL` 改用內嵌 org 子查詢（`repository.rs:19`）；我 psql `EXPLAIN (ANALYZE)` 10,001 筆 → **Index Scan using products_organization_barcode_key**（0.099 ms），只對 1 行 `organizations` 做 Seq Scan（InitPlan），**冇** `Seq Scan on products` |
| AC-1…AC-4 ／ DoD-1…DoD-5 | ✅ **全部仍然 PASS** | §6 |
| 禁區（docs／prototype／spikes／既有 migration／Cargo.*／README／ENGINEERING／docker-compose／.env） | ✅ **未被改動** | round2→round3 diff 全部逐檔核對（§5.4） |
| 假綠（新增 `#[allow(`／`#[ignore]`／`assert!(true)`） | ✅ **零** | §5.4 |
| 新發現問題 | ⚠️ **7 項 LOW-R8…R14**（無 MEDIUM／無 BLOCKER／無契約違反） | §5 |

---

## Gate 4 mandatory phrase（引用）

> **依 Gate 規範，Gate 4 (reviewer) 需要：checker 回傳「沒找到更多問題」**
> **- playwright-cli E2E 全綠（含截圖），並在對話貼出 checker subagent 原文回傳。**

- **本輪 checker（即本 reviewer）原文回傳**：見 §2.2「464 個組合：零 500、零非預期 text/plain」＋ §5「新發現問題」7 項 LOW（全部唔阻交付、亦唔違反 AC／DoD）。
- **playwright-cli E2E 豁免說明**：**本輪 delta 無 UI 改動**（前端改動只有 `api.ts` 加一個 `export` ＋ `api.test.ts` 加 2 條 URL 契約測試，唔涉任何 UI 行為、畫面或互動）；repo 亦無 E2E 基建（無 playwright 依賴／無 e2e spec）。依 `gates.md`「純後端／CLI／腳本任務可跳過 playwright-cli，但要在對話明示『無 UI 故不適用』及理由」→ **本輪無 UI 故不適用**。前端正確性以 `typecheck`／`lint`／`build`／`npm test` ＋ mutation 等價性推理覆蓋（§4.3）。
- **獨立性**：本人**未參與實作**，只讀 code、跑測試、起自己嘅 probe server／probe 庫。

## Gate 4.5 mandatory phrase（引用）

> **依 Gate 規範，Gate 4.5 (需求對帳) 需要：對帳表覆蓋全部 R-ID + 獨立 subagent 對帳原文 + 交付狀態與對帳結果一致，並在對話貼出對帳表與覆蓋率。**

- **對帳表覆蓋率：14/14 = 100%**（R1–R5 ＋ AC-1…AC-4 ＋ DoD-1…DoD-5 全部有判定同證據）→ §6。
- **獨立 subagent 對帳原文**：本報告 §6 即原文；對帳者 = 本 reviewer（未參與實作）。
- **交付狀態一致性**：全部 ✅ PASS → 交付可標「✅ 完成」。

---

## 1. 第 5 節驗證重跑（我自己嘅實際輸出）

### 1.1 `cargo fmt --all --check`（取 cargo 自己 exit code）

```
$ cargo fmt --all --check > /tmp/r3-fmt.log 2>&1; echo "FMT_EXIT=$?"
FMT_EXIT=0
```
（`/tmp/r3-fmt.log` 空 → 無任何格式差異）

### 1.2 `cargo clippy --workspace --all-targets -- -D warnings`（**由零重編**，非 cached）

```
$ CARGO_TARGET_DIR=/tmp/lt-clippy-r3 cargo clippy --workspace --all-targets -- -D warnings
   Compiling proc-macro2 v1.0.112
   ... （由 proc-macro2 起，全部 dependency 由零重編，共 200+ 個 crate）
    Checking lt-core v0.1.0
    Checking lt-foundation v0.1.0
    Checking lt-events v0.1.0
    Checking lt-enterprise v0.1.0
    Checking lt-catalog v0.1.0
    Checking lt-identity v0.1.0
    Checking lt-api v0.1.0
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 18.72s
CLIPPY_EXIT=0
$ grep -c "^warning\|^error" /tmp/r3-clippy.log
0
```
→ **0 error／0 warning**；獨立 target dir 654 MB，證明唔係 cached 結果。

### 1.3 `TEST_DATABASE_URL=... cargo test --workspace`（逐 binary）

```
$ export TEST_DATABASE_URL='postgres://lemon:<redacted>@127.0.0.1:5433/lemon'
$ cargo test --workspace -- --nocapture
```

| Binary | 結果 | 對照作者報告 |
| --- | --- | --- |
| `api` | **5 passed**；0 failed／0 ignored | ✅ 一致 |
| `error_envelope`（新） | **3 passed**；0 failed／0 ignored | ✅ 一致 |
| `m00_us_001` | **8 passed** | ✅ 一致 |
| `m00_us_002` | **9 passed** | ✅ 一致 |
| `m00_us_003` | **12 passed** | ✅ 一致 |
| `server_startup` | **3 passed** | ✅ 一致 |
| `core` | **6 passed** | ✅ 一致 |
| `enterprise` | **3 passed** | ✅ 一致 |
| `events` | **4 passed** | ✅ 一致 |
| `foundation auth` | **4 passed** | ✅ 一致 |
| `foundation config` | **8 passed** | ✅ 一致 |
| `foundation setup` | **8 passed** | ✅ 一致 |

```
CARGO_TEST_EXIT=0
grep -n "FAILED\|panicked\|ignored" | grep -v "0 ignored"  →  （無輸出）
```

### 1.4 前端

```
$ node --version            → v22.23.1
$ npm --version             → 10.9.8
$ npm config get engine-strict → false
$ npm ci
added 45 packages, and audited 52 packages in 908ms
11 packages are looking for funding
found 0 vulnerabilities
   （零 EBADENGINE 警告 —— node v22.23.1 滿足 engines >=22.18.0）

$ npm run typecheck   → TYPECHECK_EXIT=0
$ npm run lint        → LINT_EXIT=0
$ npm run build       → BUILD_EXIT=0   （✓ built in 72ms，dist/index.html 0.42 kB、index.css 16.41 kB、index.js 285.33 kB）
$ npm test            → NPMTEST_EXIT=0
  ok 1 - M03 catalog list URL sends status=all for products, clients and schemas
  ok 2 - M03 catalog list URL keeps active-by-default when status is omitted
  ok 3 - M02 identity list URL sends status=all for every namespace
  ok 4 - M02 identity list URL omits status when it is not provided
  # tests 4 / # pass 4 / # fail 0
```

### 1.5 Redocly

```
$ npx --yes @redocly/cli@latest lint openapi/openapi.json
openapi/openapi.json: validated in 35ms
Woohoo! Your API description is valid. 🎉
You have 4 warnings.
REDOCLY_EXIT=0
```
4 個 warning 全部係 `no-unused-components`（`EventEnvelope` 等 schema 未被引用）—— **基線既有**，同本輪改動無關（round-2→round-3 openapi diff 只加咗 405 區塊，見 §3.4）。

### 1.6 `gen-openapi` 重生成 diff

```
$ cargo run -q -p lt-api --bin gen-openapi
wrote openapi/openapi.json
GEN_EXIT=0
$ git show "refs/orca/checkpoints/6cf553c97fdd35a410474701/turn-cc5de5a0d66ff3f11c8d":openapi/openapi.json | cmp -s - openapi/openapi.json
CMP_EXIT=0     （重生成結果同 round-3 checkpoint 嘅 openapi.json byte-for-byte 一致）
```
（`gen-openapi` 係寫死相對路徑 `openapi/openapi.json`，會覆蓋 repo 檔；我比較確認**內容零變化**（byte-identical），只係 mtime 更新。）

### 1.7 假綠掃描

```
$ grep -rn "#\[allow(" crates web-admin/src
crates/lt-foundation/tests/common/mod.rs -> dead_code)]      （基線既有）
crates/lt-api/tests/common/mod.rs       -> dead_code)]      （基線既有）
$ grep -rn "#\[ignore" crates web-admin/src                → （無）
$ grep -rn "assert!(true)\|todo!(\|unimplemented!(" …        → （無）

$ git diff <round-2> <round-3> -- crates web-admin | grep "^+" | grep -i "allow(\|ignore\|assert!(true)"
  ✅ 零新增
```

---

## 2. LOW-R7 專項：係咪真修好（自起真 server，唔靠讀 code）

### 2.1 根因鏈覆核（讀碼）

作者指出嘅根因同我一輪嘅推斷一致，而且更準確：

1. `crates/lt-api/src/routes/mod.rs` 用 `utoipa_axum::routes!` **一次過混埋 collection 同 by-id path**，令 axum 對 `GET /api/v1/identity/employees/{id}` 誤入 list handler；改法係把每個 namespace 拆成「collection：list＋create」同「by-id：update＋delete」兩個 `routes!` 呼叫（`mod.rs:48-80`）。
2. `rbac_scope` 以前只認 method＋path 完全命中；未註冊 method 唔會載入 `AuthContext` → handler 層 `Extension<AuthContext>` extractor 抽唔到 → **panic 500**。改法：`middleware.rs:148-168` 新增 `path_matches`（共用比對邏輯）同 `is_protected_path`；`middleware.rs:187` 改成
   ```rust
   if registered.is_none() && extension_permission.is_none() && !protected_path {
       return next.run(request).await;
   }
   ```
   → 受保護 path 即使 method 未註冊，都會**先經過認證**（無 token → 401），有 token 就注入 `AuthContext`，之後由全域 405 fallback 接手。
3. `crates/lt-api/src/app.rs:27` 加 `.method_not_allowed_fallback(crate::routes::method_not_allowed)`；`routes/mod.rs:95-100` 嘅 handler 用新 `ErrorCode::MethodNotAllowed`（`lt-core/src/error.rs:34-35, :59-60, :81-82` → code `METHOD_NOT_ALLOWED` / HTTP **405**）。
4. `manage()` 唔再插 `Extension(RequiredPermission)`（`routes/mod.rs:83-87`）→ 消除「內層 extractor 依賴 extension」呢個 panic 來源。

**我核對過「移除 `manage()` 會唔會令 identity 權限失效」**：唔會。`middleware.rs:109-125` 嘅 17 條 identity registry 條目**全部**係 `IDENTITY`（＝`"identity:manage"`），同 round-2 內層 `manage()` 施加嘅權限碼**完全一致**；OpenAPI 端 17 條 identity operation 嘅 `x-permission` 亦全部仍然係 `identity:manage`（openapi.json 對 round-2 只多咗 405 區塊，`x-permission` 一個都冇變）。

### 2.2 我自己嘅 500／`text/plain` 全矩陣掃描（**重點**）

我自己起真 server（`127.0.0.1:8099`，DB = `lemon_probe_r3_20261228`，全新建立），用自己寫嘅 Python 掃描器打 **464 個組合**：

- **namespace**：auth（me／login／refresh）、meta、identity（employees／roles／stores／warehouses × collection／合法 uuid／壞 uuid ＋ permissions ＋ unknown-namespace）、catalog（products／clients／custom-fields × collection／合法 uuid／壞 uuid ＋ barcode ＋ unknown-namespace）、unknown（`/api/v1/nonexistent` 等）
- **method**：GET／POST／PUT／DELETE／PATCH／HEAD／OPTIONS（7 種）
- **認證狀態**：無 token ／ 有合法 admin token（2 種）

結果：

```
總探測數 = 464

=== 500 回應 ===
  ✅ 零 500

=== text/plain 回應（LOW-2 已知壞 UUID 400 除外）===
  ✅ 零 text/plain（除已知 LOW-2 壞 UUID 400）

=== LOW-R7 專項：GET /api/v1/identity/<ns>/{合法 uuid} ===
  employees    無 token -> 401 application/json code=UNAUTHORIZED envelope=['code','details','message','request_id']
  employees    有 token -> 405 application/json code=METHOD_NOT_ALLOWED envelope=['code','details','message','request_id']
  roles        無 token -> 401 application/json code=UNAUTHORIZED envelope=['code','details','message','request_id']
  roles        有 token -> 405 application/json code=METHOD_NOT_ALLOWED envelope=['code','details','message','request_id']
  stores       無 token -> 401 application/json code=UNAUTHORIZED envelope=['code','details','message','request_id']
  stores       有 token -> 405 application/json code=METHOD_NOT_ALLOWED envelope=['code','details','message','request_id']
  warehouses   無 token -> 401 application/json code=UNAUTHORIZED envelope=['code','details','message','request_id']
  warehouses   有 token -> 405 application/json code=METHOD_NOT_ALLOWED envelope=['code','details','message','request_id']
```

**狀態碼分佈（全部 464 個）**

```
DELETE  400:9   401:25  404:19  405:15
GET     200:17  400:4   401:31  404:18  405:17
HEAD    200:10  400:3   401:25  404:16  405:12
OPTIONS       401:25  404:12  405:29
PATCH         401:25  404:12  405:29
POST    200:2   201:4   401:25  403:1  404:12  405:18  409:1  422:12
PUT     400:9   401:25  404:12  405:15  422:7
```

→ **零 500**、**零非預期 `text/plain`**、四欄信封（`code`／`message`／`details`／`request_id`）齊全。

### 2.3 既有行為回歸抽查（同一次 server）

```
OK  GET    /api/v1/meta                           token=0 -> 401 (期望 401) code=UNAUTHORIZED
OK  GET    /api/v1/meta                           token=1 -> 200 (期望 200)
OK  GET    /api/v1/auth/me                        token=0 -> 401 (期望 401) code=UNAUTHORIZED
OK  GET    /api/v1/auth/me                        token=1 -> 200 (期望 200)
OK  GET    /api/v1/identity/employees             token=1 -> 200 (期望 200)
OK  GET    /api/v1/catalog/products               token=1 -> 200 (期望 200)
OK  GET    /api/v1/catalog/products/{uuid}        token=1 -> 404 (期望 404) code=NOT_FOUND
OK  GET    /api/v1/nonexistent                    token=0 -> 404 (期望 404) code=NOT_FOUND
viewer 建立商品 -> 403 code=AUTH_SCOPE_DENIED ；管理員 list 見唔到 R3-DENIED → False  （403 零資料變更 ✅）
建立商品 -> 201 ；重複 SKU -> 409 code=CATALOG_SKU_CONFLICT ；缺 price -> 422 code=VALIDATION_ERROR
```

### 2.4 LOW-2 既有行為**冇**被偷改

```
GET     /api/v1/catalog/products/not-a-uuid           -> 400 text/plain      （LOW-2 原樣保留）
PUT     /api/v1/catalog/products/not-a-uuid           -> 400 text/plain
DELETE  /api/v1/catalog/products/not-a-uuid           -> 400 text/plain
GET     /api/v1/identity/employees/not-a-uuid         -> 405 application/json code=METHOD_NOT_ALLOWED  ← 比 round-2 嘅 500 大幅改善
PUT     /api/v1/identity/employees/not-a-uuid         -> 400 text/plain
DELETE  /api/v1/identity/employees/not-a-uuid         -> 400 text/plain
```
→ LOW-2 範圍（**已註冊 operation** 嘅 Path rejection）行為**一字未改**；只係**未註冊 method** 嘅情況由 500 變成 405。兩者界線清晰，作者亦喺新測試 `error_envelope.rs:219-228` 鎖死呢個基線。

### 2.5 判定

**LOW-R7 ✅ 已修（產品碼層）**，而且修得比我建議嘅更完整：
- 唔係靠「註冊多一條 GET route」避開問題（咁樣會令 4 個 namespace 多 4 條 route 同 4 個 x-permission），而係**由路由註冊結構＋中介層＋全域 fallback 三層根治**。
- 選嘅語意（未認證 → 401、已認證 → 405、未知 path → 404）合理：**未認證時唔暴露「path 存在但 method 唔得」呢個額外資訊**；已認證先用 405 精確表達。
- 新增嘅 `crates/lt-api/tests/error_envelope.rs` 係**真斷言**（`assert_ne!(status, 500)`、`assert!(content_type.starts_with("application/json"))`、四欄信封逐個 `assert`），並且連 LOW-2 嘅基線都鎖住；我**唔係**只信作者三個測試（見 §2.2 我自己 464 個組合）。

---

## 3. 逐項判定：LOW-R7／LOW-R1／LOW-R2／LOW-R3／LOW-R4

### 3.1 LOW-R7 → ✅ 已修
見 §2。產品碼改動：`crates/lt-api/src/{app.rs:27, middleware.rs:148-168, :187, routes/mod.rs:48-100, routes/identity.rs:318, :384}`、`crates/lt-core/src/error.rs:34-35, :59-60, :81-82`。

### 3.2 LOW-R1（CI 接 `npm test`）→ ✅ 已修

```diff
--- a/.github/workflows/ci.yml
+++ b/.github/workflows/ci.yml
@@ -92,6 +92,9 @@ jobs:
       - name: lint
         run: npm run lint --if-present
         working-directory: web-admin
+      - name: test
+        run: npm run test --if-present
+        working-directory: web-admin
```
- **只新增 3 行、一個 step**；既有 `npm ci`／`typecheck`／`lint` step **語意一字未改**（我逐行 diff 過）。
- `node-version: "22"`、`cache: npm`、`cache-dependency-path` 全部未動。
- 本地實測 `npm run test --if-present` 等價嘅 `npm test` → 4 pass / 0 fail（§1.4）。

### 3.3 LOW-R2（Node 版本下限）→ ✅ 已修

```diff
+  "engines": {
+    "node": ">=22.18.0"
+  },
```
- 我環境 node v22.23.1 → `npm ci` **零 EBADENGINE**、45 packages、0 vulnerabilities。
- **engines 唔會令 CI 硬失敗**：我用 `/tmp` 副本把 engines 改成 `>=99.0.0` 實測 → `npm warn EBADENGINE`（warning）＋ **install 仍然成功、exit 0**（npm 預設 `engine-strict=false`，repo 內亦冇 `.npmrc`）。
- 真正會令 CI 紅嘅係 `npm run test` 本身（見 §4.1）。

### 3.4 LOW-R3（`listPath` 測試覆蓋）→ ✅ 已修

```diff
-function listPath(resource: string, params: ListParams): string {
+export function listPath(resource: string, params: ListParams): string {
```
新測試（`web-admin/src/api.test.ts:19-32`）：
```ts
test("M02 identity list URL sends status=all for every namespace", () => {
  for (const resource of ["employees", "roles", "stores", "warehouses"]) {
    const path = listPath(resource, { status: "all", page: 1, page_size: 10 });
    const query = new URL(path, "http://localhost").searchParams;
    assert.equal(query.get("status"), "all", `${resource} 必須送出 status=all`);
  }
});
test("M02 identity list URL omits status when it is not provided", () => {
  const path = listPath("employees", { page: 1, page_size: 10 });
  const query = new URL(path, "http://localhost").searchParams;
  assert.equal(query.has("status"), false);
});
```
→ **真斷言**（`assert.equal` / `assert.equal(..., false)`），4 個 namespace 全覆蓋，唔係 for-show。`npm test` → 4 pass。

### 3.5 LOW-R4（條碼 SQL 寫法統一）→ ✅ 已修，且**冇**削弱 MEDIUM-1

```diff
-pub const PRODUCT_BY_BARCODE_SQL: &str = "… where organization_id = $1 and barcode = $2";
+pub const PRODUCT_BY_BARCODE_SQL: &str = "… where organization_id = (select id from organizations order by created_at limit 1) and barcode = $1";
```

**我自己嘅 psql `EXPLAIN (ANALYZE, COSTS OFF)`（10,001 筆 products）**

```
=== A. 第三輪實際 SQL（內嵌 org 子查詢）===
 Index Scan using products_organization_barcode_key on products (actual time=0.063..0.064 rows=1 loops=1)
   Index Cond: ((organization_id = $0) AND (barcode = 'BULK00009999'::text))
   InitPlan 1 (returns $0)
     ->  Limit … ->  Sort … ->  Seq Scan on organizations (actual time=0.011..0.012 rows=1 loops=1)
 Planning Time: 0.806 ms   Execution Time: 0.099 ms

=== B. 第二輪 SQL（organization_id = $1 綁參數）===
 Index Scan using products_organization_barcode_key on products (actual time=0.016..0.017 rows=1 loops=1)
 Execution Time: 0.041 ms

=== C. 第一輪前嘅樸素 SQL（barcode only）===
 Seq Scan on products (actual time=0.656..0.657 rows=1 loops=1)
   Filter: (barcode = 'BULK00009999'::text)
   Rows Removed by Filter: 10000
 Execution Time: 0.676 ms
```

- **MEDIUM-1 仍然成立**：改寫後仍然係 **Index Scan using products_organization_barcode_key**（0.099 ms vs 樸素 SQL 0.676 ms）。
- **HTTP 實測（同一個 10,001 筆 DB）**：`GET /api/v1/catalog/products/barcode/BULK00009999` → 200，**5.8 ms / 8.8 ms / 10.8 ms**（3 次）→ 遠低於 200 ms 預算。
- **作者收窄斷言係必要且精準**：新 SQL 多咗一個 InitPlan，plan 裡面**一定**會出現 `Seq Scan on organizations`（1 行表），所以舊斷言 `!plan.contains("Seq Scan")` 一定失敗；改成 `!plan.contains("Seq Scan on products")` **只**排除 products 全表掃描，**products 仍然受保護**（`Index Scan` 斷言亦保留）。**唔係放寬，係令斷言對準真正要保嘅嘢**（`m00_us_003.rs:238-244`）。我上面 A 段嘅 plan 輸出獨立佐證咗呢點。
- **跨 org 隔離（LOW-1）冇退化**：我自己插咗第二個 organization（同 org 用同一條碼 `BULK00009999`）→
  ```
  第二組織 | products: 1     （另一 org 嘅 row 成功 insert）
  條碼查詢 → name="bulk 9999"  org=0ca70107…  sku=BULK-9999-SKU   ← 回嘅係「當前 org」嘅 row，唔係另一 org 嘅
  總行數 10002 ；當前 org（order by created_at limit 1）行數 10001   ← list scope 正確排除另一 org
  ```
  「當前 org ＝ `organizations order by created_at limit 1`」呢條規則同 round-2 嘅 `organization_id(pool)` helper **完全一致** → 語意零變化（v1 單組織部署假設，round-2 已記錄）。

---

## 4. 新增基建風險評估（重點審）

### 4.1 CI `node-version: "22"` 同 `engines: ">=22.18.0"` 會唔會衝突？

**結論：唔會令 `npm ci` 失敗；但 `npm run test` 對 Node 版本有硬依賴，而 CI 只靠「`22` ＝ 最新 22.x」呢個慣例保護。**

實測證據：

1. **`engines` 唔會令 `npm ci` 失敗**（`/tmp` 副本、engines 改 `>=99.0.0`）：
   ```
   npm warn EBADENGINE Unsupported engine {
   npm warn EBADENGINE   package: 'open-lemontree-web-admin@0.1.0',
   npm warn EBADENGINE   required: { node: '>=99.0.0' },
   npm warn EBADENGINE   current: { node: 'v22.23.1', npm: '10.9.8' } }
   added 45 packages, and audited 52 packages in 646ms
   found 0 vulnerabilities
   ```
   → 只係 **warning**，install 成功。repo 內 `npm config get engine-strict` = false、亦冇 `.npmrc`。
2. **真正嘅硬失敗點係 `node --test` 對 `.ts` 嘅 type-stripping**（Node ≥22.18 預設開啟）。我實測模擬舊 Node：
   ```
   $ node --no-experimental-strip-types --test src/*.test.ts
   TypeError [ERR_UNKNOWN_FILE_EXTENSION]: Unknown file extension ".ts" for …/src/api.test.ts
   EXIT=1
   ```
   （對照：現行 Node 預設 → `# pass 4 / # fail 0`。）
3. **CI 現況安全**：`node-version: "22"` 由 setup-node 解到**最新 22.x**（現時 22.23.1），滿足 ≥22.18.0 → 新增嘅 `test` step 會綠。
4. **殘餘風險（LOW-R11）**：若將來有人改成 `node-version: "22.0.0"`、用 self-hosted runner 兼預載舊 22.x、或者 setup-node 快取咗舊版本 → `npm run test` 會 `ERR_UNKNOWN_FILE_EXTENSION` → **CI 紅**。`engines` 字段本身**唔會**擋住（因為 engine-strict=false）。
   **建議（二選一）**：CI `node-version` 改成 `"22.18"`（綁死下限），或者喺 `npm ci` step 加 `--engine-strict`（令 engines 真正生效）。
5. **其他 CI 面向**：`cache: npm` + `cache-dependency-path: web-admin/package-lock.json` 未動；`package-lock.json` **byte-identical**（零新 dependency）；frontend job 嘅 `if: hashFiles('web-admin/package.json') != ''` 條件未動。

### 4.2 `npm ci` 會唔會因 `engines` 發 EBADENGINE？（作者報 0 vulnerabilities，我確認）

我環境 **零 EBADENGINE**（node v22.23.1 滿足 `>=22.18.0`），`npm ci` → **45 packages / audited 52 packages / found 0 vulnerabilities**（§1.4）。與作者報告一致。

### 4.3 LOW-R3 嘅 `listPath` 測試係咪真斷言？

**係。**兩條測試都用 `node:assert/strict` 嘅 `assert.equal`（其中一條斷言 `query.has("status") === false`），4 個 namespace 全部逐一驗證；`listPath` 由 `api.ts` **export** 咗出嚟（唔係靠 mock 內部實作）。而且我喺 round-2 已經用 **mutation 證明**過同一組測試嘅有效性（還原 `api.ts` 舊邏輯 → 測試 fail）。本輪新增嘅 M02 兩條係同一套路徑。

### 4.4 `crates/lt-core/src/error.rs` 改動係咪真「只新增」？

**係。**完整 diff（round-2 → round-3）只有 4 行新增，**零既有行被修改**：
```diff
+    /// 路徑存在但 HTTP method 未註冊
+    MethodNotAllowed,
@@
+            Self::MethodNotAllowed => "METHOD_NOT_ALLOWED",
@@
+            Self::MethodNotAllowed => 405,
```
- 既有錯誤碼嘅 HTTP 對映**一行都冇改**（`ValidationError` 422、`NotFound` 404、`Unauthorized` 401、`Conflict` 409、`InternalError` 500、`CatalogSkuConflict`/`CatalogBarcodeConflict` 409 全部原樣）。
- `crates/lt-core/tests/core.rs` 只係加咗 2 條對應斷言（`METHOD_NOT_ALLOWED` 字串、`http_status() == 405`）。
- ⚠️ **一個 enum 變體嘅連帶風險（非本輪引入）**：`ErrorCode` 係公開 enum，新增變體對**下游 exhaustive match** 係 source-breaking。本 repo 內 `lt-api/src/error.rs` 嘅 render 用 `code()`／`http_status()`（非 exhaustive match），所以零影響；但**未來任何 crate 用 `match` exhaustive 覆寫 `ErrorCode` 都會編譯失敗** → 屬正常嘅編譯期保護，唔係缺陷。

### 4.5 新 405 行為有冇 OpenAPI 對應宣告？Redocly 過唔過？

- **Redocly 過**：`validated in 35ms` / `Woohoo! Your API description is valid.` / exit 0（§1.5）。
- **405 宣告**：round-2 → round-3 嘅 `openapi/openapi.json` diff **只有 405 區塊**（+81 行 = 8 條 operation × 10 行 + 1），零其他變化 → **冇契約漂移**。
- 8 條 operation 全部係 identity by-id：`PUT`／`DELETE` × `employees`／`roles`／`stores`／`warehouses`，每條都有 `"405": {"description": "路徑存在但 HTTP method 未註冊", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ErrorEnvelope"}}}}`。
- **但宣告唔完整** → 見 §5.3 LOW-R10。

### 4.6 我自己嘅 OpenAPI ↔ `PROTECTED_ROUTES` 三方對帳（守護網檢查）

```
PROTECTED_ROUTES 條目數: 35
OpenAPI operation 數: 40
有對應 registry 條目嘅 operation: 35
OpenAPI 有、registry 冇（＝公開端點）:
   POST /api/v1/auth/login       POST /api/v1/auth/refresh
   POST /api/v1/setup            GET  /api/v1/setup/status
   GET  /health
registry 有、OpenAPI 冇: （無）
x-permission vs registry 不一致: 無（全部對齊）
```
→ 35 條受保護 operation 與中央 registry **1:1 完全對齊**、零孤兒；5 條未受保護 operation 全部係**刻意公開**端點（login／refresh／setup／setup status／health）。

---

## 5. 新發現問題（分級）

> 全部係 **LOW**。無 BLOCKER、無 MEDIUM、無假綠、無禁區違規、無契約違反（唔影響 AC／DoD 判定）。

### 🟡 LOW-R8：identity 權限守護由「雙層」退化成「單層」，而**冇任何守衛測試**保證新 route 一定登錄
- **位置**：`crates/lt-api/src/routes/mod.rs:83-87`（`manage()` 唔再插 `RequiredPermission`）、`crates/lt-api/src/middleware.rs:106-146`（中央 registry）、`:187`
- **事實**：round-2 之前，identity route 仲有**內層** `Extension(RequiredPermission::new("identity:manage"))` 做第二道防線；而家權限 100% 依賴中央 `PROTECTED_ROUTES`。若將來新增一條 identity／catalog route **唔記得登錄** → `registered.is_none() && extension_permission.is_none() && !protected_path` → `rbac_scope` 提早返回 → **該 route 完全冇認證、公開可存取**。
- **現況（我已逐條核對）**：identity 17/17、catalog 16/16 全部有登錄 → **唔係現行漏洞**，只係**防護網變薄**。
- **建議**：加一個守衛測試（由 OpenAPI operation 反查中央 registry，斷言每個**非公開** operation 都有 registry 條目 + 權限碼）。`docs/orca-run.md`（主工作區）已有 **N-6** 技術債「加『OpenAPI operation ↔ `PROTECTED_ROUTES`』一致性測試防 drift」——**我建議 N-6 由「低」升為「中」並喺下一個 US 執行**，因為佢而家直接守住「漏登＝公開端點」呢個風險。我第三輪自己手寫過呢個對帳（§4.6，35↔35 對齊），可直接落地。

### 🟡 LOW-R9：`manage()` 變成 no-op，`RequiredPermission` extension 機制喺生產碼已無使用者（文檔漂移）
- **位置**：`crates/lt-api/src/routes/mod.rs:83-87`、`crates/lt-api/src/middleware.rs:63-71`（`RequiredPermission`）、`:74` doc comment、`:182-186`
- **事實**：`manage()` 而家只係 `fn manage(router) -> router`（identity function）；`RequiredPermission` 全倉只剩 `crates/lt-api/tests/m00_us_002.rs:126` 用（測試），**生產碼冇任何 route 再插佢**；但 `middleware.rs:74` 嘅 doc comment 仍然寫「新業務端點必須在此登錄，**或**以 `RequiredPermission` extension 提供動作權限」→ 描述嘅機制喺生產碼已死。
- **建議**：刪走 `manage()` 同 `RequiredPermission`（連帶 `m00_us_002.rs` 改成用中央 registry），或至少更新 doc comment 講明「extension 機制目前只供測試」。純粹係清理，唔影響行為。

### 🟡 LOW-R10：405 喺 OpenAPI 只宣告喺 8 條 identity by-id，catalog by-id 與其他 operation 冇宣告（文件不一致）
- **位置**：`crates/lt-api/src/routes/identity.rs:318, :384`（加咗 405 宣告）、`crates/lt-api/src/routes/catalog.rs`（by-id operation **冇** 405 宣告）
- **事實**：我實測 `PATCH /api/v1/catalog/products/{id}` → **405 METHOD_NOT_ALLOWED**（同 identity 行為一致），但 `openapi/openapi.json` 對 catalog by-id 6 條 operation **冇** 405 宣告；`GET`／`POST` 嘅 identity／catalog operation 亦冇。
- **影響**：純文件層面唔完整（OpenAPI 本身冇「path 級 405」嘅表達方式，只能近似）；唔影響運行行為。
- **建議**：要麼喺**所有** operation 都補 405 宣告（一致但冗長），要麼喺 `docs/system-design.md` §5 明文寫「未註冊 method → 405 `METHOD_NOT_ALLOWED`」作全域契約（我建議後者，配合 `docs/orca-run.md` 已加嘅「全部新 Module」前置條件）。

### 🟡 LOW-R11：CI 只靠 `node-version: "22"` 慣例保護 `node --test` 嘅 Node ≥22.18 硬依賴
- **位置**：`.github/workflows/ci.yml:83`（`node-version: "22"`）、`web-admin/package.json`（`engines`）
- **事實**：見 §4.1。`engines` **唔會**令 `npm ci` 失敗（實測 EBADENGINE 只係 warning、exit 0）；會令 CI 紅嘅係 `npm run test` 喺 Node <22.18 → `ERR_UNKNOWN_FILE_EXTENSION`。
- **建議**：CI `node-version` 改 `"22.18"`，或 `npm ci` 加 `--engine-strict`。

### 🟡 LOW-R12：CI job 名仍然叫「前端 typecheck / lint」，但已加 test step
- **位置**：`.github/workflows/ci.yml:78`（`name: 前端 typecheck / lint`）
- **事實**：加咗 test step 後 job 名已經唔準確（會令 CI 頁面顯示嘅 job 名同實際做嘅嘢唔一致）。
- **建議**：改名做「前端 typecheck / lint / test」（一行字）。

### 🟡 LOW-R13：程式碼註釋嘅輕微漂移／風格
- **位置**：`crates/lt-api/src/app.rs:13-17`（分層 doc comment 仍然只列 4 層，**未提**新加嘅 `method_not_allowed_fallback`）、`crates/lt-api/src/routes/mod.rs:94`（註釋用簡體「业务 extractor」，repo 其餘係繁體）
- **建議**：兩行字級別嘅清理。

### 🟡 LOW-R14：`docs/orca-run.md`（主工作區）部分技術債條目已過時
- **位置**：`docs/orca-run.md`（主工作區）技術債表
- **事實**：LOW-R1／LOW-R2／LOW-R3 三行仲寫住「（已排入 04:13 fix）」，而 LOW-R4 一行仲列為未做技術債 —— 但四項**本輪已全部修好**（我已驗）。**LOW-R5（決定未落檔）因此可以判定為 CLOSED**：`docs/orca-run.md` 已有 LOW-2 技術債行、LOW-5 前置條件行、LOW-R6 行、US-003 三條時間線（58／60 行），而且新增咗一條全域前置條件：「任何未匹配 method／path 或身份解析失敗都必須回 `lt_core::ErrorEnvelope`，唔可以有 `text/plain` 500（見技術債 LOW-2、LOW-R7）」—— **正正就係 LOW-R7 違反嗰條**。
- **澄清**：我 review worktree 內嘅 `docs/orca-run.md` 仍然同基線 IDENTICAL（coordinator 只同步咗 code），但**權威位置（主工作區）已落檔** → LOW-R5 收口。
- **建議**：coordinator 順手把 LOW-R1／R2／R3／R4 四行標記為「已修（04:17 fix）」。

### 5.1 假綠掃描結果
見 §1.7：**零新增** `#[allow(`、零 `#[ignore]`、零 `assert!(true)`／`todo!`／`unimplemented!`。

### 5.2 禁區審核（用 Orca checkpoint 逐檔比對，唔係 `git diff`）

```
$ git show "<round-3 checkpoint>":"<file>" | cmp -s - "<file>"     # 逐檔
```
- `docs/**`／`prototype/**`／`spikes/**`／`README.md`／`ENGINEERING.md`／`docker-compose.yml`／`.env*`／`Cargo.toml`／`Cargo.lock`：**全部零改動** ✅
- `docs/orca-run.md` 喺我 worktree 內同 round-3 checkpoint **IDENTICAL**（作者冇改 docs ✅；coordinator 嘅落檔喺主工作區，見 LOW-R14）
- 既有 migration：`crates/lt-catalog/migrations/0001_catalog_init.sql` 同 round-3 checkpoint **IDENTICAL**（round-3 冇改過 migration）✅；`crates/lt-identity/migrations/0001_identity_init.sql` 同樣 IDENTICAL ✅
- `.github/workflows/ci.yml` **只係 CI**，且已逐行核實只 +3 行（§3.2）
- `web-admin/package-lock.json` **byte-identical** → **零新 dependency** ✅

### 5.3 新死碼
- `manage()`（`routes/mod.rs:83-87`）→ no-op identity function（見 LOW-R9）。
- `RequiredPermission` extension 分支（`middleware.rs:182-186`）→ 生產碼已無使用者，只剩測試用（同 LOW-R9）。
- 除此之外**無新死碼**（`path_matches`／`is_protected_path`／`method_not_allowed` 全部有呼叫者；clippy `-D warnings` 亦都零 warning）。

---

## 6. AC／DoD 覆核（第三輪後仍然成立）

| 錨點 | 第二輪判定 | 第三輪判定 | 依據（我本輪自己實測） |
| --- | --- | --- | --- |
| AC-1 商品／SKU／定價／條碼查詢 | ✅ PASS | ✅ **PASS** | 條碼查詢仍係 **Index Scan**（我嘅 psql EXPLAIN，10,001 筆）；真 HTTP 200／**5.8–10.8 ms**；重複 SKU → 409 `CATALOG_SKU_CONFLICT`；重複條碼 → 409；DB 層 unique index 仍擋（23505 實測） |
| AC-2 動態自定義欄位 Schema | ✅ PASS | ✅ **PASS** | custom field 建立 201／更新 200／停用 204；`status=all` → total=**10002**（active 10001 ＋ inactive 1），無 status → 10001（MEDIUM-2 語意未回歸） |
| AC-3 非法值 422 ＋ 欄位級 details | ✅ PASS | ✅ **PASS** | 實測 422 `VALIDATION_ERROR`，details = `[{"field":"custom_fields.unknown_key","message":"欄位 unknown_key 未註冊或已停用"},{"field":"custom_fields.gia_cert_no","message":"GIA 證書編號 為必填欄位，不可是空字串"}]` |
| AC-4 客戶軟刪除與歷史追溯 | ✅ PASS（LOW-5 維持限制聲明） | ✅ **PASS（LOW-5 維持；已落檔主工作區 docs）** | 停用後 `is_active=false`、`deactivated_at=2026-12-27 20:27:38+00`、名稱原地保留；歷史訂單外鍵仍待 M05／M06（`docs/orca-run.md` 前置條件段已明文記錄 ✅） |
| DoD-1 CRUD＋前端＋分頁＋搜尋 | ✅ PASS | ✅ **PASS** | 「全部狀態」真送出（`npm test` 4 pass，mutation 證明有效）＋ 真 HTTP `status=all` 回全部 |
| DoD-2 Schema CRUD＋五型別＋`label: value` | ✅ PASS | ✅ **PASS** | 實測 `custom_field_displays[0] = {"key":"gia_cert_no","label":"GIA 證書編號","value":"GIA-R3-001","text":"GIA 證書編號: GIA-R3-001"}`；`pos_custom_field_displays` 只含 `showInPos=true` 嘅欄位 |
| DoD-3 DB 層 Unique Index | ✅ PASS | ✅ **PASS** | psql 直插重複 SKU → `ERROR: duplicate key value violates unique constraint "products_organization_sku_key"` |
| DoD-4 軟刪除＋歷史關聯自動化整合測試 | ✅ PASS | ✅ **PASS** | `m00_us_003` 12 passed；第一輪關鍵斷言全部保留（`elapsed < 200`、`23505`、`AUTH_SCOPE_DENIED`、`deactivated_at is not null`、`product.updated`）；EXPLAIN 斷言**收窄但精準**（§3.5） |
| DoD-5 主數據異動發布標準領域事件 | ✅ PASS | ✅ **PASS** | **DB row 實測**：outbox 內 `custom_field.created`／`custom_field.updated`／`custom_field.disabled` 三種 event_type，各自 `payload->>'action'` 對應、`schema_version=1.0` |
| **TECH-401 DoD-1 統一錯誤回應格式**（跨 Module 契約） | ❌ 被 LOW-R7 違反 | ✅ **PASS（本輪修復）** | 464 個組合零 500、零非預期 `text/plain`（§2.2）；身份解析失敗／未匹配 method／path 全部回 `lt_core::ErrorEnvelope` |

**Gate 4.5 對帳覆蓋率：14/14 = 100%**（R1–R5 ＋ AC-1…4 ＋ DoD-1…5 全部有判定同證據）。

---

## 7. 限制與未核對項（誠實聲明）

1. **無瀏覽器／playwright E2E** —— 理由：本輪 delta **無 UI 改動**（只係 `api.ts` 加 `export` ＋ `api.test.ts` 加 2 條 URL 契約測試），repo 亦無 E2E 基建。依 `gates.md` 豁免條明示「無 UI 故不適用」。
2. **Node type-stripping 只喺 v22.23.1 實測** —— CI 用 `node-version: "22"` 解到最新 22.x，我無法指定 CI 嘅確切 Node build；我以「≥22.18.0 預設開啟 type-stripping」作推論，並已實測證明對該下限嘅依賴真係存在（`--no-experimental-strip-types` → `ERR_UNKNOWN_FILE_EXTENSION`，exit 1）。
3. **跨 org 隔離嘅第二個 org 係我用 SQL 直接 insert**（API 冇多 org 佈置流程）→ 我驗證咗隔離**語意**，唔係多 org 佈置流程；「當前 org ＝ `organizations order by created_at limit 1`」係 v1 單組織假設（round-2 已記錄，本輪零變化）。
4. **Round-2 → Round-3 嘅原始碼 diff 係用 Orca checkpoint（`refs/orca/checkpoints/…`）逐檔比對得出**，唔係 `git diff`（repo 呢啲檔案喺 HEAD 全部 untracked）。本輪再核一次：我 review worktree 內 17 個關鍵檔案（`openapi/openapi.json`、`crates/lt-api/src/{app.rs,middleware.rs,routes/mod.rs,routes/identity.rs}`、`crates/lt-core/src/error.rs`、`crates/lt-core/tests/core.rs`、`crates/lt-catalog/src/repository.rs`、`crates/lt-api/tests/{error_envelope.rs,m00_us_003.rs}`、`crates/{lt-catalog,lt-identity}/migrations/0001_*.sql`、`.github/workflows/ci.yml`、`web-admin/{package.json,package-lock.json,src/api.ts,src/api.test.ts}`）**全部同 round-3 checkpoint `refs/orca/checkpoints/6cf553c97fdd35a410474701/turn-cc5de5a0d66ff3f11c8d` byte-identical（17/17 IDENTICAL，0 differs）**，所以我審嘅正正就係 coordinator 同步入嚟嘅成果；`docs/orca-run.md` 亦 IDENTICAL（作者冇改 docs ✅）。
5. **我重跑咗 `gen-openapi`，佢會覆蓋 repo 嘅 `openapi/openapi.json`**（寫死相對路徑）—— 我比較確認**內容零變化**（diff 0 行、exit 0），只係 mtime 更新；除此之外我冇改任何 code／migration／docs／前端／CI。
6. **命令使用量**：`cargo test --workspace` 跑了 **1** 次（上限 2）；`npm ci` 跑了 **1** 次（上限 2，另有 1 次喺 `/tmp` 副本上做 engines 實驗，唔影響 repo）；clippy 跑了 **1** 次（獨立 target dir、由零重編）；冇跑 docker compose（只用 `docker exec psql`）。
7. **我自己嘅 probe 環境已清理**：真 server 進程已 `TaskStop`（`pgrep -fl lt-server` = 空、port 8099 無監聽）；probe 資料庫 `lemon_probe_r3_20261228` 已 `drop database`（`DROP DATABASE` 成功 → `select datname from pg_database where datname like 'lemon%'` 只剩 `lemon`；`lemon` 庫 `public` schema 6 張應用表完好無缺）。
8. **`lemon` 主庫仍有 36 個孤兒 `lt_test_*` schema（我冇動）**：測試 harness 本身在 `teardown()` 會 `drop schema ... cascade`（`crates/lt-api/tests/common/mod.rs:91-98`），呢 36 個係**中斷／失敗測試**留低嘅殘渣，跨咗作者同我多輪累計，唔係我 probe 產生嘅（我嘅探測全部喺獨立 probe 庫）。我**冇**批量 `drop schema`（授權範圍只限我自己嘅 probe 庫），避免誤刪其他 session 嘅殘留；如需清理由 coordinator 決定（安全做法：確認冇測試進行中先 `drop schema ... cascade`）。
9. **本人係 reviewer、冇參與實作** —— 唯一寫入檔案：`reports/M00-US-003-review-round3.md`；冇改任何 code／migration／docs／前端／openapi／CI，冇 `git add/commit/push/stash`，冇刪任何檔案。

---

## 8. 建議下一步（作者 / coordinator）

| # | 級別 | 位置 | 動作 |
| --- | --- | --- | --- |
| 1 | LOW-R8 | `crates/lt-api/src/middleware.rs` ＋ 新測試 | 加「OpenAPI operation ↔ `PROTECTED_ROUTES`」守衛測試（主工作區 `docs/orca-run.md` 已有 **N-6**，建議升為「中」並喺下一個 US 執行）—— 守住「漏登 registry ＝ 公開端點」 |
| 2 | LOW-R9 | `routes/mod.rs:83-87`、`middleware.rs:63-74` | 刪走 no-op `manage()` ＋ 生產碼已死嘅 `RequiredPermission`（或更新 doc comment） |
| 3 | LOW-R10 | `routes/catalog.rs` / `docs/system-design.md` §5 | 405 宣告補齊（catalog by-id 等）**或**明文寫成全域契約 |
| 4 | LOW-R11 | `.github/workflows/ci.yml:83` | `node-version: "22"` → `"22.18"`，或 `npm ci` 加 `--engine-strict` |
| 5 | LOW-R12 | `.github/workflows/ci.yml:78` | job 名改「前端 typecheck / lint / test」 |
| 6 | LOW-R13 | `app.rs:13-17`、`routes/mod.rs:94` | 分層 doc comment 補 `method_not_allowed_fallback`；「业务」→「業務」 |
| 7 | LOW-R14 | `docs/orca-run.md`（主工作區） | LOW-R1／R2／R3／R4 四行標記為「已修（04:17 fix）」 |
| 8 | 技術債 | `docs/orca-run.md` LOW-2 行 | 維持原樣（現已寫得完整：統一 Path rejection ＋ 補 400 宣告 ＋ 重生成 ＋ Redocly） |

**結論：LOW-R7 係產品碼層真修好（我自己 464 個組合掃描零 500、零非預期 `text/plain`），LOW-R1／R2／R3／R4 全部真修好；AC-1…AC-4 ＋ DoD-1…DoD-5 ＋ TECH-401 統一錯誤契約全部仍然 PASS；新改動只引入 7 項 LOW（無 MEDIUM／無 BLOCKER／無契約違反），全部唔阻本 story 收尾。**
