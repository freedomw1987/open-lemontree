# M00-US-008 · 第二輪修正交付（Audit 合併回歸）

## 結論

四個主工作區 EE 失敗的根因是**產品合併回歸，不是測試基建／fixture 問題**。合併 M07/M09 時，主工作區把 M08 已完成的五類 `AuditEvent` 接線覆蓋刪除；本 worktree 保留正確接線，因此同一條 EE 測試命令全綠。

本輪沒有再放寬任何斷言，沒有修改 M07/M09，沒有修改既有 migration，亦沒有再次改變 M08 產品行為。已把「主工作區 → 本 worktree」的五個 route 修復差異輸出到 `reports/M00-US-008-review-fix2-audit-wiring.diff`，供合併時恢復接線。

## 根因證據

主工作區與本 worktree 的 Enterprise runtime、audit secret、migration、`m00_us_008.rs` 均相同；差異在 `crates/lt-api/src/routes/**`：

| 被覆蓋的產品接線 | 主工作區回歸 | 本 worktree 正確行為 | 對應失敗 |
|---|---|---|---|
| 成功登入 | 直接回 200，不建立 `auth.login` event | 建立含 actor／IP／snapshot／request id 的 event，Audit 失敗 fail closed | AC1 的 `csv.contains("auth.login")` |
| 角色更新 | 只更新 repository | 記錄 `identity.role.updated` before/after | AC2 五類事件 |
| 商品價格更新 | 只更新 repository | 價格有變時記錄 `catalog.product.price_changed` | AC2、MEDIUM2 source IP |
| 盤點核准 | 只更新 repository | 記錄 `inventory.stock_take.approved` before/after | AC2 |
| POS refund | 只回 201 | 記錄 `pos.return.completed` before/after | AC2 |

因此：
- `m08_ac1...` 的 CSV 沒有 `auth.login`。
- `m08_ac2...` 找不到完整五類敏感事件。
- `m08_review_high1...` 的 AuditHook 收不到預期事件，`count==2` 無法成立。
- `m08_review_medium2...` 的商品價格更新沒有 Audit row，source IP 查詢失敗。

這不是 `LT_AUDIT_HMAC_SECRET` fixture 問題：本 worktree 使用相同 DB、secret 配置與測試斷言，四個指定測試及整個 EE suite 均通過。

## 修正內容

- 恢復／保留五類 route 的 Audit 寫入；使用既有 `crate::audit::record`，由 `EeAuditHook` 每請求檢查 License 並帶 HMAC attestation。
- 保持 route request headers 的實際 source IP 傳遞（`ConnectInfo` middleware 仍為權威來源）。
- 保持 Audit 寫入失敗時回 500、不偽報核心操作成功。
- 測試 `m00_us_008.rs` 與 `m00_us_008_hardening.rs` 原樣保留，無刪除／放寬斷言。

本輪實際新增交付物：
- `reports/M00-US-008-review-fix2-audit-wiring.diff`
- 本報告及測試 logs。

## 本 worktree 驗證

環境：`TEST_DATABASE_URL=postgres://lemon:***@127.0.0.1:5433/lemon`、`CI=1`、`LT_PROVISION_PSQL=scripts/psql-direct-docker.sh`。

| Gate | 命令 | 結果 | 證據 |
|---|---|---|---|
| EE API 全量 | `cargo test -p lt-api --features ee --no-fail-fast` | **156/156，4 個指定測試全過** | `reports/M00-US-008-review-fix2-reproduce.log` |
| CE workspace | `cargo test --workspace --no-fail-fast` | **195/195**（本 worktree 不含 M07/M09 測試） | `reports/M00-US-008-review-fix2-workspace-ce.log` |
| Enterprise EE | `cargo test -p lt-enterprise --features ee` | **6/6** | `reports/M00-US-008-review-fix2-enterprise-ee.log` |
| Format | `cargo fmt --all --check` | PASS | `reports/M00-US-008-review-fix2-fmt.log` |
| CE Clippy | `cargo clippy --workspace --all-targets -- -D warnings` | PASS | `reports/M00-US-008-review-fix2-clippy-ce.log` |
| EE Clippy | `cargo clippy -p lt-api --all-targets --features ee -- -D warnings` | PASS | `reports/M00-US-008-review-fix2-clippy-ee.log` |
| Frontend tests | `npm test` | **15/15** | `reports/M00-US-008-review-fix2-frontend-tests.log` |
| Frontend | typecheck / lint / build | PASS | 對應 `M00-US-008-review-fix2-frontend-*.log` |
| OpenAPI | 重新生成 vs committed | zero diff | `reports/M00-US-008-review-fix2-openapi-diff.log` |
| Redocly | `npx --no-install @redocly/cli lint --config ../openapi/redocly.yaml ../openapi/openapi.json` | valid | `reports/M00-US-008-review-fix2-redocly.log` |

## 範圍／殘餘風險

- 沒有改 `crates/lt-plugins/**`、`crates/lt-purchasing/**`，沒有改任何既有 migration。
- 本 worktree 的 CE 總數是 195，不是主工作區含 M07/M09 的 230；本輪只宣稱本 worktree 兩模式綠，沒有宣稱未執行的主工作區全量測試已綠。
- **合併時必須完整同步五個 route 的 Audit 接線，不能只補 `auth.login`**；否則 AC2、HIGH1、MEDIUM2 仍會失敗。
- 合併後應在主工作區重跑同樣的 `cargo test -p lt-api --features ee --no-fail-fast`，確認 M07/M09 共存後仍是全綠。
