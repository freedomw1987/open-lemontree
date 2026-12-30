# M00-US-003 第二輪獨立 Review（Gate 4 品質審核 ＋ Gate 4.5 需求對帳）

> Reviewer：獨立 reviewer subagent（未參與實作；只讀 repo ＋ 自跑驗證 ＋ 自建 probe 資料庫）
> 被審對象：M00-US-003 第二輪修正（MEDIUM-1／MEDIUM-2／LOW-1／LOW-3／LOW-4）
> Review 工作目錄：`/Users/apple/orca/workspaces/open-lemontree/review-us-003`
> 基線快照：`/tmp/lt-base-us-003`（未動工前原狀）；第一輪報告：`reports/M00-US-003-review.md`
> 作者修正報告：`reports/M00-US-003-remediation.md`
> 日期：2026-12-28

---

## 0. 結論摘要

**總判定：PASS — 5 項必修全部係「產品碼層真修正」，無加測試扮修。**

| 項目 | 判定 | 決定性證據 |
| --- | --- | --- |
| MEDIUM-1 條碼查詢用 index | ✅ **已修** | 我自己 `EXPLAIN (ANALYZE)` 10,001 筆：**Index Scan using products_organization_barcode_key**（0.032 ms）；舊 SQL 對照 = Seq Scan（Rows Removed by Filter: 10000） |
| MEDIUM-1 OpenAPI description 同實作一致 | ✅ **已修** | `routes/catalog.rs:149` 已改；repo `openapi.json` 對第一輪只差 **1 行**（就係呢個 description） |
| MEDIUM-2 前端「全部狀態」真送出 | ✅ **已修** | `api.ts` 已改；**真 server 實測** products/clients/custom-fields 三個列表 status=all 真回全部；mutation 測試證明新測試會捉到舊 bug |
| LOW-1 其他 catalog 查詢補 org 條件 | ✅ **已修** | 14 處 SQL 全部有 org 條件；**跨 org 實測**：另一 org 插入同一條碼 → API 仍回正確 org 嘅商品、list 排除另一 org |
| LOW-3 路由權限碼 ⊆ 中央 M03 集合 | ✅ **已修** | 新測試 `m03_dod_catalog_route_permissions_are_central_m03_subset`（真斷言）；我獨立三方對帳 16/16 對齊、0 孤兒碼 |
| LOW-4 custom_field 事件拆三個 event_type | ✅ **已修** | **DB row 實測**：outbox 內真係 `custom_field.created` / `.updated` / `.disabled` 三種 event_type，各 `schema_version=1.0` |
| 禁區（docs／prototype／spikes／README／ENGINEERING／docker-compose／.env／既有 migration／CI） | ✅ **未被改動** | 逐個 `cmp` 與 `diff -rq` 全部 IDENTICAL |
| 假綠（`#[ignore]`／`assert!(true)`／新增 `#[allow(`） | ✅ **零** | 0／0／0（兩處 `#[allow(dead_code)]` 皆基線既有） |
| AC-1…AC-4 ／ DoD-1…DoD-5 | ✅ **全部仍然 PASS** | §5 |
| 新改動引入嘅新問題 | ⚠️ **6 項 LOW**（無 MEDIUM／無 BLOCKER） | §4 |
| **額外發現（既有缺陷，非本 US 引入）** | ⚠️ **LOW-R7**：`GET /api/v1/identity/*/{id}` → **500 `text/plain`**（M02 時代缺陷，M03 側同類路徑正常） | §4 LOW-R7 |
| LOW-2／LOW-5 out-of-scope 判決 | ✅ **同意**，但 LOW-2 要補一個條件；LOW-R7 要開獨立技術債項 | §6 |

---

## 1. 第 5 節驗證重跑（我自己嘅實際輸出）

### 1.1 `cargo fmt --all --check`（取 cargo 自己嘅 exit code）

```
$ cargo fmt --all --check; echo "FMT_EXIT=$?"
FMT_EXIT=0
```

### 1.2 `cargo clippy --workspace --all-targets -- -D warnings`

```
$ cargo clippy --workspace --all-targets -- -D warnings; echo "CLIPPY_EXIT=$?"
CLIPPY_EXIT=0
```
第一次跑係 cached（`Finished in 0.08s`），為免食 cache，我再用**獨立 target dir** 由零重編一次：

```
$ CARGO_TARGET_DIR=/tmp/lt-clippy-fresh cargo clippy --workspace --all-targets -- -D warnings
   ... Compiling / Checking 全 7 個 crate ...
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.83s
CLIPPY_FRESH_EXIT=0
warning/error 行數 = 0
```
→ **由零重編，0 error／0 warning**（含 `lt-catalog`、`lt-api`）。

### 1.3 `TEST_DATABASE_URL=... cargo test --workspace`（逐 binary）

```
$ TEST_DATABASE_URL=postgres://lemon:***@127.0.0.1:5433/lemon cargo test --workspace
CARGO_TEST_EXIT=0
```

| Test binary | 我的結果 |
| --- | --- |
| `lt-api tests/api.rs` | `5 passed; 0 failed; 0 ignored` |
| `lt-api tests/m00_us_001.rs` | `8 passed; 0 failed; 0 ignored` |
| `lt-api tests/m00_us_002.rs`（M02 回歸） | `9 passed; 0 failed; 0 ignored` |
| `lt-api tests/m00_us_003.rs`（本 US） | **`12 passed; 0 failed; 0 ignored`**（第一輪 11） |
| `lt-api tests/server_startup.rs` | `3 passed; 0 failed; 0 ignored` |
| `lt-core tests/core.rs` | `6 passed; 0 failed; 0 ignored` |
| `lt-enterprise tests/enterprise.rs` | `3 passed; 0 failed; 0 ignored` |
| `lt-events tests/events.rs` | `4 passed; 0 failed; 0 ignored` |
| `lt-foundation tests/auth.rs` | `4 passed; 0 failed; 0 ignored` |
| `lt-foundation tests/config.rs` | `8 passed; 0 failed; 0 ignored` |
| `lt-foundation tests/setup.rs` | `8 passed; 0 failed; 0 ignored` |
| 各 crate unit test | `0 passed; 0 failed; 0 ignored`（無單元測試） |

M02 回歸 **9 → 9 不變**；其餘 binary 與第一輪完全一致。

### 1.4 前端

```
$ cd web-admin && npm ci          → NPM_CI_EXIT=0   （added 45 packages, found 0 vulnerabilities）
$ npm run typecheck               → TYPECHECK_EXIT=0（tsc --noEmit）
$ npm run lint                    → LINT_EXIT=0     （oxlint）
$ npm run build                   → BUILD_EXIT=0    （✓ 23 modules transformed, built in 76ms）
$ npm test                        → NPM_TEST_EXIT=0（# pass 2 / # fail 0）
```

