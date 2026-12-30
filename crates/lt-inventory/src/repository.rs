//! M04 PostgreSQL 帳本引擎。所有寫入均在單一交易內鎖定、記帳、計算 FIFO 並寫 Outbox。

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use lt_core::{ApiError, ErrorCode, ErrorDetail};
use lt_events::EventEnvelope;
use rust_decimal::Decimal;
use serde_json::Value;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::models::*;

type Tx<'a> = Transaction<'a, Postgres>;
type Pair = (Uuid, Uuid);

const LEDGER_COLUMNS: &str = "sequence, id, organization_id, warehouse_id, product_id, movement_type, quantity, unit_cost, total_cost, reference_type, reference_id, actor_id, occurred_at";
const LAYER_COLUMNS: &str = "sequence, id, organization_id, warehouse_id, product_id, source_ledger_id, original_qty, remaining_qty, remaining_value, unit_cost, received_at";

fn validation(field: &str, message: impl Into<String>) -> ApiError {
    let message = message.into();
    ApiError::new(ErrorCode::ValidationError, message.clone())
        .with_detail(ErrorDetail::new(field, message))
}

fn conflict(message: impl Into<String>) -> ApiError {
    ApiError::new(ErrorCode::Conflict, message)
}

fn database(error: sqlx::Error) -> ApiError {
    if let Some(db) = error.as_database_error() {
        if db.code().as_deref() == Some("23505") {
            return conflict("冪等鍵或單據明細重複，請使用唯一值");
        }
    }
    tracing::error!(%error, "inventory 資料庫操作失敗");
    ApiError::new(ErrorCode::InternalError, "倉存資料庫操作失敗，請稍候重試")
}

async fn organization_id(executor: impl sqlx::PgExecutor<'_>) -> Result<Uuid, ApiError> {
    sqlx::query_scalar("select id from organizations order by created_at limit 1")
        .fetch_optional(executor)
        .await
        .map_err(database)?
        .ok_or_else(|| validation("organization", "系統尚未初始化"))
}

async fn validate_product(
    executor: impl sqlx::PgExecutor<'_>,
    organization_id: Uuid,
    product_id: Uuid,
) -> Result<(), ApiError> {
    let count: i64 = sqlx::query_scalar(
        "select count(*) from products where id = $1 and organization_id = $2 and is_active",
    )
    .bind(product_id)
    .bind(organization_id)
    .fetch_one(executor)
    .await
    .map_err(database)?;
    if count == 1 {
        Ok(())
    } else {
        Err(validation("product_id", "商品不存在、已停用或不屬本組織"))
    }
}

#[derive(Debug)]
struct LockedWarehouse {
    id: Uuid,
    store_id: Uuid,
    allow_negative_stock: bool,
}

#[derive(Debug)]
struct Locks {
    warehouses: BTreeMap<Uuid, LockedWarehouse>,
    balances: BTreeMap<Pair, Decimal>,
}

/// 所有倉庫與結餘都按資源 ID 升序鎖定；倉庫鎖同時覆蓋「結餘 row 尚未存在」的首次出庫競態。
async fn lock_pairs(tx: &mut Tx<'_>, pairs: &[Pair]) -> Result<Locks, ApiError> {
    let pairs = pairs.iter().copied().collect::<BTreeSet<_>>();
    let warehouse_ids = pairs
        .iter()
        .map(|pair| pair.0)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let product_ids = pairs
        .iter()
        .map(|pair| pair.1)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let warehouses = sqlx::query_as::<_, (Uuid, Uuid, bool)>(
        "select id, store_id, allow_negative_stock from warehouses where id = any($1) and is_active order by id for update",
    )
    .bind(&warehouse_ids)
    .fetch_all(&mut **tx)
    .await
    .map_err(database)?;
    if warehouses.len() != warehouse_ids.len() {
        return Err(validation("warehouse_id", "倉庫不存在或已停用"));
    }
    let warehouses = warehouses
        .into_iter()
        .map(|(id, store_id, allow_negative_stock)| {
            (
                id,
                LockedWarehouse {
                    id,
                    store_id,
                    allow_negative_stock,
                },
            )
        })
        .collect::<BTreeMap<_, _>>();
    let balances = sqlx::query_as::<_, (Uuid, Uuid, Decimal)>(
        "select warehouse_id, product_id, quantity from warehouse_stock_balances where warehouse_id = any($1) and product_id = any($2) order by warehouse_id, product_id for update",
    )
    .bind(&warehouse_ids)
    .bind(&product_ids)
    .fetch_all(&mut **tx)
    .await
    .map_err(database)?
    .into_iter()
    .map(|(warehouse_id, product_id, quantity)| ((warehouse_id, product_id), quantity))
    .collect();
    Ok(Locks {
        warehouses,
        balances,
    })
}

fn ensure_nonnegative(locks: &Locks, deltas: &BTreeMap<Pair, Decimal>) -> Result<(), ApiError> {
    for (pair, delta) in deltas {
        let current = locks.balances.get(pair).copied().unwrap_or(Decimal::ZERO);
        let next = current + *delta;
        let allow_negative = locks
            .warehouses
            .get(&pair.0)
            .is_some_and(|warehouse| warehouse.allow_negative_stock);
        if next < Decimal::ZERO && !allow_negative {
            return Err(ApiError::new(
                ErrorCode::InvInsufficientStock,
                format!(
                    "倉庫 {} 商品 {} 庫存不足：現有 {current}，變動 {delta}",
                    pair.0, pair.1
                ),
            ));
        }
    }
    Ok(())
}

