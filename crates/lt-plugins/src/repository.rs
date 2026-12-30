//! PostgreSQL repository；credential 只在建立時產生並回傳一次。

use chrono::{DateTime, Utc};
use lt_core::{ApiError, ErrorCode, ErrorDetail};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::events::{event_schema, EVENT_TYPES};
use crate::models::*;
use crate::scopes::{permissions_for_scopes, PLUGIN_SCOPES};

const PLUGIN_COLUMNS: &str =
    "id,organization_id,name,endpoint_url,subscribed_events,is_active,created_at,updated_at";
const TOKEN_COLUMNS: &str = "id,plugin_id,scopes,expires_at,revoked_at,created_by,created_at";
const DELIVERY_COLUMNS: &str = "d.id,d.plugin_id,d.event_id,d.event_type,d.payload,d.attempt_count,d.next_attempt_at,d.status,d.last_status_code,d.last_error,d.signature,d.resend_count,d.last_resent_at,d.created_at,d.updated_at";

fn validation(field: &str, message: impl Into<String>) -> ApiError {
    let message = message.into();
    ApiError::new(ErrorCode::ValidationError, message.clone())
        .with_detail(ErrorDetail::new(field, message))
}

fn database(error: sqlx::Error) -> ApiError {
    if let Some(db) = error.as_database_error() {
        if db.code().as_deref() == Some("23505") {
            return ApiError::new(ErrorCode::Conflict, "插件名稱或 credential 已存在");
        }
        let message = db.message();
        if message.contains("only failed or dead-letter") || message.contains("already revoked") {
            return ApiError::new(ErrorCode::Conflict, message);
        }
        if message.contains("plugin token")
            || message.contains("plugin subscription")
            || message.contains("plugin is")
            || message.contains("expiry")
        {
            return validation("token", message);
        }
    }
    tracing::error!(%error, "plugins 資料庫操作失敗");
    ApiError::new(ErrorCode::InternalError, "插件資料庫操作失敗")
}

pub fn token_hash(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

fn random_hex() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

async fn organization_id(executor: impl sqlx::PgExecutor<'_>) -> Result<Uuid, ApiError> {
    sqlx::query_scalar("select id from organizations order by created_at limit 1")
        .fetch_optional(executor)
        .await
        .map_err(database)?
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "系統尚未初始化"))
}

fn validate_plugin_input(input: &CreatePlugin) -> Result<(), ApiError> {
    if input.name.trim().is_empty() || input.name.len() > 120 {
        return Err(validation("name", "插件名稱不可為空，最多 120 字"));
    }
    if input.endpoint_url.len() > 2048
        || !(input.endpoint_url.starts_with("https://")
            || input.endpoint_url.starts_with("http://"))
    {
        return Err(validation(
            "endpoint_url",
            "Endpoint 只接受 http:// 或 https://",
        ));
    }
    if input
        .subscribed_events
        .iter()
        .any(|event| event_schema(event).is_none())
    {
        return Err(validation("subscribed_events", "只能訂閱已定義事件類型"));
    }
    let unique = input
        .subscribed_events
        .iter()
        .collect::<std::collections::BTreeSet<_>>();
    if unique.len() != input.subscribed_events.len() {
        return Err(validation("subscribed_events", "訂閱事件不可重複"));
    }
    Ok(())
}

pub async fn create_plugin(
    pool: &PgPool,
    input: &CreatePlugin,
    actor_id: Uuid,
) -> Result<PluginCreated, ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    let created = create_plugin_in_tx(&mut tx, input, actor_id).await?;
    tx.commit().await.map_err(database)?;
    Ok(created)
}

pub async fn create_plugin_in_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    input: &CreatePlugin,
    actor_id: Uuid,
) -> Result<PluginCreated, ApiError> {
    validate_plugin_input(input)?;
    let organization_id = organization_id(&mut **tx).await?;
    let api_key = format!("ltpk_{}", random_hex());
    let hmac_secret = random_hex();
    let plugin_id = Uuid::new_v4();
    sqlx::query("select plugin_create($1,$2,$3,$4,$5,$6,$7,$8)")
        .bind(plugin_id)
        .bind(organization_id)
        .bind(input.name.trim())
        .bind(input.endpoint_url.trim())
        .bind(&input.subscribed_events)
        .bind(token_hash(&api_key))
        .bind(&hmac_secret)
        .bind(actor_id)
        .execute(&mut **tx)
        .await
        .map_err(database)?;
    let plugin = sqlx::query_as::<_, Plugin>(lt_core::sql::audited_dynamic(format!(
        "select {PLUGIN_COLUMNS} from plugins where id=$1"
    )))
    .bind(plugin_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(database)?;
    Ok(PluginCreated {
        plugin,
        api_key,
        hmac_secret,
    })
}

pub async fn get_plugin_for_update(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
) -> Result<Plugin, ApiError> {
    sqlx::query_as::<_, Plugin>(lt_core::sql::audited_dynamic(format!(
        "select {PLUGIN_COLUMNS} from plugins where id=$1 and organization_id=(select id from organizations order by created_at limit 1) for update"
    )))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database)?
    .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "找不到插件"))
}

