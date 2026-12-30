//! M03 對外模型、分頁與 Custom Fields 顯示契約。

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
    pub total_pages: i64,
}

impl<T> Page<T> {
    pub fn new(items: Vec<T>, total: i64, page: i64, page_size: i64) -> Self {
        Self {
            items,
            total,
            page,
            page_size,
            total_pages: if total == 0 {
                0
            } else {
                (total + page_size - 1) / page_size
            },
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
pub struct CatalogListQuery {
    pub q: Option<String>,
    pub barcode: Option<String>,
    /// active（預設）／inactive／all。
    pub status: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    /// 已註冊且 filterable 的 Custom Field key。
    pub filter_key: Option<String>,
    pub filter_value: Option<String>,
    /// Custom Field Schema 列表用：product／client。
    pub entity: Option<String>,
}

impl CatalogListQuery {
    pub fn validate(&self) -> Result<(), String> {
        match self.status.as_deref() {
            None | Some("active" | "inactive" | "all") => Ok(()),
            Some(status) => Err(format!(
                "未知 status：{status}；只接受 active、inactive、all"
            )),
        }
    }

    pub fn normalized(&self) -> (String, String, Option<bool>, i64, i64) {
        let page = self.page.unwrap_or(1).max(1);
        let page_size = self.page_size.unwrap_or(20).clamp(1, 100);
        let status = match self.status.as_deref() {
            Some("all") => None,
            Some("inactive") => Some(false),
            _ => Some(true),
        };
        (
            self.q.clone().unwrap_or_default().trim().to_lowercase(),
            self.barcode.clone().unwrap_or_default().trim().to_string(),
            status,
            page,
            page_size,
        )
    }
}

fn empty_object() -> Value {
    Value::Object(Default::default())
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct CustomFieldDisplay {
    pub key: String,
    pub label: String,
    pub value: Value,
    /// 前端與 POS 唯一應展示的格式：「中文名稱: 值」。
    pub text: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Product {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub sku: String,
    pub barcode: String,
    pub name: String,
    #[schema(value_type = String)]
    pub price: Decimal,
    pub currency: String,
    pub unit: String,
    pub custom_fields: Value,
    pub custom_field_displays: Vec<CustomFieldDisplay>,
    pub pos_custom_field_displays: Vec<CustomFieldDisplay>,
    pub is_active: bool,
    pub deactivated_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateProduct {
    pub sku: String,
    pub barcode: String,
    pub name: String,
    #[schema(value_type = String)]
    pub price: Decimal,
    pub currency: String,
    pub unit: String,
    #[serde(default = "empty_object")]
    pub custom_fields: Value,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpdateProduct {
    pub sku: String,
    pub barcode: String,
    pub name: String,
    #[schema(value_type = String)]
    pub price: Decimal,
    pub currency: String,
    pub unit: String,
    #[serde(default = "empty_object")]
    pub custom_fields: Value,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Client {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub code: String,
    pub name: String,
    pub contact_name: String,
    pub phone: String,
    pub email: String,
    pub address: String,
    pub custom_fields: Value,
    pub custom_field_displays: Vec<CustomFieldDisplay>,
    pub pos_custom_field_displays: Vec<CustomFieldDisplay>,
    pub is_active: bool,
    pub deactivated_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateClient {
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub contact_name: String,
    #[serde(default)]
    pub phone: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub address: String,
    #[serde(default = "empty_object")]
    pub custom_fields: Value,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpdateClient {
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub contact_name: String,
    #[serde(default)]
    pub phone: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub address: String,
    #[serde(default = "empty_object")]
    pub custom_fields: Value,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, ToSchema)]
pub struct CustomFieldDefinition {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub entity: String,
    pub key: String,
    pub label: String,
    pub field_type: String,
    pub enum_options: Value,
    pub required: bool,
    pub default_value: Option<Value>,
    pub filterable: bool,
    #[serde(rename = "showInPos")]
    pub show_in_pos: bool,
    pub enabled: bool,
    pub sort_order: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CustomFieldInput {
    pub entity: String,
    pub key: String,
    pub label: String,
    pub field_type: String,
    #[serde(default = "empty_array")]
    pub enum_options: Value,
    #[serde(default)]
    pub required: bool,
    pub default_value: Option<Value>,
    #[serde(default)]
    pub filterable: bool,
    #[serde(default, rename = "showInPos", alias = "show_in_pos")]
    pub show_in_pos: bool,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub sort_order: i32,
}

fn empty_array() -> Value {
    Value::Array(Vec::new())
}

fn default_enabled() -> bool {
    true
}
