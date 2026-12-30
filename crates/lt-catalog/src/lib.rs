//! # lt-catalog — M03 商品、客戶、動態 Custom Fields 與主數據事件。

pub mod csv_io;
pub mod models;
pub mod repository;
pub mod validation;

const CATALOG_MIGRATION: &str = include_str!("../migrations/0001_catalog_init.sql");

/// 套用 M03 migration；獨立版本表避免與 M01／M02 的 0001 版本碰撞。
pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::Error> {
    sqlx::query(
        "create table if not exists catalog_schema_migrations (version integer primary key, applied_at timestamptz not null default now())",
    )
    .execute(pool)
    .await?;
    let mut tx = pool.begin().await?;
    sqlx::query("select pg_advisory_xact_lock(hashtext('lt-catalog-migrations'))")
        .execute(&mut *tx)
        .await?;
    let applied: Option<i32> =
        sqlx::query_scalar("select version from catalog_schema_migrations where version = 1")
            .fetch_optional(&mut *tx)
            .await?;
    if applied.is_none() {
        sqlx::raw_sql(CATALOG_MIGRATION).execute(&mut *tx).await?;
        sqlx::query("insert into catalog_schema_migrations (version) values (1)")
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
