//! M02 對外資料模型與四大主檔 CRUD 輸入。

use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

/// 統一分頁回應。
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

/// 列表共用篩選；status 為 active／inactive／all。
#[derive(Debug, Clone, Deserialize, IntoParams)]
pub struct ListQuery {
    pub q: Option<String>,
    pub status: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

impl ListQuery {
    pub fn validate(&self) -> Result<(), String> {
        match self.status.as_deref() {
            None | Some("active" | "inactive" | "all") => Ok(()),
            Some(status) => Err(format!(
                "未知 status：{status}；只接受 active、inactive、all"
            )),
        }
    }

    pub fn normalized(&self) -> (String, Option<bool>, i64, i64) {
        let page = self.page.unwrap_or(1).max(1);
        let page_size = self.page_size.unwrap_or(20).clamp(1, 100);
        let status = match self.status.as_deref() {
            Some("active") => Some(true),
            Some("inactive") => Some(false),
            _ => None,
        };
        (
            self.q.clone().unwrap_or_default().trim().to_lowercase(),
            status,
            page,
            page_size,
        )
    }
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Employee {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub role_id: Uuid,
    pub role: String,
    pub is_active: bool,
    pub store_ids: Vec<Uuid>,
    pub warehouse_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateEmployee {
    pub name: String,
    pub email: String,
    pub password: String,
    pub role_id: Uuid,
    pub store_ids: Vec<Uuid>,
    pub warehouse_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpdateEmployee {
    pub name: String,
    pub email: String,
    pub password: Option<String>,
    pub role_id: Uuid,
    pub store_ids: Vec<Uuid>,
    pub warehouse_ids: Vec<Uuid>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Role {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub permissions: Vec<String>,
    pub is_system: bool,
    pub is_active: bool,
    pub employee_count: i64,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateRole {
    pub name: String,
    pub description: Option<String>,
    pub permissions: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpdateRole {
    pub name: String,
    pub description: Option<String>,
    pub permissions: Vec<String>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Store {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub default_pos_warehouse_id: Option<Uuid>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateStore {
    pub code: String,
    pub name: String,
    pub default_pos_warehouse_id: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpdateStore {
    pub code: String,
    pub name: String,
    pub default_pos_warehouse_id: Option<Uuid>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Warehouse {
    pub id: Uuid,
    pub store_id: Uuid,
    pub code: String,
    pub name: String,
    pub is_default: bool,
    pub allow_negative_stock: bool,
    pub is_active: bool,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateWarehouse {
    pub store_id: Uuid,
    pub code: String,
    pub name: String,
    pub is_default: Option<bool>,
    pub allow_negative_stock: bool,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpdateWarehouse {
    pub store_id: Uuid,
    pub code: String,
    pub name: String,
    pub is_default: Option<bool>,
    pub allow_negative_stock: bool,
    pub is_active: bool,
}
