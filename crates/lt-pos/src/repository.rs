//! M06 PostgreSQL 編排：所有寫入共用 caller transaction，嚴格先 M04 後 M05。

use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use chrono::{DateTime, Utc};
use lt_accounting::models::{EntrySide, PostJournalLine, PostJournalRequest};
use lt_accounting::repository::{ensure_pos_coa_in_tx, post_journal_in_tx};
use lt_core::{ApiError, ErrorCode};
use lt_events::EventEnvelope;
use lt_inventory::models::{PosLayerInput, PosMovementInput};
use lt_inventory::repository::{lock_pos_resources_in_tx, pos_return_in_tx, pos_sale_in_tx};
use rust_decimal::Decimal;
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::models::*;

type Tx<'a> = Transaction<'a, Postgres>;
const ORDER_COLUMNS:&str="id,organization_id,order_no,store_id,warehouse_id,status,currency,subtotal,discount_total,tax_total,shipping_total,total,paid_total,refunded_total,client_id,cashier_id,idempotency_key,journal_entry_id,occurred_at";
const LINE_COLUMNS:&str="order_id,id,product_id,quantity,unit_price,discount_amount,order_discount_amount,gross_total,line_total,tax_amount,shipping_amount,cogs_total,refunded_quantity,fifo_allocations";
const RETURN_COLUMNS:&str="id,return_no,original_order_id,status,idempotency_key,refund_amount,cogs_amount,journal_entry_id,occurred_at";

fn database(error: sqlx::Error) -> ApiError {
    if let Some(db) = error.as_database_error() {
        let message = db.message();
        if db.code().as_deref() == Some("23505") {
            return conflict("冪等鍵或單據編號重複，請使用唯一值");
        }
        if db.code().as_deref() == Some("23503") {
            return validation("reference", "關聯主檔不存在");
        }
        if matches!(db.code().as_deref(), Some("P0001" | "23514"))
            && (message.contains("refund")
                || message.contains("POS")
                || message.contains("completed"))
        {
            return conflict(message);
        }
        if matches!(
            db.code().as_deref(),
            Some("22000" | "22003" | "22P02" | "23514")
        ) {
            return validation("payload", message);
        }
    }
    tracing::error!(%error,"POS 資料庫操作失敗");
    ApiError::new(ErrorCode::InternalError, "POS 資料庫操作失敗，請稍候重試")
}

fn validate_key(key: &str) -> Result<String, ApiError> {
    let key = key.trim();
    if key.is_empty() || key.chars().count() > 200 {
        return Err(validation(
            "idempotency_key",
            "Idempotency-Key 必填且不可超過 200 字元",
        ));
    }
    Ok(key.to_string())
}

fn fingerprint<T: serde::Serialize>(value: &T) -> Result<String, ApiError> {
    let bytes = serde_json::to_vec(value)
        .map_err(|error| validation("payload", format!("請求無法序列化：{error}")))?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}

#[derive(Debug, sqlx::FromRow)]
struct OrderRow {
    id: Uuid,
    organization_id: Uuid,
    order_no: String,
    store_id: Uuid,
    warehouse_id: Uuid,
    status: String,
    currency: String,
    subtotal: Decimal,
    discount_total: Decimal,
    tax_total: Decimal,
    shipping_total: Decimal,
    total: Decimal,
    paid_total: Decimal,
    refunded_total: Decimal,
    client_id: Option<Uuid>,
    cashier_id: Uuid,
    idempotency_key: String,
    journal_entry_id: Option<Uuid>,
    occurred_at: DateTime<Utc>,
}
#[derive(Debug, sqlx::FromRow)]
struct LineRow {
    order_id: Uuid,
    id: Uuid,
    product_id: Uuid,
    quantity: Decimal,
    unit_price: Decimal,
    discount_amount: Decimal,
    order_discount_amount: Decimal,
    gross_total: Decimal,
    line_total: Decimal,
    tax_amount: Decimal,
    shipping_amount: Decimal,
    cogs_total: Decimal,
    refunded_quantity: Decimal,
    fifo_allocations: Value,
}
#[derive(Debug, sqlx::FromRow)]
struct PaymentRow {
    order_id: Uuid,
    id: Uuid,
    method: String,
    account_id: Uuid,
    amount: Decimal,
    client_id: Option<Uuid>,
}
#[derive(Debug, sqlx::FromRow)]
struct ReturnRow {
    id: Uuid,
    return_no: String,
    original_order_id: Uuid,
    status: String,
    idempotency_key: String,
    refund_amount: Decimal,
    cogs_amount: Decimal,
    journal_entry_id: Option<Uuid>,
    occurred_at: DateTime<Utc>,
}
#[derive(Debug, sqlx::FromRow)]
struct ReturnLineRow {
    id: Uuid,
    original_line_id: Uuid,
    product_id: Uuid,
    quantity: Decimal,
    refund_amount: Decimal,
    cogs_amount: Decimal,
    gross_refund_amount: Decimal,
    discount_reversal_amount: Decimal,
    tax_refund_amount: Decimal,
    shipping_refund_amount: Decimal,
    fifo_allocations: Value,
}

fn allocations(value: Value) -> Result<Vec<FifoAllocation>, ApiError> {
    match serde_json::from_value(value) {
        Ok(allocations) => Ok(allocations),
        Err(error) => {
            // 既有壞資料不可拖死全組織歷史訂單；新寫入則由 DB 形狀不變式拒絕。
            tracing::warn!(%error, "FIFO 拆解形狀異常，該行以空拆解回應，不中斷歷史查詢");
            Ok(Vec::new())
        }
    }
}

async fn order_row(
    tx: &mut Tx<'_>,
    organization_id: Uuid,
    id: Uuid,
    lock: bool,
) -> Result<OrderRow, ApiError> {
    let sql = if lock {
        format!("select {ORDER_COLUMNS} from sales_orders where organization_id=$1 and id=$2 for update")
    } else {
        format!("select {ORDER_COLUMNS} from sales_orders where organization_id=$1 and id=$2")
    };
    sqlx::query_as::<_, OrderRow>(lt_core::sql::audited_dynamic(sql))
        .bind(organization_id)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(database)?
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "找不到銷售單"))
}

