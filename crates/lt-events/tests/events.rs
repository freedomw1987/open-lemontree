//! lt-events 探針（Module M01-foundation，事件層契約）。

use lt_events::envelope::EventEnvelope;
use lt_events::signature::{sign_webhook, HEADER_SIGNATURE, HEADER_TIMESTAMP};
use serde_json::json;

#[test]
fn m01_events_envelope_matches_outbox_v1_contract() {
    let env = EventEnvelope::new(
        "order.completed",
        json!({ "orderId": "o-1", "total": "1280.00" }),
        Some("store-1"),
        Some("user-1"),
    );
    let v = serde_json::to_value(&env).unwrap();

    assert_eq!(v["event_type"], "order.completed");
    assert_eq!(v["schema_version"], "1.0");
    assert_eq!(
        v["event_id"].as_str().unwrap().len(),
        36,
        "event_id 必須係 UUID"
    );
    assert!(
        v["occurred_at"].as_str().unwrap().ends_with('Z'),
        "occurred_at 必須係 ISO-8601 UTC"
    );
    assert_eq!(v["store_id"], "store-1");
    assert_eq!(v["actor_id"], "user-1");
    assert_eq!(v["payload"]["total"], "1280.00");
}

#[test]
fn m01_events_envelope_round_trips() {
    let env = EventEnvelope::new("stock.negative_alert", json!({}), None, None);
    let text = serde_json::to_string(&env).unwrap();
    let back: EventEnvelope = serde_json::from_str(&text).unwrap();
    assert_eq!(back.event_type, "stock.negative_alert");
    assert_eq!(back.schema_version, "1.0");
    assert!(back.store_id.is_none());
    assert!(back.actor_id.is_none());
}

#[test]
fn m01_events_webhook_signature_is_hmac_sha256_of_timestamp_dot_body() {
    // 已知測試向量：HMAC-SHA256("s3cr3t", "1700000000." + r#"{"a":1}"#)
    let expected = "8dbbbbf4523b10bbb793e74d854144c45acccc2d233667b1c06b805b6ded8a84";
    let sig = sign_webhook("s3cr3t", "1700000000", r#"{"a":1}"#);
    assert_eq!(sig, expected);
    assert_eq!(
        sig,
        sign_webhook("s3cr3t", "1700000000", r#"{"a":1}"#),
        "必須確定性"
    );

    assert_ne!(
        sig,
        sign_webhook("other-secret", "1700000000", r#"{"a":1}"#)
    );
    assert_ne!(sig, sign_webhook("s3cr3t", "1700000001", r#"{"a":1}"#));
    assert_ne!(sig, sign_webhook("s3cr3t", "1700000000", r#"{"a":2}"#));
}

#[test]
fn m01_events_signature_header_names_are_contract_constants() {
    assert_eq!(HEADER_TIMESTAMP, "X-LT-Timestamp");
    assert_eq!(HEADER_SIGNATURE, "X-LT-Signature");
}
