# TECHDEBT-authz-fix5 — F-04 獨立驗證 review（review-f04）

日期：2026-12-29
Reviewer：**未參與實作**（獨立 worktree `freedomw1987/review-f04`）
被驗對象：`reports/TECHDEBT-authz-fix5.md`（作者宣稱 c 方案：所有 caller 一律同 org）
驗證基線：`e771b7d722314d3be82d95e941940e42bf709e67`（fix5 前 checkpoint，用 `git archive` ＋ `diff -rq` 逐位元組核對）

---

## 0. 最終裁定（先講結論）

| 項目 | 裁定 |
|---|---|
| **F-04 本體（員工建立／更新／刪除嘅跨 org 寫入）** | **PASS** —— 我自建第二 org 實測 9 條跨 org 路徑，全部 **403**（**唔係 500**）、**五表 before == after**、**審計零新增**；同 org 正路 5 條全部 200／201／204，**無誤殺** |
| **README 措辭** | **準確**，已撤走「可以管理任何 `organization_id`」嘅過盡陳述 |
| **回歸** | CE **245／0**、EE **204／0**、fmt 0、clippy（CE＋EE）0、openapi diff 0、Redocly valid、前端 **25／25**、禁區零差異（只 coordinator 兩帳檔）、migration 0001／0002／0003 byte-identical |
| **新發現（同類殘留）** | 🔴 **F-05（LOW）**：**角色端點仍然「先寫入後爆」——跨 org `PUT /api/v1/identity/roles/{id}` → HTTP 500 ＋ 半寫入（角色已改名、權限已換、審計 0 行）**；另有跨 org `DELETE /roles/{id}` → 204 跨 org 刪除、跨 org `POST /roles` → 201 但角色落喺 org#1 |

**建議**：F-04 **員工路徑可以收貨（PASS）**；但「跨 org 寫入一律先拒絕、絕不半寫入」呢句**未全面成立**（角色端點仲有同類 500 半寫入），建議另派一輪 fix 收窄角色／門店／倉庫端點。F-05 與 F-04 同級（LOW），觸達條件同樣需要人工改 `users.organization_id`，**不阻** F-04 收貨。

---

## 1. 我親手造嘅跨 org 實測（核心）

### 1.1 方法（唔係重跑作者測試）

- Reviewer **自撰**兩個測試（放喺 `/tmp/f04probe` 嘅 repo 副本，**原 repo 一個字都冇改**）：
  `crates/lt-api/tests/f04_indep.rs`、`crates/lt-api/tests/f04_residual.rs`。
- fixture 用 **SQL** 造第二個 org（繞過 `single_organization()`），並在測試內斷言
  `select id from organizations order by created_at limit 1` **唔等於** 新 org
  （即 `single_organization()` 仍然係 org#1 → 真正嘅「多過一間 org」情境）。
- 每個測試用 harness 自己嘅獨立 schema `lt_test_<uuid>`，跑完 `teardown()` drop（**冇碰 live 帳號、冇改 live 資料**）。
- 快照粒度：**5 張表**（`users`（含 `updated_at`）、`employee_roles`、`role_permissions`、
  `employee_store_scopes`、`employee_warehouse_scopes`）＋ **審計雙重計數**
  （`audit_logs` 總行數 ＋ `identity.employee.%` 分 action 行數）。

### 1.2 跨 org 四條主路徑 ＋ 側面 5 條（全部 403、零變更、零審計）

Setup：org#1 內有 Super Admin（`admin@lemon.test`）＋ 受限 manager（只有 `identity:manage`，
scope 限 org#1 門店／倉庫）＋ 同 org 下屬；org#2 內有自己嘅 role（帶 `identity:manage`）、
store、warehouse、employee（`indep-other@lemon.test`）。