async fn append_event(
    tx: &mut Tx<'_>,
    event_type: &str,
    store_id: Option<Uuid>,
    actor_id: Uuid,
    payload: Value,
) -> Result<(), ApiError> {
    let envelope = EventEnvelope::new(
        event_type,
        payload,
        store_id.map(|id| id.to_string()).as_deref(),
        Some(&actor_id.to_string()),
    );
    let event_id = Uuid::parse_str(&envelope.event_id).map_err(|error| {
        ApiError::new(ErrorCode::InternalError, format!("事件 ID 失敗：{error}"))
    })?;
    let occurred_at = DateTime::parse_from_rfc3339(&envelope.occurred_at)
        .map_err(|error| ApiError::new(ErrorCode::InternalError, format!("事件時間失敗：{error}")))?
        .with_timezone(&Utc);
    sqlx::query(
        "insert into outbox_events (event_id, event_type, schema_version, occurred_at, store_id, actor_id, payload) values ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(event_id)
    .bind(&envelope.event_type)
    .bind(&envelope.schema_version)
    .bind(occurred_at)
    .bind(store_id)
    .bind(actor_id)
    .bind(&envelope.payload)
    .execute(&mut **tx)
    .await
    .map_err(database)?;
    Ok(())
}

#[derive(Debug, Clone)]
struct LayerInput {
    layer_id: Option<Uuid>,
    quantity: Decimal,
    unit_cost: Decimal,
    cost: Option<Decimal>,
    received_at: Option<DateTime<Utc>>,
}

impl LayerInput {
    fn new(quantity: Decimal, unit_cost: Decimal) -> Self {
        Self {
            layer_id: None,
            quantity,
            unit_cost,
            cost: None,
            received_at: None,
        }
    }

    fn to_json(&self) -> Value {
        let mut value = serde_json::json!({
            "quantity": self.quantity.to_string(),
            "unit_cost": self.unit_cost.to_string(),
        });
        if let Some(cost) = self.cost {
            value["cost"] = Value::String(cost.to_string());
        }
        if let Some(received_at) = self.received_at {
            value["received_at"] = Value::String(received_at.to_rfc3339());
        }
        if let Some(layer_id) = self.layer_id {
            value["layer_id"] = Value::String(layer_id.to_string());
        }
        value
    }
}

#[derive(Debug)]
struct LedgerInput<'a> {
    organization_id: Uuid,
    warehouse: &'a LockedWarehouse,
    product_id: Uuid,
    movement_type: &'a str,
    quantity: Decimal,
    reference_type: &'a str,
    reference_id: Uuid,
    actor_id: Uuid,
    layers: Vec<LayerInput>,
}

#[derive(Debug, serde::Deserialize)]
struct Allocation {
    layer_id: Option<Uuid>,
    quantity: Decimal,
    unit_cost: Decimal,
    cost: Decimal,
    received_at: DateTime<Utc>,
}

#[derive(Debug, sqlx::FromRow)]
struct AppendRow {
    sequence: i64,
    id: Uuid,
    organization_id: Uuid,
    warehouse_id: Uuid,
    product_id: Uuid,
    movement_type: String,
    quantity: Decimal,
    unit_cost: Decimal,
    total_cost: Decimal,
    reference_type: String,
    reference_id: Uuid,
    actor_id: Uuid,
    occurred_at: DateTime<Utc>,
    allocations: Value,
}

struct AppendResult {
    ledger: StockLedger,
    allocations: Vec<Allocation>,
}

async fn append_ledger(tx: &mut Tx<'_>, input: LedgerInput<'_>) -> Result<AppendResult, ApiError> {
    let layers = input
        .layers
        .iter()
        .map(LayerInput::to_json)
        .collect::<Vec<_>>();
    let row = sqlx::query_as::<_, AppendRow>(
        "select * from append_stock_ledger($1, $2, $3, $4, $5, $6, $7, $8, $9::jsonb)",
    )
    .bind(input.organization_id)
    .bind(input.warehouse.id)
    .bind(input.product_id)
    .bind(input.movement_type)
    .bind(input.quantity)
    .bind(input.reference_type)
    .bind(input.reference_id)
    .bind(input.actor_id)
    .bind(Value::Array(layers))
    .fetch_one(&mut **tx)
    .await
    .map_err(database)?;
    let allocations = serde_json::from_value(row.allocations).map_err(|error| {
        ApiError::new(
            ErrorCode::InternalError,
            format!("FIFO allocations 解析失敗：{error}"),
        )
    })?;
    let ledger = StockLedger {
        sequence: row.sequence,
        id: row.id,
        organization_id: row.organization_id,
        warehouse_id: row.warehouse_id,
        product_id: row.product_id,
        movement_type: row.movement_type,
        quantity: row.quantity,
        unit_cost: row.unit_cost,
        total_cost: row.total_cost,
        reference_type: row.reference_type,
        reference_id: row.reference_id,
        actor_id: row.actor_id,
        occurred_at: row.occurred_at,
    };
    Ok(AppendResult {
        ledger,
        allocations,
    })
}

pub async fn receipt(
    pool: &PgPool,
    input: &StockReceiptInput,
    actor_id: Uuid,
) -> Result<StockLedger, ApiError> {
    let tx = pool.begin().await.map_err(database)?;
    let (tx, ledger) = receipt_in_tx(tx, input, actor_id).await?;
    tx.commit().await.map_err(database)?;
    Ok(ledger)
}

pub async fn receipt_in_tx<'a>(
    mut tx: Tx<'a>,
    input: &StockReceiptInput,
    actor_id: Uuid,
) -> Result<(Tx<'a>, StockLedger), ApiError> {
    if input.quantity <= Decimal::ZERO {
        return Err(validation("quantity", "入庫數量必須大於零"));
    }
    let unit_cost = input.unit_cost;
    if unit_cost < Decimal::ZERO {
        return Err(validation("unit_cost", "單位成本不可為負數"));
    }
    let organization_id = organization_id(&mut *tx).await?;
    validate_product(&mut *tx, organization_id, input.product_id).await?;
    let pair = (input.warehouse_id, input.product_id);
    let locks = lock_pairs(&mut tx, &[pair]).await?;
    let reference_id = Uuid::nil();
    let result = append_ledger(
        &mut tx,
        LedgerInput {
            organization_id,
            warehouse: &locks.warehouses[&input.warehouse_id],
            product_id: input.product_id,
            movement_type: "receipt",
            quantity: input.quantity,
            reference_type: "inventory_receipt",
            reference_id,
            actor_id,
            layers: vec![LayerInput::new(input.quantity, unit_cost)],
        },
    )
    .await?;
    Ok((tx, result.ledger))
}

