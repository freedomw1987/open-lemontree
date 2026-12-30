//! PostgreSQL repository：商品／客戶 CRUD、動態篩選、Schema CRUD 與同事務 Outbox。

use chrono::{DateTime, NaiveDate, Utc};
use lt_core::{ApiError, ErrorCode, ErrorDetail};
use lt_events::envelope::EventEnvelope;
use rust_decimal::Decimal;
use serde_json::{json, Value};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::models::*;
use crate::validation;

const PRODUCT_COLUMNS: &str = "id, organization_id, sku, barcode, name, price, currency, unit, custom_fields, is_active, deactivated_at, created_at, updated_at";
const CLIENT_COLUMNS: &str = "id, organization_id, code, name, contact_name, phone, email, address, custom_fields, is_active, deactivated_at, created_at, updated_at";
const DEFINITION_COLUMNS: &str = "id, organization_id, entity, key, label, field_type, enum_options, required, default_value, filterable, show_in_pos, enabled, sort_order, created_at, updated_at";

/// 條碼查詢唯一 SQL 真相；測試以同一字串執行 EXPLAIN ANALYZE，防止查詢計劃漂移。
pub const PRODUCT_BY_BARCODE_SQL: &str = "select id, organization_id, sku, barcode, name, price, currency, unit, custom_fields, is_active, deactivated_at, created_at, updated_at from products where organization_id = (select id from organizations order by created_at limit 1) and barcode = $1";

/// 固定 SQL 片段與綁定參數的集中審計入口；不把用戶輸入拼接進 SQL。
macro_rules! audited {
    ($($arg:tt)*) => { lt_core::sql::audited_dynamic(format!($($arg)*)) };
}

#[derive(Debug, sqlx::FromRow)]
struct ProductRow {
    id: Uuid,
    organization_id: Uuid,
    sku: String,
    barcode: String,
    name: String,
    price: Decimal,
    currency: String,
    unit: String,
    custom_fields: Value,
    is_active: bool,
    deactivated_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(Debug, sqlx::FromRow)]
