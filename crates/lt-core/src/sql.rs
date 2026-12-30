//! SQLx 0.9 安全查詢限制的唯一入口。
//!
//! SQLx 0.9 起 `sqlx::query*()` 只接受 [`sqlx::SqlSafeStr`]，
//! 即 `&'static str` 或明確包裝的 [`sqlx::AssertSqlSafe`]（見 `ADR-0001` §4.2）。
//! 用途：防止有人不小心把使用者輸入直接拼接成 SQL 而不留審計痕跡。
//!
//! - 靜態 SQL → [`static_sql`]（無額外成本，`&'static str` 直接通過）
//! - 動態 SQL（如 CSV 匯入、動態篩選器）→ 必須經 [`audited_dynamic`] 明確審計，
//!   且**必須**有整合測試覆蓋（ADR §4.2 緩解表）。

use sqlx::AssertSqlSafe;

/// 回傳靜態 SQL 字串（`&'static str` 已符合 SQLx 0.9 的 [`sqlx::SqlSafeStr`]）。
pub fn static_sql(sql: &'static str) -> &'static str {
    sql
}

/// 包裝「已人手審計」的動態 SQL。
///
/// 呼叫前必須確認字串內**冇**任何未經參數化的使用者輸入；
/// 所有值一律用 bind 參數（`$1`, `$2` …）。
pub fn audited_dynamic(sql: impl Into<String>) -> AssertSqlSafe<String> {
    AssertSqlSafe(sql.into())
}