/// M03 期初庫存唯一受控入口：呼叫方持有交易，本函式不 begin／commit。
/// 與其他入庫一樣經 `append_stock_ledger` SECURITY DEFINER 函式寫入，絕不直接寫結餘。
pub async fn opening_balance_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &OpeningBalanceInput,
    actor_id: Uuid,
) -> Result<StockLedger, ApiError> {
    if input.quantity <= Decimal::ZERO {
        return Err(validation("quantity", "期初庫存數量必須大於零"));
    }
    if input.unit_cost < Decimal::ZERO {
        return Err(validation("unit_cost", "期初單位成本不可為負數"));
    }
    let organization_id = organization_id(&mut **tx).await?;
    validate_product(&mut **tx, organization_id, input.product_id).await?;
    let pair = (input.warehouse_id, input.product_id);
    let locks = lock_pairs(tx, &[pair]).await?;
    let existing: i64 = sqlx::query_scalar(
        "select count(*) from stock_ledger where warehouse_id = $1 and product_id = $2",
    )
    .bind(input.warehouse_id)
    .bind(input.product_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(database)?;
    if existing != 0 {
        return Err(conflict("此商品在此倉庫已有庫存流水，不可重複匯入期初庫存"));
    }
    let result = append_ledger(
        tx,
        LedgerInput {
            organization_id,
            warehouse: &locks.warehouses[&input.warehouse_id],
            product_id: input.product_id,
            movement_type: "opening_balance",
            quantity: input.quantity,
            reference_type: "opening_balance",
            reference_id: Uuid::nil(),
            actor_id,
            layers: vec![LayerInput::new(input.quantity, input.unit_cost)],
        },
    )
    .await?;
    Ok(result.ledger)
}

async fn pos_movement_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &PosMovementInput,
    outbound: bool,
) -> Result<PosMovementResult, ApiError> {
    if input.quantity <= Decimal::ZERO {
        return Err(validation("quantity", "POS 數量必須大於零"));
    }
    validate_product(&mut **tx, input.organization_id, input.product_id).await?;
    let pair = (input.warehouse_id, input.product_id);
    let locks = lock_pairs(tx, &[pair]).await?;
    let delta = if outbound {
        -input.quantity
    } else {
        input.quantity
    };
    if outbound {
        ensure_nonnegative(&locks, &BTreeMap::from([(pair, delta)]))?;
    }
    let layers = input
        .layers
        .iter()
        .map(|layer| LayerInput {
            layer_id: layer.layer_id,
            quantity: layer.quantity,
            unit_cost: layer.unit_cost,
            cost: Some(layer.cost),
            received_at: Some(layer.received_at),
        })
        .collect();
    let result = append_ledger(
        tx,
        LedgerInput {
            organization_id: input.organization_id,
            warehouse: &locks.warehouses[&input.warehouse_id],
            product_id: input.product_id,
            movement_type: if outbound { "pos_sale" } else { "pos_return" },
            quantity: delta,
            reference_type: if outbound { "pos_sale" } else { "pos_return" },
            reference_id: input.reference_id,
            actor_id: input.actor_id,
            layers,
        },
    )
    .await?;
    Ok(PosMovementResult {
        ledger: result.ledger,
        allocations: result
            .allocations
            .into_iter()
            .map(|allocation| PosAllocation {
                layer_id: allocation.layer_id,
                quantity: allocation.quantity,
                unit_cost: allocation.unit_cost,
                cost: allocation.cost,
                received_at: allocation.received_at,
            })
            .collect(),
    })
}

/// M06 直接結帳在建立單據 FK 之前，先按 warehouse_id, product_id 升序鎖定；
/// 避免並發單據先取 warehouse share lock，之後升紅 FOR UPDATE 造成互等死鎖。
pub async fn lock_pos_resources_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    warehouse_id: Uuid,
    product_ids: &[Uuid],
) -> Result<(), ApiError> {
    let pairs = product_ids
        .iter()
        .copied()
        .map(|product_id| (warehouse_id, product_id))
        .collect::<Vec<_>>();
    lock_pairs(tx, &pairs).await?;
    Ok(())
}

/// M06 結帳唯一 FIFO 出庫介面；呼叫方持有交易，本函式不 begin／commit。
pub async fn pos_sale_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &PosMovementInput,
) -> Result<PosMovementResult, ApiError> {
    pos_movement_in_tx(tx, input, true).await
}

/// M06 退貨唯一 FIFO 還原介面；DB 函式逐層核對原層 ID、容量、成本及時間。
pub async fn pos_return_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &PosMovementInput,
) -> Result<PosMovementResult, ApiError> {
    if input.layers.is_empty() || input.layers.iter().any(|layer| layer.layer_id.is_none()) {
        return Err(validation(
            "fifo_allocations",
            "POS 退貨必須逐項引用原 FIFO 層",
        ));
    }
    pos_movement_in_tx(tx, input, false).await
}

/// M09 收貨唯一 FIFO 建層介面；呼叫方持有交易，本函式不 begin／commit。
pub async fn purchase_receipt_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &PurchaseReceiptInput,
) -> Result<StockLedger, ApiError> {
    if input.quantity <= Decimal::ZERO || input.unit_cost <= Decimal::ZERO {
        return Err(validation("purchase", "入貨數量與單位成本必須大於零"));
    }
    validate_product(&mut **tx, input.organization_id, input.product_id).await?;
    let pair = (input.warehouse_id, input.product_id);
    let locks = lock_pairs(tx, &[pair]).await?;
    let result = append_ledger(
        tx,
        LedgerInput {
            organization_id: input.organization_id,
            warehouse: &locks.warehouses[&input.warehouse_id],
            product_id: input.product_id,
            movement_type: "purchase_receipt",
            quantity: input.quantity,
            reference_type: "purchase_receipt",
            reference_id: input.reference_id,
            actor_id: input.actor_id,
            layers: vec![LayerInput::new(input.quantity, input.unit_cost)],
        },
    )
    .await?;
    Ok(result.ledger)
}

#[derive(Debug, sqlx::FromRow)]
struct PurchaseReturnRow {
    id: Uuid,
    total_cost: Decimal,
    allocations: Value,
}