| # | 情境 | 呼叫者 | HTTP | body code | 五表 before==after | 審計 before→after |
|---|---|---|---|---|---|---|
| A | `PUT /employees/{org2員工}`（改名＋改密） | **真 Super Admin** | **403** | `AUTH_SCOPE_DENIED` | ✅ 完全相同 | 2 → 2 |
| B | `PUT /employees/{org2員工}` | 受限 manager | **403** | `AUTH_SCOPE_DENIED` | ✅ | 不變 |
| C | `POST /employees`（role＋scope 皆 org#2） | Super Admin | **403** | `AUTH_SCOPE_DENIED` | ✅ | 不變 |
| C2 | `POST /employees`（role 合法、store 用 org#2） | 受限 manager | **403** | `AUTH_SCOPE_DENIED` | ✅ | 不變 |
| D | `DELETE /employees/{org2員工}` | Super Admin | **403** | `AUTH_SCOPE_DENIED` | ✅ | 不變 |
| D2 | `DELETE /employees/{org2員工}` | 受限 manager | **403** | `AUTH_SCOPE_DENIED` | ✅ | 不變 |
| E | 側面：目標員工**同 org**，但 `role_id` 屬 org#2 | Super Admin | **403** | `AUTH_SCOPE_DENIED` | ✅ | 不變 |
| F | 側面：目標員工同 org、role 同 org，但 `store_ids` 含 org#2 store | Super Admin | **403** | `AUTH_SCOPE_DENIED` | ✅ | 不變 |
| G | 側面：目標員工同 org、role 同 org，但 `warehouse_ids` 含 org#2 warehouse | Super Admin | **403** | `AUTH_SCOPE_DENIED` | ✅ | 不變 |

**逐位元組證據（A 個案，`users` 欄位，攻擊前後並列）**：

```
before: ...|c16e4eaf-0b4d-47fc-8b11-31becc5615b3|74d2a805-7b0d-441e-8211-00c2579b6d6f|INDEP Other Employee|indep-other@lemon.test|INDEP Other Role|true|2026-12-29 04:28:21.021023+00
after : ...|c16e4eaf-0b4d-47fc-8b11-31becc5615b3|74d2a805-7b0d-441e-8211-00c2579b6d6f|INDEP Other Employee|indep-other@lemon.test|INDEP Other Role|true|2026-12-29 04:28:21.021023+00
```
（`updated_at` 都一樣 → 連「update 咗但值無變」都冇發生。）

**「無半寫入」反證（要求嘅核心）**：
- 每一步都**同時**睇 `users`／`employee_roles`／`role_permissions`（＋ 兩張 scope 表）＋ 審計行數；
- 結果 **冇一條**出現「資料變咗但 audit = 0」；
- 反向亦成立：正常寫入（見 §2）**有**審計行（`identity.employee.updated=2`，對應兩次合法 PUT），
  即係審計機制本身正常運作，唔係「審計根本冇 write」。

**獨立判定：F-04 描述嘅舊症狀（「`users.name` 已 commit → 審計 trigger 拋錯 → 500 ＋ 零審計行」）喺員工路徑上已完全消失。**

### 1.3 讀碼確認守衛位置（寫入前，唔靠 rollback）

- `crates/lt-identity/src/repository.rs:449-466` — `update_employee` 新增 `caller_organization_id`，
  目標 org 不同即 `Forbidden`，**發生喺任何驗證／password hash／transaction begin／SQL UPDATE 之前**。
- `crates/lt-identity/src/repository.rs:572-592` — `ensure_employee_in_scope` **喺 Super Admin 豁免之前**先比對目標員工 org。
- `crates/lt-identity/src/repository.rs:641-672` — `ensure_employee_assignment_organization` 查 role org、
  store org、warehouse 所屬 store org。
- `crates/lt-api/src/routes/identity.rs:153-198` — create／update／delete 三個 scope guard。

---

## 2. 正路唔誤殺（重點位）

| # | 情境 | 呼叫者 | 期望 | 實測 |
|---|---|---|---|---|
| H1 | 同 org 更新員工 | Super Admin | 200 | **200 OK**（body 含 `id`／`role`／`store_ids`／`warehouse_ids`） |
| H2 | 同 org 更新自己 scope 內下屬 | 受限 manager | 200 | **200 OK** |
| H3 | 同 org 建立員工 | Super Admin | 201 | **201 Created** |
| H4 | 同 org 停用員工 | Super Admin | 204 | **204 No Content** |
| H5 | 同 org 停用自己 scope 內下屬 | 受限 manager | 204 | **204 No Content** |

