//! M04 倉存 API；權限由中央 registry，倉庫 Scope 由 M02 helper 逐目標強制檢查。

use axum::extract::rejection::JsonRejection;
use axum::extract::{Extension, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use lt_core::{ApiError, ErrorCode};
use lt_identity::AuthContext;
use lt_inventory::models::*;
use lt_inventory::repository;
use serde::de::DeserializeOwned;
use uuid::Uuid;

use crate::state::AppState;

const STOCK_READ: &str = "stock:read";
const STOCK_ADJUST: &str = "stock:adjust";
const STOCK_TRANSFER: &str = "stock:transfer";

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

fn scope(result: Result<(), lt_identity::error::IdentityError>) -> Result<(), Response> {
    result.map_err(|_| {
        crate::error::render(ApiError::new(
            ErrorCode::AuthScopeDenied,
            "目標倉庫不在你的授權 Scope，未產生資料變更",
        ))
    })
}

fn uuid(value: &str, field: &str) -> Result<Uuid, Response> {
    crate::routes::uuid_path(value, field)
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

#[utoipa::path(
    get, path = "/api/v1/inventory/stock", tag = "inventory", summary = "多倉庫存總覽與 FIFO 估值",
    description = "按 caller 的 DB 倉庫 Scope 過濾；支援 warehouse_id、product_id 與精確分頁。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(STOCK_READ))),
    params(StockQuery),
    responses(
        (status = 200, description = "庫存結餘與 FIFO 估值", body = Page<StockBalance>),
        (status = 400, description = "查詢參數格式錯誤", body = lt_core::ErrorEnvelope),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
        (status = 403, description = "權限或倉庫 Scope 不足", body = lt_core::ErrorEnvelope)
    )
)]
pub async fn list_stock(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    crate::routes::EnvelopeQuery(query): crate::routes::EnvelopeQuery<StockQuery>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    if let Some(id) = query.warehouse_id {
        if let Err(response) = scope(auth.ensure_warehouse_in_scope(id)) {
            return response;
        }
    }
    match repository::list_stock(pool, &query, auth.allowed_warehouse_ids()).await {
        Ok(page) => (StatusCode::OK, Json(page)).into_response(),
        Err(error) => crate::error::render(error),
    }
}

macro_rules! product_query_api {
    ($name:ident, $path:literal, $summary:literal, $model:ty, $repository:ident) => {
        #[utoipa::path(
            get, path = $path, tag = "inventory", summary = $summary,
            description = "單品明細按 sequence／FIFO 次序精確分頁；warehouse_id 越界一律 403，不依賴 client scope 標頭。",
            security(("bearerAuth" = [])), extensions(("permission" = json!(STOCK_READ))),
            params(("product_id" = Uuid, Path, description = "商品 UUID"), ProductStockQuery),
            responses(
                (status = 200, description = "單品分頁明細", body = Page<$model>),
                (status = 400, description = "product_id 不是 UUID", body = lt_core::ErrorEnvelope),
                (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
                (status = 403, description = "權限或倉庫 Scope 不足", body = lt_core::ErrorEnvelope),
                (status = 405, description = "路徑存在但 HTTP method 未註冊", body = lt_core::ErrorEnvelope)
            )
        )]
        pub async fn $name(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Path(product_id): Path<String>, crate::routes::EnvelopeQuery(query): crate::routes::EnvelopeQuery<ProductStockQuery>) -> Response {
            let pool = match pool(&state) { Ok(pool) => pool, Err(response) => return response };
            let product_id = match uuid(&product_id, "product_id") { Ok(id) => id, Err(response) => return response };
            if let Some(id) = query.warehouse_id {
                if let Err(response) = scope(auth.ensure_warehouse_in_scope(id)) { return response; }
            }
            match repository::$repository(pool, product_id, &query, auth.allowed_warehouse_ids()).await {
                Ok(page) => (StatusCode::OK, Json(page)).into_response(),
                Err(error) => crate::error::render(error),
            }
        }
    };
}

product_query_api!(
    list_ledger,
    "/api/v1/inventory/products/{product_id}/ledger",
    "單品不可變 Stock Ledger 分頁",
    StockLedger,
    list_ledger
);
product_query_api!(
    list_layers,
    "/api/v1/inventory/products/{product_id}/layers",
    "單品 FIFO 批次成本層分頁",
    FifoCostLayer,
    list_layers
);

