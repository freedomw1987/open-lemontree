//! Axum Router 組裝。

use axum::middleware::{from_fn, from_fn_with_state};
use axum::Router;
use tower_http::trace::TraceLayer;

use crate::state::AppState;

/// 建立 API Router（不含監聽）。
///
/// 測試可用 `tower::ServiceExt::oneshot` 免開 port 呼叫（ADR-0001 §3.2 C5）。
///
/// 分層（由外到內）：
/// 1. request-id 中介軟體 —— 注入／傳遞 `x-request-id`，包 `http_request` span
/// 2. `TraceLayer` —— 請求／回應日誌
/// 3. 路由（含 Swagger UI `/docs`、`/api-docs/openapi.json`）
/// 4. fallback —— 統一錯誤信封
pub fn build_router_with(state: AppState) -> Router {
    let (router, _doc) = crate::openapi::router_and_doc();

    let swagger = utoipa_swagger_ui::SwaggerUi::new("/docs")
        .url("/api-docs/openapi.json", crate::openapi::build_openapi());

    router
        .merge(swagger)
        .fallback(crate::routes::fallback)
        .method_not_allowed_fallback(crate::routes::method_not_allowed)
        .layer(TraceLayer::new_for_http())
        // Tower 外層後註冊：request_id → RBAC（未認證一律 401）→ import body guard。
        .layer(from_fn(crate::middleware::import_body_size_guard))
        .layer(from_fn_with_state(
            state.clone(),
            crate::middleware::rbac_scope,
        ))
        .layer(from_fn(crate::middleware::request_id))
        // oneshot/測試沒有 TCP peer 時填默認；不覆寫真 server／測試已有 ConnectInfo。
        .layer(from_fn(crate::middleware::connect_info_fallback))
        .with_state(state)
}

/// 建立無資料庫狀態的 Router（TECH-401 骨架探針與純路由測試用）。
pub fn build_router() -> Router {
    build_router_with(AppState::stateless())
}