**冇「一刀切」誤殺**：9 條跨 org 全部 403 之餘，5 條合法路徑全部 2xx。審計亦正常收 2 行 `identity.employee.updated`。

---

## 3. README 措辭判斷

改後（`crates/lt-identity/README.md` 全文只有 7 行，關鍵句如下）：

> Open LemonTree 目前採用**每間企業一個獨立實例、單組織多門店**的部署模型，而非多租戶共庫。Super Admin 是實例的最高權限角色，但員工建立／更新／刪除仍要求**目標員工、角色、門店及倉庫全部屬於 caller 的 `organization_id`**；Super Admin 亦不例外。跨 `organization_id` 寫入會在資料變更前以 403 拒絕，不會先 commit 再因審計 entity 不同 org 而變成 500 半寫入。
>
> 非 Super Admin 另受角色權限、受保護帳號及門店／倉庫 Scope 限制。現時單組織部署不會出現合法的跨 org 寫入；若將來正式支援多組織共庫，必須先加入明確的 tenant 邊界與 `organization_id` 檢查，不能把目前的實例全域規則當成多租戶隔離。

**判斷：準確。**
- ✅ 已完全撤走「Super Admin … 可以管理實例內任何 `organization_id` 的員工」呢句過盡陳述；
- ✅ 新句嘅每個要素都**同我實測一致**（目標員工／角色／門店／倉庫四樣都要同 caller org；Super Admin 唔例外；403 喺資料變更前）；
- ✅ 冇再聲稱已有多租戶隔離，並保留「未來多組織共庫要先加 tenant 邊界」嘅警告；
- 🔸 **小提醒（LOW-R，唔阻）**：README 只講**員工**寫入；實際**角色／門店／倉庫**端點仲有同類跨 org 寫入（見 §5 F-05），
  文件範圍同實際邊界有輕微落差 —— 屬「文件冇講錯，但系統仲有洞」，唔係措辭失準。

---

## 4. 回歸（全部 reviewer 親手跑，前台逐條）

### 4.1 格式／靜態檢查

```
cargo fmt --all --check                                   → exit 0（0 bytes）
cargo clippy --workspace --all-targets -- -D warnings     → exit 0，0 error／0 warning
cargo clippy -p lt-api --features ee --all-targets -- -D warnings → exit 0，0 error／0 warning
```

### 4.2 CE 全量（baseline 245 唔准跌）

```
TEST_DATABASE_URL=postgres://lemon:***@127.0.0.1:5433/lemon cargo test --workspace --no-fail-fast
→ exit 0；62 個 test target；passed 合計 = 245；failed 合計 = 0
```
（逐 binary 明細見 `/tmp/ce_test.txt`；總數 **245／0**，同 fix4 baseline 一致，**冇跌**。）

### 4.3 EE 全量

```
cargo test -p lt-api --features ee --no-fail-fast
→ exit 0；passed 合計 = 204；failed = 0；其中 techdebt_authz = 14（= fix4 嘅 13 + F-04 一條）
```
（明細 `/tmp/ee_test.txt`；**EE 204／0**，同作者宣稱一致。）

### 4.4 OpenAPI ＋ Redocly

```
cargo run -q -p lt-api --bin gen-openapi -- /tmp/f04_openapi_regen.json   → exit 0（wrote …）
diff /tmp/f04_openapi_regen.json openapi/openapi.json                      → diff 0 bytes（exit 0）
npx @redocly/cli lint openapi/openapi.json
  → exit 0；"validated in 74ms"；"Woohoo! Your API description is valid. 🎉"；8 warnings（既有 no-unused-components 等）
```

### 4.4b 前端 web-admin

