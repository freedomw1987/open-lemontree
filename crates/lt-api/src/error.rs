//! 領域錯誤 → HTTP 統一錯誤信封。

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use lt_core::{ApiError, ErrorEnvelope};

/// 將領域錯誤轉成 HTTP 回應。
///
/// 狀態碼取 [`lt_core::ErrorCode::http_status`]，body 為統一錯誤信封
/// （`code`／`message`／`details`／`request_id`），`request_id` 由
/// [`crate::middleware`] 的 task-local 提供。
pub fn render(err: ApiError) -> Response {
    let request_id =
        crate::middleware::current_request_id().unwrap_or_else(|| String::from("unknown"));
    let status =
        StatusCode::from_u16(err.code().http_status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let envelope = ErrorEnvelope::from(err).with_request_id(request_id);
    (status, Json(envelope)).into_response()
}
