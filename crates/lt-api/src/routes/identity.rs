//! M02 四大主檔 CRUD 與集中權限碼 metadata。

use axum::extract::rejection::JsonRejection;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use lt_core::{ApiError, ErrorCode};
use lt_identity::error::IdentityError;
use lt_identity::models::*;
use lt_identity::AuthContext;
use lt_identity::{permissions, repository};
use serde::de::DeserializeOwned;
use uuid::Uuid;

use crate::state::AppState;

const MANAGE: &str = "identity:manage";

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

fn error(error: IdentityError) -> Response {
    let (code, message) = match error {
        IdentityError::Unauthorized => (ErrorCode::Unauthorized, "認證失敗或帳號已停用".into()),
        IdentityError::Forbidden => (
            ErrorCode::AuthScopeDenied,
            "系統保護資料不可修改或刪除".into(),
        ),
        IdentityError::PermissionEscalation(codes) => (
            ErrorCode::AuthScopeDenied,
            format!("不可授出你未持有的權限碼：{codes}"),
        ),
        IdentityError::SystemRoleAssignment => (
            ErrorCode::AuthScopeDenied,
            "系統角色只能由 Super Admin 指派".into(),
        ),
        IdentityError::NotFound => (ErrorCode::NotFound, "找不到指定資料".into()),
        IdentityError::Conflict(message) => (ErrorCode::Conflict, message),
        IdentityError::Validation(message) => (ErrorCode::ValidationError, message),
        IdentityError::Token(message) => (ErrorCode::Unauthorized, message),
        IdentityError::Database(error) => {
            tracing::error!(%error, "identity 資料庫操作失敗");
            (ErrorCode::InternalError, "資料庫操作失敗".into())
        }
        IdentityError::Authentication(message) => (ErrorCode::InternalError, message),
    };
    crate::error::render(ApiError::new(code, message))
}

async fn commit_audited(
    state: &AppState,
    mut tx: sqlx::Transaction<'_, sqlx::Postgres>,
    event: &lt_enterprise::audit::AuditEvent,
) -> Result<(), Response> {
    crate::audit::record_in_transaction(state, &mut tx, event).await?;
    tx.commit().await.map_err(|error| self::error(error.into()))
}

fn ensure_requested_scopes(
    auth: &AuthContext,
    store_ids: &[Uuid],
    warehouse_ids: &[Uuid],
) -> Result<(), IdentityError> {
    for id in store_ids {
        auth.ensure_store_in_scope(*id)?;
    }
    for id in warehouse_ids {
        auth.ensure_warehouse_in_scope(*id)?;
    }
    Ok(())
}

/// 中央 registry 已檢查權限；門店建立冇額外 store scope，但必須通過 caller primary-org 守衛。
async fn no_scope_restriction<T>(
    pool: &sqlx::PgPool,
    auth: &AuthContext,
    _input: &T,
) -> Result<(), IdentityError> {
    ensure_caller_primary_organization(pool, auth).await
}

/// 角色刪除除權限外，亦必須通過 caller 同 org 守衛。
async fn role_delete_scope(
    pool: &sqlx::PgPool,
    auth: &AuthContext,
    id: Uuid,
) -> Result<(), IdentityError> {
    ensure_role_organization(pool, auth, id).await
}

async fn ensure_caller_primary_organization(
    pool: &sqlx::PgPool,
    auth: &AuthContext,
) -> Result<(), IdentityError> {
    let organization_id = repository::single_organization(pool).await?;
    if organization_id != auth.user.organization_id {
        return Err(IdentityError::Forbidden);
    }
    Ok(())
}

async fn ensure_role_organization(
    pool: &sqlx::PgPool,
    auth: &AuthContext,
    id: Uuid,
) -> Result<(), IdentityError> {
    let organization_id: Option<Uuid> =
        sqlx::query_scalar("select organization_id from roles where id = $1")
            .bind(id)
            .fetch_optional(pool)
            .await?;
    match organization_id {
        None => Err(IdentityError::NotFound),
        Some(organization_id) if organization_id != auth.user.organization_id => {
            Err(IdentityError::Forbidden)
        }
        Some(_) => Ok(()),
    }
}

fn ensure_role_permissions_granted(
    auth: &AuthContext,
    permission_codes: &[String],
) -> Result<(), IdentityError> {
    if auth.is_super_admin {
        return Ok(());
    }
    let mut ungranted = permission_codes
        .iter()
        .filter(|code| !auth.permissions.contains(*code))
        .cloned()
        .collect::<Vec<_>>();
    ungranted.sort_unstable();
    ungranted.dedup();
    if ungranted.is_empty() {
        Ok(())
    } else {
        Err(IdentityError::PermissionEscalation(ungranted.join(", ")))
    }
}

