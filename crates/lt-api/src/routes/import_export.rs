//! M03 標準 CSV／JSON Dry-Run、整批原子匯入、分頁匯出與官方範本。
//!
//! HTTP／編排在 lt-api；純解析與 CSV 格式化在 lt-catalog，避免依賴循環。
//! 期初庫存只呼叫 lt-inventory 的 `opening_balance_in_tx`，共用本 handler 的交易。

use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{Extension, Path, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{DateTime, Utc};
use lt_catalog::csv_io::{self, ImportFormat, RawRow};
use lt_catalog::models::{CreateClient, CreateProduct, CustomFieldDefinition};
use lt_catalog::validation;
use lt_core::{ApiError, ErrorCode};
use lt_events::EventEnvelope;
use lt_identity::AuthContext;
use lt_inventory::models::OpeningBalanceInput;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Number, Value};
use sqlx::{PgPool, Postgres, Transaction};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::state::AppState;

pub const MAX_IMPORT_BYTES: usize = 10 * 1024 * 1024;
const MAX_EXPORT_PAGE_SIZE: i64 = 1_000;
const MAX_PAGE: i64 = 1_000_000;
const MAX_DECIMAL: Decimal = Decimal::from_parts(1_000_000_000, 0, 0, false, 6);
const DATA_IMPORT: &str = "data:import";
const DATA_EXPORT: &str = "data:export";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dataset {
    Products,
    Clients,
    OpeningBalances,
}

impl Dataset {
    fn parse(value: &str) -> Result<Self, Response> {
        match value {
            "products" => Ok(Self::Products),
            "clients" => Ok(Self::Clients),
            "opening_balances" => Ok(Self::OpeningBalances),
            _ => Err(bad_request(
                "dataset 只允許 products、clients、opening_balances",
            )),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Products => "products",
            Self::Clients => "clients",
            Self::OpeningBalances => "opening_balances",
        }
    }

    fn entity(self) -> Option<&'static str> {
        match self {
            Self::Products => Some("product"),
            Self::Clients => Some("client"),
            Self::OpeningBalances => None,
        }
    }

    fn required_headers(self) -> &'static [&'static str] {
        match self {
            Self::Products => &["sku", "barcode", "name", "price", "currency", "unit"],
            Self::Clients => &["code", "name"],
            Self::OpeningBalances => &["product_sku", "warehouse_code", "quantity", "unit_cost"],
        }
    }
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ImportRowError {
    pub row_number: usize,
    pub field: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct DryRunReport {
    pub dataset: String,
    pub transaction_mode: String,
    pub total_rows: usize,
    pub importable_rows: usize,
    pub errors: Vec<ImportRowError>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ImportReport {
    pub dataset: String,
    pub transaction_mode: String,
    pub imported_rows: usize,
}

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct FormatQuery {
    /// csv（預設）或 json。
    pub format: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ExportQuery {
    /// csv（預設）或 json；每次回傳一個可直接重新匯入的完整檔。
    pub format: Option<String>,
    /// 1..=1,000,000。
    pub page: Option<i64>,
    /// 1..=1,000；防止無上限匯出耗盡記憶體。
    pub page_size: Option<i64>,
}

fn render(error: ApiError) -> Response {
    crate::error::render(error)
}

fn bad_request(message: impl Into<String>) -> Response {
    render(ApiError::new(ErrorCode::InvalidImport, message))
}

fn database(error: sqlx::Error) -> ApiError {
    if let Some(db) = error.as_database_error() {
        if db.code().as_deref() == Some("23505") {
            // LOW-4：不再宣告只屬 CRUD 的 SKU／BARCODE 專屬碼；匯入唯一鍵競態一律通用 CONFLICT。
            return ApiError::new(ErrorCode::Conflict, "唯一鍵衝突，整批已回滾");
        }
    }
    tracing::error!(%error, "import/export 資料庫操作失敗");
    ApiError::new(
        ErrorCode::InternalError,
        "匯入匯出資料庫操作失敗，整批已回滾",
    )
}

fn pool(state: &AppState) -> Result<&PgPool, Response> {
    state.db.as_ref().ok_or_else(|| {
        render(ApiError::new(
            ErrorCode::ServiceUnavailable,
            "資料庫尚未就緒",
        ))
    })
}

fn format_name(value: Option<&str>) -> Result<ImportFormat, Response> {
    match value.unwrap_or("csv") {
        "csv" => Ok(ImportFormat::Csv),
        "json" => Ok(ImportFormat::Json),
        _ => Err(bad_request("format 只允許 csv 或 json")),
    }
}

fn content_format(headers: &HeaderMap) -> Result<ImportFormat, Response> {
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    match content_type.as_str() {
        "text/csv" => Ok(ImportFormat::Csv),
        "application/json" => Ok(ImportFormat::Json),
        _ => Err(render(ApiError::new(
            ErrorCode::UnsupportedFormat,
            "Content-Type 必須是 text/csv 或 application/json（可附 charset=utf-8）",
        ))),
    }
}

fn precheck_content_length(headers: &HeaderMap) -> Result<(), Response> {
    let Some(value) = headers.get(header::CONTENT_LENGTH) else {
        return Ok(());
    };
    let length = value
        .to_str()
        .ok()
        .and_then(|text| text.parse::<u64>().ok())
        .ok_or_else(|| bad_request("Content-Length 格式錯誤"))?;
    if length > MAX_IMPORT_BYTES as u64 {
        return Err(render(ApiError::new(
            ErrorCode::PayloadTooLarge,
            format!("匯入檔不可超過 10 MiB（{MAX_IMPORT_BYTES} bytes），請分批"),
        )));
    }
    Ok(())
}

fn parse_error(error: csv_io::ParseError) -> Response {
    let code = match error.code {
        "INVALID_ENCODING" => ErrorCode::InvalidEncoding,
        "TOO_MANY_ROWS" => ErrorCode::TooManyRows,
        _ => ErrorCode::InvalidImport,
    };
    render(ApiError::new(code, error.message))
}

fn parse_import(
    dataset: Dataset,
    headers: &HeaderMap,
    payload: Result<Bytes, BytesRejection>,
) -> Result<csv_io::ParsedFile, Response> {
    // Header extractors 在 body extractor 前完成；已知超標在這裡直接 413，零 body poll。
    precheck_content_length(headers)?;
    let format = content_format(headers)?;
    let bytes = payload.map_err(|rejection| {
        if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
            render(ApiError::new(
                ErrorCode::PayloadTooLarge,
                "串流匯入超過 10 MiB 硬上限，已在 10 MiB 處停止讀取",
            ))
        } else {
            bad_request(format!("無法讀取匯入內容：{}", rejection.body_text()))
        }
    })?;
    let parsed = csv_io::parse(format, &bytes).map_err(parse_error)?;
    let headers = parsed.headers.iter().cloned().collect::<BTreeSet<_>>();
    for required in dataset.required_headers() {
        if !headers.contains(*required) {
            return Err(bad_request(format!("缺少必要欄名：{required}")));
        }
    }
    Ok(parsed)
}

async fn organization_id(executor: impl sqlx::PgExecutor<'_>) -> Result<Uuid, ApiError> {
    sqlx::query_scalar("select id from organizations order by created_at limit 1")
        .fetch_optional(executor)
        .await
        .map_err(database)?
        .ok_or_else(|| ApiError::new(ErrorCode::InvalidImport, "系統尚未初始化"))
}

async fn definitions(
    pool: &PgPool,
    organization_id: Uuid,
    dataset: Dataset,
) -> Result<Vec<CustomFieldDefinition>, ApiError> {
    let Some(entity) = dataset.entity() else {
        return Ok(Vec::new());
    };
    sqlx::query_as("select id, organization_id, entity, key, label, field_type, enum_options, required, default_value, filterable, show_in_pos, enabled, sort_order, created_at, updated_at from custom_field_definitions where organization_id = $1 and entity = $2 and enabled order by sort_order, key")
        .bind(organization_id).bind(entity).fetch_all(pool).await.map_err(database)
}

#[derive(Debug)]
struct OpeningRow {
    product_id: Uuid,
    warehouse_id: Uuid,
    quantity: Decimal,
    unit_cost: Decimal,
}

#[derive(Debug)]
enum ValidatedRow {
    Product(CreateProduct),
    Client(CreateClient),
    Opening(OpeningRow),
}

#[derive(Debug)]
struct ValidatedImport {
    rows: Vec<ValidatedRow>,
    report: DryRunReport,
}

fn value<'a>(row: &'a RawRow, field: &str) -> &'a str {
    row.values.get(field).map_or("", String::as_str)
}

