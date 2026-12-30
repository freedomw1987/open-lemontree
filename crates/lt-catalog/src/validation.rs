//! Custom Fields Schema 與 JSONB 值的產品碼驗證引擎。

use chrono::NaiveDate;
use lt_core::{ApiError, ErrorCode, ErrorDetail};
use rust_decimal::Decimal;
use serde_json::{Map, Value};

use crate::models::{
    CreateClient, CreateProduct, CustomFieldDefinition, CustomFieldInput, UpdateClient,
    UpdateProduct,
};

pub fn validation_error(details: Vec<ErrorDetail>) -> ApiError {
    let mut error = ApiError::new(
        ErrorCode::ValidationError,
        "資料驗證失敗，請修正標示欄位後重試",
    );
    for detail in details {
        error = error.with_detail(detail);
    }
    error
}

fn detail(field: impl Into<String>, message: impl Into<String>) -> ErrorDetail {
    ErrorDetail::new(field, message)
}

pub fn validate_definition(input: &CustomFieldInput) -> Result<(), ApiError> {
    let mut errors = Vec::new();
    if !matches!(input.entity.as_str(), "product" | "client") {
        errors.push(detail("entity", "只允許 product 或 client"));
    }
    let mut chars = input.key.chars();
    let valid_key = chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !valid_key {
        errors.push(detail(
            "key",
            "key 必須由小寫英文字母開頭，只允許小寫字母、數字與底線",
        ));
    }
    if input.label.trim().is_empty() {
        errors.push(detail("label", "中文欄位名稱不可為空"));
    }
    if !matches!(
        input.field_type.as_str(),
        "string" | "number" | "boolean" | "date" | "enum"
    ) {
        errors.push(detail(
            "field_type",
            "只允許 string／number／boolean／date／enum",
        ));
    }
    let options = input.enum_options.as_array();
    if input.field_type == "enum" {
        let valid =
            options.is_some_and(|items| !items.is_empty() && items.iter().all(Value::is_string));
        if !valid {
            errors.push(detail("enum_options", "enum 必須提供至少一個字串選項"));
        } else if let Some(items) = options {
            let mut unique = std::collections::HashSet::new();
            if items
                .iter()
                .any(|item| !unique.insert(item.as_str().unwrap()))
            {
                errors.push(detail("enum_options", "枚舉選項不可重複"));
            }
        }
    } else if match options {
        Some(items) => !items.is_empty(),
        None => true,
    } {
        errors.push(detail(
            "enum_options",
            "非 enum 欄位的 enum_options 必須是空陣列",
        ));
    }
    if let Some(default) = &input.default_value {
        if !default.is_null() {
            let definition = CustomFieldDefinition {
                id: uuid::Uuid::nil(),
                organization_id: uuid::Uuid::nil(),
                entity: input.entity.clone(),
                key: input.key.clone(),
                label: input.label.clone(),
                field_type: input.field_type.clone(),
                enum_options: input.enum_options.clone(),
                required: input.required,
                default_value: None,
                filterable: input.filterable,
                show_in_pos: input.show_in_pos,
                enabled: input.enabled,
                sort_order: input.sort_order,
                created_at: chrono::Utc::now(),
                updated_at: chrono::Utc::now(),
            };
            if let Some(reason) = invalid_value_reason(&definition, default) {
                errors.push(detail(
                    "default_value",
                    format!("預設值不符合 Schema：{reason}"),
                ));
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(validation_error(errors))
    }
}

pub fn normalize_custom_fields(
    input: &Value,
    definitions: &[CustomFieldDefinition],
) -> Result<Value, ApiError> {
    let Some(provided) = input.as_object() else {
        return Err(validation_error(vec![detail(
            "custom_fields",
            "必須是 JSON object",
        )]));
    };
    let mut normalized = Map::new();
    let mut errors = Vec::new();
    for key in provided.keys() {
        if !definitions
            .iter()
            .any(|definition| definition.enabled && definition.key == *key)
        {
            errors.push(detail(
                format!("custom_fields.{key}"),
                format!("欄位 {key} 未註冊或已停用"),
            ));
        }
    }
    for definition in definitions.iter().filter(|definition| definition.enabled) {
        let value = provided
            .get(&definition.key)
            .or(definition.default_value.as_ref());
        match value {
            None | Some(Value::Null) if definition.required => errors.push(detail(
                format!("custom_fields.{}", definition.key),
                format!("{} 為必填欄位", definition.label),
            )),
            None | Some(Value::Null) => {}
            Some(Value::String(text)) if definition.required && text.trim().is_empty() => {
                errors.push(detail(
                    format!("custom_fields.{}", definition.key),
                    format!("{} 為必填欄位，不可是空字串", definition.label),
                ));
            }
            Some(value) => {
                if let Some(reason) = invalid_value_reason(definition, value) {
                    errors.push(detail(
                        format!("custom_fields.{}", definition.key),
                        format!("{}：{reason}", definition.label),
                    ));
                } else {
                    normalized.insert(definition.key.clone(), value.clone());
                }
            }
        }
    }
    if errors.is_empty() {
        Ok(Value::Object(normalized))
    } else {
        Err(validation_error(errors))
    }
}

fn invalid_value_reason(definition: &CustomFieldDefinition, value: &Value) -> Option<String> {
    match definition.field_type.as_str() {
        "string" if !value.is_string() => Some("必須是字串".into()),
        "number" if !value.is_number() => Some("必須是數值，不可送字串".into()),
        "boolean" if !value.is_boolean() => Some("必須是布林值 true／false".into()),
        "date" => {
            let valid = value
                .as_str()
                .is_some_and(|text| NaiveDate::parse_from_str(text, "%Y-%m-%d").is_ok());
            (!valid).then(|| "必須是有效日期，格式 YYYY-MM-DD".into())
        }
        "enum" => {
            let valid = value.as_str().is_some_and(|value| {
                definition.enum_options.as_array().is_some_and(|options| {
                    options.iter().any(|option| option.as_str() == Some(value))
                })
            });
            (!valid).then(|| "必須是 enum_options 內的枚舉選項".into())
        }
        _ => None,
    }
}

pub fn displays(
    custom_fields: &Value,
    definitions: &[CustomFieldDefinition],
    pos_only: bool,
) -> Vec<crate::models::CustomFieldDisplay> {
    let mut definitions = definitions
        .iter()
        .filter(|definition| !pos_only || definition.show_in_pos)
        .collect::<Vec<_>>();
    definitions.sort_by_key(|definition| (definition.sort_order, definition.key.clone()));
    definitions
        .into_iter()
        .filter_map(|definition| {
            let value = custom_fields.get(&definition.key)?;
            if value.is_null() || value.as_str().is_some_and(str::is_empty) {
                return None;
            }
            let rendered = match value {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            Some(crate::models::CustomFieldDisplay {
                key: definition.key.clone(),
                label: definition.label.clone(),
                value: value.clone(),
                text: format!("{}: {rendered}", definition.label),
            })
        })
        .collect()
}

pub fn validate_product_basics(
    sku: &str,
    barcode: &str,
    name: &str,
    price: Decimal,
    currency: &str,
    unit: &str,
) -> Result<(), ApiError> {
    let mut errors = Vec::new();
    if sku.trim().is_empty() {
        errors.push(detail("sku", "SKU 不可為空"));
    }
    if barcode.trim().is_empty() {
        errors.push(detail("barcode", "條碼不可為空"));
    }
    if name.trim().is_empty() {
        errors.push(detail("name", "商品名稱不可為空"));
    }
    if price < Decimal::ZERO {
        errors.push(detail("price", "售價不可為負數"));
    }
    if currency.trim().len() != 3 || !currency.trim().chars().all(|c| c.is_ascii_alphabetic()) {
        errors.push(detail("currency", "貨幣必須是三個英文字母，例如 HKD"));
    }
    if unit.trim().is_empty() {
        errors.push(detail("unit", "單位不可為空"));
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(validation_error(errors))
    }
}

pub fn validate_client_basics(code: &str, name: &str, email: &str) -> Result<(), ApiError> {
    let mut errors = Vec::new();
    if code.trim().is_empty() {
        errors.push(detail("code", "客戶編號不可為空"));
    }
    if name.trim().is_empty() {
        errors.push(detail("name", "客戶名稱不可為空"));
    }
    if !email.is_empty() && !(email.contains('@') && email.contains('.')) {
        errors.push(detail("email", "Email 格式不正確"));
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(validation_error(errors))
    }
}

pub fn create_product_basics(input: &CreateProduct) -> Result<(), ApiError> {
    validate_product_basics(
        &input.sku,
        &input.barcode,
        &input.name,
        input.price,
        &input.currency,
        &input.unit,
    )
}

pub fn update_product_basics(input: &UpdateProduct) -> Result<(), ApiError> {
    validate_product_basics(
        &input.sku,
        &input.barcode,
        &input.name,
        input.price,
        &input.currency,
        &input.unit,
    )
}

pub fn create_client_basics(input: &CreateClient) -> Result<(), ApiError> {
    validate_client_basics(&input.code, &input.name, &input.email)
}

pub fn update_client_basics(input: &UpdateClient) -> Result<(), ApiError> {
    validate_client_basics(&input.code, &input.name, &input.email)
}