`npm test` 實際輸出：
```
TAP version 13
ok 1 - M03 catalog list URL sends status=all for products, clients and schemas
ok 2 - M03 catalog list URL keeps active-by-default when status is omitted
# tests 2
# pass 2
# fail 0
```

### 1.5 Redocly

```
$ npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json
openapi/openapi.json: validated in 30ms
Woohoo! Your API description is valid. 🎉
REDOCLY_EXIT=0
```

### 1.6 `gen-openapi` 重生成 diff（冇覆蓋 repo 檔）

```
$ cargo run -q -p lt-api --bin gen-openapi -- /tmp/openapi-r2.json
wrote /tmp/openapi-r2.json
$ diff /tmp/openapi-r2.json openapi/openapi.json
DIFF_EXIT=0        # 0 bytes 差異
```
→ repo 內 `openapi/openapi.json` **仍然零漂移**。

**額外：與第一輪嘅 openapi 逐行比對**
```
$ diff /tmp/openapi-r-us003.json openapi/openapi.json
1307c1307
<  "description": "使用 products_organization_barcode_key unique index；需要 product:read。",
---
>  "description": "以 organization_id + barcode 精準匹配 products_organization_barcode_key 複合 unique index；需要 product:read。",
（diff 只有 4 行 = 1 處改動）
```
→ **公開契約只改咗一句，而且改嘅係啱嗰句**。

### 1.7 假綠掃描

```
$ grep -rn "#\[ignore"      crates/ web-admin/src   → 0 個
$ grep -rn "assert!(true"    crates/ web-admin/src   → 0 個
$ grep -rn "#\[allow("       crates/ web-admin/src
crates/lt-foundation/tests/common/mod.rs:73:    #[allow(dead_code)]   ← 基線既有
crates/lt-api/tests/common/mod.rs:151:#[allow(dead_code)]             ← 基線既有
```
基線同位置確認：`/tmp/lt-base-us-003/crates/lt-foundation/tests/common/mod.rs:73`、`/tmp/lt-base-us-003/crates/lt-api/tests/common/mod.rs:148`（行號差 3 = 新增測試碼）→ **本輪新增 `#[allow(` = 0**。
靜默略過 DB：**無**（`crates/lt-api/tests/common/mod.rs` 缺 `TEST_DATABASE_URL` 會 `panic!`）。

### 1.8 禁區與最小必要

```
$ for f in README.md ENGINEERING.md docker-compose.yml .env.example; do cmp -s base/$f ./$f; done
IDENTICAL: README.md / ENGINEERING.md / docker-compose.yml / .env.example
$ diff -rq base/docs ./docs            → docs IDENTICAL
$ diff -rq base/prototype ./prototype  → prototype IDENTICAL
$ diff -rq base/spikes ./spikes        → spikes IDENTICAL
$ diff -rq base/.github ./.github       → .github IDENTICAL（CI 未被改）
$ ls crates/lt-catalog/migrations/      → 只有 0001_catalog_init.sql（mtime 03:19 = 第一輪產出，本輪未改）
```
- 根 `Cargo.toml` diff = **+1 行**（`"crates/lt-catalog"` workspace 成員）
- `crates/lt-api/Cargo.toml` diff = **+1 行**（`lt-catalog = { path = "../lt-catalog" }`）
- `Cargo.lock` 新增 = `lt-catalog` + `const-oid` / `fallible-iterator` / `postgres-protocol` / `postgres-types`（sqlx postgres driver 連帶，第一輪產出，本輪未再改）
- **`web-admin/package-lock.json` 與基線 IDENTICAL** → **本輪零新 npm 依賴** ✅
- `web-admin/package.json` diff = **+1 行**（`"test": "node --test src/*.test.ts"`）
- `web-admin/tsconfig.json` diff = **+1 行**（`"allowImportingTsExtensions": true`）
- 本輪改動檔案全集（mtime > 03:45）：`routes/catalog.rs`、`tests/m00_us_003.rs`、`lt-catalog/src/repository.rs`、`openapi/openapi.json`、`package.json`、`api.ts`、`api.test.ts`、`tsconfig.json` ＋ 報告/log。**冇一個係禁區。**

### 1.9 測試 schema 洩漏

```
before = 27
$ cargo test -p lt-api --test m00_us_003   → test result: ok. 12 passed; 0 failed; 0 ignored
after = 27   (delta = 0)
```
→ 第二輪新增測試（同 DB 冇關嘅純 `#[test]` ＋ EXPLAIN 測試）**冇洩漏 schema**；27 個 `lt_test_*` 仍係第一輪已確認嘅歷史遺留。

> 收尾複核（本人 cleanup 時再量一次）：`select nspname from pg_namespace where nspname like 'lt_test_%'` → **仍然係 27 個**，每個含 492 張表（`pg_class` join `pg_namespace` 量度）。即係話**本輪我跑嘅 `cargo test --workspace`（11 個 test binary）＋ 1 次單檔測試，冇喺共享 `lemon` 庫留低任何新 schema**（測試 harness 正常 drop）；27 個係更早（第一輪之前）嘅遺留，**唔係本輪產生**。

---

## 2. 逐項回驗：係產品碼層真修正，唔係只加測試

### 2.1 MEDIUM-1 — 條碼查詢用 unique index　✅ **已修（產品碼層）**

**產品碼改動（唔係測試）**

`crates/lt-catalog/src/repository.rs:19`：
```rust
pub const PRODUCT_BY_BARCODE_SQL: &str = "select id, organization_id, sku, barcode, name, price, currency, unit, custom_fields, is_active, deactivated_at, created_at, updated_at from products where organization_id = $1 and barcode = $2";
```
`crates/lt-catalog/src/repository.rs:198-209`：
```rust
pub async fn product_by_barcode(pool: &PgPool, barcode: &str) -> Result<Product, ApiError> {
    let organization_id = organization_id(pool).await?;
    let row = sqlx::query_as::<_, ProductRow>(PRODUCT_BY_BARCODE_SQL)
        .bind(organization_id)
        .bind(barcode.trim())
        ...
```
第一輪係 `where barcode = $1`（冇 org 條件）→ **而家真係 org + barcode 雙條件**。

**契約同步改正（唔係淨係改 code）**
`crates/lt-api/src/routes/catalog.rs:149`：
> `description = "以 organization_id + barcode 精準匹配 products_organization_barcode_key 複合 unique index；需要 product:read。"`

→ 同實作**逐字相符**（org 條件 + 複合 index 名 + 需要 product:read 全部對得上）。

**我自己嘅 EXPLAIN (ANALYZE) 實測**（probe 庫，直接 psql，10,001 筆商品）

