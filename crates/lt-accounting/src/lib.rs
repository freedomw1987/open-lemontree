//! # lt-accounting — M05 CoA、不可變複式分錄、紅沖與 AR/AP Sub-ledger。

pub mod models;
pub mod repository;
pub mod seeder;

pub use seeder::AccountingCoaSeeder;

const ACCOUNTING_MIGRATIONS: &[(i32, &str)] = &[
    (1, include_str!("../migrations/0001_accounting_init.sql")),
    (
        2,
        include_str!("../migrations/0002_data_driven_party_rules.sql"),
    ),
    (
        3,
        include_str!("../migrations/0003_runtime_role_grants.sql"),
    ),
    (
        4,
        include_str!("../migrations/0004_high_level_runtime_posting.sql"),
    ),
    (
        5,
        include_str!("../migrations/0005_governed_posting_audit.sql"),
    ),
    (
        6,
        include_str!("../migrations/0006_day_close_journal_line_lookup.sql"),
    ),
    (
        7,
        include_str!("../migrations/0007_day_close_indexes_idempotent.sql"),
    ),
];

/// 套用 M05 migrations；獨立版本表避免與其他 Module 的 0001 碰撞。
pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::Error> {
    sqlx::query(
        "create table if not exists accounting_schema_migrations (version integer primary key, applied_at timestamptz not null default now())",
    )
    .execute(pool)
    .await?;
    let mut tx = pool.begin().await?;
    sqlx::query("select pg_advisory_xact_lock(hashtext('lt-accounting-migrations'))")
        .execute(&mut *tx)
        .await?;
    for (version, migration) in ACCOUNTING_MIGRATIONS {
        let applied: Option<i32> = sqlx::query_scalar(
            "select version from accounting_schema_migrations where version = $1",
        )
        .bind(version)
        .fetch_optional(&mut *tx)
        .await?;
        if applied.is_none() {
            sqlx::raw_sql(*migration).execute(&mut *tx).await?;
            sqlx::query("insert into accounting_schema_migrations (version) values ($1)")
                .bind(version)
                .execute(&mut *tx)
                .await?;
        }
    }
    // 0007 唔受版本閘限制：舊部署即使已記錄版本，重跑仍會補回被 drop 嘅索引。
    sqlx::raw_sql(include_str!(
        "../migrations/0007_day_close_indexes_idempotent.sql"
    ))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}
