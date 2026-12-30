//! M05 會計 API；中央 RBAC 之外，`AccountingPostScope` 是 M07 Scoped Token 可掛載的真檢查點。

use axum::extract::rejection::JsonRejection;
use axum::extract::{Extension, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use lt_accounting::models::*;
use lt_accounting::repository;
use lt_core::{ApiError, ErrorCode};
use lt_identity::AuthContext;
use serde::de::DeserializeOwned;
use uuid::Uuid;

use crate::state::AppState;

const ACCOUNTING_READ: &str = "accounting:read";
const ACCOUNTING_POST: &str = "accounting:post";
const ACCOUNTING_MANAGE: &str = "accounting:manage";

/// M07 的 Scoped Plugin Token 可對此 trait 提供實作；CE 直接使用真 RBAC 權限碼。
pub trait AccountingPostScope {
    fn has_accounting_post_scope(&self) -> bool;
}

impl AccountingPostScope for AuthContext {
    fn has_accounting_post_scope(&self) -> bool {
        self.can(ACCOUNTING_POST)
    }
}

fn require_post_scope(credential: &impl AccountingPostScope) -> Result<(), Response> {
    if credential.has_accounting_post_scope() {
        Ok(())
    } else {
        Err(crate::error::render(ApiError::new(
            ErrorCode::AuthScopeDenied,
            "缺少 accounting:post Scope，未產生資料變更",
        )))
    }
}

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

fn uuid(value: &str, field: &str) -> Result<Uuid, Response> {
    crate::routes::uuid_path(value, field)
}

fn idempotency_key(headers: &HeaderMap) -> Result<String, Response> {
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

#[utoipa::path(
    get, path = "/api/v1/accounting/accounts", tag = "accounting", summary = "會計科目表",
    description = "新裝由 setup 同事務 seed；舊組織首次讀取時冪等補齊十個內建科目。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(ACCOUNTING_READ))),
    params(AccountQuery),
    responses(
        (status = 200, description = "五大類科目分頁", body = Page<Account>),
        (status = 400, description = "查詢參數錯誤", body = lt_core::ErrorEnvelope),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
        (status = 403, description = "缺 accounting:read", body = lt_core::ErrorEnvelope)
    )
)]
pub async fn list_accounts(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    crate::routes::EnvelopeQuery(query): crate::routes::EnvelopeQuery<AccountQuery>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    match repository::list_accounts_filtered(pool, auth.user.organization_id, &query).await {
        Ok(accounts) => (StatusCode::OK, Json(accounts)).into_response(),
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(
    post, path = "/api/v1/accounting/accounts", tag = "accounting", summary = "新增自訂會計子科目",
    description = "code 在組織內唯一；account_type 只允許五大類。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(ACCOUNTING_MANAGE))),
    request_body = CreateAccount,
    responses(
        (status = 201, description = "自訂科目", body = Account),
        (status = 400, description = "查詢參數錯誤", body = lt_core::ErrorEnvelope),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
        (status = 403, description = "缺 accounting:manage", body = lt_core::ErrorEnvelope),
        (status = 409, description = "科目 code 重複", body = lt_core::ErrorEnvelope),
        (status = 422, description = "科目欄位錯誤", body = lt_core::ErrorEnvelope)
    )
)]
pub async fn create_account(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    payload: Result<Json<CreateAccount>, JsonRejection>,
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
    match repository::create_account_in_tx(&mut tx, auth.user.organization_id, &input).await {
        Ok(account) => {
            let event = crate::audit::event(
                &auth,
                "accounting.account.created",
                "account",
                account.id,
                None,
                Some(crate::audit::snapshot(&account)),
                &headers,
            );
            if let Err(response) = commit_audited(&state, tx, &event).await {
                return response;
            }
            (StatusCode::CREATED, Json(account)).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(
    put, path = "/api/v1/accounting/accounts/{id}", tag = "accounting", summary = "停用或重新啟用會計科目",
    description = "系統或已過帳科目只可改變 is_active；歷史分錄不受影響。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(ACCOUNTING_MANAGE))),
    params(("id" = Uuid, Path, description = "科目 UUID")), request_body = UpdateAccount,
    responses(
        (status = 200, description = "最新科目", body = Account),
        (status = 400, description = "id 不是 UUID", body = lt_core::ErrorEnvelope),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
        (status = 403, description = "缺 accounting:manage", body = lt_core::ErrorEnvelope),
        (status = 404, description = "科目不存在", body = lt_core::ErrorEnvelope),
        (status = 422, description = "請求內容錯誤", body = lt_core::ErrorEnvelope)
    )
)]
pub async fn update_account(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
    headers: HeaderMap,
    payload: Result<Json<UpdateAccount>, JsonRejection>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let id = match uuid(&id, "id") {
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
        match repository::get_account_for_update(&mut tx, auth.user.organization_id, id).await {
            Ok(account) => account,
            Err(error) => return crate::error::render(error),
        };
    match repository::update_account_in_tx(&mut tx, auth.user.organization_id, id, &input).await {
        Ok(account) => {
            let event = crate::audit::event(
                &auth,
                "accounting.account.updated",
                "account",
                id,
                Some(crate::audit::snapshot(&before)),
                Some(crate::audit::snapshot(&account)),
                &headers,
            );
            if let Err(response) = commit_audited(&state, tx, &event).await {
                return response;
            }
            (StatusCode::OK, Json(account)).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(
    delete, path = "/api/v1/accounting/accounts/{id}", tag = "accounting", summary = "刪除未使用自訂科目",
    description = "系統或已過帳科目一律 409，只可停用；DB trigger 亦防止繞過 API 刪除。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(ACCOUNTING_MANAGE))),
    params(("id" = Uuid, Path, description = "科目 UUID")),
    responses(
        (status = 204, description = "未使用自訂科目已刪除"),
        (status = 400, description = "id 不是 UUID", body = lt_core::ErrorEnvelope),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
        (status = 403, description = "缺 accounting:manage", body = lt_core::ErrorEnvelope),
        (status = 404, description = "科目不存在", body = lt_core::ErrorEnvelope),
        (status = 409, description = "系統或已過帳科目不可刪除", body = lt_core::ErrorEnvelope)
    )
)]
pub async fn delete_account(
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
    let before =
        match repository::get_account_for_update(&mut tx, auth.user.organization_id, id).await {
            Ok(account) => account,
            Err(error) => return crate::error::render(error),
        };
    match repository::delete_account_in_tx(&mut tx, auth.user.organization_id, id).await {
        Ok(()) => {
            let event = crate::audit::event(
                &auth,
                "accounting.account.deleted",
                "account",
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
    get, path = "/api/v1/accounting/journals", tag = "accounting", summary = "不可變複式分錄列表",
    description = "按日期區間與往來對象篩選；page／per_page 有界且 checked offset。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(ACCOUNTING_READ))),
    params(JournalQuery),
    responses(
        (status = 200, description = "分錄分頁", body = Page<JournalEntry>),
        (status = 400, description = "查詢參數錯誤", body = lt_core::ErrorEnvelope),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
        (status = 403, description = "缺 accounting:read", body = lt_core::ErrorEnvelope),
        (status = 422, description = "篩選條件錯誤", body = lt_core::ErrorEnvelope)
    )
)]
pub async fn list_journals(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    crate::routes::EnvelopeQuery(query): crate::routes::EnvelopeQuery<JournalQuery>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    match repository::list_journals(pool, auth.user.organization_id, &query).await {
        Ok(page) => (StatusCode::OK, Json(page)).into_response(),
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(
    post, path = "/api/v1/accounting/journals", tag = "accounting", summary = "版本化複式分錄過帳（手動／內部模組／插件）",
    description = "強制 Idempotency-Key、四位定點小數、借貸平衡與 AR/AP party；同一交易寫分錄、餘額及 Outbox。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(ACCOUNTING_POST))),
    params(("Idempotency-Key" = String, Header, description = "組織內唯一冪等鍵")),
    request_body = PostJournalInput,
    responses(
        (status = 201, description = "已過帳或同 payload 冪等重放", body = JournalEntry),
        (status = 400, description = "標頭格式錯誤", body = lt_core::ErrorEnvelope),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
        (status = 403, description = "缺 accounting:post Scope", body = lt_core::ErrorEnvelope),
        (status = 409, description = "同 key 不同 payload", body = lt_core::ErrorEnvelope),
        (status = 422, description = "借貸、金額、行數或往來對象錯誤", body = lt_core::ErrorEnvelope)
    )
)]
pub async fn post_journal(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    payload: Result<Json<PostJournalInput>, JsonRejection>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    if let Err(response) = require_post_scope(&auth) {
        return response;
    }
    let key = match idempotency_key(&headers) {
        Ok(key) => key,
        Err(response) => return response,
    };
    let input = match parse(payload) {
        Ok(input) => input,
        Err(response) => return response,
    };
    let request = input.into_request(auth.user.organization_id, auth.user.id, key);
    match repository::post_journal(pool, request).await {
        Ok(journal) => (StatusCode::CREATED, Json(journal)).into_response(),
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(
    get, path = "/api/v1/accounting/journals/{id}", tag = "accounting", summary = "分錄詳情與審計關聯",
    description = "回傳原分錄全部明細；reversal_of_entry_id 可追溯紅沖來源。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(ACCOUNTING_READ))),
    params(("id" = Uuid, Path, description = "分錄 UUID")),
    responses(
        (status = 200, description = "分錄詳情", body = JournalEntry),
        (status = 400, description = "id 不是 UUID", body = lt_core::ErrorEnvelope),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
        (status = 403, description = "缺 accounting:read", body = lt_core::ErrorEnvelope),
        (status = 404, description = "分錄不存在", body = lt_core::ErrorEnvelope)
    )
)]
pub async fn get_journal(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let id = match uuid(&id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    match repository::get_journal(pool, auth.user.organization_id, id).await {
        Ok(journal) => (StatusCode::OK, Json(journal)).into_response(),
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(
    post, path = "/api/v1/accounting/journals/{id}/reverse", tag = "accounting", summary = "紅沖反分錄",
    description = "原借貸方向互換、金額與 party 不變；同一原分錄只允許一次紅沖。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(ACCOUNTING_POST))),
    params(("id" = Uuid, Path, description = "原分錄 UUID"), ("Idempotency-Key" = String, Header, description = "紅沖冪等鍵")),
    responses(
        (status = 201, description = "紅沖分錄", body = JournalEntry),
        (status = 400, description = "id 不是 UUID", body = lt_core::ErrorEnvelope),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
        (status = 403, description = "缺 accounting:post", body = lt_core::ErrorEnvelope),
        (status = 404, description = "原分錄不存在", body = lt_core::ErrorEnvelope),
        (status = 409, description = "原分錄已紅沖或 key 衝突", body = lt_core::ErrorEnvelope),
        (status = 422, description = "缺 Idempotency-Key", body = lt_core::ErrorEnvelope)
    )
)]
pub async fn reverse_journal(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    if let Err(response) = require_post_scope(&auth) {
        return response;
    }
    let id = match uuid(&id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let key = match idempotency_key(&headers) {
        Ok(key) => key,
        Err(response) => return response,
    };
    match repository::reverse_journal(pool, auth.user.organization_id, auth.user.id, id, key).await
    {
        Ok(journal) => (StatusCode::CREATED, Json(journal)).into_response(),
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(
    get, path = "/api/v1/accounting/accounts/{id}/ledger", tag = "accounting", summary = "科目明細帳",
    description = "支援日期區間、party_type／party_id 精確篩選及有界分頁。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(ACCOUNTING_READ))),
    params(("id" = Uuid, Path, description = "科目 UUID"), AccountLedgerQuery),
    responses(
        (status = 200, description = "科目明細分頁", body = Page<AccountLedgerLine>),
        (status = 400, description = "path／query 格式錯誤", body = lt_core::ErrorEnvelope),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
        (status = 403, description = "缺 accounting:read", body = lt_core::ErrorEnvelope),
        (status = 404, description = "科目不存在", body = lt_core::ErrorEnvelope),
        (status = 422, description = "篩選條件錯誤", body = lt_core::ErrorEnvelope)
    )
)]
pub async fn account_ledger(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
    crate::routes::EnvelopeQuery(query): crate::routes::EnvelopeQuery<AccountLedgerQuery>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let id = match uuid(&id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    match repository::list_account_ledger(pool, auth.user.organization_id, id, &query).await {
        Ok(page) => (StatusCode::OK, Json(page)).into_response(),
        Err(error) => crate::error::render(error),
    }
}

#[utoipa::path(
    get, path = "/api/v1/accounting/trial-balance", tag = "accounting", summary = "試算表與 AR/AP Sub-ledger",
    description = "period_* 為日期區間發生額；closing_balance 為截至 end_date 累計。party 參數以完整分錄過濾 items/totals，故總借貸仍平衡；Sub-ledger 由科目 requires_party_type 驅動。", 
    security(("bearerAuth" = [])), extensions(("permission" = json!(ACCOUNTING_READ))),
    params(TrialBalanceQuery),
    responses(
        (status = 200, description = "試算表", body = TrialBalance),
        (status = 400, description = "查詢參數錯誤", body = lt_core::ErrorEnvelope),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
        (status = 403, description = "缺 accounting:read", body = lt_core::ErrorEnvelope),
        (status = 422, description = "篩選條件錯誤", body = lt_core::ErrorEnvelope)
    )
)]
pub async fn trial_balance(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    crate::routes::EnvelopeQuery(query): crate::routes::EnvelopeQuery<TrialBalanceQuery>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    match repository::trial_balance(pool, auth.user.organization_id, &query).await {
        Ok(report) => (StatusCode::OK, Json(report)).into_response(),
        Err(error) => crate::error::render(error),
    }
}
