# M00-US-010 — Cluster Role 微型清理與 Panic-safe Guard

## 1. 指定殘留已清走

目標：`lt_runtime_op1_b6a93b16d07441839f62a3c245a47867`。

清理前真查：

```text
rolcanlogin=f
owned_tables=0
owned_schemas=0
shared_dependencies=43（全部係舊測試 schema 的 table/function/schema ACL，不是 owned objects）
```

已 revoke 該獨立測試 schema 的 table／sequence／function／usage ACL，再執行 `drop role if exists`；結果 `DROP ROLE`。沒有 drop `lt_app`，沒有改 `.env`，沒有停止或重建 stack。

## 2. 兩個測試檔的角色生命週期

### `m00_us_010_provisioning.rs`

| 路徑 | 成功時 | Panic 時 |
|---|---|---|
| OP-1 既有 NOLOGIN role 修復 | UUID role；schema teardown → drop role → `pg_roles` 前後相等 → guard disarm | `TestRoleGuard` 自動 drop 測試 schema＋role |
| 故意 panic 探針 | 不適用 | 在 spawned test task 真正 panic，guard 用獨立 OS thread＋新 Tokio runtime 連 DB，執行 `drop schema ... cascade`＋`drop role if exists` |

故意 panic 探針的實際輸出：

```text
intentional panic to prove TestRoleGuard cleanup
M05_PANIC_GUARD intentional_panic=true role_dropped=true pg_roles_before=18 after=18
test result: ok. 2 passed; 0 failed
```

因此清理不再只靠成功路徑。

### `m00_us_010_review_fixes.rs`

- runtime 過帳／攻擊、existing-volume 兩次 provisioning、ACL 三條路徑全部使用 UUID 唯一角色。
- 每個角色建立或 `provision_unique_role` 之前先建立 `TestRoleGuard`。
- 成功時均 schema teardown → drop role → `pg_roles` 前後計數一致 → advisory unlock → guard disarm。
- panic 時由同一 guard 收尾；不再建立、繼承或修改固定 `lt_app`。

## 3. 刻意保留

- `lt_app`：保留，`NOLOGIN`，待 operator 執行 authoritative provisioning 修成 LOGIN 與正確屬性；本輪未改它。
- `lt_accounting_definer`：migration 持有，刻意保留。
- `lt_inventory_definer`：migration 持有，刻意保留。

最終 `pg_roles` 現況（`reports/m05-role-guard-final-pg-roles.txt`）：

```text
 lt_accounting_definer | rolcanlogin=f | rolsuper=f
 lt_app                | rolcanlogin=f | rolsuper=f
 lt_inventory_definer  | rolcanlogin=f | rolsuper=f
```

沒有其他 `lt_%` 測試角色殘留。

## 4. 回歸

- `cargo fmt --all --check`：PASS。
- `cargo clippy --workspace --all-targets -- -D warnings`：PASS。
- `cargo test --workspace`：**122 passed / 0 failed / 0 ignored**（121 基線＋1 個故意 panic 探針）。
- 原 OP-1、MEDIUM-1…7、L-01…06 修正均保留。
