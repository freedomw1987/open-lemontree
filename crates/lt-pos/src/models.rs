//! M06 對外模型與純定點計價；所有 API 金額只接受／輸出十進位字串。

use std::str::FromStr;

use chrono::{DateTime, NaiveDate, Utc};
use lt_core::{ApiError, ErrorCode, ErrorDetail};
use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

pub const MONEY_SCALE: u32 = 4;
pub const MAX_MONEY: &str = "999999999999999.9999";

fn deserialize_decimal<'de, D>(deserializer: D) -> Result<Decimal, D::Error>
where
    D: Deserializer<'de>,
{
    Decimal::from_str(&String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
}

fn deserialize_optional_decimal<'de, D>(deserializer: D) -> Result<Option<Decimal>, D::Error>
where
    D: Deserializer<'de>,
{
    Option::<String>::deserialize(deserializer)?
        .map(|raw| Decimal::from_str(&raw).map_err(serde::de::Error::custom))
        .transpose()
}

pub fn validation(field: &str, message: impl Into<String>) -> ApiError {
    let message = message.into();
    ApiError::new(ErrorCode::ValidationError, message.clone())
        .with_detail(ErrorDetail::new(field, message))
}

pub fn conflict(message: impl Into<String>) -> ApiError {
    ApiError::new(ErrorCode::Conflict, message)
}

fn money(value: Decimal, field: &str, positive: bool) -> Result<Decimal, ApiError> {
    if value.scale() > MONEY_SCALE {
        return Err(validation(field, "數值最多四位小數，系統不會靜默捨入"));
    }
    if (positive && value <= Decimal::ZERO) || (!positive && value < Decimal::ZERO) {
        return Err(validation(
            field,
            if positive {
                "數值必須大於零"
            } else {
                "數值不可為負數"
            },
        ));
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

fn checked_add(left: Decimal, right: Decimal, field: &str) -> Result<Decimal, ApiError> {
    left.checked_add(right)
        .ok_or_else(|| validation(field, "金額運算溢出"))
}

fn checked_mul(left: Decimal, right: Decimal, field: &str) -> Result<Decimal, ApiError> {
    left.checked_mul(right)
        .ok_or_else(|| validation(field, "金額運算溢出"))
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum DiscountKind {
    Percent,
    Fixed,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DiscountInput {
    pub kind: DiscountKind,
    #[schema(value_type=String)]
    #[serde(deserialize_with = "deserialize_decimal")]
    pub value: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CheckoutLineInput {
    pub product_id: Uuid,
    #[schema(value_type=String)]
    #[serde(deserialize_with = "deserialize_decimal")]
    pub quantity: Decimal,
    #[schema(value_type=String)]
    #[serde(deserialize_with = "deserialize_decimal")]
    pub unit_price: Decimal,
    #[schema(value_type=Option<String>)]
    #[serde(default, deserialize_with = "deserialize_optional_decimal")]
    pub discount_amount: Option<Decimal>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PaymentInput {
    pub method: String,
    pub account_id: Uuid,
    pub client_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CheckoutRequest {
    pub store_id: Uuid,
    pub warehouse_id: Uuid,
    pub currency: String,
    pub client_id: Option<Uuid>,
    pub lines: Vec<CheckoutLineInput>,
    pub discount: Option<DiscountInput>,
    #[schema(value_type=Option<String>)]
    #[serde(default, deserialize_with = "deserialize_optional_decimal")]
    pub tax_rate: Option<Decimal>,
    #[schema(value_type=Option<String>)]
    #[serde(default, deserialize_with = "deserialize_optional_decimal")]
    pub shipping_total: Option<Decimal>,
    pub payment: PaymentInput,
}

#[derive(Debug, Clone)]
pub struct CalculatedLine {
    pub product_id: Uuid,
    pub quantity: Decimal,
    pub unit_price: Decimal,
    pub discount_amount: Decimal,
    pub order_discount_amount: Decimal,
    pub gross_total: Decimal,
    pub line_total: Decimal,
    pub tax_amount: Decimal,
    pub shipping_amount: Decimal,
}

#[derive(Debug, Clone)]
pub struct CalculatedOrder {
    pub lines: Vec<CalculatedLine>,
    pub subtotal: Decimal,
    pub discount_total: Decimal,
    pub tax_total: Decimal,
    pub shipping_total: Decimal,
    pub total: Decimal,
}

fn allocate(total: Decimal, weights: &[Decimal]) -> Result<Vec<Decimal>, ApiError> {
    if weights.is_empty() || total == Decimal::ZERO {
        return Ok(vec![Decimal::ZERO; weights.len()]);
    }
    let sum = weights.iter().try_fold(Decimal::ZERO, |acc, value| {
        checked_add(acc, *value, "allocation")
    })?;
    if sum <= Decimal::ZERO {
        return Err(validation("discount", "折後小計為零時不可再分攤金額"));
    }
    let mut result = Vec::with_capacity(weights.len());
    let mut used = Decimal::ZERO;
    for (index, weight) in weights.iter().enumerate() {
        let amount = if index + 1 == weights.len() {
            total - used
        } else {
            checked_mul(total, *weight, "allocation")?
                .checked_div(sum)
                .ok_or_else(|| validation("allocation", "分攤除零"))?
                .round_dp(MONEY_SCALE)
        };
        if amount < Decimal::ZERO {
            return Err(validation("allocation", "分攤捨入造成負數，請縮小明細精度"));
        }
        used = checked_add(used, amount, "allocation")?;
        result.push(amount);
    }
    Ok(result)
}

/// 純計價：行折扣先扣，再按比例分攤整單折扣；稅以折後商品額計，運費獨立入 4003。
pub fn calculate_order(input: &CheckoutRequest) -> Result<CalculatedOrder, ApiError> {
    if input.lines.is_empty() || input.lines.len() > 100 {
        return Err(validation("lines", "訂單必須有 1 至 100 行明細"));
    }
    let mut products = std::collections::BTreeSet::new();
    let mut lines = Vec::with_capacity(input.lines.len());
    let mut subtotal = Decimal::ZERO;
    let mut line_discount_total = Decimal::ZERO;
    for (index, line) in input.lines.iter().enumerate() {
        let field = format!("lines[{index}]");
        if !products.insert(line.product_id) {
            return Err(validation(&field, "同一商品不可重複，請合併數量"));
        }
        let quantity = money(line.quantity, &format!("{field}.quantity"), true)?;
        let unit_price = money(line.unit_price, &format!("{field}.unit_price"), false)?;
        let discount = money(
            line.discount_amount.unwrap_or(Decimal::ZERO),
            &format!("{field}.discount_amount"),
            false,
        )?;
        let gross = money(
            checked_mul(quantity, unit_price, &field)?.round_dp(MONEY_SCALE),
            &field,
            false,
        )?;
        if discount > gross {
            return Err(validation(&field, "行折扣不可超過商品小計"));
        }
        let net = gross - discount;
        subtotal = checked_add(subtotal, gross, "subtotal")?;
        line_discount_total = checked_add(line_discount_total, discount, "discount_total")?;
        lines.push(CalculatedLine {
            product_id: line.product_id,
            quantity,
            unit_price,
            discount_amount: discount,
            order_discount_amount: Decimal::ZERO,
            gross_total: gross,
            line_total: net,
            tax_amount: Decimal::ZERO,
            shipping_amount: Decimal::ZERO,
        });
    }
    money(subtotal, "subtotal", false)?;
    let after_line = subtotal - line_discount_total;
    let order_discount = match &input.discount {
        None => Decimal::ZERO,
        Some(discount) => {
            let value = money(discount.value, "discount.value", false)?;
            match discount.kind {
                DiscountKind::Percent => {
                    if value > Decimal::ONE_HUNDRED {
                        return Err(validation("discount.value", "百分比折扣不可超過 100"));
                    }
                    checked_mul(after_line, value, "discount")?
                        .checked_div(Decimal::ONE_HUNDRED)
                        .ok_or_else(|| validation("discount", "折扣除零"))?
                        .round_dp(MONEY_SCALE)
                }
                DiscountKind::Fixed => value,
            }
        }
    };
    if order_discount > after_line {
        return Err(validation("discount", "整單折扣不可超過折後小計"));
    }
    let weights = lines.iter().map(|line| line.line_total).collect::<Vec<_>>();
    let allocated = allocate(order_discount, &weights)?;
    for (line, amount) in lines.iter_mut().zip(allocated) {
        line.order_discount_amount = amount;
        line.line_total -= amount;
    }
    let discount_total = line_discount_total + order_discount;
    let net = subtotal - discount_total;
    let tax_rate = money(input.tax_rate.unwrap_or(Decimal::ZERO), "tax_rate", false)?;
    if tax_rate > Decimal::from_str("1000").unwrap_or(Decimal::ONE_HUNDRED) {
        return Err(validation("tax_rate", "稅率不可超過 1000%"));
    }
    let tax_total = checked_mul(net, tax_rate, "tax_total")?
        .checked_div(Decimal::ONE_HUNDRED)
        .ok_or_else(|| validation("tax_rate", "稅率除零"))?
        .round_dp(MONEY_SCALE);
    let shipping_total = money(
        input.shipping_total.unwrap_or(Decimal::ZERO),
        "shipping_total",
        false,
    )?;
    let tax_parts = allocate(
        tax_total,
        &lines.iter().map(|line| line.line_total).collect::<Vec<_>>(),
    )?;
    let shipping_parts = allocate(
        shipping_total,
        &lines.iter().map(|line| line.line_total).collect::<Vec<_>>(),
    )?;
    for ((line, tax), shipping) in lines.iter_mut().zip(tax_parts).zip(shipping_parts) {
        line.tax_amount = tax;
        line.shipping_amount = shipping;
    }
    let total = money(net + tax_total + shipping_total, "total", false)?;
    Ok(CalculatedOrder {
        lines,
        subtotal,
        discount_total,
        tax_total,
        shipping_total,
        total,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct FifoAllocation {
    pub layer_id: Option<Uuid>,
    #[schema(value_type=String)]
    pub quantity: Decimal,
    #[schema(value_type=String)]
    pub unit_cost: Decimal,
    #[schema(value_type=String)]
    pub cost: Decimal,
    pub received_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SalesOrderLine {
    pub id: Uuid,
    pub product_id: Uuid,
    #[schema(value_type=String)]
    pub quantity: Decimal,
    #[schema(value_type=String)]
    pub unit_price: Decimal,
    #[schema(value_type=String)]
    pub discount_amount: Decimal,
    #[schema(value_type=String)]
    pub order_discount_amount: Decimal,
    #[schema(value_type=String)]
    pub gross_total: Decimal,
    #[schema(value_type=String)]
    pub line_total: Decimal,
    #[schema(value_type=String)]
    pub tax_amount: Decimal,
    #[schema(value_type=String)]
    pub shipping_amount: Decimal,
    #[schema(value_type=String)]
    pub cogs_total: Decimal,
    #[schema(value_type=String)]
    pub refunded_quantity: Decimal,
    pub fifo_allocations: Vec<FifoAllocation>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SalesPayment {
    pub id: Uuid,
    pub method: String,
    pub account_id: Uuid,
    #[schema(value_type=String)]
    pub amount: Decimal,
    pub client_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SalesOrder {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub order_no: String,
    pub store_id: Uuid,
    pub warehouse_id: Uuid,
    pub status: String,
    pub currency: String,
    #[schema(value_type=String)]
    pub subtotal: Decimal,
    #[schema(value_type=String)]
    pub discount_total: Decimal,
    #[schema(value_type=String)]
    pub tax_total: Decimal,
    #[schema(value_type=String)]
    pub shipping_total: Decimal,
    #[schema(value_type=String)]
    pub total: Decimal,
    #[schema(value_type=String)]
    pub paid_total: Decimal,
    #[schema(value_type=String)]
    pub refunded_total: Decimal,
    pub client_id: Option<Uuid>,
    pub cashier_id: Uuid,
    pub idempotency_key: String,
    pub journal_entry_id: Option<Uuid>,
    pub occurred_at: DateTime<Utc>,
    pub lines: Vec<SalesOrderLine>,
    pub payment: SalesPayment,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RefundLineInput {
    pub original_line_id: Uuid,
    #[schema(value_type=String)]
    #[serde(deserialize_with = "deserialize_decimal")]
    pub quantity: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RefundRequest {
    pub lines: Vec<RefundLineInput>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SalesReturnLine {
    pub id: Uuid,
    pub original_line_id: Uuid,
    pub product_id: Uuid,
    #[schema(value_type=String)]
    pub quantity: Decimal,
    #[schema(value_type=String)]
    pub refund_amount: Decimal,
    #[schema(value_type=String)]
    pub cogs_amount: Decimal,
    #[schema(value_type=String)]
    pub gross_refund_amount: Decimal,
    #[schema(value_type=String)]
    pub discount_reversal_amount: Decimal,
    #[schema(value_type=String)]
    pub tax_refund_amount: Decimal,
    #[schema(value_type=String)]
    pub shipping_refund_amount: Decimal,
    pub fifo_allocations: Vec<FifoAllocation>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SalesReturn {
    pub id: Uuid,
    pub return_no: String,
    pub original_order_id: Uuid,
    pub status: String,
    pub idempotency_key: String,
    #[schema(value_type=String)]
    pub refund_amount: Decimal,
    #[schema(value_type=String)]
    pub cogs_amount: Decimal,
    pub journal_entry_id: Option<Uuid>,
    pub occurred_at: DateTime<Utc>,
    pub lines: Vec<SalesReturnLine>,
}

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in=Query)]
pub struct OrderQuery {
    pub store_id: Option<Uuid>,
    pub status: Option<String>,
    /// 歷史清單預設包含全部狀態；明示 true 才只返回已入帳單據。
    pub posted_only: Option<bool>,
    /// RFC 3339 UTC instant 下限，包含此精確時刻。
    pub occurred_from: Option<DateTime<Utc>>,
    /// RFC 3339 UTC instant 上限，包含此精確時刻。
    pub occurred_to: Option<DateTime<Utc>>,
    #[param(minimum = 1, maximum = 1000000)]
    pub page: Option<i64>,
    #[param(minimum = 1, maximum = 100)]
    pub per_page: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in=Query)]
pub struct ProductQuery {
    pub q: Option<String>,
    #[param(minimum = 1, maximum = 1000000)]
    pub page: Option<i64>,
    #[param(minimum = 1, maximum = 100)]
    pub per_page: Option<i64>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: i64,
    pub page: i64,
    pub per_page: i64,
    pub next_page: Option<i64>,
    pub total_pages: i64,
}
impl<T> Page<T> {
    pub fn new(items: Vec<T>, total: i64, page: i64, per_page: i64) -> Self {
        let total_pages = if total == 0 {
            0
        } else {
            (total + per_page - 1) / per_page
        };
        let next_page = (page < total_pages).then_some(page + 1);
        Self {
            items,
            total,
            page,
            per_page,
            next_page,
            total_pages,
        }
    }
}

pub fn page_offset(page: i64, per_page: i64) -> Result<(i64, i64, i64), ApiError> {
    if !(1..=1_000_000).contains(&page) || !(1..=100).contains(&per_page) {
        return Err(ApiError::new(
            ErrorCode::InvalidPagination,
            "page 必須為 1..=1000000，per_page 必須為 1..=100",
        ));
    }
    let offset = (page - 1)
        .checked_mul(per_page)
        .ok_or_else(|| ApiError::new(ErrorCode::InvalidPagination, "分頁 offset 溢出"))?;
    Ok((page, per_page, offset))
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, ToSchema)]
pub struct PosProduct {
    pub id: Uuid,
    pub sku: String,
    pub barcode: String,
    pub name: String,
    #[schema(value_type=String)]
    pub price: Decimal,
    pub currency: String,
    pub unit: String,
    pub custom_fields: serde_json::Value,
}

#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in=Query)]
pub struct DayCloseQuery {
    /// Deprecated：舊 UTC 會計日；新客戶端應改用 occurred_from／occurred_to。
    pub date: Option<NaiveDate>,
    pub store_id: Uuid,
    /// RFC 3339 UTC instant 下限，包含界線；按業務單據 occurred_at 過濾。
    pub occurred_from: Option<DateTime<Utc>>,
    /// RFC 3339 UTC instant 上限，包含界線；按業務單據 occurred_at 過濾。
    pub occurred_to: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PaymentSummary {
    pub method: String,
    pub account_code: String,
    #[schema(value_type=String)]
    pub gross_received: Decimal,
    #[schema(value_type=String)]
    pub refunded: Decimal,
    #[schema(value_type=String)]
    pub net_received: Decimal,
}

#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in=Query)]
pub struct DayCloseEntryQuery {
    pub store_id: Uuid,
    /// RFC 3339 UTC instant 下限，包含界線；必須與 occurred_to 成對。
    pub occurred_from: Option<DateTime<Utc>>,
    /// RFC 3339 UTC instant 上限，包含界線；必須與 occurred_from 成對。
    pub occurred_to: Option<DateTime<Utc>>,
    #[param(minimum = 1, maximum = 1000000)]
    pub page: Option<i64>,
    #[param(minimum = 1, maximum = 100)]
    pub per_page: Option<i64>,
}

#[derive(Debug, Clone, Serialize, ToSchema, sqlx::FromRow)]
pub struct DayCloseEntry {
    /// 銷售單或退貨單 ID。
    pub id: Uuid,
    /// sale／return。
    pub kind: String,
    /// income／refund。
    pub direction: String,
    pub order_id: Uuid,
    pub order_no: String,
    pub return_id: Option<Uuid>,
    pub return_no: Option<String>,
    pub journal_entry_id: Option<Uuid>,
    pub occurred_at: DateTime<Utc>,
    pub status: String,
    pub payment_method: String,
    pub currency: String,
    #[schema(value_type=String)]
    pub gross_sales: Decimal,
    #[schema(value_type=String)]
    pub discount_total: Decimal,
    #[schema(value_type=String)]
    pub refund_total: Decimal,
    #[schema(value_type=String)]
    pub net_income: Decimal,
    pub sale_count: i64,
    pub return_count: i64,
}

fn day_close_entry_items_schema() -> utoipa::openapi::schema::Array {
    utoipa::openapi::schema::Array::new(utoipa::openapi::schema::Ref::from_schema_name(
        "DayCloseEntry",
    ))
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct DayCloseEntryPage {
    #[schema(schema_with = day_close_entry_items_schema)]
    pub items: Vec<DayCloseEntry>,
    pub total: i64,
    pub page: i64,
    pub per_page: i64,
    pub next_page: Option<i64>,
    pub total_pages: i64,
}

impl DayCloseEntryPage {
    pub fn new(items: Vec<DayCloseEntry>, total: i64, page: i64, per_page: i64) -> Self {
        let page = Page::new(items, total, page, per_page);
        Self {
            items: page.items,
            total: page.total,
            page: page.page,
            per_page: page.per_page,
            next_page: page.next_page,
            total_pages: page.total_pages,
        }
    }
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct DayClose {
    /// 只喺 deprecated UTC-date 請求有值；新窗口請求使用 occurred_from／occurred_to。
    pub date: Option<NaiveDate>,
    pub occurred_from: Option<DateTime<Utc>>,
    pub occurred_to: Option<DateTime<Utc>>,
    pub store_id: Uuid,
    #[schema(value_type=String)]
    pub gross_sales: Decimal,
    #[schema(value_type=String)]
    pub discount_total: Decimal,
    #[schema(value_type=String)]
    pub refund_total: Decimal,
    #[schema(value_type=String)]
    pub net_income: Decimal,
    #[schema(value_type=String)]
    pub cogs_total: Decimal,
    #[schema(value_type=String)]
    pub gross_profit: Decimal,
    pub sale_count: i64,
    pub return_count: i64,
    pub payments: Vec<PaymentSummary>,
}

pub fn valid_order_transition(current: &str, next: &str) -> bool {
    current == next
        || matches!(
            (current, next),
            ("pending", "completed" | "cancelled")
                | ("completed", "partially_refunded" | "refunded")
                | ("partially_refunded", "refunded")
        )
}

pub fn gross_profit(net_income: Decimal, cogs: Decimal) -> Decimal {
    net_income - cogs
}

/// 退貨金額以「原行累計比例 − 已退累計」計，避免多次部分退貨捨入漂移。
pub fn cumulative_part(
    original: Decimal,
    original_qty: Decimal,
    cumulative_qty: Decimal,
    previous: Decimal,
) -> Result<Decimal, ApiError> {
    let target = checked_mul(original, cumulative_qty, "refund")?
        .checked_div(original_qty)
        .ok_or_else(|| validation("quantity", "原訂單數量不可為零"))?
        .round_dp(MONEY_SCALE);
    Ok(target - previous)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;
    fn d(value: &str) -> Decimal {
        Decimal::from_str(value).unwrap()
    }
    fn input(discount: Option<DiscountInput>) -> CheckoutRequest {
        CheckoutRequest {
            store_id: Uuid::new_v4(),
            warehouse_id: Uuid::new_v4(),
            currency: "HKD".into(),
            client_id: None,
            lines: vec![
                CheckoutLineInput {
                    product_id: Uuid::new_v4(),
                    quantity: d("2"),
                    unit_price: d("100"),
                    discount_amount: Some(d("1.25")),
                },
                CheckoutLineInput {
                    product_id: Uuid::new_v4(),
                    quantity: d("3"),
                    unit_price: d("33.33"),
                    discount_amount: None,
                },
            ],
            discount,
            tax_rate: Some(d("5")),
            shipping_total: Some(d("8.88")),
            payment: PaymentInput {
                method: "cash".into(),
                account_id: Uuid::new_v4(),
                client_id: None,
            },
        }
    }
    #[test]
    fn m06_unit_percent_fixed_tax_shipping_are_exact() {
        let calculated = calculate_order(&input(Some(DiscountInput {
            kind: DiscountKind::Percent,
            value: d("10"),
        })))
        .unwrap();
        assert_eq!(
            (
                calculated.subtotal,
                calculated.discount_total,
                calculated.tax_total,
                calculated.shipping_total,
                calculated.total
            ),
            (
                d("299.99"),
                d("31.1240"),
                d("13.4433"),
                d("8.88"),
                d("291.1893")
            )
        );
        let fixed = calculate_order(&input(Some(DiscountInput {
            kind: DiscountKind::Fixed,
            value: d("2.50"),
        })))
        .unwrap();
        assert_eq!(fixed.discount_total, d("3.75"));
    }
    #[test]
    fn m06_unit_state_machine_rejects_terminal_and_skipped_transitions() {
        for (from, to, valid) in [
            ("pending", "completed", true),
            ("pending", "cancelled", true),
            ("pending", "refunded", false),
            ("completed", "partially_refunded", true),
            ("partially_refunded", "refunded", true),
            ("refunded", "completed", false),
            ("cancelled", "completed", false),
        ] {
            assert_eq!(valid_order_transition(from, to), valid, "{from} -> {to}");
        }
    }
    #[test]
    fn m06_unit_gross_profit_and_cumulative_refund_are_exact() {
        assert_eq!(gross_profit(d("500"), d("50")), d("450"));
        assert_eq!(
            cumulative_part(d("100"), d("3"), d("2"), d("33.3333")).unwrap(),
            d("33.3334")
        );
        assert!(calculate_order(&input(Some(DiscountInput {
            kind: DiscountKind::Fixed,
            value: d("999999")
        })))
        .is_err());
    }
}