async fn role_create_grant_guard(
    pool: &sqlx::PgPool,
    auth: &AuthContext,
    input: &CreateRole,
) -> Result<(), IdentityError> {
    ensure_caller_primary_organization(pool, auth).await?;
    ensure_role_permissions_granted(auth, &input.permissions)
}

async fn ensure_assigned_role_in_caller_permissions(
    pool: &sqlx::PgPool,
    auth: &AuthContext,
    role_id: Uuid,
) -> Result<(), IdentityError> {
    if auth.is_super_admin {
        return Ok(());
    }
    let Some((is_system, permission_codes)) =
        repository::role_assignment_metadata(pool, role_id).await?
    else {
        return Err(IdentityError::Validation("角色不存在或已停用".into()));
    };
    if is_system {
        return Err(IdentityError::SystemRoleAssignment);
    }
    // 明示規則：非系統零權限角色只會降權，可以指派；系統角色絕不靠空集通過。
    if permission_codes.is_empty() {
        return Ok(());
    }
    ensure_role_permissions_granted(auth, &permission_codes)
}

async fn employee_create_scope(
    pool: &sqlx::PgPool,
    auth: &AuthContext,
    input: &CreateEmployee,
) -> Result<(), IdentityError> {
    ensure_assigned_role_in_caller_permissions(pool, auth, input.role_id).await?;
    let organization_id = repository::single_organization(pool).await?;
    if organization_id != auth.user.organization_id {
        return Err(IdentityError::Forbidden);
    }
    repository::ensure_employee_assignment_organization(
        pool,
        organization_id,
        input.role_id,
        &input.store_ids,
        &input.warehouse_ids,
    )
    .await?;
    ensure_requested_scopes(auth, &input.store_ids, &input.warehouse_ids)
}

async fn employee_update_scope(
    pool: &sqlx::PgPool,
    auth: &AuthContext,
    id: Uuid,
    input: &UpdateEmployee,
) -> Result<(), IdentityError> {
    repository::ensure_employee_in_scope(pool, auth, id).await?;
    ensure_assigned_role_in_caller_permissions(pool, auth, input.role_id).await?;
    repository::ensure_employee_assignment_organization(
        pool,
        auth.user.organization_id,
        input.role_id,
        &input.store_ids,
        &input.warehouse_ids,
    )
    .await?;
    ensure_requested_scopes(auth, &input.store_ids, &input.warehouse_ids)
}

async fn employee_delete_scope(
    pool: &sqlx::PgPool,
    auth: &AuthContext,
    id: Uuid,
) -> Result<(), IdentityError> {
    repository::ensure_employee_in_scope(pool, auth, id).await
}

async fn ensure_store_route_scope(
    pool: &sqlx::PgPool,
    auth: &AuthContext,
    id: Uuid,
) -> Result<(), IdentityError> {
    let organization_id: Option<Uuid> =
        sqlx::query_scalar("select organization_id from stores where id = $1")
            .bind(id)
            .fetch_optional(pool)
            .await?;
    match organization_id {
        None => return Err(IdentityError::NotFound),
        Some(organization_id) if organization_id != auth.user.organization_id => {
            return Err(IdentityError::Forbidden);
        }
        Some(_) => {}
    }
    auth.ensure_store_in_scope(id)
}

async fn ensure_warehouse_route_scope(
    pool: &sqlx::PgPool,
    auth: &AuthContext,
    id: Uuid,
) -> Result<(), IdentityError> {
    let organization_id: Option<Uuid> = sqlx::query_scalar(
        "select s.organization_id from warehouses w join stores s on s.id = w.store_id where w.id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    match organization_id {
        None => return Err(IdentityError::NotFound),
        Some(organization_id) if organization_id != auth.user.organization_id => {
            return Err(IdentityError::Forbidden);
        }
        Some(_) => {}
    }
    auth.ensure_warehouse_in_scope(id)
}

async fn store_update_scope(
    pool: &sqlx::PgPool,
    auth: &AuthContext,
    id: Uuid,
    input: &UpdateStore,
) -> Result<(), IdentityError> {
    ensure_store_route_scope(pool, auth, id).await?;
    if let Some(warehouse_id) = input.default_pos_warehouse_id {
        ensure_warehouse_route_scope(pool, auth, warehouse_id).await?;
    }
    Ok(())
}

