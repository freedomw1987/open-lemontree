//! 資料庫連線、Migration 自動執行與連線健康量測。
//!
//! 對應 `M00-US-001`：AC-1（`/health` 回報資料庫連線正常）與 DoD
//! （「資料庫 migration 自動執行機制」）。
//!
//! Migration 內嵌於二進位檔（`sqlx::migrate!`），容器啟動即自動套用；
//! sqlx 以 `_sqlx_migrations` 記錄已套用版本，**重複啟動不會重跑**（AC-3）。

use std::str::FromStr;
use std::time::{Duration, Instant};

use serde::Serialize;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::PgPool;
use utoipa::ToSchema;

/// 內嵌 migration（`crates/lt-foundation/migrations/`）。
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// 單次健康檢查的查詢逾時。
const HEALTH_TIMEOUT: Duration = Duration::from_secs(3);

/// 資料庫相關錯誤。
#[derive(Debug, thiserror::Error)]
pub enum DbError {
    /// 連線字串無法解析。
    #[error("DATABASE_URL 無法解析：{0}；密碼可能含未編碼嘅 URL 特殊字元（`/`、`@`、`:`）；請改用 `openssl rand -hex 24` 或對密碼做 URL-encode")]
    InvalidUrl(String),
    /// 連線失敗。
    #[error("無法連線 PostgreSQL：{0}")]
    Connect(#[from] sqlx::Error),
    /// Migration 失敗。
    #[error("資料庫 migration 失敗：{0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
}

/// 建立連線池。
pub async fn connect(database_url: &str) -> Result<PgPool, DbError> {
    let options = PgConnectOptions::from_str(database_url)
        .map_err(|err| DbError::InvalidUrl(err.to_string()))?
        .application_name("open-lemontree-api");

    let pool = PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(10))
        .connect_with(options)
        .await?;

    Ok(pool)
}

/// 自動套用全部未執行的 migration（冪等；重複呼叫安全）。
pub async fn migrate(pool: &PgPool) -> Result<(), DbError> {
    MIGRATOR.run(pool).await?;
    Ok(())
}

/// 建立連線池並自動套用 migration（API 啟動入口）。
pub async fn connect_and_migrate(database_url: &str) -> Result<PgPool, DbError> {
    let pool = connect(database_url).await?;
    migrate(&pool).await?;
    Ok(pool)
}

/// 資料庫健康狀態。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DatabaseStatus {
    /// 連線正常且 migration 已同步。
    Ok,
    /// 未設定資料庫（僅用於無狀態單元測試組裝）。
    NotConfigured,
    /// 連線失敗或逾時。
    Unavailable,
}

/// `/health` 用的資料庫檢查結果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct DatabaseHealth {
    /// 狀態。
    pub status: DatabaseStatus,
    /// 檢查查詢耗時（毫秒）。
    pub latency_ms: u64,
    /// 已成功套用的 migration 數量（無法查得為 `None`）。
    pub applied_migrations: Option<i64>,
    /// 失敗原因（去敏，不含連線字串）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl DatabaseHealth {
    /// 未設定資料庫時的結果。
    pub fn not_configured() -> Self {
        Self {
            status: DatabaseStatus::NotConfigured,
            latency_ms: 0,
            applied_migrations: None,
            error: None,
        }
    }
}

/// 量測資料庫連線健康（含 migration 套用數）。
///
/// **去敏**：失敗訊息只回傳 sqlx 錯誤描述，絕不回傳 `DATABASE_URL`（含密碼）。
pub async fn health(pool: &PgPool) -> DatabaseHealth {
    let start = Instant::now();

    let ping = tokio::time::timeout(
        HEALTH_TIMEOUT,
        sqlx::query_scalar::<_, i32>("select 1").fetch_one(pool),
    )
    .await;

    let latency_ms = start.elapsed().as_millis() as u64;

    match ping {
        Ok(Ok(_)) => {
            let applied =
                sqlx::query_scalar::<_, i64>("select count(*) from _sqlx_migrations where success")
                    .fetch_one(pool)
                    .await
                    .ok();

            DatabaseHealth {
                status: DatabaseStatus::Ok,
                latency_ms,
                applied_migrations: applied,
                error: None,
            }
        }
        Ok(Err(err)) => DatabaseHealth {
            status: DatabaseStatus::Unavailable,
            latency_ms,
            applied_migrations: None,
            error: Some(redact(&err.to_string())),
        },
        Err(_) => DatabaseHealth {
            status: DatabaseStatus::Unavailable,
            latency_ms,
            applied_migrations: None,
            error: Some(format!("查詢逾時（>{}s）", HEALTH_TIMEOUT.as_secs())),
        },
    }
}

/// 移除訊息中可能出現的連線字串（含帳密）。
fn redact(message: &str) -> String {
    let mut out = String::with_capacity(message.len());
    for token in message.split_whitespace() {
        if token.contains("postgres://") || token.contains("postgresql://") {
            out.push_str("<redacted-connection-string>");
        } else {
            out.push_str(token);
        }
        out.push(' ');
    }
    out.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn m01_foundation_db_url_parse_error_suggests_hex_or_url_encoding() {
        let error = connect("postgres://lemon:abc/def@127.0.0.1:5432/lemon")
            .await
            .expect_err("含未編碼 / 的密碼必須在連線前回報 URL parse 錯誤");
        let message = error.to_string();

        assert!(message.contains("DATABASE_URL 無法解析"), "{message}");
        assert!(message.contains("openssl rand -hex 24"), "{message}");
        assert!(message.contains("URL-encode"), "{message}");
    }

    #[test]
    fn m01_foundation_db_hex_password_url_remains_valid() {
        let password = "0123456789abcdef0123456789abcdef0123456789abcdef";
        assert_eq!(password.len(), 48);
        assert!(password
            .chars()
            .all(|character| character.is_ascii_hexdigit()));

        let url = format!("postgres://lemon:{password}@postgres:5432/lemon");
        assert!(
            PgConnectOptions::from_str(&url).is_ok(),
            "hex 密碼不需要 URL-encode，必須照常通過 parse"
        );
    }
}