```
=== 現行實作 SQL（organization_id + barcode）===
 Index Scan using products_organization_barcode_key on products (actual time=0.015..0.016 rows=1 loops=1)
   Index Cond: ((organization_id = '1c1da270-…'::uuid) AND (barcode = '4890001009999'::text))
   Buffers: shared hit=3
 Execution Time: 0.032 ms

=== 第一輪舊 SQL（只有 barcode）對照 ===
 Seq Scan on products (actual time=0.605..0.606 rows=1 loops=1)
   Filter: (barcode = '4890001009999'::text)
   Rows Removed by Filter: 10000
   Buffers: shared hit=173
 Execution Time: 0.622 ms
```
→ **Index Scan，唔係 Seq Scan**；同一個數據集，舊寫法要掃 10,000 行。

**真 HTTP 實測**
```
GET /api/v1/catalog/products/barcode/4890000777001  → HTTP 200（6.5ms）
    id 對應 = True   org 對應 = True
```
回傳 `organization_id` 同建立時一致（作者另外喺 `m00_us_003.rs:258` 加咗 `assert_eq!(found["organization_id"], organization_id.to_string())`）。

**新測試係真斷言（會捉到第一輪嘅 bug）**
`crates/lt-api/tests/m00_us_003.rs:227-243` 對**生產碼用嘅同一個 const** 行真 `EXPLAIN (ANALYZE, COSTS OFF)`：
```rust
assert!(plan.contains("Index Scan using products_organization_barcode_key"), "條碼查詢必須使用複合 unique index：{plan}");
assert!(!plan.contains("Seq Scan"), "條碼查詢不可 Seq Scan：{plan}");
```
→ 我上面嘅 psql 對照已證明舊 SQL 會產生 `Seq Scan` → **呢個斷言喺第一輪代碼上必定失敗**（真斷言，非裝飾）。

**判定：已修 ✅**

### 2.2 MEDIUM-2 — 前端「全部狀態」真送出　✅ **已修（產品碼層）**

**產品碼改動**
`web-admin/src/api.ts`（`listPath` 同 `catalogListPath` 兩處）：
```ts
-  if (params.status && params.status !== "all") query.set("status", params.status);
+  if (params.status) query.set("status", params.status);
```
**UI 端**：`web-admin/src/pages/CatalogPage.tsx:32` 初始 `status: "active"`；`:108` `<option value="all">全部狀態</option>` → 揀「全部狀態」→ `params.status = "all"` → `catalogListPath` 真係送出 `status=all`。

**我自己起真 server 實測（唔係只讀 code）** — `GET /api/v1/catalog/...`

| 資源 | 無 status | status=active | status=inactive | **status=all** |
| --- | --- | --- | --- | --- |
| products（停用 1 筆後） | total **0** | total 0 | total 1 | total **1** ✅ 已停用嗰筆真係出現 |
| clients（停用 1 筆後） | total **0** | — | total 1 | total **1** ✅ |
| custom-fields（停用 1 個 Schema 後） | — | — | — | total **2** ✅（`enabled=false` 嘅都出現） |

停用後 `is_active=false`、`deactivated_at` 有值、id / organization_id / sku 全部正確。

**前端真係會送 `status=all` 咗？** — 用 mutation 測試證明新測試唔係「交數」：
```
# 複製 web-admin/src/api.ts 同 api.test.ts 去 /tmp，將 api.ts 還原成第一輪寫法
# （if (params.status && params.status !== "all") …），再跑同一個測試：
not ok 1 - M03 catalog list URL sends status=all for products, clients and schemas
  code: 'ERR_ASSERTION'
  expected: 'all'
  actual: undefined
# pass 1 / fail 1
```
→ **新測試喺第一輪代碼上會失敗** → 係真斷言 ✅

**回歸檢查：`listPath`（M02 identity）有冇被我哋改壞？**
`listPath` 今次亦改為「有 status 就送出」。M02 後端 `crates/lt-identity/src/models.rs:46-49`：`Some("active")→Some(true)`、`Some("inactive")→Some(false)`、`_ => None`（= 不過濾）。
```
identity/employees?（無 status） → 200 total=2     identity/employees?status=all → 200 total=2   （相同）
identity/roles?（無 status）     → 200 total=3     identity/roles?status=all     → 200 total=3   （相同）
identity/stores?（無 status）    → 200 total=1     identity/stores?status=all    → 200 total=1   （相同）
identity/warehouses?（無 status）→ 200 total=1     identity/warehouses?status=all→ 200 total=1   （相同）
```
→ `status=all` 喺 identity 後端 = 不過濾 = 同「無 status」**完全一樣**，**零行為變化** ✅

**判定：已修 ✅**

### 2.3 LOW-1 — 其他 catalog 查詢補 org 條件　✅ **已修（產品碼層）**

**產品碼改動**（`crates/lt-catalog/src/repository.rs`，全部 14 處 SQL）：
| 路徑 | 行 | 條件 |
| --- | --- | --- |
| `definitions_for` | 147 | `organization_id = (select id from organizations order by created_at limit 1)` |
| `get_product` | 187 | `id = $1 and organization_id = (…)` |
| `product_by_barcode` | 19 / 199-202 | `organization_id = $1 and barcode = $2` |
| `list_products` | 304 | `organization_id = (…) and …` |
| `update_product` | 406 | `id = $1 and organization_id = (…)` |
| `deactivate_product` | 426 | 同上 |
| `get_client` | 444 | 同上 |
| `list_clients` | 463 | `organization_id = (…) and …` |
| `update_client` | 565 | 同上 |
| `deactivate_client` | 585 | 同上 |
| `get_custom_field` | 603 | 同上 |
| `list_custom_fields` | 619 / 621 | 同上 |
| `update_custom_field` | 685 | 同上 |
| `disable_custom_field` | 699 | 同上 |

**我自己嘅跨 org 實測（決定性）**
```
-- 建第二個 org
insert into organizations … → 05e8a9b0-d9d9-4386-beb5-d904c9e41fa6
-- 喺另一個 org 插入【同一條碼】
insert into products (…, organization_id='05e8a9b0-…', sku='SKU-R2-001', barcode='4890000777001', …) → INSERT 0 1
-- 兩筆同條碼商品並存
organization_id           | sku        | name
1c1da270-…（原本 org）    | SKU-R2-001 | 第二輪商品
05e8a9b0-…（另一個 org）  | SKU-R2-001 | 另一個 org 嘅同名商品
-- 同 org 內重複仍然被 DB 擋
insert … organization_id='1c1da270-…', barcode='4890000777001'
ERROR: duplicate key value violates unique constraint "products_organization_barcode_key"
DETAIL: Key (organization_id, barcode)=(1c1da270-…, 4890000777001) already exists.
```
**另一個 org 出現之後，真 HTTP 仍然 deterministic：**
```
GET /api/v1/catalog/products/barcode/4890000777001
    id  = aa631d54-d179-417c-a82e-e6b278a1652f   （原本 org 嗰筆，唔係另一個 org 嗰筆）
    org = 1c1da270-fdd9-424b-bdb5-93f33d98d7c3   （原本 org）
    name= 第二輪商品
GET /api/v1/catalog/products?q=另一個 → total = 0, items = []   （另一 org 嘅商品被排除）
```
→ **第一輪嘅「`fetch_optional` 喺多 org 下返到唔確定邊個」嘅風險已消除** ✅

