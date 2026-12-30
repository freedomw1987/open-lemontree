//! M09 對外模型與純定點計算；API 數量與金額只接受／輸出十進位字串。

use std::collections::BTreeSet;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use lt_core::{ApiError, ErrorCode, ErrorDetail};
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Deserializer, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

pub const MONEY_SCALE: u32 = 4;
pub const MAX_MONEY: &str = "999999999999999.9999";

fn decimal_string<'de, D>(deserializer: D) -> Result<Decimal, D::Error>
where
    D: Deserializer<'de>,
{
    Decimal::from_str(&String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
}

pub fn validation(field: &str, message: impl Into<String>) -> ApiError {
    let message = message.into();
    ApiError::new(ErrorCode::ValidationError, message.clone())
        .with_detail(ErrorDetail::new(field, message))
}

pub fn conflict(message: impl Into<String>) -> ApiError {
    ApiError::new(ErrorCode::Conflict, message)
}

pub fn money(value: Decimal, field: &str) -> Result<Decimal, ApiError> {
    if value.scale() > MONEY_SCALE {
        return Err(validation(field, "數值最多四位小數，系統不會靜默捨入"));
    }
    if value <= Decimal::ZERO {
        return Err(validation(field, "數值必須大於零"));
    }
    if value
        > Decimal::from_str(MAX_MONEY)
            .map_err(|error| ApiError::new(ErrorCode::InternalError, error.to_string()))?
    {
        return Err(validation(field, "數值超出 NUMERIC(19,4) 安全上限"));
    }
    let mut normalized = value;
    normalized.rescale(MONEY_SCALE);
    Ok(normalized)
}

pub fn page_offset(page: i64, page_size: i64) -> (i64, i64, i64) {
    let page = page.clamp(1, 1_000_000);
    let page_size = page_size.clamp(1, 100);
    let offset = (page - 1).checked_mul(page_size).unwrap_or(i64::MAX);
    (page, page_size, offset)
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, ToSchema)]
pub struct Supplier {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub code: String,
    pub name: String,
    pub contact_name: String,
    pub phone: String,
    pub payment_terms: String,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct CreateSupplier {
    pub code: String,
    pub name: String,
    pub contact_name: String,
    pub phone: String,
    pub payment_terms: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct UpdateSupplier {
    pub name: String,
    pub contact_name: String,
    pub phone: String,
    pub payment_terms: String,
    pub is_active: bool,
}

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SupplierQuery {
    pub q: Option<String>,
    pub status: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

impl SupplierQuery {
    pub fn normalized(&self) -> Result<(i64, i64, i64, Option<bool>), ApiError> {
        let active = match self.status.as_deref() {
            None | Some("all") => None,
            Some("active") => Some(true),
            Some("inactive") => Some(false),
            _ => {
                return Err(validation(
                    "status",
                    "供應商狀態只允許 active／inactive／all",
                ))
            }
        };
        if self.q.as_ref().is_some_and(|q| q.chars().count() > 200) {
            return Err(validation("q", "關鍵字不可超過 200 字元"));
        }
        let (page, size, offset) =
            page_offset(self.page.unwrap_or(1), self.page_size.unwrap_or(20));
        Ok((page, size, offset, active))
    }
}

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

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct PurchaseLineInput {
    pub product_id: Uuid,
    #[schema(value_type = String)]
    #[serde(deserialize_with = "decimal_string")]
    pub quantity: Decimal,
    #[schema(value_type = String)]
    #[serde(deserialize_with = "decimal_string")]
    pub unit_cost: Decimal,
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct ReceivePurchaseInput {
    pub supplier_id: Uuid,
    pub warehouse_id: Uuid,
    pub currency: String,
    pub paid_method: String,
    pub lines: Vec<PurchaseLineInput>,
}

#[derive(Debug, Clone)]
pub struct CalculatedLine {
    pub product_id: Uuid,
    pub quantity: Decimal,
    pub unit_cost: Decimal,
    pub line_cost: Decimal,
}

pub fn calculate_lines(
    input: &[PurchaseLineInput],
) -> Result<(Vec<CalculatedLine>, Decimal), ApiError> {
    if input.is_empty() || input.len() > 100 {
        return Err(validation("lines", "入貨單必須有 1 至 100 行明細"));
    }
    let mut products = BTreeSet::new();
    let mut lines = Vec::with_capacity(input.len());
    let mut total = Decimal::ZERO;
    for (index, line) in input.iter().enumerate() {
        let field = format!("lines[{index}]");
        if !products.insert(line.product_id) {
            return Err(validation(&field, "同一商品不可重複，請合併數量"));
        }
        let quantity = money(line.quantity, &format!("{field}.quantity"))?;
        let unit_cost = money(line.unit_cost, &format!("{field}.unit_cost"))?;
        let line_cost = quantity
            .checked_mul(unit_cost)
            .ok_or_else(|| validation(&field, "行成本運算溢出"))?
            .round_dp_with_strategy(MONEY_SCALE, RoundingStrategy::MidpointAwayFromZero);
        let line_cost = money(line_cost, &format!("{field}.line_cost"))?;
        total = total
            .checked_add(line_cost)
            .ok_or_else(|| validation("total_cost", "入貨總成本溢出"))?;
        let mut normalized_total = total;
        normalized_total.rescale(MONEY_SCALE);
        if normalized_total
            > Decimal::from_str(MAX_MONEY)
                .map_err(|error| ApiError::new(ErrorCode::InternalError, error.to_string()))?
        {
            return Err(validation(
                "total_cost",
                "總成本超出 NUMERIC(19,4) 安全上限",
            ));
        }
        total = normalized_total;
        lines.push(CalculatedLine {
            product_id: line.product_id,
            quantity,
            unit_cost,
            line_cost,
        });
    }
    Ok((lines, total))
}

/// 將退貨數量依原 PO FIFO 層順序分配；只使用定點運算並拒絕超過可退容量。
pub fn allocate_return_quantities(
    layers: &[(Uuid, Decimal)],
    quantity: Decimal,
) -> Result<Vec<(Uuid, Decimal)>, ApiError> {
    let mut outstanding = money(quantity, "quantity")?;
    let mut result = Vec::new();
    for (id, remaining) in layers {
        if outstanding == Decimal::ZERO {
            break;
        }
        if *remaining < Decimal::ZERO {
            return Err(conflict("FIFO 層剩餘數量不可為負"));
        }
        let take = (*remaining).min(outstanding);
        if take > Decimal::ZERO {
            result.push((*id, take));
            outstanding -= take;
        }
    }
    if outstanding > Decimal::ZERO {
        return Err(conflict("原入貨批次剩餘數量不足，不可退貨"));
    }
    Ok(result)
}

pub fn status_after_return(quantity: Decimal, returned: Decimal) -> Result<&'static str, ApiError> {
    if quantity <= Decimal::ZERO || returned < Decimal::ZERO || returned > quantity {
        return Err(conflict("退貨數量狀態無效"));
    }
    Ok(if returned == Decimal::ZERO {
        "received"
    } else if returned == quantity {
        "returned"
    } else {
        "partially_returned"
    })
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PurchaseOrderLine {
    pub id: Uuid,
    pub product_id: Uuid,
    #[schema(value_type = String)]
    pub quantity: Decimal,
    #[schema(value_type = String)]
    pub unit_cost: Decimal,
    #[schema(value_type = String)]
    pub line_cost: Decimal,
    #[schema(value_type = String)]
    pub returned_quantity: Decimal,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PurchaseOrder {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub po_no: String,
    pub supplier_id: Uuid,
    pub supplier_code: String,
    pub supplier_name: String,
    pub warehouse_id: Uuid,
    pub status: String,
    pub currency: String,
    #[schema(value_type = String)]
    pub total_cost: Decimal,
    pub paid_method: String,
    pub idempotency_key: String,
    pub journal_entry_id: Option<Uuid>,
    pub ledger_ids: Vec<Uuid>,
    pub received_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub lines: Vec<PurchaseOrderLine>,
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct ReturnLineInput {
    pub original_line_id: Uuid,
    #[schema(value_type = String)]
    #[serde(deserialize_with = "decimal_string")]
    pub quantity: Decimal,
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct ReturnPurchaseInput {
    pub lines: Vec<ReturnLineInput>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PurchaseReturnLine {
    pub id: Uuid,
    pub original_line_id: Uuid,
    pub product_id: Uuid,
    #[schema(value_type = String)]
    pub quantity: Decimal,
    #[schema(value_type = String)]
    pub unit_cost: Decimal,
    #[schema(value_type = String)]
    pub line_cost: Decimal,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PurchaseReturn {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub return_no: String,
    pub original_po_id: Uuid,
    pub status: String,
    pub idempotency_key: String,
    #[schema(value_type = String)]
    pub total_cost: Decimal,
    pub journal_entry_id: Option<Uuid>,
    pub ledger_ids: Vec<Uuid>,
    pub actor_id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub lines: Vec<PurchaseReturnLine>,
}

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PurchaseOrderQuery {
    pub q: Option<String>,
    pub supplier_id: Option<Uuid>,
    pub status: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

impl PurchaseOrderQuery {
    pub fn normalized(&self) -> Result<(i64, i64, i64), ApiError> {
        if self.status.as_deref().is_some_and(|status| {
            ![
                "pending",
                "received",
                "partially_returned",
                "returned",
                "cancelled",
                "all",
            ]
            .contains(&status)
        }) {
            return Err(validation("status", "入貨單狀態無效"));
        }
        if self.q.as_ref().is_some_and(|q| q.chars().count() > 200) {
            return Err(validation("q", "關鍵字不可超過 200 字元"));
        }
        Ok(page_offset(
            self.page.unwrap_or(1),
            self.page_size.unwrap_or(20),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn m09_unit_total_is_exact_and_rejects_bad_inputs() {
        let input = vec![
            PurchaseLineInput {
                product_id: Uuid::new_v4(),
                quantity: dec("2"),
                unit_cost: dec("10.0001"),
            },
            PurchaseLineInput {
                product_id: Uuid::new_v4(),
                quantity: dec("3"),
                unit_cost: dec("12.3456"),
            },
            PurchaseLineInput {
                product_id: Uuid::new_v4(),
                quantity: dec("1"),
                unit_cost: dec("0.3333"),
            },
        ];
        fn dec(raw: &str) -> Decimal {
            Decimal::from_str(raw).unwrap()
        }
        let (_, total) = calculate_lines(&input).unwrap();
        assert_eq!(total, dec("57.3703"));
        let tie = vec![PurchaseLineInput {
            product_id: Uuid::new_v4(),
            quantity: dec("1.25"),
            unit_cost: dec("0.0002"),
        }];
        assert_eq!(calculate_lines(&tie).unwrap().1, dec("0.0003"));
        let mut negative = input.clone();
        negative[0].quantity = dec("-1");
        assert!(calculate_lines(&negative).is_err());
        let mut too_precise = input.clone();
        too_precise[0].unit_cost = dec("1.00001");
        assert!(calculate_lines(&too_precise).is_err());
    }

    #[test]
    fn m09_unit_return_allocation_state_machine_and_pagination_are_bounded() {
        let first = Uuid::new_v4();
        let second = Uuid::new_v4();
        assert_eq!(
            allocate_return_quantities(&[(first, dec("1")), (second, dec("2"))], dec("2.5"))
                .unwrap(),
            vec![(first, dec("1")), (second, dec("1.5"))]
        );
        assert!(allocate_return_quantities(&[(first, dec("1"))], dec("1.0001")).is_err());
        assert_eq!(
            status_after_return(dec("10"), dec("0")).unwrap(),
            "received"
        );
        assert_eq!(
            status_after_return(dec("10"), dec("3")).unwrap(),
            "partially_returned"
        );
        assert_eq!(
            status_after_return(dec("10"), dec("10")).unwrap(),
            "returned"
        );
        assert!(status_after_return(dec("10"), dec("10.0001")).is_err());
        assert_eq!(
            page_offset(i64::MAX, i64::MAX),
            (1_000_000, 100, 99_999_900)
        );
        assert_eq!(page_offset(-9, 0), (1, 1, 0));
        fn dec(raw: &str) -> Decimal {
            Decimal::from_str(raw).unwrap()
        }
    }
}
