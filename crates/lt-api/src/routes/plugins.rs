//! M07 插件管理、Token、Webhook 死信與 custom-fields 最小寫入端點。

use axum::extract::rejection::JsonRejection;
use axum::extract::{Extension, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use lt_catalog::models::{UpdateClient, UpdateProduct};
use lt_core::{ApiError, ErrorCode};
use lt_identity::AuthContext;
use lt_plugins::models::*;
use lt_plugins::repository;
use serde::de::DeserializeOwned;

use crate::routes::EnvelopeQuery;
use crate::state::AppState;

const PLUGIN_READ: &str = "plugin:read";
const PLUGIN_MANAGE: &str = "plugin:manage";
const PRODUCT_WRITE: &str = "product:write";
const CLIENT_WRITE: &str = "client:write";

fn pool(state: &AppState) -> Result<&sqlx::PgPool, Response> {
    state.db.as_ref().ok_or_else(|| {
        crate::error::render(ApiError::new(
            ErrorCode::ServiceUnavailable,
            "資料庫尚未就緒",
        ))
    })
}

fn parse<T>(payload: Result<Json<T>, JsonRejection>) -> Result<T, Response>
where
    T: DeserializeOwned,
{
    payload.map(|Json(value)| value).map_err(|rejection| {
        crate::error::render(ApiError::new(
            ErrorCode::ValidationError,
            format!("請求內容無法解析：{}", rejection.body_text()),
        ))
    })
}

fn database(error: sqlx::Error) -> Response {
    crate::error::render(ApiError::new(ErrorCode::InternalError, error.to_string()))
}

async fn commit_audited(
    state: &AppState,
    mut tx: sqlx::Transaction<'_, sqlx::Postgres>,
    event: &lt_enterprise::AuditEvent,
) -> Result<(), Response> {
    crate::audit::record_in_transaction(state, &mut tx, event).await?;
    tx.commit().await.map_err(database)
}

fn delivery_snapshot(delivery: &WebhookDelivery) -> serde_json::Value {
    let mut snapshot = crate::audit::snapshot(delivery);
    if let Some(object) = snapshot.as_object_mut() {
        object.remove("signature");
    }
    snapshot
}

#[utoipa::path(
    get,path="/api/v1/plugins",tag="plugins",summary="插件分頁列表",
    description="只回傳管理 metadata；API Key hash 與 HMAC secret 永不由讀取 API 暴露。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(PLUGIN_READ))),params(EnvelopeQuery<PluginListQuery>),
    responses((status=200,body=Page<Plugin>),(status=400,body=lt_core::ErrorEnvelope),(status=401,body=lt_core::ErrorEnvelope),(status=403,body=lt_core::ErrorEnvelope))
)]
pub async fn list_plugins(
    State(state): State<AppState>,
    EnvelopeQuery(query): EnvelopeQuery<PluginListQuery>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    match repository::list_plugins(pool, &query).await {
        Ok(page) => (StatusCode::OK, Json(page)).into_response(),
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(
    post,path="/api/v1/plugins",tag="plugins",summary="註冊外部插件",
    description="API Key 與 HMAC Signing Secret 只在本次 201 回應顯示一次；之後不可由 API/UI 回讀。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(PLUGIN_MANAGE))),request_body=CreatePlugin,
    responses((status=201,body=PluginCreated),(status=401,body=lt_core::ErrorEnvelope),(status=403,body=lt_core::ErrorEnvelope),(status=409,body=lt_core::ErrorEnvelope),(status=422,body=lt_core::ErrorEnvelope))
)]
pub async fn create_plugin(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    payload: Result<Json<CreatePlugin>, JsonRejection>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let input = match parse(payload) {
        Ok(input) => input,
        Err(response) => return response,
    };
    let mut tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(error) => return database(error),
    };
    match repository::create_plugin_in_tx(&mut tx, &input, auth.user.id).await {
        Ok(created) => {
            let event = crate::audit::event(
                &auth,
                "plugins.plugin.registered",
                "plugin",
                created.plugin.id,
                None,
                Some(crate::audit::snapshot(&created.plugin)),
                &headers,
            );
            if let Err(response) = commit_audited(&state, tx, &event).await {
                return response;
            }
            (StatusCode::CREATED, Json(created)).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(
    put,path="/api/v1/plugins/{id}",tag="plugins",summary="更新插件與 Webhook 訂閱",
    description="只能訂閱 event_schemas 已定義的 v1 事件；更新不會回傳任何 credential。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(PLUGIN_MANAGE))),params(("id"=Uuid,Path)),request_body=UpdatePlugin,
    responses((status=200,body=Plugin),(status=400,body=lt_core::ErrorEnvelope),(status=401,body=lt_core::ErrorEnvelope),(status=403,body=lt_core::ErrorEnvelope),(status=404,body=lt_core::ErrorEnvelope),(status=422,body=lt_core::ErrorEnvelope))
)]
pub async fn update_plugin(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
    headers: HeaderMap,
    payload: Result<Json<UpdatePlugin>, JsonRejection>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let id = match crate::routes::uuid_path(&id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let input = match parse(payload) {
        Ok(input) => input,
        Err(response) => return response,
    };
    let mut tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(error) => return database(error),
    };
    let before = match repository::get_plugin_for_update(&mut tx, id).await {
        Ok(plugin) => plugin,
        Err(error) => return crate::error::render(error),
    };
    match repository::update_plugin_in_tx(&mut tx, id, &input, auth.user.id).await {
        Ok(plugin) => {
            let event = crate::audit::event(
                &auth,
                "plugins.plugin.updated",
                "plugin",
                id,
                Some(crate::audit::snapshot(&before)),
                Some(crate::audit::snapshot(&plugin)),
                &headers,
            );
            if let Err(response) = commit_audited(&state, tx, &event).await {
                return response;
            }
            (StatusCode::OK, Json(plugin)).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(
    delete,path="/api/v1/plugins/{id}",tag="plugins",summary="停用插件",
    description="軟停用後停止新派送與 token 驗證；既有不可變派送日誌保留。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(PLUGIN_MANAGE))),params(("id"=Uuid,Path)),
    responses((status=204),(status=400,body=lt_core::ErrorEnvelope),(status=401,body=lt_core::ErrorEnvelope),(status=403,body=lt_core::ErrorEnvelope),(status=404,body=lt_core::ErrorEnvelope))
)]
pub async fn deactivate_plugin(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let id = match crate::routes::uuid_path(&id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let mut tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(error) => return database(error),
    };
    let before = match repository::get_plugin_for_update(&mut tx, id).await {
        Ok(plugin) => plugin,
        Err(error) => return crate::error::render(error),
    };
    match repository::deactivate_plugin_in_tx(&mut tx, id, auth.user.id).await {
        Ok(()) => {
            let event = crate::audit::event(
                &auth,
                "plugins.plugin.deleted",
                "plugin",
                id,
                Some(crate::audit::snapshot(&before)),
                None,
                &headers,
            );
            if let Err(response) = commit_audited(&state, tx, &event).await {
                return response;
            }
            StatusCode::NO_CONTENT.into_response()
        }
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(
    get,path="/api/v1/plugins/events",tag="plugins",summary="已定義事件 Schema 清單",
    description="前端訂閱選擇與外部開發者共用同一份 v1 註冊表。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(PLUGIN_READ))),
    responses((status=200,body=Vec<EventSchemaView>),(status=401,body=lt_core::ErrorEnvelope),(status=403,body=lt_core::ErrorEnvelope))
)]
pub async fn event_schemas() -> Json<Vec<EventSchemaView>> {
    Json(repository::event_views())
}

#[utoipa::path(
    get,path="/api/v1/plugins/scopes",tag="plugins",summary="Plugin Token Scope 白名單",
    description="Scope 採最小權限；catalog:custom_fields:write 不等同完整商品寫入權。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(PLUGIN_READ))),
    responses((status=200,body=Vec<String>),(status=401,body=lt_core::ErrorEnvelope),(status=403,body=lt_core::ErrorEnvelope))
)]
pub async fn token_scopes() -> Json<Vec<String>> {
    Json(
        repository::scope_views()
            .iter()
            .map(|scope| (*scope).to_string())
            .collect(),
    )
}

#[utoipa::path(
    post,path="/api/v1/plugins/{id}/tokens",tag="plugins",summary="建立 Scoped Plugin API Token",
    description="Token 只在本次回應顯示一次；DB 只存 SHA-256 hash，scope 與 expiry 由受控 definer function 驗證。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(PLUGIN_MANAGE))),params(("id"=Uuid,Path)),request_body=CreatePluginToken,
    responses((status=201,body=PluginTokenCreated),(status=400,body=lt_core::ErrorEnvelope),(status=401,body=lt_core::ErrorEnvelope),(status=403,body=lt_core::ErrorEnvelope),(status=422,body=lt_core::ErrorEnvelope))
)]
pub async fn create_token(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
    headers: HeaderMap,
    payload: Result<Json<CreatePluginToken>, JsonRejection>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let id = match crate::routes::uuid_path(&id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let input = match parse(payload) {
        Ok(input) => input,
        Err(response) => return response,
    };
    let mut tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(error) => return database(error),
    };
    match repository::create_token_in_tx(&mut tx, id, &input, auth.user.id).await {
        Ok(created) => {
            let event = crate::audit::event(
                &auth,
                "plugins.token.created",
                "plugin_token",
                created.token.id,
                None,
                Some(crate::audit::snapshot(&created.token)),
                &headers,
            );
            if let Err(response) = commit_audited(&state, tx, &event).await {
                return response;
            }
            (StatusCode::CREATED, Json(created)).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(
    get,path="/api/v1/plugins/{id}/tokens",tag="plugins",summary="插件 Token 狀態清單",
    description="只列出 scope／expiry／revoked_at；token_hash 與明文均不回傳。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(PLUGIN_READ))),params(("id"=Uuid,Path)),
    responses((status=200,body=Vec<PluginToken>),(status=400,body=lt_core::ErrorEnvelope),(status=401,body=lt_core::ErrorEnvelope),(status=403,body=lt_core::ErrorEnvelope))
)]
pub async fn list_tokens(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let id = match crate::routes::uuid_path(&id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    match repository::list_tokens(pool, id).await {
        Ok(tokens) => (StatusCode::OK, Json(tokens)).into_response(),
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(
    delete,path="/api/v1/plugins/{id}/tokens/{token_id}",tag="plugins",summary="即時撤銷 Plugin Token",
    description="由 DB 受控函式寫入 revoked_at；plugin_validate_token 同一刻起不再回傳有效身份。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(PLUGIN_MANAGE))),params(("id"=Uuid,Path),("token_id"=Uuid,Path)),
    responses((status=204),(status=400,body=lt_core::ErrorEnvelope),(status=401,body=lt_core::ErrorEnvelope),(status=403,body=lt_core::ErrorEnvelope),(status=404,body=lt_core::ErrorEnvelope),(status=409,body=lt_core::ErrorEnvelope))
)]
pub async fn revoke_token(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path((id, token_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let id = match crate::routes::uuid_path(&id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let token_id = match crate::routes::uuid_path(&token_id, "token_id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let mut tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(error) => return database(error),
    };
    let before = match repository::get_token_for_update(&mut tx, id, token_id).await {
        Ok(token) => token,
        Err(error) => return crate::error::render(error),
    };
    match repository::revoke_token_in_tx(&mut tx, id, token_id, auth.user.id).await {
        Ok(()) => {
            let after = match repository::get_token_for_update(&mut tx, id, token_id).await {
                Ok(token) => token,
                Err(error) => return crate::error::render(error),
            };
            let event = crate::audit::event(
                &auth,
                "plugins.token.revoked",
                "plugin_token",
                token_id,
                Some(crate::audit::snapshot(&before)),
                Some(crate::audit::snapshot(&after)),
                &headers,
            );
            if let Err(response) = commit_audited(&state, tx, &event).await {
                return response;
            }
            StatusCode::NO_CONTENT.into_response()
        }
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(
    get,path="/api/v1/webhooks/deliveries",tag="plugins",summary="Webhook 投遞日誌與死信清單",
    description="支援 status/event_type 篩選及有界分頁；包含 attempt_count、最後錯誤與重送次數。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(PLUGIN_READ))),params(EnvelopeQuery<DeliveryQuery>),
    responses((status=200,body=Page<WebhookDelivery>),(status=400,body=lt_core::ErrorEnvelope),(status=401,body=lt_core::ErrorEnvelope),(status=403,body=lt_core::ErrorEnvelope),(status=422,body=lt_core::ErrorEnvelope))
)]
pub async fn list_deliveries(
    State(state): State<AppState>,
    EnvelopeQuery(query): EnvelopeQuery<DeliveryQuery>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    match repository::list_deliveries(pool, &query).await {
        Ok(page) => (StatusCode::OK, Json(page)).into_response(),
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(
    post,path="/api/v1/webhooks/deliveries/{id}/resend",tag="plugins",summary="手動重送死信",
    description="保留原 event_id 與不可變 signed payload；增加 resend_count，下一個 attempt 重新 timestamp+sign。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(PLUGIN_MANAGE))),params(("id"=Uuid,Path)),
    responses((status=200,body=WebhookDelivery),(status=400,body=lt_core::ErrorEnvelope),(status=401,body=lt_core::ErrorEnvelope),(status=403,body=lt_core::ErrorEnvelope),(status=404,body=lt_core::ErrorEnvelope),(status=409,body=lt_core::ErrorEnvelope))
)]
pub async fn resend_delivery(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let id = match crate::routes::uuid_path(&id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let mut tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(error) => return database(error),
    };
    let before = match repository::get_delivery_for_update(&mut tx, id).await {
        Ok(delivery) => delivery,
        Err(error) => return crate::error::render(error),
    };
    match repository::resend_delivery_in_tx(&mut tx, id, auth.user.id).await {
        Ok(delivery) => {
            let event = crate::audit::event(
                &auth,
                "plugins.delivery.resent",
                "webhook_delivery",
                id,
                Some(delivery_snapshot(&before)),
                Some(delivery_snapshot(&delivery)),
                &headers,
            );
            if let Err(response) = commit_audited(&state, tx, &event).await {
                return response;
            }
            (StatusCode::OK, Json(delivery)).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(
    post,path="/api/v1/webhooks/deliveries/resend-batch",tag="plugins",summary="批次重送死信",
    description="每批 1..100 個不重複 ID；每筆保留原 event_id，失敗項目回 409 而不假報成功。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(PLUGIN_MANAGE))),request_body=BatchResend,
    responses((status=200,body=BatchResendResult),(status=401,body=lt_core::ErrorEnvelope),(status=403,body=lt_core::ErrorEnvelope),(status=409,body=lt_core::ErrorEnvelope),(status=422,body=lt_core::ErrorEnvelope))
)]
pub async fn resend_batch(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    payload: Result<Json<BatchResend>, JsonRejection>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let input = match parse(payload) {
        Ok(input) => input,
        Err(response) => return response,
    };
    let mut tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(error) => return database(error),
    };
    let mut before = Vec::with_capacity(input.ids.len());
    for id in &input.ids {
        match repository::get_delivery_for_update(&mut tx, *id).await {
            Ok(delivery) => before.push(delivery),
            Err(error) => return crate::error::render(error),
        }
    }
    match repository::resend_batch_in_tx(&mut tx, &input.ids, auth.user.id).await {
        Ok(items) => {
            for (previous, delivery) in before.iter().zip(&items) {
                let event = crate::audit::event(
                    &auth,
                    "plugins.delivery.resent",
                    "webhook_delivery",
                    delivery.id,
                    Some(delivery_snapshot(previous)),
                    Some(delivery_snapshot(delivery)),
                    &headers,
                );
                if let Err(response) =
                    crate::audit::record_in_transaction(&state, &mut tx, &event).await
                {
                    return response;
                }
            }
            if let Err(error) = tx.commit().await {
                return database(error);
            }
            (StatusCode::OK, Json(BatchResendResult { items })).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(
    patch,path="/api/v1/catalog/products/custom-fields/{id}",tag="plugins",summary="Merge Patch 商品 Custom Fields",
    description="Plugin 需 catalog:custom_fields:write；只合併指定 custom field，其他商品欄位保持原值並寫 product.updated outbox。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(PRODUCT_WRITE))),params(("id"=Uuid,Path)),request_body=CustomFieldsPatch,
    responses((status=200,body=lt_catalog::models::Product),(status=400,body=lt_core::ErrorEnvelope),(status=401,body=lt_core::ErrorEnvelope),(status=403,body=lt_core::ErrorEnvelope),(status=404,body=lt_core::ErrorEnvelope),(status=422,body=lt_core::ErrorEnvelope))
)]
pub async fn patch_product_fields(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
    headers: HeaderMap,
    payload: Result<Json<CustomFieldsPatch>, JsonRejection>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let id = match crate::routes::uuid_path(&id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let input = match parse(payload) {
        Ok(input) => input,
        Err(response) => return response,
    };
    let mut tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(error) => return database(error),
    };
    let current = match lt_catalog::repository::get_product_for_update(&mut tx, id).await {
        Ok(product) => product,
        Err(error) => return crate::error::render(error),
    };
    let custom_fields =
        match repository::merge_custom_fields(&current.custom_fields, &input.custom_fields) {
            Ok(fields) => fields,
            Err(error) => return crate::error::render(error),
        };
    let before_snapshot = crate::audit::snapshot(&current);
    let update = UpdateProduct {
        sku: current.sku,
        barcode: current.barcode,
        name: current.name,
        price: current.price,
        currency: current.currency,
        unit: current.unit,
        custom_fields,
        is_active: current.is_active,
    };
    match lt_catalog::repository::update_product_in_tx(&mut tx, id, &update, auth.user.id).await {
        Ok(product) => {
            let event = crate::audit::event(
                &auth,
                "catalog.product.updated",
                "product",
                id,
                Some(before_snapshot),
                Some(crate::audit::snapshot(&product)),
                &headers,
            );
            if let Err(response) = commit_audited(&state, tx, &event).await {
                return response;
            }
            (StatusCode::OK, Json(product)).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(
    patch,path="/api/v1/catalog/clients/{id}/custom-fields",tag="plugins",summary="Merge Patch 客戶 Custom Fields",
    description="Plugin 需 catalog:custom_fields:write；只合併指定 custom field，其他客戶欄位保持原值並寫 client.updated outbox。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(CLIENT_WRITE))),params(("id"=Uuid,Path)),request_body=CustomFieldsPatch,
    responses((status=200,body=lt_catalog::models::Client),(status=400,body=lt_core::ErrorEnvelope),(status=401,body=lt_core::ErrorEnvelope),(status=403,body=lt_core::ErrorEnvelope),(status=404,body=lt_core::ErrorEnvelope),(status=422,body=lt_core::ErrorEnvelope))
)]
pub async fn patch_client_fields(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
    headers: HeaderMap,
    payload: Result<Json<CustomFieldsPatch>, JsonRejection>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let id = match crate::routes::uuid_path(&id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let input = match parse(payload) {
        Ok(input) => input,
        Err(response) => return response,
    };
    let mut tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(error) => return database(error),
    };
    let current = match lt_catalog::repository::get_client_for_update(&mut tx, id).await {
        Ok(client) => client,
        Err(error) => return crate::error::render(error),
    };
    let custom_fields =
        match repository::merge_custom_fields(&current.custom_fields, &input.custom_fields) {
            Ok(fields) => fields,
            Err(error) => return crate::error::render(error),
        };
    let before_snapshot = crate::audit::snapshot(&current);
    let update = UpdateClient {
        code: current.code,
        name: current.name,
        contact_name: current.contact_name,
        phone: current.phone,
        email: current.email,
        address: current.address,
        custom_fields,
        is_active: current.is_active,
    };
    match lt_catalog::repository::update_client_in_tx(&mut tx, id, &update, auth.user.id).await {
        Ok(client) => {
            let event = crate::audit::event(
                &auth,
                "catalog.client.updated",
                "client",
                id,
                Some(before_snapshot),
                Some(crate::audit::snapshot(&client)),
                &headers,
            );
            if let Err(response) = commit_audited(&state, tx, &event).await {
                return response;
            }
            (StatusCode::OK, Json(client)).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}