```
npm ci --no-audit --no-fund      → exit 0（48 packages；worktree 本來無 node_modules）
npm run typecheck (tsc --noEmit) → exit 0
npm run lint (oxlint)            → exit 0
npm test (node --test src/*.test.ts)
  → exit 0；# tests 25、# pass 25、# fail 0   ← 前端 25/25 ✅
```
（`web-admin/node_modules/` 已在 `.gitignore`，屬建置產物，非 repo 檔案改動。）

### 4.5 禁區＋migration（基線 = checkpoint `e771b7d`，`git archive` 逐位元組比對）

```
docs/**            → 只 docs/orca-run.md、docs/trust-log.md 有差異（＝ coordinator 兩帳檔，允許）
prototype/**       → 0
根 README.md       → 0
ENGINEERING.md     → 0
根 compose（docker-compose.yml / docker-compose.runtime-role.yml）→ 0
.env.example       → 0
guides/**          → 0
pos-terminal/**    → 0
infra/**           → 0
.github/**         → 0
docker/**          → 0
lt-enterprise/migrations/0001,0002,0003 → byte-identical
lt-identity/migrations                   → byte-identical
```
全樹差異（除 reports/ 新增報告外）只有 4 個檔，同作者宣稱**完全一致**：
`crates/lt-api/src/routes/identity.rs`、`crates/lt-api/tests/techdebt_authz.rs`、
`crates/lt-identity/README.md`、`crates/lt-identity/src/repository.rs`。

---

## 5. 新發現

### 🔴 F-05（LOW，同 F-04 同類）—— 角色端點仍然「先寫入後爆」500 半寫入

**成因（讀碼）**：`update_role`（`crates/lt-identity/src/repository.rs:207-240`）**完全冇 org 檢查**
（只查 `is_system`），route `update_role`（`crates/lt-api/src/routes/identity.rs:489-533`）亦冇 org 守衛；
寫入 commit 完之後先記 `identity.role.updated` 審計，而審計 trigger
（`crates/lt-enterprise/migrations/0003_employee_update_audit.sql:43`）要求
「目標 role 嘅 `organization_id` == 事件 `organization_id`」→ 跨 org 就 `raise exception` → **HTTP 500**。
即係：**角色已改名、權限已換、關聯 `users.role` 已改，但審計 0 行** —— 同 F-04 原本嘅症狀一模一樣。

**Reviewer 自撰實測**（`/tmp/f04probe/crates/lt-api/tests/f04_residual.rs`，一次性隔離 schema）：

做法：SQL 開第二個 org → 把管理員本人 `users.organization_id` 改成 org#2 → 用**同一組帳密重新登入**
（token 由 `users` 表帶 org）→ 攞到「org2 身份」嘅 Super Admin token → 打 org#1 嘅角色端點。

```
[SETUP]    create role in org1 (org1=9ba90f57-…)          status=201
[RESIDUAL1] cross-org PUT /identity/roles/{id}
            status=500 Internal Server Error
            body={"code":"INTERNAL_ERROR","message":"Audit Log 寫入失敗；請檢查受控寫入通道",…}
            before: roles[...|95df77bb-…|9ba90f57-…|INDEP Org1 Role|org1 owned|true]
                    audit_total=2
            after : roles[...|95df77bb-…|9ba90f57-…|INDEP Org1 Role RENAMED|changed by org2|true]
                    audit_total=2          ← 審計零新增
            role name after = INDEP Org1 Role RENAMED     ← 半寫入（已 commit）
[RESIDUAL2] cross-org DELETE /identity/roles/{id}         status=204 No Content
            → org1 嘅角色被跨 org 刪除（原子，但屬跨 org 破壞性寫入、零審計）
[RESIDUAL3] cross-org POST /identity/roles                status=201 Created
            created role organization_id = 9ba90f57-…（＝ org#1）
            → caller 係 org#2，但新角色落喺 org#1（跨 org 寫入；此端點唔記審計，所以冇 500）
```

**影響**：F-05 同 F-04 級別（LOW）——觸達條件同樣要人工把 `users.organization_id` 改到別的 org
（現行單組織部署唔會自然出現）。但佢**證明「跨 org 寫入唔會半寫入」呢個 invariant 喺 fix5 之後仍然唔成立**。

