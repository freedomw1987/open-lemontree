# M00-US-003 最終交叉 Module 修正報告

日期：2026-12-28  
對應：`reports/M00-US-003-review-round2.md` LOW-R1／R2／R3／R4／R7

## LOW-R7：未註冊 method 不再產生 500 text/plain

### 根因與修正

1. `utoipa_axum::routes!` 同一次呼叫混合 collection 與 by-id paths，令 GET by-id 誤入 list handler。
   - `crates/lt-api/src/routes/mod.rs` 已把 employees／roles／stores／warehouses 全部拆成：
     - collection：list＋create
     - by-id：update＋delete
2. `rbac_scope` 之前只認 method＋path 完全命中；未註冊 method 不會載入 AuthContext。
   - `crates/lt-api/src/middleware.rs` 新增共用 `path_matches` 與 `is_protected_path`。
   - 受保護 path template 上即使是未註冊 method，也會先經過認證；不再讓 business extractor 因缺 AuthContext 而 panic。
3. `crates/lt-api/src/app.rs` 加全域 `method_not_allowed_fallback`。
4. `crates/lt-core/src/error.rs` 新增 `METHOD_NOT_ALLOWED` → HTTP 405，保留統一 `code/message/details/request_id` JSON 信封。
5. identity `manage(...)` 不再加內層 RequiredPermission extension；有效 route 的權限繼續由中央 PROTECTED_ROUTES 單一判定，M02 9 條測試全綠。

### 選定的 HTTP 語意

- 受保護 path 的未註冊 method，**無 token → 401 UNAUTHORIZED**。
- 同一請求帶有效 token → 注入 AuthContext 後由全域 fallback 回 **405 METHOD_NOT_ALLOWED**。
- 完全未知 path → 404 NOT_FOUND。
- 原因：受保護 namespace 不應在未認證時暴露更多操作資訊；已認證後，405 比 404 更準確表達「path 存在、method 未註冊」。兩者一律是 JSON ErrorEnvelope。

### 測試

新檔：`crates/lt-api/tests/error_envelope.rs`

- `m02_r7_identity_get_by_id_returns_401_or_405_envelope_without_extractor_panic`
  - employees／roles／stores／warehouses 四個 namespace、合法 UUID、無 token／有 token 全覆蓋。
- `m02_r7_unregistered_methods_and_paths_never_return_500_or_text_plain`
  - 掃描 auth/me、meta、identity permissions＋四 namespace、catalog products／clients／custom-fields。
  - 未註冊 method：無 token 401、有 token 405；未知 path 404。
  - 全部斷言不是 500、content-type 是 application/json、信封四欄位齊全。
  - `/api/v1/meta` 無 token 仍 401；catalog by-id 無 token 仍 401。
  - LOW-2 out of scope：已認證 catalog 壞 UUID 仍為原本的 400 text/plain，行為沒有被偷改。
- `m02_r7_identity_by_id_openapi_declares_405_error_envelope`
  - 四個 identity by-id 的 PUT／DELETE operation 都宣告 405＋`application/json` ErrorEnvelope。

實際結果：**3 passed; 0 failed; 0 ignored**。Log：`reports/m03-final-error-envelope.log`。

## LOW-R1：CI 執行前端測試

`.github/workflows/ci.yml` 的 frontend job 只新增：

```yaml
- name: test
  run: npm run test --if-present
  working-directory: web-admin
```

對 baseline 的 diff 只有以上 3 行；現有 npm ci／typecheck／lint steps 完全沒有改動。

## LOW-R2：Node 版本下限

`web-admin/package.json` 新增：

```json
"engines": { "node": ">=22.18.0" }
```

實測環境：`node --version` → **v22.23.1**。`npm ci` → 45 packages、0 vulnerabilities；`web-admin/package-lock.json` 與 baseline **byte-identical**。

## LOW-R3：identity listPath 測試

- `web-admin/src/api.ts`：`listPath` export 供直接契約測試。
- `web-admin/src/api.test.ts` 新增：
  - `M02 identity list URL sends status=all for every namespace`
  - `M02 identity list URL omits status when it is not provided`
- employees／roles／stores／warehouses 全部驗證有 status 就送出。
- 紅燈證據：修改前 `npm test` 回 `does not provide an export named listPath`。
- 最終 `npm test`：**4 pass / 0 fail**；typecheck／lint／build 全綠，Vite 23 modules、built in 76ms。

Log：`reports/m03-final-frontend.log`、`reports/m03-final-npm-ci.log`。

## LOW-R4：條碼 SQL 寫法統一（已完成）

- `PRODUCT_BY_BARCODE_SQL` 改用與其他 catalog 查詢相同的內嵌目前組織子查詢，移除額外 organization round trip。
- 測試仍使用產品碼同一 SQL 常數做真 `EXPLAIN ANALYZE`。
- products 節點仍是 **Index Scan using products_organization_barcode_key**；Index Cond 同時含 organization_id＋barcode。
- 測試的 Seq Scan 禁止條件精準限定為 `Seq Scan on products`，避免把只有一列 organizations 的 InitPlan 掃描誤判為商品全表掃描。
- 全 workspace 實測：Planning 0.136ms／Execution 0.025ms；HTTP 條碼查詢 31ms。

## 最終回歸

- `cargo fmt --all --check`：exit 0。
- `cargo clippy --workspace --all-targets -- -D warnings`：0 error／0 warning。
- `cargo test --workspace -- --nocapture`：

| Binary | 結果 |
| --- | --- |
| api | 5 passed |
| error_envelope（新） | 3 passed |
| M01 | 8 passed |
| M02 | 9 passed |
| M03 | 12 passed |
| server startup | 3 passed |
| core | 6 passed |
| enterprise | 3 passed |
| events | 4 passed |
| foundation auth/config/setup | 4／8／8 passed |

全部 0 failed／0 ignored。Log：`reports/m03-final-workspace-test.log`、`reports/m03-final-rust-check.log`。

- OpenAPI 已重生成；Redocly：**validated in 30ms**。
- `/tmp/m03-final-openapi.json` 與 repo 檔 diff：無輸出、exit 0。

Log：`reports/m03-final-openapi.log`。

## Out of scope／限制

- **LOW-2**：統一 Path rejection → ErrorEnvelope、逐個 `{id}` operation 補 400 宣告，仍按 coordinator 判定留待獨立交叉 Module 項；本輪只保證其既有行為沒有改變。
- **LOW-5**：真實歷史訂單外鍵追溯待 M05／M06，現階段仍是合成 fixture 證明軟刪除機制。
- **LOW-R5**：技術債記錄由 coordinator 在 `docs/orca-run.md` 處理，本 worker 沒有改 docs。
- **LOW-R6**：catalog／identity 對未知 status 的既有語意差異，本輪按指示不修改。
- 沒有修改 `docs/**`、既有 migration、prototype、spikes、README、ENGINEERING、docker-compose、`.env*` 或主工作區。