pub async fn list_plugins(
    pool: &PgPool,
    query: &PluginListQuery,
) -> Result<Page<Plugin>, ApiError> {
    let organization_id = organization_id(pool).await?;
    let (page, page_size, offset) = pagination(query.page, query.page_size);
    let q = query.q.clone().unwrap_or_default().trim().to_lowercase();
    let pattern = format!("%{q}%");
    let active = match query.status.as_deref() {
        Some("active") => Some(true),
        Some("inactive") => Some(false),
        _ => None,
    };
    let total = sqlx::query_scalar("select count(*) from plugins where organization_id=$1 and ($2='' or lower(name) like $3) and ($4::boolean is null or is_active=$4)")
        .bind(organization_id)
        .bind(&q)
        .bind(&pattern)
        .bind(active)
        .fetch_one(pool)
        .await
        .map_err(database)?;
    let items = sqlx::query_as::<_, Plugin>(lt_core::sql::audited_dynamic(format!(
        "select {PLUGIN_COLUMNS} from plugins where organization_id=$1 and ($2='' or lower(name) like $3) and ($4::boolean is null or is_active=$4) order by created_at,id limit $5 offset $6"
    )))
    .bind(organization_id)
    .bind(q)
    .bind(pattern)
    .bind(active)
    .bind(page_size)
    .bind(offset)
    .fetch_all(pool)
    .await
    .map_err(database)?;
    Ok(Page::new(items, total, page, page_size))
}

pub async fn update_plugin(
    pool: &PgPool,
    id: Uuid,
    input: &UpdatePlugin,
    actor_id: Uuid,
) -> Result<Plugin, ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    let plugin = update_plugin_in_tx(&mut tx, id, input, actor_id).await?;
    tx.commit().await.map_err(database)?;
    Ok(plugin)
}

pub async fn update_plugin_in_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
    input: &UpdatePlugin,
    actor_id: Uuid,
) -> Result<Plugin, ApiError> {
    let create = CreatePlugin {
        name: input.name.clone(),
        endpoint_url: input.endpoint_url.clone(),
        subscribed_events: input.subscribed_events.clone(),
    };
    validate_plugin_input(&create)?;
    sqlx::query("select plugin_update($1,$2,$3,$4,$5,$6)")
        .bind(id)
        .bind(input.name.trim())
        .bind(input.endpoint_url.trim())
        .bind(&input.subscribed_events)
        .bind(input.is_active)
        .bind(actor_id)
        .execute(&mut **tx)
        .await
        .map_err(database)?;
    sqlx::query_as::<_, Plugin>(lt_core::sql::audited_dynamic(format!(
        "select {PLUGIN_COLUMNS} from plugins where id=$1 and organization_id=$2"
    )))
    .bind(id)
    .bind(organization_id(&mut **tx).await?)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database)?
    .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "找不到插件"))
}

pub async fn deactivate_plugin(pool: &PgPool, id: Uuid, actor_id: Uuid) -> Result<(), ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    deactivate_plugin_in_tx(&mut tx, id, actor_id).await?;
    tx.commit().await.map_err(database)
}

pub async fn deactivate_plugin_in_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
    actor_id: Uuid,
) -> Result<(), ApiError> {
    sqlx::query("select plugin_deactivate($1,$2)")
        .bind(id)
        .bind(actor_id)
        .execute(&mut **tx)
        .await
        .map_err(database)?;
    Ok(())
}

pub async fn create_token(
    pool: &PgPool,
    plugin_id: Uuid,
    input: &CreatePluginToken,
    created_by: Uuid,
) -> Result<PluginTokenCreated, ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    let created = create_token_in_tx(&mut tx, plugin_id, input, created_by).await?;
    tx.commit().await.map_err(database)?;
    Ok(created)
}

