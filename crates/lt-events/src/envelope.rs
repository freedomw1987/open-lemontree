//! 版本化事件信封（Outbox / Webhook Payload v1）。

use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

/// 目前事件信封 schema 版本。
pub const SCHEMA_VERSION: &str = "1.0";

/// 標準事件信封。
///
/// 契約：`event_id`（UUID）、`event_type`（如 `order.completed`）、
/// `schema_version`（`"1.0"`）、`occurred_at`（ISO-8601 UTC）、
/// `store_id`、`actor_id`、`payload`（領域快照 JSON）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct EventEnvelope {
    pub event_id: String,
    pub event_type: String,
    pub schema_version: String,
    pub occurred_at: String,
    pub store_id: Option<String>,
    pub actor_id: Option<String>,
    pub payload: serde_json::Value,
}

impl EventEnvelope {
    /// 建立 v1 事件信封。
    ///
    /// `schema_version` 固定為 [`SCHEMA_VERSION`]；`event_id` 每次自動生成 UUIDv4。
    pub fn new(
        event_type: impl Into<String>,
        payload: serde_json::Value,
        store_id: Option<&str>,
        actor_id: Option<&str>,
    ) -> Self {
        Self {
            event_id: Uuid::new_v4().to_string(),
            event_type: event_type.into(),
            schema_version: String::from(SCHEMA_VERSION),
            occurred_at: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
            store_id: store_id.map(String::from),
            actor_id: actor_id.map(String::from),
            payload,
        }
    }
}
