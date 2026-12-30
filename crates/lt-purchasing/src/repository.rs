//! M09 PostgreSQL 編排：先 M04 後 M05，所有寫入共用 caller transaction。

use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use lt_accounting::models::{EntrySide, PostJournalLine, PostJournalRequest};
use lt_accounting::repository::{ensure_default_coa_in_tx, post_journal_in_tx};
use lt_core::{ApiError, ErrorCode};
use lt_events::EventEnvelope;
use lt_inventory::models::{
    PosAllocation, PurchaseLayerInput, PurchaseReceiptInput, PurchaseReturnInput,
};
use lt_inventory::repository::{
    lock_pos_resources_in_tx, purchase_receipt_in_tx, purchase_return_in_tx,
};
use rust_decimal::{Decimal, RoundingStrategy};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::models::*;

type Tx<'a> = Transaction<'a, Postgres>;
const SUPPLIER_COLUMNS: &str =
    "id,organization_id,code,name,contact_name,phone,payment_terms,is_active,created_at,updated_at";
const ORDER_COLUMNS: &str = "o.id,o.organization_id,o.po_no,o.supplier_id,s.code supplier_code,s.name supplier_name,o.warehouse_id,o.status,o.currency,o.total_cost,o.paid_method,o.idempotency_key,o.journal_entry_id,o.received_at,o.created_at";
const RETURN_COLUMNS: &str = "id,organization_id,return_no,original_po_id,status,idempotency_key,total_cost,journal_entry_id,actor_id,occurred_at";

fn database(error: sqlx::Error) -> ApiError {
    if let Some(db) = error.as_database_error() {
        let message = db.message();
        if db.code().as_deref() == Some("23505") {
            return conflict("供應商代碼、冪等鍵或單據編號重複，請使用唯一值");
        }
        if db.code().as_deref() == Some("23503") {
            return validation("reference", "關聯主檔不存在或仍被使用");
        }
        if message.contains("exceeds")
            || message.contains("state transition")
            || message.contains("soft deleted")
            || message.contains("insufficient stock")
            || message.contains("remaining quantity")
        {
            return conflict(message);
        }
        if matches!(
            db.code().as_deref(),
            Some("P0001" | "22000" | "22003" | "22P02" | "23514")
        ) {
            return validation("payload", message);
        }
    }
    tracing::error!(%error, "purchasing 資料庫操作失敗");
    ApiError::new(ErrorCode::InternalError, "採購資料庫操作失敗，請稍候重試")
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

fn validate_supplier_fields(
    name: &str,
    contact_name: &str,
    phone: &str,
    payment_terms: &str,
) -> Result<(), ApiError> {
    if name.trim().is_empty()
        || name.chars().count() > 200
        || contact_name.chars().count() > 200
        || phone.chars().count() > 50
        || payment_terms.chars().count() > 200
    {
        return Err(validation(
            "supplier",
            "供應商名稱必填，聯絡資料不可超過長度上限",
        ));
    }
    Ok(())
}

pub async fn create_supplier(
    pool: &PgPool,
    organization_id: Uuid,
    input: &CreateSupplier,
) -> Result<Supplier, ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    let supplier = create_supplier_in_tx(&mut tx, organization_id, input).await?;
    tx.commit().await.map_err(database)?;
    Ok(supplier)
}

pub async fn create_supplier_in_tx(
    tx: &mut Tx<'_>,
    organization_id: Uuid,
    input: &CreateSupplier,
) -> Result<Supplier, ApiError> {
    let code = input.code.trim();
    if code.is_empty() || code.chars().count() > 64 {
        return Err(validation("code", "供應商代碼必填且不可超過 64 字元"));
    }
    validate_supplier_fields(
        &input.name,
        &input.contact_name,
        &input.phone,
        &input.payment_terms,
    )?;
    let id = Uuid::new_v4();
    sqlx::query("select purchasing_create_supplier($1::jsonb)")
        .bind(serde_json::json!({
            "id":id,"organization_id":organization_id,"code":code,"name":input.name.trim(),
            "contact_name":input.contact_name.trim(),"phone":input.phone.trim(),
            "payment_terms":input.payment_terms.trim()
        }))
        .execute(&mut **tx)
        .await
        .map_err(database)?;
    get_supplier_in_tx(tx, organization_id, id, false).await
}

pub async fn get_supplier(
    pool: &PgPool,
    organization_id: Uuid,
    id: Uuid,
) -> Result<Supplier, ApiError> {
    sqlx::query_as::<_, Supplier>(lt_core::sql::audited_dynamic(format!(
        "select {SUPPLIER_COLUMNS} from suppliers where organization_id=$1 and id=$2"
    )))
    .bind(organization_id)
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(database)?
    .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "找不到供應商"))
}

