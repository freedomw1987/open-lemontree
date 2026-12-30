# REPAIR: M09 Purchasing wiring 重新接入

## 1. 診斷與缺失清單

修復前先跑 `TEST_DATABASE_URL=... cargo test --workspace`：`m00_us_011` 為 **0 passed / 8 failed**，8 個測試都在建立供應商時收到 `404 NOT_FOUND / 找不到對應的路由`；`crates/lt-purchasing/**`、`routes/purchasing.rs`、M09 測試及前端頁面其實仍在。由倖存 route、model、repository 及測試反推，確認並補回以下接入點：

| 檔案 | 原本缺失 | 本次補回 |
|---|---|---|
| `Cargo.toml` | workspace 沒有 `crates/lt-purchasing` member | 在 `lt-pos` 後加入 member |
| `Cargo.lock` | 沒有 `lt-purchasing` package／`lt-api` 對它的依賴記錄 | 由 Cargo 重新解析並更新 lockfile |
| `crates/lt-api/Cargo.toml` | 沒有 `lt-purchasing` path dependency | 加入 `../lt-purchasing` |
| `crates/lt-api/src/routes/mod.rs` | 沒有 module 宣告及 9 個 endpoint 掛載 | 宣告 `purchasing`，掛上 suppliers 5 個、purchase orders 3 個、returns 1 個 handler |
| `crates/lt-api/src/middleware.rs` | 中央 RBAC registry 沒有 M09 method/path/permission | 加 4 個權限常數及全部 9 條 `PROTECTED_ROUTES` |
| `crates/lt-identity/src/permissions.rs` | M09 只有 `purchasing:manage`，其餘 3 個是 dead code | 補 `purchasing:receive`、`purchasing:return`、`purchasing:read`，並保留 manage |
| `crates/lt-api/src/openapi.rs` | 沒有 M09 request/response/page schema 註冊 | 註冊 11 個模型及 `PurchasingPage<Supplier>`、`PurchasingPage<PurchaseOrder>`；paths 由既有 route annotation 自動合併 |
| `crates/lt-api/src/bin/server.rs` | API 啟動沒有套用 M09 migrations | 在既有 module migrations 後執行 `lt_purchasing::migrate`，失敗時 fail-fast |
| `crates/lt-api/tests/common/mod.rs` | 測試 schema 沒有 M09 tables/functions/guards | 測試 harness 加 `lt_purchasing::migrate` |
| `web-admin/src/api.ts` | 沒有 M09 型別及 API client | 補 Supplier/PO/Return 型別、query builder 接入及 7 個頁面所需 API 方法 |
| `web-admin/src/App.tsx` | 沒有 `#/w/purchasing` hash route | 加入 route flag 並傳給 Dashboard |
| `web-admin/src/pages/Dashboard.tsx` | 沒有 M09 導航及頁面 render 分支 | 加「供應商與採購」按鈕、purchasing prop 及 `PurchasingPage` 分支 |
| `web-admin/src/components.tsx` | `PurchasingPage` 引用的共用 `ConfirmDialog` 不存在 | 補回可及性 dialog、取消/確認按鈕、busy 狀態及多行說明 |
| `openapi/openapi.json` | 沒有 M09 operations/schemas | 只用 `gen-openapi` 重新生成，沒有手改 |

`routes/purchasing.rs` 沒有自訂 body 上限或額外狀態注入需求，因此 `middleware.rs` 的 body guard 不需加 M09 分支。

### 額外發現：3 個既有測試的 M09-compatible fixture 亦被回退

第一次接通後的全量回歸顯示 `m00_us_005a` 19/20、`m00_us_005a_review` 17/18、`m00_us_010` 13/14。失敗原因不是業務實作退步，而是舊 fixture 使用隨機 POS journal/ledger reference，抵觸倖存的 M09 `0002_dual_write_invariants.sql`。本次只做下列 fixture 兼容修復，**沒有修改或刪弱任何斷言**：