macro_rules! movement_api {
    ($name:ident, $path:literal, $summary:literal, $input:ty, $repository:ident, $action:literal) => {
        #[utoipa::path(
            post, path = $path, tag = "inventory", summary = $summary,
            description = "單一交易內鎖定結餘、append 不可變流水、更新 FIFO 並寫版本化 Outbox 事件。",
            security(("bearerAuth" = [])), extensions(("permission" = json!(STOCK_ADJUST))),
            request_body = $input,
            responses(
                (status = 201, description = "庫存變動已記帳", body = StockLedger),
                (status = 422, description = "請求 JSON、數量或成本驗證失敗", body = lt_core::ErrorEnvelope),
                (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
                (status = 403, description = "缺 stock:adjust 或倉庫 Scope", body = lt_core::ErrorEnvelope),
                (status = 409, description = "Insufficient Stock：禁止負庫存", body = lt_core::ErrorEnvelope)
            )
        )]
        pub async fn $name(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, headers: HeaderMap, payload: Result<Json<$input>, JsonRejection>) -> Response {
            let pool = match pool(&state) { Ok(pool) => pool, Err(response) => return response };
            let input = match parse(payload) { Ok(input) => input, Err(response) => return response };
            if let Err(response) = scope(auth.ensure_warehouse_in_scope(input.warehouse_id)) { return response; }
            let tx = match pool.begin().await { Ok(tx) => tx, Err(error) => return database(error) };
            match repository::$repository(tx, &input, auth.user.id).await {
                Ok((tx, ledger)) => {
                    let event = crate::audit::event(&auth, $action, "stock_ledger", ledger.id, None, Some(crate::audit::snapshot(&ledger)), &headers);
                    if let Err(response) = record_and_commit(&state, tx, &event).await { return response; }
                    (StatusCode::CREATED, Json(ledger)).into_response()
                },
                Err(error) => crate::error::render(error),
            }
        }
    };
}

movement_api!(
    create_receipt,
    "/api/v1/inventory/receipts",
    "確認入庫並建立 FIFO 批次",
    StockReceiptInput,
    receipt_in_tx,
    "inventory.receipt.created"
);
movement_api!(
    create_issue,
    "/api/v1/inventory/issues",
    "確認出庫並按 FIFO 結轉成本",
    StockIssueInput,
    issue_in_tx,
    "inventory.issue.created"
);