fn row_error(row: &RawRow, field: &str, code: &str, message: impl Into<String>) -> ImportRowError {
    ImportRowError {
        row_number: row.row_number,
        field: field.to_string(),
        code: code.to_string(),
        message: message.into(),
    }
}

fn decimal(row: &RawRow, field: &str, errors: &mut Vec<ImportRowError>) -> Option<Decimal> {
    let raw = value(row, field).trim();
    if raw.is_empty() {
        errors.push(row_error(row, field, "required", "必填欄位不可為空"));
        return None;
    }
    let parsed = Decimal::from_str(raw).ok();
    let Some(parsed) = parsed else {
        errors.push(row_error(
            row,
            field,
            "invalid_decimal",
            "必須是十進位數字字串",
        ));
        return None;
    };
    if parsed.scale() > 4 {
        errors.push(row_error(row, field, "decimal_scale", "最多允許 4 位小數"));
    }
    if parsed.abs() >= MAX_DECIMAL {
        errors.push(row_error(
            row,
            field,
            "decimal_out_of_range",
            "數值超出 NUMERIC(19,4) 安全範圍",
        ));
    }
    if parsed < Decimal::ZERO {
        errors.push(row_error(
            row,
            field,
            "negative_decimal",
            "金額／數量不可為負數",
        ));
    }
    Some(parsed)
}

fn custom_values(
    row: &RawRow,
    definitions: &[CustomFieldDefinition],
) -> Result<Value, Vec<ImportRowError>> {
    let mut values = Map::new();
    let mut errors = Vec::new();
    for (key, raw) in &row.values {
        let Some(field) = key.strip_prefix("custom_fields.") else {
            continue;
        };
        let Some(definition) = definitions.iter().find(|item| item.key == field) else {
            errors.push(row_error(
                row,
                key,
                "custom_field",
                "Custom Field 未註冊或已停用",
            ));
            continue;
        };
        // CSV 空儲存格＝未提供值；四種型別都省略 key，與 JSON `{}` 及匯出空格語意一致。
        // required Schema 仍會在 normalize_custom_fields 以「缺值」規則報錯，不會靜默繞過必填。
        if raw.is_empty() {
            continue;
        }
        let parsed = match definition.field_type.as_str() {
            "number" => Number::from_str(raw)
                .map(Value::Number)
                .map_err(|_| "必須是合法數值"),
            "boolean" => match raw.as_str() {
                "true" => Ok(Value::Bool(true)),
                "false" => Ok(Value::Bool(false)),
                _ => Err("只允許 true 或 false"),
            },
            _ => Ok(Value::String(raw.clone())),
        };
        match parsed {
            Ok(parsed) => {
                values.insert(field.to_string(), parsed);
            }
            Err(message) => errors.push(row_error(row, key, "custom_field", message)),
        }
    }
    if errors.is_empty() {
        Ok(Value::Object(values))
    } else {
        Err(errors)
    }
}

fn append_validation_errors(row: &RawRow, error: ApiError, errors: &mut Vec<ImportRowError>) {
    if error.details().is_empty() {
        errors.push(row_error(row, "row", "validation", error.message()));
    }
    for detail in error.details() {
        errors.push(row_error(row, &detail.field, "validation", &detail.message));
    }
}

fn validate_custom_fields(
    row: &RawRow,
    input: &Value,
    definitions: &[CustomFieldDefinition],
    errors: &mut Vec<ImportRowError>,
) -> Value {
    match validation::normalize_custom_fields(input, definitions) {
        Ok(normalized) => normalized,
        Err(error) => {
            append_validation_errors(row, error, errors);
            Value::Object(Map::new())
        }
    }
}

