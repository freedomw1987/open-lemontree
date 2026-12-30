//! `GET /api/v1/meta` — 系統 metadata（受保護端點示範）。

use axum::Json;
use serde::Serialize;
use utoipa::ToSchema;

/// 系統 metadata。
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SystemInfo {
    /// 產品名稱。
    pub name: String,
    /// 服務版本。
    pub version: String,
}

/// 系統 metadata（受 Bearer Token 保護）。
///
/// M02 起由中央受保護路由登錄與統一中介層強制驗證 Bearer。
#[utoipa::path(
    get,
    path = "/api/v1/meta",
    tag = "foundation",
    summary = "系統 metadata",
    description = "回傳服務名稱與版本；必須提供有效 Authorization: Bearer Token。",
    security(("bearerAuth" = [])),
    responses(
        (status = 200, description = "成功", body = SystemInfo),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
    )
)]
pub async fn meta() -> Json<SystemInfo> {
    Json(SystemInfo {
        name: String::from("open-lemontree"),
        version: String::from(env!("CARGO_PKG_VERSION")),
    })
}