/// M09 退貨唯一 FIFO 扣層介面；DB 強制原層屬於原入貨單，杜絕跨批次偽造成本。
pub async fn purchase_return_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &PurchaseReturnInput,
) -> Result<PurchaseReturnResult, ApiError> {
    if input.quantity <= Decimal::ZERO || input.layers.is_empty() {
        return Err(validation(
            "purchase_return",
            "退貨數量必須大於零並指定原 FIFO 層",
        ));
    }
    let layer_sum = input.layers.iter().try_fold(Decimal::ZERO, |sum, layer| {
        if layer.quantity <= Decimal::ZERO {
            return Err(validation("purchase_return", "退貨層數量必須大於零"));
        }
        sum.checked_add(layer.quantity)
            .ok_or_else(|| validation("purchase_return", "退貨層數量溢出"))
    })?;
    if layer_sum != input.quantity {
        return Err(validation(
            "purchase_return",
            "退貨層數量合計必須等於退貨數量",
        ));
    }
    validate_product(&mut **tx, input.organization_id, input.product_id).await?;
    let pair = (input.warehouse_id, input.product_id);
    let _locks = lock_pairs(tx, &[pair]).await?;
    let layers = input
        .layers
        .iter()
        .map(|layer| serde_json::json!({"layer_id":layer.layer_id,"quantity":layer.quantity}))
        .collect::<Vec<_>>();
    let row = sqlx::query_as::<_, PurchaseReturnRow>(
        "select * from append_purchase_return($1,$2,$3,$4,$5,$6,$7,$8::jsonb)",
    )
    .bind(input.organization_id)
    .bind(input.warehouse_id)
    .bind(input.product_id)
    .bind(input.original_po_id)
    .bind(-input.quantity)
    .bind(input.reference_id)
    .bind(input.actor_id)
    .bind(Value::Array(layers))
    .fetch_one(&mut **tx)
    .await
    .map_err(database)?;
    let allocations = serde_json::from_value(row.allocations).map_err(|error| {
        ApiError::new(
            ErrorCode::InternalError,
            format!("採購退貨 FIFO allocations 解析失敗：{error}"),
        )
    })?;
    Ok(PurchaseReturnResult {
        ledger_id: row.id,
        total_cost: row.total_cost,
        allocations,
    })
}

pub async fn issue(
    pool: &PgPool,
    input: &StockIssueInput,
    actor_id: Uuid,
) -> Result<StockLedger, ApiError> {
    let tx = pool.begin().await.map_err(database)?;
    let (tx, ledger) = issue_in_tx(tx, input, actor_id).await?;
    tx.commit().await.map_err(database)?;
    Ok(ledger)
}

pub async fn issue_in_tx<'a>(
    mut tx: Tx<'a>,
    input: &StockIssueInput,
    actor_id: Uuid,
) -> Result<(Tx<'a>, StockLedger), ApiError> {
    if input.quantity <= Decimal::ZERO {
        return Err(validation("quantity", "出庫數量必須大於零"));
    }
    let organization_id = organization_id(&mut *tx).await?;
    validate_product(&mut *tx, organization_id, input.product_id).await?;
    let pair = (input.warehouse_id, input.product_id);
    let locks = lock_pairs(&mut tx, &[pair]).await?;
    let delta = -input.quantity;
    ensure_nonnegative(&locks, &BTreeMap::from([(pair, delta)]))?;
    let reference_id = Uuid::nil();
    let result = append_ledger(
        &mut tx,
        LedgerInput {
            organization_id,
            warehouse: &locks.warehouses[&input.warehouse_id],
            product_id: input.product_id,
            movement_type: "issue",
            quantity: delta,
            reference_type: "inventory_issue",
            reference_id,
            actor_id,
            layers: Vec::new(),
        },
    )
    .await?;
    Ok((tx, result.ledger))
}

#[derive(Debug, sqlx::FromRow)]
struct TransferRow {
    id: Uuid,
    organization_id: Uuid,
    source_warehouse_id: Uuid,
    destination_warehouse_id: Uuid,
    status: String,
    idempotency_key: String,
    actor_id: Uuid,
    created_at: DateTime<Utc>,
    completed_at: Option<DateTime<Utc>>,
    cancelled_at: Option<DateTime<Utc>>,
}

async fn transfer_lines(
    executor: impl sqlx::PgExecutor<'_>,
    transfer_id: Uuid,
) -> Result<Vec<TransferLine>, ApiError> {
    sqlx::query_as("select id, product_id, quantity from stock_transfer_lines where transfer_id = $1 order by product_id")
        .bind(transfer_id)
        .fetch_all(executor)
        .await
        .map_err(database)
}

fn transfer_model(row: TransferRow, lines: Vec<TransferLine>) -> StockTransfer {
    StockTransfer {
        id: row.id,
        organization_id: row.organization_id,
        source_warehouse_id: row.source_warehouse_id,
        destination_warehouse_id: row.destination_warehouse_id,
        status: row.status,
        idempotency_key: row.idempotency_key,
        actor_id: row.actor_id,
        created_at: row.created_at,
        completed_at: row.completed_at,
        cancelled_at: row.cancelled_at,
        lines,
    }
}

fn transfer_payload_matches(transfer: &StockTransfer, input: &CreateTransfer) -> bool {
    if transfer.source_warehouse_id != input.source_warehouse_id
        || transfer.destination_warehouse_id != input.destination_warehouse_id
        || transfer.lines.len() != input.lines.len()
    {
        return false;
    }
    let existing = transfer
        .lines
        .iter()
        .map(|line| (line.product_id, line.quantity))
        .collect::<BTreeMap<_, _>>();
    let requested = input
        .lines
        .iter()
        .map(|line| (line.product_id, line.quantity))
        .collect::<BTreeMap<_, _>>();
    existing == requested
}

async fn get_transfer_tx(
    tx: &mut Tx<'_>,
    id: Uuid,
    for_update: bool,
) -> Result<StockTransfer, ApiError> {
    let sql = if for_update {
        "select id, organization_id, source_warehouse_id, destination_warehouse_id, status, idempotency_key, actor_id, created_at, completed_at, cancelled_at from stock_transfers where id = $1 for update"
    } else {
        "select id, organization_id, source_warehouse_id, destination_warehouse_id, status, idempotency_key, actor_id, created_at, completed_at, cancelled_at from stock_transfers where id = $1"
    };
    let row = sqlx::query_as::<_, TransferRow>(sql)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(database)?
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "找不到調貨單"))?;
    let lines = transfer_lines(&mut **tx, id).await?;
    Ok(transfer_model(row, lines))
}