async fn store_delete_scope(
    pool: &sqlx::PgPool,
    auth: &AuthContext,
    id: Uuid,
) -> Result<(), IdentityError> {
    ensure_store_route_scope(pool, auth, id).await
}

async fn warehouse_create_scope(
    pool: &sqlx::PgPool,
    auth: &AuthContext,
    input: &CreateWarehouse,
) -> Result<(), IdentityError> {
    ensure_caller_primary_organization(pool, auth).await?;
    ensure_store_route_scope(pool, auth, input.store_id).await
}

async fn warehouse_update_scope(
    pool: &sqlx::PgPool,
    auth: &AuthContext,
    id: Uuid,
    input: &UpdateWarehouse,
) -> Result<(), IdentityError> {
    ensure_warehouse_route_scope(pool, auth, id).await?;
    ensure_store_route_scope(pool, auth, input.store_id).await
}

async fn warehouse_delete_scope(
    pool: &sqlx::PgPool,
    auth: &AuthContext,
    id: Uuid,
) -> Result<(), IdentityError> {
    ensure_warehouse_route_scope(pool, auth, id).await
}

macro_rules! list_api {
    ($name:ident, $path:literal, $summary:literal, $model:ty, $repository:ident) => {
        #[utoipa::path(
            get, path = $path, tag = "identity", summary = $summary,
            description = "需要 identity:manage；支援 q 關鍵字、status 狀態與 page/page_size 分頁。",
            security(("bearerAuth" = [])), extensions(("permission" = json!(MANAGE))),
            params(ListQuery),
            responses(
                (status = 200, description = "分頁列表", body = Page<$model>),
                (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
                (status = 403, description = "缺少 identity:manage", body = lt_core::ErrorEnvelope),
                (status = 422, description = "status 不是 active、inactive 或 all", body = lt_core::ErrorEnvelope)
            )
        )]
        pub async fn $name(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Query(query): Query<ListQuery>) -> Response {
            let pool = match pool(&state) { Ok(pool) => pool, Err(response) => return response };
            if let Err(message) = query.validate() { return self::error(IdentityError::Validation(message)) }
            match repository::$repository(pool, &query, &auth).await {
                Ok(page) => (StatusCode::OK, Json(page)).into_response(),
                Err(error) => self::error(error),
            }
        }
    };
}

list_api!(
    list_employees,
    "/api/v1/identity/employees",
    "員工帳號分頁列表",
    Employee,
    list_employees
);
list_api!(
    list_roles,
    "/api/v1/identity/roles",
    "角色 RBAC 分頁列表",
    Role,
    list_roles
);
list_api!(
    list_stores,
    "/api/v1/identity/stores",
    "門店主檔分頁列表",
    Store,
    list_stores
);
list_api!(
    list_warehouses,
    "/api/v1/identity/warehouses",
    "倉庫主檔分頁列表",
    Warehouse,
    list_warehouses
);

/// 六大業務模組權限碼矩陣，前端勾選 UI 的唯一資料來源。
#[utoipa::path(
    get, path = "/api/v1/identity/permissions", tag = "identity",
    summary = "讀取六大模組權限碼矩陣",
    description = "需要 identity:manage；回傳集中定義的權限碼、中文標籤與模組群組。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(MANAGE))),
    responses(
        (status = 200, description = "六組權限碼", body = Vec<permissions::PermissionGroup>),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
        (status = 403, description = "缺少 identity:manage", body = lt_core::ErrorEnvelope)
    )
)]
pub async fn permission_catalog() -> Response {
    (StatusCode::OK, Json(permissions::catalog())).into_response()
}

