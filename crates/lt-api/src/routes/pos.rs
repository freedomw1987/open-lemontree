//! M06 POS API；所有 Scope 由 M02 AuthContext DB helper 強制，與 client 標頭無關。

use axum::extract::rejection::JsonRejection;
use axum::extract::{Extension, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::Json;
use lt_core::{ApiError, ErrorCode};
use lt_identity::AuthContext;
use lt_pos::models::*;
use lt_pos::repository;
use serde::de::DeserializeOwned;
use uuid::Uuid;

use crate::state::AppState;

const CREATE: &str = "pos:create";
const REFUND: &str = "pos:refund";
const READ: &str = "pos:read";
const DAY_CLOSE: &str = "pos:day_close";
/// POS JSON 請求上限 1 MiB；只掛喺 POS body routes，唔改其他端點嘅 Axum 預設。
pub const POS_MAX_BODY_BYTES: usize = 1024 * 1024;

fn pool(state: &AppState) -> Result<&sqlx::PgPool, Response> {
    state.db.as_ref().ok_or_else(|| {
        crate::error::render(ApiError::new(
            ErrorCode::ServiceUnavailable,
            "資料庫尚未就緒",
        ))
    })
}
fn parse<T: DeserializeOwned>(payload: Result<Json<T>, JsonRejection>) -> Result<T, Response> {
    payload.map(|Json(value)| value).map_err(|rejection| {
        if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
            crate::error::render(ApiError::new(
                ErrorCode::PayloadTooLarge,
                format!("POS 請求不可超過 1 MiB（{POS_MAX_BODY_BYTES} bytes）"),
            ))
        } else {
            crate::error::render(ApiError::new(
                ErrorCode::ValidationError,
                format!("請求內容無法解析：{}", rejection.body_text()),
            ))
        }
    })
}
fn key(headers: &HeaderMap) -> Result<String, Response> {
    headers
        .get("idempotency-key")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or_else(|| {
            crate::error::render(ApiError::new(
                ErrorCode::ValidationError,
                "必須提供非空 Idempotency-Key 標頭",
            ))
        })
}
fn uuid(value: &str) -> Result<Uuid, Response> {
    crate::routes::uuid_path(value, "id")
}
fn store_scope(auth: &AuthContext, id: Uuid) -> Result<(), Response> {
    auth.ensure_store_in_scope(id).map_err(|_| {
        crate::error::render(ApiError::new(
            ErrorCode::AuthScopeDenied,
            "目標門店不在你的授權 Scope，未產生資料變更",
        ))
    })
}
fn warehouse_scope(auth: &AuthContext, id: Uuid) -> Result<(), Response> {
    auth.ensure_warehouse_in_scope(id).map_err(|_| {
        crate::error::render(ApiError::new(
            ErrorCode::AuthScopeDenied,
            "目標倉庫不在你的授權 Scope，未產生資料變更",
        ))
    })
}
fn input_scope(auth: &AuthContext, input: &CheckoutRequest) -> Result<(), Response> {
    store_scope(auth, input.store_id)?;
    warehouse_scope(auth, input.warehouse_id)
}

fn database(error: sqlx::Error) -> Response {
    crate::error::render(ApiError::new(ErrorCode::InternalError, error.to_string()))
}

async fn record_and_commit(
    state: &AppState,
    mut tx: sqlx::Transaction<'_, sqlx::Postgres>,
    event: &lt_enterprise::AuditEvent,
) -> Result<(), Response> {
    crate::audit::record_in_transaction(state, &mut tx, event).await?;
    tx.commit().await.map_err(database)
}

