//! Append-only Audit Log Hook（CE 模式為無副作用 No-op）。

use lt_core::ApiError;
#[cfg(feature = "ee")]
use lt_core::ErrorCode;
use serde_json::Value;

/// 一筆待稽核事件；`new` 保留原有掛點，敏感操作再用 builder 補齊完整證據。
#[derive(Debug, Clone, PartialEq)]
pub struct AuditEvent {
    pub action: String,
    pub actor_id: Option<String>,
    pub organization_id: Option<String>,
    pub actor_email: Option<String>,
    pub source_ip: Option<String>,
    pub entity_type: String,
    pub entity_id: String,
    pub before_snapshot: Option<Value>,
    pub after_snapshot: Option<Value>,
    pub request_id: Option<String>,
}

impl AuditEvent {
    pub fn new(action: impl Into<String>, actor_id: Option<&str>) -> Self {
        Self {
            action: action.into(),
            actor_id: actor_id.map(String::from),
            organization_id: None,
            actor_email: None,
            source_ip: None,
            entity_type: String::new(),
            entity_id: String::new(),
            before_snapshot: None,
            after_snapshot: None,
            request_id: None,
        }
    }

    pub fn organization(mut self, id: impl Into<String>) -> Self {
        self.organization_id = Some(id.into());
        self
    }

    pub fn actor_email(mut self, email: impl Into<String>) -> Self {
        self.actor_email = Some(email.into());
        self
    }

    pub fn source_ip(mut self, ip: impl Into<String>) -> Self {
        self.source_ip = Some(ip.into());
        self
    }

    pub fn entity(mut self, kind: impl Into<String>, id: impl Into<String>) -> Self {
        self.entity_type = kind.into();
        self.entity_id = id.into();
        self
    }

    pub fn snapshots(mut self, before: Option<Value>, after: Option<Value>) -> Self {
        self.before_snapshot = before;
        self.after_snapshot = after;
        self
    }

    pub fn request_id(mut self, id: Option<String>) -> Self {
        self.request_id = id;
        self
    }
}

/// 非同步敏感操作掛點；EE 以 SQLx 寫入受控 append-only 函式。
#[async_trait::async_trait]
pub trait AsyncAuditHook: Send + Sync {
    async fn record(&self, event: &AuditEvent) -> Result<(), ApiError>;
    async fn record_in_transaction(
        &self,
        connection: &mut sqlx::PgConnection,
        event: &AuditEvent,
    ) -> Result<(), ApiError>;
}

/// 非同步 CE No-op；絕不寫 table。
pub struct CeAsyncAuditHook;

#[async_trait::async_trait]
impl AsyncAuditHook for CeAsyncAuditHook {
    async fn record(&self, _event: &AuditEvent) -> Result<(), ApiError> {
        Ok(())
    }

    async fn record_in_transaction(
        &self,
        _connection: &mut sqlx::PgConnection,
        _event: &AuditEvent,
    ) -> Result<(), ApiError> {
        Ok(())
    }
}

#[cfg(feature = "ee")]
pub(crate) fn missing_event_field(field: &str) -> ApiError {
    ApiError::new(
        ErrorCode::ValidationError,
        format!("AuditEvent 缺少必要欄位 {field}"),
    )
}