**判定：已修 ✅**

### 2.4 LOW-3 — 路由權限碼 ⊆ 中央 M03 集合　✅ **已修**

**新測試（真斷言）** `crates/lt-api/tests/m00_us_003.rs:904-928`：
```rust
let catalog_permissions = lt_identity::permissions::catalog()
    .into_iter().find(|group| group.module == "M03").expect("必須有 M03 權限群組")
    .permissions.into_iter().map(|permission| permission.code).collect::<HashSet<_>>();
let routes = lt_api::middleware::PROTECTED_ROUTES.iter()
    .filter(|route| route.path.starts_with("/api/v1/catalog/")).collect::<Vec<_>>();
assert_eq!(routes.len(), 16);
for route in routes {
    let permission = route.permission.expect("catalog route 必須有權限碼");
    assert!(catalog_permissions.contains(permission), "{} {} 嘅 {permission} 唔屬中央 M03 權限集合", route.method, route.path);
}
```
→ 由**中央清單**（`lt-identity`）出發，唔係由 route 常數出發，方向正確；且斷言 16 條 route 全部要有權限碼（擋 `NONE`）。

**我自己嘅獨立三方對帳**（自己寫解析器，唔靠作者測試）：
```
PROTECTED_ROUTES entries parsed: 35      （其中 catalog 16）
OpenAPI catalog operations: 16
只喺 PROTECTED_ROUTES、OpenAPI 冇: []
只喺 OpenAPI、PROTECTED_ROUTES 冇: []
x-permission vs PROTECTED_ROUTES 不一致: 無（全部對齊）
lt-identity M03 群組權限碼: ['product:read','product:write','client:read','client:write','custom_field:read','custom_field:write']
catalog 用到嘅權限碼 ⊆ M03 群組? True     差集: []
catalog 用到嘅權限碼 ⊆ 中央全部（16 個）? True
孤兒權限碼: 無
```
16 條 catalog route 全部 `security: [{bearerAuth: []}]` ＋ `x-permission`，值 16/16 同中央 registry 逐字相符，權限碼 0 孤兒。

**判定：已修 ✅**

### 2.5 LOW-4 — `custom_field` 事件拆三個 event_type　✅ **已修**

**產品碼** `crates/lt-catalog/src/repository.rs`：
```
:671  append_event(&mut tx, "custom_field.created",  …)
:691  append_event(&mut tx, "custom_field.updated",  …)
:703  append_event(&mut tx, "custom_field.disabled", …)
```
（第一輪三處都係 `custom_field.defined` + `payload->>'action'` 區分）

**我自己睇 DB row（唔係睇 code）** — probe 庫 outbox 實測：
```
      event_type       | schema_version |  action  |       key       | count
-----------------------+----------------+----------+-----------------+-------
 custom_field.created  | 1.0            | created  | gia_cert_no     |     1
 custom_field.created  | 1.0            | created  | tmp_event_probe |     1
 custom_field.updated  | 1.0            | updated  | tmp_event_probe |     1
 custom_field.disabled | 1.0            | disabled | tmp_event_probe |     1
 client.created        | 1.0            |          |                 |     1
 client.deactivated    | 1.0            |          |                 |     1
 product.created       | 1.0            |          |                 |     1
 product.deactivated   | 1.0            |          |                 |     1
```
→ **三個唔同 `event_type` 真係寫入咗 DB**，各 `schema_version=1.0`，`action` 對應正確。

**契約漂移檢查**：`grep -rn "custom_field\." docs/` → **0 命中**（`docs/` 從來冇指定過 custom field 事件名）→ 改名**唔構成對已定契約嘅違約**，而且**更貼合** `docs/system-design.md` §4.1 嘅 `entity.action` 慣例（`product.created` / `product.updated` / `product.deactivated` / `client.*`）。

**判定：已修 ✅**

---

## 3. 新改動引入嘅風險評估（重點審）

### 3.1 ① 有冇引入新 dependency？

| 檔案 | 對基線 | 結論 |
| --- | --- | --- |
| `web-admin/package-lock.json` | **IDENTICAL**（byte 級） | **零新 npm 套件** ✅ |
| `web-admin/package.json` | +1 行：`"test": "node --test src/*.test.ts"` | 只加 script，冇加 dep ✅ |
| `npm ci` 實際結果 | `added 45 packages, and audited 52 packages`／`found 0 vulnerabilities`／exit 0 | 與第一輪完全相同 ✅ |

`npm ci` 會驗證 lockfile 與 package.json 一致 —— 因為只加咗 `scripts`（lockfile 唔記錄 scripts），**唔會**出現 `npm ci` 報「package.json 與 lock 不同步」嘅情況；我實測 exit 0 已經證實。

### 3.2 ② `typecheck` / `lint` / `build` 仍然綠？

```
TYPECHECK_EXIT=0   LINT_EXIT=0   BUILD_EXIT=0
```
- **tsc**：`tsconfig.json` 加咗 `allowImportingTsExtensions: true`。呢個選項**要求** `noEmit` 或 `emitDeclarationOnly` —— `noEmit: true` 本身已有 ✅；亦要求 `moduleResolution` 係 `bundler`/`node16`/`nodenext` —— 本身係 `bundler` ✅。tsc 亦確實有 typecheck `src/api.test.ts`（`include: ["src"]`），需要 `node:test` / `node:assert/strict` 嘅型別 —— `types: ["vite/client","node"]` ＋ `@types/node` 已喺 devDependencies（基線已有，**唔係新加**）✅
- **oxlint**：無參數時掃全 cwd，`src/api.test.ts` 有 lint 過，0 error／0 warning ✅
- **vite build**：`✓ 23 modules transformed`（與第一輪同一數）→ `api.test.ts` **冇被 bundle 入去**（佢冇由 `index.html` 可達），所以前端 bundle 冇被測試檔污染 ✅

### 3.3 ③ CI 會唔會因此壞掉？