pub async fn get_supplier_in_tx(
    tx: &mut Tx<'_>,
    organization_id: Uuid,
    id: Uuid,
    lock: bool,
) -> Result<Supplier, ApiError> {
    let suffix = if lock { " for update" } else { "" };
    sqlx::query_as::<_, Supplier>(lt_core::sql::audited_dynamic(format!(
        "select {SUPPLIER_COLUMNS} from suppliers where organization_id=$1 and id=$2{suffix}"
    )))
    .bind(organization_id)
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database)?
    .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "找不到供應商"))
}

pub async fn update_supplier(
    pool: &PgPool,
    organization_id: Uuid,
    id: Uuid,
    input: &UpdateSupplier,
) -> Result<Supplier, ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    let supplier = update_supplier_in_tx(&mut tx, organization_id, id, input).await?;
    tx.commit().await.map_err(database)?;
    Ok(supplier)
}

pub async fn update_supplier_in_tx(
    tx: &mut Tx<'_>,
    organization_id: Uuid,
    id: Uuid,
    input: &UpdateSupplier,
) -> Result<Supplier, ApiError> {
    validate_supplier_fields(
        &input.name,
        &input.contact_name,
        &input.phone,
        &input.payment_terms,
    )?;
    get_supplier_in_tx(tx, organization_id, id, true).await?;
    sqlx::query("select purchasing_update_supplier($1,$2,$3::jsonb)")
        .bind(organization_id)
        .bind(id)
        .bind(serde_json::json!({
            "name":input.name.trim(),"contact_name":input.contact_name.trim(),
            "phone":input.phone.trim(),"payment_terms":input.payment_terms.trim(),
            "is_active":input.is_active
        }))
        .execute(&mut **tx)
        .await
        .map_err(database)?;
    get_supplier_in_tx(tx, organization_id, id, false).await
}

pub async fn delete_supplier(
    pool: &PgPool,
    organization_id: Uuid,
    id: Uuid,
) -> Result<(), ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    delete_supplier_in_tx(&mut tx, organization_id, id).await?;
    tx.commit().await.map_err(database)
}

pub async fn delete_supplier_in_tx(
    tx: &mut Tx<'_>,
    organization_id: Uuid,
    id: Uuid,
) -> Result<(), ApiError> {
    get_supplier_in_tx(tx, organization_id, id, true).await?;
    sqlx::query("select purchasing_delete_supplier($1,$2)")
        .bind(organization_id)
        .bind(id)
        .execute(&mut **tx)
        .await
        .map_err(database)?;
    Ok(())
}

pub async fn list_suppliers(
    pool: &PgPool,
    organization_id: Uuid,
    query: &SupplierQuery,
) -> Result<Page<Supplier>, ApiError> {
    let (page, page_size, offset, active) = query.normalized()?;
    let keyword = query.q.as_ref().map(|q| format!("%{}%", q.trim()));
    let total = sqlx::query_scalar("select count(*) from suppliers where organization_id=$1 and ($2::boolean is null or is_active=$2) and ($3::text is null or code ilike $3 or name ilike $3 or contact_name ilike $3)")
        .bind(organization_id).bind(active).bind(&keyword).fetch_one(pool).await.map_err(database)?;
    let items = sqlx::query_as::<_, Supplier>(lt_core::sql::audited_dynamic(format!(
        "select {SUPPLIER_COLUMNS} from suppliers where organization_id=$1 and ($2::boolean is null or is_active=$2) and ($3::text is null or code ilike $3 or name ilike $3 or contact_name ilike $3) order by code,id limit $4 offset $5"
    )))
    .bind(organization_id).bind(active).bind(keyword).bind(page_size).bind(offset)
    .fetch_all(pool).await.map_err(database)?;
    Ok(Page::new(items, total, page, page_size))
}