pub async fn get_transfer(pool: &PgPool, id: Uuid) -> Result<StockTransfer, ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    let transfer = get_transfer_tx(&mut tx, id, false).await?;
    tx.commit().await.map_err(database)?;
    Ok(transfer)
}

pub async fn get_transfer_for_update(tx: &mut Tx<'_>, id: Uuid) -> Result<StockTransfer, ApiError> {
    get_transfer_tx(tx, id, true).await
}

pub async fn create_transfer(
    pool: &PgPool,
    input: &CreateTransfer,
    actor_id: Uuid,
) -> Result<StockTransfer, ApiError> {
    let tx = pool.begin().await.map_err(database)?;
    let (tx, transfer) = create_transfer_in_tx(tx, input, actor_id).await?;
    tx.commit().await.map_err(database)?;
    Ok(transfer)
}

pub async fn create_transfer_in_tx<'a>(
    mut tx: Tx<'a>,
    input: &CreateTransfer,
    actor_id: Uuid,
) -> Result<(Tx<'a>, StockTransfer), ApiError> {
    if input.source_warehouse_id == input.destination_warehouse_id {
        return Err(validation(
            "destination_warehouse_id",
            "來源倉與目標倉不可相同",
        ));
    }
    if input.idempotency_key.trim().is_empty() || input.lines.is_empty() {
        return Err(validation(
            "idempotency_key",
            "調貨單必須有冪等鍵及至少一行明細",
        ));
    }
    let product_ids = input
        .lines
        .iter()
        .map(|line| line.product_id)
        .collect::<BTreeSet<_>>();
    if product_ids.len() != input.lines.len()
        || input
            .lines
            .iter()
            .any(|line| line.quantity <= Decimal::ZERO)
    {
        return Err(validation("lines", "調貨明細商品不可重複且數量必須大於零"));
    }
    let organization_id = organization_id(&mut *tx).await?;
    sqlx::query("select pg_advisory_xact_lock(hashtext($1))")
        .bind(format!(
            "inventory-transfer:{}",
            input.idempotency_key.trim()
        ))
        .execute(&mut *tx)
        .await
        .map_err(database)?;
    let existing: Option<Uuid> = sqlx::query_scalar(
        "select id from stock_transfers where organization_id = $1 and idempotency_key = $2",
    )
    .bind(organization_id)
    .bind(input.idempotency_key.trim())
    .fetch_optional(&mut *tx)
    .await
    .map_err(database)?;
    if let Some(id) = existing {
        let transfer = get_transfer_tx(&mut tx, id, false).await?;
        if !transfer_payload_matches(&transfer, input) {
            return Err(conflict("同一冪等鍵不可重用於不同調貨內容"));
        }
        return Ok((tx, transfer));
    }
    for product_id in product_ids {
        validate_product(&mut *tx, organization_id, product_id).await?;
    }
    let pairs = input
        .lines
        .iter()
        .flat_map(|line| {
            [
                (input.source_warehouse_id, line.product_id),
                (input.destination_warehouse_id, line.product_id),
            ]
        })
        .collect::<Vec<_>>();
    lock_pairs(&mut tx, &pairs).await?;
    let id = Uuid::new_v4();
    sqlx::query("insert into stock_transfers (id, organization_id, source_warehouse_id, destination_warehouse_id, idempotency_key, actor_id) values ($1, $2, $3, $4, $5, $6)")
        .bind(id).bind(organization_id).bind(input.source_warehouse_id).bind(input.destination_warehouse_id).bind(input.idempotency_key.trim()).bind(actor_id)
        .execute(&mut *tx).await.map_err(database)?;
    for line in &input.lines {
        sqlx::query("insert into stock_transfer_lines (id, transfer_id, product_id, quantity) values ($1, $2, $3, $4)")
            .bind(Uuid::new_v4()).bind(id).bind(line.product_id).bind(line.quantity).execute(&mut *tx).await.map_err(database)?;
    }
    let transfer = get_transfer_tx(&mut tx, id, false).await?;
    Ok((tx, transfer))
}

pub async fn complete_transfer(
    pool: &PgPool,
    id: Uuid,
    actor_id: Uuid,
) -> Result<StockTransfer, ApiError> {
    let tx = pool.begin().await.map_err(database)?;
    let (tx, transfer) = complete_transfer_in_tx(tx, id, actor_id).await?;
    tx.commit().await.map_err(database)?;
    Ok(transfer)
}

pub async fn complete_transfer_in_tx<'a>(
    mut tx: Tx<'a>,
    id: Uuid,
    actor_id: Uuid,
) -> Result<(Tx<'a>, StockTransfer), ApiError> {
    let transfer = get_transfer_tx(&mut tx, id, true).await?;
    if transfer.status == "completed" {
        return Ok((tx, transfer));
    }
    if !valid_transition(DocumentKind::Transfer, &transfer.status, "completed") {
        return Err(conflict("只有 draft 調貨單可完成"));
    }
    let pairs = transfer
        .lines
        .iter()
        .flat_map(|line| {
            [
                (transfer.source_warehouse_id, line.product_id),
                (transfer.destination_warehouse_id, line.product_id),
            ]
        })
        .collect::<Vec<_>>();
    let locks = lock_pairs(&mut tx, &pairs).await?;
    let deltas = transfer
        .lines
        .iter()
        .flat_map(|line| {
            [
                (
                    (transfer.source_warehouse_id, line.product_id),
                    -line.quantity,
                ),
                (
                    (transfer.destination_warehouse_id, line.product_id),
                    line.quantity,
                ),
            ]
        })
        .collect::<BTreeMap<_, _>>();
    ensure_nonnegative(&locks, &deltas)?;
    for line in &transfer.lines {
        let outbound = append_ledger(
            &mut tx,
            LedgerInput {
                organization_id: transfer.organization_id,
                warehouse: &locks.warehouses[&transfer.source_warehouse_id],
                product_id: line.product_id,
                movement_type: "transfer_out",
                quantity: -line.quantity,
                reference_type: "stock_transfer",
                reference_id: id,
                actor_id,
                layers: Vec::new(),
            },
        )
        .await?;
        let layers = outbound
            .allocations
            .iter()
            .map(|allocation| LayerInput {
                layer_id: None,
                quantity: allocation.quantity,
                unit_cost: allocation.unit_cost,
                cost: Some(allocation.cost),
                received_at: Some(allocation.received_at),
            })
            .collect();
        append_ledger(
            &mut tx,
            LedgerInput {
                organization_id: transfer.organization_id,
                warehouse: &locks.warehouses[&transfer.destination_warehouse_id],
                product_id: line.product_id,
                movement_type: "transfer_in",
                quantity: line.quantity,
                reference_type: "stock_transfer",
                reference_id: id,
                actor_id,
                layers,
            },
        )
        .await?;
    }
    sqlx::query("select set_stock_transfer_status($1, 'completed')")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(database)?;
    append_event(&mut tx, "stock.transfer.completed", Some(locks.warehouses[&transfer.source_warehouse_id].store_id), actor_id, serde_json::json!({"transfer_id":id,"source_warehouse_id":transfer.source_warehouse_id,"destination_warehouse_id":transfer.destination_warehouse_id})).await?;
    let completed = get_transfer_tx(&mut tx, id, false).await?;
    Ok((tx, completed))
}

