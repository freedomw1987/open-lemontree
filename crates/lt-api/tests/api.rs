//! lt-api 探針（Module M01-foundation）。
//!
//! 對應 TECH-401 DoD-1（API 層 ＋ 統一錯誤回應）與 DoD-2（OpenAPI 3.1）。

use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::Value;
use tower::ServiceExt;

async fn send(app: axum::Router, req: Request<Body>) -> axum::response::Response {
    app.oneshot(req).await.expect("router 必須可處理請求")
}

async fn body_json(res: axum::response::Response) -> Value {
    let bytes = axum::body::to_bytes(res.into_body(), 8 * 1024 * 1024)
        .await
        .expect("讀取 body 失敗");
    serde_json::from_slice(&bytes).expect("回應 body 必須係合法 JSON")
}

#[tokio::test]
async fn m01_api_health_returns_ok_and_version() {
    let res = send(
        lt_api::build_router(),
        Request::get("/health").body(Body::empty()).unwrap(),
    )
    .await;

    assert_eq!(res.status(), StatusCode::OK);
    let v = body_json(res).await;
    assert_eq!(v["status"], "ok");
    assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));
}

#[tokio::test]
async fn m01_api_unknown_route_returns_unified_error_envelope() {
    let res = send(
        lt_api::build_router(),
        Request::get("/no-such-route").body(Body::empty()).unwrap(),
    )
    .await;

    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    let header_id = res
        .headers()
        .get("x-request-id")
        .expect("回應必須帶 x-request-id 標頭")
        .to_str()
        .unwrap()
        .to_string();
    assert!(!header_id.is_empty());

    let v = body_json(res).await;
    assert_eq!(v["code"], "NOT_FOUND");
    assert!(!v["message"].as_str().unwrap().is_empty());
    assert!(v["details"].is_array());
    assert_eq!(
        v["request_id"], header_id,
        "body 與標頭 request_id 必須一致"
    );
}

#[tokio::test]
async fn m01_api_reuses_inbound_request_id() {
    let res = send(
        lt_api::build_router(),
        Request::get("/health")
            .header("x-request-id", "trace-abc")
            .body(Body::empty())
            .unwrap(),
    )
    .await;

    assert_eq!(res.headers().get("x-request-id").unwrap(), "trace-abc");
}

#[test]
fn m01_openapi_31_spec_covers_routes_and_contract_schemas() {
    let v = serde_json::to_value(lt_api::openapi::build_openapi()).unwrap();

    assert_eq!(v["openapi"], "3.1.0", "必須係 OpenAPI 3.1");
    assert!(
        v["paths"]["/health"]["get"].is_object(),
        "缺少 /health 路由"
    );
    assert!(
        v["paths"]["/api/v1/meta"]["get"].is_object(),
        "缺少 /api/v1/meta 路由"
    );
    assert!(v["components"]["schemas"]["HealthResponse"].is_object());
    assert!(v["components"]["schemas"]["SystemInfo"].is_object());
    assert!(v["components"]["schemas"]["ErrorEnvelope"].is_object());
    assert!(v["components"]["schemas"]["ErrorDetail"].is_object());
    assert!(v["components"]["securitySchemes"]["bearerAuth"].is_object());
    assert!(
        !v["servers"].as_array().unwrap().is_empty(),
        "必須宣告 servers"
    );
    assert!(
        !v["security"].as_array().unwrap().is_empty(),
        "必須宣告 security"
    );

    // 每個 operation 都必須有 summary／description 同 2xx 回應（品質閘門）
    // 註：M00-US-001 起加入 POST 端點（成功為 201），故檢查「任一 2xx」而非寫死 200。
    for (path, item) in v["paths"].as_object().unwrap() {
        let operations = item.as_object().expect("path item 必須係物件");
        assert!(!operations.is_empty(), "{path} 冇任何 operation");
        for (method, operation) in operations {
            assert!(
                operation["summary"].is_string(),
                "{method} {path} 缺 summary"
            );
            assert!(
                operation["description"].is_string(),
                "{method} {path} 缺 description"
            );
            let has_2xx = operation["responses"]
                .as_object()
                .expect("responses 必須係物件")
                .keys()
                .any(|code| code.starts_with('2'));
            assert!(has_2xx, "{method} {path} 缺 2xx 回應");
        }
    }
}

#[test]
fn m01_openapi_spec_round_trips_through_json() {
    let text = lt_api::openapi::build_openapi()
        .to_pretty_json()
        .expect("OpenAPI 必須可序列化");
    let reparsed: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(reparsed["openapi"], "3.1.0");
}