#[derive(Debug, sqlx::FromRow)]
struct OrderRow {
    id: Uuid,
    organization_id: Uuid,
    po_no: String,
    supplier_id: Uuid,
    supplier_code: String,
    supplier_name: String,
    warehouse_id: Uuid,
    status: String,
    currency: String,
    total_cost: Decimal,
    paid_method: String,
    idempotency_key: String,
    journal_entry_id: Option<Uuid>,
    received_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

#[derive(Debug, sqlx::FromRow)]
struct OrderLineRow {
    id: Uuid,
    product_id: Uuid,
    quantity: Decimal,
    unit_cost: Decimal,
    line_cost: Decimal,
    returned_quantity: Decimal,
}

async fn order_row(
    tx: &mut Tx<'_>,
    organization_id: Uuid,
    id: Uuid,
    lock: bool,
) -> Result<OrderRow, ApiError> {
    let suffix = if lock { " for update of o" } else { "" };
    sqlx::query_as::<_, OrderRow>(lt_core::sql::audited_dynamic(format!(
        "select {ORDER_COLUMNS} from purchase_orders o join suppliers s on s.id=o.supplier_id where o.organization_id=$1 and o.id=$2{suffix}"
    )))
    .bind(organization_id)
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database)?
    .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "找不到入貨單"))
}

async fn ledger_ids_tx(
    tx: &mut Tx<'_>,
    reference_type: &str,
    reference_id: Uuid,
) -> Result<Vec<Uuid>, ApiError> {
    sqlx::query_scalar(
        "select id from stock_ledger where reference_type=$1 and reference_id=$2 order by sequence",
    )
    .bind(reference_type)
    .bind(reference_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(database)
}

async fn order_model(tx: &mut Tx<'_>, row: OrderRow) -> Result<PurchaseOrder, ApiError> {
    let lines = sqlx::query_as::<_, OrderLineRow>("select id,product_id,quantity,unit_cost,line_cost,returned_quantity from purchase_order_lines where purchase_order_id=$1 order by product_id,id")
        .bind(row.id).fetch_all(&mut **tx).await.map_err(database)?
        .into_iter().map(|line| PurchaseOrderLine {
            id:line.id,product_id:line.product_id,quantity:line.quantity,unit_cost:line.unit_cost,
            line_cost:line.line_cost,returned_quantity:line.returned_quantity,
        }).collect();
    let ledger_ids = ledger_ids_tx(tx, "purchase_receipt", row.id).await?;
    Ok(PurchaseOrder {
        id: row.id,
        organization_id: row.organization_id,
        po_no: row.po_no,
        supplier_id: row.supplier_id,
        supplier_code: row.supplier_code,
        supplier_name: row.supplier_name,
        warehouse_id: row.warehouse_id,
        status: row.status,
        currency: row.currency,
        total_cost: row.total_cost,
        paid_method: row.paid_method,
        idempotency_key: row.idempotency_key,
        journal_entry_id: row.journal_entry_id,
        ledger_ids,
        received_at: row.received_at,
        created_at: row.created_at,
        lines,
    })
}

pub async fn get_purchase_order(
    pool: &PgPool,
    organization_id: Uuid,
    id: Uuid,
) -> Result<PurchaseOrder, ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    let row = order_row(&mut tx, organization_id, id, false).await?;
    let result = order_model(&mut tx, row).await?;
    tx.commit().await.map_err(database)?;
    Ok(result)
}

pub async fn get_purchase_order_for_update(
    tx: &mut Tx<'_>,
    organization_id: Uuid,
    id: Uuid,
) -> Result<PurchaseOrder, ApiError> {
    let row = order_row(tx, organization_id, id, true).await?;
    order_model(tx, row).await
}

pub async fn list_purchase_orders(
    pool: &PgPool,
    organization_id: Uuid,
    query: &PurchaseOrderQuery,
    allowed_warehouses: Option<&[Uuid]>,
) -> Result<Page<PurchaseOrder>, ApiError> {
    let (page, page_size, offset) = query.normalized()?;
    let keyword = query.q.as_ref().map(|q| format!("%{}%", q.trim()));
    let status = query.status.as_deref().filter(|status| *status != "all");
    let is_admin = allowed_warehouses.is_none();
    let scope = allowed_warehouses.unwrap_or(&[]);
    let total = sqlx::query_scalar("select count(*) from purchase_orders o join suppliers s on s.id=o.supplier_id where o.organization_id=$1 and ($2::uuid is null or o.supplier_id=$2) and ($3::text is null or o.status=$3) and ($4::text is null or o.po_no ilike $4 or s.code ilike $4 or s.name ilike $4) and ($5::boolean or o.warehouse_id=any($6))")
        .bind(organization_id).bind(query.supplier_id).bind(status).bind(&keyword).bind(is_admin).bind(scope).fetch_one(pool).await.map_err(database)?;
    let ids = sqlx::query_scalar::<_, Uuid>("select o.id from purchase_orders o join suppliers s on s.id=o.supplier_id where o.organization_id=$1 and ($2::uuid is null or o.supplier_id=$2) and ($3::text is null or o.status=$3) and ($4::text is null or o.po_no ilike $4 or s.code ilike $4 or s.name ilike $4) and ($5::boolean or o.warehouse_id=any($6)) order by o.created_at desc,o.id limit $7 offset $8")
        .bind(organization_id).bind(query.supplier_id).bind(status).bind(keyword).bind(is_admin).bind(scope).bind(page_size).bind(offset).fetch_all(pool).await.map_err(database)?;
    let mut tx = pool.begin().await.map_err(database)?;
    let mut items = Vec::with_capacity(ids.len());
    for id in ids {
        let row = order_row(&mut tx, organization_id, id, false).await?;
        items.push(order_model(&mut tx, row).await?);
    }
    tx.commit().await.map_err(database)?;
    Ok(Page::new(items, total, page, page_size))
}

