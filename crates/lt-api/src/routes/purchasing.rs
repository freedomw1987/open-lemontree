//! M09 Purchasing API；倉庫 Scope 一律由 M02 AuthContext DB helper 強制。

use axum::extract::rejection::JsonRejection;
use axum::extract::{Extension, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use lt_core::{ApiError, ErrorCode};
use lt_enterprise::AuditEvent;
use lt_identity::AuthContext;
use lt_purchasing::models::*;
use lt_purchasing::repository;
use serde::de::DeserializeOwned;
use uuid::Uuid;

use crate::routes::EnvelopeQuery;
use crate::state::AppState;

const MANAGE: &str = "purchasing:manage";
const RECEIVE: &str = "purchasing:receive";
const RETURN: &str = "purchasing:return";
const READ: &str = "purchasing:read";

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
        crate::error::render(ApiError::new(
            ErrorCode::ValidationError,
            format!("請求內容無法解析：{}", rejection.body_text()),
        ))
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

fn warehouse_scope(auth: &AuthContext, id: Uuid) -> Result<(), Response> {
    auth.ensure_warehouse_in_scope(id).map_err(|_| {
        crate::error::render(ApiError::new(
            ErrorCode::AuthScopeDenied,
            "目標倉庫不在你的授權 Scope，未產生資料變更",
        ))
    })
}

fn database(error: sqlx::Error) -> Response {
    crate::error::render(ApiError::new(ErrorCode::InternalError, error.to_string()))
}

async fn commit_audited(
    state: &AppState,
    mut tx: sqlx::Transaction<'_, sqlx::Postgres>,
    event: &AuditEvent,
) -> Result<(), Response> {
    crate::audit::record_in_transaction(state, &mut tx, event).await?;
    tx.commit().await.map_err(database)
}

#[utoipa::path(get,path="/api/v1/purchasing/suppliers",tag="purchasing",summary="供應商關鍵字／狀態篩選與分頁",
    description="以代碼、名稱或聯絡人關鍵字與啟用狀態篩選，回傳有界分頁及完整供應商主數據。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(READ))),params(SupplierQuery),
    responses((status=200,description="供應商分頁",body=Page<Supplier>),(status=400,description="query 格式錯誤",body=lt_core::ErrorEnvelope),
      (status=401,description="未認證",body=lt_core::ErrorEnvelope),(status=403,description="缺 purchasing:read",body=lt_core::ErrorEnvelope),
      (status=422,description="篩選值無效",body=lt_core::ErrorEnvelope)))]