`.github/workflows/ci.yml` 嘅 `frontend` job（**本輪完全冇改，`.github/` 同基線 IDENTICAL**）只做：
```yaml
- uses: actions/setup-node@v4
  with: { node-version: "22", cache: npm, cache-dependency-path: web-admin/package-lock.json }
- run: npm ci          → 我實測 exit 0 ✅
- run: npm run typecheck --if-present  → exit 0 ✅
- run: npm run lint --if-present       → exit 0 ✅
```
→ **CI 唔會壞**：
- `npm ci`：`package-lock.json` 未改 → npm cache key 不變、`npm ci` 一致性檢查通過 ✅
- `typecheck` / `lint`：exit 0 ✅
- CI **冇** 跑 `npm run build`（所以 `tsc --noEmit && vite build` 嘅組合喺 CI 未被執行過 —— 但我本地已跑，exit 0）
- `node-version: "22"` → setup-node 解到最新 22.x（現時 ≥22.18）→ 即使將來加 `npm test` 都會過

**但要指出一個 gap**：CI **唔會跑 `npm test`** → 新增嘅 `api.test.ts` 從來冇喺 CI 執行過，MEDIUM-2 嘅回歸保護只存在於開發機（見 §4 LOW-R1）。

### 3.4 ④ `node --test` 對 `.ts` 檔喺 repo 嘅 Node 版本下可靠嗎？

**實測（Node v22.23.1）**：`npm test` → exit 0，2 pass / 0 fail，**唔需要任何 flag**（Node ≥22.18.0 已預設開啟 type stripping）。

**依賴點已量化**（用 `--no-experimental-strip-types` 模擬舊 Node）：
```
$ node --no-experimental-strip-types --test src/*.test.ts
TypeError [ERR_UNKNOWN_FILE_EXTENSION]: Unknown file extension ".ts" for …/src/api.test.ts
not ok 1 - src/api.test.ts      (# pass 1 / # fail 1)
```
→ **該測試腳本硬依賴 Node ≥22.18.0（或 ≥23.6.0）嘅預設 type-stripping**。`package.json` **冇 `engines` 欄位**，所以 Node 20 / 22.0–22.17 嘅開發者會撞到一個好難明嘅 `ERR_UNKNOWN_FILE_EXTENSION`（見 §4 LOW-R2）。

**glob 跨平台？** — 唔會壞：Node 自己嘅 test runner 會展開 glob，就算 shell 唔展開都一樣得：
```
$ node --test "src/*.test.ts"     # 引號包住、唔經 shell 展開（模擬 Windows cmd）
# tests 2 / # pass 2 / # fail 0
```
→ **唔係 Windows 問題**（我第一輪曾懷疑，已實測排除）。

**flaky？** — 測試係純函數（`catalogListPath` 建 URL 字串），零 I/O、零時序、零網絡 → **結構上唔會 flaky**。

### 3.5 ⑤ 新增測試係咪真斷言？

**係。** Mutation 測試（§2.2）證明：把 `api.ts` 還原成第一輪寫法，同一個測試即時 `ERR_ASSERTION`（expected `'all'`, actual `undefined`）。另外第二條測試（省略 status 時唔准擅自改寫後端預設）亦係有意義嘅反向斷言，防止日後有人喺前端 hardcode `status=active`。

**補強**：新測試只覆蓋 `catalogListPath`；`listPath`（M02 identity，同樣被改）**冇 export、冇測試**（見 §4 LOW-R3）。

---

## 4. 新發現問題（分級）

> 全部係 **LOW**。無 BLOCKER、無 MEDIUM、無假綠、無禁區違規、無契約漂移。

### 🟡 LOW-R1：`npm test` 冇接上 CI → MEDIUM-2 嘅回歸保護實際上唔存在
- **位置**：`web-admin/package.json:12`（`"test": …`）、`.github/workflows/ci.yml`（`frontend` job 只有 typecheck/lint）
- **事實**：CI 完全唔會執行 `src/api.test.ts`。即係話「『全部狀態』又壞咗」呢類回歸 **喺 PR 上唔會被捉到**，只有開發者手動跑 `npm test` 先見到。
- **建議**：喺 `frontend` job 加一行 `run: npm run test --if-present`（Node 22 已足夠；`node-version: "22"` 不用改）。
- **影響**：唔影響本 US 交付嘅正確性，只影響未來防迴歸能力。

### 🟡 LOW-R2：`node --test` 對 `.ts` 嘅 Node 版本下限冇宣告
- **位置**：`web-admin/package.json`（**冇 `engines` 欄位**）、`:12`
- **事實**：`npm test` 硬依賴 Node ≥22.18.0 嘅預設 type-stripping（§3.4 實測）。喺 Node 20 / 22.0–22.17 會 `ERR_UNKNOWN_FILE_EXTENSION`。
- **建議**：加 `"engines": { "node": ">=22.18.0" }`，或 script 改成 `node --experimental-strip-types --test src/*.test.ts`（Node 22.6+ 接受該 flag，可向下相容到 22.6）。

### 🟡 LOW-R3：`listPath`（M02 identity）冇測試覆蓋
- **位置**：`web-admin/src/api.ts:264-271`（`listPath`，本輪亦改成「有 status 就送出」，但**冇 export**）
- **事實**：`api.test.ts` 只測 `catalogListPath`。`listPath` 嘅改動係**行為等價**（我實測 4 個 identity 端點喺 `status=all` 下 total 同「無 status」完全相同，HTTP 200），但冇測試鎖住呢個等價性。
- **建議**：`export function listPath`，加同一組 2 條斷言。

### 🟡 LOW-R4：`product_by_barcode` 用 2 條 SQL，其他查詢用 1 條（內嵌 org 子查詢）
- **位置**：`crates/lt-catalog/src/repository.rs:199`（`let organization_id = organization_id(pool).await?;`）vs `:147`／`:187`／`:304`／`:463`／`:603` 等用 `(select id from organizations order by created_at limit 1)` 內嵌
- **事實**：功能同語意完全一致（同一條 `organizations order by created_at limit 1` 規則），但 `product_by_barcode` 多一次 round trip，寫法亦唔統一。實測 6.5ms（10,001 筆），對 200ms 預算無影響。
- **建議**：統一為內嵌子查詢（或抽一個共用 helper），保持「單一真相」風格一致。

### 🟡 LOW-R5：coordinator 對 LOW-2／LOW-5 嘅 out-of-scope 記錄，喺本 review worktree 內**唔存在**
- **位置**：`docs/orca-run.md`
- **事實**：本 worktree 嘅 `docs/orca-run.md` 與基線 **IDENTICAL**，最後一條時間線係 `03:13`（M00-US-002 收尾），**冇任何 US-003 第一輪 review 條目**，「已知技術債」表亦**冇 LOW-2（Path rejection → ErrorEnvelope）**，「前置條件」段亦**冇 LOW-5（真實訂單外鍵追溯待 M05／M06）**。
- **澄清**：作者**冇**動 `docs/`（禁區零改動 ✅）—— 呢個係**coordinator 自己嘅決策記錄**未同步入本 worktree／未落喺主工作區嘅可見位置。若 coordinator 已寫入主工作區嘅 `docs/orca-run.md`，只需同步；否則該兩項決定**冇持久化**，下一輪 reviewer 會唔知。
- **建議**：請 coordinator 確認嗰兩條記錄已落檔（`docs/orca-run.md` 技術債表 + 前置條件段），並同步入 dev／review worktree。