#[utoipa::path(
    post, path = "/api/v1/inventory/transfers", tag = "inventory", summary = "建立跨倉調貨單草稿",
    description = "idempotency_key 在組織內唯一；明細在確認時才於單一交易雙邊記帳。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(STOCK_TRANSFER))),
    request_body = CreateTransfer,
    responses(
        (status = 201, description = "調貨單草稿", body = StockTransfer),
        (status = 422, description = "請求 JSON 或調貨明細驗證失敗", body = lt_core::ErrorEnvelope),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
        (status = 403, description = "缺 stock:transfer 或倉庫 Scope", body = lt_core::ErrorEnvelope),
        (status = 409, description = "冪等鍵或明細衝突", body = lt_core::ErrorEnvelope)
    )
)]
pub async fn create_transfer(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    payload: Result<Json<CreateTransfer>, JsonRejection>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let input = match parse(payload) {
        Ok(input) => input,
        Err(response) => return response,
    };
    if let Err(response) = scope(auth.ensure_warehouse_in_scope(input.source_warehouse_id)) {
        return response;
    }
    if let Err(response) = scope(auth.ensure_warehouse_in_scope(input.destination_warehouse_id)) {
        return response;
    }
    let tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(error) => return database(error),
    };
    match repository::create_transfer_in_tx(tx, &input, auth.user.id).await {
        Ok((tx, transfer)) => {
            let event = crate::audit::event(
                &auth,
                "inventory.transfer.created",
                "stock_transfer",
                transfer.id,
                None,
                Some(crate::audit::snapshot(&transfer)),
                &headers,
            );
            if let Err(response) = record_and_commit(&state, tx, &event).await {
                return response;
            }
            (StatusCode::CREATED, Json(transfer)).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}

fn transfer_scope(auth: &AuthContext, transfer: &StockTransfer) -> Result<(), Response> {
    scope(auth.ensure_warehouse_in_scope(transfer.source_warehouse_id))?;
    scope(auth.ensure_warehouse_in_scope(transfer.destination_warehouse_id))
}

macro_rules! transfer_action_api {
    ($name:ident, $path:literal, $summary:literal, $repository:ident, $action:literal) => {
        #[utoipa::path(
            post, path = $path, tag = "inventory", summary = $summary,
            description = "調貨單狀態機與資料庫 row lock 保證重複操作不會重複記帳。",
            security(("bearerAuth" = [])), extensions(("permission" = json!(STOCK_TRANSFER))),
            params(("id" = Uuid, Path, description = "調貨單 UUID")),
            responses(
                (status = 200, description = "調貨單最新狀態", body = StockTransfer),
                (status = 400, description = "id 不是 UUID", body = lt_core::ErrorEnvelope),
                (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
                (status = 403, description = "權限或來源／目標倉 Scope 不足", body = lt_core::ErrorEnvelope),
                (status = 404, description = "調貨單不存在", body = lt_core::ErrorEnvelope),
                (status = 405, description = "路徑存在但 HTTP method 未註冊", body = lt_core::ErrorEnvelope),
                (status = 409, description = "狀態不允許或庫存不足", body = lt_core::ErrorEnvelope)
            )
        )]
        pub async fn $name(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Path(id): Path<String>, headers: HeaderMap) -> Response {
            let pool = match pool(&state) { Ok(pool) => pool, Err(response) => return response };
            let id = match uuid(&id, "id") { Ok(id) => id, Err(response) => return response };
            let mut tx = match pool.begin().await { Ok(tx) => tx, Err(error) => return database(error) };
            let before = match repository::get_transfer_for_update(&mut tx, id).await { Ok(model) => model, Err(error) => return crate::error::render(error) };
            if let Err(response) = transfer_scope(&auth, &before) { return response; }
            match repository::$repository(tx, id, auth.user.id).await {
                Ok((tx, transfer)) => {
                    let event = crate::audit::event(&auth, $action, "stock_transfer", id, Some(crate::audit::snapshot(&before)), Some(crate::audit::snapshot(&transfer)), &headers);
                    if let Err(response) = record_and_commit(&state, tx, &event).await { return response; }
                    (StatusCode::OK, Json(transfer)).into_response()
                },
                Err(error) => crate::error::render(error),
            }
        }
    };
}

transfer_action_api!(
    complete_transfer,
    "/api/v1/inventory/transfers/{id}/complete",
    "完成調貨：雙邊流水與 FIFO 成本平移",
    complete_transfer_in_tx,
    "inventory.transfer.completed"
);
transfer_action_api!(
    cancel_transfer,
    "/api/v1/inventory/transfers/{id}/cancel",
    "取消 draft 調貨單",
    cancel_transfer_in_tx,
    "inventory.transfer.cancelled"
);

