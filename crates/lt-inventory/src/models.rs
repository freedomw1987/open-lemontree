//! M04 API 與帳本模型；所有數量／成本均為定點十進位。

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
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
#[into_params(parameter_in = Query)]
pub struct StockQuery {
    pub warehouse_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

impl StockQuery {
    pub fn normalized(&self) -> (i64, i64) {
        let (page, page_size, _) =
            page_offset(self.page.unwrap_or(1), self.page_size.unwrap_or(20));
        (page, page_size)
    }

    pub fn offset(&self) -> i64 {
        page_offset(self.page.unwrap_or(1), self.page_size.unwrap_or(20)).2
    }
}

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ProductStockQuery {
    pub warehouse_id: Option<Uuid>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

impl ProductStockQuery {
    pub fn normalized(&self) -> (i64, i64) {
        let (page, page_size, _) =
            page_offset(self.page.unwrap_or(1), self.page_size.unwrap_or(20));
        (page, page_size)
    }

    pub fn offset(&self) -> i64 {
        page_offset(self.page.unwrap_or(1), self.page_size.unwrap_or(20)).2
    }
}

pub fn page_offset(page: i64, page_size: i64) -> (i64, i64, i64) {
    let page = page.clamp(1, 1_000_000);
    let page_size = page_size.clamp(1, 100);
    let offset = (page - 1).checked_mul(page_size).unwrap_or(i64::MAX);
    (page, page_size, offset)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentKind {
    Transfer,
    StockTake,
}

pub fn valid_transition(kind: DocumentKind, current: &str, next: &str) -> bool {
    matches!(
        (kind, current, next),
        (DocumentKind::Transfer, "draft", "completed" | "cancelled")
            | (DocumentKind::StockTake, "draft", "submitted" | "cancelled")
            | (
                DocumentKind::StockTake,
                "submitted",
                "approved" | "cancelled"
            )
    )
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, ToSchema)]
pub struct StockBalance {
    pub organization_id: Uuid,
    pub warehouse_id: Uuid,
    pub warehouse_code: String,
    pub warehouse_name: String,
    pub product_id: Uuid,
    pub sku: String,
    pub product_name: String,
    #[schema(value_type = String)]
    pub quantity: Decimal,
    #[schema(value_type = String)]
    pub valuation: Decimal,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, ToSchema)]
pub struct StockLedger {
    pub sequence: i64,
    pub id: Uuid,
    pub organization_id: Uuid,
    pub warehouse_id: Uuid,
    pub product_id: Uuid,
    pub movement_type: String,
    #[schema(value_type = String)]
    pub quantity: Decimal,
    #[schema(value_type = String)]
    pub unit_cost: Decimal,
    #[schema(value_type = String)]
    pub total_cost: Decimal,
    pub reference_type: String,
    pub reference_id: Uuid,
    pub actor_id: Uuid,
    pub occurred_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, ToSchema)]
pub struct FifoCostLayer {
    pub sequence: i64,
    pub id: Uuid,
    pub organization_id: Uuid,
    pub warehouse_id: Uuid,
    pub product_id: Uuid,
    pub source_ledger_id: Uuid,
    #[schema(value_type = String)]
    pub original_qty: Decimal,
    #[schema(value_type = String)]
    pub remaining_qty: Decimal,
    #[schema(value_type = String)]
    pub remaining_value: Decimal,
    #[schema(value_type = String)]
    pub unit_cost: Decimal,
    pub received_at: DateTime<Utc>,
}

/// M03 期初庫存匯入的受控輸入；只能由呼叫方交易內的 M04 介面寫入。
#[derive(Debug, Clone)]
pub struct OpeningBalanceInput {
    pub warehouse_id: Uuid,
    pub product_id: Uuid,
    pub quantity: Decimal,
    pub unit_cost: Decimal,
    pub reference_id: Uuid,
}

