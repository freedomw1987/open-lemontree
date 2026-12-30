//! M03 商品、客戶與 Custom Fields Schema API；權限只由中央 PROTECTED_ROUTES 判定。

use axum::extract::rejection::JsonRejection;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use lt_catalog::models::*;
use lt_catalog::repository;
use lt_core::{ApiError, ErrorCode};
use lt_identity::AuthContext;
use serde::de::DeserializeOwned;

use crate::state::AppState;

const PRODUCT_READ: &str = "product:read";
const PRODUCT_WRITE: &str = "product:write";
const CLIENT_READ: &str = "client:read";
const CLIENT_WRITE: &str = "client:write";
const FIELD_READ: &str = "custom_field:read";
const FIELD_WRITE: &str = "custom_field:write";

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

fn pool(state: &AppState) -> Result<&sqlx::PgPool, Response> {
    state.db.as_ref().ok_or_else(|| {
        crate::error::render(ApiError::new(
            ErrorCode::ServiceUnavailable,
            "資料庫尚未就緒",
        ))
    })
}

macro_rules! list_api {
    ($name:ident, $path:literal, $summary:literal, $model:ty, $repository:ident, $permission:ident) => {
        #[utoipa::path(
            get, path = $path, tag = "catalog", summary = $summary,
            description = "支援 q、barcode、status、page/page_size；filter_key/filter_value 只接受已啟用 filterable 欄位。M03 為組織層資料，不適用 store/warehouse scope。",
            security(("bearerAuth" = [])), extensions(("permission" = json!($permission))),
            params(CatalogListQuery),
            responses(
                (status = 200, description = "分頁列表", body = Page<$model>),
                (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
                (status = 403, description = "權限不足", body = lt_core::ErrorEnvelope),
                (status = 422, description = "篩選條件不正確", body = lt_core::ErrorEnvelope)
            )
        )]
        pub async fn $name(State(state): State<AppState>, Query(query): Query<CatalogListQuery>) -> Response {
            let pool = match pool(&state) { Ok(pool) => pool, Err(response) => return response };
            if let Err(message) = query.validate() {
                return crate::error::render(ApiError::new(ErrorCode::ValidationError, message));
            }
            match repository::$repository(pool, &query).await {
                Ok(page) => (StatusCode::OK, Json(page)).into_response(),
                Err(error) => crate::error::render(error),
            }
        }
    };
}

list_api!(
    list_products,
    "/api/v1/catalog/products",
    "商品分頁與條碼／Custom Fields 篩選",
    Product,
    list_products,
    PRODUCT_READ
);
list_api!(
    list_clients,
    "/api/v1/catalog/clients",
    "客戶分頁與 Custom Fields 篩選",
    Client,
    list_clients,
    CLIENT_READ
);
list_api!(
    list_custom_fields,
    "/api/v1/catalog/custom-fields",
    "Custom Field Schema 分頁列表",
    CustomFieldDefinition,
    list_custom_fields,
    FIELD_READ
);

macro_rules! get_api {
    ($name:ident, $path:literal, $summary:literal, $model:ty, $repository:ident, $permission:ident) => {
        #[utoipa::path(
                    get, path = $path, tag = "catalog", summary = $summary,
                    description = "以 UUID 讀取組織層主檔；回傳 Custom Fields 原始 JSONB 與 label: value 顯示契約。",
                    security(("bearerAuth" = [])), extensions(("permission" = json!($permission))),
                    params(("id" = Uuid, Path, description = "主檔 UUID")),
                    responses(
                        (status = 200, description = "主檔詳情", body = $model),
                        (status = 400, description = "id 不是 UUID", body = lt_core::ErrorEnvelope),
                        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
                        (status = 403, description = "權限不足", body = lt_core::ErrorEnvelope),
                        (status = 404, description = "資料不存在", body = lt_core::ErrorEnvelope),
                        (status = 405, description = "路徑存在但 HTTP method 未註冊", body = lt_core::ErrorEnvelope)
                    )
                )]
        pub async fn $name(State(state): State<AppState>, Path(id): Path<String>) -> Response {
            let pool = match pool(&state) {
                Ok(pool) => pool,
                Err(response) => return response,
            };
            let id = match crate::routes::uuid_path(&id, "id") { Ok(id) => id, Err(response) => return response };
            match repository::$repository(pool, id).await {
                Ok(model) => (StatusCode::OK, Json(model)).into_response(),
                Err(error) => crate::error::render(error),
            }
        }
    };
}

