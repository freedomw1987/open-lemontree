//! # lt-identity — M02 認證、RBAC、門店／倉庫 Scope 與四大主檔。

pub mod auth;
pub mod error;
pub mod models;
pub mod permissions;
pub mod repository;

pub use auth::{AuthContext, AuthProvider, ExternalAuthProviderStub};

const IDENTITY_MIGRATION: &str = include_str!("../migrations/0001_identity_init.sql");

/// 套用 M02 migration；獨立版本表避免與 M01 的 0001 版本碰撞。
pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::Error> {
    sqlx::query(
        "create table if not exists identity_schema_migrations (version integer primary key, applied_at timestamptz not null default now())",
    )
    .execute(pool)
    .await?;
    let mut tx = pool.begin().await?;
    sqlx::query("select pg_advisory_xact_lock(hashtext('lt-identity-migrations'))")
        .execute(&mut *tx)
        .await?;
    let applied: Option<i32> =
        sqlx::query_scalar("select version from identity_schema_migrations where version = 1")
            .fetch_optional(&mut *tx)
            .await?;
    if applied.is_none() {
        sqlx::raw_sql(IDENTITY_MIGRATION).execute(&mut *tx).await?;
        sqlx::query("insert into identity_schema_migrations (version) values (1)")
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    repository::ensure_baseline(pool)
        .await
        .map_err(|error| sqlx::Error::Protocol(error.to_string()))?;
    Ok(())
}
