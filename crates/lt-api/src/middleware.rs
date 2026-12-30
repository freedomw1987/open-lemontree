//! request-id 中介軟體。
//!
//! 沿用傳入的 `x-request-id`（多服務追蹤），否則生成 UUIDv4；
//! 注入 request extension、task-local（供錯誤信封讀取）與回應標頭，
//! 並包一個 `http_request` tracing span（結構化日誌）。

use std::net::SocketAddr;

use axum::extract::State;
use axum::extract::{ConnectInfo, Request};
use axum::http::{HeaderMap, HeaderValue};
use lt_core::{ApiError, ErrorCode};
use uuid::Uuid;

use crate::state::AppState;
use axum::middleware::Next;
use axum::response::Response;
use tracing::Instrument;

/// request-id HTTP 標頭名稱。
pub const HEADER_REQUEST_ID: &str = "x-request-id";

tokio::task_local! {
    static REQUEST_ID: String;
    static PEER_IP: String;
}

/// 只在沒有 ConnectInfo 時填入 unspecified；絕不覆寫真 server／測試提供的 peer。
pub async fn connect_info_fallback(mut request: Request, next: Next) -> Response {
    if request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .is_none()
    {
        request
            .extensions_mut()
            .insert(ConnectInfo(SocketAddr::from(([0, 0, 0, 0], 0))));
    }
    next.run(request).await
}

/// 請求範圍的 request-id（存於 request extensions）。
#[derive(Debug, Clone)]
pub struct RequestId(pub String);

/// 讀取目前請求的 request-id（僅在中介軟體 scope 內有效）。
pub fn current_request_id() -> Option<String> {
    REQUEST_ID.try_with(|id| id.clone()).ok()
}

/// 由 ConnectInfo 與 trusted proxy 規則推導的來源 IP；不採信 request body。
pub fn current_peer_ip() -> Option<String> {
    PEER_IP.try_with(|ip| ip.clone()).ok()
}

