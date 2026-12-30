//! 對外 Webhook v1 envelope 與已定義領域事件 schema 註冊表。
//! 既有 outbox `event_id/event_type/schema_version=1.0` 保持不變，只在派送邊界轉換。

use serde_json::{json, Value};
use uuid::Uuid;

pub const EVENT_TYPES: &[&str] = &[
    "client.created",
    "client.updated",
    "client.deactivated",
    "custom_field.created",
    "custom_field.updated",
    "custom_field.disabled",
    "journal.posted",
    "journal.reversed",
    "order.completed",
    "order.refunded",
    "product.created",
    "product.updated",
    "product.deactivated",
    "stock.count.approved",
    "stock.ledger.created",
    "stock.negative_alert",
    "stock.transfer.completed",
];

pub fn event_schema(event_type: &str) -> Option<Value> {
    let required: &[&str] = match event_type {
        "order.completed" => &["order_id", "order_no", "total", "journal_entry_id"],
        "order.refunded" => &["order_id", "return_id", "refund_amount", "journal_entry_id"],
        "product.created" | "product.updated" | "product.deactivated" => {
            &["id", "sku", "name", "custom_fields"]
        }
        "client.created" | "client.updated" | "client.deactivated" => {
            &["id", "code", "name", "custom_fields"]
        }
        "stock.ledger.created" => &["id", "product_id", "warehouse_id", "quantity"],
        "stock.transfer.completed" => &[
            "transfer_id",
            "source_warehouse_id",
            "destination_warehouse_id",
        ],
        "stock.count.approved" => &["stock_take_id", "warehouse_id"],
        "custom_field.created" | "custom_field.updated" | "custom_field.disabled" => {
            &["id", "entity", "key", "action"]
        }
        "journal.posted" | "journal.reversed" => &["entry_id", "entry_no"],
        "stock.negative_alert" => &["product_id", "warehouse_id", "balance", "ledger_id"],
        _ => return None,
    };
    Some(json!({
        "event_type": event_type,
        "version": "v1",
        "schema": {
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "type": "object",
            "required": ["id", "type", "version", "occurred_at", "organization_id", "payload"],
            "properties": {
                "id": {"type": "string", "format": "uuid"},
                "type": {"const": event_type},
                "version": {"const": "v1"},
                "occurred_at": {"type": "string", "format": "date-time"},
                "organization_id": {"type": "string", "format": "uuid"},
                "payload": {"type": "object", "required": required}
            }
        }
    }))
}

pub fn webhook_envelope(
    event_id: Uuid,
    event_type: &str,
    organization_id: Uuid,
    occurred_at: &str,
    store_id: Option<Uuid>,
    actor_id: Option<Uuid>,
    payload: Value,
) -> Result<Value, &'static str> {
    if event_schema(event_type).is_none() || !payload.is_object() {
        return Err("undefined event type or non-object payload");
    }
    Ok(json!({
        "id": event_id,
        "type": event_type,
        "version": "v1",
        "occurred_at": occurred_at,
        "organization_id": organization_id,
        "store_id": store_id,
        "actor_id": actor_id,
        "payload": payload,
    }))
}
