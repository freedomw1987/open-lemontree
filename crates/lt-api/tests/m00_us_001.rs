//! 探針：M00-US-001 AC-1（`/health` 回 200 且資料庫連線正常）、AC-2（初始化鎖定與登入）、
//! 以及 OpenAPI 契約覆蓋（TECH-401 DoD-2）。
//!
//! 需要真 PostgreSQL（見 `tests/common/mod.rs`）。

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::json;
use tower::ServiceExt;

#[tokio::test]
async fn m01_api_health_returns_200_with_database_connection_ok() {
    // Given 已完成 migration 的真資料庫
    let db = common::TestDb::new().await;

    // When 呼叫 /health（AC-1）
    let (status, body) = common::send_json(db.router(), common::get("/health", None)).await;

    // Then HTTP 200 且資料庫連線正常
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
    assert_eq!(body["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(body["database"]["status"], "ok", "實際：{body}");
    assert!(
        body["database"]["applied_migrations"].as_i64().unwrap_or(0) >= 1,
        "必須回報已套用 migration 數：{body}"
    );
    assert!(
        body["database"]["latency_ms"].is_u64(),
        "必須回報資料庫延遲：{body}"
    );

    db.teardown().await;
}

#[tokio::test]
async fn m01_api_health_reports_503_when_database_unavailable() {
    // Given 指向不存在的資料庫（埠 1 必拒絕連線）
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(std::time::Duration::from_millis(500))
        .connect_lazy("postgres://nobody:nobody@127.0.0.1:1/none")
        .expect("lazy pool 必須可建立");

    let router = lt_api::build_router_with(lt_api::AppState::new(
        pool,
        String::from("0123456789abcdef0123456789abcdef"),
        3_600,
    ));

    // When 呼叫 /health
    let (status, body) = common::send_json(router, common::get("/health", None)).await;

    // Then 503 ＋ 統一錯誤信封（令 Docker healthcheck 判為 unhealthy）
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "SERVICE_UNAVAILABLE");
    assert!(body["message"].as_str().unwrap().contains("PostgreSQL"));
    assert_eq!(body["details"][0]["field"], "database");
    // 去敏：不可洩漏連線字串／密碼
    let raw = body.to_string();
    assert!(!raw.contains("nobody:nobody"), "健康回應不可洩漏帳密");
}

#[tokio::test]
async fn m01_api_setup_is_locked_after_first_initialization() {
    let db = common::TestDb::new().await;

    // Given 尚未初始化
    let (status, body) =
        common::send_json(db.router(), common::get("/api/v1/setup/status", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["initialized"], false);

    // When 首次初始化（AC-2）
    let (status, body) = common::send_json(
        db.router(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "實際：{body}");
    assert_eq!(
        body["result"]["organization"]["name"],
        "Open LemonTree Retail Ltd."
    );
    assert_eq!(body["result"]["admin"]["role"], "Super Admin");
    assert_eq!(body["result"]["store"]["code"], "S01");
    assert_eq!(body["result"]["warehouse"]["is_default"], true);

    // Then 狀態轉為已初始化
    let (_, status_body) =
        common::send_json(db.router(), common::get("/api/v1/setup/status", None)).await;
    assert_eq!(status_body["initialized"], true);
    assert_eq!(
        status_body["organization_name"],
        "Open LemonTree Retail Ltd."
    );

    // And 再次呼叫必被拒絕（HTTP 403 ＋ SETUP_ALREADY_COMPLETED）
    let (status, body) = common::send_json(
        db.router(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "實際：{body}");
    assert_eq!(body["code"], "SETUP_ALREADY_COMPLETED");
    assert!(!body["request_id"].as_str().unwrap().is_empty());

    // And 不可重複寫入
    let organizations: i64 = sqlx::query_scalar("select count(*) from organizations")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(organizations, 1);

    db.teardown().await;
}

#[tokio::test]
async fn m01_api_setup_rejects_invalid_payload_with_field_details() {
    let db = common::TestDb::new().await;

    let mut payload = common::setup_payload();
    payload["company_name"] = json!("");
    payload["admin_password"] = json!("short");

    let (status, body) =
        common::send_json(db.router(), common::post_json("/api/v1/setup", &payload)).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "實際：{body}");
    assert_eq!(body["code"], "VALIDATION_ERROR");
    let fields: Vec<&str> = body["details"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["field"].as_str().unwrap())
        .collect();
    assert!(fields.contains(&"company_name"), "實際：{fields:?}");
    assert!(fields.contains(&"admin_password"), "實際：{fields:?}");

    // 驗證失敗不可鎖定初始化
    let (_, status_body) =
        common::send_json(db.router(), common::get("/api/v1/setup/status", None)).await;
    assert_eq!(status_body["initialized"], false);

    db.teardown().await;
}

#[tokio::test]
async fn m01_api_admin_can_login_and_read_own_profile() {
    let db = common::TestDb::new().await;
    common::send_json(
        db.router(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;

    // When 以初始化帳密登入（AC-2：管理員可立即登入後台）
    let (status, body) = common::send_json(
        db.router(),
        common::post_json(
            "/api/v1/auth/login",
            &json!({ "email": "admin@lemon.test", "password": "Str0ng-Passw0rd!2026" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "實際：{body}");
    let token = body["token"].as_str().expect("必須回傳 token");
    assert!(!token.is_empty());
    assert_eq!(body["token_type"], "Bearer");
    assert_eq!(body["user"]["role"], "Super Admin");

    // Then 帶 token 可讀取自己嘅身份
    let (status, me) =
        common::send_json(db.router(), common::get("/api/v1/auth/me", Some(token))).await;
    assert_eq!(status, StatusCode::OK, "實際：{me}");
    assert_eq!(me["email"], "admin@lemon.test");
    assert_eq!(me["name"], "陳大文");

    db.teardown().await;
}

#[tokio::test]
async fn m01_api_login_rejects_bad_credentials_and_missing_token() {
    let db = common::TestDb::new().await;
    common::send_json(
        db.router(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;

    // 錯密碼 → 401 ＋ 統一信封
    let (status, body) = common::send_json(
        db.router(),
        common::post_json(
            "/api/v1/auth/login",
            &json!({ "email": "admin@lemon.test", "password": "wrong-password" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code"], "UNAUTHORIZED");

    // 無 token 存取 /me → 401
    let (status, body) = common::send_json(db.router(), common::get("/api/v1/auth/me", None)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code"], "UNAUTHORIZED");

    // 偽造 token → 401
    let (status, _) = common::send_json(
        db.router(),
        common::get("/api/v1/auth/me", Some("aaa.bbb.ccc")),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    db.teardown().await;
}

#[test]
fn m01_api_openapi_covers_setup_and_auth_contracts() {
    let v = serde_json::to_value(lt_api::openapi::build_openapi()).unwrap();

    for path in [
        "/health",
        "/api/v1/meta",
        "/api/v1/setup",
        "/api/v1/setup/status",
        "/api/v1/auth/login",
        "/api/v1/auth/me",
    ] {
        assert!(v["paths"][path].is_object(), "缺少路由 {path}");
    }

    // 初始化端點必須宣告 403（鎖定語意）與 request body schema
    let setup = &v["paths"]["/api/v1/setup"]["post"];
    assert!(setup["responses"]["403"].is_object(), "必須宣告 403 鎖定");
    assert!(
        setup["requestBody"].is_object(),
        "必須宣告 requestBody：{setup}"
    );

    for schema in [
        "SetupRequest",
        "SetupResult",
        "SetupStatus",
        "LoginRequest",
        "LoginResponse",
        "AuthenticatedUser",
        "DatabaseHealth",
        "DatabaseStatus",
    ] {
        assert!(
            v["components"]["schemas"][schema].is_object(),
            "缺少 schema {schema}"
        );
    }

    // 初始化相關端點必須公開（系統未初始化時無帳號可認證）：不可要求 bearerAuth
    for path in [
        "/api/v1/setup",
        "/api/v1/setup/status",
        "/api/v1/auth/login",
    ] {
        let method = if path == "/api/v1/setup/status" {
            "get"
        } else {
            "post"
        };
        let security = v["paths"][path][method]["security"]
            .as_array()
            .unwrap_or_else(|| panic!("{path} 必須宣告 security 陣列"));
        assert!(
            security
                .iter()
                .all(|entry| entry.as_object().is_some_and(|o| o.is_empty())),
            "{path} 必須為公開端點，不可要求 bearerAuth：{security:?}"
        );
    }
}

#[tokio::test]
async fn m01_api_stateless_router_still_serves_health_for_skeleton_probes() {
    // TECH-401 骨架探針相容性：無資料庫狀態下 /health 仍回 200（database: not_configured）
    let response = lt_api::build_router()
        .oneshot(Request::get("/health").body(Body::empty()).unwrap())
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), 4096)
        .await
        .unwrap();
    let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["status"], "ok");
    assert_eq!(body["database"]["status"], "not_configured");
}