#[utoipa::path(
    post, path = "/api/v1/inventory/stock-takes", tag = "inventory", summary = "建立庫存盤點單草稿",
    description = "保存帳面快照與實盤數量；核准時以差異 append count_adjustment，不改寫歷史。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(STOCK_ADJUST))),
    request_body = CreateStockTake,
    responses(
        (status = 201, description = "盤點單草稿", body = StockTake),
        (status = 422, description = "請求 JSON 或盤點明細驗證失敗", body = lt_core::ErrorEnvelope),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
        (status = 403, description = "缺 stock:adjust 或倉庫 Scope", body = lt_core::ErrorEnvelope),
        (status = 409, description = "冪等鍵或明細衝突", body = lt_core::ErrorEnvelope)
    )
)]
pub async fn create_stock_take(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    payload: Result<Json<CreateStockTake>, JsonRejection>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let input = match parse(payload) {
        Ok(input) => input,
        Err(response) => return response,
    };
    if let Err(response) = scope(auth.ensure_warehouse_in_scope(input.warehouse_id)) {
        return response;
    }
    let tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(error) => return database(error),
    };
    match repository::create_stock_take_in_tx(tx, &input, auth.user.id).await {
        Ok((tx, take)) => {
            let event = crate::audit::event(
                &auth,
                "inventory.stock_take.created",
                "stock_take",
                take.id,
                None,
                Some(crate::audit::snapshot(&take)),
                &headers,
            );
            if let Err(response) = record_and_commit(&state, tx, &event).await {
                return response;
            }
            (StatusCode::CREATED, Json(take)).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}

fn stock_take_scope(auth: &AuthContext, take: &StockTake) -> Result<(), Response> {
    scope(auth.ensure_warehouse_in_scope(take.warehouse_id))
}

macro_rules! stock_take_action_api {
    ($name:ident, $path:literal, $summary:literal, $repository:ident, $action:literal) => {
        #[utoipa::path(
            post, path = $path, tag = "inventory", summary = $summary,
            description = "盤點狀態機 draft → submitted → approved，另可取消；重複提交／核准冪等。",
            security(("bearerAuth" = [])), extensions(("permission" = json!(STOCK_ADJUST))),
            params(("id" = Uuid, Path, description = "盤點單 UUID")),
            responses(
                (status = 200, description = "盤點單最新狀態", body = StockTake),
                (status = 400, description = "id 不是 UUID", body = lt_core::ErrorEnvelope),
                (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
                (status = 403, description = "權限或倉庫 Scope 不足", body = lt_core::ErrorEnvelope),
                (status = 404, description = "盤點單不存在", body = lt_core::ErrorEnvelope),
                (status = 405, description = "路徑存在但 HTTP method 未註冊", body = lt_core::ErrorEnvelope),
                (status = 409, description = "狀態不允許或庫存不足", body = lt_core::ErrorEnvelope)
            )
        )]
        pub async fn $name(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Path(id): Path<String>, headers: HeaderMap) -> Response {
            let pool = match pool(&state) { Ok(pool) => pool, Err(response) => return response };
            let id = match uuid(&id, "id") { Ok(id) => id, Err(response) => return response };
            let mut tx = match pool.begin().await { Ok(tx) => tx, Err(error) => return database(error) };
            let before = match repository::get_stock_take_for_update(&mut tx, id).await { Ok(model) => model, Err(error) => return crate::error::render(error) };
            if let Err(response) = stock_take_scope(&auth, &before) { return response; }
            match repository::$repository(tx, id, auth.user.id).await {
                Ok((tx, take)) => {
                    let event = crate::audit::event(&auth, $action, "stock_take", id, Some(crate::audit::snapshot(&before)), Some(crate::audit::snapshot(&take)), &headers);
                    if let Err(response) = record_and_commit(&state, tx, &event).await { return response; }
                    (StatusCode::OK, Json(take)).into_response()
                },
                Err(error) => crate::error::render(error),
            }
        }
    };
}

stock_take_action_api!(
    submit_stock_take,
    "/api/v1/inventory/stock-takes/{id}/submit",
    "提交盤點單",
    submit_stock_take_in_tx,
    "inventory.stock_take.submitted"
);
#[utoipa::path(
    post, path = "/api/v1/inventory/stock-takes/{id}/approve", tag = "inventory", summary = "核准盤點並 append 差異調整",
    description = "需要 stock:adjust 與倉庫 Scope；EE 下記錄盤點調整 before/after Audit Log。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(STOCK_ADJUST))),
    params(("id" = Uuid, Path, description = "盤點單 UUID")),
    responses((status = 200, description = "盤點已核准", body = StockTake), (status = 400, description = "UUID 格式錯誤", body = lt_core::ErrorEnvelope),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope), (status = 403, description = "權限或倉庫 Scope 不足", body = lt_core::ErrorEnvelope),
        (status = 404, description = "盤點單不存在", body = lt_core::ErrorEnvelope), (status = 405, description = "路徑存在但 HTTP method 未註冊", body = lt_core::ErrorEnvelope),
        (status = 409, description = "狀態或庫存衝突", body = lt_core::ErrorEnvelope))
)]
pub async fn approve_stock_take(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let id = match uuid(&id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let mut tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(error) => return database(error),
    };
    let before = match repository::get_stock_take_for_update(&mut tx, id).await {
        Ok(take) => take,
        Err(error) => return crate::error::render(error),
    };
    if let Err(response) = stock_take_scope(&auth, &before) {
        return response;
    }
    match repository::approve_stock_take_in_tx(tx, id, auth.user.id).await {
        Ok((tx, model)) => {
            let event = crate::audit::event(
                &auth,
                "inventory.stock_take.approved",
                "stock_take",
                id,
                Some(crate::audit::snapshot(&before)),
                Some(crate::audit::snapshot(&model)),
                &headers,
            );
            if let Err(response) = record_and_commit(&state, tx, &event).await {
                return response;
            }
            (StatusCode::OK, Json(model)).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}

stock_take_action_api!(
    cancel_stock_take,
    "/api/v1/inventory/stock-takes/{id}/cancel",
    "取消未核准盤點單",
    cancel_stock_take_in_tx,
    "inventory.stock_take.cancelled"
);
