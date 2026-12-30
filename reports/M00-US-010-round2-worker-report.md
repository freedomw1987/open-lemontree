# M00-US-010 Round-2 — Review FAIL 修復與實測報告

## 1. Gate 1：修前紅、修後綠

修前指令：

```sh
TEST_DATABASE_URL=postgres://lemon:***@127.0.0.1:5433/lemon \
  cargo test -p lt-api --test m00_us_010_review_fixes -- --test-threads=1 --nocapture
```

實際結果（`reports/m05-review-red.txt`）：**0 passed / 6 failed**。

| 修前失敗 | 實際證據 |
|---|---|
| runtime role | 過帳 401（role 無 schema／table 權限） |
| M04/M05 ACL | PUBLIC EXECUTE grants 27（跨殘留 schema；其後測試已收窄 current_schema 精確斷言） |
| 期末語意 | `period_debit = Null`，舊模型無區間／期末分離 |
| foundation 分層 | 仍有 `lt-accounting` 執行期依賴 |
| 金額契約 | JSON number `10.25` 實際 201 |
| 資料驅動 AR | `requires_party_type = Null` |

修後同一新測試檔：**9 passed / 0 failed**（`reports/m05-review-green.txt` 及其後最終 workspace）。沒有 `#[ignore]`、`#[allow]`、恆真斷言或放寬斷言。

## 2. MEDIUM 逐條修復

### MEDIUM-1 — app 憑證可繞過 append-only

**實作**

- 新增 `lt_app` 非 superuser、非 table owner 的 LOGIN runtime role（可直接用於 API 連線）。
- `docker/initdb/01-runtime-role.sh` 只從 `LT_APP_DB_PASSWORD` 注入密碼；沒有提交真密碼。
- Compose 預設完全沿用舊 owner；只有明確加 `docker-compose.runtime-role.yml` override 才把 runtime `DATABASE_URL` 改為 `lt_app`。
- M05 `0003_runtime_role_grants.sql` 只授 schema usage、table DML、sequence usage、必要函式 EXECUTE；不授 DDL／TRUNCATE／superuser。
- server 分開 migration pool 與 runtime pool；未設 `LT_MIGRATE_DATABASE_URL` 時 fallback 到 `DATABASE_URL`，保留舊啟動方式兼容。

**真 runtime role 實實測**（獨立每測試 login role 繼承 `lt_app`，不是 `SET ROLE` 假裝）：

```text
runtime POST journal     = 201
runtime POST reversal    = 201
UPDATE journal_entries   = DENIED: append-only
DELETE journal_entries   = DENIED: append-only
UPDATE account_balances  = DENIED: posting function only
TRUNCATE ... CASCADE     = DENIED: permission denied for table
SET session_replication_role='replica'
                           DENIED: permission denied to set parameter
ALTER TABLE ... DISABLE TRIGGER
                           DENIED: must be owner of table
direct unbalanced append = DENIED: unbalanced journal
direct 1101 missing party= DENIED: 1101 requires a client party
```

測試：`m05_review_c_least_privilege_role_posts_but_cannot_bypass_ledger_guards`；完整輸出 `reports/m05-review-runtime-green.txt`。

### MEDIUM-2 — 區間淨額誤稱期末餘額

模型／OpenAPI／前端已拆成：

- `period_debit`／`period_credit`／`period_net`：只計 `start_date..end_date`。
- `closing_balance`：由期初累計至 `end_date`；沒有 `end_date` 即截至全期最新。
- Sub-ledger 同樣分開兩種語意。
- 前端欄名改為「區間借／貸發生額、區間淨變動、截至期末餘額」。

實測：1001 期初 100、區間 +20：

```text
period_debit=20.0000 period_credit=0.0000 period_net=20.0000 closing_balance=120.0000
```

測試：`m05_review_m02_m03_closing_is_cumulative_and_party_filters_whole_balanced_entries`。

### MEDIUM-3 — party 篩選範圍與 OpenAPI 漂移

採用 coordinator 推薦的「整張表一致過濾」；而且以**含該 party 的完整分錄**為單位，避免只取 party 行令借貸變成單邊：

- `items`：只列相關完整分錄涉及的科目。
- `total_debit`／`total_credit`：只計這些完整分錄，仍 100% 平衡。
- `sub_ledgers`：只列指定 party。
- OpenAPI `party_type`／`party_id` 均明確描述「完整分錄」語意。