async fn validate_products(
    pool: &PgPool,
    organization_id: Uuid,
    parsed: &csv_io::ParsedFile,
    definitions: &[CustomFieldDefinition],
) -> Result<(Vec<ValidatedRow>, Vec<ImportRowError>), ApiError> {
    let skus = parsed
        .rows
        .iter()
        .map(|row| value(row, "sku").trim().to_string())
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>();
    let barcodes = parsed
        .rows
        .iter()
        .map(|row| value(row, "barcode").trim().to_string())
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>();
    let existing = sqlx::query_as::<_, (String, String)>("select sku, barcode from products where organization_id = $1 and (sku = any($2) or barcode = any($3))")
        .bind(organization_id).bind(&skus).bind(&barcodes).fetch_all(pool).await.map_err(database)?;
    let existing_skus = existing
        .iter()
        .map(|row| row.0.clone())
        .collect::<BTreeSet<_>>();
    let existing_barcodes = existing
        .iter()
        .map(|row| row.1.clone())
        .collect::<BTreeSet<_>>();
    let mut seen_skus = BTreeSet::new();
    let mut seen_barcodes = BTreeSet::new();
    let mut rows = Vec::new();
    let mut errors = Vec::new();
    for raw in &parsed.rows {
        let before = errors.len();
        let sku = value(raw, "sku").trim();
        let barcode = value(raw, "barcode").trim();
        if !sku.is_empty() && (!seen_skus.insert(sku.to_string()) || existing_skus.contains(sku)) {
            errors.push(row_error(
                raw,
                "sku",
                "duplicate",
                "SKU 與現有資料或同批其他行重複",
            ));
        }
        if !barcode.is_empty()
            && (!seen_barcodes.insert(barcode.to_string()) || existing_barcodes.contains(barcode))
        {
            errors.push(row_error(
                raw,
                "barcode",
                "duplicate",
                "條碼與現有資料或同批其他行重複",
            ));
        }
        let price = decimal(raw, "price", &mut errors).unwrap_or(Decimal::ZERO);
        let custom = match custom_values(raw, definitions) {
            Ok(custom) => custom,
            Err(row_errors) => {
                errors.extend(row_errors);
                Value::Object(Map::new())
            }
        };
        let custom_fields = validate_custom_fields(raw, &custom, definitions, &mut errors);
        let input = CreateProduct {
            sku: sku.to_string(),
            barcode: barcode.to_string(),
            name: value(raw, "name").trim().to_string(),
            price,
            currency: value(raw, "currency").trim().to_uppercase(),
            unit: value(raw, "unit").trim().to_string(),
            custom_fields,
        };
        if let Err(error) = validation::create_product_basics(&input) {
            for detail in error.details() {
                let code = match (detail.field.as_str(), detail.message.contains("負數")) {
                    ("price", true) => "negative_decimal",
                    (_, _) if detail.message.contains("不可為空") => "required",
                    _ => "validation",
                };
                if detail.field == "price"
                    && code == "negative_decimal"
                    && errors[before..]
                        .iter()
                        .any(|item| item.row_number == raw.row_number && item.field == "price")
                {
                    continue;
                }
                errors.push(row_error(raw, &detail.field, code, &detail.message));
            }
        }
        if errors.len() == before {
            rows.push(ValidatedRow::Product(input));
        }
    }
    Ok((rows, errors))
}

async fn validate_clients(
    pool: &PgPool,
    organization_id: Uuid,
    parsed: &csv_io::ParsedFile,
    definitions: &[CustomFieldDefinition],
) -> Result<(Vec<ValidatedRow>, Vec<ImportRowError>), ApiError> {
    let codes = parsed
        .rows
        .iter()
        .map(|row| value(row, "code").trim().to_string())
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>();
    let existing = sqlx::query_as::<_, (String,)>(
        "select code from clients where organization_id = $1 and code = any($2)",
    )
    .bind(organization_id)
    .bind(&codes)
    .fetch_all(pool)
    .await
    .map_err(database)?;
    let existing = existing
        .into_iter()
        .map(|row| row.0)
        .collect::<BTreeSet<_>>();
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    let mut errors = Vec::new();
    for raw in &parsed.rows {
        let before = errors.len();
        let code = value(raw, "code").trim();
        if !code.is_empty() && (!seen.insert(code.to_string()) || existing.contains(code)) {
            errors.push(row_error(
                raw,
                "code",
                "duplicate",
                "客戶編號與現有資料或同批其他行重複",
            ));
        }
        let custom = match custom_values(raw, definitions) {
            Ok(custom) => custom,
            Err(row_errors) => {
                errors.extend(row_errors);
                Value::Object(Map::new())
            }
        };
        let custom_fields = validate_custom_fields(raw, &custom, definitions, &mut errors);
        let input = CreateClient {
            code: code.to_string(),
            name: value(raw, "name").trim().to_string(),
            contact_name: value(raw, "contact_name").trim().to_string(),
            phone: value(raw, "phone").trim().to_string(),
            email: value(raw, "email").trim().to_string(),
            address: value(raw, "address").trim().to_string(),
            custom_fields,
        };
        if let Err(error) = validation::create_client_basics(&input) {
            append_validation_errors(raw, error, &mut errors);
        }
        if errors.len() == before {
            rows.push(ValidatedRow::Client(input));
        }
    }
    Ok((rows, errors))
}