fn order_from_parts(
    row: OrderRow,
    lines: Vec<LineRow>,
    payment: PaymentRow,
) -> Result<SalesOrder, ApiError> {
    let lines = lines
        .into_iter()
        .map(|line| {
            Ok(SalesOrderLine {
                id: line.id,
                product_id: line.product_id,
                quantity: line.quantity,
                unit_price: line.unit_price,
                discount_amount: line.discount_amount,
                order_discount_amount: line.order_discount_amount,
                gross_total: line.gross_total,
                line_total: line.line_total,
                tax_amount: line.tax_amount,
                shipping_amount: line.shipping_amount,
                cogs_total: line.cogs_total,
                refunded_quantity: line.refunded_quantity,
                fifo_allocations: allocations(line.fifo_allocations)?,
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    Ok(SalesOrder {
        id: row.id,
        organization_id: row.organization_id,
        order_no: row.order_no,
        store_id: row.store_id,
        warehouse_id: row.warehouse_id,
        status: row.status,
        currency: row.currency,
        subtotal: row.subtotal,
        discount_total: row.discount_total,
        tax_total: row.tax_total,
        shipping_total: row.shipping_total,
        total: row.total,
        paid_total: row.paid_total,
        refunded_total: row.refunded_total,
        client_id: row.client_id,
        cashier_id: row.cashier_id,
        idempotency_key: row.idempotency_key,
        journal_entry_id: row.journal_entry_id,
        occurred_at: row.occurred_at,
        lines,
        payment: SalesPayment {
            id: payment.id,
            method: payment.method,
            account_id: payment.account_id,
            amount: payment.amount,
            client_id: payment.client_id,
        },
    })
}

async fn order_model(tx: &mut Tx<'_>, row: OrderRow) -> Result<SalesOrder, ApiError> {
    let lines = sqlx::query_as::<_, LineRow>(lt_core::sql::audited_dynamic(format!(
        "select {LINE_COLUMNS} from sales_order_lines where order_id=$1 order by product_id,id"
    )))
    .bind(row.id)
    .fetch_all(&mut **tx)
    .await
    .map_err(database)?;
    let payment = sqlx::query_as::<_, PaymentRow>(
        "select order_id,id,method,account_id,amount,client_id from sales_payments where order_id=$1",
    )
    .bind(row.id)
    .fetch_one(&mut **tx)
    .await
    .map_err(database)?;
    order_from_parts(row, lines, payment)
}

async fn return_model(tx: &mut Tx<'_>, row: ReturnRow) -> Result<SalesReturn, ApiError> {
    let lines=sqlx::query_as::<_,ReturnLineRow>("select id,original_line_id,product_id,quantity,refund_amount,cogs_amount,gross_refund_amount,discount_reversal_amount,tax_refund_amount,shipping_refund_amount,fifo_allocations from sales_return_lines where return_id=$1 order by original_line_id")
        .bind(row.id).fetch_all(&mut **tx).await.map_err(database)?.into_iter().map(|line|Ok(SalesReturnLine {
            id:line.id,original_line_id:line.original_line_id,product_id:line.product_id,quantity:line.quantity,refund_amount:line.refund_amount,
            cogs_amount:line.cogs_amount,gross_refund_amount:line.gross_refund_amount,discount_reversal_amount:line.discount_reversal_amount,
            tax_refund_amount:line.tax_refund_amount,shipping_refund_amount:line.shipping_refund_amount,fifo_allocations:allocations(line.fifo_allocations)?,
        })).collect::<Result<Vec<_>,ApiError>>()?;
    Ok(SalesReturn {
        id: row.id,
        return_no: row.return_no,
        original_order_id: row.original_order_id,
        status: row.status,
        idempotency_key: row.idempotency_key,
        refund_amount: row.refund_amount,
        cogs_amount: row.cogs_amount,
        journal_entry_id: row.journal_entry_id,
        occurred_at: row.occurred_at,
        lines,
    })
}

async fn append_event(
    tx: &mut Tx<'_>,
    event_type: &str,
    store_id: Uuid,
    actor_id: Uuid,
    payload: Value,
) -> Result<(), ApiError> {
    let envelope = EventEnvelope::new(
        event_type,
        payload,
        Some(&store_id.to_string()),
        Some(&actor_id.to_string()),
    );
    let event_id = Uuid::parse_str(&envelope.event_id)
        .map_err(|error| ApiError::new(ErrorCode::InternalError, error.to_string()))?;
    let occurred_at = DateTime::parse_from_rfc3339(&envelope.occurred_at)
        .map_err(|error| ApiError::new(ErrorCode::InternalError, error.to_string()))?
        .with_timezone(&Utc);
    sqlx::query("insert into outbox_events(event_id,event_type,schema_version,occurred_at,store_id,actor_id,payload) values($1,$2,$3,$4,$5,$6,$7)")
        .bind(event_id).bind(&envelope.event_type).bind(&envelope.schema_version).bind(occurred_at).bind(store_id).bind(actor_id).bind(&envelope.payload)
        .execute(&mut **tx).await.map_err(database)?;
    Ok(())
}

async fn validate_context(
    tx: &mut Tx<'_>,
    input: &CheckoutRequest,
    organization_id: Uuid,
) -> Result<(), ApiError> {
    let valid:bool=sqlx::query_scalar("select exists(select 1 from warehouses w join stores s on s.id=w.store_id where w.id=$1 and s.organization_id=$2 and w.store_id=$3 and w.is_active and s.is_active)")
        .bind(input.warehouse_id).bind(organization_id).bind(input.store_id).fetch_one(&mut **tx).await.map_err(database)?;
    if !valid {
        return Err(validation("warehouse_id", "門店／倉庫不存在、停用或未綁定"));
    }
    let currency: String =
        sqlx::query_scalar("select base_currency from organizations where id=$1")
            .bind(organization_id)
            .fetch_one(&mut **tx)
            .await
            .map_err(database)?;
    if input.currency != currency {
        return Err(validation("currency", "訂單幣種必須等於組織基準幣種"));
    }
    let client = if input.payment.method == "credit" {
        input.payment.client_id.or(input.client_id)
    } else {
        input.client_id
    };
    if let Some(client_id) = client {
        let exists: bool = sqlx::query_scalar(
            "select exists(select 1 from clients where id=$1 and organization_id=$2 and is_active)",
        )
        .bind(client_id)
        .bind(organization_id)
        .fetch_one(&mut **tx)
        .await
        .map_err(database)?;
        if !exists {
            return Err(validation("client_id", "客戶不存在、已停用或不屬本組織"));
        }
    }
    Ok(())
}

async fn insert_pending(
    tx: &mut Tx<'_>,
    organization_id: Uuid,
    actor_id: Uuid,
    key: String,
    hash: String,
    input: &CheckoutRequest,
) -> Result<Uuid, ApiError> {
    let calculated = calculate_order(input)?;
    validate_context(tx, input, organization_id).await?;
    if !["cash", "bank", "credit"].contains(&input.payment.method.as_str()) {
        return Err(validation(
            "payment.method",
            "付款方式只允許 cash／bank／credit",
        ));
    }
    if input.payment.method == "credit" && input.payment.client_id.or(input.client_id).is_none() {
        return Err(validation("payment.client_id", "應收付款必須標注客戶"));
    }
    if input.client_id.is_some()
        && input.payment.client_id.is_some()
        && input.client_id != input.payment.client_id
    {
        return Err(validation(
            "payment.client_id",
            "訂單客戶與應收往來客戶必須一致",
        ));
    }
    let id = Uuid::new_v4();
    let order_no = format!("SO-{}", id.simple().to_string()[..12].to_uppercase());
    let order_json = serde_json::json!({
        "id":id,"organization_id":organization_id,"order_no":order_no,"store_id":input.store_id,
        "warehouse_id":input.warehouse_id,"currency":input.currency,"subtotal":calculated.subtotal,
        "discount_total":calculated.discount_total,"tax_total":calculated.tax_total,
        "shipping_total":calculated.shipping_total,"total":calculated.total,
        "client_id":input.client_id.or(input.payment.client_id),"cashier_id":actor_id,
        "idempotency_key":key,"request_hash":hash,
    });
    let lines_json = calculated
        .lines
        .iter()
        .map(|line| {
            serde_json::json!({
                "id":Uuid::new_v4(),"product_id":line.product_id,"quantity":line.quantity,
                "unit_price":line.unit_price,"discount_amount":line.discount_amount,
                "order_discount_amount":line.order_discount_amount,"gross_total":line.gross_total,
                "line_total":line.line_total,"tax_amount":line.tax_amount,"shipping_amount":line.shipping_amount,
            })
        })
        .collect::<Vec<_>>();
    let payment_json = serde_json::json!({
        "id":Uuid::new_v4(),"method":input.payment.method,"account_id":input.payment.account_id,
        "amount":calculated.total,"client_id":input.payment.client_id.or(input.client_id),
    });
    sqlx::query("select pos_insert_order($1::jsonb,$2::jsonb,$3::jsonb)")
        .bind(order_json)
        .bind(Value::Array(lines_json))
        .bind(payment_json)
        .execute(&mut **tx)
        .await
        .map_err(database)?;
    Ok(id)
}

fn journal_line(
    code: &str,
    side: EntrySide,
    amount: Decimal,
    party: Option<(Uuid, String)>,
) -> Option<PostJournalLine> {
    (amount > Decimal::ZERO).then(|| PostJournalLine {
        account_code: code.into(),
        side,
        amount,
        party_type: party.as_ref().map(|_| "client".into()),
        party_id: party.as_ref().map(|value| value.0),
        party_name: party.map(|value| value.1),
    })
}

async fn party(
    tx: &mut Tx<'_>,
    client_id: Option<Uuid>,
) -> Result<Option<(Uuid, String)>, ApiError> {
    match client_id {
        None => Ok(None),
        Some(id) => Ok(Some(
            sqlx::query_as::<_, (Uuid, String)>("select id,name from clients where id=$1")
                .bind(id)
                .fetch_one(&mut **tx)
                .await
                .map_err(database)?,
        )),
    }
}

async fn lock_accounts(
    tx: &mut Tx<'_>,
    organization_id: Uuid,
    account_id: Uuid,
    codes: &[&str],
) -> Result<(), ApiError> {
    let mut ids = sqlx::query_scalar::<_, Uuid>(
        "select id from accounts where organization_id=$1 and code=any($2)",
    )
    .bind(organization_id)
    .bind(codes)
    .fetch_all(&mut **tx)
    .await
    .map_err(database)?;
    ids.push(account_id);
    ids.sort();
    ids.dedup();
    sqlx::query("select id from accounts where id=any($1) order by id for update")
        .bind(ids)
        .execute(&mut **tx)
        .await
        .map_err(database)?;
    Ok(())
}

async fn complete_order_tx(
    tx: &mut Tx<'_>,
    organization_id: Uuid,
    actor_id: Uuid,
    order_id: Uuid,
) -> Result<SalesOrder, ApiError> {
    let row = order_row(tx, organization_id, order_id, true).await?;
    if row.status == "completed" {
        return order_model(tx, row).await;
    }
    if row.status != "pending" {
        return Err(conflict(format!("訂單狀態 {} 不可結帳", row.status)));
    }
    let mut lines = sqlx::query_as::<_, LineRow>(lt_core::sql::audited_dynamic(format!(
        "select {LINE_COLUMNS} from sales_order_lines where order_id=$1 order by product_id,id"
    )))
    .bind(order_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(database)?;
    lines.sort_by_key(|line| line.product_id);
    for line in &mut lines {
        let movement = pos_sale_in_tx(
            tx,
            &PosMovementInput {
                organization_id,
                warehouse_id: row.warehouse_id,
                product_id: line.product_id,
                quantity: line.quantity,
                reference_id: order_id,
                actor_id,
                layers: Vec::new(),
            },
        )
        .await?;
        line.cogs_total = movement.ledger.total_cost;
        line.fifo_allocations = serde_json::to_value(movement.allocations)
            .map_err(|error| ApiError::new(ErrorCode::InternalError, error.to_string()))?;
        sqlx::query("select pos_set_sale_line_cogs($1,$2,$3::jsonb)")
            .bind(line.id)
            .bind(line.cogs_total)
            .bind(&line.fifo_allocations)
            .execute(&mut **tx)
            .await
            .map_err(database)?;
    }
    ensure_pos_coa_in_tx(tx, organization_id).await?;
    let payment = sqlx::query_as::<_, PaymentRow>(
        "select order_id,id,method,account_id,amount,client_id from sales_payments where order_id=$1",
    )
    .bind(order_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(database)?;
    let account_code: String =
        sqlx::query_scalar("select code from accounts where id=$1 and organization_id=$2")
            .bind(payment.account_id)
            .bind(organization_id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(database)?
            .ok_or_else(|| validation("payment.account_id", "付款科目不存在"))?;
    let expected = match payment.method.as_str() {
        "cash" => "1001",
        "bank" => "1002",
        "credit" => "1101",
        _ => return Err(validation("payment.method", "付款方式無效")),
    };
    if account_code != expected {
        return Err(validation(
            "payment.account_id",
            format!("{} 必須使用科目 {expected}", payment.method),
        ));
    }
    lock_accounts(
        tx,
        organization_id,
        payment.account_id,
        &[
            "1001", "1002", "1101", "1201", "2002", "4001", "4002", "4003", "5101",
        ],
    )
    .await?;
    let ar = party(tx, payment.client_id.or(row.client_id)).await?;
    if payment.method == "credit" && ar.is_none() {
        return Err(validation("payment.client_id", "應收付款必須標注客戶"));
    }
    let mut journal = Vec::new();
    journal.extend(journal_line(
        &account_code,
        EntrySide::Debit,
        row.total,
        if payment.method == "credit" {
            ar.clone()
        } else {
            None
        },
    ));
    journal.extend(journal_line("4001", EntrySide::Credit, row.subtotal, None));
    journal.extend(journal_line(
        "4002",
        EntrySide::Debit,
        row.discount_total,
        None,
    ));
    journal.extend(journal_line("2002", EntrySide::Credit, row.tax_total, None));
    journal.extend(journal_line(
        "4003",
        EntrySide::Credit,
        row.shipping_total,
        None,
    ));
    let cogs = lines.iter().try_fold(Decimal::ZERO, |sum, line| {
        sum.checked_add(line.cogs_total)
            .ok_or_else(|| validation("cogs", "COGS 溢出"))
    })?;
    journal.extend(journal_line("5101", EntrySide::Debit, cogs, None));
    journal.extend(journal_line("1201", EntrySide::Credit, cogs, None));
    if journal.len() < 2 {
        return Err(validation("total", "零金額且零成本訂單無法產生複式分錄"));
    }
    let entry = post_journal_in_tx(
        tx,
        PostJournalRequest {
            organization_id,
            actor_id,
            entry_date: row.occurred_at.naive_utc().date(),
            memo: format!("POS sale {}", row.order_no),
            source_type: "pos_sale".into(),
            source_id: Some(order_id.to_string()),
            base_currency: row.currency.clone(),
            orig_currency: None,
            exchange_rate: None,
            idempotency_key: format!("pos:sale:{order_id}"),
            lines: journal,
        },
    )
    .await?;
    sqlx::query("select pos_complete_sales_order($1,$2)")
        .bind(order_id)
        .bind(entry.id)
        .execute(&mut **tx)
        .await
        .map_err(database)?;
    append_event(tx,"order.completed",row.store_id,actor_id,serde_json::json!({"order_id":order_id,"order_no":row.order_no,"total":row.total.to_string(),"journal_entry_id":entry.id})).await?;
    let row = order_row(tx, organization_id, order_id, false).await?;
    order_model(tx, row).await
}

async fn idempotent_existing(
    tx: &mut Tx<'_>,
    organization_id: Uuid,
    key: &str,
    hash: &str,
) -> Result<Option<Uuid>, ApiError> {
    let existing = sqlx::query_as::<_, (Uuid, String)>(
        "select id,request_hash from sales_orders where organization_id=$1 and idempotency_key=$2",
    )
    .bind(organization_id)
    .bind(key)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database)?;
    if let Some((id, existing_hash)) = existing {
        if existing_hash != hash {
            return Err(conflict("同一 Idempotency-Key 不可重用於不同結帳內容"));
        }
        return Ok(Some(id));
    }
    Ok(None)
}

/// M06 結帳共享交易介面；呼叫方負責 begin／commit，失敗整筆回滾。
pub async fn checkout_in_tx(
    tx: &mut Tx<'_>,
    organization_id: Uuid,
    actor_id: Uuid,
    key: &str,
    input: &CheckoutRequest,
) -> Result<SalesOrder, ApiError> {
    let key = validate_key(key)?;
    let hash = fingerprint(input)?;
    sqlx::query("select pg_advisory_xact_lock(hashtext($1))")
        .bind(format!("pos:checkout:{organization_id}:{key}"))
        .execute(&mut **tx)
        .await
        .map_err(database)?;
    if let Some(id) = idempotent_existing(tx, organization_id, &key, &hash).await? {
        let row = order_row(tx, organization_id, id, false).await?;
        return order_model(tx, row).await;
    }
    let mut product_ids = input
        .lines
        .iter()
        .map(|line| line.product_id)
        .collect::<Vec<_>>();
    product_ids.sort();
    lock_pos_resources_in_tx(tx, input.warehouse_id, &product_ids).await?;
    ensure_pos_coa_in_tx(tx, organization_id).await?;
    lock_accounts(
        tx,
        organization_id,
        input.payment.account_id,
        &[
            "1001", "1002", "1101", "1201", "2002", "4001", "4002", "4003", "5101",
        ],
    )
    .await?;
    let id = insert_pending(tx, organization_id, actor_id, key, hash, input).await?;
    complete_order_tx(tx, organization_id, actor_id, id).await
}

pub async fn checkout(
    pool: &PgPool,
    organization_id: Uuid,
    actor_id: Uuid,
    key: &str,
    input: &CheckoutRequest,
) -> Result<SalesOrder, ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    let result = checkout_in_tx(&mut tx, organization_id, actor_id, key, input).await?;
    tx.commit().await.map_err(database)?;
    Ok(result)
}

pub async fn create_pending(
    pool: &PgPool,
    organization_id: Uuid,
    actor_id: Uuid,
    key: &str,
    input: &CheckoutRequest,
) -> Result<SalesOrder, ApiError> {
    let tx = pool.begin().await.map_err(database)?;
    let (tx, order) = create_pending_in_tx(tx, organization_id, actor_id, key, input).await?;
    tx.commit().await.map_err(database)?;
    Ok(order)
}

pub async fn create_pending_in_tx<'a>(
    mut tx: Tx<'a>,
    organization_id: Uuid,
    actor_id: Uuid,
    key: &str,
    input: &CheckoutRequest,
) -> Result<(Tx<'a>, SalesOrder), ApiError> {
    let key = validate_key(key)?;
    let hash = fingerprint(input)?;
    sqlx::query("select pg_advisory_xact_lock(hashtext($1))")
        .bind(format!("pos:checkout:{organization_id}:{key}"))
        .execute(&mut *tx)
        .await
        .map_err(database)?;
    let id = match idempotent_existing(&mut tx, organization_id, &key, &hash).await? {
        Some(id) => id,
        None => insert_pending(&mut tx, organization_id, actor_id, key, hash, input).await?,
    };
    let row = order_row(&mut tx, organization_id, id, false).await?;
    let result = order_model(&mut tx, row).await?;
    Ok((tx, result))
}

pub async fn complete_pending(
    pool: &PgPool,
    organization_id: Uuid,
    actor_id: Uuid,
    order_id: Uuid,
    key: &str,
) -> Result<SalesOrder, ApiError> {
    let tx = pool.begin().await.map_err(database)?;
    let (tx, order) = complete_pending_in_tx(tx, organization_id, actor_id, order_id, key).await?;
    tx.commit().await.map_err(database)?;
    Ok(order)
}

pub async fn complete_pending_in_tx<'a>(
    mut tx: Tx<'a>,
    organization_id: Uuid,
    actor_id: Uuid,
    order_id: Uuid,
    key: &str,
) -> Result<(Tx<'a>, SalesOrder), ApiError> {
    let key = validate_key(key)?;
    sqlx::query("select pg_advisory_xact_lock(hashtext($1))")
        .bind(format!("pos:checkout:{organization_id}:{key}"))
        .execute(&mut *tx)
        .await
        .map_err(database)?;
    let actual: String = sqlx::query_scalar(
        "select idempotency_key from sales_orders where organization_id=$1 and id=$2",
    )
    .bind(organization_id)
    .bind(order_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database)?
    .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "找不到銷售單"))?;
    if actual != key {
        return Err(conflict("結帳 Idempotency-Key 與原銷售單不符"));
    }
    let result = complete_order_tx(&mut tx, organization_id, actor_id, order_id).await?;
    Ok((tx, result))
}

pub async fn cancel_pending(
    pool: &PgPool,
    organization_id: Uuid,
    order_id: Uuid,
) -> Result<SalesOrder, ApiError> {
    let tx = pool.begin().await.map_err(database)?;
    let (tx, order) = cancel_pending_in_tx(tx, organization_id, order_id).await?;
    tx.commit().await.map_err(database)?;
    Ok(order)
}

pub async fn cancel_pending_in_tx<'a>(
    mut tx: Tx<'a>,
    organization_id: Uuid,
    order_id: Uuid,
) -> Result<(Tx<'a>, SalesOrder), ApiError> {
    let row = order_row(&mut tx, organization_id, order_id, true).await?;
    if row.status != "pending" {
        return Err(conflict("只有 pending 銷售單可取消"));
    }
    sqlx::query("select pos_cancel_sales_order($1)")
        .bind(order_id)
        .execute(&mut *tx)
        .await
        .map_err(database)?;
    let row = order_row(&mut tx, organization_id, order_id, false).await?;
    let result = order_model(&mut tx, row).await?;
    Ok((tx, result))
}

