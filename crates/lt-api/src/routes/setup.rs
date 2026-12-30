//! `POST /api/v1/setup`（首次初始化）與 `GET /api/v1/setup/status`（AC-2／AC-3）。

use axum::extract::rejection::JsonRejection;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use lt_core::{ApiError, ErrorCode};
use lt_foundation::setup::{self, SetupError, SetupRequest, SetupResult, SetupStatus};
use serde::Serialize;
use utoipa::ToSchema;

use crate::state::AppState;

/// 初始化成功回應。
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SetupResponse {
    /// 提示訊息（供 Web 精靈顯示）。
    pub message: String,
    /// 已建立的組織／管理員／門店／倉庫。
    pub result: SetupResult,
}

/// 讀取初始化狀態（公開端點；供 Web 精靈決定顯示初始化表單抑或登入頁）。
#[utoipa::path(
    get,
    path = "/api/v1/setup/status",
    tag = "foundation",
    summary = "讀取系統初始化狀態",
    description = "回報系統是否已完成首次初始化。公開端點。",
    security(()),
    responses(
        (status = 200, description = "成功", body = SetupStatus),
        (status = 503, description = "資料庫不可用", body = lt_core::ErrorEnvelope),
    )
)]
pub async fn status(State(state): State<AppState>) -> Response {
    let Some(pool) = &state.db else {
        return database_unavailable();
    };

    match setup::status(pool).await {
        Ok(status) => (StatusCode::OK, Json(status)).into_response(),
        Err(err) => {
            tracing::error!(error = %err, "讀取初始化狀態失敗");
            database_unavailable()
        }
    }
}

/// 執行首次系統初始化。
///
/// 建立組織、首位超級管理員、首間門店與預設倉庫；完成後端點**永久鎖定**，
/// 後續呼叫一律回 `403 SETUP_ALREADY_COMPLETED`。
#[utoipa::path(
    post,
    path = "/api/v1/setup",
    tag = "foundation",
    summary = "首次系統初始化（建立組織／首位管理員／門店／預設倉庫）",
    description = "僅可成功呼叫一次。完成後端點永久鎖定：重複呼叫回 403 SETUP_ALREADY_COMPLETED。\
公開端點（系統尚未初始化，故無帳號可認證）。",
    security(()),
    request_body = SetupRequest,
    responses(
        (status = 201, description = "初始化完成", body = SetupResponse),
        (status = 403, description = "已初始化，端點鎖定", body = lt_core::ErrorEnvelope),
        (status = 422, description = "欄位驗證失敗", body = lt_core::ErrorEnvelope),
        (status = 503, description = "資料庫不可用", body = lt_core::ErrorEnvelope),
    )
)]
pub async fn create(
    State(state): State<AppState>,
    headers: HeaderMap,
    payload: Result<Json<SetupRequest>, JsonRejection>,
) -> Response {
    let Some(pool) = &state.db else {
        return database_unavailable();
    };

    let request = match payload {
        Ok(Json(request)) => request,
        Err(rejection) => {
            return crate::error::render(ApiError::new(
                ErrorCode::ValidationError,
                format!("請求內容無法解析：{}", rejection.body_text()),
            ));
        }
    };

    let tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(error) => {
            tracing::error!(%error, "初始化交易建立失敗");
            return database_unavailable();
        }
    };
    match setup::run_with_seeder_in_tx(tx, request, &lt_accounting::AccountingCoaSeeder).await {
        Ok((mut tx, result)) => {
            let event = lt_enterprise::AuditEvent::new(
                "setup.initialized",
                Some(&result.admin.id.to_string()),
            )
            .organization(result.organization.id.to_string())
            .actor_email(&result.admin.email)
            .source_ip(crate::audit::source_ip(&headers))
            .entity("organization", result.organization.id.to_string())
            .snapshots(None, Some(crate::audit::snapshot(&result)))
            .request_id(crate::middleware::current_request_id());
            if let Err(response) =
                crate::audit::record_in_transaction(&state, &mut tx, &event).await
            {
                return response;
            }
            if let Err(error) = tx.commit().await {
                tracing::error!(%error, "初始化 commit 失敗");
                return crate::error::render(ApiError::new(
                    ErrorCode::InternalError,
                    "初始化失敗，請查看伺服器日誌",
                ));
            }
            tracing::info!(
                organization_id = %result.organization.id,
                admin_id = %result.admin.id,
                store_id = %result.store.id,
                warehouse_id = %result.warehouse.id,
                "系統初始化完成，初始化端點已鎖定"
            );
            (
                StatusCode::CREATED,
                Json(SetupResponse {
                    message: String::from("初始化完成：組織、首位超級管理員、門店與預設倉庫已建立"),
                    result,
                }),
            )
                .into_response()
        }
        Err(SetupError::AlreadyInitialized) => {
            tracing::warn!("初始化端點已鎖定，拒絕重複初始化");
            crate::error::render(ApiError::new(
                ErrorCode::SetupAlreadyCompleted,
                "系統已完成初始化，初始化端點已永久鎖定",
            ))
        }
        Err(SetupError::Validation(details)) => {
            let mut error = ApiError::new(ErrorCode::ValidationError, "初始化請求驗證失敗");
            for detail in details {
                error = error.with_detail(detail);
            }
            crate::error::render(error)
        }
        Err(err @ (SetupError::Database(_) | SetupError::Hash(_) | SetupError::Seeding(_))) => {
            tracing::error!(error = %err, "初始化失敗");
            crate::error::render(ApiError::new(
                ErrorCode::InternalError,
                "初始化失敗，請查看伺服器日誌",
            ))
        }
    }
}

/// 資料庫未設定／不可用時的統一回應。
fn database_unavailable() -> Response {
    crate::error::render(ApiError::new(
        ErrorCode::ServiceUnavailable,
        "資料庫尚未就緒，請稍候重試",
    ))
}
