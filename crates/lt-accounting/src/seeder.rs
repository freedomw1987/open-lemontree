//! 由 lt-api 注入 foundation setup 的 M05 CoA seeder。

use async_trait::async_trait;
use lt_core::{setup::CoaSeeder, ApiError};
use sqlx::PgConnection;
use uuid::Uuid;

#[derive(Debug, Default, Clone, Copy)]
pub struct AccountingCoaSeeder;

#[async_trait]
impl CoaSeeder for AccountingCoaSeeder {
    async fn seed_default_coa(
        &self,
        tx: &mut PgConnection,
        organization_id: Uuid,
    ) -> Result<(), ApiError> {
        crate::repository::ensure_default_coa_in_tx(tx, organization_id).await
    }
}