get_api!(
    get_product,
    "/api/v1/catalog/products/{id}",
    "讀取商品詳情",
    Product,
    get_product,
    PRODUCT_READ
);
get_api!(
    get_client,
    "/api/v1/catalog/clients/{id}",
    "讀取客戶詳情",
    Client,
    get_client,
    CLIENT_READ
);
get_api!(
    get_custom_field,
    "/api/v1/catalog/custom-fields/{id}",
    "讀取 Custom Field Schema",
    CustomFieldDefinition,
    get_custom_field,
    FIELD_READ
);

#[utoipa::path(
    get, path = "/api/v1/catalog/products/barcode/{barcode}", tag = "catalog",
    summary = "以唯一条碼精準查詢商品",
    description = "以 organization_id + barcode 精準匹配 products_organization_barcode_key 複合 unique index；需要 product:read。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(PRODUCT_READ))),
    params(("barcode" = String, Path, description = "完整條碼，不做模糊搜尋")),
    responses(
        (status = 200, description = "條碼對應商品", body = Product),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
        (status = 403, description = "權限不足", body = lt_core::ErrorEnvelope),
        (status = 404, description = "條碼不存在", body = lt_core::ErrorEnvelope)
    )
)]
pub async fn product_by_barcode(
    State(state): State<AppState>,
    Path(barcode): Path<String>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    match repository::product_by_barcode(pool, &barcode).await {
        Ok(product) => (StatusCode::OK, Json(product)).into_response(),
        Err(error) => crate::error::render(error),
    }
}

macro_rules! create_api {
    ($name:ident, $path:literal, $summary:literal, $input:ty, $model:ty, $repository:ident, $permission:ident, $action:literal, $entity:literal) => {
        #[utoipa::path(
            post, path = $path, tag = "catalog", summary = $summary,
            description = "寫入與標準領域事件在同一 PostgreSQL transaction；Custom Fields 先經 Schema 驗證。",
            security(("bearerAuth" = [])), extensions(("permission" = json!($permission))),
            request_body = $input,
            responses(
                (status = 201, description = "建立成功", body = $model),
                (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
                (status = 403, description = "權限不足，零資料變更", body = lt_core::ErrorEnvelope),
                (status = 409, description = "唯一鍵衝突", body = lt_core::ErrorEnvelope),
                (status = 422, description = "欄位級驗證失敗", body = lt_core::ErrorEnvelope)
            )
        )]
        pub async fn $name(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, headers: HeaderMap, payload: Result<Json<$input>, JsonRejection>) -> Response {
            let pool = match pool(&state) { Ok(pool) => pool, Err(response) => return response };
            let input = match parse(payload) { Ok(input) => input, Err(response) => return response };
            let mut tx = match pool.begin().await { Ok(tx) => tx, Err(error) => return crate::error::render(ApiError::new(ErrorCode::InternalError, error.to_string())) };
            match repository::$repository(&mut tx, &input, auth.user.id).await {
                Ok(model) => {
                    let event = crate::audit::event(&auth, $action, $entity, model.id, None, Some(crate::audit::snapshot(&model)), &headers);
                    if let Err(response) = crate::audit::record_in_transaction(&state, &mut tx, &event).await { return response; }
                    if let Err(error) = tx.commit().await { return crate::error::render(ApiError::new(ErrorCode::InternalError, error.to_string())); }
                    (StatusCode::CREATED, Json(model)).into_response()
                },
                Err(error) => crate::error::render(error),
            }
        }
    };
}

create_api!(
    create_product,
    "/api/v1/catalog/products",
    "建立商品、SKU、定價與唯一條碼",
    CreateProduct,
    Product,
    create_product_in_tx,
    PRODUCT_WRITE,
    "catalog.product.created",
    "product"
);
create_api!(
    create_client,
    "/api/v1/catalog/clients",
    "建立客戶主數據",
    CreateClient,
    Client,
    create_client_in_tx,
    CLIENT_WRITE,
    "catalog.client.created",
    "client"
);
create_api!(
    create_custom_field,
    "/api/v1/catalog/custom-fields",
    "註冊完整 Custom Field Schema",
    CustomFieldInput,
    CustomFieldDefinition,
    create_custom_field_in_tx,
    FIELD_WRITE,
    "catalog.custom_field.created",
    "custom_field"
);

