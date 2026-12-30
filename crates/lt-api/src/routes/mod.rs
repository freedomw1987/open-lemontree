//! M01／M02 端點與 Router 組裝；路由本身即 OpenAPI 規格來源。

pub mod accounting;
pub mod auth;
pub mod catalog;
pub mod enterprise;
pub mod health;
pub mod identity;
pub mod import_export;
pub mod inventory;
pub mod meta;
pub mod plugins;
pub mod pos;
pub mod purchasing;
pub mod setup;

use axum::extract::{DefaultBodyLimit, FromRequestParts, Query};
use axum::http::request::Parts;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use lt_core::{ApiError, ErrorCode, ErrorDetail, ErrorEnvelope};
use serde::de::DeserializeOwned;
use utoipa_axum::router::{OpenApiRouter, UtoipaMethodRouterExt};
use utoipa_axum::routes;
use uuid::Uuid;

use crate::state::AppState;

/// 將各模組端點註冊到既有 OpenApiRouter。
pub fn register(router: OpenApiRouter<AppState>) -> OpenApiRouter<AppState> {
    router
        .routes(routes!(health::health))
        .routes(routes!(meta::meta))
        .routes(routes!(setup::status, setup::create))
        .routes(routes!(auth::login))
        .routes(routes!(auth::refresh))
        .routes(routes!(auth::me))
        .routes(routes!(enterprise::enterprise_status))
        .routes(routes!(enterprise::features))
        .routes(routes!(enterprise::import_license))
        .routes(routes!(enterprise::list_audit_logs))
        .routes(routes!(enterprise::export_audit_logs))
        .routes(routes!(enterprise::diagnostics))
        .routes(routes!(enterprise::backup_guide))
        .routes(routes!(catalog::list_products, catalog::create_product))
        .routes(routes!(
            catalog::get_product,
            catalog::update_product,
            catalog::delete_product
        ))
        .routes(routes!(catalog::product_by_barcode))
        .routes(routes!(catalog::list_clients, catalog::create_client))
        .routes(routes!(
            catalog::get_client,
            catalog::update_client,
            catalog::delete_client
        ))
        .routes(routes!(
            catalog::list_custom_fields,
            catalog::create_custom_field
        ))
        .routes(routes!(
            catalog::get_custom_field,
            catalog::update_custom_field,
            catalog::delete_custom_field
        ))
        .routes(routes!(identity::list_employees, identity::create_employee))
        .routes(routes!(
            identity::update_employee,
            identity::delete_employee
        ))
        .routes(routes!(identity::list_roles, identity::create_role))
        .routes(routes!(identity::update_role, identity::delete_role))
        .routes(routes!(identity::list_stores, identity::create_store))
        .routes(routes!(identity::update_store, identity::delete_store))
        .routes(routes!(
            identity::list_warehouses,
            identity::create_warehouse
        ))
        .routes(routes!(
            identity::update_warehouse,
            identity::delete_warehouse
        ))
        .routes(routes!(identity::permission_catalog))
        .routes(routes!(inventory::list_stock))
        .routes(routes!(inventory::list_ledger))
        .routes(routes!(inventory::list_layers))
        .routes(routes!(inventory::create_receipt))
        .routes(routes!(inventory::create_issue))
        .routes(routes!(inventory::create_transfer))
        .routes(routes!(inventory::complete_transfer))
        .routes(routes!(inventory::cancel_transfer))
        .routes(routes!(inventory::create_stock_take))
        .routes(routes!(inventory::submit_stock_take))
        .routes(routes!(inventory::approve_stock_take))
        .routes(routes!(inventory::cancel_stock_take))
        .routes(routes!(pos::checkout).layer(DefaultBodyLimit::max(pos::POS_MAX_BODY_BYTES)))
        .routes(routes!(pos::list_orders))
        .routes(routes!(pos::create_order).layer(DefaultBodyLimit::max(pos::POS_MAX_BODY_BYTES)))
        .routes(routes!(pos::complete_order))
        .routes(routes!(pos::cancel_order))
        .routes(routes!(pos::refund).layer(DefaultBodyLimit::max(pos::POS_MAX_BODY_BYTES)))
        .routes(routes!(pos::get_order))
        .routes(routes!(pos::receipt))
        .routes(routes!(pos::list_products))
        .routes(routes!(pos::day_close))
        .routes(routes!(pos::day_close_entries))
        .routes(routes!(pos::day_close_receipt))
        .routes(routes!(
            purchasing::list_suppliers,
            purchasing::create_supplier
        ))
        .routes(routes!(
            purchasing::get_supplier,
            purchasing::update_supplier,
            purchasing::delete_supplier
        ))
        .routes(routes!(
            purchasing::list_purchase_orders,
            purchasing::receive_purchase
        ))
        .routes(routes!(purchasing::get_purchase_order))
        .routes(routes!(purchasing::return_purchase))
        .routes(routes!(plugins::list_plugins, plugins::create_plugin))
        .routes(routes!(plugins::update_plugin, plugins::deactivate_plugin))
        .routes(routes!(plugins::event_schemas))
        .routes(routes!(plugins::token_scopes))
        .routes(routes!(plugins::create_token, plugins::list_tokens))
        .routes(routes!(plugins::revoke_token))
        .routes(routes!(plugins::list_deliveries))
        .routes(routes!(plugins::resend_delivery))
        .routes(routes!(plugins::resend_batch))
        .routes(routes!(plugins::patch_product_fields))
        .routes(routes!(plugins::patch_client_fields))
        .routes(routes!(
            accounting::list_accounts,
            accounting::create_account
        ))
        .routes(routes!(
            accounting::update_account,
            accounting::delete_account
        ))
        .routes(routes!(accounting::list_journals, accounting::post_journal))
        .routes(routes!(accounting::get_journal))
        .routes(routes!(accounting::reverse_journal))
        .routes(routes!(accounting::account_ledger))
        .routes(routes!(accounting::trial_balance))
        .routes(
            routes!(import_export::dry_run)
                .layer(DefaultBodyLimit::max(import_export::MAX_IMPORT_BYTES)),
        )
        .routes(
            routes!(import_export::commit)
                .layer(DefaultBodyLimit::max(import_export::MAX_IMPORT_BYTES)),
        )
        .routes(
            routes!(import_export::download_template)
                .layer(DefaultBodyLimit::max(import_export::MAX_IMPORT_BYTES)),
        )
        .routes(
            routes!(import_export::export)
                .layer(DefaultBodyLimit::max(import_export::MAX_IMPORT_BYTES)),
        )
}