fn trusted_forwarded_ip(headers: &HeaderMap, peer: SocketAddr) -> Option<String> {
    let trusted = std::env::var("LT_TRUSTED_PROXY_IPS")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .any(|value| value == peer.ip().to_string());
    if !trusted {
        return None;
    }
    headers
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// 中介軟體：注入／傳遞 request-id。
pub async fn request_id(mut req: Request, next: Next) -> Response {
    let request_id = req
        .headers()
        .get(HEADER_REQUEST_ID)
        .and_then(|value| value.to_str().ok())
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    req.extensions_mut().insert(RequestId(request_id.clone()));

    let span = tracing::info_span!(
        "http_request",
        request_id = %request_id,
        method = %req.method(),
        path = %req.uri().path(),
    );

    let mut response = REQUEST_ID
        .scope(request_id.clone(), next.run(req).instrument(span))
        .await;

    if let Ok(value) = HeaderValue::from_str(&request_id) {
        response.headers_mut().insert(HEADER_REQUEST_ID, value);
    }
    response
}

/// 匯入 Content-Length 預檢：必須在任何 body extractor 之前執行，已知超標時零 chunk 讀取。
pub async fn import_body_size_guard(request: Request, next: Next) -> Response {
    if request.uri().path().starts_with("/api/v1/import-export/")
        && request.method() == axum::http::Method::POST
    {
        if let Some(value) = request.headers().get(axum::http::header::CONTENT_LENGTH) {
            let length = value
                .to_str()
                .ok()
                .and_then(|value| value.parse::<u64>().ok());
            let Some(length) = length else {
                return crate::error::render(ApiError::new(
                    ErrorCode::InvalidImport,
                    "Content-Length 格式錯誤",
                ));
            };
            if length > crate::routes::import_export::MAX_IMPORT_BYTES as u64 {
                return crate::error::render(ApiError::new(
                    ErrorCode::PayloadTooLarge,
                    "匯入檔不可超過 10 MiB；Content-Length 預檢已拒絕，未讀取 body",
                ));
            }
        }
        let content_type = request
            .headers()
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if !matches!(content_type.as_str(), "text/csv" | "application/json") {
            return crate::error::render(ApiError::new(
                ErrorCode::UnsupportedFormat,
                "Content-Type 必須是 text/csv 或 application/json（可附 charset=utf-8）",
            ));
        }
    }
    let is_pos_body_route = request.method() == axum::http::Method::POST
        && [
            "/api/v1/pos/checkout",
            "/api/v1/pos/orders",
            "/api/v1/pos/orders/{id}/returns",
        ]
        .iter()
        .any(|template| path_matches(template, request.uri().path()));
    if is_pos_body_route {
        if let Some(value) = request.headers().get(axum::http::header::CONTENT_LENGTH) {
            let length = value
                .to_str()
                .ok()
                .and_then(|value| value.parse::<u64>().ok());
            let Some(length) = length else {
                return crate::error::render(ApiError::new(
                    ErrorCode::ValidationError,
                    "POS Content-Length 格式錯誤",
                ));
            };
            if length > crate::routes::pos::POS_MAX_BODY_BYTES as u64 {
                return crate::error::render(ApiError::new(
                    ErrorCode::PayloadTooLarge,
                    format!(
                        "POS 請求不可超過 1 MiB（{} bytes）；Content-Length 預檢已拒絕，未讀取 body",
                        crate::routes::pos::POS_MAX_BODY_BYTES
                    ),
                ));
            }
        }
    }
    next.run(request).await
}

/// 路由層顯式權限守衛（供動態掛載的模組 router）；產品端點仍須登錄中央 registry。
#[derive(Debug, Clone)]
pub struct RequiredPermission(pub &'static str);

impl RequiredPermission {
    pub fn new(code: &'static str) -> Self {
        Self(code)
    }
}

/// 受保護路由單一登錄真相：method＋path template＋權限碼。
/// 每個新業務端點必須在此登錄；OpenAPI 對帳測試防止漏登錄或權限碼漂移。
#[derive(Debug, Clone, Copy)]
pub struct ProtectedRoute {
    pub method: &'static str,
    pub path: &'static str,
    pub permission: Option<&'static str>,
}

impl ProtectedRoute {
    const fn new(
        method: &'static str,
        path: &'static str,
        permission: Option<&'static str>,
    ) -> Self {
        Self {
            method,
            path,
            permission,
        }
    }
}

const IDENTITY: Option<&str> = Some("identity:manage");
const PRODUCT_READ: Option<&str> = Some("product:read");
const PRODUCT_WRITE: Option<&str> = Some("product:write");
const CLIENT_READ: Option<&str> = Some("client:read");
const CLIENT_WRITE: Option<&str> = Some("client:write");
const FIELD_READ: Option<&str> = Some("custom_field:read");
const FIELD_WRITE: Option<&str> = Some("custom_field:write");
const STOCK_READ: Option<&str> = Some("stock:read");
const STOCK_ADJUST: Option<&str> = Some("stock:adjust");
const STOCK_TRANSFER: Option<&str> = Some("stock:transfer");
const ACCOUNTING_READ: Option<&str> = Some("accounting:read");
const ACCOUNTING_POST: Option<&str> = Some("accounting:post");
const ACCOUNTING_MANAGE: Option<&str> = Some("accounting:manage");
const DATA_IMPORT: Option<&str> = Some("data:import");
const DATA_EXPORT: Option<&str> = Some("data:export");
const POS_CREATE: Option<&str> = Some("pos:create");
const POS_REFUND: Option<&str> = Some("pos:refund");
const POS_READ: Option<&str> = Some("pos:read");
const POS_DAY_CLOSE: Option<&str> = Some("pos:day_close");
const PURCHASING_MANAGE: Option<&str> = Some("purchasing:manage");
const PURCHASING_RECEIVE: Option<&str> = Some("purchasing:receive");
const PURCHASING_RETURN: Option<&str> = Some("purchasing:return");
const PURCHASING_READ: Option<&str> = Some("purchasing:read");
const PLUGIN_READ: Option<&str> = Some("plugin:read");
const PLUGIN_MANAGE: Option<&str> = Some("plugin:manage");
const OPS_READ: Option<&str> = Some("ops:read");
const AUDIT_READ: Option<&str> = Some("audit:read");
const AUDIT_EXPORT: Option<&str> = Some("audit:export");
const NONE: Option<&str> = None;

/// 所有需要 Bearer 的產品端點；不使用路徑前綴推斷，避免契約漂移。
pub const PROTECTED_ROUTES: &[ProtectedRoute] = &[
    ProtectedRoute::new("GET", "/api/v1/auth/me", NONE),
    ProtectedRoute::new("GET", "/api/v1/meta", NONE),
    ProtectedRoute::new("GET", "/api/v1/enterprise/status", OPS_READ),
    ProtectedRoute::new("GET", "/api/v1/enterprise/features", OPS_READ),
    ProtectedRoute::new("POST", "/api/v1/enterprise/license", IDENTITY),
    ProtectedRoute::new("GET", "/api/v1/enterprise/audit-logs", AUDIT_READ),
    ProtectedRoute::new("GET", "/api/v1/enterprise/audit-logs/export", AUDIT_EXPORT),
    ProtectedRoute::new("GET", "/api/v1/enterprise/diagnostics", OPS_READ),
    ProtectedRoute::new("GET", "/api/v1/enterprise/backup-guide", OPS_READ),
    ProtectedRoute::new("GET", "/api/v1/identity/employees", IDENTITY),
    ProtectedRoute::new("POST", "/api/v1/identity/employees", IDENTITY),
    ProtectedRoute::new("PUT", "/api/v1/identity/employees/{id}", IDENTITY),
    ProtectedRoute::new("DELETE", "/api/v1/identity/employees/{id}", IDENTITY),
    ProtectedRoute::new("GET", "/api/v1/identity/roles", IDENTITY),
    ProtectedRoute::new("POST", "/api/v1/identity/roles", IDENTITY),
    ProtectedRoute::new("PUT", "/api/v1/identity/roles/{id}", IDENTITY),
    ProtectedRoute::new("DELETE", "/api/v1/identity/roles/{id}", IDENTITY),
    ProtectedRoute::new("GET", "/api/v1/identity/stores", IDENTITY),
    ProtectedRoute::new("POST", "/api/v1/identity/stores", IDENTITY),
    ProtectedRoute::new("PUT", "/api/v1/identity/stores/{id}", IDENTITY),
    ProtectedRoute::new("DELETE", "/api/v1/identity/stores/{id}", IDENTITY),
    ProtectedRoute::new("GET", "/api/v1/identity/warehouses", IDENTITY),
    ProtectedRoute::new("POST", "/api/v1/identity/warehouses", IDENTITY),
    ProtectedRoute::new("PUT", "/api/v1/identity/warehouses/{id}", IDENTITY),
    ProtectedRoute::new("DELETE", "/api/v1/identity/warehouses/{id}", IDENTITY),
    ProtectedRoute::new("GET", "/api/v1/identity/permissions", IDENTITY),
    ProtectedRoute::new("GET", "/api/v1/catalog/products", PRODUCT_READ),
    ProtectedRoute::new("POST", "/api/v1/catalog/products", PRODUCT_WRITE),
    ProtectedRoute::new("GET", "/api/v1/catalog/products/{id}", PRODUCT_READ),
    ProtectedRoute::new("PUT", "/api/v1/catalog/products/{id}", PRODUCT_WRITE),
    ProtectedRoute::new("DELETE", "/api/v1/catalog/products/{id}", PRODUCT_WRITE),
    ProtectedRoute::new(
        "GET",
        "/api/v1/catalog/products/barcode/{barcode}",
        PRODUCT_READ,
    ),
    ProtectedRoute::new("GET", "/api/v1/catalog/clients", CLIENT_READ),
    ProtectedRoute::new("POST", "/api/v1/catalog/clients", CLIENT_WRITE),
    ProtectedRoute::new("GET", "/api/v1/catalog/clients/{id}", CLIENT_READ),
    ProtectedRoute::new("PUT", "/api/v1/catalog/clients/{id}", CLIENT_WRITE),
    ProtectedRoute::new("DELETE", "/api/v1/catalog/clients/{id}", CLIENT_WRITE),
    ProtectedRoute::new("GET", "/api/v1/catalog/custom-fields", FIELD_READ),
    ProtectedRoute::new("POST", "/api/v1/catalog/custom-fields", FIELD_WRITE),
    ProtectedRoute::new("GET", "/api/v1/catalog/custom-fields/{id}", FIELD_READ),
    ProtectedRoute::new("PUT", "/api/v1/catalog/custom-fields/{id}", FIELD_WRITE),
    ProtectedRoute::new("DELETE", "/api/v1/catalog/custom-fields/{id}", FIELD_WRITE),
    ProtectedRoute::new("GET", "/api/v1/inventory/stock", STOCK_READ),
    ProtectedRoute::new(
        "GET",
        "/api/v1/inventory/products/{product_id}/ledger",
        STOCK_READ,
    ),
    ProtectedRoute::new(
        "GET",
        "/api/v1/inventory/products/{product_id}/layers",
        STOCK_READ,
    ),
    ProtectedRoute::new("POST", "/api/v1/inventory/receipts", STOCK_ADJUST),
    ProtectedRoute::new("POST", "/api/v1/inventory/issues", STOCK_ADJUST),
    ProtectedRoute::new("POST", "/api/v1/inventory/transfers", STOCK_TRANSFER),
    ProtectedRoute::new(
        "POST",
        "/api/v1/inventory/transfers/{id}/complete",
        STOCK_TRANSFER,
    ),
    ProtectedRoute::new(
        "POST",
        "/api/v1/inventory/transfers/{id}/cancel",
        STOCK_TRANSFER,
    ),
    ProtectedRoute::new("POST", "/api/v1/inventory/stock-takes", STOCK_ADJUST),
    ProtectedRoute::new(
        "POST",
        "/api/v1/inventory/stock-takes/{id}/submit",
        STOCK_ADJUST,
    ),
    ProtectedRoute::new(
        "POST",
        "/api/v1/inventory/stock-takes/{id}/approve",
        STOCK_ADJUST,
    ),
    ProtectedRoute::new(
        "POST",
        "/api/v1/inventory/stock-takes/{id}/cancel",
        STOCK_ADJUST,
    ),
    ProtectedRoute::new("GET", "/api/v1/accounting/accounts", ACCOUNTING_READ),
    ProtectedRoute::new("POST", "/api/v1/accounting/accounts", ACCOUNTING_MANAGE),
    ProtectedRoute::new("PUT", "/api/v1/accounting/accounts/{id}", ACCOUNTING_MANAGE),
    ProtectedRoute::new(
        "DELETE",
        "/api/v1/accounting/accounts/{id}",
        ACCOUNTING_MANAGE,
    ),
    ProtectedRoute::new("GET", "/api/v1/accounting/journals", ACCOUNTING_READ),
    ProtectedRoute::new("POST", "/api/v1/accounting/journals", ACCOUNTING_POST),
    ProtectedRoute::new("GET", "/api/v1/accounting/journals/{id}", ACCOUNTING_READ),
    ProtectedRoute::new(
        "POST",
        "/api/v1/accounting/journals/{id}/reverse",
        ACCOUNTING_POST,
    ),
    ProtectedRoute::new(
        "GET",
        "/api/v1/accounting/accounts/{id}/ledger",
        ACCOUNTING_READ,
    ),
    ProtectedRoute::new("GET", "/api/v1/accounting/trial-balance", ACCOUNTING_READ),
    ProtectedRoute::new("POST", "/api/v1/pos/checkout", POS_CREATE),
    ProtectedRoute::new("POST", "/api/v1/pos/orders", POS_CREATE),
    ProtectedRoute::new("GET", "/api/v1/pos/orders", POS_READ),
    ProtectedRoute::new("POST", "/api/v1/pos/orders/{id}/checkout", POS_CREATE),
    ProtectedRoute::new("POST", "/api/v1/pos/orders/{id}/cancel", POS_CREATE),
    ProtectedRoute::new("POST", "/api/v1/pos/orders/{id}/returns", POS_REFUND),
    ProtectedRoute::new("GET", "/api/v1/pos/orders/{id}", POS_READ),
    ProtectedRoute::new("GET", "/api/v1/pos/orders/{id}/receipt", POS_READ),
    ProtectedRoute::new("GET", "/api/v1/pos/products", POS_READ),
    ProtectedRoute::new("GET", "/api/v1/pos/day-close", POS_DAY_CLOSE),
    ProtectedRoute::new("GET", "/api/v1/pos/day-close/entries", POS_DAY_CLOSE),
    ProtectedRoute::new("GET", "/api/v1/pos/day-close/receipt", POS_DAY_CLOSE),
    ProtectedRoute::new("GET", "/api/v1/purchasing/suppliers", PURCHASING_READ),
    ProtectedRoute::new("POST", "/api/v1/purchasing/suppliers", PURCHASING_MANAGE),
    ProtectedRoute::new("GET", "/api/v1/purchasing/suppliers/{id}", PURCHASING_READ),
    ProtectedRoute::new(
        "PUT",
        "/api/v1/purchasing/suppliers/{id}",
        PURCHASING_MANAGE,
    ),
    ProtectedRoute::new(
        "DELETE",
        "/api/v1/purchasing/suppliers/{id}",
        PURCHASING_MANAGE,
    ),
    ProtectedRoute::new("GET", "/api/v1/purchasing/purchase-orders", PURCHASING_READ),
    ProtectedRoute::new(
        "POST",
        "/api/v1/purchasing/purchase-orders",
        PURCHASING_RECEIVE,
    ),
    ProtectedRoute::new(
        "GET",
        "/api/v1/purchasing/purchase-orders/{id}",
        PURCHASING_READ,
    ),
    ProtectedRoute::new(
        "POST",
        "/api/v1/purchasing/purchase-orders/{id}/returns",
        PURCHASING_RETURN,
    ),
    ProtectedRoute::new("GET", "/api/v1/plugins", PLUGIN_READ),
    ProtectedRoute::new("POST", "/api/v1/plugins", PLUGIN_MANAGE),
    ProtectedRoute::new("PUT", "/api/v1/plugins/{id}", PLUGIN_MANAGE),
    ProtectedRoute::new("DELETE", "/api/v1/plugins/{id}", PLUGIN_MANAGE),
    ProtectedRoute::new("GET", "/api/v1/plugins/events", PLUGIN_READ),
    ProtectedRoute::new("GET", "/api/v1/plugins/scopes", PLUGIN_READ),
    ProtectedRoute::new("POST", "/api/v1/plugins/{id}/tokens", PLUGIN_MANAGE),
    ProtectedRoute::new("GET", "/api/v1/plugins/{id}/tokens", PLUGIN_READ),
    ProtectedRoute::new(
        "DELETE",
        "/api/v1/plugins/{id}/tokens/{token_id}",
        PLUGIN_MANAGE,
    ),
    ProtectedRoute::new("GET", "/api/v1/webhooks/deliveries", PLUGIN_READ),
    ProtectedRoute::new(
        "POST",
        "/api/v1/webhooks/deliveries/{id}/resend",
        PLUGIN_MANAGE,
    ),
    ProtectedRoute::new(
        "POST",
        "/api/v1/webhooks/deliveries/resend-batch",
        PLUGIN_MANAGE,
    ),
    ProtectedRoute::new(
        "PATCH",
        "/api/v1/catalog/products/custom-fields/{id}",
        PRODUCT_WRITE,
    ),
    ProtectedRoute::new(
        "PATCH",
        "/api/v1/catalog/clients/{id}/custom-fields",
        CLIENT_WRITE,
    ),
    ProtectedRoute::new(
        "POST",
        "/api/v1/import-export/{dataset}/dry-run",
        DATA_IMPORT,
    ),
    ProtectedRoute::new(
        "POST",
        "/api/v1/import-export/{dataset}/commit",
        DATA_IMPORT,
    ),
    ProtectedRoute::new(
        "GET",
        "/api/v1/import-export/{dataset}/template",
        DATA_IMPORT,
    ),
    ProtectedRoute::new("GET", "/api/v1/import-export/{dataset}/export", DATA_EXPORT),
];

fn path_matches(template: &str, path: &str) -> bool {
    template
        .split('/')
        .zip(path.split('/'))
        .all(|(expected, actual)| {
            expected == actual || (expected.starts_with('{') && expected.ends_with('}'))
        })
        && template.split('/').count() == path.split('/').count()
}

fn protected_route(method: &str, path: &str) -> Option<&'static ProtectedRoute> {
    PROTECTED_ROUTES
        .iter()
        .find(|route| route.method == method && path_matches(route.path, path))
}

fn is_protected_path(path: &str) -> bool {
    PROTECTED_ROUTES
        .iter()
        .any(|route| path_matches(route.path, path))
}

/// 統一認證＋RBAC＋門店／倉庫 Scope 中介層。
///
/// 權限在進入 handler 前判斷，故 403 不可能產生資料變更。業務 handler 必須以
/// `AuthContext` 的共用 scope helper 驗證實際目標；client 標頭不是授權依據。
pub async fn rbac_scope(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let peer = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|connect| connect.0)
        .unwrap_or_else(|| SocketAddr::from(([0, 0, 0, 0], 0)));
    let peer_ip = (!peer.ip().is_unspecified()).then(|| {
        trusted_forwarded_ip(request.headers(), peer).unwrap_or_else(|| peer.ip().to_string())
    });
    if let Some(peer_ip) = peer_ip {
        return PEER_IP
            .scope(peer_ip, rbac_scope_with_peer(state, request, next))
            .await;
    }
    rbac_scope_with_peer(state, request, next).await
}