pub async fn get_order(
    pool: &PgPool,
    organization_id: Uuid,
    id: Uuid,
) -> Result<SalesOrder, ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    let row = order_row(&mut tx, organization_id, id, false).await?;
    let result = order_model(&mut tx, row).await?;
    tx.commit().await.map_err(database)?;
    Ok(result)
}

pub async fn get_order_for_update(
    tx: &mut Tx<'_>,
    organization_id: Uuid,
    id: Uuid,
) -> Result<SalesOrder, ApiError> {
    let row = order_row(tx, organization_id, id, true).await?;
    order_model(tx, row).await
}

#[derive(Debug)]
struct RefundCalculation {
    original: LineRow,
    quantity: Decimal,
    refund: Decimal,
    cogs: Decimal,
    gross: Decimal,
    discount: Decimal,
    tax: Decimal,
    shipping: Decimal,
    allocations: Vec<FifoAllocation>,
}

fn refund_allocations(
    original: &[FifoAllocation],
    previous: &[FifoAllocation],
    quantity: Decimal,
) -> Result<Vec<FifoAllocation>, ApiError> {
    let mut outstanding = quantity;
    let mut result = Vec::new();
    for layer in original {
        if outstanding == Decimal::ZERO {
            break;
        }
        let used = previous
            .iter()
            .filter(|past| past.layer_id == layer.layer_id)
            .try_fold(Decimal::ZERO, |sum, past| {
                sum.checked_add(past.quantity)
                    .ok_or_else(|| validation("refund", "退貨數量溢出"))
            })?;
        let available = layer.quantity - used;
        let take = available.min(outstanding);
        if take == Decimal::ZERO {
            continue;
        }
        let past_cost = previous
            .iter()
            .filter(|past| past.layer_id == layer.layer_id)
            .try_fold(Decimal::ZERO, |sum, past| {
                sum.checked_add(past.cost)
                    .ok_or_else(|| validation("refund", "退貨成本溢出"))
            })?;
        let cumulative = used + take;
        let target = if cumulative == layer.quantity {
            layer.cost
        } else {
            (cumulative * layer.unit_cost).round_dp(MONEY_SCALE)
        };
        result.push(FifoAllocation {
            layer_id: layer.layer_id,
            quantity: take,
            unit_cost: layer.unit_cost,
            cost: target - past_cost,
            received_at: layer.received_at,
        });
        outstanding -= take;
    }
    if outstanding > Decimal::ZERO {
        return Err(conflict("累計退貨數量不可超過原訂單數量"));
    }
    Ok(result)
}