### 🟡 LOW-R6：catalog 同 identity 對未知 `status` 值嘅語意唔一致（既有，非本輪引入）
- **位置**：`crates/lt-catalog/src/models.rs:54-58`（`_ => Some(true)` → 未知值＝**只返 active**）vs `crates/lt-identity/src/models.rs:46-49`（`_ => None` → 未知值＝**唔過濾**）
- **實測**：`GET /api/v1/identity/employees?status=bogusvalue` → 200 total=2（全部）；catalog 端未知值會收窄成 active。
- **影響**：兩邊都係既有設計，catalog 嗰邊係 fail-safe（較安全），唔算本 US 缺陷；但同一個 query 參數喺兩個 Module 有兩種語意，會令 M07 插件開發者困惑。
- **建議**：統一為「未知值 = 不過濾」（fail-open）或明文寫入契約；列為低優先技術債。

### 🟡 LOW-R7：`GET /api/v1/identity/*/{id}`（GET-by-id 唔存在）→ **HTTP 500 `text/plain`，連 401 都唔會行到**（M02 既有缺陷，**非 US-003 引入**）
- **位置**：
  - `crates/lt-api/src/middleware.rs:106-146` —— 中央 `PROTECTED_ROUTES` **冇任何一條 `GET /api/v1/identity/*/{id}`**（identity by-id 只有 `PUT`／`DELETE`）。
  - `crates/lt-api/src/middleware.rs:229` —— `rbac_scope` 只喺「path 命中 registry」時先插入 `Extension<AuthContext>`；命中唔到 → **extension 從來冇入過**。
  - `crates/lt-api/src/routes/mod.rs:44-73` —— identity 路由套 `manage(...)`，其 extractor 要 `Extension<AuthContext>`。
  - `crates/lt-api/src/routes/identity.rs:336` / `:399` —— by-id 只有 `PUT`／`DELETE`，**冇 `GET`**。
- **實測**（我自己起 server，DB = `lemon_probe_r2c_20261228`）：
  ```
  GET /api/v1/identity/employees/{valid-uuid}                    → 500 text/plain "Missing request extension: Extension of type `lt_identity::auth::AuthContext` was not found…"
  GET /api/v1/identity/employees/{valid-uuid}（完全無 token）    → 500（同上，唔係 401）
  GET /api/v1/identity/employees/not-a-uuid                      → 500（同一 body）
  GET /api/v1/identity/{employees|roles|stores|warehouses}/not-a-uuid → 全部 500
  ```
  **根因鏈**：route 唔存在 → axum 行 method-not-allowed 分支 → 該 path 喺 registry 搵唔到 → `rbac_scope` 唔會插入 `AuthContext` → `manage(...)` 嘅 `Extension<AuthContext>` extractor 抽唔到 → **axum 層 panic 成 500 `text/plain`**（唔經 `ErrorEnvelope`）。
  **對照組**：`GET /api/v1/nonexistent` → 404 `ErrorEnvelope` ✅；`GET /api/v1/catalog/products/{uuid}` → 404 `ErrorEnvelope` ✅；`GET /api/v1/catalog/products/{uuid}`（無 token）→ 401 `ErrorEnvelope` ✅。即係 **M03 側完全冇呢個問題**。
- **歸因（diff 實證）**：US-003 只喺 `middleware.rs` 加咗 **6 個權限 const + 16 條 catalog registry 條目**，同埋將 `{id}` wildcard 匹配由 `expected == "{id}"` 放寬到 `starts_with('{') && ends_with('}')`；`crates/lt-api/src/routes/identity.rs` 同基線 **IDENTICAL**。基線 registry 本身亦冇 `GET .../identity/*/{id}`，所以基線行為一致 → **缺陷屬 M02 時代，US-003 只係「令佢更容易被發現」，唔係 US-003 造成**。
- **影響**：
  - **冇資料外洩**（500 喺任何業務邏輯之前發生，零讀寫）。
  - 但對外行為差：畸形路徑會暴露 panic 風格嘅 `text/plain`（**唔符合 `docs/system-design.md` §5 統一信封**），而且**未認證請求都唔會得 401** —— 對外 API 契約層面唔合格。
- **建議**：**唔阻 US-003 收尾**（非本 US 範圍、亦非本 US 引入）。開一個**獨立嘅交叉 Module 技術債項**，範圍應包括：
  1. 為 `GET /api/v1/identity/*/{id}`（若果決定實作）或 **method-not-allowed 分支** 補上正確處理 —— 最平做法：喺 `rbac_scope` **無命中 registry 時唔插入 extension、並令 identity `manage(...)` 唔以 `Extension<AuthContext>` 作必要 extractor**（改用 `Option<Extension<AuthContext>>` 或喺 router 層對未註冊 method 回 405 `ErrorEnvelope`）。
  2. 一律回 **405／404 `ErrorEnvelope`**，取代 500 `text/plain`。
  3. 同 LOW-2 嘅「Path rejection → ErrorEnvelope」技術債項**分開兩條**（唔好綑埋：LOW-2 係 400 內容統一，LOW-R7 係 405/404 + extension 注入）。
  4. 同 LOW-R5 一齊：**呢兩條技術債目前 `docs/orca-run.md` 內都冇記錄**，需補。
- **與 LOW-2 嘅關係**：LOW-2 = catalog 壞 UUID → 400 但內容唔統一（**本 US 範圍外，同意**）；LOW-R7 = identity 唔存在嘅 GET-by-id → 500 panic（**另一條技術債**）。兩者唔應該喺同一個技術債項裡面綑埋。

---

## 5. AC／DoD 覆核（第二輪後仍然成立）