pub async fn create_token_in_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    plugin_id: Uuid,
    input: &CreatePluginToken,
    created_by: Uuid,
) -> Result<PluginTokenCreated, ApiError> {
    permissions_for_scopes(&input.scopes).map_err(|error| validation("scopes", error))?;
    let api_token = format!("ltp_{}", random_hex());
    let id = sqlx::query_scalar::<_, Uuid>("select plugin_create_token($1,$2,$3,$4,$5)")
        .bind(plugin_id)
        .bind(token_hash(&api_token))
        .bind(&input.scopes)
        .bind(input.expires_at)
        .bind(created_by)
        .fetch_one(&mut **tx)
        .await
        .map_err(database)?;
    let token = sqlx::query_as::<_, PluginToken>(lt_core::sql::audited_dynamic(format!(
        "select {TOKEN_COLUMNS} from plugin_api_tokens where id=$1"
    )))
    .bind(id)
    .fetch_one(&mut **tx)
    .await
    .map_err(database)?;
    Ok(PluginTokenCreated { token, api_token })
}

pub async fn get_token_for_update(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    plugin_id: Uuid,
    token_id: Uuid,
) -> Result<PluginToken, ApiError> {
    sqlx::query_as::<_, PluginToken>(lt_core::sql::audited_dynamic(format!(
        "select {TOKEN_COLUMNS} from plugin_api_tokens where id=$1 and plugin_id=$2 and plugin_id in(select id from plugins where organization_id=(select id from organizations order by created_at limit 1)) for update"
    )))
    .bind(token_id)
    .bind(plugin_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database)?
    .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "找不到插件 Token"))
}

pub async fn list_tokens(pool: &PgPool, plugin_id: Uuid) -> Result<Vec<PluginToken>, ApiError> {
    sqlx::query_as::<_, PluginToken>(lt_core::sql::audited_dynamic(format!(
        "select {TOKEN_COLUMNS} from plugin_api_tokens where plugin_id=$1 and plugin_id in(select id from plugins where organization_id=(select id from organizations order by created_at limit 1)) order by created_at desc"
    )))
    .bind(plugin_id)
    .fetch_all(pool)
    .await
    .map_err(database)
}

pub async fn revoke_token(
    pool: &PgPool,
    plugin_id: Uuid,
    token_id: Uuid,
    actor_id: Uuid,
) -> Result<(), ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    revoke_token_in_tx(&mut tx, plugin_id, token_id, actor_id).await?;
    tx.commit().await.map_err(database)
}

pub async fn revoke_token_in_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    plugin_id: Uuid,
    token_id: Uuid,
    actor_id: Uuid,
) -> Result<(), ApiError> {
    let exists: bool = sqlx::query_scalar("select exists(select 1 from plugin_api_tokens where id=$1 and plugin_id=$2 and plugin_id in(select id from plugins where organization_id=(select id from organizations order by created_at limit 1)))")
        .bind(token_id)
        .bind(plugin_id)
        .fetch_one(&mut **tx)
        .await
        .map_err(database)?;
    if !exists {
        return Err(ApiError::new(ErrorCode::NotFound, "找不到插件 Token"));
    }
    sqlx::query("select plugin_revoke_token($1,$2)")
        .bind(token_id)
        .bind(actor_id)
        .execute(&mut **tx)
        .await
        .map_err(database)?;
    Ok(())
}

pub async fn list_deliveries(
    pool: &PgPool,
    query: &DeliveryQuery,
) -> Result<Page<WebhookDelivery>, ApiError> {
    let (page, page_size, offset) = pagination(query.page, query.page_size);
    if let Some(status) = query.status.as_deref() {
        if !["pending", "delivered", "failed", "dead_letter"].contains(&status) {
            return Err(validation("status", "派送狀態篩選值不正確"));
        }
    }
    let total = sqlx::query_scalar("select count(*) from webhook_deliveries d join plugins p on p.id=d.plugin_id where p.organization_id=(select id from organizations order by created_at limit 1) and ($1::text is null or d.status=$1) and ($2::text is null or d.event_type=$2)")
        .bind(&query.status)
        .bind(&query.event_type)
        .fetch_one(pool)
        .await
        .map_err(database)?;
    let items = sqlx::query_as::<_, WebhookDelivery>(lt_core::sql::audited_dynamic(format!(
        "select {DELIVERY_COLUMNS} from webhook_deliveries d join plugins p on p.id=d.plugin_id where p.organization_id=(select id from organizations order by created_at limit 1) and ($1::text is null or d.status=$1) and ($2::text is null or d.event_type=$2) order by d.created_at desc,d.id limit $3 offset $4"
    )))
    .bind(&query.status)
    .bind(&query.event_type)
    .bind(page_size)
    .bind(offset)
    .fetch_all(pool)
    .await
    .map_err(database)?;
    Ok(Page::new(items, total, page, page_size))
}

