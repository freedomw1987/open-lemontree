//! M00-US-007 Gate 1：事件契約、簽名防重放、退避與 scope 映射。

use lt_plugins::events::{event_schema, webhook_envelope, EVENT_TYPES};
use lt_plugins::retry::RetryPolicy;
use lt_plugins::scopes::permissions_for_scopes;
use lt_plugins::signature::{signature_header, verify_webhook};
use serde_json::json;
use std::time::Duration;
use uuid::Uuid;

#[test]
fn m07_dod1_every_registered_event_has_v1_schema_and_versioned_envelope() {
    // Given 核心容許訂閱嘅事件清單；When 逐個取 schema。
    for event_type in EVENT_TYPES {
        let schema = event_schema(event_type).unwrap_or_else(|| panic!("{event_type} 缺 schema"));
        assert_eq!(schema["version"], "v1");
        assert!(schema["schema"]["required"].is_array());
    }
    // Then 對外 envelope 不改既有 outbox 欄位，亦有 AC 指定六欄。
    let id = Uuid::new_v4();
    let org = Uuid::new_v4();
    let body = webhook_envelope(
        id,
        "order.completed",
        org,
        "2026-12-28T00:00:00.000Z",
        None,
        Some(Uuid::new_v4()),
        json!({"order_id":id}),
    )
    .unwrap();
    assert_eq!(body["id"], id.to_string());
    assert_eq!(body["type"], "order.completed");
    assert_eq!(body["version"], "v1");
    assert_eq!(body["organization_id"], org.to_string());
    assert_eq!(body["occurred_at"], "2026-12-28T00:00:00.000Z");
    assert_eq!(body["payload"]["order_id"], id.to_string());
    assert!(event_schema("not.defined").is_none());
}

#[test]
fn m07_dod1_signature_sha256_prefix_and_replay_window_are_real() {
    // Given 已知 body／secret／timestamp；When 產生標頭。
    let body = r#"{"id":"evt-1","type":"order.completed"}"#;
    let header = signature_header("secret", "1700000000", body);
    assert!(header.starts_with("sha256="));
    assert_eq!(header.len(), 71);
    // Then 正確窗口通過，錯簽名、錯 prefix、舊 timestamp、未來 timestamp 全拒。
    assert!(verify_webhook("secret", "1700000000", body, &header, 1_700_000_120, 300).is_ok());
    for (timestamp, signature) in [
        (
            "1700000000",
            "sha256=0000000000000000000000000000000000000000000000000000000000000000",
        ),
        ("1700000000", &header.replace("sha256=", "sha1=")),
        ("1699999000", &header),
        ("1700001000", &header),
    ] {
        assert!(verify_webhook("secret", timestamp, body, signature, 1_700_000_120, 300).is_err());
    }
    assert!(verify_webhook("secret", "not-a-number", body, &header, 1_700_000_120, 300).is_err());
}

#[test]
fn m07_ac2_retry_backoff_is_bounded_exponential_and_never_infinite() {
    // Given 1 秒基礎延遲、總共四次嘗試；Then 每次間隔為 1/2/4/8 且有上限。
    let policy = RetryPolicy::new(Duration::from_secs(1), Duration::from_secs(5), 4).unwrap();
    let delays: Vec<u64> = (1..=8)
        .map(|attempt| policy.delay_after_failure(attempt).as_secs())
        .collect();
    assert_eq!(delays, [1, 2, 4, 5, 5, 5, 5, 5]);
    assert!(policy.is_dead_letter(4));
    assert!(!policy.is_dead_letter(3));
    assert!(RetryPolicy::new(Duration::ZERO, Duration::from_secs(5), 0).is_err());
}

#[test]
fn m07_ac3_scope_mapping_does_not_turn_custom_field_write_into_full_catalog_admin() {
    // Given 插件最小 scope；Then 只映射現有路由所需權限，plugin:manage 永不暗授。
    let read = permissions_for_scopes(&["catalog:read".into()]).unwrap();
    assert!(read.contains("product:read"));
    assert!(read.contains("client:read"));
    assert!(!read.contains("product:write"));
    let write = permissions_for_scopes(&["catalog:custom_fields:write".into()]).unwrap();
    assert!(write.contains("product:write"));
    assert!(write.contains("client:write"));
    for scopes in [read, write] {
        assert!(!scopes.contains("plugin:manage"));
        assert!(!scopes.contains("identity:manage"));
        assert!(!scopes.contains("accounting:post"));
    }
    assert!(permissions_for_scopes(&["catalog:delete_everything".into()]).is_err());
    assert!(permissions_for_scopes(&[]).is_err());
}