async fn lock_accounts(
    tx: &mut Tx<'_>,
    organization_id: Uuid,
    paid_method: &str,
) -> Result<(), ApiError> {
    let funding = if paid_method == "payable" {
        "2001"
    } else {
        "1002"
    };
    sqlx::query(
        "select id from accounts where organization_id=$1 and code=any($2) order by id for update",
    )
    .bind(organization_id)
    .bind(vec!["1201", funding])
    .execute(&mut **tx)
    .await
    .map_err(database)?;
    Ok(())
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

pub async fn receive(
    pool: &PgPool,
    organization_id: Uuid,
    actor_id: Uuid,
    key: &str,
    input: &ReceivePurchaseInput,
) -> Result<PurchaseOrder, ApiError> {
    let tx = pool.begin().await.map_err(database)?;
    let (tx, result) = receive_in_tx(tx, organization_id, actor_id, key, input).await?;
    tx.commit().await.map_err(database)?;
    Ok(result)
}

pub async fn receive_in_tx<'a>(
    mut tx: Tx<'a>,
    organization_id: Uuid,
    actor_id: Uuid,
    key: &str,
    input: &ReceivePurchaseInput,
) -> Result<(Tx<'a>, PurchaseOrder), ApiError> {
    let key = validate_key(key)?;
    let hash = fingerprint(input)?;
    let (mut lines, total) = calculate_lines(&input.lines)?;
    if !["payable", "bank"].contains(&input.paid_method.as_str()) {
        return Err(validation("paid_method", "付款方式只允許 payable／bank"));
    }
    sqlx::query("select pg_advisory_xact_lock(hashtext($1))")
        .bind(format!("purchasing:receipt:{organization_id}:{key}"))
        .execute(&mut *tx)
        .await
        .map_err(database)?;
    let existing = sqlx::query_as::<_, (Uuid, String)>("select id,request_hash from purchase_orders where organization_id=$1 and idempotency_key=$2")
        .bind(organization_id).bind(&key).fetch_optional(&mut *tx).await.map_err(database)?;
    if let Some((id, existing_hash)) = existing {
        if existing_hash != hash {
            return Err(conflict("同一 Idempotency-Key 不可重用於不同入貨內容"));
        }
        let row = order_row(&mut tx, organization_id, id, false).await?;
        let result = order_model(&mut tx, row).await?;
        return Ok((tx, result));
    }
    let supplier = sqlx::query_as::<_, (String, bool)>(
        "select name,is_active from suppliers where id=$1 and organization_id=$2",
    )
    .bind(input.supplier_id)
    .bind(organization_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database)?
    .ok_or_else(|| validation("supplier_id", "供應商不存在或不屬本組織"))?;
    if !supplier.1 {
        return Err(validation("supplier_id", "供應商已停用，不可建立新入貨單"));
    }
    let context: Option<(String, Uuid)> = sqlx::query_as("select o.base_currency,w.store_id from organizations o,warehouses w join stores s on s.id=w.store_id where o.id=$1 and w.id=$2 and s.organization_id=$1 and w.is_active and s.is_active")
        .bind(organization_id).bind(input.warehouse_id).fetch_optional(&mut *tx).await.map_err(database)?;
    let (base_currency, store_id) =
        context.ok_or_else(|| validation("warehouse_id", "倉庫不存在、停用或不屬本組織"))?;
    if input.currency != base_currency {
        return Err(validation("currency", "入貨幣種必須等於組織基準幣種"));
    }
    for line in &lines {
        let exists: bool = sqlx::query_scalar("select exists(select 1 from products where id=$1 and organization_id=$2 and is_active)")
            .bind(line.product_id).bind(organization_id).fetch_one(&mut *tx).await.map_err(database)?;
        if !exists {
            return Err(validation(
                "lines.product_id",
                "商品不存在、停用或不屬本組織",
            ));
        }
    }
    lines.sort_by_key(|line| line.product_id);
    let product_ids = lines.iter().map(|line| line.product_id).collect::<Vec<_>>();
    lock_pos_resources_in_tx(&mut tx, input.warehouse_id, &product_ids).await?;
    ensure_default_coa_in_tx(&mut tx, organization_id).await?;
    lock_accounts(&mut tx, organization_id, &input.paid_method).await?;
    let id = Uuid::new_v4();
    let po_no = format!("PO-{}", id.simple().to_string()[..12].to_uppercase());
    let order_json = serde_json::json!({
        "id":id,"organization_id":organization_id,"po_no":po_no,"supplier_id":input.supplier_id,
        "warehouse_id":input.warehouse_id,"currency":input.currency,"total_cost":total,
        "paid_method":input.paid_method,"idempotency_key":key,"request_hash":hash
    });
    let line_ids = lines.iter().map(|_| Uuid::new_v4()).collect::<Vec<_>>();
    let lines_json = lines
        .iter()
        .zip(&line_ids)
        .map(|(line, line_id)| {
            serde_json::json!({
                "id":line_id,"product_id":line.product_id,"quantity":line.quantity,
                "unit_cost":line.unit_cost,"line_cost":line.line_cost
            })
        })
        .collect::<Vec<_>>();
    sqlx::query("select purchasing_insert_receipt($1::jsonb,$2::jsonb)")
        .bind(order_json)
        .bind(Value::Array(lines_json))
        .execute(&mut *tx)
        .await
        .map_err(database)?;
    let mut ledger_ids = Vec::with_capacity(lines.len());
    for line in &lines {
        let ledger = purchase_receipt_in_tx(
            &mut tx,
            &PurchaseReceiptInput {
                organization_id,
                warehouse_id: input.warehouse_id,
                product_id: line.product_id,
                quantity: line.quantity,
                unit_cost: line.unit_cost,
                reference_id: id,
                actor_id,
            },
        )
        .await?;
        ledger_ids.push(ledger.id);
    }
    let funding = if input.paid_method == "payable" {
        "2001"
    } else {
        "1002"
    };
    let party = (input.paid_method == "payable").then_some((
        "supplier".to_string(),
        input.supplier_id,
        supplier.0,
    ));
    let journal = post_journal_in_tx(
        &mut tx,
        PostJournalRequest {
            organization_id,
            actor_id,
            entry_date: Utc::now().naive_utc().date(),
            memo: format!("Purchase receipt {po_no}"),
            source_type: "purchase_receipt".into(),
            source_id: Some(id.to_string()),
            base_currency: input.currency.clone(),
            orig_currency: None,
            exchange_rate: None,
            idempotency_key: format!("purchase:receipt:{id}"),
            lines: vec![
                PostJournalLine {
                    account_code: "1201".into(),
                    side: EntrySide::Debit,
                    amount: total,
                    party_type: None,
                    party_id: None,
                    party_name: None,
                },
                PostJournalLine {
                    account_code: funding.into(),
                    side: EntrySide::Credit,
                    amount: total,
                    party_type: party.as_ref().map(|value| value.0.clone()),
                    party_id: party.as_ref().map(|value| value.1),
                    party_name: party.map(|value| value.2),
                },
            ],
        },
    )
    .await?;
    sqlx::query("select purchasing_complete_receipt($1,$2)")
        .bind(id)
        .bind(journal.id)
        .execute(&mut *tx)
        .await
        .map_err(database)?;
    append_event(&mut tx,"purchase.received",store_id,actor_id,serde_json::json!({
        "purchase_order_id":id,"po_no":po_no,"supplier_id":input.supplier_id,"warehouse_id":input.warehouse_id,
        "total_cost":total.to_string(),"ledger_ids":ledger_ids,"journal_entry_id":journal.id
    })).await?;
    let row = order_row(&mut tx, organization_id, id, false).await?;
    let result = order_model(&mut tx, row).await?;
    Ok((tx, result))
}

