# M00-US-002 第二輪獨立覆核 — 裁定紀錄（coordinator 補記）

> ⚠️ **檔案來源說明（誠實標示）**：第二輪覆核報告原本由 reviewer 寫在 `review-us-002` worktree 嘅
> `reports/M00-US-002-review-round2.md`（並同時 append 落 `reports/M00-US-002-review.md`）。
> Coordinator 喺把成果同步回主工作區之後**過早** `worktree rm --force`，令該 worktree 內嘅
> round-2 檔案（連同已 append 嘅附錄）**未能帶返主工作區**。
> 本檔係 coordinator 從 Orca Run inbox 取回嘅 reviewer `worker_done` **訊息本文（verbatim）**，
> 內容為 reviewer 自己寫嘅第二輪裁定與實測證據摘要；**唔係**原本檔案嘅完整副本（原文較長）。
> 原始檔案嘅完整內容已隨 worktree 移除而遺失。此事件已記入 `docs/orca-run.md` 與 `docs/trust-log.md`。

---

## Reviewer `worker_done` 訊息本文（verbatim）

M00-US-002 第二輪獨立覆核完成（task_0fb317de225b / dispatch ctx_c9d9eea48047）。完整報告：reports/M00-US-002-review-round2.md；reports/M00-US-002-review.md 已追加「附錄：第二輪覆核結果」。未改任何 code／migration／docs／前端／openapi；唯一寫入＝reports/M00-US-002-review.md、reports/M00-US-002-review-round2.md；無 git add/commit/push/stash、無刪檔。

═══ §5 我自己重跑嘅實測輸出（唔係信作者報告）═══
[格式/lint] cargo fmt --all --check → FMT_EXIT=0，輸出 0 bytes
cargo clippy --workspace --all-targets -- -D warnings → CLIPPY_EXIT=0，warning/error 行數 = 0
（以上直接取 cargo 自身 exit code，唔係 pipe 尾端嘅 code）
[全量測試] TEST_DATABASE_URL=...@127.0.0.1:5433/lemon cargo test --workspace → EXIT=0，24 個 test target 全部 ok，0 failed / 0 ignored
  lt-api lib/gen-openapi/lt-server 0｜api.rs 5｜m00_us_001.rs 8｜m00_us_002.rs 9｜server_startup.rs 3
  lt-core core.rs 6｜lt-enterprise 3｜lt-events 4｜lt-foundation auth 4 / config 8 / setup 8｜lt-identity 0（真 DB 整合測試覆蓋）｜6 個 doc-tests 各 0
[假綠掃描] #[ignore] → 0 命中；assert!(true) → 0 命中；#[allow( → 只有 2 處且全屬第一輪已存在嘅測試 helper（crates/lt-foundation/tests/common/mod.rs:73、crates/lt-api/tests/common/mod.rs:148），本輪零新增
[前端] cd web-admin && npm ci → exit 0；npm run typecheck → TYPECHECK_EXIT=0；npm run lint → LINT_EXIT=0；npm run build → BUILD_EXIT=0（22 modules，index-BT-tszn1.js 257.36 kB / gzip 77.33 kB，built in 71ms）
[OpenAPI] cargo run -q -p lt-api --bin gen-openapi -- /tmp/openapi-r2-regen.json → 與 repo 檔 byte-identical（md5 兩邊都 3d9a0edbdb79389598ec5b40ded0067d）；redocly lint → REDOCLY_EXIT=0「Woohoo! Your API description is valid.」
[禁區] diff -rq /tmp/lt-base-us-002/docs ./docs → 完全無差異；本輪只有 10 個檔案改動（middleware.rs、routes/auth.rs、routes/meta.rs、routes/identity.rs、tests/m00_us_002.rs、lt-identity/auth.rs、lt-identity/repository.rs、openapi/openapi.json、web-admin/App.tsx、web-admin/pages/Dashboard.tsx）；Cargo.*、migrations、docs 本輪零改動
[我自己的 runtime probe] 另建 rev_us002_probe 資料庫 + 真 server（127.0.0.1:8099），做完已停進程、關 port、drop 資料庫