async fn calculate_refund(
    tx: &mut Tx<'_>,
    order: &OrderRow,
    request: &RefundRequest,
) -> Result<Vec<RefundCalculation>, ApiError> {
    if request.lines.is_empty() || request.lines.len() > 100 {
        return Err(validation("lines", "退貨必須有 1 至 100 行"));
    }
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    for input in &request.lines {
        if !seen.insert(input.original_line_id) {
            return Err(validation("lines", "退貨原行不可重複"));
        }
        let quantity = money_for_refund(input.quantity)?;
        let original = sqlx::query_as::<_, LineRow>(lt_core::sql::audited_dynamic(format!(
            "select {LINE_COLUMNS} from sales_order_lines where id=$1 and order_id=$2 for update"
        )))
        .bind(input.original_line_id)
        .bind(order.id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(database)?
        .ok_or_else(|| validation("original_line_id", "退貨行不屬於原訂單"))?;
        let previous=sqlx::query_as::<_,ReturnLineRow>("select rl.id,rl.original_line_id,rl.product_id,rl.quantity,rl.refund_amount,rl.cogs_amount,rl.gross_refund_amount,rl.discount_reversal_amount,rl.tax_refund_amount,rl.shipping_refund_amount,rl.fifo_allocations from sales_return_lines rl join sales_returns r on r.id=rl.return_id where rl.original_line_id=$1")
            .bind(original.id).fetch_all(&mut **tx).await.map_err(database)?;
        let used = previous.iter().try_fold(Decimal::ZERO, |sum, line| {
            sum.checked_add(line.quantity)
                .ok_or_else(|| validation("refund", "退貨數量溢出"))
        })?;
        if used + quantity > original.quantity {
            return Err(conflict("累計退貨數量不可超過原訂單數量"));
        }
        let cumulative = used + quantity;
        let previous_sum = |select: fn(&ReturnLineRow) -> Decimal| -> Result<Decimal, ApiError> {
            previous.iter().try_fold(Decimal::ZERO, |sum, line| {
                sum.checked_add(select(line))
                    .ok_or_else(|| validation("refund", "退貨金額溢出"))
            })
        };
        let gross = cumulative_part(
            original.gross_total,
            original.quantity,
            cumulative,
            previous_sum(|line| line.gross_refund_amount)?,
        )?;
        let discount = cumulative_part(
            original.discount_amount + original.order_discount_amount,
            original.quantity,
            cumulative,
            previous_sum(|line| line.discount_reversal_amount)?,
        )?;
        let tax = cumulative_part(
            original.tax_amount,
            original.quantity,
            cumulative,
            previous_sum(|line| line.tax_refund_amount)?,
        )?;
        let shipping = cumulative_part(
            original.shipping_amount,
            original.quantity,
            cumulative,
            previous_sum(|line| line.shipping_refund_amount)?,
        )?;
        let refund = gross - discount + tax + shipping;
        let original_allocations = allocations(original.fifo_allocations.clone())?;
        let previous_allocations = previous
            .iter()
            .map(|line| allocations(line.fifo_allocations.clone()))
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
        let allocated = refund_allocations(&original_allocations, &previous_allocations, quantity)?;
        let cogs = allocated.iter().try_fold(Decimal::ZERO, |sum, line| {
            sum.checked_add(line.cost)
                .ok_or_else(|| validation("refund", "退貨成本溢出"))
        })?;
        result.push(RefundCalculation {
            original,
            quantity,
            refund,
            cogs,
            gross,
            discount,
            tax,
            shipping,
            allocations: allocated,
        });
    }
    result.sort_by_key(|line| line.original.product_id);
    Ok(result)
}

fn money_for_refund(value: Decimal) -> Result<Decimal, ApiError> {
    if value <= Decimal::ZERO
        || value.scale() > MONEY_SCALE
        || value
            > Decimal::from_str(MAX_MONEY)
                .map_err(|error| ApiError::new(ErrorCode::InternalError, error.to_string()))?
    {
        return Err(validation(
            "quantity",
            "退貨數量必須大於零、最多四位小數且不超過 NUMERIC 上限",
        ));
    }
    Ok(value)
}

/// M06 退貨共享交易介面；原 FIFO 層、收入／COGS 反分錄、狀態與事件同一交易。
pub async fn refund_in_tx(
    tx: &mut Tx<'_>,
    organization_id: Uuid,
    actor_id: Uuid,
    order_id: Uuid,
    key: &str,
    request: &RefundRequest,
) -> Result<SalesReturn, ApiError> {
    let key = validate_key(key)?;
    let hash = fingerprint(&(order_id, request))?;
    sqlx::query("select pg_advisory_xact_lock(hashtext($1))")
        .bind(format!("pos:refund:{organization_id}:{key}"))
        .execute(&mut **tx)
        .await
        .map_err(database)?;
    let existing = sqlx::query_as::<_, (Uuid, String)>(
        "select id,request_hash from sales_returns where organization_id=$1 and idempotency_key=$2",
    )
    .bind(organization_id)
    .bind(&key)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database)?;
    if let Some((id, existing_hash)) = existing {
        if existing_hash != hash {
            return Err(conflict("同一 Idempotency-Key 不可重用於不同退貨內容"));
        }
        let row = sqlx::query_as::<_, ReturnRow>(lt_core::sql::audited_dynamic(format!(
            "select {RETURN_COLUMNS} from sales_returns where id=$1"
        )))
        .bind(id)
        .fetch_one(&mut **tx)
        .await
        .map_err(database)?;
        return return_model(tx, row).await;
    }
    let order = order_row(tx, organization_id, order_id, true).await?;
    if !["completed", "partially_refunded"].contains(&order.status.as_str()) {
        return Err(conflict("只有已完成或部分退貨訂單可退貨"));
    }
    let calculations = calculate_refund(tx, &order, request).await?;
    let sum = |select: fn(&RefundCalculation) -> Decimal| -> Result<Decimal, ApiError> {
        calculations.iter().try_fold(Decimal::ZERO, |sum, line| {
            sum.checked_add(select(line))
                .ok_or_else(|| validation("refund", "退貨總額溢出"))
        })
    };
    let refund_total = sum(|line| line.refund)?;
    let cogs_total = sum(|line| line.cogs)?;
    let gross_total = sum(|line| line.gross)?;
    let discount_total = sum(|line| line.discount)?;
    let tax_total = sum(|line| line.tax)?;
    let shipping_total = sum(|line| line.shipping)?;
    let return_id = Uuid::new_v4();
    let return_no = format!("SR-{}", return_id.simple().to_string()[..12].to_uppercase());
    let occurred_at = Utc::now();
    let return_json = serde_json::json!({
        "id":return_id,"organization_id":organization_id,"return_no":return_no,
        "original_order_id":order_id,"idempotency_key":key,"request_hash":hash,
        "refund_amount":refund_total,"cogs_amount":cogs_total,"actor_id":actor_id,"occurred_at":occurred_at,
    });
    sqlx::query("select pos_insert_sales_return($1::jsonb)")
        .bind(return_json)
        .execute(&mut **tx)
        .await
        .map_err(database)?;
    for line in &calculations {
        let allocation_json = serde_json::to_value(&line.allocations)
            .map_err(|error| ApiError::new(ErrorCode::InternalError, error.to_string()))?;
        let line_json = serde_json::json!({
            "id":Uuid::new_v4(),"return_id":return_id,"original_line_id":line.original.id,
            "product_id":line.original.product_id,"quantity":line.quantity,"refund_amount":line.refund,
            "cogs_amount":line.cogs,"gross_refund_amount":line.gross,"discount_reversal_amount":line.discount,
            "tax_refund_amount":line.tax,"shipping_refund_amount":line.shipping,"fifo_allocations":allocation_json,
        });
        sqlx::query("select pos_insert_sales_return_line($1::jsonb)")
            .bind(line_json)
            .execute(&mut **tx)
            .await
            .map_err(database)?;
        let layers = line
            .allocations
            .iter()
            .map(|layer| PosLayerInput {
                layer_id: layer.layer_id,
                quantity: layer.quantity,
                unit_cost: layer.unit_cost,
                cost: layer.cost,
                received_at: layer.received_at,
            })
            .collect();
        pos_return_in_tx(
            tx,
            &PosMovementInput {
                organization_id,
                warehouse_id: order.warehouse_id,
                product_id: line.original.product_id,
                quantity: line.quantity,
                reference_id: return_id,
                actor_id,
                layers,
            },
        )
        .await?;
        sqlx::query("select pos_restore_sale_line_quantity($1,$2)")
            .bind(line.original.id)
            .bind(line.quantity)
            .execute(&mut **tx)
            .await
            .map_err(database)?;
    }
    ensure_pos_coa_in_tx(tx, organization_id).await?;
    let payment = sqlx::query_as::<_, PaymentRow>(
        "select order_id,id,method,account_id,amount,client_id from sales_payments where order_id=$1",
    )
    .bind(order_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(database)?;
    let account_code: String = sqlx::query_scalar("select code from accounts where id=$1")
        .bind(payment.account_id)
        .fetch_one(&mut **tx)
        .await
        .map_err(database)?;
    lock_accounts(
        tx,
        organization_id,
        payment.account_id,
        &[
            "1001", "1002", "1101", "1201", "2002", "4001", "4002", "4003", "5101",
        ],
    )
    .await?;
    let ar = party(tx, payment.client_id.or(order.client_id)).await?;
    let mut journal = Vec::new();
    journal.extend(journal_line("4002", EntrySide::Debit, gross_total, None));
    journal.extend(journal_line(
        "4002",
        EntrySide::Credit,
        discount_total,
        None,
    ));
    journal.extend(journal_line("2002", EntrySide::Debit, tax_total, None));
    journal.extend(journal_line("4003", EntrySide::Debit, shipping_total, None));
    journal.extend(journal_line(
        &account_code,
        EntrySide::Credit,
        refund_total,
        if payment.method == "credit" { ar } else { None },
    ));
    journal.extend(journal_line("1201", EntrySide::Debit, cogs_total, None));
    journal.extend(journal_line("5101", EntrySide::Credit, cogs_total, None));
    let entry = post_journal_in_tx(
        tx,
        PostJournalRequest {
            organization_id,
            actor_id,
            entry_date: occurred_at.naive_utc().date(),
            memo: format!("POS return {return_no}"),
            source_type: "pos_return".into(),
            source_id: Some(return_id.to_string()),
            base_currency: order.currency.clone(),
            orig_currency: None,
            exchange_rate: None,
            idempotency_key: format!("pos:return:{return_id}"),
            lines: journal,
        },
    )
    .await?;
    sqlx::query("select pos_set_return_journal($1,$2)")
        .bind(return_id)
        .bind(entry.id)
        .execute(&mut **tx)
        .await
        .map_err(database)?;
    let all_refunded: bool = sqlx::query_scalar(
        "select bool_and(refunded_quantity=quantity) from sales_order_lines where order_id=$1",
    )
    .bind(order_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(database)?;
    let new_status = if all_refunded {
        "refunded"
    } else {
        "partially_refunded"
    };
    sqlx::query("select pos_update_order_refunded($1,$2,$3)")
        .bind(order_id)
        .bind(new_status)
        .bind(refund_total)
        .execute(&mut **tx)
        .await
        .map_err(database)?;
    append_event(tx,"order.refunded",order.store_id,actor_id,serde_json::json!({"order_id":order_id,"return_id":return_id,"refund_amount":refund_total.to_string(),"journal_entry_id":entry.id})).await?;
    let row = sqlx::query_as::<_, ReturnRow>(lt_core::sql::audited_dynamic(format!(
        "select {RETURN_COLUMNS} from sales_returns where id=$1"
    )))
    .bind(return_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(database)?;
    return_model(tx, row).await
}

pub async fn refund(
    pool: &PgPool,
    organization_id: Uuid,
    actor_id: Uuid,
    order_id: Uuid,
    key: &str,
    request: &RefundRequest,
) -> Result<SalesReturn, ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    let result = refund_in_tx(&mut tx, organization_id, actor_id, order_id, key, request).await?;
    tx.commit().await.map_err(database)?;
    Ok(result)
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub async fn receipt(
    pool: &PgPool,
    organization_id: Uuid,
    order_id: Uuid,
) -> Result<String, ApiError> {
    let order = get_order(pool, organization_id, order_id).await?;
    let mut html=format!("<!doctype html><html lang=\"zh-Hant\"><head><meta charset=\"utf-8\"><title>收據 {}</title><style>body{{font-family:monospace;max-width:80mm;margin:auto}}table{{width:100%;border-collapse:collapse}}td,th{{padding:4px;border-bottom:1px solid #ccc;text-align:left}}@media print{{body{{width:80mm}}}}</style></head><body>",escape(&order.order_no));
    html.push_str(&format!("<h1>銷售收據 {}</h1><p>狀態：{}　幣種：{}</p><table><thead><tr><th>商品</th><th>數量</th><th>金額</th><th>FIFO 成本拆解</th></tr></thead><tbody>",escape(&order.order_no),escape(&order.status),escape(&order.currency)));
    for line in order.lines {
        html.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>",
            line.product_id, line.quantity, line.line_total
        ));
        for layer in line.fifo_allocations {
            html.push_str(&format!(
                "<div>批次 {}：{} × {} = {}</div>",
                layer
                    .layer_id
                    .map(|id| id.to_string())
                    .unwrap_or_else(|| "deficit".into()),
                layer.quantity,
                layer.unit_cost,
                layer.cost
            ));
        }
        html.push_str(&format!(
            "</td></tr><tr><td colspan=\"4\">行 COGS：{}</td></tr>",
            line.cogs_total
        ));
    }
    html.push_str(&format!("</tbody></table><p>小計：{}<br>折扣：{}<br>稅（2002）：{}<br>運費（4003）：{}<br><strong>應付總額：{}</strong><br>已收：{}<br>已退：{}</p></body></html>",
        order.subtotal,order.discount_total,order.tax_total,order.shipping_total,order.total,order.paid_total,order.refunded_total));
    Ok(html)
}

pub async fn list_orders(
    pool: &PgPool,
    organization_id: Uuid,
    query: &OrderQuery,
    allowed_stores: Option<&[Uuid]>,
) -> Result<Page<SalesOrder>, ApiError> {
    let (page, per_page, offset) =
        page_offset(query.page.unwrap_or(1), query.per_page.unwrap_or(20))?;
    if let Some(store_id) = query.store_id {
        if allowed_stores.is_some_and(|ids| !ids.contains(&store_id)) {
            return Err(ApiError::new(ErrorCode::AuthScopeDenied, "門店超出 Scope"));
        }
    }
    if query
        .occurred_from
        .zip(query.occurred_to)
        .is_some_and(|(from, to)| from > to)
    {
        return Err(validation(
            "occurred_from",
            "occurred_from 不可晚於 occurred_to；兩個 RFC 3339 UTC instants 都包含界線",
        ));
    }
    // 只有完全無 store／Scope 先需要排序子查詢避開 Seq Scan；其他路徑沿用原 count，唔加 Sort。
    // 子查詢冇任意 LIMIT，count 語意不變；兩條 SQL 都係封閉常數，值全部 bind。
    let total_sql = if query.store_id.is_none() && allowed_stores.is_none() {
        "select count(*) from (select o.id from sales_orders o where o.organization_id=$1 and ($2::uuid is null or o.store_id=$2) and ($3::text is null or o.status=$3) and ($4::uuid[] is null or o.store_id=any($4)) and ($5::timestamptz is null or o.occurred_at >= $5::timestamptz) and ($6::timestamptz is null or o.occurred_at <= $6::timestamptz) and (not coalesce($7::bool,false) or o.journal_entry_id is not null) order by o.occurred_at desc,o.id) counted_orders"
    } else {
        "select count(*) from sales_orders o where o.organization_id=$1 and ($2::uuid is null or o.store_id=$2) and ($3::text is null or o.status=$3) and ($4::uuid[] is null or o.store_id=any($4)) and ($5::timestamptz is null or o.occurred_at >= $5::timestamptz) and ($6::timestamptz is null or o.occurred_at <= $6::timestamptz) and (not coalesce($7::bool,false) or o.journal_entry_id is not null)"
    };
    let total = sqlx::query_scalar(lt_core::sql::audited_dynamic(total_sql))
        .bind(organization_id)
        .bind(query.store_id)
        .bind(&query.status)
        .bind(allowed_stores)
        .bind(query.occurred_from)
        .bind(query.occurred_to)
        .bind(query.posted_only)
        .fetch_one(pool)
        .await
        .map_err(database)?;
    let ids=sqlx::query_scalar::<_,Uuid>("select o.id from sales_orders o where o.organization_id=$1 and ($2::uuid is null or o.store_id=$2) and ($3::text is null or o.status=$3) and ($4::uuid[] is null or o.store_id=any($4)) and ($5::timestamptz is null or o.occurred_at >= $5::timestamptz) and ($6::timestamptz is null or o.occurred_at <= $6::timestamptz) and (not coalesce($7::bool,false) or o.journal_entry_id is not null) order by o.occurred_at desc,o.id limit $8 offset $9")
        .bind(organization_id).bind(query.store_id).bind(&query.status).bind(allowed_stores).bind(query.occurred_from).bind(query.occurred_to).bind(query.posted_only).bind(per_page).bind(offset).fetch_all(pool).await.map_err(database)?;
    if ids.is_empty() {
        return Ok(Page::new(Vec::new(), total, page, per_page));
    }
    // 一頁共用一個 read transaction：orders／lines／payments 各一次，SQL 數與頁大小無關。
    let mut tx = pool.begin().await.map_err(database)?;
    let order_rows = sqlx::query_as::<_, OrderRow>(lt_core::sql::audited_dynamic(format!(
        "select {ORDER_COLUMNS} from sales_orders where organization_id=$1 and id=any($2::uuid[])"
    )))
    .bind(organization_id)
    .bind(&ids)
    .fetch_all(&mut *tx)
    .await
    .map_err(database)?;
    let line_rows = sqlx::query_as::<_, LineRow>(lt_core::sql::audited_dynamic(format!(
        "select {LINE_COLUMNS} from sales_order_lines where order_id=any($1::uuid[]) order by order_id,product_id,id"
    )))
    .bind(&ids)
    .fetch_all(&mut *tx)
    .await
    .map_err(database)?;
    let payment_rows = sqlx::query_as::<_, PaymentRow>(
        "select order_id,id,method,account_id,amount,client_id from sales_payments where order_id=any($1::uuid[])",
    )
    .bind(&ids)
    .fetch_all(&mut *tx)
    .await
    .map_err(database)?;
    let mut orders = order_rows
        .into_iter()
        .map(|row| (row.id, row))
        .collect::<BTreeMap<_, _>>();
    let mut lines = BTreeMap::<Uuid, Vec<LineRow>>::new();
    for row in line_rows {
        lines.entry(row.order_id).or_default().push(row);
    }
    let mut payments = payment_rows
        .into_iter()
        .map(|row| (row.order_id, row))
        .collect::<BTreeMap<_, _>>();
    let mut items = Vec::with_capacity(ids.len());
    for id in ids {
        let row = orders
            .remove(&id)
            .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "找不到銷售單"))?;
        let payment = payments
            .remove(&id)
            .ok_or(sqlx::Error::RowNotFound)
            .map_err(database)?;
        items.push(order_from_parts(
            row,
            lines.remove(&id).unwrap_or_default(),
            payment,
        )?);
    }
    tx.commit().await.map_err(database)?;
    Ok(Page::new(items, total, page, per_page))
}