| 錨點 | 第一輪判定 | 第二輪判定 | 依據 |
| --- | --- | --- | --- |
| AC-1 商品／SKU／定價／條碼查詢 | PASS（附 MEDIUM-1） | ✅ **PASS（MEDIUM-1 已關）** | 條碼查詢真係 Index Scan（我嘅 EXPLAIN）；真 HTTP 200／6.5ms；重複 SKU／條碼 409（我實測 `CATALOG_SKU_CONFLICT` / `CATALOG_BARCODE_CONFLICT` + 欄位 details）；DB 層 unique index 仍擋同 org 重複（我 psql 實測 23505） |
| AC-2 動態自定義欄位 Schema | PASS | ✅ **PASS** | 無相關改動；`custom_field` 三事件改名後，Schema CRUD 仍 5 op 齊（我真 server 實測 create 201／update 200／disable 204）；`status=all` 真回已停用 Schema（total=2） |
| AC-3 非法值 422 ＋ 欄位級 details | PASS | ✅ **PASS** | 我真 server 實測：缺必填／未知 key → 422 `custom_fields.gia_cert_no` 帶原因（`欄位 gia_cert_no 未註冊或已停用`）；422/409 分工無變 |
| AC-4 客戶軟刪除與歷史追溯 | PASS（附 LOW-5） | ✅ **PASS（LOW-5 維持限制聲明）** | 我實測：停用後預設列表 total=0／`status=inactive` total=1／`status=all` total=1，`is_active=false` + `deactivated_at` 有值，名稱與聯絡資料原地保留；歷史訂單外鍵部分仍待 M05／M06（作者報告已明示） |
| DoD-1 CRUD＋前端＋分頁＋搜尋 | PASS（附 MEDIUM-2） | ✅ **PASS（MEDIUM-2 已關）** | 「全部狀態」真送出並真回全部（§2.2 表） |
| DoD-2 Schema CRUD＋五型別＋`label: value` | PASS | ✅ **PASS** | `custom_field_displays[].text = "GIA 證書編號: GIA-R2-001"`、`pos_custom_field_displays` 只含 `showInPos=true`（我真 HTTP 實測） |
| DoD-3 DB 層 Unique Index | PASS | ✅ **PASS** | `products_organization_sku_key` / `products_organization_barcode_key`（psql 實測 indexdef 存在；繞過 application 直接 INSERT 被 23505 擋） |
| DoD-4 軟刪除＋歷史關聯自動化整合測試 | PASS | ✅ **PASS** | 測試檔 905 → 982 行、120 條 assert；第一輪關鍵斷言全部保留（`elapsed < 200`、`23505`、`AUTH_SCOPE_DENIED`、`deactivated_at is not null`、`product.updated`）；新加 EXPLAIN 斷言 + 權限子集斷言 |
| DoD-5 主數據異動發布標準領域事件 | PASS | ✅ **PASS（LOW-4 關後更貼合 §4.1）** | 同交易寫 outbox（`append_event(&mut tx, …)` 全部在 `tx.commit()` 前）；DB 實測 7 種 event_type，全部 `schema_version=1.0`；`entity.action` 慣例一致 |

**Gate 4.5 對帳覆蓋率：14/14 = 100%**（R1–R5 ＋ AC-1…4 ＋ DoD-1…5 全部有判定同證據）。

---

## 6. 我同意唔同意 LOW-2／LOW-5 嘅 out-of-scope 判決

### LOW-2（壞 UUID path param 回 `text/plain`，唔係統一 ErrorEnvelope）→ **同意 out of scope，但加一個條件**

**同意嘅理由**
1. 缺陷係 **axum `Path<Uuid>` rejection 嘅全域問題**，唔係 M03 專有；M02 端點同一情況更差（`GET /api/v1/identity/employees/not-a-uuid` → **HTTP 500** `text/plain`，根因另見 LOW-R7，唔係 UUID 解析本身），所以由 M03 單獨修會造成兩套行為。
2. 統一修（全域 Path rejection → ErrorEnvelope）成本低、範圍清晰，適合一個交叉 Module 技術債項。
3. `docs/orca-run.md` 已有一個「已知技術債（唔阻 backlog）」表，技術債 5→7 號最自然。

**要加嘅條件（建議寫入該技術債項）**
> 統一 Path rejection 之外，**必須同步更新 OpenAPI**：現時 M03 catalog 嘅 operation 只宣告 `401/403/404/409/422`（例：`routes/catalog.rs:102-105`），**冇宣告 400**。即係話，一個 malformed `id` 會產生一個**契約冇寫、內容亦唔符合 `docs/system-design.md` §5 統一信封嘅 400 回應**。技術債項應包含「Path rejection 統一 ＋ 每個 `{id}` operation 加 `400` 宣告 ＋ 全倉 OpenAPI 重生成 ＋ Redocly 過」。

**實測（現況，供技術債項做基準）**（我自己起 server 實測，DB = `lemon_probe_r2c_20261228`）
```
GET /api/v1/catalog/products/not-a-uuid     → HTTP 400, content-type: text/plain
    body: "Invalid URL: Cannot parse `id` with value `not-a-uuid`: UUID parsing failed: invalid character: found `n` at 0"
GET /api/v1/catalog/clients/not-a-uuid       → HTTP 400, text/plain（同一 Path rejection）
GET /api/v1/catalog/custom-fields/not-a-uuid → HTTP 400, text/plain（同一 Path rejection）
GET /api/v1/identity/employees/not-a-uuid    → HTTP 500, text/plain  ← 見下方 LOW-R7，根因**唔係** UUID 解析
GET /api/v1/identity/employees/{valid-uuid}  → HTTP 500, text/plain  ← 同上（連合法 UUID 都一樣）
GET /api/v1/identity/employees/{valid-uuid}（完全無 token）→ HTTP 500, text/plain（連 401 都唔會行到）
GET /api/v1/nonexistent                      → HTTP 404 {"code":"NOT_FOUND","message":"找不到對應的路由", …}
GET /api/v1/catalog/products/{valid-uuid}    → HTTP 404 {"code":"NOT_FOUND","message":"找不到指定商品", …}
GET /api/v1/catalog/products/{valid-uuid}（無 token）→ HTTP 401 {"code":"UNAUTHORIZED", …}
```
即係話：**catalog 側只係「400 內容唔統一 + OpenAPI 冇宣告 400」**（LOW-2 範圍）；**identity 側嘅 500 係另一個獨立缺陷**（LOW-R7，見 §4），唔好同 LOW-2 綑埋一齊修。

### LOW-5（AC-4 歷史訂單追溯靠測試自建合成 fixture）→ **同意唔需要修**

1. 真實訂單表屬 M05／M06，喺呢個 US 唔可能真實滿足 AC-4 嘅前提 → 「修」本身無意義。
2. 作者**已經喺修正報告明確聲明咗限制**（`reports/M00-US-003-remediation.md:147`）：
   > 「AC-4 目前以測試合成 `historical_sales_orders` fixture 驗證軟刪除與追溯機制；repo 尚未有 M05／M06 真實訂單表。真實外鍵與歷史訂單追溯必須在 M05／M06 落地後重新驗證，本報告不宣稱該部分已有真實訂單證據。」
   → **冇過度宣稱，符合誠實要求** ✅
3. 我再獨立確認：API 層**完全冇物理刪除路徑**（全 crate 冇 `delete from`）、客戶 `name`/`contact_name`/`phone`/`email`/`address` 原地保留、`is_active=false` + `deactivated_at` → **軟刪除機制本身真實成立**，只係「歷史訂單可追溯」嗰半要等 M05／M06。