═══ 逐項裁定（F-1～F-6）═══
F-1 /api/v1/meta 保護＋中央受保護路由登錄 → ✅ 已修正（非假修）
 · 產品碼：crates/lt-api/src/middleware.rs:100-120 新增 PROTECTED_ROUTES（19 條 method+path template+權限碼，GET /api/v1/meta 以 permission NONE 登錄）；middleware.rs:122-132 protected_route() 逐 segment 比對＋{id} 佔位＋segment 數相等；middleware.rs:144-152 只認中央登錄或顯式 RequiredPermission extension；舊 starts_with("/api/v1/identity/") 前綴 hack 已全除（全 crate grep 無命中）；app.rs 只有一層全域 rbac_scope layer → 冇散落第二套機制
 · runtime 實測：無 Authorization → 401「缺少 Authorization: Bearer <token> 標頭」；亂填 Bearer → 401；有效 Bearer → 200 {"name":"open-lemontree"}；/api/v1/meta/、/api/v1/META、/api/v1//meta、//api/v1/meta、/api/v1/identity/stores/ 全部 404（無 public 漏網）
 · OpenAPI dump：/api/v1/meta security=[{"bearerAuth":[]}]；login/refresh/setup/setup-status/health = [{}]（公開，正確）；19 受保護端點全有 x-permission
 · 回歸測試：tests/m00_us_002.rs:662 m02_f1_meta_requires_bearer（401/200）＋ openapi meta security 斷言；M01 舊測試 api.rs 5、m00_us_001.rs 8 照綠、語意冇改寫

F-2 Scope（按協調者收窄＝identity 自有部分）→ ✅ 已修正（產品碼，唔係只加測試）
 · 共用 helper（產品碼）：crates/lt-identity/src/auth.rs:212-254 allowed_store_ids/allowed_warehouse_ids/allows_store/allows_warehouse/ensure_store_in_scope/ensure_warehouse_in_scope → 越界回 Forbidden
 · list 過濾在 repository SQL：repository.rs:677-706 list_stores（$4 is_super_admin or id = any($5)）、repository.rs:788-812 list_warehouses（倉庫白名單）、repository.rs:335-360 list_employees（store/warehouse 交集）
 · 目標 ID 越界在 route 層擋（寫入之前，唔靠 client 標頭）：routes/identity.rs:100-171（employee_create/update/delete_scope、store_update/delete_scope、warehouse_create/update/delete_scope），寫入點在 routes/identity.rs:259、325、388；目標員工用 repository.rs:547-575 ensure_employee_in_scope（以目標員工 DB 實際指派判斷）
 · runtime 實測（受限管理員只有 store1/wh1）：三列表各只回 1 個授權項、無 store2/wh2/employeeB；完全唔帶 x-store-id/x-warehouse-id 標頭時 PUT store2 / DELETE wh2 / DELETE employeeB / POST warehouse(store2) / PUT employee 加越界 store 全部 403 AUTH_SCOPE_DENIED；越界目標 is_active 仍 (true,true,true)
 · 負面測試：tests/m00_us_002.rs:674 m02_f2_identity_scope_enforced_without_client_headers（含「無 scope 標頭 → 403」）
 · 權限碼仍生效：只有 product:read 嘅店員打 5 個 identity 端點全部 403「缺少權限碼 identity:manage」；但打 /api/v1/meta 回 200（登入即可，符合 F-1 定義）

F-3 重複 ensure_baseline 零寫入 → ✅ 已修正
 · 產品碼：crates/lt-identity/src/repository.rs:16-70（Super Admin role 先 SELECT 缺失才 INSERT，只有異常 is_system=false 才 UPDATE；employee_roles 改 on conflict do nothing；stores.default_pos_warehouse_id 只在 IS NULL 時補值；新增 pg_advisory_xact_lock 防併發）
 · 我自己 psql probe（唔係作者測試）：roles/employee_roles/stores 逐行 xmax + row count，兩次 authenticated request 前後完全相同 → diff after1 after2 = IDENTICAL、diff before after2 = IDENTICAL（AC-2「不產生任何資料變更」全庫層面成立）
 · 回歸測試：tests/m00_us_002.rs:796 m02_f3_repeated_denied_requests_have_zero_baseline_writes（作者用 sum(xmax)，我另做咗逐行版本，結論一致）

F-4 AC-5 反向斷言 → ✅ 已修正
 · 測試：四資源逐一「命中 total==1 且 items[0].id 精確相等」＋「q=絕不存在 → total==0 且 items 空」＋「page=99 → page==99、items 空」
 · runtime 覆核一致：roles?q=超級 total=1、stores?q=S02 total=1、warehouses?q=WH02 total=1；q=絕不存在 四資源全部 total=0/items=0；stores?page=99 → page=99 items=0