pub async fn cancel_transfer(
    pool: &PgPool,
    id: Uuid,
    _actor_id: Uuid,
) -> Result<StockTransfer, ApiError> {
    let tx = pool.begin().await.map_err(database)?;
    let (tx, transfer) = cancel_transfer_in_tx(tx, id, _actor_id).await?;
    tx.commit().await.map_err(database)?;
    Ok(transfer)
}

pub async fn cancel_transfer_in_tx<'a>(
    mut tx: Tx<'a>,
    id: Uuid,
    _actor_id: Uuid,
) -> Result<(Tx<'a>, StockTransfer), ApiError> {
    let transfer = get_transfer_tx(&mut tx, id, true).await?;
    if transfer.status == "cancelled" {
        return Ok((tx, transfer));
    }
    if !valid_transition(DocumentKind::Transfer, &transfer.status, "cancelled") {
        return Err(conflict("已完成調貨單不可取消"));
    }
    sqlx::query("select set_stock_transfer_status($1, 'cancelled')")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(database)?;
    let cancelled = get_transfer_tx(&mut tx, id, false).await?;
    Ok((tx, cancelled))
}

#[derive(Debug, sqlx::FromRow)]
struct StockTakeRow {
    id: Uuid,
    organization_id: Uuid,
    warehouse_id: Uuid,
    status: String,
    idempotency_key: String,
    actor_id: Uuid,
    created_at: DateTime<Utc>,
    submitted_at: Option<DateTime<Utc>>,
    approved_at: Option<DateTime<Utc>>,
    cancelled_at: Option<DateTime<Utc>>,
}

fn stock_take_model(row: StockTakeRow, lines: Vec<StockTakeLine>) -> StockTake {
    StockTake {
        id: row.id,
        organization_id: row.organization_id,
        warehouse_id: row.warehouse_id,
        status: row.status,
        idempotency_key: row.idempotency_key,
        actor_id: row.actor_id,
        created_at: row.created_at,
        submitted_at: row.submitted_at,
        approved_at: row.approved_at,
        cancelled_at: row.cancelled_at,
        lines,
    }
}

fn stock_take_payload_matches(take: &StockTake, input: &CreateStockTake) -> bool {
    if take.warehouse_id != input.warehouse_id || take.lines.len() != input.lines.len() {
        return false;
    }
    let existing = take
        .lines
        .iter()
        .map(|line| (line.product_id, (line.actual_quantity, line.unit_cost)))
        .collect::<BTreeMap<_, _>>();
    let requested = input
        .lines
        .iter()
        .map(|line| (line.product_id, (line.actual_quantity, line.unit_cost)))
        .collect::<BTreeMap<_, _>>();
    existing == requested
}

async fn stock_take_lines(
    executor: impl sqlx::PgExecutor<'_>,
    id: Uuid,
) -> Result<Vec<StockTakeLine>, ApiError> {
    sqlx::query_as("select id, product_id, book_quantity, actual_quantity, unit_cost from stock_take_lines where stock_take_id = $1 order by product_id")
        .bind(id).fetch_all(executor).await.map_err(database)
}

async fn get_stock_take_tx(
    tx: &mut Tx<'_>,
    id: Uuid,
    for_update: bool,
) -> Result<StockTake, ApiError> {
    let sql = if for_update {
        "select id, organization_id, warehouse_id, status, idempotency_key, actor_id, created_at, submitted_at, approved_at, cancelled_at from stock_takes where id = $1 for update"
    } else {
        "select id, organization_id, warehouse_id, status, idempotency_key, actor_id, created_at, submitted_at, approved_at, cancelled_at from stock_takes where id = $1"
    };
    let row = sqlx::query_as::<_, StockTakeRow>(sql)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(database)?
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "找不到盤點單"))?;
    let lines = stock_take_lines(&mut **tx, id).await?;
    Ok(stock_take_model(row, lines))
}

pub async fn get_stock_take(pool: &PgPool, id: Uuid) -> Result<StockTake, ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    let take = get_stock_take_tx(&mut tx, id, false).await?;
    tx.commit().await.map_err(database)?;
    Ok(take)
}

pub async fn get_stock_take_for_update(tx: &mut Tx<'_>, id: Uuid) -> Result<StockTake, ApiError> {
    get_stock_take_tx(tx, id, true).await
}

pub async fn create_stock_take(
    pool: &PgPool,
    input: &CreateStockTake,
    actor_id: Uuid,
) -> Result<StockTake, ApiError> {
    let tx = pool.begin().await.map_err(database)?;
    let (tx, take) = create_stock_take_in_tx(tx, input, actor_id).await?;
    tx.commit().await.map_err(database)?;
    Ok(take)
}

