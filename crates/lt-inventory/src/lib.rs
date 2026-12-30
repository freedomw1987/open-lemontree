//! # lt-inventory — M04 不可變倉存帳本、FIFO、調貨與盤點。

pub mod models;
pub mod repository;

const INVENTORY_MIGRATION: &str = include_str!("../migrations/0001_inventory_init.sql");
const INVENTORY_HARDENING_MIGRATION: &str =
    include_str!("../migrations/0002_inventory_hardening.sql");
const INVENTORY_RUNTIME_GRANTS_MIGRATION: &str =
    include_str!("../migrations/0003_runtime_function_grants.sql");
const INVENTORY_RUNTIME_GRANTS_COMPLETION_MIGRATION: &str =
    include_str!("../migrations/0004_runtime_function_grants_completion.sql");
const INVENTORY_POS_FIFO_MIGRATION: &str = include_str!("../migrations/0005_pos_fifo.sql");
const INVENTORY_PURCHASE_FIFO_MIGRATION: &str =
    include_str!("../migrations/0006_purchase_fifo.sql");
/// M09 0002 會重掛同名函式；purchasing 0003 完成後須重用最後這份守衛。
pub const PURCHASE_RETURN_REFERENCE_GUARD_MIGRATION: &str =
    include_str!("../migrations/0007_purchase_return_reference_guard.sql");

/// 套用 M04 migration；獨立版本表避免與其他 Module 的 0001 碰撞。
pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::Error> {
    sqlx::query(
        "create table if not exists inventory_schema_migrations (version integer primary key, applied_at timestamptz not null default now())",
    )
    .execute(pool)
    .await?;
    let mut tx = pool.begin().await?;
    sqlx::query("select pg_advisory_xact_lock(hashtext('lt-inventory-migrations'))")
        .execute(&mut *tx)
        .await?;
    let applied: Option<i32> =
        sqlx::query_scalar("select version from inventory_schema_migrations where version = 1")
            .fetch_optional(&mut *tx)
            .await?;
    if applied.is_none() {
        sqlx::raw_sql(INVENTORY_MIGRATION).execute(&mut *tx).await?;
        sqlx::query("insert into inventory_schema_migrations (version) values (1)")
            .execute(&mut *tx)
            .await?;
    }
    let hardening_applied: Option<i32> =
        sqlx::query_scalar("select version from inventory_schema_migrations where version = 2")
            .fetch_optional(&mut *tx)
            .await?;
    if hardening_applied.is_none() {
        sqlx::raw_sql(INVENTORY_HARDENING_MIGRATION)
            .execute(&mut *tx)
            .await?;
        sqlx::query("insert into inventory_schema_migrations (version) values (2)")
            .execute(&mut *tx)
            .await?;
    }
    let runtime_grants_applied: Option<i32> =
        sqlx::query_scalar("select version from inventory_schema_migrations where version = 3")
            .fetch_optional(&mut *tx)
            .await?;
    if runtime_grants_applied.is_none() {
        sqlx::raw_sql(INVENTORY_RUNTIME_GRANTS_MIGRATION)
            .execute(&mut *tx)
            .await?;
        sqlx::query("insert into inventory_schema_migrations (version) values (3)")
            .execute(&mut *tx)
            .await?;
    }
    let runtime_grants_completion_applied: Option<i32> =
        sqlx::query_scalar("select version from inventory_schema_migrations where version = 4")
            .fetch_optional(&mut *tx)
            .await?;
    if runtime_grants_completion_applied.is_none() {
        sqlx::raw_sql(INVENTORY_RUNTIME_GRANTS_COMPLETION_MIGRATION)
            .execute(&mut *tx)
            .await?;
        sqlx::query("insert into inventory_schema_migrations (version) values (4)")
            .execute(&mut *tx)
            .await?;
    }
    let pos_fifo_applied: Option<i32> =
        sqlx::query_scalar("select version from inventory_schema_migrations where version = 5")
            .fetch_optional(&mut *tx)
            .await?;
    if pos_fifo_applied.is_none() {
        sqlx::raw_sql(INVENTORY_POS_FIFO_MIGRATION)
            .execute(&mut *tx)
            .await?;
        sqlx::query("insert into inventory_schema_migrations (version) values (5)")
            .execute(&mut *tx)
            .await?;
    }
    let purchase_fifo_applied: Option<i32> =
        sqlx::query_scalar("select version from inventory_schema_migrations where version = 6")
            .fetch_optional(&mut *tx)
            .await?;
    if purchase_fifo_applied.is_none() {
        sqlx::raw_sql(INVENTORY_PURCHASE_FIFO_MIGRATION)
            .execute(&mut *tx)
            .await?;
        sqlx::query("insert into inventory_schema_migrations (version) values (6)")
            .execute(&mut *tx)
            .await?;
    }
    let purchase_return_reference_guard_applied: Option<i32> =
        sqlx::query_scalar("select version from inventory_schema_migrations where version = 7")
            .fetch_optional(&mut *tx)
            .await?;
    if purchase_return_reference_guard_applied.is_none() {
        sqlx::raw_sql(PURCHASE_RETURN_REFERENCE_GUARD_MIGRATION)
            .execute(&mut *tx)
            .await?;
        sqlx::query("insert into inventory_schema_migrations (version) values (7)")
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