fn bad_request(field: &str, message: impl Into<String>) -> Response {
    let message = message.into();
    let error = ApiError::new(ErrorCode::ValidationError, message.clone())
        .with_detail(ErrorDetail::new(field, message));
    let request_id = crate::middleware::current_request_id().unwrap_or_else(|| "unknown".into());
    let envelope = ErrorEnvelope::from(error).with_request_id(request_id);
    (StatusCode::BAD_REQUEST, Json(envelope)).into_response()
}

/// 將 path 參數解析為 UUID；任何 rejection 都回 400 JSON ErrorEnvelope，絕不洩漏 text/plain。
pub fn uuid_path(value: &str, field: &str) -> Result<Uuid, Response> {
    Uuid::parse_str(value)
        .map_err(|_| bad_request(field, format!("path 參數 {field} 必須是合法 UUID 格式")))
}

/// Query extractor 的統一錯誤信封包裝；Axum 預設 text/plain 不得穿出 API。
pub struct EnvelopeQuery<T>(pub T);

fn unprocessable_query(field: &str, message: impl Into<String>) -> Response {
    let message = message.into();
    let error = ApiError::new(ErrorCode::ValidationError, message.clone())
        .with_detail(ErrorDetail::new(field, message));
    let request_id = crate::middleware::current_request_id().unwrap_or_else(|| "unknown".into());
    let envelope = ErrorEnvelope::from(error).with_request_id(request_id);
    (StatusCode::UNPROCESSABLE_ENTITY, Json(envelope)).into_response()
}

/// 指定 query 契約要求 422 時使用；其他端點繼續保留既有 400 行為。
pub struct EnvelopeQueryValidation<T>(pub T);

impl<T: utoipa::IntoParams> utoipa::IntoParams for EnvelopeQuery<T> {
    fn into_params(
        _parameter_in_provider: impl Fn() -> Option<utoipa::openapi::path::ParameterIn>,
    ) -> Vec<utoipa::openapi::path::Parameter> {
        T::into_params(|| Some(utoipa::openapi::path::ParameterIn::Query))
    }
}

impl<S, T> FromRequestParts<S> for EnvelopeQuery<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Query::<T>::from_request_parts(parts, state)
            .await
            .map(|Query(value)| Self(value))
            .map_err(|rejection| bad_request("query", format!("query 參數格式錯誤：{rejection}")))
    }
}

impl<T: utoipa::IntoParams> utoipa::IntoParams for EnvelopeQueryValidation<T> {
    fn into_params(
        _parameter_in_provider: impl Fn() -> Option<utoipa::openapi::path::ParameterIn>,
    ) -> Vec<utoipa::openapi::path::Parameter> {
        T::into_params(|| Some(utoipa::openapi::path::ParameterIn::Query))
    }
}

impl<S, T> FromRequestParts<S> for EnvelopeQueryValidation<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Query::<T>::from_request_parts(parts, state)
            .await
            .map(|Query(value)| Self(value))
            .map_err(|rejection| {
                let message = format!("query 參數格式錯誤：{rejection}");
                if message.contains("occurred_from") || message.contains("occurred_to") {
                    unprocessable_query("query", message)
                } else {
                    // 既有分頁／UUID 契約仍然係 400；新日期契約才以 422 回應。
                    bad_request("query", message)
                }
            })
    }
}

/// 全域 fallback：未匹配路由一律回統一錯誤信封。
pub async fn fallback() -> Response {
    crate::error::render(ApiError::new(ErrorCode::NotFound, "找不到對應的路由"))
}

/// 路徑存在但 method 未註冊：在业务 extractor 前直接回 405 統一錯誤信封。
pub async fn method_not_allowed() -> Response {
    crate::error::render(ApiError::new(
        ErrorCode::MethodNotAllowed,
        "此路徑不支援此 HTTP method",
    ))
}