macro_rules! create_api {
    ($name:ident, $path:literal, $summary:literal, $input:ty, $model:ty, $repository:ident, $guard:ident, $action:literal, $entity:literal) => {
        #[utoipa::path(
            post, path = $path, tag = "identity", summary = $summary,
            description = "需要 identity:manage；成功建立主檔並即時供所有模組共用。",
            security(("bearerAuth" = [])), extensions(("permission" = json!(MANAGE))),
            request_body = $input,
            responses(
                (status = 201, description = "建立成功", body = $model),
                (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
                (status = 403, description = "缺少 identity:manage", body = lt_core::ErrorEnvelope),
                (status = 409, description = "唯一鍵衝突", body = lt_core::ErrorEnvelope),
                (status = 422, description = "欄位或權限碼驗證失敗", body = lt_core::ErrorEnvelope)
            )
        )]
        pub async fn $name(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, headers: HeaderMap, payload: Result<Json<$input>, JsonRejection>) -> Response {
            let pool = match pool(&state) { Ok(pool) => pool, Err(response) => return response };
            let input = match parse(payload) { Ok(input) => input, Err(response) => return response };
            if let Err(error) = $guard(pool, &auth, &input).await { return self::error(error) }
            let mut tx = match pool.begin().await { Ok(tx) => tx, Err(error) => return self::error(error.into()) };
            match repository::$repository(&mut tx, &input, auth.user.organization_id).await {
                Ok(model) => {
                    let event = crate::audit::event(&auth, $action, $entity, model.id, None, Some(crate::audit::snapshot(&model)), &headers);
                    if let Err(response) = commit_audited(&state, tx, &event).await { return response }
                    (StatusCode::CREATED, Json(model)).into_response()
                }
                Err(error) => self::error(error),
            }
        }
    };
}

create_api!(
    create_employee,
    "/api/v1/identity/employees",
    "新增員工與門店／倉庫 Scope",
    CreateEmployee,
    Employee,
    create_employee,
    employee_create_scope,
    "identity.employee.created",
    "employee"
);
create_api!(
    create_role,
    "/api/v1/identity/roles",
    "新增角色 RBAC 權限矩陣",
    CreateRole,
    Role,
    create_role,
    role_create_grant_guard,
    "identity.role.created",
    "role"
);
create_api!(
    create_store,
    "/api/v1/identity/stores",
    "新增門店主檔",
    CreateStore,
    Store,
    create_store,
    no_scope_restriction,
    "identity.store.created",
    "store"
);
create_api!(
    create_warehouse,
    "/api/v1/identity/warehouses",
    "新增倉庫與負庫存政策",
    CreateWarehouse,
    Warehouse,
    create_warehouse,
    warehouse_create_scope,
    "identity.warehouse.created",
    "warehouse"
);

macro_rules! update_api {
    ($name:ident, $path:literal, $summary:literal, $input:ty, $model:ty, $repository:ident, $before:ident, $guard:ident, $action:literal, $entity:literal) => {
        #[utoipa::path(
            put, path = $path, tag = "identity", summary = $summary,
            description = "需要 identity:manage；更新即時生效，角色權限不使用 Token 快取。",
            security(("bearerAuth" = [])), extensions(("permission" = json!(MANAGE))),
            request_body = $input,
            params(("id" = Uuid, Path, description = "主檔 UUID")),
            responses(
                (status = 200, description = "更新成功", body = $model),
                (status = 400, description = "id 不是 UUID", body = lt_core::ErrorEnvelope),
                (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
                (status = 403, description = "權限不足或系統保護", body = lt_core::ErrorEnvelope),
                (status = 404, description = "資料不存在", body = lt_core::ErrorEnvelope),
                (status = 405, description = "路徑存在但 HTTP method 未註冊", body = lt_core::ErrorEnvelope),
                (status = 409, description = "唯一鍵衝突", body = lt_core::ErrorEnvelope),
                (status = 422, description = "欄位驗證失敗", body = lt_core::ErrorEnvelope)
            )
        )]
        pub async fn $name(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Path(id): Path<String>, headers: HeaderMap, payload: Result<Json<$input>, JsonRejection>) -> Response {
            let pool = match pool(&state) { Ok(pool) => pool, Err(response) => return response };
            let id = match crate::routes::uuid_path(&id, "id") { Ok(id) => id, Err(response) => return response };
            let input = match parse(payload) { Ok(input) => input, Err(response) => return response };
            if let Err(error) = $guard(pool, &auth, id, &input).await { return self::error(error) }
            let mut tx = match pool.begin().await { Ok(tx) => tx, Err(error) => return self::error(error.into()) };
            let before = match repository::$before(&mut tx, id).await { Ok(model) => model, Err(error) => return self::error(error) };
            match repository::$repository(&mut tx, id, &input, auth.user.organization_id).await {
                Ok(model) => {
                    let event = crate::audit::event(&auth, $action, $entity, id, Some(crate::audit::snapshot(&before)), Some(crate::audit::snapshot(&model)), &headers);
                    if let Err(response) = commit_audited(&state, tx, &event).await { return response }
                    (StatusCode::OK, Json(model)).into_response()
                }
                Err(error) => self::error(error),
            }
        }
    };
}

