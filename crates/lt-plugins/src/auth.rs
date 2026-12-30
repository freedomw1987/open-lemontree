//! Scoped API Token 驗證；有效性由 DB `plugin_validate_token` 決定。

use lt_foundation::auth::AuthenticatedUser;
use lt_identity::AuthContext;
use sqlx::PgPool;
use uuid::Uuid;

use crate::repository::token_hash;
use crate::scopes::permissions_for_scopes;

#[derive(Debug, Clone)]
pub struct PluginPrincipal {
    pub plugin_id: Uuid,
    pub scopes: Vec<String>,
}

#[derive(Debug)]
pub enum PluginAuthError {
    Rejected,
    Database(sqlx::Error),
    InvalidScope,
}

pub async fn authenticate(
    pool: &PgPool,
    presented: &str,
) -> Result<(AuthContext, PluginPrincipal), PluginAuthError> {
    let row: Option<(Uuid, Uuid, Vec<String>, Uuid)> = sqlx::query_as(
        "select plugin_id,organization_id,scopes,created_by from plugin_validate_token($1)",
    )
    .bind(token_hash(presented))
    .fetch_optional(pool)
    .await
    .map_err(PluginAuthError::Database)?;
    let Some((plugin_id, organization_id, scopes, created_by)) = row else {
        return Err(PluginAuthError::Rejected);
    };
    let user_row: Option<(String, String, String)> = sqlx::query_as::<_, (String, String, String)>(
        "select name,email,role from users where id=$1 and organization_id=$2 and is_active",
    )
    .bind(created_by)
    .bind(organization_id)
    .fetch_optional(pool)
    .await
    .map_err(PluginAuthError::Database)?;
    let Some((name, email, _role)) = user_row else {
        return Err(PluginAuthError::Rejected);
    };
    let plugin_name: String = sqlx::query_scalar("select name from plugins where id=$1")
        .bind(plugin_id)
        .fetch_one(pool)
        .await
        .map_err(PluginAuthError::Database)?;
    let store_ids: Vec<Uuid> = sqlx::query_scalar(
        "select id from stores where organization_id=$1 and is_active order by id",
    )
    .bind(organization_id)
    .fetch_all(pool)
    .await
    .map_err(PluginAuthError::Database)?;
    let warehouse_ids: Vec<Uuid> = sqlx::query_scalar(
        "select w.id from warehouses w join stores s on s.id=w.store_id where s.organization_id=$1 and w.is_active order by w.id",
    )
    .bind(organization_id)
    .fetch_all(pool)
    .await
    .map_err(PluginAuthError::Database)?;
    let permissions = permissions_for_scopes(&scopes).map_err(|_| PluginAuthError::InvalidScope)?;
    let context = AuthContext {
        user: AuthenticatedUser {
            id: created_by,
            name,
            email,
            role: format!("Plugin: {plugin_name}"),
            organization_id,
        },
        permissions,
        store_ids,
        warehouse_ids,
        is_super_admin: false,
    };
    Ok((context, PluginPrincipal { plugin_id, scopes }))
}

/// Custom-field scope 只可到達 merge patch；不得變成完整商品／客戶寫入管理權。
pub fn route_allowed_for_plugin(method: &str, path: &str, required: Option<&str>) -> bool {
    match required {
        Some("product:write") => {
            method == "PATCH" && path.starts_with("/api/v1/catalog/products/custom-fields/")
        }
        Some("client:write") => {
            method == "PATCH"
                && path.starts_with("/api/v1/catalog/clients/")
                && path.ends_with("/custom-fields")
        }
        _ => true,
    }
}
