//! # lt-pos — M06 銷售、原子結帳、退貨、收據與日結。

pub mod models;
pub mod repository;

/// 套用 M06 migrations；獨立版本表避免與其他 Module 碰撞。
pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::Error> {
    sqlx::query("create table if not exists pos_schema_migrations(version integer primary key,applied_at timestamptz not null default now())")
        .execute(pool).await?;
    let mut tx = pool.begin().await?;
    sqlx::query("select pg_advisory_xact_lock(hashtext('lt-pos-migrations'))")
        .execute(&mut *tx)
        .await?;
    let applied: Option<i32> =
        sqlx::query_scalar("select version from pos_schema_migrations where version=1")
            .fetch_optional(&mut *tx)
            .await?;
    if applied.is_none() {
        sqlx::raw_sql(include_str!("../migrations/0001_pos_init.sql"))
            .execute(&mut *tx)
            .await?;
        sqlx::query("insert into pos_schema_migrations(version) values(1)")
            .execute(&mut *tx)
            .await?;
    }
    let hardening_applied: Option<i32> =
        sqlx::query_scalar("select version from pos_schema_migrations where version=2")
            .fetch_optional(&mut *tx)
            .await?;
    if hardening_applied.is_none() {
        sqlx::raw_sql(include_str!("../migrations/0002_pos_hardening.sql"))
            .execute(&mut *tx)
            .await?;
        sqlx::query("insert into pos_schema_migrations(version) values(2)")
            .execute(&mut *tx)
            .await?;
    }
    let invariants_applied: Option<i32> =
        sqlx::query_scalar("select version from pos_schema_migrations where version=3")
            .fetch_optional(&mut *tx)
            .await?;
    if invariants_applied.is_none() {
        sqlx::raw_sql(include_str!("../migrations/0003_pos_write_invariants.sql"))
            .execute(&mut *tx)
            .await?;
        sqlx::query("insert into pos_schema_migrations(version) values(3)")
            .execute(&mut *tx)
            .await?;
    }
    let funds_binding_applied: Option<i32> =
        sqlx::query_scalar("select version from pos_schema_migrations where version=4")
            .fetch_optional(&mut *tx)
            .await?;
    if funds_binding_applied.is_none() {
        sqlx::raw_sql(include_str!("../migrations/0004_pos_funds_binding.sql"))
            .execute(&mut *tx)
            .await?;
        sqlx::query("insert into pos_schema_migrations(version) values(4)")
            .execute(&mut *tx)
            .await?;
    }
    let documented_posting_applied: Option<i32> =
        sqlx::query_scalar("select version from pos_schema_migrations where version=5")
            .fetch_optional(&mut *tx)
            .await?;
    if documented_posting_applied.is_none() {
        sqlx::raw_sql(include_str!(
            "../migrations/0005_documented_posting_and_fifo_shape.sql"
        ))
        .execute(&mut *tx)
        .await?;
        sqlx::query("insert into pos_schema_migrations(version) values(5)")
            .execute(&mut *tx)
            .await?;
    }
    let day_close_applied: Option<i32> =
        sqlx::query_scalar("select version from pos_schema_migrations where version=6")
            .fetch_optional(&mut *tx)
            .await?;
    if day_close_applied.is_none() {
        sqlx::raw_sql(include_str!(
            "../migrations/0006_day_close_business_time.sql"
        ))
        .execute(&mut *tx)
        .await?;
        sqlx::query("insert into pos_schema_migrations(version) values(6)")
            .execute(&mut *tx)
            .await?;
    }
    // 0007 係可重複修復：即使 version 已記錄，手動 drop 索引後重跑都會補建。
    sqlx::raw_sql(include_str!(
        "../migrations/0007_day_close_indexes_idempotent.sql"
    ))
    .execute(&mut *tx)
    .await?;
    let idempotent_indexes_applied: Option<i32> =
        sqlx::query_scalar("select version from pos_schema_migrations where version=7")
            .fetch_optional(&mut *tx)
            .await?;
    if idempotent_indexes_applied.is_none() {
        sqlx::query("insert into pos_schema_migrations(version) values(7)")
            .execute(&mut *tx)
            .await?;
    }
    // 0008 同樣可重複修復：無 store_id 的歷史分頁唔再依賴第二欄先導索引。
    sqlx::raw_sql(include_str!(
        "../migrations/0008_orders_without_store_idempotent.sql"
    ))
    .execute(&mut *tx)
    .await?;
    let orders_without_store_applied: Option<i32> =
        sqlx::query_scalar("select version from pos_schema_migrations where version=8")
            .fetch_optional(&mut *tx)
            .await?;
    if orders_without_store_applied.is_none() {
        sqlx::query("insert into pos_schema_migrations(version) values(8)")
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