struct ClientRow {
    id: Uuid,
    organization_id: Uuid,
    code: String,
    name: String,
    contact_name: String,
    phone: String,
    email: String,
    address: String,
    custom_fields: Value,
    is_active: bool,
    deactivated_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

fn product_model(row: ProductRow, definitions: &[CustomFieldDefinition]) -> Product {
    Product {
        id: row.id,
        organization_id: row.organization_id,
        sku: row.sku,
        barcode: row.barcode,
        name: row.name,
        price: row.price,
        currency: row.currency,
        unit: row.unit,
        custom_field_displays: validation::displays(&row.custom_fields, definitions, false),
        pos_custom_field_displays: validation::displays(&row.custom_fields, definitions, true),
        custom_fields: row.custom_fields,
        is_active: row.is_active,
        deactivated_at: row.deactivated_at,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}

fn client_model(row: ClientRow, definitions: &[CustomFieldDefinition]) -> Client {
    Client {
        id: row.id,
        organization_id: row.organization_id,
        code: row.code,
        name: row.name,
        contact_name: row.contact_name,
        phone: row.phone,
        email: row.email,
        address: row.address,
        custom_field_displays: validation::displays(&row.custom_fields, definitions, false),
        pos_custom_field_displays: validation::displays(&row.custom_fields, definitions, true),
        custom_fields: row.custom_fields,
        is_active: row.is_active,
        deactivated_at: row.deactivated_at,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}

fn database(error: sqlx::Error) -> ApiError {
    if let Some(db) = error.as_database_error() {
        if db.code().as_deref() == Some("23505") {
            let (code, field, message) = match db.constraint() {
                Some("products_organization_sku_key") => (
                    ErrorCode::CatalogSkuConflict,
                    "sku",
                    "SKU 已存在，請使用唯一 SKU",
                ),
                Some("products_organization_barcode_key") => (
                    ErrorCode::CatalogBarcodeConflict,
                    "barcode",
                    "條碼已存在，請使用唯一條碼",
                ),
                _ => (
                    ErrorCode::Conflict,
                    "code",
                    "客戶編號或 Custom Field key 已存在",
                ),
            };
            return ApiError::new(code, message).with_detail(ErrorDetail::new(field, message));
        }
    }
    tracing::error!(%error, "catalog 資料庫操作失敗");
    ApiError::new(ErrorCode::InternalError, "資料庫操作失敗，請稍候重試")
}

fn not_found(entity: &str) -> ApiError {
    ApiError::new(ErrorCode::NotFound, format!("找不到指定{entity}"))
}

async fn organization_id(executor: impl sqlx::PgExecutor<'_>) -> Result<Uuid, ApiError> {
    sqlx::query_scalar("select id from organizations order by created_at limit 1")
        .fetch_optional(executor)
        .await
        .map_err(database)?
        .ok_or_else(|| {
            validation::validation_error(vec![ErrorDetail::new("organization", "系統尚未初始化")])
        })
}

async fn definitions_for(
    executor: impl sqlx::PgExecutor<'_>,
    entity: &str,
    enabled_only: bool,
) -> Result<Vec<CustomFieldDefinition>, ApiError> {
    sqlx::query_as(audited!(
        "select {DEFINITION_COLUMNS} from custom_field_definitions where organization_id = (select id from organizations order by created_at limit 1) and entity = $1 and ($2 = false or enabled) order by sort_order, key"
    ))
    .bind(entity)
    .bind(enabled_only)
    .fetch_all(executor)
    .await
    .map_err(database)
}

async fn append_event(
    tx: &mut Transaction<'_, Postgres>,
    event_type: &str,
    actor_id: Uuid,
    payload: Value,
) -> Result<(), ApiError> {
    // M03 是組織層主數據：store_id 必為 NULL，不假裝有門店／倉庫 scope。
    let envelope = EventEnvelope::new(event_type, payload, None, Some(&actor_id.to_string()));
    let event_id = Uuid::parse_str(&envelope.event_id).map_err(|error| {
        ApiError::new(ErrorCode::InternalError, format!("事件 ID 失敗：{error}"))
    })?;
    let occurred_at = DateTime::parse_from_rfc3339(&envelope.occurred_at)
        .map_err(|error| ApiError::new(ErrorCode::InternalError, format!("事件時間失敗：{error}")))?
        .with_timezone(&Utc);
    sqlx::query(
        "insert into outbox_events (event_id, event_type, schema_version, occurred_at, store_id, actor_id, payload) values ($1, $2, $3, $4, null, $5, $6)",
    )
    .bind(event_id)
    .bind(&envelope.event_type)
    .bind(&envelope.schema_version)
    .bind(occurred_at)
    .bind(actor_id)
    .bind(&envelope.payload)
    .execute(&mut **tx)
    .await
    .map_err(database)?;
    Ok(())
}

pub async fn get_product(pool: &PgPool, id: Uuid) -> Result<Product, ApiError> {
    let row = sqlx::query_as::<_, ProductRow>(audited!(
        "select {PRODUCT_COLUMNS} from products where id = $1 and organization_id = (select id from organizations order by created_at limit 1)"
    ))
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(database)?
    .ok_or_else(|| not_found("商品"))?;
    let definitions = definitions_for(pool, "product", false).await?;
    Ok(product_model(row, &definitions))
}

pub async fn get_product_for_update(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
) -> Result<Product, ApiError> {
    let row = sqlx::query_as::<_, ProductRow>(audited!(
        "select {PRODUCT_COLUMNS} from products where id = $1 and organization_id = (select id from organizations order by created_at limit 1) for update"
    ))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database)?
    .ok_or_else(|| not_found("商品"))?;
    let definitions = definitions_for(&mut **tx, "product", false).await?;
    Ok(product_model(row, &definitions))
}

pub async fn product_by_barcode(pool: &PgPool, barcode: &str) -> Result<Product, ApiError> {
    let row = sqlx::query_as::<_, ProductRow>(PRODUCT_BY_BARCODE_SQL)
        .bind(barcode.trim())
        .fetch_optional(pool)
        .await
        .map_err(database)?
        .ok_or_else(|| not_found("條碼對應商品"))?;
    let definitions = definitions_for(pool, "product", false).await?;
    Ok(product_model(row, &definitions))
}

struct CustomFilter {
    sql: &'static str,
    key: String,
    value: Value,
}

fn custom_filter(
    query: &CatalogListQuery,
    definitions: &[CustomFieldDefinition],
) -> Result<Option<CustomFilter>, ApiError> {
    match (&query.filter_key, &query.filter_value) {
        (None, None) => Ok(None),
        (Some(key), Some(raw)) => {
            let definition = definitions
                .iter()
                .find(|definition| {
                    definition.enabled && definition.filterable && definition.key == *key
                })
                .ok_or_else(|| {
                    validation::validation_error(vec![ErrorDetail::new(
                        "filter_key",
                        "篩選欄位未註冊、已停用或未啟用 filterable",
                    )])
                })?;
            let (sql, value) = match definition.field_type.as_str() {
                "number" => {
                    raw.parse::<Decimal>().map_err(|_| {
                        validation::validation_error(vec![ErrorDetail::new(
                            "filter_value",
                            "數值篩選值格式不正確",
                        )])
                    })?;
                    (
                        " and (custom_fields ->> $5)::numeric = ($6::jsonb #>> '{}')::numeric",
                        Value::String(raw.clone()),
                    )
                }
                "date" => {
                    NaiveDate::parse_from_str(raw, "%Y-%m-%d").map_err(|_| {
                        validation::validation_error(vec![ErrorDetail::new(
                            "filter_value",
                            "日期篩選值必須是 YYYY-MM-DD",
                        )])
                    })?;
                    (
                        " and (custom_fields ->> $5)::date = ($6::jsonb #>> '{}')::date",
                        Value::String(raw.clone()),
                    )
                }
                "boolean" => {
                    let value = raw.parse::<bool>().map_err(|_| {
                        validation::validation_error(vec![ErrorDetail::new(
                            "filter_value",
                            "布林篩選值只允許 true／false",
                        )])
                    })?;
                    (
                        " and custom_fields @> jsonb_build_object($5::text, $6::jsonb)",
                        Value::Bool(value),
                    )
                }
                "string" | "enum" => (
                    " and custom_fields @> jsonb_build_object($5::text, $6::jsonb)",
                    Value::String(raw.clone()),
                ),
                _ => {
                    return Err(validation::validation_error(vec![ErrorDetail::new(
                        "filter_key",
                        "不支援的欄位型別",
                    )]))
                }
            };
            Ok(Some(CustomFilter {
                sql,
                key: key.clone(),
                value,
            }))
        }
        _ => Err(validation::validation_error(vec![ErrorDetail::new(
            "filter_key",
            "filter_key 與 filter_value 必須同時提供",
        )])),
    }
}

pub async fn list_products(
    pool: &PgPool,
    query: &CatalogListQuery,
) -> Result<Page<Product>, ApiError> {
    let (q, barcode, status, page, page_size) = query.normalized();
    let pattern = format!("%{q}%");
    let definitions = definitions_for(pool, "product", false).await?;
    let filter = custom_filter(query, &definitions)?;
    let base = " from products where organization_id = (select id from organizations order by created_at limit 1) and ($1 = '' or lower(sku) like $2 or lower(name) like $2 or lower(barcode) like $2) and ($3 = '' or barcode = $3) and ($4::boolean is null or is_active = $4)";
    let condition = filter.as_ref().map_or("", |filter| filter.sql);
    let total = if let Some(filter) = &filter {
        sqlx::query_scalar(lt_core::sql::audited_dynamic(format!(
            "select count(*){base}{condition}"
        )))
        .bind(&q)
        .bind(&pattern)
        .bind(&barcode)
        .bind(status)
        .bind(&filter.key)
        .bind(&filter.value)
        .fetch_one(pool)
        .await
        .map_err(database)?
    } else {
        sqlx::query_scalar(lt_core::sql::audited_dynamic(format!(
            "select count(*){base}"
        )))
        .bind(&q)
        .bind(&pattern)
        .bind(&barcode)
        .bind(status)
        .fetch_one(pool)
        .await
        .map_err(database)?
    };
    let rows = if let Some(filter) = &filter {
        sqlx::query_as::<_, ProductRow>(lt_core::sql::audited_dynamic(format!(
            "select {PRODUCT_COLUMNS}{base}{condition} order by id limit $7 offset $8"
        )))
        .bind(&q)
        .bind(&pattern)
        .bind(&barcode)
        .bind(status)
        .bind(&filter.key)
        .bind(&filter.value)
        .bind(page_size)
        .bind((page - 1) * page_size)
        .fetch_all(pool)
        .await
        .map_err(database)?
    } else {
        sqlx::query_as::<_, ProductRow>(lt_core::sql::audited_dynamic(format!(
            "select {PRODUCT_COLUMNS}{base} order by id limit $5 offset $6"
        )))
        .bind(&q)
        .bind(&pattern)
        .bind(&barcode)
        .bind(status)
        .bind(page_size)
        .bind((page - 1) * page_size)
        .fetch_all(pool)
        .await
        .map_err(database)?
    };
    let items = rows
        .into_iter()
        .map(|row| product_model(row, &definitions))
        .collect();
    Ok(Page::new(items, total, page, page_size))
}

pub async fn create_product(
    pool: &PgPool,
    input: &CreateProduct,
    actor_id: Uuid,
) -> Result<Product, ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    let product = create_product_in_tx(&mut tx, input, actor_id).await?;
    tx.commit().await.map_err(database)?;
    Ok(product)
}

pub async fn create_product_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &CreateProduct,
    actor_id: Uuid,
) -> Result<Product, ApiError> {
    validation::create_product_basics(input)?;
    let organization_id = organization_id(&mut **tx).await?;
    let enabled = definitions_for(&mut **tx, "product", true).await?;
    let custom_fields = validation::normalize_custom_fields(&input.custom_fields, &enabled)?;
    let row = sqlx::query_as::<_, ProductRow>(audited!(
        "insert into products (id, organization_id, sku, barcode, name, price, currency, unit, custom_fields) values ($1, $2, $3, $4, $5, $6, $7, $8, $9) returning {PRODUCT_COLUMNS}"
    ))
    .bind(Uuid::new_v4()).bind(organization_id).bind(input.sku.trim()).bind(input.barcode.trim()).bind(input.name.trim()).bind(input.price).bind(input.currency.trim().to_uppercase()).bind(input.unit.trim()).bind(&custom_fields)
    .fetch_one(&mut **tx).await.map_err(database)?;
    let definitions = definitions_for(&mut **tx, "product", false).await?;
    let product = product_model(row, &definitions);
    append_event(
        tx,
        "product.created",
        actor_id,
        serde_json::to_value(&product).unwrap(),
    )
    .await?;
    Ok(product)
}