async fn rbac_scope_with_peer(state: AppState, mut request: Request, next: Next) -> Response {
    // 公開端點不需 Bearer；中央 registry 與顯式 route-layer 守衛都是真權限檢查。
    let registered = protected_route(request.method().as_str(), request.uri().path());
    let protected_path = is_protected_path(request.uri().path());
    let extension_permission = request
        .extensions()
        .get::<RequiredPermission>()
        .map(|permission| permission.0);
    let required = extension_permission.or_else(|| registered.and_then(|route| route.permission));
    if registered.is_none() && extension_permission.is_none() && !protected_path {
        return next.run(request).await;
    }
    let Some(pool) = &state.db else {
        return crate::error::render(ApiError::new(
            ErrorCode::ServiceUnavailable,
            "資料庫尚未就緒，請稍候重試",
        ));
    };
    let Some(token) = bearer_token(request.headers()) else {
        return crate::error::render(ApiError::new(
            ErrorCode::Unauthorized,
            "缺少 Authorization: Bearer <token> 標頭",
        ));
    };
    let (context, plugin_principal) = if token.starts_with("ltp_") {
        let (context, principal) = match lt_plugins::auth::authenticate(pool, token).await {
            Ok(authenticated) => authenticated,
            Err(_) => {
                return crate::error::render(ApiError::new(
                    ErrorCode::AuthScopeDenied,
                    "Plugin Token 無效、已過期或已撤銷",
                ))
            }
        };
        if !lt_plugins::auth::route_allowed_for_plugin(
            request.method().as_str(),
            request.uri().path(),
            required,
        ) {
            return crate::error::render(ApiError::new(
                ErrorCode::AuthScopeDenied,
                "Plugin Token Scope 不允許此操作",
            ));
        }
        (context, Some(principal))
    } else {
        let claims = match lt_foundation::auth::verify_token(&state.jwt_secret, token) {
            Ok(claims) => claims,
            Err(_) => {
                return crate::error::render(ApiError::new(
                    ErrorCode::Unauthorized,
                    "Token 無效或已過期，請重新登入",
                ));
            }
        };
        let context = match lt_identity::auth::context_from_claims(pool, &claims).await {
            Ok(context) => context,
            Err(_) => {
                return crate::error::render(ApiError::new(
                    ErrorCode::Unauthorized,
                    "帳號已停用或 Token 無效",
                ));
            }
        };
        (context, None)
    };
    if let Some(required) = required {
        if !context.can(required) {
            return crate::error::render(ApiError::new(
                ErrorCode::AuthScopeDenied,
                format!("缺少權限碼 {required}，請聯絡管理員調整角色"),
            ));
        }
    }
    if let Some(response) = check_scope_header(request.headers(), "x-store-id", |id| {
        context.allows_store(id)
    }) {
        return response;
    }
    if let Some(response) = check_scope_header(request.headers(), "x-warehouse-id", |id| {
        context.allows_warehouse(id)
    }) {
        return response;
    }
    if let Some(principal) = plugin_principal {
        request.extensions_mut().insert(principal);
    }
    request.extensions_mut().insert(context);
    next.run(request).await
}

fn check_scope_header(
    headers: &HeaderMap,
    name: &'static str,
    allowed: impl FnOnce(Uuid) -> bool,
) -> Option<Response> {
    let value = headers.get(name)?.to_str().ok()?;
    let Ok(id) = Uuid::parse_str(value) else {
        return Some(crate::error::render(ApiError::new(
            ErrorCode::ValidationError,
            format!("{name} 必須是 UUID"),
        )));
    };
    if allowed(id) {
        None
    } else {
        Some(crate::error::render(ApiError::new(
            ErrorCode::AuthScopeDenied,
            "跨門店／倉庫 Scope 操作已被攔截，未產生資料變更",
        )))
    }
}

/// 由 Authorization 標頭取出 Bearer token。
pub fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(axum::http::header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(str::trim)
        .filter(|token| !token.is_empty())
}