#[derive(Debug, sqlx::FromRow)]
struct ReturnRow {
    id: Uuid,
    organization_id: Uuid,
    return_no: String,
    original_po_id: Uuid,
    status: String,
    idempotency_key: String,
    total_cost: Decimal,
    journal_entry_id: Option<Uuid>,
    actor_id: Uuid,
    occurred_at: DateTime<Utc>,
}

#[derive(Debug, sqlx::FromRow)]
struct ReturnLineRow {
    id: Uuid,
    original_line_id: Uuid,
    product_id: Uuid,
    quantity: Decimal,
    unit_cost: Decimal,
    line_cost: Decimal,
}

async fn return_model(tx: &mut Tx<'_>, row: ReturnRow) -> Result<PurchaseReturn, ApiError> {
    let lines = sqlx::query_as::<_, ReturnLineRow>("select id,original_line_id,product_id,quantity,unit_cost,line_cost from purchase_return_lines where return_id=$1 order by product_id,id")
        .bind(row.id).fetch_all(&mut **tx).await.map_err(database)?.into_iter().map(|line| PurchaseReturnLine {
            id:line.id,original_line_id:line.original_line_id,product_id:line.product_id,
            quantity:line.quantity,unit_cost:line.unit_cost,line_cost:line.line_cost,
        }).collect();
    let ledger_ids = ledger_ids_tx(tx, "purchase_return", row.id).await?;
    Ok(PurchaseReturn {
        id: row.id,
        organization_id: row.organization_id,
        return_no: row.return_no,
        original_po_id: row.original_po_id,
        status: row.status,
        idempotency_key: row.idempotency_key,
        total_cost: row.total_cost,
        journal_entry_id: row.journal_entry_id,
        ledger_ids,
        actor_id: row.actor_id,
        occurred_at: row.occurred_at,
        lines,
    })
}