pub async fn update_product(
    pool: &PgPool,
    id: Uuid,
    input: &UpdateProduct,
    actor_id: Uuid,
) -> Result<Product, ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    let product = update_product_in_tx(&mut tx, id, input, actor_id).await?;
    tx.commit().await.map_err(database)?;
    Ok(product)
}

pub async fn update_product_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
    input: &UpdateProduct,
    actor_id: Uuid,
) -> Result<Product, ApiError> {
    validation::update_product_basics(input)?;
    let enabled = definitions_for(&mut **tx, "product", true).await?;
    let custom_fields = validation::normalize_custom_fields(&input.custom_fields, &enabled)?;
    let row = sqlx::query_as::<_, ProductRow>(audited!(
        "update products set sku = $2, barcode = $3, name = $4, price = $5, currency = $6, unit = $7, custom_fields = $8, is_active = $9, deactivated_at = case when $9 then null else coalesce(deactivated_at, now()) end, updated_at = now() where id = $1 and organization_id = (select id from organizations order by created_at limit 1) returning {PRODUCT_COLUMNS}"
    ))
    .bind(id).bind(input.sku.trim()).bind(input.barcode.trim()).bind(input.name.trim()).bind(input.price).bind(input.currency.trim().to_uppercase()).bind(input.unit.trim()).bind(&custom_fields).bind(input.is_active)
    .fetch_optional(&mut **tx).await.map_err(database)?.ok_or_else(|| not_found("商品"))?;
    let definitions = definitions_for(&mut **tx, "product", false).await?;
    let product = product_model(row, &definitions);
    append_event(
        tx,
        "product.updated",
        actor_id,
        serde_json::to_value(&product).unwrap(),
    )
    .await?;
    Ok(product)
}