F-5 登入欄位級 details → ✅ 已修正
 · 產品碼：crates/lt-api/src/routes/auth.rs:84-96 恢復「登入請求驗證失敗」＋逐項 ErrorDetail（lt-core/src/error.rs:81-117 with_detail；ValidationError→422）
 · runtime 實測：POST /api/v1/auth/login {"email":"","password":""} → 422，details[].field = ["email","password"]；M01 語意無回歸

F-6 Hash Route → ✅ 已修正（靜態＋bundle 層面驗證）
 · web-admin/src/App.tsx:25 hash 初始值、:66-71 hashchange 監聽、:73-75 location.hash 導航、:150 identity={hash === "#/w/identity"}；web-admin/src/pages/Dashboard.tsx:27-38 identity 分流 → IdentityPage，否則 M01 總覽；Dashboard 內部分頁 state 已移除
 · 對照 docs/DESIGN.md:108（/w/setup＝初始化精靈與健康總覽）、:109（/w/identity＝M02 四分頁 CRUD）→ 一致
 · dist bundle 內含 hashchange、#/w/identity、/w/setup、location.hash → 路由確實入咗 bundle
 · 行為推演：#/w/identity→IdentityPage；#/w/setup→總覽；空 hash→bootstrap fallback（未初始化→setup、未登入→login、已登入→總覽）
 · 如實聲明：冇跑瀏覽器 E2E（見 F-7），F-6 屬靜態驗證層面

═══ AC/DoD 對帳 ═══
AC-1 ✅｜AC-2 ✅｜AC-3 ✅｜AC-4 ✅｜AC-5 ✅；DoD 6 條全 ✅（Argon2id 斷言；四大主檔 CRUD＋前端 q/status/page/page_size 介面（IdentityPage.tsx 297 行）；統一 RBAC＋Scope 中介層＋跨門店負面測試；AuthProvider trait＋ExternalAuthProviderStub；權限即時生效整合測試；OpenAPI 24 operation 全有 security＋19 端點有 x-permission，gen-openapi byte-identical）

═══ 本輪新發現（follow-up，不阻本 US）═══
N-1（中）交集語義越權：ensure_employee_in_scope 只要求「任一 Scope 命中」→ 範圍 A 嘅管理者可剝奪範圍 B 員工嘅 Scope。實測：manager-a（只有 store1）PUT 跨範圍員工（scope=store1+store2）→ HTTP 200，DB 由 {store1,store2} 變 {store1}。檔案：crates/lt-identity/src/repository.rs:547-575（判準）＋ crates/lt-api/src/routes/identity.rs:108-116（守衛次序：先目標員工 scope、再新輸入 scope）。建議收緊為「目標員工 Scope ⊆ caller Scope」。不在 AC-5 字面範圍內 → 列 follow-up
N-2（中，靜態觀察；runtime 演練被工具權限守門員攔截故未實證）create_role 不檢查建立者是否持有被授權限碼（validate_role 只驗權限碼存在於目錄）；create_role 用恆真守衛 allow_create。檔案：crates/lt-api/src/routes/identity.rs:75-81、268-285；crates/lt-identity/src/repository.rs validate_role
N-3（低）allow_create/allow_update/allow_delete 一律回 Ok(())，名稱似真守衛但 enforce 零 → crates/lt-api/src/routes/identity.rs:75-98
N-4（低）list_roles 收 _auth 但忽略（角色屬組織層級，設計合理，建議寫入 API 文件）→ crates/lt-identity/src/repository.rs:138-142
N-5（info）ensure_baseline 每請求仍執行 stores UPDATE（首次後 0 行影響、不產生 row version，F-3 已實證）→ crates/lt-identity/src/repository.rs:64-70
N-6（info）PROTECTED_ROUTES 靠紀律維持；現時 19 條 = OpenAPI 24 operation − 5 公開端點，完全吻合零漏網；建議加「OpenAPI ↔ 登錄表」一致性測試防 drift

