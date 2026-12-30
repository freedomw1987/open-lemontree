//! M08 CE 預設邊界：無 EE feature 時核心不被鎖死、EE 明確 402、Audit 零寫入。

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{json, Value};

async fn call(
    app: axum::Router,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(path);
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    let request = match body {
        Some(body) => builder
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };
    common::send_json(app, request).await
}

#[tokio::test]
async fn m08_ce_core_routes_stay_available_ee_is_402_and_audit_is_zero() {
    // Given a default CE application with no enterprise license.
    let db = common::TestDb::new().await;
    let (status, setup) = common::send_json(
        db.router(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{setup}");
    let (status, login) = call(
        db.router(),
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({
            "email": "admin@lemon.test", "password": "Str0ng-Passw0rd!2026"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{login}");
    let token = login["token"].as_str().unwrap();

    // When three existing CE modules are queried, then all remain available.
    for path in [
        "/api/v1/catalog/products",
        "/api/v1/inventory/stock",
        "/api/v1/accounting/journals",
    ] {
        let (status, body) = call(db.router(), "GET", path, Some(token), None).await;
        assert_eq!(
            status,
            StatusCode::OK,
            "CE route {path} must stay available: {body}"
        );
    }
    let (status, flags) = call(
        db.router(),
        "GET",
        "/api/v1/enterprise/features",
        Some(token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{flags}");
    assert!(flags["features"]
        .as_array()
        .unwrap()
        .iter()
        .all(|feature| !feature["enabled"].as_bool().unwrap()));

    // EE endpoints fail closed with the established error code, never with a crash.
    for path in [
        "/api/v1/enterprise/audit-logs/export",
        "/api/v1/enterprise/diagnostics",
    ] {
        let (status, body) = call(db.router(), "GET", path, Some(token), None).await;
        assert_eq!(status, StatusCode::PAYMENT_REQUIRED, "{path}: {body}");
        assert_eq!(body["code"], "EE_LICENSE_REQUIRED");
    }
    let (status, invalid) = call(
        db.router(),
        "POST",
        "/api/v1/enterprise/license",
        Some(token),
        Some(json!({"license":"tampered"})),
    )
    .await;
    assert_eq!(status, StatusCode::PAYMENT_REQUIRED, "{invalid}");
    assert_eq!(invalid["code"], "EE_LICENSE_REQUIRED");

    // CE audit hook is a true no-op at the database, not just an empty API response.
    let count: i64 = sqlx::query_scalar("select count(*) from audit_logs")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
    db.teardown().await;
}