pub async fn deactivate_product(pool: &PgPool, id: Uuid, actor_id: Uuid) -> Result<(), ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    deactivate_product_in_tx(&mut tx, id, actor_id).await?;
    tx.commit().await.map_err(database)
}

pub async fn deactivate_product_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
    actor_id: Uuid,
) -> Result<Product, ApiError> {
    let row = sqlx::query_as::<_, ProductRow>(audited!(
        "update products set is_active = false, deactivated_at = coalesce(deactivated_at, now()), updated_at = now() where id = $1 and organization_id = (select id from organizations order by created_at limit 1) returning {PRODUCT_COLUMNS}"
    ))
    .bind(id).fetch_optional(&mut **tx).await.map_err(database)?.ok_or_else(|| not_found("商品"))?;
    let definitions = definitions_for(&mut **tx, "product", false).await?;
    let product = product_model(row, &definitions);
    append_event(
        tx,
        "product.deactivated",
        actor_id,
        serde_json::to_value(&product).unwrap(),
    )
    .await?;
    Ok(product)
}

pub async fn get_client(pool: &PgPool, id: Uuid) -> Result<Client, ApiError> {
    let row = sqlx::query_as::<_, ClientRow>(audited!(
        "select {CLIENT_COLUMNS} from clients where id = $1 and organization_id = (select id from organizations order by created_at limit 1)"
    ))
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(database)?
    .ok_or_else(|| not_found("客戶"))?;
    let definitions = definitions_for(pool, "client", false).await?;
    Ok(client_model(row, &definitions))
}