**同一模式（讀碼，未實測）**：
- `create_store`（`repository.rs:784-802`）用 `single_organization()` 而唔對 caller org → 跨 org caller 建嘅門店落 org#1；
- `create_warehouse`（`repository.rs:897-909`）淨係 `validate_store_exists(input.store_id)` → 掛喺其他 org 嘅門店都俾建；
- `delete_role`（`repository.rs:242-269`）同樣零 org 檢查。

**建議修法（比照 fix5 手法）**：`update_role`／`delete_role`／`create_role`／`create_store`／`create_warehouse`
一律要求「目標／新建主檔嘅 `organization_id` == caller `organization_id`」，**喺 transaction begin 之前**拒絕 → 403，
唔好靠 rollback（審計 trigger 係 commit 之後先爆，rollback 救唔到）。

### 🟡 其他觀察（非阻）

1. **403 訊息語意偏粗**：跨 org 越權同「系統保護資料不可修改或刪除」共用同一句
   （`routes/identity.rs:47-52` → `IdentityError::Forbidden`）。實際上兩者唔同類，會令日後 log 分唔到。
   （LOW-R，唔影響本次裁定。）
2. **審計成功路徑**：`identity.employee.updated` 有 before／after ＋ `password_changed` 旗標（fix4 已做），
   本輪 2 次合法 PUT → 2 行審計，數目吻合，冇見多寫或漏寫。

---

## 6. 未驗證／未能核實項（如實標）

| 項目 | 狀態 |
|---|---|
| **前端 25/25**（`typecheck`／`lint`／`test`） | ✅ **已驗**：typecheck exit 0、lint exit 0、`# tests 25 / # pass 25 / # fail 0` |
| **Redocly valid** | ✅ **已驗**：exit 0、`Woohoo! Your API description is valid. 🎉`、8 warnings（既有） |
| **pos-terminal 測試** | 未列入本輪必查項，未跑 |
| **跨 org `POST /stores`、`POST /warehouses`** | 只讀碼確認無 org 守衛，**未 runtime 實測**（見 F-05 補充） |
| **`update_role` 跨 org 嘅 `role_permissions`／`users.role` 連帶改動** | 已由 before/after 快照見到 `roles.name` 變；`users.role` 該次因無員工指派而未變動 |
| 我自撰測試嘅 **CE 版本** | 未跑（自撰測試為 `#![cfg(feature = "ee")]`，因需 `audit_logs` 表） |
| **超時情況** | 本輪實際工作量超出 30 分鐘時間盒（cargo 全量 ＋ 兩輪自撰實測 ＋ 前端安裝），已按「未核完如實標」原則補齊上述全部必查項並標明差距 |

---

## 7. 方法與紀律

- **冇改任何 repo 檔案**：只寫本報告 `reports/TECHDEBT-authz-fix5-review.md`；
  自撰測試放喺 `/tmp/f04probe`（repo 副本），輔助證據喺 `/tmp/*.txt`。
- **冇** `git add/commit/push/stash`，**冇**刪檔，**冇**跑根 `docker compose`，**冇**改 live 帳號。
- 所有 cargo 指令**逐條前台**跑（無 `run_in_background`、無串多條）。
- 一次性隔離庫用 harness 自帶 `lt_test_<uuid>` schema，跑完 `teardown()` drop（`lt_test_*` 殘留 schema 係**本輪之前**已存在嘅既有污染，本輪冇新增、亦冇亂清）。

---

## 8. 一句話總結

F-04 講嘅嘢（員工跨 org 寫入先寫入後爆）**真係修好咗**，我用自己造嘅第二 org 情境 9 條跨 org 路徑全部 403 零變更零審計、正路 5 條全部 2xx，CE 245／EE 204 唔跌、openapi／禁區／migration 全部乾淨 —— **可以收貨**；
但同一個「跨 org 先 commit 後審計 trigger 爆 → 500 ＋ 零審計行」嘅洞**仲喺角色端點**（`PUT /identity/roles/{id}` 實測 500 ＋ 角色已改名），**建議另派一輪 fix**。