- `m00_us_005a.rs`：negative custom journal fixture 在同一 transaction 建立 journal 並把 pending order 連到該 journal，讓 deferred invariant 可正確 COMMIT；原有各類錯誤斷言及 pending 狀態斷言不變。結果由 19/20 回復 **20/20**。
- `m00_us_005a_review.rs`：runtime 成功路徑由假 `pos_sale`/random UUID 改為合法 `receipt` + nil reference + 真 FIFO cost JSON；raw insert 必被拒的斷言不變。結果由 17/18 回復 **18/18**。
- `m00_us_010.rs`：shared-transaction fixture 使用合法 `manual` source 及空 source id；rollback/commit 次數斷言不變。結果由 13/14 回復 **14/14**。

沒有改動 `routes/purchasing.rs`、`lt-purchasing/**`、`m00_us_011*.rs`、`PurchasingPage.tsx`、`purchasing.ts`、`purchasing.test.ts`，亦沒有改任何既有 migration。

## 2. Rust 驗收實測

### 2.1 M09 單獨測試

```text
m00_us_011:              test result: ok. 8 passed; 0 failed
m00_us_011_review_fixes: test result: ok. 4 passed; 0 failed
```

### 2.2 最終 `cargo test --workspace`

全量指令共跑 3 次（初診、接線後回歸、fixture 兼容修復後最終回歸）；以下為第 3 次實際結果。全部 binary 逐個列出，沒有隱藏 0-test binary：

```text
lt_accounting lib: 0 passed
lt_accounting domain: 3 passed
lt_api lib: 0 passed
lt_api gen_openapi bin: 0 passed
lt_api lt_server bin: 0 passed
lt_api api: 5 passed
lt_api error_envelope: 3 passed
lt_api m00_us_001: 8 passed
lt_api m00_us_002: 9 passed
lt_api m00_us_003: 12 passed
lt_api m00_us_004: 18 passed
lt_api m00_us_005a: 20 passed
lt_api m00_us_005a_review: 18 passed
lt_api m00_us_006: 18 passed
lt_api m00_us_006_review_fixes: 1 passed
lt_api m00_us_007: 17 passed
lt_api m00_us_010: 14 passed
lt_api m00_us_010_provisioning: 2 passed
lt_api m00_us_010_review_fixes: 10 passed
lt_api m00_us_010_shell_provisioning: 1 passed
lt_api m00_us_011: 8 passed
lt_api m00_us_011_review_fixes: 4 passed
lt_api role_guard: 0 passed
lt_api server_startup: 3 passed
lt_catalog lib: 0 passed
lt_catalog csv_io: 3 passed
lt_core lib: 0 passed
lt_core core: 6 passed
lt_enterprise lib: 0 passed
lt_enterprise enterprise: 3 passed
lt_events lib: 0 passed
lt_events events: 4 passed
lt_foundation lib: 2 passed
lt_foundation auth: 4 passed
lt_foundation config: 8 passed
lt_foundation setup: 8 passed
lt_identity lib: 0 passed
lt_inventory lib: 2 passed
lt_plugins lib: 0 passed
lt_plugins m07_unit: 4 passed
lt_pos lib: 3 passed
lt_purchasing lib: 2 passed
Doc-tests lt_accounting: 0 passed
Doc-tests lt_api: 0 passed
Doc-tests lt_catalog: 0 passed
Doc-tests lt_core: 0 passed
Doc-tests lt_enterprise: 0 passed
Doc-tests lt_events: 0 passed
Doc-tests lt_foundation: 0 passed
Doc-tests lt_identity: 0 passed
Doc-tests lt_inventory: 0 passed
Doc-tests lt_plugins: 0 passed
Doc-tests lt_pos: 0 passed
Doc-tests lt_purchasing: 0 passed
TOTAL: 223 passed; 0 failed
```

### 2.3 Format / Clippy

```text
cargo fmt --all --check                         exit 0
cargo clippy --workspace --all-targets -- -D warnings
Finished dev profile; 0 warning;               exit 0
```

## 3. OpenAPI 驗收實測

執行：

```text
cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json
cargo run -q -p lt-api --bin gen-openapi -- /tmp/m09-openapi-regen.json
diff -u openapi/openapi.json /tmp/m09-openapi-regen.json
```

結果：`OPENAPI_DIFF_EXIT=0`，diff 檔 **0 bytes / 0 行差異**。

