//! `GET /health` — M01-foundation 啟動／存活契約（AC-1）。
//!
//! 語意：**進程存活 ＋ 依賴（PostgreSQL）可用**。任一依賴不可用即回
//! `503 SERVICE_UNAVAILABLE` 統一錯誤信封，令 `docker compose`／ALB 能正確判定 unhealthy。

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use lt_core::{ApiError, ErrorCode, ErrorDetail};
use lt_foundation::db::{DatabaseHealth, DatabaseStatus};
use serde::Serialize;
use utoipa::ToSchema;

use crate::state::AppState;

/// 健康檢查回應。
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct HealthResponse {
    /// `ok`（全部依賴正常）或 `unavailable`（依賴不可用）。
    pub status: String,
    /// 服務版本（`CARGO_PKG_VERSION`）。
    pub version: String,
    /// 資料庫連線檢查結果。
    pub database: DatabaseHealth,
}

/// 健康檢查（公開端點；供 Docker healthcheck 與 ALB target group 使用）。
#[utoipa::path(
    get,
    path = "/health",
    tag = "foundation",
    summary = "健康檢查（含資料庫連線）",
    description = "回報 API 進程是否存活、版本，以及 PostgreSQL 連線與 migration 狀態。\
公開端點，無須認證。資料庫不可用時回 503。",
    security(()),
    responses(
        (status = 200, description = "服務與資料庫正常", body = HealthResponse),
        (status = 503, description = "依賴不可用（資料庫）", body = lt_core::ErrorEnvelope),
    )
)]
pub async fn health(State(state): State<AppState>) -> Response {
    let database = match &state.db {
        Some(pool) => lt_foundation::db::health(pool).await,
        None => DatabaseHealth::not_configured(),
    };

    let version = String::from(env!("CARGO_PKG_VERSION"));

    if database.status == DatabaseStatus::Unavailable {
        let mut error = ApiError::new(
            ErrorCode::ServiceUnavailable,
            "服務尚未就緒：PostgreSQL 連線檢查失敗",
        );
        if let Some(reason) = &database.error {
            error = error.with_detail(ErrorDetail::new("database", reason.clone()));
        }
        return crate::error::render(error);
    }

    (
        StatusCode::OK,
        Json(HealthResponse {
            status: String::from("ok"),
            version,
            database,
        }),
    )
        .into_response()
}