async fn validate_opening(
    pool: &PgPool,
    organization_id: Uuid,
    parsed: &csv_io::ParsedFile,
) -> Result<(Vec<ValidatedRow>, Vec<ImportRowError>), ApiError> {
    let skus = parsed
        .rows
        .iter()
        .map(|row| value(row, "product_sku").trim().to_string())
        .collect::<Vec<_>>();
    let codes = parsed
        .rows
        .iter()
        .map(|row| value(row, "warehouse_code").trim().to_string())
        .collect::<Vec<_>>();
    let products = sqlx::query_as::<_, (Uuid, String)>(
        "select id, sku from products where organization_id = $1 and sku = any($2) and is_active",
    )
    .bind(organization_id)
    .bind(&skus)
    .fetch_all(pool)
    .await
    .map_err(database)?;
    let products = products
        .into_iter()
        .map(|(id, sku)| (sku, id))
        .collect::<BTreeMap<_, _>>();
    let warehouses = sqlx::query_as::<_, (Uuid, String)>("select w.id, w.code from warehouses w join stores s on s.id = w.store_id where s.organization_id = $1 and w.code = any($2) and w.is_active")
        .bind(organization_id).bind(&codes).fetch_all(pool).await.map_err(database)?;
    let warehouses = warehouses
        .into_iter()
        .map(|(id, code)| (code, id))
        .collect::<BTreeMap<_, _>>();
    let product_ids = products.values().copied().collect::<Vec<_>>();
    let warehouse_ids = warehouses.values().copied().collect::<Vec<_>>();
    let existing = sqlx::query_as::<_, (Uuid, Uuid)>("select warehouse_id, product_id from stock_ledger where warehouse_id = any($1) and product_id = any($2)")
        .bind(&warehouse_ids).bind(&product_ids).fetch_all(pool).await.map_err(database)?;
    let existing = existing.into_iter().collect::<BTreeSet<_>>();
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    let mut errors = Vec::new();
    for raw in &parsed.rows {
        let before = errors.len();
        let sku = value(raw, "product_sku").trim();
        let code = value(raw, "warehouse_code").trim();
        let product_id = products.get(sku).copied();
        let warehouse_id = warehouses.get(code).copied();
        if product_id.is_none() {
            errors.push(row_error(
                raw,
                "product_sku",
                "not_found",
                "商品 SKU 不存在或已停用",
            ));
        }
        if warehouse_id.is_none() {
            errors.push(row_error(
                raw,
                "warehouse_code",
                "not_found",
                "倉庫編號不存在或已停用",
            ));
        }
        let quantity = decimal(raw, "quantity", &mut errors).unwrap_or(Decimal::ZERO);
        if quantity <= Decimal::ZERO && !value(raw, "quantity").trim().is_empty() {
            errors.push(row_error(
                raw,
                "quantity",
                "not_positive",
                "期初庫存數量必須大於零",
            ));
        }
        let unit_cost = decimal(raw, "unit_cost", &mut errors).unwrap_or(Decimal::ZERO);
        if let (Some(product_id), Some(warehouse_id)) = (product_id, warehouse_id) {
            if !seen.insert((warehouse_id, product_id))
                || existing.contains(&(warehouse_id, product_id))
            {
                errors.push(row_error(
                    raw,
                    "product_sku",
                    "opening_exists",
                    "同一倉庫商品已有流水或同批重複，不可重複期初",
                ));
            }
        }
        if errors.len() == before {
            rows.push(ValidatedRow::Opening(OpeningRow {
                product_id: product_id.unwrap(),
                warehouse_id: warehouse_id.unwrap(),
                quantity,
                unit_cost,
            }));
        }
    }
    Ok((rows, errors))
}

async fn validate(
    pool: &PgPool,
    dataset: Dataset,
    parsed: &csv_io::ParsedFile,
) -> Result<ValidatedImport, Response> {
    let organization_id = organization_id(pool).await.map_err(render)?;
    let definitions = definitions(pool, organization_id, dataset)
        .await
        .map_err(render)?;
    let (rows, errors) = match dataset {
        Dataset::Products => validate_products(pool, organization_id, parsed, &definitions).await,
        Dataset::Clients => validate_clients(pool, organization_id, parsed, &definitions).await,
        Dataset::OpeningBalances => validate_opening(pool, organization_id, parsed).await,
    }
    .map_err(render)?;
    let error_rows = errors
        .iter()
        .map(|error| error.row_number)
        .collect::<BTreeSet<_>>();
    let report = DryRunReport {
        dataset: dataset.as_str().to_string(),
        transaction_mode: "atomic".to_string(),
        total_rows: parsed.rows.len(),
        importable_rows: parsed.rows.len() - error_rows.len(),
        errors,
    };
    Ok(ValidatedImport { rows, report })
}

async fn append_event(
    tx: &mut Transaction<'_, Postgres>,
    event_type: &str,
    actor_id: Uuid,
    payload: Value,
) -> Result<(), ApiError> {
    let envelope = EventEnvelope::new(event_type, payload, None, Some(&actor_id.to_string()));
    let event_id = Uuid::parse_str(&envelope.event_id)
        .map_err(|error| ApiError::new(ErrorCode::InternalError, error.to_string()))?;
    let occurred_at = DateTime::parse_from_rfc3339(&envelope.occurred_at)
        .map_err(|error| ApiError::new(ErrorCode::InternalError, error.to_string()))?
        .with_timezone(&Utc);
    sqlx::query("insert into outbox_events (event_id, event_type, schema_version, occurred_at, store_id, actor_id, payload) values ($1, $2, $3, $4, null, $5, $6)")
        .bind(event_id).bind(&envelope.event_type).bind(&envelope.schema_version).bind(occurred_at).bind(actor_id).bind(&envelope.payload)
        .execute(&mut **tx).await.map_err(database)?;
    Ok(())
}

fn scope_opening(auth: &AuthContext, validated: &ValidatedImport) -> Result<(), Response> {
    for row in &validated.rows {
        if let ValidatedRow::Opening(opening) = row {
            auth.ensure_warehouse_in_scope(opening.warehouse_id)
                .map_err(|_| {
                    render(ApiError::new(
                        ErrorCode::AuthScopeDenied,
                        "期初庫存含未授權倉庫，零資料變更",
                    ))
                })?;
        }
    }
    Ok(())
}

async fn dry_run_response(
    state: AppState,
    auth: AuthContext,
    dataset: Dataset,
    headers: HeaderMap,
    payload: Result<Bytes, BytesRejection>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let parsed = match parse_import(dataset, &headers, payload) {
        Ok(parsed) => parsed,
        Err(response) => return response,
    };
    match validate(pool, dataset, &parsed).await {
        Ok(validated) => {
            if let Err(response) = scope_opening(&auth, &validated) {
                return response;
            }
            (StatusCode::OK, Json(validated.report)).into_response()
        }
        Err(response) => response,
    }
}