實測 client A：

```text
items codes = 1101,4001
total_debit = 30.0000 = total_credit
sub_ledgers = 1 row（只含 client A）
closing_balance = 35.0000（期初 5 + 區間 30）
```

### MEDIUM-4 — definer 函式沒有 runtime EXECUTE

M05 `append_journal`／`reverse_journal` 與 M04 `append_stock_ledger`／`set_stock_transfer_status`／`set_stock_take_status` 均：

- `REVOKE ... FROM PUBLIC`。
- 角色存在時只 `GRANT ... TO lt_app`；未佈建角色時可重入且不干擾舊安裝。

實測：

```text
M05_REVIEW_L06 public_execute=0 lt_app_execute=5/5
runtime_post=201 runtime_reverse=201
```

### MEDIUM-5 — foundation 反向依賴 M05

**設計理由與修正**：上一輪為保持 setup＋CoA 原子性，直接讓 foundation 呼叫 M05，雖無當下 cycle，但依賴方向錯，且會阻礙 M05 日後使用 foundation 組織／設定。今輪採 reviewer 建議的依賴倒置：

- `lt-core::setup::CoaSeeder` 是細小 async trait sink。
- `lt-accounting::AccountingCoaSeeder` 實作它。
- `lt-api/routes/setup.rs`（同時依賴兩者）注入實作。
- foundation 的 `run_with_seeder` 在**原交易 commit 前**呼叫 trait；獨立 M01 `run` 使用 Noop，不需知道 M05。
- 移除 foundation 對 accounting 執行期依賴，以及對 catalog／accounting migration 的測試依賴。

實測：

```text
foundation_dependencies=CORE_ONLY foundation_harness=M01_ONLY
seeder_error=500 organizations=0 initialized_at=NULL
```

第二行證明 seeder 失敗時組織、用戶、門店、倉庫與初始化鎖全部 rollback，原子性沒有倒退。M01 API 8/8、foundation 4+8+8 全綠。

### MEDIUM-6 ＋ L-03 — 分頁上限與非法值

- `page = 1..=1,000,000`；`per_page = 1..=100`。
- 0、負數、超上限一律 **400 `INVALID_PAGINATION`**；不再靜默 clamp。
- 非數字／超 `i64` 由統一 JSON query rejection 回 400。
- offset 使用 `checked_mul`。
- OpenAPI 三個分頁端點均宣告 minimum／maximum。

實測：7 種非法 page/per_page 個案全 400；OpenAPI 探針驗證三組 bounds。

### MEDIUM-7 — AR/AP 規則硬編碼

新增 `accounts.requires_party_type`（`client`／`supplier`／null）：

- 內建 1101=client、2001=supplier；自訂科目亦可設定。
- Rust service 與 DB definer 都讀同一 DB 旗標；Sub-ledger 亦以旗標決定，不再篩固定 codes。
- 前端依 `Account.requires_party_type` 顯示／驗證 party 欄位，不再硬編碼 1101／2001。
- 系統或已過帳科目的旗標不可被 raw SQL 拔除；DB update guard 已涵蓋新欄。

實測自訂 `1102 requires_party_type=client`：

```text
缺 client = 422；補 client = 201；Trial Balance 出現 1102 Sub-ledger
已過帳後 UPDATE requires_party_type=NULL = DENIED
```

## 3. LOW 逐條修復

| 項目 | 修復與實測 |
|---|---|
| L-01 JSON number 金額 | `PostJournalLine.amount` 與 `exchange_rate` 使用字串專用 deserializer，不經 `f64`；number `10.25` → **422 且 entries=0**；OpenAPI 保持 string |
| L-02 accounts 未分頁 | 改回 `Page<Account>`，與 journals 共用嚴格 bounds；`page=2&per_page=1` → total=10、1 row、code=1002；前端加入頁碼 |
| L-04 M01 harness 耦合 M05 | 已移除 catalog／accounting dev dependency 及 migrations；foundation 測試獨立 4+8+8 綠 |
| L-05 cluster 測試角色殘留 | 原測試改用 UUID role，teardown 後 revoke＋drop；runtime 測試同樣每測試專用 role 並清理；最終 SQL：`lt_app_probe|0`、`lt_accounting_probe|0` |
| L-06 M04 PUBLIC EXECUTE | 新增 `0003_runtime_function_grants.sql`，不改既有 0001／0002；五個 M04/M05 函式 PUBLIC=0、lt_app=5 |