#[utoipa::path(
    put, path = "/api/v1/identity/employees/{id}", tag = "identity", summary = "編輯員工與授權 Scope",
    description = "需要 identity:manage；角色權限不得超過 caller，受保護帳號只准 Super Admin 修改。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(MANAGE))),
    request_body = UpdateEmployee, params(("id" = Uuid, Path, description = "員工 UUID")),
    responses((status = 200, description = "員工已更新", body = Employee), (status = 400, description = "UUID 格式錯誤", body = lt_core::ErrorEnvelope),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope), (status = 403, description = "權限不足或系統保護", body = lt_core::ErrorEnvelope),
        (status = 404, description = "員工不存在", body = lt_core::ErrorEnvelope), (status = 405, description = "路徑存在但 HTTP method 未註冊", body = lt_core::ErrorEnvelope),
        (status = 409, description = "唯一鍵衝突", body = lt_core::ErrorEnvelope), (status = 422, description = "欄位驗證失敗", body = lt_core::ErrorEnvelope))
)]
pub async fn update_employee(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
    headers: HeaderMap,
    payload: Result<Json<UpdateEmployee>, JsonRejection>,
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
    if let Err(error) = employee_update_scope(pool, &auth, id, &input).await {
        return self::error(error);
    }
    let mut tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(error) => return self::error(error.into()),
    };
    let before = match repository::get_employee_for_update(&mut tx, id).await {
        Ok(employee) => employee,
        Err(error) => return self::error(error),
    };
    let password_changed =
        match repository::password_change_required(&mut tx, id, input.password.as_deref()).await {
            Ok(changed) => changed,
            Err(error) => return self::error(error),
        };
    match repository::update_employee_in_transaction(
        &mut tx,
        id,
        &input,
        auth.is_super_admin,
        auth.user.organization_id,
    )
    .await
    {
        Ok(model) => {
            let mut before_snapshot = crate::audit::snapshot(&before);
            before_snapshot["password_changed"] = serde_json::Value::Bool(password_changed);
            let mut after_snapshot = crate::audit::snapshot(&model);
            after_snapshot["password_changed"] = serde_json::Value::Bool(password_changed);
            let event = crate::audit::event(
                &auth,
                "identity.employee.updated",
                "employee",
                id,
                Some(before_snapshot),
                Some(after_snapshot),
                &headers,
            );
            if let Err(response) =
                crate::audit::record_in_transaction(&state, &mut tx, &event).await
            {
                return response;
            }
            if let Err(error) = tx.commit().await {
                return self::error(error.into());
            }
            (StatusCode::OK, Json(model)).into_response()
        }
        Err(error) => self::error(error),
    }
}

#[utoipa::path(
    put, path = "/api/v1/identity/roles/{id}", tag = "identity", summary = "編輯角色權限矩陣",
    description = "需要 identity:manage；權限變更實時生效，EE 下寫入 before/after Audit Log。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(MANAGE))),
    request_body = UpdateRole, params(("id" = Uuid, Path, description = "角色 UUID")),
    responses((status = 200, description = "角色已更新", body = Role), (status = 400, description = "UUID 格式錯誤", body = lt_core::ErrorEnvelope),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope), (status = 403, description = "權限不足或系統保護", body = lt_core::ErrorEnvelope),
        (status = 404, description = "角色不存在", body = lt_core::ErrorEnvelope), (status = 405, description = "路徑存在但 HTTP method 未註冊", body = lt_core::ErrorEnvelope),
        (status = 422, description = "權限碼驗證失敗", body = lt_core::ErrorEnvelope))
)]
pub async fn update_role(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<String>,
    headers: HeaderMap,
    payload: Result<Json<UpdateRole>, JsonRejection>,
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
    if let Err(error) = ensure_role_permissions_granted(&auth, &input.permissions) {
        return self::error(error);
    }
    if let Err(error) = ensure_role_organization(pool, &auth, id).await {
        return self::error(error);
    }
    let mut tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(error) => return self::error(error.into()),
    };
    let before = match repository::get_role_for_update(&mut tx, id).await {
        Ok(role) => role,
        Err(error) => return self::error(error),
    };
    let affected_employee_ids = match repository::lock_employee_ids_for_role(&mut tx, id).await {
        Ok(ids) => ids,
        Err(error) => return self::error(error),
    };
    match repository::update_role_in_transaction(&mut tx, id, &input, auth.user.organization_id)
        .await
    {
        Ok(model) => {
            let mut after_snapshot = crate::audit::snapshot(&model);
            after_snapshot["affected_employee_ids"] = serde_json::to_value(&affected_employee_ids)
                .expect("employee UUID list must serialize");
            let event = crate::audit::event(
                &auth,
                "identity.role.updated",
                "role",
                id,
                Some(crate::audit::snapshot(&before)),
                Some(after_snapshot),
                &headers,
            );
            if let Err(response) =
                crate::audit::record_in_transaction(&state, &mut tx, &event).await
            {
                return response;
            }
            if let Err(error) = tx.commit().await {
                return self::error(error.into());
            }
            (StatusCode::OK, Json(model)).into_response()
        }
        Err(error) => self::error(error),
    }
}