async fn commit_response(
    state: AppState,
    auth: AuthContext,
    dataset: Dataset,
    headers: HeaderMap,
    payload: Result<Bytes, BytesRejection>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let parsed = match parse_import(dataset, &headers, payload) {
        Ok(parsed) => parsed,
        Err(response) => return response,
    };
    let validated = match validate(pool, dataset, &parsed).await {
        Ok(validated) => validated,
        Err(response) => return response,
    };
    if !validated.report.errors.is_empty() {
        return (StatusCode::UNPROCESSABLE_ENTITY, Json(validated.report)).into_response();
    }
    if let Err(response) = scope_opening(&auth, &validated) {
        return response;
    }
    let organization_id = match organization_id(pool).await {
        Ok(id) => id,
        Err(error) => return render(error),
    };
    let batch_id = Uuid::new_v4();
    let mut tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(error) => return render(database(error)),
    };
    for row in &validated.rows {
        let result = match row {
            ValidatedRow::Product(input) => sqlx::query("insert into products (id, organization_id, sku, barcode, name, price, currency, unit, custom_fields) values ($1, $2, $3, $4, $5, $6, $7, $8, $9)")
                .bind(Uuid::new_v4()).bind(organization_id).bind(&input.sku).bind(&input.barcode).bind(&input.name).bind(input.price).bind(&input.currency).bind(&input.unit).bind(&input.custom_fields)
                .execute(&mut *tx).await.map(|_| ()).map_err(database),
            ValidatedRow::Client(input) => sqlx::query("insert into clients (id, organization_id, code, name, contact_name, phone, email, address, custom_fields) values ($1, $2, $3, $4, $5, $6, $7, $8, $9)")
                .bind(Uuid::new_v4()).bind(organization_id).bind(&input.code).bind(&input.name).bind(&input.contact_name).bind(&input.phone).bind(&input.email).bind(&input.address).bind(&input.custom_fields)
                .execute(&mut *tx).await.map(|_| ()).map_err(database),
            ValidatedRow::Opening(input) => lt_inventory::repository::opening_balance_in_tx(&mut tx, &OpeningBalanceInput {
                warehouse_id: input.warehouse_id,
                product_id: input.product_id,
                quantity: input.quantity,
                unit_cost: input.unit_cost,
                reference_id: batch_id,
            }, auth.user.id).await.map(|_| ()),
        };
        if let Err(error) = result {
            if let Err(rollback_error) = tx.rollback().await {
                tracing::error!(%rollback_error, "import rollback 失敗");
            }
            return render(error);
        }
    }
    let event_type = "catalog.import.completed";
    let event_result = append_event(
        &mut tx,
        event_type,
        auth.user.id,
        json!({
            "batch_id": batch_id,
            "dataset": dataset.as_str(),
            "imported_rows": validated.rows.len(),
            "transaction_mode": "atomic",
        }),
    )
    .await;
    if let Err(error) = event_result {
        return render(error);
    }
    let audit_event = crate::audit::event(
        &auth,
        event_type,
        "organization",
        organization_id,
        None,
        Some(
            json!({"batch_id":batch_id,"dataset":dataset.as_str(),"imported_rows":validated.rows.len(),"transaction_mode":"atomic"}),
        ),
        &headers,
    );
    if let Err(response) = crate::audit::record_in_transaction(&state, &mut tx, &audit_event).await
    {
        return response;
    }
    if let Err(error) = tx.commit().await.map_err(database) {
        return render(error);
    }
    (
        StatusCode::OK,
        Json(ImportReport {
            dataset: dataset.as_str().to_string(),
            transaction_mode: "atomic".to_string(),
            imported_rows: validated.rows.len(),
        }),
    )
        .into_response()
}

#[utoipa::path(
    post, path = "/api/v1/import-export/{dataset}/dry-run", tag = "import-export",
    summary = "CSV／JSON Dry-Run 逐行驗證（零寫入）",
    description = "body 直接送 text/csv 或 application/json。上限 10 MiB、50,000 行；CSV 行號按實體位置（header=1、首筆=2，跳行字串以起始行計），JSON 按陣列 1-based position。Dry-Run 不寫正式表、Outbox 或 Audit。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(DATA_IMPORT))),
    params(("dataset" = String, Path, description = "products／clients／opening_balances")),
    request_body(content((String = "text/csv"), (String = "application/json"))),
    responses(
        (status = 200, description = "逐行錯誤與可匯入摘要", body = DryRunReport),
        (status = 400, description = "格式、UTF-8、欄名或行數錯誤", body = lt_core::ErrorEnvelope),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
        (status = 403, description = "缺 data:import 或倉庫 Scope", body = lt_core::ErrorEnvelope),
        (status = 413, description = "超過 10 MiB", body = lt_core::ErrorEnvelope),
        (status = 422, description = "領域驗證錯誤", body = lt_core::ErrorEnvelope),
        (status = 500, description = "伺服器錯誤", body = lt_core::ErrorEnvelope)
    )
)]
pub async fn dry_run(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(dataset): Path<String>,
    headers: HeaderMap,
    payload: Result<Bytes, BytesRejection>,
) -> Response {
    let dataset = match Dataset::parse(&dataset) {
        Ok(dataset) => dataset,
        Err(response) => return response,
    };
    dry_run_response(state, auth, dataset, headers, payload).await
}

#[utoipa::path(
    post, path = "/api/v1/import-export/{dataset}/commit", tag = "import-export",
    summary = "整批原子匯入主數據或期初庫存",
    description = "交易模式一律 atomic：任一列寫入失敗即全部回滾（含 Outbox），成功才回 imported_rows。上限 10 MiB、50,000 行；期初庫存經 M04 opening_balance_in_tx 寫不可變 Stock Ledger＋FIFO，成功與匯出均寫操作人／時間事件並呼叫 M08 Audit Hook。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(DATA_IMPORT))),
    params(("dataset" = String, Path, description = "products／clients／opening_balances")),
    request_body(content((String = "text/csv"), (String = "application/json"))),
    responses(
        (status = 200, description = "整批匯入成功", body = ImportReport),
        (status = 400, description = "格式、UTF-8、欄名或行數錯誤", body = lt_core::ErrorEnvelope),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
        (status = 403, description = "缺 data:import 或倉庫 Scope", body = lt_core::ErrorEnvelope),
        (status = 409, description = "唯一鍵或期初庫存衝突，整批回滾", body = lt_core::ErrorEnvelope),
        (status = 413, description = "超過 10 MiB", body = lt_core::ErrorEnvelope),
        (status = 422, description = "Dry-Run 未通過，零寫入", body = DryRunReport),
        (status = 500, description = "寫入失敗，整批回滾", body = lt_core::ErrorEnvelope)
    )
)]
pub async fn commit(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(dataset): Path<String>,
    headers: HeaderMap,
    payload: Result<Bytes, BytesRejection>,
) -> Response {
    let dataset = match Dataset::parse(&dataset) {
        Ok(dataset) => dataset,
        Err(response) => return response,
    };
    commit_response(state, auth, dataset, headers, payload).await
}