#[utoipa::path(post,path="/api/v1/pos/checkout",tag="pos",summary="單一原子交易建立並完成 POS 結帳",
    description="先 M04 FIFO 出庫，再 M05 收入／稅／運費／COGS 複式過帳，最後完成單據與 order.completed outbox。任一步失敗全部回滾。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(CREATE))),request_body=CheckoutRequest,
    responses((status=201,description="已完成銷售單；同 key 重放回原結果",body=SalesOrder),
        (status=400,description="標頭格式錯誤",body=lt_core::ErrorEnvelope),(status=401,description="未認證",body=lt_core::ErrorEnvelope),
        (status=403,description="缺 pos:create 或門店／倉庫 Scope",body=lt_core::ErrorEnvelope),(status=409,description="庫存不足或冪等鍵衝突",body=lt_core::ErrorEnvelope),
        (status=413,description="POS body 超過 1 MiB",body=lt_core::ErrorEnvelope),
        (status=422,description="JSON、定點金額、折扣、稅或付款驗證失敗",body=lt_core::ErrorEnvelope)))]
pub async fn checkout(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    payload: Result<Json<CheckoutRequest>, JsonRejection>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let key = match key(&headers) {
        Ok(key) => key,
        Err(response) => return response,
    };
    let input = match parse(payload) {
        Ok(input) => input,
        Err(response) => return response,
    };
    if let Err(response) = input_scope(&auth, &input) {
        return response;
    }
    let mut tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(error) => return database(error),
    };
    match repository::checkout_in_tx(
        &mut tx,
        auth.user.organization_id,
        auth.user.id,
        &key,
        &input,
    )
    .await
    {
        Ok(order) => {
            let event = crate::audit::event(
                &auth,
                "pos.checkout.completed",
                "sales_order",
                order.id,
                None,
                Some(crate::audit::snapshot(&order)),
                &headers,
            );
            if let Err(response) = record_and_commit(&state, tx, &event).await {
                return response;
            }
            (StatusCode::CREATED, Json(order)).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(post,path="/api/v1/pos/orders",tag="pos",summary="建立 pending 銷售開單",
    description="只建立 pending 單據與定價快照，不扣庫存、不記帳；同 key 返回原單。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(CREATE))),request_body=CheckoutRequest,
    responses((status=201,description="pending 銷售單",body=SalesOrder),(status=401,description="未認證",body=lt_core::ErrorEnvelope),
        (status=403,description="權限或 Scope 不足",body=lt_core::ErrorEnvelope),(status=409,description="冪等鍵衝突",body=lt_core::ErrorEnvelope),
        (status=413,description="POS body 超過 1 MiB",body=lt_core::ErrorEnvelope),
        (status=422,description="請求驗證失敗",body=lt_core::ErrorEnvelope)))]
pub async fn create_order(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    payload: Result<Json<CheckoutRequest>, JsonRejection>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let key = match key(&headers) {
        Ok(key) => key,
        Err(response) => return response,
    };
    let input = match parse(payload) {
        Ok(input) => input,
        Err(response) => return response,
    };
    if let Err(response) = input_scope(&auth, &input) {
        return response;
    }
    let tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(error) => return database(error),
    };
    match repository::create_pending_in_tx(
        tx,
        auth.user.organization_id,
        auth.user.id,
        &key,
        &input,
    )
    .await
    {
        Ok((tx, order)) => {
            let event = crate::audit::event(
                &auth,
                "pos.order.created",
                "sales_order",
                order.id,
                None,
                Some(crate::audit::snapshot(&order)),
                &headers,
            );
            if let Err(response) = record_and_commit(&state, tx, &event).await {
                return response;
            }
            (StatusCode::CREATED, Json(order)).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(post,path="/api/v1/pos/orders/{id}/checkout",tag="pos",summary="完成 pending 銷售單",
    description="沿用開單時的 Idempotency-Key 與金額快照，於單一交易完成 FIFO 與複式過帳。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(CREATE))),params(("id"=Uuid,Path,description="銷售單 UUID")),
    responses((status=201,description="已完成銷售單",body=SalesOrder),(status=400,description="id 格式錯誤",body=lt_core::ErrorEnvelope),
        (status=401,description="未認證",body=lt_core::ErrorEnvelope),(status=403,description="權限或 Scope 不足",body=lt_core::ErrorEnvelope),
        (status=404,description="找不到銷售單",body=lt_core::ErrorEnvelope),(status=409,description="狀態、庫存或冪等衝突",body=lt_core::ErrorEnvelope),
        (status=422,description="標頭或帳務驗證失敗",body=lt_core::ErrorEnvelope)))]
pub async fn complete_order(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let id = match uuid(&id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let key = match key(&headers) {
        Ok(key) => key,
        Err(response) => return response,
    };
    let mut tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(error) => return database(error),
    };
    let before =
        match repository::get_order_for_update(&mut tx, auth.user.organization_id, id).await {
            Ok(order) => order,
            Err(error) => return crate::error::render(error),
        };
    if let Err(response) = store_scope(&auth, before.store_id) {
        return response;
    }
    if let Err(response) = warehouse_scope(&auth, before.warehouse_id) {
        return response;
    }
    match repository::complete_pending_in_tx(tx, auth.user.organization_id, auth.user.id, id, &key)
        .await
    {
        Ok((tx, order)) => {
            let event = crate::audit::event(
                &auth,
                "pos.order.completed",
                "sales_order",
                id,
                Some(crate::audit::snapshot(&before)),
                Some(crate::audit::snapshot(&order)),
                &headers,
            );
            if let Err(response) = record_and_commit(&state, tx, &event).await {
                return response;
            }
            (StatusCode::CREATED, Json(order)).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(post,path="/api/v1/pos/orders/{id}/cancel",tag="pos",summary="取消 pending 銷售單",
    description="只允許 pending→cancelled；已完成單據必須走退貨回沖，不可直接取消。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(CREATE))),params(("id"=Uuid,Path,description="銷售單 UUID")),
    responses((status=200,description="cancelled 銷售單",body=SalesOrder),(status=400,description="id 格式錯誤",body=lt_core::ErrorEnvelope),
        (status=401,description="未認證",body=lt_core::ErrorEnvelope),(status=403,description="權限或 Scope 不足",body=lt_core::ErrorEnvelope),
        (status=404,description="找不到銷售單",body=lt_core::ErrorEnvelope),(status=409,description="非法狀態轉換",body=lt_core::ErrorEnvelope)))]
pub async fn cancel_order(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let id = match uuid(&id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let mut tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(error) => return database(error),
    };
    let before =
        match repository::get_order_for_update(&mut tx, auth.user.organization_id, id).await {
            Ok(order) => order,
            Err(error) => return crate::error::render(error),
        };
    if let Err(response) = store_scope(&auth, before.store_id) {
        return response;
    }
    if let Err(response) = warehouse_scope(&auth, before.warehouse_id) {
        return response;
    }
    match repository::cancel_pending_in_tx(tx, auth.user.organization_id, id).await {
        Ok((tx, order)) => {
            let event = crate::audit::event(
                &auth,
                "pos.order.cancelled",
                "sales_order",
                id,
                Some(crate::audit::snapshot(&before)),
                Some(crate::audit::snapshot(&order)),
                &headers,
            );
            if let Err(response) = record_and_commit(&state, tx, &event).await {
                return response;
            }
            (StatusCode::OK, Json(order)).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(post,path="/api/v1/pos/orders/{id}/returns",tag="pos",summary="全額或部分退貨並回沖 FIFO＋複式",
    description="累計比例計算 gross／折扣／稅／運費；逐層還原原 FIFO 成本，禁止超退；同 key 重放回原退貨單。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(REFUND))),params(("id"=Uuid,Path,description="原銷售單 UUID")),request_body=RefundRequest,
    responses((status=201,description="已完成退貨單；同 key 回原結果",body=SalesReturn),(status=400,description="id 格式錯誤",body=lt_core::ErrorEnvelope),
        (status=401,description="未認證",body=lt_core::ErrorEnvelope),(status=403,description="缺 pos:refund 或 Scope",body=lt_core::ErrorEnvelope),
        (status=404,description="找不到銷售單",body=lt_core::ErrorEnvelope),(status=409,description="超退、狀態或冪等衝突",body=lt_core::ErrorEnvelope),
        (status=413,description="POS body 超過 1 MiB",body=lt_core::ErrorEnvelope),
        (status=422,description="退貨數量或 JSON 驗證失敗",body=lt_core::ErrorEnvelope)))]
pub async fn refund(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
    headers: HeaderMap,
    payload: Result<Json<RefundRequest>, JsonRejection>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let id = match uuid(&id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let key = match key(&headers) {
        Ok(key) => key,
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
    let before_order =
        match repository::get_order_for_update(&mut tx, auth.user.organization_id, id).await {
            Ok(order) => order,
            Err(error) => return crate::error::render(error),
        };
    if let Err(response) = store_scope(&auth, before_order.store_id) {
        return response;
    }
    if let Err(response) = warehouse_scope(&auth, before_order.warehouse_id) {
        return response;
    }
    match repository::refund_in_tx(
        &mut tx,
        auth.user.organization_id,
        auth.user.id,
        id,
        &key,
        &input,
    )
    .await
    {
        Ok(returned) => {
            let event = crate::audit::event(
                &auth,
                "pos.return.completed",
                "sales_return",
                returned.id,
                Some(crate::audit::snapshot(&before_order)),
                Some(crate::audit::snapshot(&returned)),
                &headers,
            );
            if let Err(response) = record_and_commit(&state, tx, &event).await {
                return response;
            }
            (StatusCode::CREATED, Json(returned)).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(get,path="/api/v1/pos/orders/{id}",tag="pos",summary="銷售單與 FIFO 成本拆解",
    description="返回訂單金額、付款、退貨累計與每行 FIFO 層 ID／數量／成本。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(READ))),params(("id"=Uuid,Path,description="銷售單 UUID")),
    responses((status=200,description="銷售單",body=SalesOrder),(status=400,description="id 格式錯誤",body=lt_core::ErrorEnvelope),
        (status=401,description="未認證",body=lt_core::ErrorEnvelope),(status=403,description="權限或 Scope 不足",body=lt_core::ErrorEnvelope),
        (status=404,description="找不到銷售單",body=lt_core::ErrorEnvelope)))]
pub async fn get_order(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let id = match uuid(&id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    match repository::get_order(pool, auth.user.organization_id, id).await {
        Ok(order) => {
            if let Err(response) = store_scope(&auth, order.store_id) {
                return response;
            }
            if let Err(response) = warehouse_scope(&auth, order.warehouse_id) {
                return response;
            }
            (StatusCode::OK, Json(order)).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(get,path="/api/v1/pos/orders",tag="pos",summary="歷史銷售單無限捲動分頁",
    description="page 1..=1000000、per_page 1..=100；next_page 供 infinite-scrolling，超界回 400 JSON。occurred_from／to 為可選 RFC 3339 UTC instants，分別是包含界線的精確下限及上限；商戶本地日由客戶端先按終端時區換算。不帶則保持原行為，壞格式或 from>to 回 422 JSON。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(READ))),params(OrderQuery),
    responses((status=200,description="銷售單分頁",body=Page<SalesOrder>),(status=400,description="分頁錯誤",body=lt_core::ErrorEnvelope),
        (status=401,description="未認證",body=lt_core::ErrorEnvelope),(status=403,description="權限或門店 Scope 不足",body=lt_core::ErrorEnvelope),
        (status=422,description="日期格式或範圍錯誤",body=lt_core::ErrorEnvelope)))]
pub async fn list_orders(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    crate::routes::EnvelopeQueryValidation(query): crate::routes::EnvelopeQueryValidation<
        OrderQuery,
    >,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    if let Some(id) = query.store_id {
        if let Err(response) = store_scope(&auth, id) {
            return response;
        }
    }
    match repository::list_orders(
        pool,
        auth.user.organization_id,
        &query,
        auth.allowed_store_ids(),
    )
    .await
    {
        Ok(page) => (StatusCode::OK, Json(page)).into_response(),
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(get,path="/api/v1/pos/products",tag="pos",operation_id="list_pos_products",summary="POS 商品無限捲動分頁",
    description="支援 SKU／條碼／名稱搜尋；page 與 per_page 有明確上限。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(READ))),params(ProductQuery),
    responses((status=200,description="商品分頁",body=Page<PosProduct>),(status=400,description="分頁或 query 錯誤",body=lt_core::ErrorEnvelope),
        (status=401,description="未認證",body=lt_core::ErrorEnvelope),(status=403,description="缺 pos:read",body=lt_core::ErrorEnvelope)))]
pub async fn list_products(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    crate::routes::EnvelopeQuery(query): crate::routes::EnvelopeQuery<ProductQuery>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    match repository::list_products(pool, auth.user.organization_id, &query).await {
        Ok(page) => (StatusCode::OK, Json(page)).into_response(),
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(get,path="/api/v1/pos/orders/{id}/receipt",tag="pos",summary="可列印 HTML 收據",
    description="確定性 HTML，含金額、COGS、FIFO 層 ID／數量／單位成本／成本與 @media print，不依賴外部服務。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(READ))),params(("id"=Uuid,Path,description="銷售單 UUID")),
    responses((status=200,description="可列印 HTML",content_type="text/html",body=String),(status=400,description="id 格式錯誤",body=lt_core::ErrorEnvelope),
        (status=401,description="未認證",body=lt_core::ErrorEnvelope),(status=403,description="權限或 Scope 不足",body=lt_core::ErrorEnvelope),
        (status=404,description="找不到銷售單",body=lt_core::ErrorEnvelope)))]
pub async fn receipt(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let id = match uuid(&id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    match repository::get_order(pool, auth.user.organization_id, id).await {
        Ok(order) => {
            if let Err(response) = store_scope(&auth, order.store_id) {
                return response;
            }
            if let Err(response) = warehouse_scope(&auth, order.warehouse_id) {
                return response;
            }
        }
        Err(error) => return crate::error::render(error),
    }
    match repository::receipt(pool, auth.user.organization_id, id).await {
        Ok(html) => (StatusCode::OK, Html(html)).into_response(),
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(get,path="/api/v1/pos/day-close",tag="pos",summary="當日結帳總結",
    description="收入、折扣、退貨、淨收入與付款拆分由 Journal 聚合；COGS 由 Stock Ledger 推導並與 5101 對帳。occurred_from／to 為 inclusive RFC 3339 UTC instants且必須成對提供，總數與 /pos/orders 一樣按業務單據 occurred_at 過濾；舊 date 僅作 deprecated UTC 會計日兼容，不可與新參數同用。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(DAY_CLOSE))),params(DayCloseQuery),
    responses((status=200,description="日結單",body=DayClose),(status=400,description="日期／store_id query 錯誤",body=lt_core::ErrorEnvelope),
        (status=401,description="未認證",body=lt_core::ErrorEnvelope),(status=403,description="缺 pos:day_close 或門店 Scope",body=lt_core::ErrorEnvelope),
        (status=422,description="時間窗格式、組合或範圍錯誤",body=lt_core::ErrorEnvelope)))]
pub async fn day_close(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    crate::routes::EnvelopeQueryValidation(query): crate::routes::EnvelopeQueryValidation<
        DayCloseQuery,
    >,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    if let Err(response) = store_scope(&auth, query.store_id) {
        return response;
    }
    match repository::day_close(pool, auth.user.organization_id, &query).await {
        Ok(summary) => (StatusCode::OK, Json(summary)).into_response(),
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(get,path="/api/v1/pos/day-close/entries",tag="pos",summary="日結銷售／退貨明細",
    description="與日結總數共用 inclusive occurred_from／to；只列已入帳單據。每列是 sale/income 或 return/refund，金額只反映本窗口實際發生，不使用原單累計 refunded_total，因此逐列合計等於日結總數。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(DAY_CLOSE))),params(DayCloseEntryQuery),
    responses((status=200,description="日結明細分頁",body=DayCloseEntryPage),(status=400,description="分頁／store_id query 錯誤",body=lt_core::ErrorEnvelope),
        (status=401,description="未認證",body=lt_core::ErrorEnvelope),(status=403,description="缺 pos:day_close 或門店 Scope",body=lt_core::ErrorEnvelope),
        (status=422,description="時間窗格式或範圍錯誤",body=lt_core::ErrorEnvelope)))]
pub async fn day_close_entries(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    crate::routes::EnvelopeQueryValidation(query): crate::routes::EnvelopeQueryValidation<
        DayCloseEntryQuery,
    >,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    if let Err(response) = store_scope(&auth, query.store_id) {
        return response;
    }
    match repository::list_day_close_entries(pool, auth.user.organization_id, &query).await {
        Ok(page) => (StatusCode::OK, Json(page)).into_response(),
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(get,path="/api/v1/pos/day-close/receipt",tag="pos",summary="可列印 HTML 日結單",
    description="與 JSON 日結共用同一 inclusive、必須成對的 occurred_from／occurred_to 業務時間窗及 Journal／Ledger 查詢，輸出確定性可列印 HTML；舊 date 僅作 deprecated UTC 會計日兼容。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(DAY_CLOSE))),params(DayCloseQuery),
    responses((status=200,description="可列印 HTML 日結單",content_type="text/html",body=String),(status=400,description="query 錯誤",body=lt_core::ErrorEnvelope),
        (status=401,description="未認證",body=lt_core::ErrorEnvelope),(status=403,description="缺 pos:day_close 或門店 Scope",body=lt_core::ErrorEnvelope),
        (status=422,description="時間窗格式、組合或範圍錯誤",body=lt_core::ErrorEnvelope)))]
pub async fn day_close_receipt(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    crate::routes::EnvelopeQueryValidation(query): crate::routes::EnvelopeQueryValidation<
        DayCloseQuery,
    >,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    if let Err(response) = store_scope(&auth, query.store_id) {
        return response;
    }
    match repository::day_close(pool, auth.user.organization_id, &query).await {
        Ok(s) => {
            let period = s.date.map(|date| date.to_string()).unwrap_or_else(|| {
                format!(
                    "{} 至 {}",
                    s.occurred_from
                        .map(|value| value.to_rfc3339())
                        .unwrap_or_else(|| "—".into()),
                    s.occurred_to
                        .map(|value| value.to_rfc3339())
                        .unwrap_or_else(|| "—".into())
                )
            });
            let mut html=format!("<!doctype html><html lang=\"zh-Hant\"><head><meta charset=\"utf-8\"><title>日結單 {period}</title><style>body{{font-family:monospace}}@media print{{body{{width:80mm}}}}</style></head><body><h1>日結單 {period}</h1><p>門店：{}</p><table>",s.store_id);
            for (label, value) in [
                ("銷售總額", s.gross_sales),
                ("折扣總額", s.discount_total),
                ("退貨總額", s.refund_total),
                ("淨收入", s.net_income),
                ("FIFO COGS", s.cogs_total),
                ("毛利", s.gross_profit),
            ] {
                html.push_str(&format!("<tr><th>{label}</th><td>{value}</td></tr>"));
            }
            html.push_str(&format!("<tr><th>成交／退貨筆數</th><td>{} / {}</td></tr></table><table><tr><th>科目</th><th>實收</th></tr>",s.sale_count,s.return_count));
            for payment in s.payments {
                html.push_str(&format!(
                    "<tr><td>{} {}</td><td>{}</td></tr>",
                    payment.method, payment.account_code, payment.net_received
                ));
            }
            html.push_str("</table></body></html>");
            (StatusCode::OK, Html(html)).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}