**唯一要留意**：呢個限制目前只存在於 `reports/M00-US-003-remediation.md`（同我呢份 report）。**建議**（見 LOW-R5）由 coordinator 補寫入 `docs/orca-run.md` 嘅「前置條件」段，令 M05／M06 開發者睇得到。

---

## 7. 限制與未核對項（誠實聲明）

1. **冇跑 playwright / 瀏覽器 E2E** —— 理由同第一輪（repo 無 E2E 基建，前端交付只有一個 hash 路由頁面）。前端以 **typecheck／lint／build／node --test ＋ 真 HTTP 實測 ＋ 程式碼閱讀** 驗證。**特別說明**：「UI 點擊『全部狀態』→ 請求帶 `status=all`」呢條鏈，我係用 **(a) 對 UI 實際呼叫嘅 `catalogListPath` 做 mutation 證明嘅單元測試**，加 **(b) 後端對 `status=all` 嘅真 HTTP 實測** 兩段各自驗證；**中間嗰段「onChange 有冇真係 set 到 status」我係靠讀 `CatalogPage.tsx:108` 判定，冇用瀏覽器點過**。
2. **Node type-stripping 只喺 v22.23.1 實測** —— CI 用 `node-version: "22"` 解到最新 22.x，我無法指定 CI 嘅確切 Node build；我以「≥22.18.0 預設開啟 type-stripping」作推論，並已實測證明對該下限嘅依賴存在（§3.4）。
3. **跨 org 隔離嘅第二個 org 係我用 SQL 直接 insert**（API 冇多 org 佈置流程），所以我驗證咗隔離**語意**，唔係驗證多 org 佈置流程。
4. **第一輪 → 第二輪嘅原始碼 diff 係重建嘅**，唔係 `git diff`：repo 呢啲檔案喺 HEAD 全部係 untracked（`git status` 只顯示 `M README.md`），所以我用 **檔案 mtime（>03:45）** ＋ **第一輪報告記錄嘅逐行內容** ＋ **第一輪 openapi 快照 `/tmp/openapi-r-us003.json`** 三者交叉還原改動面。openapi 側係**逐位元組可比對**（只差 1 行 description），Rust 側我逐個關鍵函式讀過現況並同第一輪引文比對。
5. **我自己嘅 probe 環境已清理**：三個 probe 資料庫 `lemon_probe_r2_20261228`／`lemon_probe_r2b_20261228`／`lemon_probe_r2c_20261228` 全部 `drop database`（實測 `DROP DATABASE` 成功，`select datname from pg_database where datname like 'lemon%'` → 只剩 `lemon`）；真 server 進程已 `TaskStop`（`lsof -nP -iTCP:8099 -sTCP:LISTEN` → free，`pgrep -fl lt-server` → none）；`lemon` 主庫 `lt_test_*` schema 數 **27 → 27（delta 0**，27 個全部係第一輪已確認嘅歷史遺留，每個含 492 張表，**本輪冇新增**）。
6. **命令使用量**：`cargo test --workspace` 跑了 **1** 次（上限 2）；`npm ci` 跑了 **1** 次（上限 2）；另跑過 **1** 次單檔 `cargo test -p lt-api --test m00_us_003`（用嚟量 schema 洩漏 delta，唔計入全量上限）；clippy 跑了 2 次（一次 cached、一次獨立 target dir 由零重編）。
7. **本人係 reviewer、冇參與實作** —— 唯一寫入檔案：`reports/M00-US-003-review-round2.md`；冇改任何 code／migration／docs／前端／openapi／CI，冇 `git add/commit/push/stash`，冇刪任何檔案（連我自己嘅 mutation 測試目錄都用咗全新唯一路徑，冇 `rm -rf`）。

---

## 8. 建議下一步（作者 / coordinator）

| # | 級別 | 位置 | 動作 |
| --- | --- | --- | --- |
| 1 | LOW-R1 | `.github/workflows/ci.yml`（frontend job） | 加 `run: npm run test --if-present` —— 令 MEDIUM-2 嘅回歸保護真係喺 CI 生效 |
| 2 | LOW-R2 | `web-admin/package.json` | 加 `"engines": { "node": ">=22.18.0" }` 或 script 補 `--experimental-strip-types` flag |
| 3 | LOW-R3 | `web-admin/src/api.ts:264` | `export function listPath` ＋ 同一組 2 條斷言 |
| 4 | LOW-R4 | `crates/lt-catalog/src/repository.rs:199` | `product_by_barcode` 改用內嵌 org 子查詢，統一寫法 |
| 5 | LOW-R5 | `docs/orca-run.md` | 補記 LOW-2（技術債表）＋ LOW-5（前置條件段），並同步入 dev／review worktree |
| 6 | LOW-R6 | `lt-catalog/src/models.rs:54` / `lt-identity/src/models.rs:46` | 統一未知 `status` 值嘅語意（列低優先技術債） |
| 7 | 交叉 Module | 見 §6 | LOW-2 技術債項需包含「Path rejection 統一 ＋ OpenAPI 補 400 宣告 ＋ 重生成 ＋ Redocly」 |
| 8 | 交叉 Module | `crates/lt-api/src/middleware.rs:229`／`routes/mod.rs:44-73`／`routes/identity.rs:336,399` | **LOW-R7**：`GET /api/v1/identity/*/{id}`（唔存在嘅 GET-by-id）→ 500 `text/plain`；技術債項要令未註冊 method／path 回 405／404 `ErrorEnvelope`，並處理 `AuthContext` extension 缺失（**同 LOW-2 分開兩條**） |

**結論：5 項必修（MEDIUM-1／MEDIUM-2／LOW-1／LOW-3／LOW-4）全部係產品碼層真修正，全部經我自己獨立嘅 EXPLAIN／真 HTTP／DB row／三方對帳驗證；AC-1…AC-4 ＋ DoD-1…DoD-5 全部仍然 PASS；新改動只引入 6 項 LOW（無 MEDIUM／無 BLOCKER），其中 CI 未接 `npm test` 同 Node 版本下限兩項建議喺本 US 收尾前順手處理。另**額外發現 1 項既有 LOW 缺陷 LOW-R7**（`GET /api/v1/identity/*/{id}` → 500 `text/plain`），經 diff 證實**係 M02 時代既有、非 US-003 引入、亦不影響 M03 任何路徑**，建議開**獨立**交叉 Module 技術債項（唔好同 LOW-2 綑埋）。**

**整體判定：PASS（可以收尾）。** 6＋1 項 LOW 全部唔阻本 US 交付；LOW-R1（CI 未接 `npm test`）同 LOW-R2（Node 版本下限未宣告）建議喺本 US 收尾前順手處理，因為兩項都直接影響 MEDIUM-2 嘅長期回歸保護。