macro_rules! update_api {
    ($name:ident, $path:literal, $summary:literal, $input:ty, $model:ty, $repository:ident, $before:ident, $permission:ident, $action:literal, $entity:literal) => {
        #[utoipa::path(
            put, path = $path, tag = "catalog", summary = $summary,
            description = "更新組織層主檔並重新執行 Custom Fields Schema 驗證；主檔與事件同事務寫入。",
            security(("bearerAuth" = [])), extensions(("permission" = json!($permission))),
            params(("id" = Uuid, Path, description = "主檔 UUID")),
            request_body = $input,
            responses(
                (status = 200, description = "更新成功", body = $model),
                (status = 400, description = "id 不是 UUID", body = lt_core::ErrorEnvelope),
                (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
                (status = 403, description = "權限不足", body = lt_core::ErrorEnvelope),
                (status = 404, description = "資料不存在", body = lt_core::ErrorEnvelope),
                (status = 405, description = "路徑存在但 HTTP method 未註冊", body = lt_core::ErrorEnvelope),
                (status = 409, description = "唯一鍵衝突", body = lt_core::ErrorEnvelope),
                (status = 422, description = "欄位級驗證失敗", body = lt_core::ErrorEnvelope)
            )
        )]
        pub async fn $name(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Path(id): Path<String>, headers: HeaderMap, payload: Result<Json<$input>, JsonRejection>) -> Response {
            let pool = match pool(&state) { Ok(pool) => pool, Err(response) => return response };
            let id = match crate::routes::uuid_path(&id, "id") { Ok(id) => id, Err(response) => return response };
            let input = match parse(payload) { Ok(input) => input, Err(response) => return response };
            let mut tx = match pool.begin().await { Ok(tx) => tx, Err(error) => return crate::error::render(ApiError::new(ErrorCode::InternalError, error.to_string())) };
            let before = match repository::$before(&mut tx, id).await { Ok(model) => model, Err(error) => return crate::error::render(error) };
            match repository::$repository(&mut tx, id, &input, auth.user.id).await {
                Ok(model) => {
                    let event = crate::audit::event(&auth, $action, $entity, id, Some(crate::audit::snapshot(&before)), Some(crate::audit::snapshot(&model)), &headers);
                    if let Err(response) = crate::audit::record_in_transaction(&state, &mut tx, &event).await { return response; }
                    if let Err(error) = tx.commit().await { return crate::error::render(ApiError::new(ErrorCode::InternalError, error.to_string())); }
                    (StatusCode::OK, Json(model)).into_response()
                },
                Err(error) => crate::error::render(error),
            }
        }
    };
}

