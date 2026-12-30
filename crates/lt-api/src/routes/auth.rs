//! 帳密／SSO 登入、Refresh Token 與目前登入者。

use axum::extract::rejection::JsonRejection;
use axum::extract::{Extension, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use lt_core::{ApiError, ErrorCode};
use lt_foundation::auth::AuthenticatedUser;
use lt_identity::auth::{AuthContext, AuthCredentials, RefreshRequest, TokenPair};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::state::AppState;

/// 登入請求；外部 Provider 可把 password 欄位作為已驗證 assertion。
#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

/// 登入／刷新成功回應（保留 M01 欄位並新增 refresh 機制）。
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LoginResponse {
    pub token: String,
    pub token_type: String,
    pub expires_in: i64,
    pub refresh_token: String,
    pub refresh_expires_in: i64,
    pub user: AuthenticatedUser,
}

impl From<TokenPair> for LoginResponse {
    fn from(pair: TokenPair) -> Self {
        Self {
            token: pair.token,
            token_type: pair.token_type,
            expires_in: pair.expires_in,
            refresh_token: pair.refresh_token,
            refresh_expires_in: pair.refresh_expires_in,
            user: pair.user,
        }
    }
}

/// 登入（CE 本機帳密或可插拔 EE SSO Provider）。
#[utoipa::path(
    post,
    path = "/api/v1/auth/login",
    tag = "identity",
    summary = "員工登入",
    description = "透過 AuthProvider 驗證憑證並簽發 Access Token 與一次性 Refresh Token；錯密碼或停用帳號一律回 401。",
    security(()),
    request_body = LoginRequest,
    responses(
        (status = 200, description = "登入成功", body = LoginResponse),
        (status = 401, description = "憑證不正確或帳號停用", body = lt_core::ErrorEnvelope),
        (status = 422, description = "欄位驗證失敗", body = lt_core::ErrorEnvelope),
    )
)]
pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    payload: Result<Json<LoginRequest>, JsonRejection>,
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
    if request.email.trim().is_empty() || request.password.is_empty() {
        let mut error = ApiError::new(ErrorCode::ValidationError, "登入請求驗證失敗");
        if request.email.trim().is_empty() {
            error = error.with_detail(lt_core::ErrorDetail::new("email", "Email 不可為空"));
        }
        if request.password.is_empty() {
            error = error.with_detail(lt_core::ErrorDetail::new("password", "密碼不可為空"));
        }
        return crate::error::render(error);
    }
    let credentials = AuthCredentials {
        email: request.email,
        password: request.password,
    };
    let mut tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(_) => return database_unavailable(),
    };
    match lt_identity::auth::login_in_tx(
        pool,
        &mut tx,
        state.auth_provider.as_ref(),
        &state.jwt_secret,
        state.jwt_ttl_seconds,
        &credentials,
    )
    .await
    {
        Ok(pair) => {
            let event = lt_enterprise::audit::AuditEvent::new(
                "auth.login",
                Some(&pair.user.id.to_string()),
            )
            .organization(pair.user.organization_id.to_string())
            .actor_email(&pair.user.email)
            .source_ip(crate::audit::source_ip(&headers))
            .entity("user", pair.user.id.to_string())
            .snapshots(
                Some(serde_json::json!({})),
                Some(crate::audit::snapshot(&pair.user)),
            )
            .request_id(crate::middleware::current_request_id());
            if let Err(response) =
                crate::audit::record_in_transaction(&state, &mut tx, &event).await
            {
                return response;
            }
            if tx.commit().await.is_err() {
                return database_unavailable();
            }
            (StatusCode::OK, Json(LoginResponse::from(pair))).into_response()
        }
        Err(lt_identity::error::IdentityError::Unauthorized) => crate::error::render(
            ApiError::new(ErrorCode::Unauthorized, "帳號或密碼不正確，或帳號已停用"),
        ),
        Err(error) => {
            tracing::error!(%error, "登入處理失敗");
            crate::error::render(ApiError::new(
                ErrorCode::InternalError,
                "登入失敗，請查看伺服器日誌",
            ))
        }
    }
}

/// 輪換 Refresh Token。
#[utoipa::path(
    post,
    path = "/api/v1/auth/refresh",
    tag = "identity",
    summary = "刷新 Access Token",
    description = "驗證並撤銷舊 Refresh Token，簽發新 Access Token 與新 Refresh Token；舊 Token 重放回 401。",
    security(()),
    request_body = RefreshRequest,
    responses(
        (status = 200, description = "刷新成功", body = LoginResponse),
        (status = 401, description = "Refresh Token 無效、過期或已使用", body = lt_core::ErrorEnvelope),
    )
)]
pub async fn refresh(
    State(state): State<AppState>,
    headers: HeaderMap,
    payload: Result<Json<RefreshRequest>, JsonRejection>,
) -> Response {
    let Some(pool) = &state.db else {
        return database_unavailable();
    };
    let request = match payload {
        Ok(Json(request)) if !request.refresh_token.is_empty() => request,
        Ok(_) => {
            return crate::error::render(ApiError::new(
                ErrorCode::ValidationError,
                "refresh_token 不可為空",
            ))
        }
        Err(rejection) => {
            return crate::error::render(ApiError::new(
                ErrorCode::ValidationError,
                rejection.body_text(),
            ));
        }
    };
    let mut tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(_) => return database_unavailable(),
    };
    match lt_identity::auth::refresh_in_tx(
        &mut tx,
        &state.jwt_secret,
        state.jwt_ttl_seconds,
        &request.refresh_token,
    )
    .await
    {
        Ok(pair) => {
            let event = lt_enterprise::audit::AuditEvent::new(
                "auth.refreshed",
                Some(&pair.user.id.to_string()),
            )
            .organization(pair.user.organization_id.to_string())
            .actor_email(&pair.user.email)
            .source_ip(crate::audit::source_ip(&headers))
            .entity("user", pair.user.id.to_string())
            .snapshots(None, Some(crate::audit::snapshot(&pair.user)))
            .request_id(crate::middleware::current_request_id());
            if let Err(response) =
                crate::audit::record_in_transaction(&state, &mut tx, &event).await
            {
                return response;
            }
            if tx.commit().await.is_err() {
                return database_unavailable();
            }
            (StatusCode::OK, Json(LoginResponse::from(pair))).into_response()
        }
        Err(lt_identity::error::IdentityError::Unauthorized) => crate::error::render(
            ApiError::new(ErrorCode::Unauthorized, "Refresh Token 無效、過期或已使用"),
        ),
        Err(error) => {
            tracing::error!(%error, "刷新 Token 失敗");
            crate::error::render(ApiError::new(ErrorCode::InternalError, "刷新 Token 失敗"))
        }
    }
}

/// 讀取目前登入者；角色由本機 DB 即時映射，而非信任 Token 內的舊角色。
#[utoipa::path(
    get,
    path = "/api/v1/auth/me",
    tag = "identity",
    summary = "讀取目前登入者",
    description = "統一認證中介層驗證 Bearer Token 並回傳即時本機身份。",
    security(("bearerAuth" = [])),
    responses(
        (status = 200, description = "成功", body = AuthenticatedUser),
        (status = 401, description = "未認證、帳號停用或 Token 無效", body = lt_core::ErrorEnvelope),
    )
)]
pub async fn me(Extension(context): Extension<AuthContext>) -> Response {
    (StatusCode::OK, Json(context.user)).into_response()
}

fn database_unavailable() -> Response {
    crate::error::render(ApiError::new(
        ErrorCode::ServiceUnavailable,
        "資料庫尚未就緒，請稍候重試",
    ))
}