pub async fn get_delivery(pool: &PgPool, id: Uuid) -> Result<WebhookDelivery, ApiError> {
    sqlx::query_as::<_, WebhookDelivery>(lt_core::sql::audited_dynamic(format!(
        "select {DELIVERY_COLUMNS} from webhook_deliveries d join plugins p on p.id=d.plugin_id where d.id=$1 and p.organization_id=(select id from organizations order by created_at limit 1)"
    )))
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(database)?
    .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "找不到派送紀錄"))
}

pub async fn get_delivery_for_update(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
) -> Result<WebhookDelivery, ApiError> {
    sqlx::query_as::<_, WebhookDelivery>(lt_core::sql::audited_dynamic(format!(
        "select {DELIVERY_COLUMNS} from webhook_deliveries d join plugins p on p.id=d.plugin_id where d.id=$1 and p.organization_id=(select id from organizations order by created_at limit 1) for update of d"
    )))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database)?
    .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "找不到派送紀錄"))
}

pub async fn resend_delivery(
    pool: &PgPool,
    id: Uuid,
    actor_id: Uuid,
) -> Result<WebhookDelivery, ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    let delivery = resend_delivery_in_tx(&mut tx, id, actor_id).await?;
    tx.commit().await.map_err(database)?;
    Ok(delivery)
}

pub async fn resend_delivery_in_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
    actor_id: Uuid,
) -> Result<WebhookDelivery, ApiError> {
    get_delivery_for_update(tx, id).await?;
    sqlx::query("select plugin_resend_delivery($1,$2)")
        .bind(id)
        .bind(actor_id)
        .execute(&mut **tx)
        .await
        .map_err(database)?;
    get_delivery_for_update(tx, id).await
}

pub async fn resend_batch(
    pool: &PgPool,
    ids: &[Uuid],
    actor_id: Uuid,
) -> Result<Vec<WebhookDelivery>, ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    let result = resend_batch_in_tx(&mut tx, ids, actor_id).await?;
    tx.commit().await.map_err(database)?;
    Ok(result)
}

pub async fn resend_batch_in_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    ids: &[Uuid],
    actor_id: Uuid,
) -> Result<Vec<WebhookDelivery>, ApiError> {
    if ids.is_empty() || ids.len() > 100 {
        return Err(validation("ids", "批次重送必須為 1 至 100 筆"));
    }
    let unique = ids.iter().collect::<std::collections::BTreeSet<_>>();
    if unique.len() != ids.len() {
        return Err(validation("ids", "批次重送 ID 不可重複"));
    }
    let mut result = Vec::with_capacity(ids.len());
    for id in ids {
        result.push(resend_delivery_in_tx(tx, *id, actor_id).await?);
    }
    Ok(result)
}

pub fn event_views() -> Vec<EventSchemaView> {
    EVENT_TYPES
        .iter()
        .filter_map(|event_type| {
            let value = event_schema(event_type)?;
            Some(EventSchemaView {
                event_type: (*event_type).to_string(),
                version: "v1".to_string(),
                schema: value["schema"].clone(),
            })
        })
        .collect()
}

pub fn scope_views() -> &'static [&'static str] {
    PLUGIN_SCOPES
}

pub fn merge_custom_fields(current: &Value, patch: &Value) -> Result<Value, ApiError> {
    let (Some(current), Some(patch)) = (current.as_object(), patch.as_object()) else {
        return Err(validation(
            "custom_fields",
            "custom_fields 必須是 JSON object",
        ));
    };
    let mut merged = current.clone();
    for (key, value) in patch {
        if key.len() > 100 || key.trim().is_empty() {
            return Err(validation(
                "custom_fields",
                "欄位 key 不可為空且最多 100 字",
            ));
        }
        merged.insert(key.clone(), value.clone());
    }
    Ok(Value::Object(merged))
}

pub fn expiration_is_valid(value: DateTime<Utc>) -> bool {
    value > Utc::now()
}