pub async fn list_products(
    pool: &PgPool,
    organization_id: Uuid,
    query: &ProductQuery,
) -> Result<Page<PosProduct>, ApiError> {
    let (page, per_page, offset) =
        page_offset(query.page.unwrap_or(1), query.per_page.unwrap_or(20))?;
    let search = query.q.clone().unwrap_or_default().trim().to_lowercase();
    let total=sqlx::query_scalar("select count(*) from products where organization_id=$1 and is_active and ($2='' or lower(sku||' '||barcode||' '||name) like '%'||$2||'%')")
        .bind(organization_id).bind(&search).fetch_one(pool).await.map_err(database)?;
    let items=sqlx::query_as::<_,PosProduct>("select id,sku,barcode,name,price,currency,unit,custom_fields from products where organization_id=$1 and is_active and ($2='' or lower(sku||' '||barcode||' '||name) like '%'||$2||'%') order by sku,id limit $3 offset $4")
        .bind(organization_id).bind(search).bind(per_page).bind(offset).fetch_all(pool).await.map_err(database)?;
    Ok(Page::new(items, total, page, per_page))
}

#[derive(Debug, sqlx::FromRow)]
struct DayJournalRow {
    source_type: String,
    code: String,
    side: String,
    amount: Decimal,
}

/// 退款歸屬政策：David 只改呢個 const，總數及明細就會一齊跟住變。
pub const DAY_CLOSE_REFUND_ATTRIBUTION: RefundAttribution = RefundAttribution::ReturnDate;