pub async fn list_suppliers(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    EnvelopeQuery(query): EnvelopeQuery<SupplierQuery>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    match repository::list_suppliers(pool, auth.user.organization_id, &query).await {
        Ok(page) => (StatusCode::OK, Json(page)).into_response(),
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(post,path="/api/v1/purchasing/suppliers",tag="purchasing",summary="新增供應商",
    description="建立啟用供應商；代碼在組織內唯一，重複回 409。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(MANAGE))),request_body=CreateSupplier,
    responses((status=201,description="已建立供應商",body=Supplier),(status=401,description="未認證",body=lt_core::ErrorEnvelope),
      (status=403,description="缺 purchasing:manage",body=lt_core::ErrorEnvelope),(status=409,description="供應商代碼重複",body=lt_core::ErrorEnvelope),
      (status=422,description="欄位或 JSON 驗證失敗",body=lt_core::ErrorEnvelope)))]
pub async fn create_supplier(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    payload: Result<Json<CreateSupplier>, JsonRejection>,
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
    match repository::create_supplier_in_tx(&mut tx, auth.user.organization_id, &input).await {
        Ok(supplier) => {
            let event = crate::audit::event(
                &auth,
                "purchasing.supplier.created",
                "supplier",
                supplier.id,
                None,
                Some(crate::audit::snapshot(&supplier)),
                &headers,
            );
            if let Err(response) = commit_audited(&state, tx, &event).await {
                return response;
            }
            (StatusCode::CREATED, Json(supplier)).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(get,path="/api/v1/purchasing/suppliers/{id}",tag="purchasing",summary="供應商詳情",
    description="按組織與 UUID 讀取供應商；停用供應商與其歷史仍可查。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(READ))),params(("id"=Uuid,Path,description="供應商 UUID")),
    responses((status=200,description="供應商",body=Supplier),(status=400,description="id 格式錯誤",body=lt_core::ErrorEnvelope),
      (status=401,description="未認證",body=lt_core::ErrorEnvelope),(status=403,description="缺 purchasing:read",body=lt_core::ErrorEnvelope),
      (status=404,description="找不到供應商",body=lt_core::ErrorEnvelope)))]
pub async fn get_supplier(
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
    match repository::get_supplier(pool, auth.user.organization_id, id).await {
        Ok(supplier) => (StatusCode::OK, Json(supplier)).into_response(),
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(put,path="/api/v1/purchasing/suppliers/{id}",tag="purchasing",summary="編輯或停用供應商",
    description="更新聯絡資料與付款條件，或以 is_active=false 軟刪除停用；供應商代碼不可改。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(MANAGE))),params(("id"=Uuid,Path,description="供應商 UUID")),request_body=UpdateSupplier,
    responses((status=200,description="已更新供應商",body=Supplier),(status=400,description="id 格式錯誤",body=lt_core::ErrorEnvelope),
      (status=401,description="未認證",body=lt_core::ErrorEnvelope),(status=403,description="缺 purchasing:manage",body=lt_core::ErrorEnvelope),
      (status=404,description="找不到供應商",body=lt_core::ErrorEnvelope),(status=422,description="欄位驗證失敗",body=lt_core::ErrorEnvelope)))]
pub async fn update_supplier(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
    headers: HeaderMap,
    payload: Result<Json<UpdateSupplier>, JsonRejection>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let id = match uuid(&id) {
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
    let before =
        match repository::get_supplier_in_tx(&mut tx, auth.user.organization_id, id, true).await {
            Ok(supplier) => supplier,
            Err(error) => return crate::error::render(error),
        };
    match repository::update_supplier_in_tx(&mut tx, auth.user.organization_id, id, &input).await {
        Ok(supplier) => {
            let event = crate::audit::event(
                &auth,
                "purchasing.supplier.updated",
                "supplier",
                id,
                Some(crate::audit::snapshot(&before)),
                Some(crate::audit::snapshot(&supplier)),
                &headers,
            );
            if let Err(response) = commit_audited(&state, tx, &event).await {
                return response;
            }
            (StatusCode::OK, Json(supplier)).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(delete,path="/api/v1/purchasing/suppliers/{id}",tag="purchasing",summary="物理刪除未使用供應商；有入貨單只可停用",
    description="僅從未有入貨單的供應商可物理刪除；API 與 DB 受控函式均拒絕刪除已有採購歷史的供應商。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(MANAGE))),params(("id"=Uuid,Path,description="供應商 UUID")),
    responses((status=204,description="已刪除未使用供應商"),(status=400,description="id 格式錯誤",body=lt_core::ErrorEnvelope),
      (status=401,description="未認證",body=lt_core::ErrorEnvelope),(status=403,description="缺 purchasing:manage",body=lt_core::ErrorEnvelope),
      (status=404,description="找不到供應商",body=lt_core::ErrorEnvelope),(status=409,description="已有入貨單，只准軟刪除",body=lt_core::ErrorEnvelope)))]
pub async fn delete_supplier(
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
        match repository::get_supplier_in_tx(&mut tx, auth.user.organization_id, id, true).await {
            Ok(supplier) => supplier,
            Err(error) => return crate::error::render(error),
        };
    match repository::delete_supplier_in_tx(&mut tx, auth.user.organization_id, id).await {
        Ok(()) => {
            let event = crate::audit::event(
                &auth,
                "purchasing.supplier.deleted",
                "supplier",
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

#[utoipa::path(get,path="/api/v1/purchasing/purchase-orders",tag="purchasing",summary="入貨單關鍵字／供應商／狀態篩選與分頁",
    description="每單回傳精確總成本、關聯 Stock Ledger UUID 與 Journal Entry UUID，供前端點擊追溯對帳。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(READ))),params(PurchaseOrderQuery),
    responses((status=200,description="入貨單分頁",body=Page<PurchaseOrder>),(status=400,description="query 格式錯誤",body=lt_core::ErrorEnvelope),
      (status=401,description="未認證",body=lt_core::ErrorEnvelope),(status=403,description="缺 purchasing:read",body=lt_core::ErrorEnvelope),
      (status=422,description="篩選值無效",body=lt_core::ErrorEnvelope)))]
pub async fn list_purchase_orders(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    EnvelopeQuery(query): EnvelopeQuery<PurchaseOrderQuery>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    match repository::list_purchase_orders(
        pool,
        auth.user.organization_id,
        &query,
        auth.allowed_warehouse_ids(),
    )
    .await
    {
        Ok(page) => (StatusCode::OK, Json(page)).into_response(),
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(post,path="/api/v1/purchasing/purchase-orders",tag="purchasing",summary="多商品入貨單原子收貨",
    description="單一 PostgreSQL transaction 先 M04 建 FIFO 層與 +qty 流水，再 M05 過帳 Debit 1201／Credit 2001（供應商往來）或 1002，最後寫 purchase.received outbox。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(RECEIVE))),request_body=ReceivePurchaseInput,
    responses((status=201,description="received 入貨單；同 key 重放回原單",body=PurchaseOrder),(status=401,description="未認證",body=lt_core::ErrorEnvelope),
      (status=403,description="缺 purchasing:receive 或倉庫 Scope",body=lt_core::ErrorEnvelope),(status=409,description="冪等鍵衝突",body=lt_core::ErrorEnvelope),
      (status=422,description="商品、供應商、定點金額或 JSON 驗證失敗",body=lt_core::ErrorEnvelope)))]
pub async fn receive_purchase(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    payload: Result<Json<ReceivePurchaseInput>, JsonRejection>,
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
    if let Err(response) = warehouse_scope(&auth, input.warehouse_id) {
        return response;
    }
    let tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(error) => return database(error),
    };
    match repository::receive_in_tx(tx, auth.user.organization_id, auth.user.id, &key, &input).await
    {
        Ok((mut tx, order)) => {
            let event = crate::audit::event(
                &auth,
                "purchase.received",
                "purchase_order",
                order.id,
                None,
                Some(crate::audit::snapshot(&order)),
                &headers,
            );
            if let Err(response) =
                crate::audit::record_in_transaction(&state, &mut tx, &event).await
            {
                return response;
            }
            if let Err(error) = tx.commit().await {
                return database(error);
            }
            (StatusCode::CREATED, Json(order)).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(get,path="/api/v1/purchasing/purchase-orders/{id}",tag="purchasing",summary="入貨單詳情與雙帳本追溯",
    description="讀取入貨行、累計退貨數量、精確總成本、Stock Ledger UUID 與 Journal Entry UUID。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(READ))),params(("id"=Uuid,Path,description="入貨單 UUID")),
    responses((status=200,description="入貨單",body=PurchaseOrder),(status=400,description="id 格式錯誤",body=lt_core::ErrorEnvelope),
      (status=401,description="未認證",body=lt_core::ErrorEnvelope),(status=403,description="缺 purchasing:read 或倉庫 Scope",body=lt_core::ErrorEnvelope),
      (status=404,description="找不到入貨單",body=lt_core::ErrorEnvelope)))]
pub async fn get_purchase_order(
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
    match repository::get_purchase_order(pool, auth.user.organization_id, id).await {
        Ok(order) => {
            if let Err(response) = warehouse_scope(&auth, order.warehouse_id) {
                return response;
            }
            (StatusCode::OK, Json(order)).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(post,path="/api/v1/purchasing/purchase-orders/{id}/returns",tag="purchasing",summary="入貨退貨原子扣原 FIFO 層與沖回分錄",
    description="防累計超退；單一 transaction 寫 -qty 流水、扣原 PO FIFO 層、Debit 2001（保留供應商）或 1002／Credit 1201，最後寫 purchase.returned outbox。",
    security(("bearerAuth"=[])),extensions(("permission"=json!(RETURN))),params(("id"=Uuid,Path,description="原入貨單 UUID")),request_body=ReturnPurchaseInput,
    responses((status=201,description="已完成退貨單；同 key 回原結果",body=PurchaseReturn),(status=400,description="id 格式錯誤",body=lt_core::ErrorEnvelope),
      (status=401,description="未認證",body=lt_core::ErrorEnvelope),(status=403,description="缺 purchasing:return 或倉庫 Scope",body=lt_core::ErrorEnvelope),
      (status=404,description="找不到入貨單",body=lt_core::ErrorEnvelope),(status=409,description="超退、庫存、狀態或冪等衝突",body=lt_core::ErrorEnvelope),
      (status=422,description="退貨數量或 JSON 驗證失敗",body=lt_core::ErrorEnvelope)))]
pub async fn return_purchase(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
    headers: HeaderMap,
    payload: Result<Json<ReturnPurchaseInput>, JsonRejection>,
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
    let before =
        match repository::get_purchase_order_for_update(&mut tx, auth.user.organization_id, id)
            .await
        {
            Ok(order) => order,
            Err(error) => return crate::error::render(error),
        };
    if let Err(response) = warehouse_scope(&auth, before.warehouse_id) {
        return response;
    }
    match repository::return_purchase_in_tx(
        tx,
        auth.user.organization_id,
        auth.user.id,
        id,
        &key,
        &input,
    )
    .await
    {
        Ok((mut tx, returned)) => {
            let event = crate::audit::event(
                &auth,
                "purchase.returned",
                "purchase_return",
                returned.id,
                Some(crate::audit::snapshot(&before)),
                Some(crate::audit::snapshot(&returned)),
                &headers,
            );
            if let Err(response) =
                crate::audit::record_in_transaction(&state, &mut tx, &event).await
            {
                return response;
            }
            if let Err(error) = tx.commit().await {
                return database(error);
            }
            (StatusCode::CREATED, Json(returned)).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}