pub async fn create_stock_take_in_tx<'a>(
    mut tx: Tx<'a>,
    input: &CreateStockTake,
    actor_id: Uuid,
) -> Result<(Tx<'a>, StockTake), ApiError> {
    if input.idempotency_key.trim().is_empty() || input.lines.is_empty() {
        return Err(validation(
            "idempotency_key",
            "盤點單必須有冪等鍵及至少一行明細",
        ));
    }
    let product_ids = input
        .lines
        .iter()
        .map(|line| line.product_id)
        .collect::<BTreeSet<_>>();
    if product_ids.len() != input.lines.len()
        || input.lines.iter().any(|line| {
            line.actual_quantity < Decimal::ZERO
                || line.unit_cost.is_some_and(|cost| cost < Decimal::ZERO)
        })
    {
        return Err(validation(
            "lines",
            "盤點商品不可重複、實盤不可為負且成本不可為負",
        ));
    }
    let organization_id = organization_id(&mut *tx).await?;
    sqlx::query("select pg_advisory_xact_lock(hashtext($1))")
        .bind(format!(
            "inventory-stock-take:{}",
            input.idempotency_key.trim()
        ))
        .execute(&mut *tx)
        .await
        .map_err(database)?;
    let existing: Option<Uuid> = sqlx::query_scalar(
        "select id from stock_takes where organization_id = $1 and idempotency_key = $2",
    )
    .bind(organization_id)
    .bind(input.idempotency_key.trim())
    .fetch_optional(&mut *tx)
    .await
    .map_err(database)?;
    if let Some(id) = existing {
        let take = get_stock_take_tx(&mut tx, id, false).await?;
        if !stock_take_payload_matches(&take, input) {
            return Err(conflict("同一冪等鍵不可重用於不同盤點內容"));
        }
        return Ok((tx, take));
    }
    for product_id in product_ids {
        validate_product(&mut *tx, organization_id, product_id).await?;
    }
    let pairs = input
        .lines
        .iter()
        .map(|line| (input.warehouse_id, line.product_id))
        .collect::<Vec<_>>();
    let locks = lock_pairs(&mut tx, &pairs).await?;
    let id = Uuid::new_v4();
    sqlx::query("insert into stock_takes (id, organization_id, warehouse_id, idempotency_key, actor_id) values ($1, $2, $3, $4, $5)")
        .bind(id).bind(organization_id).bind(input.warehouse_id).bind(input.idempotency_key.trim()).bind(actor_id).execute(&mut *tx).await.map_err(database)?;
    for line in &input.lines {
        let book = locks
            .balances
            .get(&(input.warehouse_id, line.product_id))
            .copied()
            .unwrap_or(Decimal::ZERO);
        sqlx::query("insert into stock_take_lines (id, stock_take_id, product_id, book_quantity, actual_quantity, unit_cost) values ($1, $2, $3, $4, $5, $6)")
            .bind(Uuid::new_v4()).bind(id).bind(line.product_id).bind(book).bind(line.actual_quantity).bind(line.unit_cost).execute(&mut *tx).await.map_err(database)?;
    }
    let take = get_stock_take_tx(&mut tx, id, false).await?;
    Ok((tx, take))
}

pub async fn submit_stock_take(
    pool: &PgPool,
    id: Uuid,
    _actor_id: Uuid,
) -> Result<StockTake, ApiError> {
    let tx = pool.begin().await.map_err(database)?;
    let (tx, take) = submit_stock_take_in_tx(tx, id, _actor_id).await?;
    tx.commit().await.map_err(database)?;
    Ok(take)
}

pub async fn submit_stock_take_in_tx<'a>(
    mut tx: Tx<'a>,
    id: Uuid,
    _actor_id: Uuid,
) -> Result<(Tx<'a>, StockTake), ApiError> {
    let take = get_stock_take_tx(&mut tx, id, true).await?;
    if take.status == "submitted" {
        return Ok((tx, take));
    }
    if !valid_transition(DocumentKind::StockTake, &take.status, "submitted") {
        return Err(conflict("只有 draft 盤點單可提交"));
    }
    sqlx::query("select set_stock_take_status($1, 'submitted')")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(database)?;
    let take = get_stock_take_tx(&mut tx, id, false).await?;
    Ok((tx, take))
}

pub async fn approve_stock_take(
    pool: &PgPool,
    id: Uuid,
    actor_id: Uuid,
) -> Result<StockTake, ApiError> {
    let tx = pool.begin().await.map_err(database)?;
    let (tx, take) = approve_stock_take_in_tx(tx, id, actor_id).await?;
    tx.commit().await.map_err(database)?;
    Ok(take)
}

pub async fn approve_stock_take_in_tx<'a>(
    mut tx: Tx<'a>,
    id: Uuid,
    actor_id: Uuid,
) -> Result<(Tx<'a>, StockTake), ApiError> {
    let take = get_stock_take_tx(&mut tx, id, true).await?;
    if take.status == "approved" {
        return Ok((tx, take));
    }
    if !valid_transition(DocumentKind::StockTake, &take.status, "approved") {
        return Err(conflict("只有 submitted 盤點單可核准"));
    }
    let pairs = take
        .lines
        .iter()
        .map(|line| (take.warehouse_id, line.product_id))
        .collect::<Vec<_>>();
    let locks = lock_pairs(&mut tx, &pairs).await?;
    for line in &take.lines {
        let current = locks
            .balances
            .get(&(take.warehouse_id, line.product_id))
            .copied()
            .unwrap_or(Decimal::ZERO);
        if current != line.book_quantity {
            return Err(conflict("提交後帳面結餘已變動，請取消並重新盤點"));
        }
    }
    let deltas = take
        .lines
        .iter()
        .map(|line| {
            (
                (take.warehouse_id, line.product_id),
                line.actual_quantity - line.book_quantity,
            )
        })
        .collect::<BTreeMap<_, _>>();
    ensure_nonnegative(&locks, &deltas)?;
    for line in &take.lines {
        let delta = line.actual_quantity - line.book_quantity;
        if delta == Decimal::ZERO {
            continue;
        }
        let layers = if delta > Decimal::ZERO {
            let latest_cost: Option<Decimal> = sqlx::query_scalar("select unit_cost from fifo_cost_layers where warehouse_id = $1 and product_id = $2 order by received_at desc, sequence desc limit 1")
                .bind(take.warehouse_id).bind(line.product_id).fetch_optional(&mut *tx).await.map_err(database)?;
            let unit_cost = line.unit_cost.or(latest_cost).unwrap_or(Decimal::ZERO);
            vec![LayerInput::new(delta, unit_cost)]
        } else {
            Vec::new()
        };
        append_ledger(
            &mut tx,
            LedgerInput {
                organization_id: take.organization_id,
                warehouse: &locks.warehouses[&take.warehouse_id],
                product_id: line.product_id,
                movement_type: "count_adjustment",
                quantity: delta,
                reference_type: "stock_take",
                reference_id: id,
                actor_id,
                layers,
            },
        )
        .await?;
    }
    sqlx::query("select set_stock_take_status($1, 'approved')")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(database)?;
    append_event(
        &mut tx,
        "stock.count.approved",
        Some(locks.warehouses[&take.warehouse_id].store_id),
        actor_id,
        serde_json::json!({"stock_take_id":id,"warehouse_id":take.warehouse_id}),
    )
    .await?;
    let take = get_stock_take_tx(&mut tx, id, false).await?;
    Ok((tx, take))
}

