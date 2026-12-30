//! 基礎層與業務 Module 的初始化擴展點；避免 M01 反向依賴 M05。

use async_trait::async_trait;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::ApiError;

/// 由 API 組裝層注入的 CoA seeder；呼叫端必須在 setup 同一交易內執行。
#[async_trait]
pub trait CoaSeeder: Send + Sync {
    async fn seed_default_coa(
        &self,
        tx: &mut PgConnection,
        organization_id: Uuid,
    ) -> Result<(), ApiError>;
}

/// M01 獨立使用時的無副作用實作；正式 API 必須注入 M05 實作。
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopCoaSeeder;

#[async_trait]
impl CoaSeeder for NoopCoaSeeder {
    async fn seed_default_coa(
        &self,
        _tx: &mut PgConnection,
        _organization_id: Uuid,
    ) -> Result<(), ApiError> {
        Ok(())
    }
}