fn template(dataset: Dataset, format: ImportFormat) -> Vec<u8> {
    let (headers, row, json) = match dataset {
        Dataset::Products => (
            vec!["sku", "barcode", "name", "price", "currency", "unit"],
            vec!["TEMPLATE-001", "TB-001", "範本商品", "10.0000", "HKD", "件"],
            json!([{"sku":"TEMPLATE-001","barcode":"TB-001","name":"範本商品","price":"10.0000","currency":"HKD","unit":"件","custom_fields":{}}]),
        ),
        Dataset::Clients => (
            vec!["code", "name", "contact_name", "phone", "email", "address"],
            vec![
                "C-001",
                "範本客戶",
                "陳小姐",
                "+852 1234 5678",
                "client@example.com",
                "香港",
            ],
            json!([{"code":"C-001","name":"範本客戶","contact_name":"陳小姐","phone":"+852 1234 5678","email":"client@example.com","address":"香港","custom_fields":{}}]),
        ),
        Dataset::OpeningBalances => (
            vec!["product_sku", "warehouse_code", "quantity", "unit_cost"],
            vec!["SKU-001", "WH01", "10.0000", "12.5000"],
            json!([{"product_sku":"SKU-001","warehouse_code":"WH01","quantity":"10.0000","unit_cost":"12.5000"}]),
        ),
    };
    match format {
        ImportFormat::Json => serde_json::to_vec_pretty(&json).unwrap(),
        ImportFormat::Csv => {
            let headers = headers.into_iter().map(str::to_string).collect::<Vec<_>>();
            let values = headers
                .iter()
                .zip(row)
                .map(|(key, value)| (key.clone(), value.to_string()))
                .collect();
            csv_io::render_csv(
                &headers,
                &[RawRow {
                    row_number: 2,
                    values,
                }],
            )
            .unwrap()
        }
    }
}

fn download_response(
    dataset: Dataset,
    format: ImportFormat,
    bytes: Vec<u8>,
    total: i64,
    page: i64,
    page_size: i64,
) -> Response {
    let (content_type, extension) = match format {
        ImportFormat::Csv => ("text/csv; charset=utf-8", "csv"),
        ImportFormat::Json => ("application/json", "json"),
    };
    let mut response = (StatusCode::OK, bytes).into_response();
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!(
            "attachment; filename=\"{}-{}.{}\"",
            dataset.as_str(),
            if total < 0 { "template" } else { "export" },
            extension
        ))
        .unwrap(),
    );
    if total >= 0 {
        response.headers_mut().insert(
            "x-total-count",
            HeaderValue::from_str(&total.to_string()).unwrap(),
        );
        response
            .headers_mut()
            .insert("x-page", HeaderValue::from_str(&page.to_string()).unwrap());
        response.headers_mut().insert(
            "x-page-size",
            HeaderValue::from_str(&page_size.to_string()).unwrap(),
        );
    }
    response
}

#[utoipa::path(
    get, path = "/api/v1/import-export/{dataset}/template", tag = "import-export",
    summary = "下載官方 CSV／JSON 範本",
    description = "商品、客戶、期初庫存三類範本；內容與本系統匯入解析器雙向相容，UTF-8 without BOM。前置要求：期初示例 SKU-001／WH01 必須已存在，測試先建立兩者再原樣 Dry-Run；其他環境請先替換成自己的商品 SKU／倉庫編號。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(DATA_IMPORT))),
    params(("dataset" = String, Path, description = "products／clients／opening_balances"), FormatQuery),
    responses(
        (status = 200, description = "官方範本", content((String = "text/csv"), (String = "application/json"))),
        (status = 400, description = "dataset 或 format 錯誤", body = lt_core::ErrorEnvelope),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
        (status = 403, description = "缺 data:import", body = lt_core::ErrorEnvelope),
        (status = 500, description = "範本生成失敗", body = lt_core::ErrorEnvelope),
        (status = 503, description = "資料庫尚未就緒", body = lt_core::ErrorEnvelope)
    )
)]
pub async fn download_template(
    State(state): State<AppState>,
    Path(dataset): Path<String>,
    crate::routes::EnvelopeQuery(query): crate::routes::EnvelopeQuery<FormatQuery>,
) -> Response {
    if pool(&state).is_err() {
        return render(ApiError::new(
            ErrorCode::ServiceUnavailable,
            "資料庫尚未就緒",
        ));
    }
    let dataset = match Dataset::parse(&dataset) {
        Ok(dataset) => dataset,
        Err(response) => return response,
    };
    let format = match format_name(query.format.as_deref()) {
        Ok(format) => format,
        Err(response) => return response,
    };
    download_response(dataset, format, template(dataset, format), -1, 1, 1)
}

fn pagination(query: &ExportQuery) -> Result<(ImportFormat, i64, i64, i64), Response> {
    let format = format_name(query.format.as_deref())?;
    let page = query.page.unwrap_or(1);
    let page_size = query.page_size.unwrap_or(500);
    if !(1..=MAX_PAGE).contains(&page) || !(1..=MAX_EXPORT_PAGE_SIZE).contains(&page_size) {
        return Err(render(ApiError::new(
            ErrorCode::InvalidPagination,
            format!("page 必須 1..={MAX_PAGE}、page_size 必須 1..={MAX_EXPORT_PAGE_SIZE}"),
        )));
    }
    let offset = (page - 1).checked_mul(page_size).ok_or_else(|| {
        render(ApiError::new(
            ErrorCode::InvalidPagination,
            "分頁 offset 溢位",
        ))
    })?;
    Ok((format, page, page_size, offset))
}