async fn return_row(
    tx: &mut Tx<'_>,
    organization_id: Uuid,
    id: Uuid,
) -> Result<ReturnRow, ApiError> {
    sqlx::query_as::<_, ReturnRow>(lt_core::sql::audited_dynamic(format!(
        "select {RETURN_COLUMNS} from purchase_returns where organization_id=$1 and id=$2"
    )))
    .bind(organization_id)
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database)?
    .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "找不到入貨退貨單"))
}

#[derive(Debug)]
struct CalculatedReturnLine {
    id: Uuid,
    original_line_id: Uuid,
    product_id: Uuid,
    quantity: Decimal,
    unit_cost: Decimal,
    line_cost: Decimal,
    allocations: Vec<PosAllocation>,
}

async fn original_layers(
    tx: &mut Tx<'_>,
    order_id: Uuid,
    product_id: Uuid,
    quantity: Decimal,
) -> Result<(Vec<PosAllocation>, Decimal), ApiError> {
    let layers = sqlx::query_as::<_, (Uuid, Decimal, Decimal, Decimal, DateTime<Utc>)>("select f.id,f.remaining_qty,f.unit_cost,f.remaining_value,f.received_at from fifo_cost_layers f join stock_ledger sl on sl.id=f.source_ledger_id where sl.reference_type='purchase_receipt' and sl.reference_id=$1 and f.product_id=$2 and f.layer_type='normal' and f.remaining_qty>0 order by f.received_at,f.sequence,f.id")
        .bind(order_id).bind(product_id).fetch_all(&mut **tx).await.map_err(database)?;
    let candidates = layers
        .iter()
        .map(|layer| (layer.0, layer.1))
        .collect::<Vec<_>>();
    let mut total = Decimal::ZERO;
    let allocations = allocate_return_quantities(&candidates, quantity)?
        .into_iter()
        .map(|(layer_id, allocated)| {
            let (_, remaining, unit_cost, remaining_value, received_at) = layers
                .iter()
                .find(|layer| layer.0 == layer_id)
                .ok_or_else(|| ApiError::new(ErrorCode::InternalError, "FIFO 層配置索引失敗"))?;
            let next_value = (*remaining - allocated)
                .checked_mul(*unit_cost)
                .ok_or_else(|| validation("fifo_allocations", "FIFO 現值運算溢出"))?
                .round_dp_with_strategy(MONEY_SCALE, RoundingStrategy::MidpointAwayFromZero);
            let cost = *remaining_value - next_value;
            total = total
                .checked_add(cost)
                .ok_or_else(|| validation("total_cost", "退貨總成本溢出"))?;
            Ok(PosAllocation {
                layer_id: Some(layer_id),
                quantity: allocated,
                unit_cost: *unit_cost,
                cost,
                received_at: *received_at,
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    Ok((allocations, total))
}

pub async fn return_purchase(
    pool: &PgPool,
    organization_id: Uuid,
    actor_id: Uuid,
    order_id: Uuid,
    key: &str,
    input: &ReturnPurchaseInput,
) -> Result<PurchaseReturn, ApiError> {
    let tx = pool.begin().await.map_err(database)?;
    let (tx, result) =
        return_purchase_in_tx(tx, organization_id, actor_id, order_id, key, input).await?;
    tx.commit().await.map_err(database)?;
    Ok(result)
}

pub async fn return_purchase_in_tx<'a>(
    mut tx: Tx<'a>,
    organization_id: Uuid,
    actor_id: Uuid,
    order_id: Uuid,
    key: &str,
    input: &ReturnPurchaseInput,
) -> Result<(Tx<'a>, PurchaseReturn), ApiError> {
    let key = validate_key(key)?;
    let hash = fingerprint(input)?;
    if input.lines.is_empty() || input.lines.len() > 100 {
        return Err(validation("lines", "退貨必須有 1 至 100 行"));
    }
    let mut seen = BTreeSet::new();
    for line in &input.lines {
        if !seen.insert(line.original_line_id) {
            return Err(validation("lines", "退貨原行不可重複"));
        }
        money(line.quantity, "lines.quantity")?;
    }
    sqlx::query("select pg_advisory_xact_lock(hashtext($1))")
        .bind(format!("purchasing:return:{organization_id}:{key}"))
        .execute(&mut *tx)
        .await
        .map_err(database)?;
    let existing = sqlx::query_as::<_, (Uuid, String)>("select id,request_hash from purchase_returns where organization_id=$1 and idempotency_key=$2")
        .bind(organization_id).bind(&key).fetch_optional(&mut *tx).await.map_err(database)?;
    if let Some((id, existing_hash)) = existing {
        if existing_hash != hash {
            return Err(conflict("同一 Idempotency-Key 不可重用於不同退貨內容"));
        }
        let row = return_row(&mut tx, organization_id, id).await?;
        let result = return_model(&mut tx, row).await?;
        return Ok((tx, result));
    }
    let order = order_row(&mut tx, organization_id, order_id, true).await?;
    if !["received", "partially_returned"].contains(&order.status.as_str()) {
        return Err(conflict(format!("入貨單狀態 {} 不可退貨", order.status)));
    }
    let supplier_name = order.supplier_name.clone();
    let mut calculated = Vec::with_capacity(input.lines.len());
    let mut total = Decimal::ZERO;
    for line in &input.lines {
        let original = sqlx::query_as::<_, OrderLineRow>("select id,product_id,quantity,unit_cost,line_cost,returned_quantity from purchase_order_lines where id=$1 and purchase_order_id=$2 for update")
            .bind(line.original_line_id).bind(order_id).fetch_optional(&mut *tx).await.map_err(database)?
            .ok_or_else(|| validation("original_line_id", "退貨行不屬於原入貨單"))?;
        let quantity = money(line.quantity, "lines.quantity")?;
        let available = original.quantity - original.returned_quantity;
        if quantity > available {
            return Err(conflict("累計退貨數量不可超過原入貨數量"));
        }
        let (allocations, line_cost) =
            original_layers(&mut tx, order_id, original.product_id, quantity).await?;
        total = total
            .checked_add(line_cost)
            .ok_or_else(|| validation("total_cost", "退貨總成本溢出"))?;
        calculated.push(CalculatedReturnLine {
            id: Uuid::new_v4(),
            original_line_id: original.id,
            product_id: original.product_id,
            quantity,
            unit_cost: original.unit_cost,
            line_cost,
            allocations,
        });
    }
    calculated.sort_by_key(|line| line.product_id);
    let product_ids = calculated
        .iter()
        .map(|line| line.product_id)
        .collect::<Vec<_>>();
    lock_pos_resources_in_tx(&mut tx, order.warehouse_id, &product_ids).await?;
    ensure_default_coa_in_tx(&mut tx, organization_id).await?;
    lock_accounts(&mut tx, organization_id, &order.paid_method).await?;
    let return_id = Uuid::new_v4();
    let return_no = format!("PR-{}", return_id.simple().to_string()[..12].to_uppercase());
    let return_json = serde_json::json!({
        "id":return_id,"organization_id":organization_id,"return_no":return_no,"original_po_id":order_id,
        "total_cost":total,"idempotency_key":key,"request_hash":hash,"actor_id":actor_id
    });
    let lines_json = calculated
        .iter()
        .map(|line| {
            serde_json::json!({
                "id":line.id,"original_line_id":line.original_line_id,"quantity":line.quantity,
                "unit_cost":line.unit_cost,"line_cost":line.line_cost,
                "fifo_allocations":line.allocations
            })
        })
        .collect::<Vec<_>>();
    sqlx::query("select purchasing_insert_return($1::jsonb,$2::jsonb)")
        .bind(return_json)
        .bind(Value::Array(lines_json))
        .execute(&mut *tx)
        .await
        .map_err(database)?;
    let mut ledger_ids = Vec::with_capacity(calculated.len());
    for line in &calculated {
        let layers = line
            .allocations
            .iter()
            .map(|allocation| {
                allocation
                    .layer_id
                    .map(|layer_id| PurchaseLayerInput {
                        layer_id,
                        quantity: allocation.quantity,
                    })
                    .ok_or_else(|| ApiError::new(ErrorCode::InternalError, "原層配置缺少 layer_id"))
            })
            .collect::<Result<Vec<_>, ApiError>>()?;
        let movement = purchase_return_in_tx(
            &mut tx,
            &PurchaseReturnInput {
                organization_id,
                warehouse_id: order.warehouse_id,
                product_id: line.product_id,
                original_po_id: order_id,
                quantity: line.quantity,
                reference_id: return_id,
                actor_id,
                layers,
            },
        )
        .await?;
        if movement.total_cost != line.line_cost {
            return Err(conflict("退貨 FIFO 成本與原入貨行成本不一致"));
        }
        ledger_ids.push(movement.ledger_id);
        let allocations = serde_json::to_value(&movement.allocations)
            .map_err(|error| ApiError::new(ErrorCode::InternalError, error.to_string()))?;
        sqlx::query("select purchasing_set_return_allocations($1,$2,$3::jsonb)")
            .bind(organization_id)
            .bind(line.id)
            .bind(allocations)
            .execute(&mut *tx)
            .await
            .map_err(database)?;
    }
    let funding = if order.paid_method == "payable" {
        "2001"
    } else {
        "1002"
    };
    let party = (order.paid_method == "payable").then_some((
        "supplier".to_string(),
        order.supplier_id,
        supplier_name,
    ));
    let journal = post_journal_in_tx(
        &mut tx,
        PostJournalRequest {
            organization_id,
            actor_id,
            entry_date: Utc::now().naive_utc().date(),
            memo: format!("Purchase return {return_no}"),
            source_type: "purchase_return".into(),
            source_id: Some(return_id.to_string()),
            base_currency: order.currency.clone(),
            orig_currency: None,
            exchange_rate: None,
            idempotency_key: format!("purchase:return:{return_id}"),
            lines: vec![
                PostJournalLine {
                    account_code: funding.into(),
                    side: EntrySide::Debit,
                    amount: total,
                    party_type: party.as_ref().map(|value| value.0.clone()),
                    party_id: party.as_ref().map(|value| value.1),
                    party_name: party.map(|value| value.2),
                },
                PostJournalLine {
                    account_code: "1201".into(),
                    side: EntrySide::Credit,
                    amount: total,
                    party_type: None,
                    party_id: None,
                    party_name: None,
                },
            ],
        },
    )
    .await?;
    sqlx::query("select purchasing_complete_return($1,$2)")
        .bind(return_id)
        .bind(journal.id)
        .execute(&mut *tx)
        .await
        .map_err(database)?;
    let updated_order = order_row(&mut tx, organization_id, order_id, false).await?;
    let updated_lines = sqlx::query_as::<_, OrderLineRow>(
        "select id,product_id,quantity,unit_cost,line_cost,returned_quantity from purchase_order_lines where purchase_order_id=$1",
    )
    .bind(order_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(database)?;
    let mut all_returned = true;
    let mut any_returned = false;
    for line in updated_lines {
        match status_after_return(line.quantity, line.returned_quantity)? {
            "returned" => any_returned = true,
            "partially_returned" => {
                all_returned = false;
                any_returned = true;
            }
            _ => all_returned = false,
        }
    }
    let expected_status = if all_returned {
        "returned"
    } else if any_returned {
        "partially_returned"
    } else {
        "received"
    };
    if updated_order.status != expected_status {
        return Err(ApiError::new(
            ErrorCode::InternalError,
            "退貨完成後狀態機與累計退貨數量不一致",
        ));
    }
    let store_id: Uuid = sqlx::query_scalar("select store_id from warehouses where id=$1")
        .bind(order.warehouse_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(database)?;
    append_event(&mut tx,"purchase.returned",store_id,actor_id,serde_json::json!({
        "purchase_return_id":return_id,"return_no":return_no,"purchase_order_id":order_id,
        "supplier_id":order.supplier_id,"warehouse_id":order.warehouse_id,"total_cost":total.to_string(),
        "ledger_ids":ledger_ids,"journal_entry_id":journal.id
    })).await?;
    let row = return_row(&mut tx, organization_id, return_id).await?;
    let result = return_model(&mut tx, row).await?;
    Ok((tx, result))
}
