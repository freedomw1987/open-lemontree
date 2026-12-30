//! EE AuditHook：即時授權檢查＋server attested append-only 寫入。

use std::sync::Arc;

use hmac::{Hmac, Mac};
use lt_core::{ApiError, ErrorCode};
use serde_json::json;
use sha2::Sha256;
use sqlx::PgPool;
use uuid::Uuid;

use crate::audit::{missing_event_field, AsyncAuditHook, AuditEvent};
use crate::ee::EeLicenseValidator;
use crate::features::EnterpriseFeature;
use crate::license::LicenseValidator;

/// 對受控路徑推導的 actor／action／entity／peer IP 簽證；秘密本身永不輸出。
pub fn audit_attestation(
    secret: &str,
    organization_id: &str,
    actor_id: &str,
    action: &str,
    entity_type: &str,
    entity_id: &str,
    source_ip: &str,
) -> String {
    let Ok(mut mac) = <Hmac<Sha256> as Mac>::new_from_slice(secret.as_bytes()) else {
        return String::new();
    };
    mac.update(
        format!("{organization_id}|{actor_id}|{action}|{entity_type}|{entity_id}|{source_ip}")
            .as_bytes(),
    );
    hex::encode(mac.finalize().into_bytes())
}

pub struct EeAuditHook {
    pool: PgPool,
    license: Arc<EeLicenseValidator>,
    attestation_secret: Option<String>,
}

impl EeAuditHook {
    pub fn new(pool: PgPool, license: Arc<EeLicenseValidator>) -> Self {
        Self {
            pool,
            license,
            attestation_secret: std::env::var("LT_AUDIT_HMAC_SECRET").ok(),
        }
    }
}

impl EeAuditHook {
    async fn record_with_executor(
        &self,
        executor: impl sqlx::PgExecutor<'_>,
        event: &AuditEvent,
    ) -> Result<(), ApiError> {
        if !self.license.is_feature_enabled(EnterpriseFeature::AuditLog) {
            return Ok(());
        }
        let organization = event
            .organization_id
            .as_deref()
            .ok_or_else(|| missing_event_field("organization_id"))?;
        let organization = Uuid::parse_str(organization)
            .map_err(|_| missing_event_field("organization_id (UUID)"))?;
        if event.action.trim().is_empty() {
            return Err(missing_event_field("action"));
        }
        if event.entity_type.trim().is_empty() || event.entity_id.trim().is_empty() {
            return Err(missing_event_field("entity_type/entity_id"));
        }
        let actor_id = event
            .actor_id
            .as_deref()
            .map(Uuid::parse_str)
            .transpose()
            .map_err(|_| missing_event_field("actor_id (UUID)"))?
            .ok_or_else(|| missing_event_field("actor_id"))?;
        let source_ip = event.source_ip.as_deref().unwrap_or("unknown");
        let attestation = self.attestation_secret.as_deref().map(|secret| {
            audit_attestation(
                secret,
                &organization.to_string(),
                &actor_id.to_string(),
                &event.action,
                &event.entity_type,
                &event.entity_id,
                source_ip,
            )
        });
        let payload = json!({
            "organization_id": organization,
            "actor_id": actor_id,
            "actor_email": event.actor_email,
            "source_ip": source_ip,
            "action": event.action,
            "entity_type": event.entity_type,
            "entity_id": event.entity_id,
            "before_snapshot": event.before_snapshot.clone().unwrap_or_else(|| json!({})),
            "after_snapshot": event.after_snapshot.clone().unwrap_or_else(|| json!({})),
            "request_id": event.request_id,
            "attestation": attestation,
        });
        sqlx::query("select append_audit_log($1::jsonb)")
            .bind(payload)
            .execute(executor)
            .await
            .map_err(|error| {
                tracing::error!(%error, "EE Audit Log append 失敗");
                ApiError::new(
                    ErrorCode::InternalError,
                    "Audit Log 寫入失敗；請檢查受控寫入通道",
                )
            })?;
        Ok(())
    }
}

#[async_trait::async_trait]
impl AsyncAuditHook for EeAuditHook {
    async fn record(&self, event: &AuditEvent) -> Result<(), ApiError> {
        self.record_with_executor(&self.pool, event).await
    }

    async fn record_in_transaction(
        &self,
        connection: &mut sqlx::PgConnection,
        event: &AuditEvent,
    ) -> Result<(), ApiError> {
        self.record_with_executor(connection, event).await
    }
}