pub async fn get_client_for_update(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
) -> Result<Client, ApiError> {
    let row = sqlx::query_as::<_, ClientRow>(audited!(
        "select {CLIENT_COLUMNS} from clients where id = $1 and organization_id = (select id from organizations order by created_at limit 1) for update"
    ))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database)?
    .ok_or_else(|| not_found("客戶"))?;
    let definitions = definitions_for(&mut **tx, "client", false).await?;
    Ok(client_model(row, &definitions))
}

pub async fn list_clients(
    pool: &PgPool,
    query: &CatalogListQuery,
) -> Result<Page<Client>, ApiError> {
    let (q, code, status, page, page_size) = query.normalized();
    let pattern = format!("%{q}%");
    let definitions = definitions_for(pool, "client", false).await?;
    let filter = custom_filter(query, &definitions)?;
    let base = " from clients where organization_id = (select id from organizations order by created_at limit 1) and ($1 = '' or lower(code) like $2 or lower(name) like $2 or lower(contact_name) like $2 or lower(phone) like $2 or lower(email) like $2) and ($3 = '' or code = $3) and ($4::boolean is null or is_active = $4)";
    let condition = filter.as_ref().map_or("", |filter| filter.sql);
    let total = if let Some(filter) = &filter {
        sqlx::query_scalar(lt_core::sql::audited_dynamic(format!(
            "select count(*){base}{condition}"
        )))
        .bind(&q)
        .bind(&pattern)
        .bind(&code)
        .bind(status)
        .bind(&filter.key)
        .bind(&filter.value)
        .fetch_one(pool)
        .await
        .map_err(database)?
    } else {
        sqlx::query_scalar(lt_core::sql::audited_dynamic(format!(
            "select count(*){base}"
        )))
        .bind(&q)
        .bind(&pattern)
        .bind(&code)
        .bind(status)
        .fetch_one(pool)
        .await
        .map_err(database)?
    };
    let rows = if let Some(filter) = &filter {
        sqlx::query_as::<_, ClientRow>(lt_core::sql::audited_dynamic(format!(
            "select {CLIENT_COLUMNS}{base}{condition} order by id limit $7 offset $8"
        )))
        .bind(&q)
        .bind(&pattern)
        .bind(&code)
        .bind(status)
        .bind(&filter.key)
        .bind(&filter.value)
        .bind(page_size)
        .bind((page - 1) * page_size)
        .fetch_all(pool)
        .await
        .map_err(database)?
    } else {
        sqlx::query_as::<_, ClientRow>(lt_core::sql::audited_dynamic(format!(
            "select {CLIENT_COLUMNS}{base} order by id limit $5 offset $6"
        )))
        .bind(&q)
        .bind(&pattern)
        .bind(&code)
        .bind(status)
        .bind(page_size)
        .bind((page - 1) * page_size)
        .fetch_all(pool)
        .await
        .map_err(database)?
    };
    let items = rows
        .into_iter()
        .map(|row| client_model(row, &definitions))
        .collect();
    Ok(Page::new(items, total, page, page_size))
}

