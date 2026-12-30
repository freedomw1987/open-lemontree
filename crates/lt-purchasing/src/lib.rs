//! # lt-purchasing — M09 供應商、原子入貨收貨與入貨退貨。

pub mod models;
pub mod repository;

/// 套用 M09 migrations；獨立版本表避免與其他 Module 碰撞。
pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::Error> {
    sqlx::query("create table if not exists purchasing_schema_migrations(version integer primary key,applied_at timestamptz not null default now())")
        .execute(pool).await?;
    let mut tx = pool.begin().await?;
    sqlx::query("select pg_advisory_xact_lock(hashtext('lt-purchasing-migrations'))")
        .execute(&mut *tx)
        .await?;
    let applied: Option<i32> =
        sqlx::query_scalar("select version from purchasing_schema_migrations where version=1")
            .fetch_optional(&mut *tx)
            .await?;
    if applied.is_none() {
        sqlx::raw_sql(include_str!("../migrations/0001_purchasing_init.sql"))
            .execute(&mut *tx)
            .await?;
        sqlx::query("insert into purchasing_schema_migrations(version) values(1)")
            .execute(&mut *tx)
            .await?;
    }
    let invariants_applied: Option<i32> =
        sqlx::query_scalar("select version from purchasing_schema_migrations where version=2")
            .fetch_optional(&mut *tx)
            .await?;
    if invariants_applied.is_none() {
        sqlx::raw_sql(include_str!("../migrations/0002_dual_write_invariants.sql"))
            .execute(&mut *tx)
            .await?;
        sqlx::query("insert into purchasing_schema_migrations(version) values(2)")
            .execute(&mut *tx)
            .await?;
    }
    let runtime_org_guards_applied: Option<i32> =
        sqlx::query_scalar("select version from purchasing_schema_migrations where version=3")
            .fetch_optional(&mut *tx)
            .await?;
    if runtime_org_guards_applied.is_none() {
        sqlx::raw_sql(include_str!("../migrations/0003_runtime_org_guards.sql"))
            .execute(&mut *tx)
            .await?;
        sqlx::query("insert into purchasing_schema_migrations(version) values(3)")
            .execute(&mut *tx)
            .await?;
        // 既有 purchasing 0002 在 inventory 0007 之後重掛函式；最後必須還原 F-02 守衛。
        sqlx::raw_sql(lt_inventory::PURCHASE_RETURN_REFERENCE_GUARD_MIGRATION)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