update_api!(
    update_store,
    "/api/v1/identity/stores/{id}",
    "編輯門店與 POS 預設倉庫",
    UpdateStore,
    Store,
    update_store,
    get_store_for_update,
    store_update_scope,
    "identity.store.updated",
    "store"
);
update_api!(
    update_warehouse,
    "/api/v1/identity/warehouses/{id}",
    "編輯倉庫與負庫存政策",
    UpdateWarehouse,
    Warehouse,
    update_warehouse,
    get_warehouse_for_update,
    warehouse_update_scope,
    "identity.warehouse.updated",
    "warehouse"
);

macro_rules! delete_api {
    ($name:ident, $path:literal, $summary:literal, $repository:ident, $before:ident, $guard:ident, $action:literal, $entity:literal) => {
        #[utoipa::path(
            delete, path = $path, tag = "identity", summary = $summary,
            description = "需要 identity:manage；主檔採停用軟刪除，角色採硬刪除並保護系統及使用中角色。",
            security(("bearerAuth" = [])), extensions(("permission" = json!(MANAGE))),
            params(("id" = Uuid, Path, description = "主檔 UUID")),
            responses(
                (status = 204, description = "刪除／停用成功"),
                (status = 400, description = "id 不是 UUID", body = lt_core::ErrorEnvelope),
                (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
                (status = 403, description = "系統保護或權限不足", body = lt_core::ErrorEnvelope),
                (status = 404, description = "資料不存在", body = lt_core::ErrorEnvelope),
                (status = 405, description = "路徑存在但 HTTP method 未註冊", body = lt_core::ErrorEnvelope),
                (status = 409, description = "使用中角色不可刪除", body = lt_core::ErrorEnvelope)
            )
        )]
        pub async fn $name(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Path(id): Path<String>, headers: HeaderMap) -> Response {
            let pool = match pool(&state) { Ok(pool) => pool, Err(response) => return response };
            let id = match crate::routes::uuid_path(&id, "id") { Ok(id) => id, Err(response) => return response };
            if let Err(error) = $guard(pool, &auth, id).await { return self::error(error) }
            let mut tx = match pool.begin().await { Ok(tx) => tx, Err(error) => return self::error(error.into()) };
            let before = match repository::$before(&mut tx, id).await { Ok(model) => model, Err(error) => return self::error(error) };
            match repository::$repository(&mut tx, id, auth.user.organization_id).await {
                Ok(()) => {
                    let mut before_snapshot = crate::audit::snapshot(&before);
                    if $action == "identity.role.deleted" {
                        before_snapshot["organization_id"] = serde_json::Value::String(auth.user.organization_id.to_string());
                    }
                    let event = crate::audit::event(&auth, $action, $entity, id, Some(before_snapshot), None, &headers);
                    if let Err(response) = commit_audited(&state, tx, &event).await { return response }
                    StatusCode::NO_CONTENT.into_response()
                }
                Err(error) => self::error(error),
            }
        }
    };
}

delete_api!(
    delete_employee,
    "/api/v1/identity/employees/{id}",
    "停用員工帳號",
    deactivate_employee,
    get_employee_for_update,
    employee_delete_scope,
    "identity.employee.deleted",
    "employee"
);
delete_api!(
    delete_role,
    "/api/v1/identity/roles/{id}",
    "刪除未使用自訂角色",
    delete_role,
    get_role_for_update,
    role_delete_scope,
    "identity.role.deleted",
    "role"
);
delete_api!(
    delete_store,
    "/api/v1/identity/stores/{id}",
    "停用門店",
    deactivate_store,
    get_store_for_update,
    store_delete_scope,
    "identity.store.deleted",
    "store"
);
delete_api!(
    delete_warehouse,
    "/api/v1/identity/warehouses/{id}",
    "停用倉庫",
    deactivate_warehouse,
    get_warehouse_for_update,
    warehouse_delete_scope,
    "identity.warehouse.deleted",
    "warehouse"
);