pub async fn create_client(
    pool: &PgPool,
    input: &CreateClient,
    actor_id: Uuid,
) -> Result<Client, ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    let client = create_client_in_tx(&mut tx, input, actor_id).await?;
    tx.commit().await.map_err(database)?;
    Ok(client)
}

pub async fn create_client_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &CreateClient,
    actor_id: Uuid,
) -> Result<Client, ApiError> {
    validation::create_client_basics(input)?;
    let organization_id = organization_id(&mut **tx).await?;
    let enabled = definitions_for(&mut **tx, "client", true).await?;
    let custom_fields = validation::normalize_custom_fields(&input.custom_fields, &enabled)?;
    let row = sqlx::query_as::<_, ClientRow>(audited!(
        "insert into clients (id, organization_id, code, name, contact_name, phone, email, address, custom_fields) values ($1, $2, $3, $4, $5, $6, $7, $8, $9) returning {CLIENT_COLUMNS}"
    ))
    .bind(Uuid::new_v4()).bind(organization_id).bind(input.code.trim()).bind(input.name.trim()).bind(input.contact_name.trim()).bind(input.phone.trim()).bind(input.email.trim()).bind(input.address.trim()).bind(&custom_fields)
    .fetch_one(&mut **tx).await.map_err(database)?;
    let definitions = definitions_for(&mut **tx, "client", false).await?;
    let client = client_model(row, &definitions);
    append_event(
        tx,
        "client.created",
        actor_id,
        serde_json::to_value(&client).unwrap(),
    )
    .await?;
    Ok(client)
}

pub async fn update_client(
    pool: &PgPool,
    id: Uuid,
    input: &UpdateClient,
    actor_id: Uuid,
) -> Result<Client, ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    let client = update_client_in_tx(&mut tx, id, input, actor_id).await?;
    tx.commit().await.map_err(database)?;
    Ok(client)
}

pub async fn update_client_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
    input: &UpdateClient,
    actor_id: Uuid,
) -> Result<Client, ApiError> {
    validation::update_client_basics(input)?;
    let enabled = definitions_for(&mut **tx, "client", true).await?;
    let custom_fields = validation::normalize_custom_fields(&input.custom_fields, &enabled)?;
    let row = sqlx::query_as::<_, ClientRow>(audited!(
        "update clients set code = $2, name = $3, contact_name = $4, phone = $5, email = $6, address = $7, custom_fields = $8, is_active = $9, deactivated_at = case when $9 then null else coalesce(deactivated_at, now()) end, updated_at = now() where id = $1 and organization_id = (select id from organizations order by created_at limit 1) returning {CLIENT_COLUMNS}"
    ))
    .bind(id).bind(input.code.trim()).bind(input.name.trim()).bind(input.contact_name.trim()).bind(input.phone.trim()).bind(input.email.trim()).bind(input.address.trim()).bind(&custom_fields).bind(input.is_active)
    .fetch_optional(&mut **tx).await.map_err(database)?.ok_or_else(|| not_found("客戶"))?;
    let definitions = definitions_for(&mut **tx, "client", false).await?;
    let client = client_model(row, &definitions);
    append_event(
        tx,
        "client.updated",
        actor_id,
        serde_json::to_value(&client).unwrap(),
    )
    .await?;
    Ok(client)
}

pub async fn deactivate_client(pool: &PgPool, id: Uuid, actor_id: Uuid) -> Result<(), ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    deactivate_client_in_tx(&mut tx, id, actor_id).await?;
    tx.commit().await.map_err(database)
}