#[derive(Clone, Copy)]
pub enum RefundAttribution {
    ReturnDate,
    OriginalOrderDate,
}

impl RefundAttribution {
    fn expression(self) -> &'static str {
        match self {
            Self::ReturnDate => "r.occurred_at",
            Self::OriginalOrderDate => "ro.occurred_at",
        }
    }

    fn render(self, template: &str) -> String {
        template.replace("{{REFUND_ATTRIBUTION}}", self.expression())
    }
}

#[derive(Clone, Copy)]
struct DayCloseWindow {
    legacy_date: Option<chrono::NaiveDate>,
    from: Option<DateTime<Utc>>,
    to: Option<DateTime<Utc>>,
}

fn day_close_window(query: &DayCloseQuery) -> Result<DayCloseWindow, ApiError> {
    if query.date.is_some() && (query.occurred_from.is_some() || query.occurred_to.is_some()) {
        return Err(validation(
            "occurred_from",
            "deprecated date 不可與 occurred_from／occurred_to 同時使用",
        ));
    }
    if query
        .occurred_from
        .zip(query.occurred_to)
        .is_some_and(|(from, to)| from > to)
    {
        return Err(validation(
            "occurred_from",
            "occurred_from 不可晚於 occurred_to；兩個 RFC 3339 UTC instants 都包含界線",
        ));
    }
    if let Some(date) = query.date {
        let next = date
            .succ_opt()
            .ok_or_else(|| validation("date", "deprecated UTC date 超出支援範圍"))?;
        return Ok(DayCloseWindow {
            legacy_date: Some(date),
            from: Some(date.and_hms_opt(0, 0, 0).unwrap().and_utc()),
            // PostgreSQL timestamptz 精度係微秒；以最後一微秒保留舊 UTC 全日語意。
            to: Some(
                next.and_hms_opt(0, 0, 0).unwrap().and_utc() - chrono::Duration::microseconds(1),
            ),
        });
    }
    if query.occurred_from.is_none() || query.occurred_to.is_none() {
        return Err(validation(
            "occurred_from",
            "occurred_from 及 occurred_to 必須成對提供，或使用 deprecated UTC date",
        ));
    }
    Ok(DayCloseWindow {
        legacy_date: None,
        from: query.occurred_from,
        to: query.occurred_to,
    })
}