## 4. 部署與所有已知繞過向量（誠實清單）

| 向量 | 權限前提 | 修後狀態 |
|---|---|---|
| raw UPDATE／DELETE journal 或 balances | 有 table DML | trigger 仍拒絕；runtime 實測 DENIED |
| raw INSERT journal／lines／balances | 有 table INSERT | 非 definer current_user 被 trigger 拒絕 |
| 自訂 GUC（如 `accounting.journal_write`） | 任何可設定自訂 GUC 的角色 | 不讀此 GUC，不能開門 |
| `TRUNCATE ... CASCADE` | 需要 TRUNCATE privilege | runtime 未授，實測 permission denied；owner 另有 trigger |
| `ALTER TABLE ... DISABLE TRIGGER` | 必須 table owner／superuser | runtime 非 owner，實測 DENIED |
| `SET session_replication_role='replica'` | 必須 superuser | runtime 非 superuser，實測 DENIED |
| 直接呼叫 definer 鑄造非法分錄 | 必須有函式 EXECUTE | lt_app 雖可執行，但不平衡、缺 AR/AP party、錯幣種仍由函式拒絕 |
| 拔除已過帳科目的 party 旗標 | 有 accounts UPDATE | system／posted account update guard 拒絕 |
| DROP／ALTER schema、刪表、停 trigger | migration owner／superuser | **仍可繞過，這是 DB 管理員固有能力**；因此 owner URL 絕不可作 runtime URL |
| 現行舊 Docker stack 的 `lemon` | cluster superuser＋owner | **舊 stack 未改，仍可繞過；既有 volume 可先跑冪等 provisioning，再用 runtime-role override 生效，不需刪資料** |

特別申報：本輪按指示**沒有停止或重建現有 Docker stack**，所以現行本機舊 stack 仍用 superuser。驗證是在同一 Postgres 內建立獨立 schema 與全新非 superuser role 完成；`sh -n docker/initdb/01-runtime-role.sh` 通過，未進行禁止的容器啟動／重建。後續 backcompat 修正另以 `docker compose config` 驗證預設與 override 兩條路徑。

## 5. 最終全量驗證

### Rust workspace

`TEST_DATABASE_URL=... cargo test --workspace`：**119 passed / 0 failed / 0 ignored**。

| Binary | passed | 原基線 |
|---|---:|---:|
| api / error_envelope | 5 / 3 | 5 / 3 |
| M01 / M02 / M03 / M04 | 8 / 9 / 12 / 18 | 不變 |
| M05 原整合 / round-2 整合 | 14 / 9 | 14 / 新增 |
| server / core / enterprise / events | 3 / 6 / 3 / 4 | 不變 |
| foundation auth/config/setup | 4 / 8 / 8 | 不變 |
| inventory unit / accounting domain | 2 / 3 | 不變 |
| **合計** | **119** | **110 + 9** |

其他：

- `cargo fmt --all --check`：PASS。
- `cargo clippy --workspace --all-targets -- -D warnings`：PASS。
- Redocly：0 error／0 warning。
- 兩次生成 OpenAPI 後 diff：0 bytes。
- OpenAPI 探針：page bounds、party 描述、period fields、string amount、Page<Account> 全部精確斷言。

### 前端

- typecheck／oxlint：PASS。
- `CI=1 npm test`：10 passed。
- `npm run build`：PASS；27 modules，JS 321.69 kB（gzip 88.57 kB）。

## 6. 未驗證／明確 out of scope

- **MEDIUM-8 按 coordinator 判決 waive**：本輪沒有新增瀏覽器 E2E 基建或依賴；沿用 reviewer 已有的 CDP 證據，M06 再統一引入。
- M06／M09 真業務整合屬下一批 story；本輪以 runtime role 的 HTTP post／reverse 及共享交易介面驗證銜接前提。
- 未跑 `docker compose` 或重建現有環境（明確禁止）；新部署初始化 script 只做 shell syntax 檢查，實際角色權限則以真 DB runtime connection 完整驗證。
- `docs/backlog.md` 按指示未改；M06/M09 真整合與 backlog 狀態不屬本輪。