pub async fn cancel_stock_take(
    pool: &PgPool,
    id: Uuid,
    _actor_id: Uuid,
) -> Result<StockTake, ApiError> {
    let tx = pool.begin().await.map_err(database)?;
    let (tx, take) = cancel_stock_take_in_tx(tx, id, _actor_id).await?;
    tx.commit().await.map_err(database)?;
    Ok(take)
}

pub async fn cancel_stock_take_in_tx<'a>(
    mut tx: Tx<'a>,
    id: Uuid,
    _actor_id: Uuid,
) -> Result<(Tx<'a>, StockTake), ApiError> {
    let take = get_stock_take_tx(&mut tx, id, true).await?;
    if take.status == "cancelled" {
        return Ok((tx, take));
    }
    if !valid_transition(DocumentKind::StockTake, &take.status, "cancelled") {
        return Err(conflict("已核准盤點單不可取消"));
    }
    sqlx::query("select set_stock_take_status($1, 'cancelled')")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(database)?;
    let take = get_stock_take_tx(&mut tx, id, false).await?;
    Ok((tx, take))
}

pub async fn list_stock(
    pool: &PgPool,
    query: &StockQuery,
    allowed_warehouses: Option<&[Uuid]>,
) -> Result<Page<StockBalance>, ApiError> {
    let (page, page_size) = query.normalized();
    let is_admin = allowed_warehouses.is_none();
    let scope = allowed_warehouses.unwrap_or(&[]);
    let total = sqlx::query_scalar(
        "select count(*) from warehouse_stock_balances b where ($1::uuid is null or b.warehouse_id = $1) and ($2::uuid is null or b.product_id = $2) and ($3::boolean or b.warehouse_id = any($4))",
    )
    .bind(query.warehouse_id).bind(query.product_id).bind(is_admin).bind(scope).fetch_one(pool).await.map_err(database)?;
    let items = sqlx::query_as::<_, StockBalance>(
        "select b.organization_id, b.warehouse_id, w.code warehouse_code, w.name warehouse_name, b.product_id, p.sku, p.name product_name, b.quantity, coalesce((select sum(f.remaining_value) from fifo_cost_layers f where f.warehouse_id = b.warehouse_id and f.product_id = b.product_id), 0)::numeric(19,4) valuation from warehouse_stock_balances b join warehouses w on w.id = b.warehouse_id join products p on p.id = b.product_id where ($1::uuid is null or b.warehouse_id = $1) and ($2::uuid is null or b.product_id = $2) and ($3::boolean or b.warehouse_id = any($4)) order by w.code, p.sku limit $5 offset $6",
    )
    .bind(query.warehouse_id).bind(query.product_id).bind(is_admin).bind(scope).bind(page_size).bind(query.offset()).fetch_all(pool).await.map_err(database)?;
    Ok(Page::new(items, total, page, page_size))
}

pub async fn list_ledger(
    pool: &PgPool,
    product_id: Uuid,
    query: &ProductStockQuery,
    allowed_warehouses: Option<&[Uuid]>,
) -> Result<Page<StockLedger>, ApiError> {
    let (page, page_size) = query.normalized();
    let is_admin = allowed_warehouses.is_none();
    let scope = allowed_warehouses.unwrap_or(&[]);
    let total = sqlx::query_scalar("select count(*) from stock_ledger where product_id = $1 and ($2::uuid is null or warehouse_id = $2) and ($3::boolean or warehouse_id = any($4))")
        .bind(product_id).bind(query.warehouse_id).bind(is_admin).bind(scope).fetch_one(pool).await.map_err(database)?;
    let items = sqlx::query_as::<_, StockLedger>(
        lt_core::sql::audited_dynamic(format!("select {LEDGER_COLUMNS} from stock_ledger where product_id = $1 and ($2::uuid is null or warehouse_id = $2) and ($3::boolean or warehouse_id = any($4)) order by sequence limit $5 offset $6")),
    )
    .bind(product_id).bind(query.warehouse_id).bind(is_admin).bind(scope).bind(page_size).bind(query.offset()).fetch_all(pool).await.map_err(database)?;
    Ok(Page::new(items, total, page, page_size))
}

pub async fn list_layers(
    pool: &PgPool,
    product_id: Uuid,
    query: &ProductStockQuery,
    allowed_warehouses: Option<&[Uuid]>,
) -> Result<Page<FifoCostLayer>, ApiError> {
    let (page, page_size) = query.normalized();
    let is_admin = allowed_warehouses.is_none();
    let scope = allowed_warehouses.unwrap_or(&[]);
    let total = sqlx::query_scalar("select count(*) from fifo_cost_layers where product_id = $1 and ($2::uuid is null or warehouse_id = $2) and ($3::boolean or warehouse_id = any($4))")
        .bind(product_id).bind(query.warehouse_id).bind(is_admin).bind(scope).fetch_one(pool).await.map_err(database)?;
    let items = sqlx::query_as::<_, FifoCostLayer>(
        lt_core::sql::audited_dynamic(format!("select {LAYER_COLUMNS} from fifo_cost_layers where product_id = $1 and ($2::uuid is null or warehouse_id = $2) and ($3::boolean or warehouse_id = any($4)) order by warehouse_id, received_at, sequence limit $5 offset $6")),
    )
    .bind(product_id).bind(query.warehouse_id).bind(is_admin).bind(scope).bind(page_size).bind(query.offset()).fetch_all(pool).await.map_err(database)?;
    Ok(Page::new(items, total, page, page_size))
}
