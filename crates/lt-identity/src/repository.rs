//! PostgreSQL repository：四大主檔 CRUD、Scope 與即時權限查詢。

use std::collections::HashSet;

use lt_foundation::auth::{AuthenticatedUser, SUPER_ADMIN_ROLE};
use sqlx::PgPool;
use uuid::Uuid;

use crate::auth::AuthContext;
use crate::error::IdentityError;
use crate::models::*;
use crate::permissions;

/// 為既有 M01 初始化資料補上 Super Admin 角色、指派與首倉綁定。
/// 收斂後只做讀取：重複呼叫絕不以 `DO UPDATE` 製造 row version。
pub async fn ensure_baseline(pool: &PgPool) -> Result<(), IdentityError> {
    let mut tx = pool.begin().await?;
    sqlx::query("select pg_advisory_xact_lock(hashtext('lt-identity-baseline'))")
        .execute(&mut *tx)
        .await?;
    let organizations: Vec<Uuid> = sqlx::query_scalar("select id from organizations")
        .fetch_all(&mut *tx)
        .await?;
    for organization_id in organizations {
        let existing: Option<(Uuid, bool)> = sqlx::query_as(
            "select id, is_system from roles where organization_id = $1 and lower(name) = lower($2)",
        )
        .bind(organization_id)
        .bind(SUPER_ADMIN_ROLE)
        .fetch_optional(&mut *tx)
        .await?;
        let role_id = match existing {
            Some((id, true)) => id,
            Some((id, false)) => {
                // 只修正異常的舊資料；正常第二次呼叫不會進入此分支。
                sqlx::query(
                    "update roles set is_system = true where id = $1 and is_system = false",
                )
                .bind(id)
                .execute(&mut *tx)
                .await?;
                id
            }
            None => {
                sqlx::query_scalar(
                    "insert into roles (id, organization_id, name, description, is_system) \
                     values ($1, $2, $3, $4, true) returning id",
                )
                .bind(Uuid::new_v4())
                .bind(organization_id)
                .bind(SUPER_ADMIN_ROLE)
                .bind("系統內建超級管理員，擁有全部權限與資料範圍")
                .fetch_one(&mut *tx)
                .await?
            }
        };
        sqlx::query(
            "insert into employee_roles (user_id, role_id) \
             select id, $1 from users where organization_id = $2 and is_super_admin \
             on conflict (user_id) do nothing",
        )
        .bind(role_id)
        .bind(organization_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "update stores s set default_pos_warehouse_id = w.id \
             from warehouses w where w.store_id = s.id and w.is_default \
             and s.organization_id = $1 and s.default_pos_warehouse_id is null",
        )
        .bind(organization_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

pub async fn authenticated_user(
    executor: impl sqlx::PgExecutor<'_>,
    user_id: Uuid,
) -> Result<AuthenticatedUser, IdentityError> {
    let row: Option<(Uuid, Uuid, String, String, String)> = sqlx::query_as(
        "select u.id, u.organization_id, u.name, u.email, coalesce(r.name, u.role) \
         from users u left join employee_roles er on er.user_id = u.id \
         left join roles r on r.id = er.role_id and r.is_active \
         where u.id = $1 and u.is_active",
    )
    .bind(user_id)
    .fetch_optional(executor)
    .await?;
    row.map(
        |(id, organization_id, name, email, role)| AuthenticatedUser {
            id,
            name,
            email,
            role,
            organization_id,
        },
    )
    .ok_or(IdentityError::Unauthorized)
}

pub async fn auth_context(pool: &PgPool, user_id: Uuid) -> Result<AuthContext, IdentityError> {
    ensure_baseline(pool).await?;
    let user = authenticated_user(pool, user_id).await?;
    let is_super_admin: bool = sqlx::query_scalar("select is_super_admin from users where id = $1")
        .bind(user_id)
        .fetch_one(pool)
        .await?;
    let permissions: Vec<String> = sqlx::query_scalar(
        "select rp.permission_code from employee_roles er \
         join roles r on r.id = er.role_id and r.is_active \
         join role_permissions rp on rp.role_id = r.id where er.user_id = $1",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    let store_ids = sqlx::query_scalar(
        "select store_id from employee_store_scopes where user_id = $1 order by store_id",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    let warehouse_ids = sqlx::query_scalar("select warehouse_id from employee_warehouse_scopes where user_id = $1 order by warehouse_id")
        .bind(user_id)
        .fetch_all(pool)
        .await?;
    Ok(AuthContext {
        user,
        permissions: permissions.into_iter().collect::<HashSet<_>>(),
        store_ids,
        warehouse_ids,
        is_super_admin,
    })
}

pub async fn list_roles(
    pool: &PgPool,
    query: &ListQuery,
    _auth: &AuthContext,
) -> Result<Page<Role>, IdentityError> {
    ensure_baseline(pool).await?;
    let (q, status, page, page_size) = query.normalized();
    let pattern = format!("%{q}%");
    let total = sqlx::query_scalar(
        "select count(*) from roles where ($1 = '' or lower(name) like $2 or lower(description) like $2) \
         and ($3::boolean is null or is_active = $3)",
    )
    .bind(&q)
    .bind(&pattern)
    .bind(status)
    .fetch_one(pool)
    .await?;
    let rows: Vec<(Uuid, String, String, bool, bool, i64)> = sqlx::query_as(
        "select r.id, r.name, r.description, r.is_system, r.is_active, \
         (select count(*) from employee_roles er join users u on u.id = er.user_id and u.is_active where er.role_id = r.id) \
         from roles r where ($1 = '' or lower(r.name) like $2 or lower(r.description) like $2) \
         and ($3::boolean is null or r.is_active = $3) order by r.is_system desc, r.name limit $4 offset $5",
    )
    .bind(&q)
    .bind(&pattern)
    .bind(status)
    .bind(page_size)
    .bind((page - 1) * page_size)
    .fetch_all(pool)
    .await?;
    let mut items = Vec::with_capacity(rows.len());
    for (id, name, description, is_system, is_active, employee_count) in rows {
        let permissions = sqlx::query_scalar("select permission_code from role_permissions where role_id = $1 order by permission_code")
            .bind(id)
            .fetch_all(pool)
            .await?;
        items.push(Role {
            id,
            name,
            description,
            permissions,
            is_system,
            is_active,
            employee_count,
        });
    }
    Ok(Page::new(items, total, page, page_size))
}

pub async fn create_role(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    input: &CreateRole,
    caller_organization_id: Uuid,
) -> Result<Role, IdentityError> {
    let organization_id = ensure_primary_organization(tx, caller_organization_id).await?;
    validate_role(&input.name, &input.permissions)?;
    let id = Uuid::new_v4();
    sqlx::query(
        "insert into roles (id, organization_id, name, description) values ($1, $2, $3, $4)",
    )
    .bind(id)
    .bind(organization_id)
    .bind(input.name.trim())
    .bind(input.description.as_deref().unwrap_or("").trim())
    .execute(&mut **tx)
    .await
    .map_err(IdentityError::database)?;
    replace_permissions(tx, id, &input.permissions).await?;
    get_role_on(tx, id).await
}

pub async fn update_role_in_transaction(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
    input: &UpdateRole,
    caller_organization_id: Uuid,
) -> Result<Role, IdentityError> {
    let identity: Option<(Uuid, bool, i64)> = sqlx::query_as(
        "select organization_id, is_system, (select count(*) from employee_roles er join users u on u.id = er.user_id and u.is_active where er.role_id = roles.id) from roles where id = $1 for update",
    )
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((organization_id, protected, employee_count)) = identity else {
        return Err(IdentityError::NotFound);
    };
    if organization_id != caller_organization_id || protected {
        return Err(IdentityError::Forbidden);
    }
    validate_role(&input.name, &input.permissions)?;
    sqlx::query("update roles set name = $2, description = $3, is_active = $4, updated_at = now() where id = $1")
        .bind(id)
        .bind(input.name.trim())
        .bind(input.description.as_deref().unwrap_or("").trim())
        .bind(input.is_active)
        .execute(&mut **tx)
        .await
        .map_err(IdentityError::database)?;
    replace_permissions(tx, id, &input.permissions).await?;
    sqlx::query("update users set role = $2, updated_at = now() where id in (select user_id from employee_roles where role_id = $1)")
        .bind(id)
        .bind(input.name.trim())
        .execute(&mut **tx)
        .await?;
    let mut permissions = input.permissions.clone();
    permissions.sort_unstable();
    permissions.dedup();
    Ok(Role {
        id,
        name: input.name.trim().into(),
        description: input.description.as_deref().unwrap_or("").trim().into(),
        permissions,
        is_system: false,
        is_active: input.is_active,
        employee_count,
    })
}

pub async fn lock_employee_ids_for_role(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    role_id: Uuid,
) -> Result<Vec<Uuid>, IdentityError> {
    sqlx::query_scalar(
        "select u.id from users u join employee_roles er on er.user_id=u.id where er.role_id=$1 order by u.id for update of u",
    )
    .bind(role_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(IdentityError::from)
}

pub async fn delete_role(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
    caller_organization_id: Uuid,
) -> Result<(), IdentityError> {
    let row: Option<(Uuid, bool, i64)> = sqlx::query_as(
        "select organization_id, is_system, (select count(*) from employee_roles where role_id = roles.id) from roles where id = $1 for update",
    )
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((organization_id, is_system, employee_count)) = row else {
        return Err(IdentityError::NotFound);
    };
    if organization_id != caller_organization_id || is_system {
        return Err(IdentityError::Forbidden);
    }
    if employee_count > 0 {
        return Err(IdentityError::Conflict(
            "角色仍指派給員工，請先重新指派角色".into(),
        ));
    }
    let result = sqlx::query("delete from roles where id = $1")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    if result.rows_affected() == 0 {
        return Err(IdentityError::NotFound);
    }
    Ok(())
}

/// 角色指派守衛用：存在時回傳 is_system 與權限碼；未知角色回 None。
pub async fn role_assignment_metadata(
    pool: &PgPool,
    role_id: Uuid,
) -> Result<Option<(bool, Vec<String>)>, IdentityError> {
    let is_system = sqlx::query_scalar("select is_system from roles where id = $1")
        .bind(role_id)
        .fetch_optional(pool)
        .await?;
    let Some(is_system) = is_system else {
        return Ok(None);
    };
    let permission_codes = sqlx::query_scalar(
        "select permission_code from role_permissions where role_id = $1 order by permission_code",
    )
    .bind(role_id)
    .fetch_all(pool)
    .await?;
    Ok(Some((is_system, permission_codes)))
}

pub async fn get_role(pool: &PgPool, id: Uuid) -> Result<Role, IdentityError> {
    let mut connection = pool.acquire().await?;
    get_role_on(&mut connection, id).await
}

pub async fn get_role_for_update(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
) -> Result<Role, IdentityError> {
    sqlx::query_scalar::<_, Uuid>("select id from roles where id = $1 for update")
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or(IdentityError::NotFound)?;
    get_role_on(tx, id).await
}

async fn get_role_on(connection: &mut sqlx::PgConnection, id: Uuid) -> Result<Role, IdentityError> {
    let row: Option<(Uuid, String, String, bool, bool, i64)> = sqlx::query_as(
        "select r.id, r.name, r.description, r.is_system, r.is_active, \
         (select count(*) from employee_roles er join users u on u.id = er.user_id and u.is_active where er.role_id = r.id) \
         from roles r where r.id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *connection)
    .await?;
    let Some((id, name, description, is_system, is_active, employee_count)) = row else {
        return Err(IdentityError::NotFound);
    };
    let permissions = sqlx::query_scalar(
        "select permission_code from role_permissions where role_id = $1 order by permission_code",
    )
    .bind(id)
    .fetch_all(connection)
    .await?;
    Ok(Role {
        id,
        name,
        description,
        permissions,
        is_system,
        is_active,
        employee_count,
    })
}

fn validate_role(name: &str, permission_codes: &[String]) -> Result<(), IdentityError> {
    if name.trim().is_empty() {
        return Err(IdentityError::Validation("角色名稱不可為空".into()));
    }
    if name.trim().eq_ignore_ascii_case(SUPER_ADMIN_ROLE) {
        return Err(IdentityError::Conflict("Super Admin 為系統保留名稱".into()));
    }
    if let Some(invalid) = permission_codes
        .iter()
        .find(|code| !permissions::is_known(code))
    {
        return Err(IdentityError::Validation(format!("未知權限碼：{invalid}")));
    }
    Ok(())
}

async fn replace_permissions(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    role_id: Uuid,
    permission_codes: &[String],
) -> Result<(), IdentityError> {
    sqlx::query("delete from role_permissions where role_id = $1")
        .bind(role_id)
        .execute(&mut **tx)
        .await?;
    let unique = permission_codes.iter().collect::<HashSet<_>>();
    for code in unique {
        sqlx::query("insert into role_permissions (role_id, permission_code) values ($1, $2)")
            .bind(role_id)
            .bind(code)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

pub async fn list_employees(
    pool: &PgPool,
    query: &ListQuery,
    auth: &AuthContext,
) -> Result<Page<Employee>, IdentityError> {
    ensure_baseline(pool).await?;
    let (q, status, page, page_size) = query.normalized();
    let pattern = format!("%{q}%");
    let store_scope = auth.allowed_store_ids().unwrap_or(&[]);
    let warehouse_scope = auth.allowed_warehouse_ids().unwrap_or(&[]);
    let scope_sql = "and ($4::boolean or exists (select 1 from employee_store_scopes es where es.user_id = u.id and es.store_id = any($5)) or exists (select 1 from employee_warehouse_scopes ew where ew.user_id = u.id and ew.warehouse_id = any($6)))";
    let total_sql = format!("select count(*) from users u where ($1 = '' or lower(u.name) like $2 or lower(u.email) like $2) and ($3::boolean is null or u.is_active = $3) {scope_sql}");
    // 動態 SQL 只由固定片段組成；全部輸入皆 bind，符合 SQLx audited_dynamic 契約。
    let total = sqlx::query_scalar(lt_core::sql::audited_dynamic(total_sql))
        .bind(&q)
        .bind(&pattern)
        .bind(status)
        .bind(auth.is_super_admin)
        .bind(store_scope)
        .bind(warehouse_scope)
        .fetch_one(pool)
        .await?;
    let rows_sql = format!("select u.id, u.name, u.email, r.id, r.name, u.is_active from users u join employee_roles er on er.user_id = u.id join roles r on r.id = er.role_id where ($1 = '' or lower(u.name) like $2 or lower(u.email) like $2) and ($3::boolean is null or u.is_active = $3) {scope_sql} order by u.name limit $7 offset $8");
    let rows: Vec<(Uuid, String, String, Uuid, String, bool)> =
        sqlx::query_as(lt_core::sql::audited_dynamic(rows_sql))
            .bind(&q)
            .bind(&pattern)
            .bind(status)
            .bind(auth.is_super_admin)
            .bind(store_scope)
            .bind(warehouse_scope)
            .bind(page_size)
            .bind((page - 1) * page_size)
            .fetch_all(pool)
            .await?;
    let mut items = Vec::with_capacity(rows.len());
    for (id, name, email, role_id, role, is_active) in rows {
        let store_ids = sqlx::query_scalar(
            "select store_id from employee_store_scopes where user_id = $1 order by store_id",
        )
        .bind(id)
        .fetch_all(pool)
        .await?;
        let warehouse_ids = sqlx::query_scalar("select warehouse_id from employee_warehouse_scopes where user_id = $1 order by warehouse_id")
            .bind(id).fetch_all(pool).await?;
        items.push(Employee {
            id,
            name,
            email,
            role_id,
            role,
            is_active,
            store_ids,
            warehouse_ids,
        });
    }
    Ok(Page::new(items, total, page, page_size))
}

pub async fn create_employee(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    input: &CreateEmployee,
    caller_organization_id: Uuid,
) -> Result<Employee, IdentityError> {
    let organization_id = ensure_primary_organization(tx, caller_organization_id).await?;
    validate_employee(&input.name, &input.email, Some(&input.password))?;
    validate_scopes(
        tx,
        organization_id,
        input.role_id,
        &input.store_ids,
        &input.warehouse_ids,
    )
    .await?;
    let password_hash = lt_foundation::auth::hash_password(&input.password)
        .map_err(|error| IdentityError::Authentication(error.to_string()))?;
    let id = Uuid::new_v4();
    let role_name = role_name(tx, input.role_id).await?;
    sqlx::query("insert into users (id, organization_id, name, email, role, password_hash) values ($1, $2, $3, $4, $5, $6)")
        .bind(id).bind(organization_id).bind(input.name.trim()).bind(input.email.trim().to_lowercase())
        .bind(role_name).bind(password_hash).execute(&mut **tx).await.map_err(IdentityError::database)?;
    save_employee_links(
        tx,
        id,
        input.role_id,
        &input.store_ids,
        &input.warehouse_ids,
    )
    .await?;
    get_employee_on(tx, id).await
}

pub async fn update_employee_in_transaction(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
    input: &UpdateEmployee,
    caller_is_super_admin: bool,
    caller_organization_id: Uuid,
) -> Result<Employee, IdentityError> {
    let identity: Option<(Uuid, bool, String)> = sqlx::query_as(
        "select organization_id, is_super_admin, password_hash from users where id = $1 for update",
    )
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((organization_id, protected, current_password_hash)) = identity else {
        return Err(IdentityError::NotFound);
    };
    if organization_id != caller_organization_id {
        return Err(IdentityError::Forbidden);
    }
    // 獨立防線：即使 route 漏咗檢查，非 Super Admin 亦唔可以改受保護帳號任何欄位。
    if protected && !caller_is_super_admin {
        return Err(IdentityError::Forbidden);
    }
    validate_employee(
        &input.name,
        &input.email,
        input.password.as_deref().filter(|value| !value.is_empty()),
    )?;
    let assigned_role_name = role_name(tx, input.role_id).await?;
    if protected && (!input.is_active || assigned_role_name != SUPER_ADMIN_ROLE) {
        return Err(IdentityError::Forbidden);
    }
    validate_scopes(
        tx,
        organization_id,
        input.role_id,
        &input.store_ids,
        &input.warehouse_ids,
    )
    .await?;
    let password_hash = match input.password.as_deref().filter(|value| !value.is_empty()) {
        Some(password)
            if lt_foundation::auth::verify_password(password, &current_password_hash) =>
        {
            None
        }
        Some(password) => Some(
            lt_foundation::auth::hash_password(password)
                .map_err(|error| IdentityError::Authentication(error.to_string()))?,
        ),
        None => None,
    };
    sqlx::query("update users set name = $2, email = $3, role = $4, is_active = $5, updated_at = now(), password_hash = coalesce($6, password_hash) where id = $1")
        .bind(id).bind(input.name.trim()).bind(input.email.trim().to_lowercase()).bind(&assigned_role_name)
        .bind(input.is_active).bind(password_hash).execute(&mut **tx).await.map_err(IdentityError::database)?;
    if !input.is_active {
        sqlx::query("update refresh_tokens set revoked_at = now() where user_id = $1 and revoked_at is null")
            .bind(id).execute(&mut **tx).await?;
    }
    save_employee_links(
        tx,
        id,
        input.role_id,
        &input.store_ids,
        &input.warehouse_ids,
    )
    .await?;
    let mut response_store_ids = input.store_ids.clone();
    response_store_ids.sort_unstable();
    let mut response_warehouse_ids = input.warehouse_ids.clone();
    response_warehouse_ids.sort_unstable();
    Ok(Employee {
        id,
        name: input.name.trim().into(),
        email: input.email.trim().to_lowercase(),
        role_id: input.role_id,
        role: assigned_role_name,
        is_active: input.is_active,
        store_ids: response_store_ids,
        warehouse_ids: response_warehouse_ids,
    })
}

pub async fn password_change_required(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
    candidate: Option<&str>,
) -> Result<bool, IdentityError> {
    let Some(password) = candidate.filter(|value| !value.is_empty()) else {
        return Ok(false);
    };
    let current_hash =
        sqlx::query_scalar::<_, String>("select password_hash from users where id=$1")
            .bind(id)
            .fetch_optional(&mut **tx)
            .await?
            .ok_or(IdentityError::NotFound)?;
    Ok(!lt_foundation::auth::verify_password(
        password,
        &current_hash,
    ))
}

pub async fn deactivate_employee(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
    caller_organization_id: Uuid,
) -> Result<(), IdentityError> {
    let identity: Option<(Uuid, bool)> = sqlx::query_as(
        "select organization_id, is_super_admin from users where id = $1 for update",
    )
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((organization_id, protected)) = identity else {
        return Err(IdentityError::NotFound);
    };
    if organization_id != caller_organization_id || protected {
        return Err(IdentityError::Forbidden);
    }
    sqlx::query("update users set is_active = false, updated_at = now() where id = $1")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    sqlx::query(
        "update refresh_tokens set revoked_at = now() where user_id = $1 and revoked_at is null",
    )
    .bind(id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn get_employee(pool: &PgPool, id: Uuid) -> Result<Employee, IdentityError> {
    let mut connection = pool.acquire().await?;
    get_employee_on(&mut connection, id).await
}

pub async fn get_employee_for_update(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
) -> Result<Employee, IdentityError> {
    sqlx::query_scalar::<_, Uuid>("select id from users where id = $1 for update")
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or(IdentityError::NotFound)?;
    get_employee_on(tx, id).await
}

async fn get_employee_on(
    connection: &mut sqlx::PgConnection,
    id: Uuid,
) -> Result<Employee, IdentityError> {
    let row: Option<(Uuid, String, String, Uuid, String, bool)> = sqlx::query_as(
        "select u.id, u.name, u.email, r.id, r.name, u.is_active from users u \
         join employee_roles er on er.user_id = u.id join roles r on r.id = er.role_id where u.id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *connection)
    .await?;
    let Some((id, name, email, role_id, role, is_active)) = row else {
        return Err(IdentityError::NotFound);
    };
    let store_ids = sqlx::query_scalar(
        "select store_id from employee_store_scopes where user_id = $1 order by store_id",
    )
    .bind(id)
    .fetch_all(&mut *connection)
    .await?;
    let warehouse_ids = sqlx::query_scalar(
        "select warehouse_id from employee_warehouse_scopes where user_id = $1 order by warehouse_id",
    )
    .bind(id)
    .fetch_all(connection)
    .await?;
    Ok(Employee {
        id,
        name,
        email,
        role_id,
        role,
        is_active,
        store_ids,
        warehouse_ids,
    })
}

/// 目標員工目前的門店與倉庫指派必須分別係 caller 白名單嘅子集。
/// 受保護帳號無論有冇 Scope 都只有 Super Admin 可以操作；其他空 Scope 帳號亦一樣。
pub async fn ensure_employee_in_scope(
    pool: &PgPool,
    auth: &AuthContext,
    user_id: Uuid,
) -> Result<(), IdentityError> {
    let identity: Option<(bool, Uuid)> =
        sqlx::query_as("select is_super_admin, organization_id from users where id = $1")
            .bind(user_id)
            .fetch_optional(pool)
            .await?;
    if let Some((_, organization_id)) = identity {
        if organization_id != auth.user.organization_id {
            return Err(IdentityError::Forbidden);
        }
    }
    if auth.is_super_admin {
        return Ok(());
    }
    let protected = identity.map(|(protected, _)| protected);
    if protected.unwrap_or(false) {
        return Err(IdentityError::Forbidden);
    }
    let store_ids: Vec<Uuid> =
        sqlx::query_scalar("select store_id from employee_store_scopes where user_id = $1")
            .bind(user_id)
            .fetch_all(pool)
            .await?;
    let warehouse_ids: Vec<Uuid> =
        sqlx::query_scalar("select warehouse_id from employee_warehouse_scopes where user_id = $1")
            .bind(user_id)
            .fetch_all(pool)
            .await?;
    if (store_ids.is_empty() && warehouse_ids.is_empty())
        || !store_ids.into_iter().all(|id| auth.allows_store(id))
        || !warehouse_ids
            .into_iter()
            .all(|id| auth.allows_warehouse(id))
    {
        return Err(IdentityError::Forbidden);
    }
    Ok(())
}

fn validate_employee(name: &str, email: &str, password: Option<&str>) -> Result<(), IdentityError> {
    if name.trim().is_empty() {
        return Err(IdentityError::Validation("員工姓名不可為空".into()));
    }
    if !email.contains('@') || email.chars().any(char::is_whitespace) {
        return Err(IdentityError::Validation("員工 Email 格式不正確".into()));
    }
    if password.is_some_and(|value| value.chars().count() < 12) {
        return Err(IdentityError::Validation("密碼至少需要 12 字元".into()));
    }
    Ok(())
}

async fn role_name(connection: &mut sqlx::PgConnection, id: Uuid) -> Result<String, IdentityError> {
    sqlx::query_scalar("select name from roles where id = $1 and is_active")
        .bind(id)
        .fetch_optional(connection)
        .await?
        .ok_or_else(|| IdentityError::Validation("角色不存在或已停用".into()))
}

/// 寫入前拒絕跨 org 角色／門店／倉庫；未知 ID 留返既有 422 驗證處理。
pub async fn ensure_employee_assignment_organization(
    pool: &PgPool,
    organization_id: Uuid,
    role_id: Uuid,
    store_ids: &[Uuid],
    warehouse_ids: &[Uuid],
) -> Result<(), IdentityError> {
    let role_org: Option<Uuid> =
        sqlx::query_scalar("select organization_id from roles where id = $1")
            .bind(role_id)
            .fetch_optional(pool)
            .await?;
    if role_org.is_some_and(|id| id != organization_id) {
        return Err(IdentityError::Forbidden);
    }
    let cross_stores: i64 = sqlx::query_scalar(
        "select count(*) from stores where organization_id <> $1 and id = any($2)",
    )
    .bind(organization_id)
    .bind(store_ids)
    .fetch_one(pool)
    .await?;
    let cross_warehouses: i64 = sqlx::query_scalar(
        "select count(*) from warehouses w join stores s on s.id = w.store_id where s.organization_id <> $1 and w.id = any($2)",
    )
    .bind(organization_id)
    .bind(warehouse_ids)
    .fetch_one(pool)
    .await?;
    if cross_stores > 0 || cross_warehouses > 0 {
        return Err(IdentityError::Forbidden);
    }
    Ok(())
}

async fn validate_scopes(
    connection: &mut sqlx::PgConnection,
    organization_id: Uuid,
    role_id: Uuid,
    store_ids: &[Uuid],
    warehouse_ids: &[Uuid],
) -> Result<(), IdentityError> {
    let valid_role: i64 = sqlx::query_scalar(
        "select count(*) from roles where id = $1 and organization_id = $2 and is_active",
    )
    .bind(role_id)
    .bind(organization_id)
    .fetch_one(&mut *connection)
    .await?;
    if valid_role != 1 {
        return Err(IdentityError::Validation("角色不存在或已停用".into()));
    }
    let stores: i64 = sqlx::query_scalar(
        "select count(*) from stores where organization_id = $1 and id = any($2)",
    )
    .bind(organization_id)
    .bind(store_ids)
    .fetch_one(&mut *connection)
    .await?;
    if stores as usize != store_ids.iter().collect::<HashSet<_>>().len() {
        return Err(IdentityError::Validation(
            "門店 Scope 包含無效或不屬本組織的 ID".into(),
        ));
    }
    let warehouses: i64 = sqlx::query_scalar("select count(*) from warehouses w join stores s on s.id = w.store_id where s.organization_id = $1 and w.id = any($2)")
        .bind(organization_id).bind(warehouse_ids).fetch_one(&mut *connection).await?;
    if warehouses as usize != warehouse_ids.iter().collect::<HashSet<_>>().len() {
        return Err(IdentityError::Validation(
            "倉庫 Scope 包含無效或不屬本組織的 ID".into(),
        ));
    }
    Ok(())
}

async fn save_employee_links(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: Uuid,
    role_id: Uuid,
    store_ids: &[Uuid],
    warehouse_ids: &[Uuid],
) -> Result<(), IdentityError> {
    sqlx::query("delete from employee_roles where user_id = $1")
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query("insert into employee_roles (user_id, role_id) values ($1, $2)")
        .bind(user_id)
        .bind(role_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query("delete from employee_store_scopes where user_id = $1")
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    for store_id in store_ids {
        sqlx::query("insert into employee_store_scopes values ($1, $2)")
            .bind(user_id)
            .bind(store_id)
            .execute(&mut **tx)
            .await?;
    }
    sqlx::query("delete from employee_warehouse_scopes where user_id = $1")
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    for warehouse_id in warehouse_ids {
        sqlx::query("insert into employee_warehouse_scopes values ($1, $2)")
            .bind(user_id)
            .bind(warehouse_id)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

pub async fn list_stores(
    pool: &PgPool,
    query: &ListQuery,
    auth: &AuthContext,
) -> Result<Page<Store>, IdentityError> {
    let (q, status, page, page_size) = query.normalized();
    let pattern = format!("%{q}%");
    let scope = auth.allowed_store_ids().unwrap_or(&[]);
    let total = sqlx::query_scalar("select count(*) from stores where ($1 = '' or lower(name) like $2 or lower(code) like $2) and ($3::boolean is null or is_active = $3) and ($4::boolean or id = any($5))")
        .bind(&q).bind(&pattern).bind(status).bind(auth.is_super_admin).bind(scope).fetch_one(pool).await?;
    let items = sqlx::query_as("select id, code, name, default_pos_warehouse_id, is_active from stores where ($1 = '' or lower(name) like $2 or lower(code) like $2) and ($3::boolean is null or is_active = $3) and ($4::boolean or id = any($5)) order by code limit $6 offset $7")
        .bind(&q).bind(&pattern).bind(status).bind(auth.is_super_admin).bind(scope).bind(page_size).bind((page - 1) * page_size)
        .fetch_all(pool).await?;
    let items = items
        .into_iter()
        .map(
            |(id, code, name, default_pos_warehouse_id, is_active)| Store {
                id,
                code,
                name,
                default_pos_warehouse_id,
                is_active,
            },
        )
        .collect();
    Ok(Page::new(items, total, page, page_size))
}

pub async fn create_store(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    input: &CreateStore,
    caller_organization_id: Uuid,
) -> Result<Store, IdentityError> {
    let organization_id = ensure_primary_organization(tx, caller_organization_id).await?;
    validate_store(&input.code, &input.name)?;
    if input.default_pos_warehouse_id.is_some() {
        return Err(IdentityError::Validation(
            "新門店尚未有倉庫，請先建立門店再綁定 POS 預設倉庫".into(),
        ));
    }
    let id = Uuid::new_v4();
    sqlx::query("insert into stores (id, organization_id, code, name) values ($1, $2, $3, $4)")
        .bind(id)
        .bind(organization_id)
        .bind(input.code.trim().to_uppercase())
        .bind(input.name.trim())
        .execute(&mut **tx)
        .await
        .map_err(IdentityError::database)?;
    get_store_on(tx, id).await
}

pub async fn update_store(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
    input: &UpdateStore,
    caller_organization_id: Uuid,
) -> Result<Store, IdentityError> {
    ensure_store_organization(tx, id, caller_organization_id).await?;
    validate_store(&input.code, &input.name)?;
    if let Some(warehouse_id) = input.default_pos_warehouse_id {
        let valid: i64 =
            sqlx::query_scalar("select count(*) from warehouses where id = $1 and store_id = $2")
                .bind(warehouse_id)
                .bind(id)
                .fetch_one(&mut **tx)
                .await?;
        if valid != 1 {
            return Err(IdentityError::Validation(
                "POS 預設出貨倉庫必須屬於此門店".into(),
            ));
        }
    }
    let result = sqlx::query("update stores set code = $2, name = $3, default_pos_warehouse_id = $4, is_active = $5, updated_at = now() where id = $1")
        .bind(id).bind(input.code.trim().to_uppercase()).bind(input.name.trim())
        .bind(input.default_pos_warehouse_id).bind(input.is_active).execute(&mut **tx).await.map_err(IdentityError::database)?;
    if result.rows_affected() == 0 {
        return Err(IdentityError::NotFound);
    }
    get_store_on(tx, id).await
}

pub async fn deactivate_store(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
    caller_organization_id: Uuid,
) -> Result<(), IdentityError> {
    ensure_store_organization(tx, id, caller_organization_id).await?;
    soft_delete(
        tx,
        "update stores set is_active = false, updated_at = now() where id = $1",
        id,
    )
    .await
}

pub async fn get_store_for_update(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
) -> Result<Store, IdentityError> {
    sqlx::query_scalar::<_, Uuid>("select id from stores where id = $1 for update")
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or(IdentityError::NotFound)?;
    get_store_on(tx, id).await
}

async fn get_store_on(
    connection: &mut sqlx::PgConnection,
    id: Uuid,
) -> Result<Store, IdentityError> {
    sqlx::query_as(
        "select id, code, name, default_pos_warehouse_id, is_active from stores where id = $1",
    )
    .bind(id)
    .fetch_optional(connection)
    .await?
    .map(
        |(id, code, name, default_pos_warehouse_id, is_active)| Store {
            id,
            code,
            name,
            default_pos_warehouse_id,
            is_active,
        },
    )
    .ok_or(IdentityError::NotFound)
}

fn validate_store(code: &str, name: &str) -> Result<(), IdentityError> {
    if code.trim().is_empty() || name.trim().is_empty() {
        return Err(IdentityError::Validation("門店代碼與名稱不可為空".into()));
    }
    Ok(())
}

pub async fn list_warehouses(
    pool: &PgPool,
    query: &ListQuery,
    auth: &AuthContext,
) -> Result<Page<Warehouse>, IdentityError> {
    let (q, status, page, page_size) = query.normalized();
    let pattern = format!("%{q}%");
    let scope = auth.allowed_warehouse_ids().unwrap_or(&[]);
    let total = sqlx::query_scalar("select count(*) from warehouses where ($1 = '' or lower(name) like $2 or lower(code) like $2) and ($3::boolean is null or is_active = $3) and ($4::boolean or id = any($5))")
        .bind(&q).bind(&pattern).bind(status).bind(auth.is_super_admin).bind(scope).fetch_one(pool).await?;
    let items = sqlx::query_as("select id, store_id, code, name, is_default, allow_negative_stock, is_active from warehouses where ($1 = '' or lower(name) like $2 or lower(code) like $2) and ($3::boolean is null or is_active = $3) and ($4::boolean or id = any($5)) order by code limit $6 offset $7")
        .bind(&q).bind(&pattern).bind(status).bind(auth.is_super_admin).bind(scope).bind(page_size).bind((page - 1) * page_size)
        .fetch_all(pool).await?;
    let items = items
        .into_iter()
        .map(
            |(id, store_id, code, name, is_default, allow_negative_stock, is_active)| Warehouse {
                id,
                store_id,
                code,
                name,
                is_default,
                allow_negative_stock,
                is_active,
            },
        )
        .collect();
    Ok(Page::new(items, total, page, page_size))
}

pub async fn create_warehouse(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    input: &CreateWarehouse,
    caller_organization_id: Uuid,
) -> Result<Warehouse, IdentityError> {
    ensure_primary_organization(tx, caller_organization_id).await?;
    validate_warehouse(&input.code, &input.name)?;
    validate_store_exists(tx, input.store_id, caller_organization_id).await?;
    let id = Uuid::new_v4();
    sqlx::query("insert into warehouses (id, store_id, code, name, is_default, allow_negative_stock) values ($1, $2, $3, $4, $5, $6)")
        .bind(id).bind(input.store_id).bind(input.code.trim().to_uppercase()).bind(input.name.trim())
        .bind(input.is_default.unwrap_or(false)).bind(input.allow_negative_stock)
        .execute(&mut **tx).await.map_err(IdentityError::database)?;
    get_warehouse_on(tx, id).await
}

pub async fn update_warehouse(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
    input: &UpdateWarehouse,
    caller_organization_id: Uuid,
) -> Result<Warehouse, IdentityError> {
    ensure_warehouse_organization(tx, id, caller_organization_id).await?;
    validate_warehouse(&input.code, &input.name)?;
    validate_store_exists(tx, input.store_id, caller_organization_id).await?;
    let result = sqlx::query("update warehouses set store_id = $2, code = $3, name = $4, is_default = $5, allow_negative_stock = $6, is_active = $7, updated_at = now() where id = $1")
        .bind(id).bind(input.store_id).bind(input.code.trim().to_uppercase()).bind(input.name.trim())
        .bind(input.is_default.unwrap_or(false)).bind(input.allow_negative_stock).bind(input.is_active)
        .execute(&mut **tx).await.map_err(IdentityError::database)?;
    if result.rows_affected() == 0 {
        return Err(IdentityError::NotFound);
    }
    get_warehouse_on(tx, id).await
}

pub async fn deactivate_warehouse(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
    caller_organization_id: Uuid,
) -> Result<(), IdentityError> {
    ensure_warehouse_organization(tx, id, caller_organization_id).await?;
    soft_delete(
        tx,
        "update warehouses set is_active = false, updated_at = now() where id = $1",
        id,
    )
    .await
}

pub async fn get_warehouse_for_update(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
) -> Result<Warehouse, IdentityError> {
    sqlx::query_scalar::<_, Uuid>("select id from warehouses where id = $1 for update")
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or(IdentityError::NotFound)?;
    get_warehouse_on(tx, id).await
}

async fn get_warehouse_on(
    connection: &mut sqlx::PgConnection,
    id: Uuid,
) -> Result<Warehouse, IdentityError> {
    sqlx::query_as("select id, store_id, code, name, is_default, allow_negative_stock, is_active from warehouses where id = $1")
        .bind(id).fetch_optional(connection).await?
        .map(|(id, store_id, code, name, is_default, allow_negative_stock, is_active)| Warehouse { id, store_id, code, name, is_default, allow_negative_stock, is_active })
        .ok_or(IdentityError::NotFound)
}

fn validate_warehouse(code: &str, name: &str) -> Result<(), IdentityError> {
    if code.trim().is_empty() || name.trim().is_empty() {
        return Err(IdentityError::Validation("倉庫代碼與名稱不可為空".into()));
    }
    Ok(())
}

async fn validate_store_exists(
    connection: &mut sqlx::PgConnection,
    id: Uuid,
    caller_organization_id: Uuid,
) -> Result<(), IdentityError> {
    let organization_id: Option<Uuid> =
        sqlx::query_scalar("select organization_id from stores where id = $1")
            .bind(id)
            .fetch_optional(connection)
            .await?;
    match organization_id {
        None => Err(IdentityError::Validation("倉庫所屬門店不存在".into())),
        Some(organization_id) if organization_id != caller_organization_id => {
            Err(IdentityError::Forbidden)
        }
        Some(_) => Ok(()),
    }
}

async fn ensure_store_organization(
    connection: &mut sqlx::PgConnection,
    id: Uuid,
    caller_organization_id: Uuid,
) -> Result<(), IdentityError> {
    let organization_id: Option<Uuid> =
        sqlx::query_scalar("select organization_id from stores where id = $1 for update")
            .bind(id)
            .fetch_optional(connection)
            .await?;
    match organization_id {
        None => Err(IdentityError::NotFound),
        Some(organization_id) if organization_id != caller_organization_id => {
            Err(IdentityError::Forbidden)
        }
        Some(_) => Ok(()),
    }
}

async fn ensure_warehouse_organization(
    connection: &mut sqlx::PgConnection,
    id: Uuid,
    caller_organization_id: Uuid,
) -> Result<(), IdentityError> {
    let organization_id: Option<Uuid> = sqlx::query_scalar(
        "select s.organization_id from warehouses w join stores s on s.id = w.store_id where w.id = $1 for update of w",
    )
    .bind(id)
    .fetch_optional(connection)
    .await?;
    match organization_id {
        None => Err(IdentityError::NotFound),
        Some(organization_id) if organization_id != caller_organization_id => {
            Err(IdentityError::Forbidden)
        }
        Some(_) => Ok(()),
    }
}

async fn soft_delete(
    connection: &mut sqlx::PgConnection,
    sql: &'static str,
    id: Uuid,
) -> Result<(), IdentityError> {
    let result = sqlx::query(sql).bind(id).execute(connection).await?;
    if result.rows_affected() == 0 {
        return Err(IdentityError::NotFound);
    }
    Ok(())
}

async fn ensure_primary_organization(
    connection: &mut sqlx::PgConnection,
    caller_organization_id: Uuid,
) -> Result<Uuid, IdentityError> {
    let organization_id =
        sqlx::query_scalar("select id from organizations order by created_at limit 1")
            .fetch_optional(connection)
            .await?
            .ok_or_else(|| IdentityError::Validation("系統尚未初始化".into()))?;
    if organization_id != caller_organization_id {
        return Err(IdentityError::Forbidden);
    }
    Ok(organization_id)
}

pub async fn single_organization(pool: &PgPool) -> Result<Uuid, IdentityError> {
    sqlx::query_scalar("select id from organizations order by created_at limit 1")
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| IdentityError::Validation("系統尚未初始化".into()))
}
