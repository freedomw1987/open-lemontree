//! M07 API 契約模型；任何 credential 明文都只存在 *Created 一次性回應。

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, sqlx::FromRow, ToSchema)]
pub struct Plugin {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub name: String,
    pub endpoint_url: String,
    pub subscribed_events: Vec<String>,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreatePlugin {
    pub name: String,
    pub endpoint_url: String,
    pub subscribed_events: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpdatePlugin {
    pub name: String,
    pub endpoint_url: String,
    pub subscribed_events: Vec<String>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PluginCreated {
    pub plugin: Plugin,
    pub api_key: String,
    pub hmac_secret: String,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, ToSchema)]
pub struct PluginToken {
    pub id: Uuid,
    pub plugin_id: Uuid,
    pub scopes: Vec<String>,
    pub expires_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreatePluginToken {
    pub scopes: Vec<String>,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PluginTokenCreated {
    pub token: PluginToken,
    pub api_token: String,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, ToSchema)]
pub struct WebhookDelivery {
    pub id: Uuid,
    pub plugin_id: Uuid,
    pub event_id: Uuid,
    pub event_type: String,
    pub payload: Value,
    pub attempt_count: i32,
    pub next_attempt_at: DateTime<Utc>,
    pub status: String,
    pub last_status_code: Option<i32>,
    pub last_error: Option<String>,
    pub signature: String,
    pub resend_count: i32,
    pub last_resent_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
    pub total_pages: i64,
}

impl<T> Page<T> {
    pub fn new(items: Vec<T>, total: i64, page: i64, page_size: i64) -> Self {
        Self {
            items,
            total,
            page,
            page_size,
            total_pages: if total == 0 {
                0
            } else {
                (total + page_size - 1) / page_size
            },
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
pub struct PluginListQuery {
    pub q: Option<String>,
    pub status: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
pub struct DeliveryQuery {
    pub status: Option<String>,
    pub event_type: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

pub fn pagination(page: Option<i64>, page_size: Option<i64>) -> (i64, i64, i64) {
    let page = page.unwrap_or(1).clamp(1, 1_000_000);
    let page_size = page_size.unwrap_or(20).clamp(1, 100);
    (page, page_size, (page - 1) * page_size)
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct BatchResend {
    pub ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct BatchResendResult {
    pub items: Vec<WebhookDelivery>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CustomFieldsPatch {
    pub custom_fields: Value,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct EventSchemaView {
    pub event_type: String,
    pub version: String,
    pub schema: Value,
}