pub async fn deactivate_client_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
    actor_id: Uuid,
) -> Result<Client, ApiError> {
    let row = sqlx::query_as::<_, ClientRow>(audited!(
        "update clients set is_active = false, deactivated_at = coalesce(deactivated_at, now()), updated_at = now() where id = $1 and organization_id = (select id from organizations order by created_at limit 1) returning {CLIENT_COLUMNS}"
    ))
    .bind(id).fetch_optional(&mut **tx).await.map_err(database)?.ok_or_else(|| not_found("客戶"))?;
    let definitions = definitions_for(&mut **tx, "client", false).await?;
    let client = client_model(row, &definitions);
    append_event(
        tx,
        "client.deactivated",
        actor_id,
        serde_json::to_value(&client).unwrap(),
    )
    .await?;
    Ok(client)
}

pub async fn get_custom_field(pool: &PgPool, id: Uuid) -> Result<CustomFieldDefinition, ApiError> {
    sqlx::query_as(audited!(
        "select {DEFINITION_COLUMNS} from custom_field_definitions where id = $1 and organization_id = (select id from organizations order by created_at limit 1)"
    ))
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(database)?
    .ok_or_else(|| not_found("自定義欄位 Schema"))
}

pub async fn get_custom_field_for_update(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
) -> Result<CustomFieldDefinition, ApiError> {
    sqlx::query_as(audited!(
        "select {DEFINITION_COLUMNS} from custom_field_definitions where id = $1 and organization_id = (select id from organizations order by created_at limit 1) for update"
    ))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database)?
    .ok_or_else(|| not_found("自定義欄位 Schema"))
}

pub async fn list_custom_fields(
    pool: &PgPool,
    query: &CatalogListQuery,
) -> Result<Page<CustomFieldDefinition>, ApiError> {
    let (q, _, status, page, page_size) = query.normalized();
    let pattern = format!("%{q}%");
    let entity = query.entity.clone().unwrap_or_default();
    let total = sqlx::query_scalar("select count(*) from custom_field_definitions where organization_id = (select id from organizations order by created_at limit 1) and ($1 = '' or lower(key) like $2 or lower(label) like $2) and ($3 = '' or entity = $3) and ($4::boolean is null or enabled = $4)")
        .bind(&q).bind(&pattern).bind(&entity).bind(status).fetch_one(pool).await.map_err(database)?;
    let items = sqlx::query_as(audited!("select {DEFINITION_COLUMNS} from custom_field_definitions where organization_id = (select id from organizations order by created_at limit 1) and ($1 = '' or lower(key) like $2 or lower(label) like $2) and ($3 = '' or entity = $3) and ($4::boolean is null or enabled = $4) order by entity, sort_order, key limit $5 offset $6"))
        .bind(&q).bind(&pattern).bind(&entity).bind(status).bind(page_size).bind((page - 1) * page_size).fetch_all(pool).await.map_err(database)?;
    Ok(Page::new(items, total, page, page_size))
}

async fn ensure_filter_index(
    tx: &mut Transaction<'_, Postgres>,
    definition: &CustomFieldDefinition,
) -> Result<(), ApiError> {
    if !definition.filterable || !matches!(definition.field_type.as_str(), "number" | "date") {
        return Ok(());
    }
    let table = if definition.entity == "product" {
        "products"
    } else {
        "clients"
    };
    let index = format!("catalog_cf_{}_btree", definition.id.simple());
    // key 已由產品碼限制為小寫字母／數字／底線；index identifier 由 UUID 生成，無用戶 SQL 注入面。
    let cast = if definition.field_type == "number" {
        "numeric"
    } else {
        "date"
    };
    let sql = format!(
        "create index if not exists \"{index}\" on {table} (((custom_fields ->> '{}')::{cast}))",
        definition.key
    );
    sqlx::query(lt_core::sql::audited_dynamic(sql))
        .execute(&mut **tx)
        .await
        .map_err(database)?;
    Ok(())
}

pub async fn create_custom_field(
    pool: &PgPool,
    input: &CustomFieldInput,
    actor_id: Uuid,
) -> Result<CustomFieldDefinition, ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    let definition = create_custom_field_in_tx(&mut tx, input, actor_id).await?;
    tx.commit().await.map_err(database)?;
    Ok(definition)
}