pub async fn day_close(
    pool: &PgPool,
    organization_id: Uuid,
    query: &DayCloseQuery,
) -> Result<DayClose, ApiError> {
    day_close_with_refund_attribution(pool, organization_id, query, DAY_CLOSE_REFUND_ATTRIBUTION)
        .await
}

#[doc(hidden)]
pub async fn day_close_with_refund_attribution(
    pool: &PgPool,
    organization_id: Uuid,
    query: &DayCloseQuery,
    attribution: RefundAttribution,
) -> Result<DayClose, ApiError> {
    let window = day_close_window(query)?;
    let rows_sql = attribution.render("with scoped_documents as (select o.id,o.journal_entry_id,o.occurred_at,'pos_sale'::text as source_type from sales_orders o where o.organization_id=$1 and o.store_id=$2 and o.journal_entry_id is not null and o.occurred_at >= $3::timestamptz and o.occurred_at <= $4::timestamptz union all select r.id,r.journal_entry_id,{{REFUND_ATTRIBUTION}} as occurred_at,'pos_return'::text from sales_returns r join sales_orders ro on ro.id=r.original_order_id and ro.store_id=$2 where r.organization_id=$1 and r.journal_entry_id is not null and {{REFUND_ATTRIBUTION}} >= $3::timestamptz and {{REFUND_ATTRIBUTION}} <= $4::timestamptz) select d.source_type,a.code,l.side,l.amount from scoped_documents d join journal_entries e on e.id=d.journal_entry_id and e.organization_id=$1 and e.source_type=d.source_type and e.source_id=d.id::text join lateral (select l.account_id,l.side,l.amount from journal_lines l where l.entry_id=e.id) l on true join accounts a on a.id=l.account_id");
    // SQL 只替換封閉 enum 的兩個欄位表達式，冇外部輸入；已審計。
    let rows = sqlx::query_as::<_, DayJournalRow>(lt_core::sql::audited_dynamic(rows_sql))
        .bind(organization_id)
        .bind(query.store_id)
        .bind(window.from)
        .bind(window.to)
        .fetch_all(pool)
        .await
        .map_err(database)?;
    let mut gross = Decimal::ZERO;
    let mut discount = Decimal::ZERO;
    let mut net_income = Decimal::ZERO;
    let mut refund_total = Decimal::ZERO;
    let mut journal_cogs = Decimal::ZERO;
    let mut payments: BTreeMap<String, (Decimal, Decimal)> = BTreeMap::new();
    for row in rows {
        match (
            row.source_type.as_str(),
            row.code.as_str(),
            row.side.as_str(),
        ) {
            ("pos_sale", "4001", "credit") => {
                gross += row.amount;
                net_income += row.amount;
            }
            ("pos_sale", "4002", "debit") => {
                discount += row.amount;
                net_income -= row.amount;
            }
            ("pos_return", "4002", "debit") => net_income -= row.amount,
            ("pos_return", "4002", "credit") => net_income += row.amount,
            ("pos_sale", "5101", "debit") => journal_cogs += row.amount,
            ("pos_return", "5101", "credit") => journal_cogs -= row.amount,
            (_, code, "debit") if ["1001", "1002", "1101"].contains(&code) => {
                payments.entry(code.into()).or_default().0 += row.amount;
            }
            (_, code, "credit") if ["1001", "1002", "1101"].contains(&code) => {
                let entry = payments.entry(code.into()).or_default();
                entry.1 += row.amount;
                if row.source_type == "pos_return" {
                    refund_total += row.amount;
                }
            }
            _ => {}
        }
    }
    let ledger_sql = attribution.render("with scoped_documents as (select o.id,o.occurred_at,'pos_sale'::text as source_type from sales_orders o where o.organization_id=$1 and o.store_id=$2 and o.journal_entry_id is not null and o.occurred_at >= $3::timestamptz and o.occurred_at <= $4::timestamptz union all select r.id,{{REFUND_ATTRIBUTION}} as occurred_at,'pos_return'::text from sales_returns r join sales_orders ro on ro.id=r.original_order_id where r.organization_id=$1 and ro.store_id=$2 and r.journal_entry_id is not null and {{REFUND_ATTRIBUTION}} >= $3::timestamptz and {{REFUND_ATTRIBUTION}} <= $4::timestamptz) select coalesce(sum(case when d.source_type='pos_sale' then l.total_cost else -l.total_cost end),0) from scoped_documents d join stock_ledger l on l.organization_id=$1 and l.reference_type=d.source_type and l.reference_id=d.id and l.movement_type=d.source_type");
    let mut ledger_cogs: Decimal = sqlx::query_scalar(lt_core::sql::audited_dynamic(ledger_sql))
        .bind(organization_id)
        .bind(query.store_id)
        .bind(window.from)
        .bind(window.to)
        .fetch_one(pool)
        .await
        .map_err(database)?;
    if ledger_cogs != journal_cogs {
        return Err(ApiError::new(
            ErrorCode::InternalError,
            format!("日結 COGS 對帳失敗：ledger={ledger_cogs} journal={journal_cogs}"),
        ));
    }
    let sale_count=sqlx::query_scalar("select count(*) from sales_orders o where o.organization_id=$1 and o.store_id=$2 and o.journal_entry_id is not null and o.occurred_at >= $3::timestamptz and o.occurred_at <= $4::timestamptz")
        .bind(organization_id).bind(query.store_id).bind(window.from).bind(window.to).fetch_one(pool).await.map_err(database)?;
    let return_count_sql = attribution.render("select count(*) from sales_returns r join sales_orders ro on ro.id=r.original_order_id where r.organization_id=$1 and ro.store_id=$2 and r.journal_entry_id is not null and {{REFUND_ATTRIBUTION}} >= $3::timestamptz and {{REFUND_ATTRIBUTION}} <= $4::timestamptz");
    let return_count = sqlx::query_scalar(lt_core::sql::audited_dynamic(return_count_sql))
        .bind(organization_id)
        .bind(query.store_id)
        .bind(window.from)
        .bind(window.to)
        .fetch_one(pool)
        .await
        .map_err(database)?;
    gross.rescale(MONEY_SCALE);
    discount.rescale(MONEY_SCALE);
    refund_total.rescale(MONEY_SCALE);
    net_income.rescale(MONEY_SCALE);
    ledger_cogs.rescale(MONEY_SCALE);
    let payments = ["1001", "1002", "1101"]
        .into_iter()
        .map(|code| {
            let (mut received, mut refunded) = payments.remove(code).unwrap_or_default();
            received.rescale(MONEY_SCALE);
            refunded.rescale(MONEY_SCALE);
            let mut net_received = received - refunded;
            net_received.rescale(MONEY_SCALE);
            PaymentSummary {
                method: match code {
                    "1001" => "cash",
                    "1002" => "bank",
                    _ => "credit",
                }
                .into(),
                account_code: code.into(),
                gross_received: received,
                refunded,
                net_received,
            }
        })
        .collect();
    Ok(DayClose {
        date: window.legacy_date,
        occurred_from: window.from,
        occurred_to: window.to,
        store_id: query.store_id,
        gross_sales: gross,
        discount_total: discount,
        refund_total,
        net_income,
        cogs_total: ledger_cogs,
        gross_profit: gross_profit(net_income, ledger_cogs),
        sale_count,
        return_count,
        payments,
    })
}

