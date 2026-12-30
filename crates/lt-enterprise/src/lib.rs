//! # lt-enterprise — Open LemonTree EE 擴展介面骨架
//!
//! 對應 `docs/system-design.md` §4 M08-enterprise 與 §1 原則 4（Open Core CE／EE 隔離）。
//! 本 crate **只定邊界**：具名 trait／Feature 枚舉與 CE 預設實作；具體 EE 實作留待 M08 story。
//!
//! - [`license`]：`LicenseValidator`（Ed25519 離線 License 驗證的抽象）
//! - [`features`]：`EnterpriseFeature`（CE／EE 能力旗標）
//! - [`audit`]：`AsyncAuditHook`（CE 模式為無副作用 No-op）
//!
//! 核心不變式：**CE 模式下 EE 能力缺省時優雅降級，不鎖死 CE 核心**
//! （要求 EE 能力時回 [`lt_core::ErrorCode::EeLicenseRequired`]）。

pub mod audit;
#[cfg(feature = "ee")]
pub mod ee;
pub mod features;
pub mod license;

pub use audit::{AsyncAuditHook, AuditEvent, CeAsyncAuditHook};
pub use features::EnterpriseFeature;
pub use license::{CeLicenseValidator, LicenseState, LicenseStatus, LicenseTier, LicenseValidator};

/// 套用 M08 Audit Log schema；CE 也可安全執行，但 CE Hook 永不寫入。
/// 由 migration owner 設定 Audit attestation key；runtime 呼叫會被 DB 拒絕。
pub async fn configure_audit_secret(pool: &sqlx::PgPool, secret: &str) -> Result<(), sqlx::Error> {
    sqlx::query("select configure_audit_context_secret($1)")
        .bind(secret)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::Error> {
    sqlx::query("create table if not exists enterprise_schema_migrations(version integer primary key,applied_at timestamptz not null default now())")
        .execute(pool).await?;
    let mut tx = pool.begin().await?;
    sqlx::query("select pg_advisory_xact_lock(hashtext('lt-enterprise-migrations'))")
        .execute(&mut *tx)
        .await?;
    for (version, migration) in [
        (1, include_str!("../migrations/0001_audit_logs.sql")),
        (
            2,
            include_str!("../migrations/0002_posting_and_plugin_audit.sql"),
        ),
        (
            3,
            include_str!("../migrations/0003_employee_update_audit.sql"),
        ),
        (
            4,
            include_str!("../migrations/0004_identity_write_audit.sql"),
        ),
        (5, include_str!("../migrations/0005_audit_rollout.sql")),
    ] {
        let applied: Option<i32> =
            sqlx::query_scalar("select version from enterprise_schema_migrations where version=$1")
                .bind(version)
                .fetch_optional(&mut *tx)
                .await?;
        if applied.is_none() {
            sqlx::raw_sql(migration).execute(&mut *tx).await?;
            sqlx::query("insert into enterprise_schema_migrations(version) values($1)")
                .bind(version)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;
    Ok(())
}
