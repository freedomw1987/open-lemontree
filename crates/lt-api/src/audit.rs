//! M08 敏感操作 AuditEvent 組裝；只收業務快照，不收密碼／token／secret。

use axum::http::HeaderMap;
use lt_enterprise::audit::AuditEvent;
use lt_identity::AuthContext;
use serde::Serialize;
use serde_json::{json, Value};

use crate::state::AppState;

pub fn snapshot<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value)
        .unwrap_or_else(|_| json!({"snapshot_error": "serialization_failed"}))
}

pub fn source_ip(_headers: &HeaderMap) -> String {
    crate::middleware::current_peer_ip()
        .unwrap_or_else(|| String::from("unknown"))
        .chars()
        .take(128)
        .collect()
}

pub fn event(
    auth: &AuthContext,
    action: &str,
    entity_type: &str,
    entity_id: impl ToString,
    before: Option<Value>,
    after: Option<Value>,
    headers: &HeaderMap,
) -> AuditEvent {
    AuditEvent::new(action, Some(&auth.user.id.to_string()))
        .organization(auth.user.organization_id.to_string())
        .actor_email(&auth.user.email)
        .source_ip(source_ip(headers))
        .entity(entity_type, entity_id.to_string())
        .snapshots(before, after)
        .request_id(crate::middleware::current_request_id())
}

pub async fn record(state: &AppState, event: &AuditEvent) -> Result<(), axum::response::Response> {
    state.audit_log.record(event).await.map_err(|error| {
        tracing::error!(code = ?error.code(), "敏感操作 Audit Log 寫入失敗");
        crate::error::render(error)
    })
}

pub async fn record_in_transaction(
    state: &AppState,
    connection: &mut sqlx::PgConnection,
    event: &AuditEvent,
) -> Result<(), axum::response::Response> {
    state
        .audit_log
        .record_in_transaction(connection, event)
        .await
        .map_err(|error| {
            tracing::error!(code = ?error.code(), "交易內 Audit Log 寫入失敗");
            crate::error::render(error)
        })
}
