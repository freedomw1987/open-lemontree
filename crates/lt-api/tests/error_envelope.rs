//! 跨 Module ErrorEnvelope 回歸：未註冊 method／path 不得觸發 extractor 500。

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

struct RawResponse {
    status: StatusCode,
    content_type: String,
    body: Vec<u8>,
}

async fn raw(app: Router, method: &str, path: &str, token: Option<&str>) -> RawResponse {
    let mut builder = Request::builder().method(method).uri(path);
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    let response = app
        .oneshot(builder.body(Body::empty()).unwrap())
        .await
        .expect("router 必須可處理請求");
    let status = response.status();
    let content_type = response
        .headers()
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();
    let body = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .unwrap()
        .to_vec();
    RawResponse {
        status,
        content_type,
        body,
    }
}

fn assert_envelope(response: RawResponse, expected_status: StatusCode, code: &str) -> Value {
    assert_eq!(response.status, expected_status, "{:?}", response.body);
    assert!(
        response.content_type.starts_with("application/json"),
        "必須係 JSON ErrorEnvelope，實際 content-type={} body={}",
        response.content_type,
        String::from_utf8_lossy(&response.body)
    );
    let envelope: Value = serde_json::from_slice(&response.body).expect("必須係合法 JSON");
    assert_eq!(envelope["code"], code);
    assert!(envelope["message"].is_string());
    assert!(envelope["details"].is_array());
    assert!(envelope["request_id"].is_string());
    envelope
}

async fn setup_admin(db: &common::TestDb) -> String {
    let (status, body) = common::send_json(
        db.router(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "setup: {body}");
    let (status, body) = common::send_json(
        db.router(),
        common::post_json(
            "/api/v1/auth/login",
            &json!({"email":"admin@lemon.test","password":"Str0ng-Passw0rd!2026"}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "login: {body}");
    body["token"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn m02_r7_identity_get_by_id_returns_401_or_405_envelope_without_extractor_panic() {
    // Given identity by-id 只有 PUT／DELETE，GET 是未註冊 method
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    let id = Uuid::new_v4();
    for namespace in ["employees", "roles", "stores", "warehouses"] {
        let path = format!("/api/v1/identity/{namespace}/{id}");
        // When 無 token 回 401；有 token 則注入 context 後回 405，不得 extractor panic 500
        assert_envelope(
            raw(db.router(), "GET", &path, None).await,
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
        );
        assert_envelope(
            raw(db.router(), "GET", &path, Some(&admin)).await,
            StatusCode::METHOD_NOT_ALLOWED,
            "METHOD_NOT_ALLOWED",
        );
    }
    db.teardown().await;
}

#[tokio::test]
async fn m02_r7_unregistered_methods_and_paths_never_return_500_or_text_plain() {
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    let id = Uuid::new_v4();
    let mut cases = vec![
        (
            "GET",
            "/api/v1/nonexistent".to_string(),
            StatusCode::NOT_FOUND,
            "NOT_FOUND",
        ),
        (
            "GET",
            format!("/api/v1/identity/employees/{id}/extra"),
            StatusCode::NOT_FOUND,
            "NOT_FOUND",
        ),
        (
            "PATCH",
            "/api/v1/auth/me".to_string(),
            StatusCode::METHOD_NOT_ALLOWED,
            "METHOD_NOT_ALLOWED",
        ),
        (
            "PATCH",
            "/api/v1/meta".to_string(),
            StatusCode::METHOD_NOT_ALLOWED,
            "METHOD_NOT_ALLOWED",
        ),
        (
            "PATCH",
            "/api/v1/identity/permissions".to_string(),
            StatusCode::METHOD_NOT_ALLOWED,
            "METHOD_NOT_ALLOWED",
        ),
        (
            "PATCH",
            format!("/api/v1/identity/employees/{id}"),
            StatusCode::METHOD_NOT_ALLOWED,
            "METHOD_NOT_ALLOWED",
        ),
        (
            "PATCH",
            format!("/api/v1/identity/roles/{id}"),
            StatusCode::METHOD_NOT_ALLOWED,
            "METHOD_NOT_ALLOWED",
        ),
        (
            "PATCH",
            format!("/api/v1/identity/stores/{id}"),
            StatusCode::METHOD_NOT_ALLOWED,
            "METHOD_NOT_ALLOWED",
        ),
        (
            "PATCH",
            format!("/api/v1/identity/warehouses/{id}"),
            StatusCode::METHOD_NOT_ALLOWED,
            "METHOD_NOT_ALLOWED",
        ),
        (
            "PATCH",
            format!("/api/v1/catalog/products/{id}"),
            StatusCode::METHOD_NOT_ALLOWED,
            "METHOD_NOT_ALLOWED",
        ),
        (
            "PATCH",
            format!("/api/v1/catalog/clients/{id}"),
            StatusCode::METHOD_NOT_ALLOWED,
            "METHOD_NOT_ALLOWED",
        ),
        (
            "PATCH",
            format!("/api/v1/catalog/custom-fields/{id}"),
            StatusCode::METHOD_NOT_ALLOWED,
            "METHOD_NOT_ALLOWED",
        ),
    ];
    for namespace in ["employees", "roles", "stores", "warehouses"] {
        cases.push((
            "GET",
            format!("/api/v1/identity/{namespace}/not-a-uuid"),
            StatusCode::METHOD_NOT_ALLOWED,
            "METHOD_NOT_ALLOWED",
        ));
    }
    for (method, path, expected_status, code) in cases {
        for token in [None, Some(admin.as_str())] {
            let response = raw(db.router(), method, &path, token).await;
            assert_ne!(
                response.status,
                StatusCode::INTERNAL_SERVER_ERROR,
                "{method} {path}"
            );
            if token.is_none() && expected_status == StatusCode::METHOD_NOT_ALLOWED {
                assert_envelope(response, StatusCode::UNAUTHORIZED, "UNAUTHORIZED");
            } else {
                assert_envelope(response, expected_status, code);
            }
        }
    }

    // 已註冊 route 繼續先認證：無 token 一律 401，不受全域 405 fallback 影響。
    for path in [
        "/api/v1/meta".to_string(),
        format!("/api/v1/catalog/products/{id}"),
        "/api/v1/catalog/products/not-a-uuid".to_string(),
    ] {
        assert_envelope(
            raw(db.router(), "GET", &path, None).await,
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
        );
    }

    // LOW-2／TECH-401 DoD-1：已註冊 catalog GET 的壞 UUID 亦必須係完整 JSON ErrorEnvelope。
    let envelope = assert_envelope(
        raw(
            db.router(),
            "GET",
            "/api/v1/catalog/products/not-a-uuid",
            Some(&admin),
        )
        .await,
        StatusCode::BAD_REQUEST,
        "VALIDATION_ERROR",
    );
    assert_eq!(envelope["details"][0]["field"], "id");
    assert!(envelope["details"][0]["message"]
        .as_str()
        .unwrap()
        .contains("UUID"));
    db.teardown().await;
}

#[test]
fn m02_r7_identity_by_id_openapi_declares_405_error_envelope() {
    let spec = serde_json::to_value(lt_api::openapi::build_openapi()).unwrap();
    for namespace in ["employees", "roles", "stores", "warehouses"] {
        for method in ["put", "delete"] {
            let operation = &spec["paths"][format!("/api/v1/identity/{namespace}/{{id}}")][method];
            let response = &operation["responses"]["405"];
            assert_eq!(response["description"], "路徑存在但 HTTP method 未註冊");
            assert!(response["content"]["application/json"].is_object());
        }
    }
}
