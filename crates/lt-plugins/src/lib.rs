//! Open LemonTree M07 plugin framework.

pub mod auth;
pub mod dispatcher;
pub mod events;
pub mod models;
pub mod repository;
pub mod retry;
pub mod scopes;
pub mod signature;

/// 套用 M07 migration；獨立版本表並以跨 schema advisory lock 防止併發建角色競態。
pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::Error> {
    sqlx::query("create table if not exists plugins_schema_migrations(version integer primary key,applied_at timestamptz not null default now())")
        .execute(pool)
        .await?;
    let mut tx = pool.begin().await?;
    sqlx::query("select pg_advisory_xact_lock(hashtext('lt-plugins-migrations'))")
        .execute(&mut *tx)
        .await?;
    let applied: Option<i32> =
        sqlx::query_scalar("select version from plugins_schema_migrations where version=1")
            .fetch_optional(&mut *tx)
            .await?;
    if applied.is_none() {
        sqlx::raw_sql(include_str!("../migrations/0001_plugins_init.sql"))
            .execute(&mut *tx)
            .await?;
        sqlx::query("insert into plugins_schema_migrations(version) values(1)")
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