#[utoipa::path(
    put, path = "/api/v1/catalog/products/{id}", tag = "catalog", summary = "更新商品與 Custom Fields",
    description = "需要 product:write；價格變更在 EE 下記錄 before/after Audit Log。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(PRODUCT_WRITE))),
    params(("id" = Uuid, Path, description = "商品 UUID")), request_body = UpdateProduct,
    responses((status = 200, description = "商品已更新", body = Product), (status = 400, description = "UUID 格式錯誤", body = lt_core::ErrorEnvelope),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope), (status = 403, description = "權限不足", body = lt_core::ErrorEnvelope),
        (status = 404, description = "商品不存在", body = lt_core::ErrorEnvelope), (status = 405, description = "路徑存在但 HTTP method 未註冊", body = lt_core::ErrorEnvelope),
        (status = 409, description = "唯一鍵衝突", body = lt_core::ErrorEnvelope), (status = 422, description = "欄位驗證失敗", body = lt_core::ErrorEnvelope))
)]
pub async fn update_product(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
    headers: HeaderMap,
    payload: Result<Json<UpdateProduct>, JsonRejection>,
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
        Err(error) => {
            return crate::error::render(ApiError::new(ErrorCode::InternalError, error.to_string()))
        }
    };
    let before = match repository::get_product_for_update(&mut tx, id).await {
        Ok(product) => product,
        Err(error) => return crate::error::render(error),
    };
    match repository::update_product_in_tx(&mut tx, id, &input, auth.user.id).await {
        Ok(model) => {
            let updated = crate::audit::event(
                &auth,
                "catalog.product.updated",
                "product",
                id,
                Some(crate::audit::snapshot(&before)),
                Some(crate::audit::snapshot(&model)),
                &headers,
            );
            if let Err(response) =
                crate::audit::record_in_transaction(&state, &mut tx, &updated).await
            {
                return response;
            }
            if before.price != model.price {
                let price_changed = crate::audit::event(
                    &auth,
                    "catalog.product.price_changed",
                    "product",
                    id,
                    Some(crate::audit::snapshot(&before)),
                    Some(crate::audit::snapshot(&model)),
                    &headers,
                );
                if let Err(response) =
                    crate::audit::record_in_transaction(&state, &mut tx, &price_changed).await
                {
                    return response;
                }
            }
            if let Err(error) = tx.commit().await {
                return crate::error::render(ApiError::new(
                    ErrorCode::InternalError,
                    error.to_string(),
                ));
            }
            (StatusCode::OK, Json(model)).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}

update_api!(
    update_client,
    "/api/v1/catalog/clients/{id}",
    "更新客戶與 Custom Fields",
    UpdateClient,
    Client,
    update_client_in_tx,
    get_client_for_update,
    CLIENT_WRITE,
    "catalog.client.updated",
    "client"
);
update_api!(
    update_custom_field,
    "/api/v1/catalog/custom-fields/{id}",
    "更新 Custom Field Schema",
    CustomFieldInput,
    CustomFieldDefinition,
    update_custom_field_in_tx,
    get_custom_field_for_update,
    FIELD_WRITE,
    "catalog.custom_field.updated",
    "custom_field"
);

macro_rules! delete_api {
    ($name:ident, $path:literal, $summary:literal, $repository:ident, $before:ident, $permission:ident, $event:literal, $action:literal, $entity:literal) => {
        #[utoipa::path(
            delete, path = $path, tag = "catalog", summary = $summary,
            description = "只寫停用／軟刪除標記，絕不物理刪除；同一 transaction 寫領域事件。",
            security(("bearerAuth" = [])), extensions(("permission" = json!($permission))),
            params(("id" = Uuid, Path, description = "主檔 UUID")),
            responses(
                (status = 204, description = $event),
                (status = 400, description = "id 不是 UUID", body = lt_core::ErrorEnvelope),
                (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
                (status = 403, description = "權限不足", body = lt_core::ErrorEnvelope),
                (status = 404, description = "資料不存在", body = lt_core::ErrorEnvelope),
                (status = 405, description = "路徑存在但 HTTP method 未註冊", body = lt_core::ErrorEnvelope)
            )
        )]
        pub async fn $name(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Path(id): Path<String>, headers: HeaderMap) -> Response {
            let pool = match pool(&state) { Ok(pool) => pool, Err(response) => return response };
            let id = match crate::routes::uuid_path(&id, "id") { Ok(id) => id, Err(response) => return response };
            let mut tx = match pool.begin().await { Ok(tx) => tx, Err(error) => return crate::error::render(ApiError::new(ErrorCode::InternalError, error.to_string())) };
            let before = match repository::$before(&mut tx, id).await { Ok(model) => model, Err(error) => return crate::error::render(error) };
            match repository::$repository(&mut tx, id, auth.user.id).await {
                Ok(_model) => {
                    let event = crate::audit::event(&auth, $action, $entity, id, Some(crate::audit::snapshot(&before)), None, &headers);
                    if let Err(response) = crate::audit::record_in_transaction(&state, &mut tx, &event).await { return response; }
                    if let Err(error) = tx.commit().await { return crate::error::render(ApiError::new(ErrorCode::InternalError, error.to_string())); }
                    StatusCode::NO_CONTENT.into_response()
                },
                Err(error) => crate::error::render(error),
            }
        }
    };
}

delete_api!(
    delete_product,
    "/api/v1/catalog/products/{id}",
    "停用商品（軟刪除）",
    deactivate_product_in_tx,
    get_product_for_update,
    PRODUCT_WRITE,
    "商品已停用",
    "catalog.product.deleted",
    "product"
);
delete_api!(
    delete_client,
    "/api/v1/catalog/clients/{id}",
    "停用客戶並保留歷史訂單關聯",
    deactivate_client_in_tx,
    get_client_for_update,
    CLIENT_WRITE,
    "客戶已停用，歷史關聯保留",
    "catalog.client.deleted",
    "client"
);
delete_api!(
    delete_custom_field,
    "/api/v1/catalog/custom-fields/{id}",
    "停用 Custom Field Schema",
    disable_custom_field_in_tx,
    get_custom_field_for_update,
    FIELD_WRITE,
    "Schema 已停用，歷史 label 保留",
    "catalog.custom_field.deleted",
    "custom_field"
);