M09 共 **9 個 operations**；以下每個 operation 實際都有 `security=[{"bearerAuth":[]}]` 及表列 `x-permission`：

| Method | Path | x-permission |
|---|---|---|
| GET | `/api/v1/purchasing/suppliers` | `purchasing:read` |
| POST | `/api/v1/purchasing/suppliers` | `purchasing:manage` |
| GET | `/api/v1/purchasing/suppliers/{id}` | `purchasing:read` |
| PUT | `/api/v1/purchasing/suppliers/{id}` | `purchasing:manage` |
| DELETE | `/api/v1/purchasing/suppliers/{id}` | `purchasing:manage` |
| GET | `/api/v1/purchasing/purchase-orders` | `purchasing:read` |
| POST | `/api/v1/purchasing/purchase-orders` | `purchasing:receive` |
| GET | `/api/v1/purchasing/purchase-orders/{id}` | `purchasing:read` |
| POST | `/api/v1/purchasing/purchase-orders/{id}/returns` | `purchasing:return` |

Redocly（CI 同一指令）：

```text
npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json
openapi/openapi.json: validated in 64ms
Woohoo! Your API description is valid. 🎉
exit 0
```

## 4. 前端驗收實測

先以 `npm ci` 還原未安裝的 dependencies，再跑完整四關：

```text
npm run typecheck   exit 0（tsc --noEmit）
npm run lint        exit 0（oxlint，0 warning）
npm test            22 tests; 22 passed; 0 failed
  其中 purchasing.test.ts M09：4 passed
npm run build       exit 0
  tsc --noEmit && vite build
  33 modules transformed
  dist/index.html                  0.42 kB / gzip 0.31 kB
  dist/assets/index-BZtkIQT-.css  21.19 kB / gzip 4.88 kB
  dist/assets/index-pCh1nMu4.js  363.04 kB / gzip 97.66 kB
```

最終測試總數沒有減少。React test renderer 的 deprecation/act 提示是既有非失敗輸出，22 個測試全部通過。

## 5. M09 真 API 端到端自測

使用獨立暫時 PostgreSQL database 啟動真正 `target/debug/lt-server`，透過 HTTP/curl 完成初始化、登入、建立兩件商品及下列 M09 流程；不是 mock。實際輸出：

```text
SETUP status=201 warehouse_id=eb5b4ab7-d727-467d-9a0e-9ab7cdddb121
LOGIN status=200
PRODUCTS status=201,201
CREATE_SUPPLIER status=201 id=f4c10690-b5da-47a1-8a7f-e247c7057452 code=E2E-SUP
MULTI_ITEM_RECEIPT status=201 po_no=PO-6E9165CBF819 total_cost=57.0370 lines=2 ledger_ids=2 journal_entry_id=56683518-dcab-4f75-afed-bf46a026231a
PARTIAL_RETURN status=201 return_no=PR-402C7E8D8AC5 total_cost=12.3456 original_po_id=6e9165cb-f819-4c85-958b-875c41762abb
ORDER_AFTER_RETURN status=200 order_status=partially_returned returned_quantity=1.0000 total_cost=57.0370
FILTERED_LIST status=200 total=1 item_status=partially_returned item_total_cost=57.0370
E2E_RESULT=PASS
```

收貨兩行為 `2 × 10.0001 = 20.0002` 與 `3 × 12.3456 = 37.0368`，合計與 API 的 `57.0370` 精確一致；退貨其中一行 1 件，成本 `12.3456`，原 PO 進入 `partially_returned`，供應商 + 狀態 + PO 關鍵字篩選只回傳該單。完成後已停止暫時 server、確認 port 18089 關閉，並 drop 暫時 database（剩餘 E2E DB 數量 0）。

## 6. 殘留風險／未做項

- 未跑 GitHub Actions 或真瀏覽器點擊測試；本地 Rust、OpenAPI、前端及真 HTTP API 驗收全部完成。
- 前端測試輸出仍有既有的 React test renderer deprecation／`act(...)` 提示，但沒有 test failure，今次沒有擴大處理非 M09 測試架構。
- 沒有 `git add/commit/push/stash`，沒有刪檔，沒有跑 `docker compose`；所有指令均在 10 分鐘內完成。