/// M06 退貨還原原 FIFO 層的輸入；`layer_id=None` 僅供一般入庫，POS 退貨會拒絕。
#[derive(Debug, Clone)]
pub struct PosLayerInput {
    pub layer_id: Option<Uuid>,
    pub quantity: Decimal,
    pub unit_cost: Decimal,
    pub cost: Decimal,
    pub received_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct PosMovementInput {
    pub organization_id: Uuid,
    pub warehouse_id: Uuid,
    pub product_id: Uuid,
    pub quantity: Decimal,
    pub reference_id: Uuid,
    pub actor_id: Uuid,
    pub layers: Vec<PosLayerInput>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PosAllocation {
    pub layer_id: Option<Uuid>,
    pub quantity: Decimal,
    pub unit_cost: Decimal,
    pub cost: Decimal,
    pub received_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct PosMovementResult {
    pub ledger: StockLedger,
    pub allocations: Vec<PosAllocation>,
}

/// M09 入貨收貨建層輸入；由呼叫方交易內使用，與一般入庫共用不可變帳本引擎。
#[derive(Debug, Clone)]
pub struct PurchaseReceiptInput {
    pub organization_id: Uuid,
    pub warehouse_id: Uuid,
    pub product_id: Uuid,
    pub quantity: Decimal,
    pub unit_cost: Decimal,
    pub reference_id: Uuid,
    pub actor_id: Uuid,
}

/// M09 退貨原層扣減輸入；layer_id 必須指向 original_po_id 建立的 FIFO 層。
#[derive(Debug, Clone)]
pub struct PurchaseLayerInput {
    pub layer_id: Uuid,
    pub quantity: Decimal,
}

#[derive(Debug, Clone)]
pub struct PurchaseReturnInput {
    pub organization_id: Uuid,
    pub warehouse_id: Uuid,
    pub product_id: Uuid,
    pub original_po_id: Uuid,
    pub quantity: Decimal,
    pub reference_id: Uuid,
    pub actor_id: Uuid,
    pub layers: Vec<PurchaseLayerInput>,
}

#[derive(Debug, Clone)]
pub struct PurchaseReturnResult {
    pub ledger_id: Uuid,
    pub total_cost: Decimal,
    pub allocations: Vec<PosAllocation>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct StockReceiptInput {
    pub warehouse_id: Uuid,
    pub product_id: Uuid,
    #[schema(value_type = String)]
    pub quantity: Decimal,
    #[schema(value_type = String)]
    pub unit_cost: Decimal,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct StockIssueInput {
    pub warehouse_id: Uuid,
    pub product_id: Uuid,
    #[schema(value_type = String)]
    pub quantity: Decimal,
    /// 出庫成本一律由 FIFO 決定；保留呢個 optional 欄位只為兼容舊 client，提供時會忽略。
    #[schema(value_type = Option<String>)]
    pub unit_cost: Option<Decimal>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct TransferLineInput {
    pub product_id: Uuid,
    #[schema(value_type = String)]
    pub quantity: Decimal,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateTransfer {
    pub source_warehouse_id: Uuid,
    pub destination_warehouse_id: Uuid,
    pub idempotency_key: String,
    pub lines: Vec<TransferLineInput>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, ToSchema)]
pub struct TransferLine {
    pub id: Uuid,
    pub product_id: Uuid,
    #[schema(value_type = String)]
    pub quantity: Decimal,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct StockTransfer {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub source_warehouse_id: Uuid,
    pub destination_warehouse_id: Uuid,
    pub status: String,
    pub idempotency_key: String,
    pub actor_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub cancelled_at: Option<DateTime<Utc>>,
    pub lines: Vec<TransferLine>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct StockTakeLineInput {
    pub product_id: Uuid,
    #[schema(value_type = String)]
    pub actual_quantity: Decimal,
    #[schema(value_type = Option<String>)]
    pub unit_cost: Option<Decimal>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateStockTake {
    pub warehouse_id: Uuid,
    pub idempotency_key: String,
    pub lines: Vec<StockTakeLineInput>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, ToSchema)]
pub struct StockTakeLine {
    pub id: Uuid,
    pub product_id: Uuid,
    #[schema(value_type = String)]
    pub book_quantity: Decimal,
    #[schema(value_type = String)]
    pub actual_quantity: Decimal,
    #[schema(value_type = Option<String>)]
    pub unit_cost: Option<Decimal>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct StockTake {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub warehouse_id: Uuid,
    pub status: String,
    pub idempotency_key: String,
    pub actor_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub submitted_at: Option<DateTime<Utc>>,
    pub approved_at: Option<DateTime<Utc>>,
    pub cancelled_at: Option<DateTime<Utc>>,
    pub lines: Vec<StockTakeLine>,
}

#[cfg(test)]
mod tests {
    use super::{page_offset, valid_transition, DocumentKind};

    #[test]
    fn m04_l08_page_offset_is_bounded_and_overflow_safe() {
        assert_eq!(page_offset(2, 100), (2, 100, 100));
        assert_eq!(page_offset(i64::MAX, 100), (1_000_000, 100, 99_999_900));
        assert_eq!(page_offset(-9, 0), (1, 1, 0));
    }

    #[test]
    fn m04_l08_document_state_machines_reject_skips_and_terminal_mutation() {
        assert!(valid_transition(
            DocumentKind::Transfer,
            "draft",
            "completed"
        ));
        assert!(valid_transition(
            DocumentKind::Transfer,
            "draft",
            "cancelled"
        ));
        assert!(!valid_transition(
            DocumentKind::Transfer,
            "cancelled",
            "completed"
        ));
        assert!(valid_transition(
            DocumentKind::StockTake,
            "draft",
            "submitted"
        ));
        assert!(valid_transition(
            DocumentKind::StockTake,
            "submitted",
            "approved"
        ));
        assert!(!valid_transition(
            DocumentKind::StockTake,
            "draft",
            "approved"
        ));
        assert!(!valid_transition(
            DocumentKind::StockTake,
            "approved",
            "cancelled"
        ));
    }
}