#[derive(Debug, sqlx::FromRow)]
struct ProductExportRow {
    sku: String,
    barcode: String,
    name: String,
    price: Decimal,
    currency: String,
    unit: String,
    custom_fields: Value,
}

#[derive(Debug, sqlx::FromRow)]
struct ClientExportRow {
    code: String,
    name: String,
    contact_name: String,
    phone: String,
    email: String,
    address: String,
    custom_fields: Value,
}

#[derive(Debug, sqlx::FromRow)]
struct OpeningExportRow {
    product_sku: String,
    warehouse_code: String,
    quantity: Decimal,
    unit_cost: Decimal,
}

fn custom_headers(definitions: &[CustomFieldDefinition]) -> Vec<String> {
    definitions
        .iter()
        .map(|definition| format!("custom_fields.{}", definition.key))
        .collect()
}

fn raw_row(row_number: usize, pairs: Vec<(String, String)>) -> RawRow {
    RawRow {
        row_number,
        values: pairs.into_iter().collect(),
    }
}

fn custom_pairs(
    custom_fields: &Value,
    definitions: &[CustomFieldDefinition],
) -> Vec<(String, String)> {
    definitions
        .iter()
        .filter_map(|definition| {
            let value = custom_fields.get(&definition.key)?;
            let text = match value {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            Some((format!("custom_fields.{}", definition.key), text))
        })
        .collect()
}

fn custom_object(custom_fields: &Value, definitions: &[CustomFieldDefinition]) -> Value {
    let mut object = Map::new();
    for definition in definitions {
        if let Some(value) = custom_fields.get(&definition.key) {
            object.insert(definition.key.clone(), value.clone());
        }
    }
    Value::Object(object)
}

async fn export_data(
    pool: &PgPool,
    auth: &AuthContext,
    dataset: Dataset,
    format: ImportFormat,
    page_size: i64,
    offset: i64,
) -> Result<(Vec<u8>, i64), ApiError> {
    let organization_id = organization_id(pool).await?;
    let definitions = definitions(pool, organization_id, dataset).await?;
    let custom_headers = custom_headers(&definitions);
    match dataset {
        Dataset::Products => {
            let total =
                sqlx::query_scalar("select count(*) from products where organization_id = $1")
                    .bind(organization_id)
                    .fetch_one(pool)
                    .await
                    .map_err(database)?;
            let rows = sqlx::query_as::<_, ProductExportRow>("select sku, barcode, name, price, currency, unit, custom_fields from products where organization_id = $1 order by sku, id limit $2 offset $3")
                .bind(organization_id).bind(page_size).bind(offset).fetch_all(pool).await.map_err(database)?;
            match format {
                ImportFormat::Json => {
                    let rows = rows.into_iter().map(|row| json!({"sku":row.sku,"barcode":row.barcode,"name":row.name,"price":row.price.to_string(),"currency":row.currency,"unit":row.unit,"custom_fields":custom_object(&row.custom_fields, &definitions)})).collect::<Vec<_>>();
                    Ok((
                        serde_json::to_vec_pretty(&rows).map_err(|error| {
                            ApiError::new(ErrorCode::InternalError, error.to_string())
                        })?,
                        total,
                    ))
                }
                ImportFormat::Csv => {
                    let mut headers = vec!["sku", "barcode", "name", "price", "currency", "unit"]
                        .into_iter()
                        .map(str::to_string)
                        .collect::<Vec<_>>();
                    headers.extend(custom_headers);
                    let rows = rows
                        .into_iter()
                        .enumerate()
                        .map(|(index, row)| {
                            let mut pairs = vec![
                                ("sku".into(), row.sku),
                                ("barcode".into(), row.barcode),
                                ("name".into(), row.name),
                                ("price".into(), row.price.to_string()),
                                ("currency".into(), row.currency),
                                ("unit".into(), row.unit),
                            ];
                            pairs.extend(custom_pairs(&row.custom_fields, &definitions));
                            raw_row(index + 2, pairs)
                        })
                        .collect::<Vec<_>>();
                    Ok((
                        csv_io::render_csv(&headers, &rows).map_err(|error| {
                            ApiError::new(ErrorCode::InternalError, error.to_string())
                        })?,
                        total,
                    ))
                }
            }
        }
        Dataset::Clients => {
            let total =
                sqlx::query_scalar("select count(*) from clients where organization_id = $1")
                    .bind(organization_id)
                    .fetch_one(pool)
                    .await
                    .map_err(database)?;
            let rows = sqlx::query_as::<_, ClientExportRow>("select code, name, contact_name, phone, email, address, custom_fields from clients where organization_id = $1 order by code, id limit $2 offset $3")
                .bind(organization_id).bind(page_size).bind(offset).fetch_all(pool).await.map_err(database)?;
            match format {
                ImportFormat::Json => {
                    let rows = rows.into_iter().map(|row| json!({"code":row.code,"name":row.name,"contact_name":row.contact_name,"phone":row.phone,"email":row.email,"address":row.address,"custom_fields":custom_object(&row.custom_fields, &definitions)})).collect::<Vec<_>>();
                    Ok((
                        serde_json::to_vec_pretty(&rows).map_err(|error| {
                            ApiError::new(ErrorCode::InternalError, error.to_string())
                        })?,
                        total,
                    ))
                }
                ImportFormat::Csv => {
                    let mut headers =
                        vec!["code", "name", "contact_name", "phone", "email", "address"]
                            .into_iter()
                            .map(str::to_string)
                            .collect::<Vec<_>>();
                    headers.extend(custom_headers);
                    let rows = rows
                        .into_iter()
                        .enumerate()
                        .map(|(index, row)| {
                            let mut pairs = vec![
                                ("code".into(), row.code),
                                ("name".into(), row.name),
                                ("contact_name".into(), row.contact_name),
                                ("phone".into(), row.phone),
                                ("email".into(), row.email),
                                ("address".into(), row.address),
                            ];
                            pairs.extend(custom_pairs(&row.custom_fields, &definitions));
                            raw_row(index + 2, pairs)
                        })
                        .collect::<Vec<_>>();
                    Ok((
                        csv_io::render_csv(&headers, &rows).map_err(|error| {
                            ApiError::new(ErrorCode::InternalError, error.to_string())
                        })?,
                        total,
                    ))
                }
            }
        }
        Dataset::OpeningBalances => {
            let scope = auth.allowed_warehouse_ids();
            // opening_balance 依 M04 規則只可能是正數；非正數現貨不可偽裝成可重新匯入的期初檔。
            let total = sqlx::query_scalar("select count(*) from warehouse_stock_balances b where b.organization_id = $1 and b.quantity > 0 and ($2::boolean = false or b.warehouse_id = any($3))")
                .bind(organization_id).bind(scope.is_some()).bind(scope.unwrap_or(&[])).fetch_one(pool).await.map_err(database)?;
            let rows = sqlx::query_as::<_, OpeningExportRow>("select p.sku product_sku, w.code warehouse_code, b.quantity, coalesce((select l.unit_cost from fifo_cost_layers l where l.warehouse_id = b.warehouse_id and l.product_id = b.product_id order by l.sequence desc limit 1), 0) unit_cost from warehouse_stock_balances b join products p on p.id = b.product_id join warehouses w on w.id = b.warehouse_id where b.organization_id = $1 and b.quantity > 0 and ($2::boolean = false or b.warehouse_id = any($3)) order by p.sku, w.code, b.product_id limit $4 offset $5")
                .bind(organization_id).bind(scope.is_some()).bind(scope.unwrap_or(&[])).bind(page_size).bind(offset).fetch_all(pool).await.map_err(database)?;
            match format {
                ImportFormat::Json => {
                    let rows = rows.into_iter().map(|row| json!({"product_sku":row.product_sku,"warehouse_code":row.warehouse_code,"quantity":row.quantity.to_string(),"unit_cost":row.unit_cost.to_string()})).collect::<Vec<_>>();
                    Ok((
                        serde_json::to_vec_pretty(&rows).map_err(|error| {
                            ApiError::new(ErrorCode::InternalError, error.to_string())
                        })?,
                        total,
                    ))
                }
                ImportFormat::Csv => {
                    let headers = vec!["product_sku", "warehouse_code", "quantity", "unit_cost"]
                        .into_iter()
                        .map(str::to_string)
                        .collect::<Vec<_>>();
                    let rows = rows
                        .into_iter()
                        .enumerate()
                        .map(|(index, row)| {
                            raw_row(
                                index + 2,
                                vec![
                                    ("product_sku".into(), row.product_sku),
                                    ("warehouse_code".into(), row.warehouse_code),
                                    ("quantity".into(), row.quantity.to_string()),
                                    ("unit_cost".into(), row.unit_cost.to_string()),
                                ],
                            )
                        })
                        .collect::<Vec<_>>();
                    Ok((
                        csv_io::render_csv(&headers, &rows).map_err(|error| {
                            ApiError::new(ErrorCode::InternalError, error.to_string())
                        })?,
                        total,
                    ))
                }
            }
        }
    }
}

#[utoipa::path(
    get, path = "/api/v1/import-export/{dataset}/export", tag = "import-export",
    summary = "分頁匯出標準 CSV／JSON（含 Custom Fields）",
    description = "每次回傳一頁、最大 1,000 筆，仍是一份可直接重新匯入的完整檔；X-Total-Count／X-Page／X-Page-Size 供接續下載。UTF-8 without BOM，金額／數量是精確十進位字串；期初檔只含正數結餘（X-Export-Rule=positive-opening-balances-only，非正數現貨不偽裝成期初）。成功寫 catalog.export.completed Outbox（actor＋occurred_at）並呼叫 Audit Hook。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(DATA_EXPORT))),
    params(("dataset" = String, Path, description = "products／clients／opening_balances"), ExportQuery),
    responses(
        (status = 200, description = "標準匯出檔", content((String = "text/csv"), (String = "application/json"))),
        (status = 400, description = "dataset、format 或分頁錯誤", body = lt_core::ErrorEnvelope),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
        (status = 403, description = "缺 data:export 或倉庫 Scope", body = lt_core::ErrorEnvelope),
        (status = 500, description = "匯出或事件寫入失敗", body = lt_core::ErrorEnvelope)
    )
)]
pub async fn export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(dataset): Path<String>,
    headers: HeaderMap,
    crate::routes::EnvelopeQuery(query): crate::routes::EnvelopeQuery<ExportQuery>,
) -> Response {
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let dataset = match Dataset::parse(&dataset) {
        Ok(dataset) => dataset,
        Err(response) => return response,
    };
    let (format, page, page_size, offset) = match pagination(&query) {
        Ok(values) => values,
        Err(response) => return response,
    };
    let (bytes, total) = match export_data(pool, &auth, dataset, format, page_size, offset).await {
        Ok(result) => result,
        Err(error) => return render(error),
    };
    let mut tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(error) => return render(database(error)),
    };
    let event_type = "catalog.export.completed";
    if let Err(error) = append_event(&mut tx, event_type, auth.user.id, json!({"dataset":dataset.as_str(),"format":match format { ImportFormat::Csv => "csv", ImportFormat::Json => "json" },"page":page,"page_size":page_size,"total_rows":total})).await {
        return render(error);
    }
    let organization_id = match organization_id(pool).await {
        Ok(id) => id,
        Err(error) => return render(error),
    };
    let audit_event = crate::audit::event(
        &auth,
        event_type,
        "organization",
        organization_id,
        None,
        Some(
            json!({"dataset":dataset.as_str(),"format":match format { ImportFormat::Csv => "csv", ImportFormat::Json => "json" },"page":page,"page_size":page_size,"total_rows":total}),
        ),
        &headers,
    );
    if let Err(response) = crate::audit::record_in_transaction(&state, &mut tx, &audit_event).await
    {
        return response;
    }
    if let Err(error) = tx.commit().await.map_err(database) {
        return render(error);
    }
    let mut response = download_response(dataset, format, bytes, total, page, page_size);
    if dataset == Dataset::OpeningBalances {
        response.headers_mut().insert(
            "x-export-rule",
            HeaderValue::from_static("positive-opening-balances-only"),
        );
    }
    response
}