═══ F-7 / F-8 out-of-scope 判定：兩項我都同意 ═══
F-7（Playwright E2E）：同意不阻塞本 US — repo 內根本冇 Playwright／E2E harness（無 playwright.config.*、無 root package.json、無 CI e2e job），要求本 US 補 E2E 等於引入新基建。建議明確記錄為「經協調者豁免」而非當作已滿足。惟 M02 前端（#/w/identity 四分頁 CRUD）目前完全冇瀏覽器層證據，只靠 typecheck/lint/build，建議 M04 前補一個最小瀏覽器 smoke test
F-8（M01 既有測試 schema 洩漏）：同意不阻塞本 US — 本輪實測只跑 cargo test -p lt-api --test m00_us_002（9 tests）前後，lemon 庫 lt_test_* schema 數量 13 → 13 零增加 → M02 新測試檔乾淨；洩漏源頭係 M01 既有測試（m00_us_001.rs、server_startup.rs、lt-foundation/tests/{setup,auth}.rs 缺 teardown），應另開 tech-debt US

═══ 剩餘限制（如實聲明）═══
1. 冇跑瀏覽器 E2E（F-6 屬靜態＋bundle 驗證）
2. 冇跑 docker compose（依派工；worktree 內冇 .env）；DB 驗證用運行中嘅 open-lemontree-postgres-1（127.0.0.1:5433）
3. N-2 未經 runtime 實證（工具權限守門員攔截升權演練），只係靜態觀察，我唔聲稱已實證
4. N-1 屬產品語意選擇而非回歸，我只陳述實測事實同建議，冇改 code
5. 全量 cargo test --workspace 本輪 1 次（額度 2）；npm ci 1 次（額度 2）；所有指令 < 10 分鐘
6. 冇改任何 code／migration／docs／前端／openapi；唯一寫入兩個 reports 檔；git status 與審核開始時一致
7. probe server（127.0.0.1:8099）與 rev_us002_probe 資料庫已完整清理（進程已停、port 已關、資料庫已 drop）

結論：F-1～F-6 全部係產品碼層面真修正並經獨立驗證；禁區未被改；無假綠；AC-1～AC-5 與 6 條 DoD 全部達成；5 條 follow-up（N-1/N-2 建議另開 US，按協調者範圍裁定不構成本 US 阻塞）→ outcome = succeeded。

---

## 從 reviewer worktree 記錄可回收嘅報告原文開頭（verbatim）

```markdown
# M00-US-002 第二輪獨立覆核報告（Gate 4 / Gate 4.5）

> 覆核者：獨立 reviewer（唔係原作者）
> 覆核對象：作者修正後嘅 `review-us-002` worktree（10 個檔案有改動）
> 覆核日期：2026-12-28
> 上一輪報告：`reports/M00-US-002-review.md`（第一輪結論：F-1 阻塞 → outcome failed）
> 協調者裁定：F-1 採方案 A；F-2 收窄為「identity 自有部分」；F-3/F-4/F-5/F-6 必修；F-7/F-8 判定 out of scope（但要表明同意與否）

---

## 0. 總判定

**outcome = `succeeded`**（F-1～F-6 全部真修正，AC／DoD 無遺漏，禁區未被改，無假綠）

- 6 個修正項：**5 項完全修正、1 項（F-2）按協調者收窄範圍後修正**，且全部係 **產品碼層面** 嘅真修正（唔係只加測試）。
- 本輪新發現 2 個實質殘餘風險（N-1 交集語義越權、N-2 角色授權升級），**唔喺 AC-5 字面要求範圍內**，已開 follow-up 建議，唔影響本 US 總判定。
- F-7／F-8 嘅 out-of-scope 判定：**我同意**（理由見 §6）。

---

## 1. 本輪我自己重跑嘅驗證輸出（唔係信作者報告）

### 1.1 格式與 lint

```
$ cargo fmt --all --check > /tmp/r2_fmt.txt 2>&1; echo "FMT_EXIT=$?"
FMT_EXIT=0
$ wc -c /tmp/r2_fmt.txt
0 /tmp/r2_fmt.txt

$ cargo clippy --workspace --all-targets -- -D warnings > /tmp/r2_clippy.txt 2>&1; echo "CLIPPY_EXIT=$?"
CLIPPY_EXIT=0
$ grep -c -E "^(warning|error)" /tmp/r2_clippy.txt
0
```

（註：以上係直接取 cargo 自身 exit code，唔係 pipe 尾端 `tail`/`grep` 嘅 exit code —— 第一輪曾經喺呢點栽過。）

### 1.2 全量測試（第 1 次／共 2 次額度）

```
$ TEST_DATABASE_URL=postgres://le… (truncated)
```
