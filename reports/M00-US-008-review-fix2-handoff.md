# Handoff — M00-US-008 review fix 2

## 已完成
- 上輪 HIGH-1/2、MEDIUM-1～3、LOW 修正已落地；交付報告在 `reports/M00-US-008-review-fix.md`。
- 主要機制：每次時鐘重評 License、文件型 POS 過帳、Audit HMAC attestation、ConnectInfo peer IP、FIFO shape 護欄。
- 上輪本地 CE 195／lt-api EE 156／lt-enterprise EE 6 全綠。

## 本輪待做
1. 先以指定 `TEST_DATABASE_URL` 跑 `cargo test -p lt-api --features ee --no-fail-fast`，記錄 4 個 M08 測試是否同樣失敗。
2. 分辨產品 bug vs 測試基建；重點查 `EnterpriseRuntime`／`EeAuditHook` 的 `LT_AUDIT_HMAC_SECRET` 讀取時機，以及 tests/common 的 secret 設定順序。
3. 修完跑 CE、EE、lt-enterprise EE、fmt/clippy、前端四項、OpenAPI/Redocly、禁區比對，寫 `reports/M00-US-008-review-fix2.md` 並交 worker_done。

## 關鍵檔案
- `crates/lt-enterprise/src/ee/{runtime,audit,license}.rs`
- `crates/lt-api/src/state.rs`
- `crates/lt-api/tests/common/mod.rs`
- `crates/lt-api/tests/m00_us_008.rs`
- `crates/lt-enterprise/migrations/0001_audit_logs.sql`

## 約束
- CE／EE 全量各最多 2 次；唔准改 M07/M09；唔准改禁區；唔准放寬或刪測試斷言。