pub async fn create_custom_field_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &CustomFieldInput,
    actor_id: Uuid,
) -> Result<CustomFieldDefinition, ApiError> {
    validation::validate_definition(input)?;
    let organization_id = organization_id(&mut **tx).await?;
    let definition = sqlx::query_as::<_, CustomFieldDefinition>(audited!(
        "insert into custom_field_definitions (id, organization_id, entity, key, label, field_type, enum_options, required, default_value, filterable, show_in_pos, enabled, sort_order) values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13) returning {DEFINITION_COLUMNS}"
    ))
    .bind(Uuid::new_v4()).bind(organization_id).bind(&input.entity).bind(&input.key).bind(input.label.trim()).bind(&input.field_type).bind(&input.enum_options).bind(input.required).bind(&input.default_value).bind(input.filterable).bind(input.show_in_pos).bind(input.enabled).bind(input.sort_order)
    .fetch_one(&mut **tx).await.map_err(database)?;
    ensure_filter_index(tx, &definition).await?;
    let payload = event_definition_payload(&definition, "created");
    append_event(tx, "custom_field.created", actor_id, payload).await?;
    Ok(definition)
}

pub async fn update_custom_field(
    pool: &PgPool,
    id: Uuid,
    input: &CustomFieldInput,
    actor_id: Uuid,
) -> Result<CustomFieldDefinition, ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    let definition = update_custom_field_in_tx(&mut tx, id, input, actor_id).await?;
    tx.commit().await.map_err(database)?;
    Ok(definition)
}

pub async fn update_custom_field_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
    input: &CustomFieldInput,
    actor_id: Uuid,
) -> Result<CustomFieldDefinition, ApiError> {
    validation::validate_definition(input)?;
    let definition = sqlx::query_as::<_, CustomFieldDefinition>(audited!(
        "update custom_field_definitions set entity = $2, key = $3, label = $4, field_type = $5, enum_options = $6, required = $7, default_value = $8, filterable = $9, show_in_pos = $10, enabled = $11, sort_order = $12, updated_at = now() where id = $1 and organization_id = (select id from organizations order by created_at limit 1) returning {DEFINITION_COLUMNS}"
    ))
    .bind(id).bind(&input.entity).bind(&input.key).bind(input.label.trim()).bind(&input.field_type).bind(&input.enum_options).bind(input.required).bind(&input.default_value).bind(input.filterable).bind(input.show_in_pos).bind(input.enabled).bind(input.sort_order)
    .fetch_optional(&mut **tx).await.map_err(database)?.ok_or_else(|| not_found("自定義欄位 Schema"))?;
    ensure_filter_index(tx, &definition).await?;
    let payload = event_definition_payload(&definition, "updated");
    append_event(tx, "custom_field.updated", actor_id, payload).await?;
    Ok(definition)
}

pub async fn disable_custom_field(pool: &PgPool, id: Uuid, actor_id: Uuid) -> Result<(), ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    disable_custom_field_in_tx(&mut tx, id, actor_id).await?;
    tx.commit().await.map_err(database)
}

pub async fn disable_custom_field_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
    actor_id: Uuid,
) -> Result<CustomFieldDefinition, ApiError> {
    let definition = sqlx::query_as::<_, CustomFieldDefinition>(audited!(
        "update custom_field_definitions set enabled = false, updated_at = now() where id = $1 and organization_id = (select id from organizations order by created_at limit 1) returning {DEFINITION_COLUMNS}"
    ))
    .bind(id).fetch_optional(&mut **tx).await.map_err(database)?.ok_or_else(|| not_found("自定義欄位 Schema"))?;
    let payload = event_definition_payload(&definition, "disabled");
    append_event(tx, "custom_field.disabled", actor_id, payload).await?;
    Ok(definition)
}

fn event_definition_payload(definition: &CustomFieldDefinition, action: &str) -> Value {
    let mut payload = serde_json::to_value(definition).unwrap();
    payload
        .as_object_mut()
        .unwrap()
        .insert("action".into(), json!(action));
    payload
}