pub async fn list_day_close_entries(
    pool: &PgPool,
    organization_id: Uuid,
    query: &DayCloseEntryQuery,
) -> Result<DayCloseEntryPage, ApiError> {
    list_day_close_entries_with_refund_attribution(
        pool,
        organization_id,
        query,
        DAY_CLOSE_REFUND_ATTRIBUTION,
    )
    .await
}

#[doc(hidden)]
pub async fn list_day_close_entries_with_refund_attribution(
    pool: &PgPool,
    organization_id: Uuid,
    query: &DayCloseEntryQuery,
    attribution: RefundAttribution,
) -> Result<DayCloseEntryPage, ApiError> {
    let (page, per_page, offset) =
        page_offset(query.page.unwrap_or(1), query.per_page.unwrap_or(20))?;
    let window = day_close_window(&DayCloseQuery {
        date: None,
        store_id: query.store_id,
        occurred_from: query.occurred_from,
        occurred_to: query.occurred_to,
    })?;
    let total_sql = attribution.render("select count(*) from (select o.id from sales_orders o where o.organization_id=$1 and o.store_id=$2 and o.journal_entry_id is not null and o.occurred_at >= $3::timestamptz and o.occurred_at <= $4::timestamptz union all select r.id from sales_returns r join sales_orders ro on ro.id=r.original_order_id where r.organization_id=$1 and ro.store_id=$2 and r.journal_entry_id is not null and {{REFUND_ATTRIBUTION}} >= $3::timestamptz and {{REFUND_ATTRIBUTION}} <= $4::timestamptz) entries");
    let total = sqlx::query_scalar(lt_core::sql::audited_dynamic(total_sql))
        .bind(organization_id)
        .bind(query.store_id)
        .bind(window.from)
        .bind(window.to)
        .fetch_one(pool)
        .await
        .map_err(database)?;
    let items_sql = attribution.render("with entries as (select o.id,o.id as order_id,o.order_no,null::uuid as return_id,null::text as return_no,o.journal_entry_id,o.occurred_at,o.status,p.method as payment_method,o.currency::text as currency,'sale'::text as kind,'income'::text as direction,o.subtotal as gross_sales,o.discount_total,0::numeric as refund_total,o.subtotal-o.discount_total as net_income,1::bigint as sale_count,0::bigint as return_count from sales_orders o join sales_payments p on p.order_id=o.id where o.organization_id=$1 and o.store_id=$2 and o.journal_entry_id is not null and o.occurred_at >= $3::timestamptz and o.occurred_at <= $4::timestamptz union all select r.id,ro.id as order_id,ro.order_no,r.id as return_id,r.return_no,r.journal_entry_id,{{REFUND_ATTRIBUTION}} as occurred_at,r.status,p.method as payment_method,ro.currency::text as currency,'return'::text as kind,'refund'::text as direction,0::numeric as gross_sales,0::numeric as discount_total,r.refund_amount as refund_total,-coalesce((select sum(rl.gross_refund_amount-rl.discount_reversal_amount) from sales_return_lines rl where rl.return_id=r.id),0) as net_income,0::bigint as sale_count,1::bigint as return_count from sales_returns r join sales_orders ro on ro.id=r.original_order_id join sales_payments p on p.order_id=ro.id where r.organization_id=$1 and ro.store_id=$2 and r.journal_entry_id is not null and {{REFUND_ATTRIBUTION}} >= $3::timestamptz and {{REFUND_ATTRIBUTION}} <= $4::timestamptz) select * from entries order by occurred_at desc,id limit $5 offset $6");
    let items = sqlx::query_as::<_, DayCloseEntry>(lt_core::sql::audited_dynamic(items_sql))
        .bind(organization_id)
        .bind(query.store_id)
        .bind(window.from)
        .bind(window.to)
        .bind(per_page)
        .bind(offset)
        .fetch_all(pool)
        .await
        .map_err(database)?;
    Ok(DayCloseEntryPage::new(items, total, page, per_page))
}
