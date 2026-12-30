//! M05 PostgreSQL 記帳引擎。寫入共用 caller transaction，讓 M04 → M05 可原子編排。

use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, Utc};
use lt_core::{ApiError, ErrorCode, ErrorDetail};
use rust_decimal::Decimal;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::models::*;

const DEFAULT_COA: [(&str, &str, &str, Option<&str>); 10] = [
    ("1001", "現金", "asset", None),
    ("1002", "銀行／電子支付", "asset", None),
    ("1101", "應收帳款", "asset", Some("client")),
    ("1201", "存貨資產", "asset", None),
    ("2001", "應付帳款", "liability", Some("supplier")),
    ("3001", "業主權益", "equity", None),
    ("4001", "銷售收入", "income", None),
    ("4002", "銷售退貨與折讓", "income", None),
    ("5001", "營運費用", "expense", None),
    ("5101", "銷貨成本 COGS", "expense", None),
];
const ENTRY_COLUMNS: &str = "id, organization_id, entry_no, entry_date, memo, source_type, source_id, base_currency, orig_currency, exchange_rate, idempotency_key, status, reversal_of_entry_id, posted_at, actor_id";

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
        let message = db.message();
        if db.code().as_deref() == Some("23505") {
            return conflict("科目代碼、冪等鍵或紅沖關聯重複，請使用唯一值");
        }
        if message.contains("same idempotency key") || message.contains("already been reversed") {
            return conflict("同一冪等鍵不可重用於不同內容，或原分錄已完成紅沖");
        }
        if message.contains("unbalanced journal") {
            return ApiError::new(ErrorCode::AccUnbalancedJournal, message);
        }
        if db.code().as_deref() == Some("23503") {
            return validation("reference", "關聯主檔不存在或仍被使用");
        }
        if matches!(
            db.code().as_deref(),
            Some("P0001" | "22000" | "22003" | "22P02" | "23514")
        ) {
            return validation("payload", message);
        }
    }
    tracing::error!(%error, "accounting 資料庫操作失敗");
    ApiError::new(ErrorCode::InternalError, "會計資料庫操作失敗，請稍候重試")
}

/// 新裝與舊裝共用的冪等 CoA seeding；只使用 caller 的交易，絕不自行 commit。
pub async fn ensure_default_coa_in_tx(
    tx: &mut PgConnection,
    organization_id: Uuid,
) -> Result<(), ApiError> {
    for (code, name, account_type, requires_party_type) in DEFAULT_COA {
        sqlx::query(
            "insert into accounts (id, organization_id, code, name, account_type, is_system, requires_party_type) values ($1, $2, $3, $4, $5, true, $6) on conflict (organization_id, code) do nothing",
        )
        .bind(Uuid::new_v4())
        .bind(organization_id)
        .bind(code)
        .bind(name)
        .bind(account_type)
        .bind(requires_party_type)
        .execute(&mut *tx)
        .await
        .map_err(database)?;
    }
    Ok(())
}

/// M06 稅／運費明確科目：2002 應付銷售稅（負債）；4003 運費收入（收入）。
/// 由 M05 自己擁有寫入，M06 不得直接揍作會計表。
pub async fn ensure_pos_coa_in_tx(
    tx: &mut PgConnection,
    organization_id: Uuid,
) -> Result<(), ApiError> {
    ensure_default_coa_in_tx(&mut *tx, organization_id).await?;
    for (code, name, account_type) in [
        ("2002", "應付銷售稅", "liability"),
        ("4003", "運費收入", "income"),
    ] {
        sqlx::query(
            "insert into accounts(id,organization_id,code,name,account_type,is_system) values($1,$2,$3,$4,$5,true) on conflict(organization_id,code) do nothing",
        )
        .bind(Uuid::new_v4())
        .bind(organization_id)
        .bind(code)
        .bind(name)
        .bind(account_type)
        .execute(&mut *tx)
        .await
        .map_err(database)?;
    }
    Ok(())
}

pub async fn ensure_default_coa(pool: &PgPool, organization_id: Uuid) -> Result<(), ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    ensure_default_coa_in_tx(&mut tx, organization_id).await?;
    tx.commit().await.map_err(database)
}

pub async fn list_accounts(pool: &PgPool, organization_id: Uuid) -> Result<Vec<Account>, ApiError> {
    Ok(
        list_accounts_filtered(pool, organization_id, &AccountQuery::default())
            .await?
            .items,
    )
}

pub async fn list_accounts_filtered(
    pool: &PgPool,
    organization_id: Uuid,
    query: &AccountQuery,
) -> Result<Page<Account>, ApiError> {
    let active = match query.status.as_deref() {
        None | Some("all") => None,
        Some("active") => Some(true),
        Some("inactive") => Some(false),
        _ => return Err(validation("status", "科目狀態只允許 active／inactive／all")),
    };
    if query
        .account_type
        .as_deref()
        .is_some_and(|kind| !["asset", "liability", "equity", "income", "expense"].contains(&kind))
    {
        return Err(validation("account_type", "無效的會計五大類"));
    }
    let (page, per_page, offset) = query.normalized()?;
    let mut tx = pool.begin().await.map_err(database)?;
    ensure_default_coa_in_tx(&mut tx, organization_id).await?;
    let total = sqlx::query_scalar(
        "select count(*) from accounts where organization_id = $1 and ($2::text is null or account_type = $2) and ($3::boolean is null or is_active = $3)",
    )
    .bind(organization_id)
    .bind(&query.account_type)
    .bind(active)
    .fetch_one(&mut *tx)
    .await
    .map_err(database)?;
    let accounts = sqlx::query_as::<_, Account>(
        "select id, organization_id, code, name, account_type, is_system, is_active, parent_id, requires_party_type, created_at from accounts where organization_id = $1 and ($2::text is null or account_type = $2) and ($3::boolean is null or is_active = $3) order by code limit $4 offset $5",
    )
    .bind(organization_id)
    .bind(&query.account_type)
    .bind(active)
    .bind(per_page)
    .bind(offset)
    .fetch_all(&mut *tx)
    .await
    .map_err(database)?;
    tx.commit().await.map_err(database)?;
    Ok(Page::new(accounts, total, page, per_page))
}

pub async fn create_account(
    pool: &PgPool,
    organization_id: Uuid,
    input: &CreateAccount,
) -> Result<Account, ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    let account = create_account_in_tx(&mut tx, organization_id, input).await?;
    tx.commit().await.map_err(database)?;
    Ok(account)
}

pub async fn create_account_in_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    organization_id: Uuid,
    input: &CreateAccount,
) -> Result<Account, ApiError> {
    let code = input.code.trim();
    let name = input.name.trim();
    if code.is_empty() || code.chars().count() > 20 || name.is_empty() || name.chars().count() > 200
    {
        return Err(validation("code", "科目代碼與名稱必填，且不可超過長度上限"));
    }
    if !["asset", "liability", "equity", "income", "expense"].contains(&input.account_type.as_str())
    {
        return Err(validation("account_type", "科目必須屬於會計五大類"));
    }
    if input
        .requires_party_type
        .as_deref()
        .is_some_and(|kind| !["client", "supplier"].contains(&kind))
    {
        return Err(validation(
            "requires_party_type",
            "往來要求只允許 client／supplier／null",
        ));
    }
    ensure_default_coa_in_tx(tx, organization_id).await?;
    if let Some(parent_id) = input.parent_id {
        let exists: bool = sqlx::query_scalar(
            "select exists(select 1 from accounts where id = $1 and organization_id = $2)",
        )
        .bind(parent_id)
        .bind(organization_id)
        .fetch_one(&mut **tx)
        .await
        .map_err(database)?;
        if !exists {
            return Err(validation("parent_id", "上級科目不存在或不屬本組織"));
        }
    }
    let id = Uuid::new_v4();
    sqlx::query(
        "insert into accounts (id, organization_id, code, name, account_type, is_system, parent_id, requires_party_type) values ($1, $2, $3, $4, $5, false, $6, $7)",
    )
    .bind(id)
    .bind(organization_id)
    .bind(code)
    .bind(name)
    .bind(&input.account_type)
    .bind(input.parent_id)
    .bind(&input.requires_party_type)
    .execute(&mut **tx)
    .await
    .map_err(database)?;
    sqlx::query_as::<_, Account>(
        "select id, organization_id, code, name, account_type, is_system, is_active, parent_id, requires_party_type, created_at from accounts where id = $1",
    )
    .bind(id)
    .fetch_one(&mut **tx)
    .await
    .map_err(database)
}

pub async fn get_account_for_update(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    organization_id: Uuid,
    id: Uuid,
) -> Result<Account, ApiError> {
    sqlx::query_as::<_, Account>(
        "select id, organization_id, code, name, account_type, is_system, is_active, parent_id, requires_party_type, created_at from accounts where id=$1 and organization_id=$2 for update",
    )
    .bind(id)
    .bind(organization_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database)?
    .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "找不到會計科目"))
}

pub async fn update_account(
    pool: &PgPool,
    organization_id: Uuid,
    id: Uuid,
    input: &UpdateAccount,
) -> Result<Account, ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    let account = update_account_in_tx(&mut tx, organization_id, id, input).await?;
    tx.commit().await.map_err(database)?;
    Ok(account)
}

pub async fn update_account_in_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    organization_id: Uuid,
    id: Uuid,
    input: &UpdateAccount,
) -> Result<Account, ApiError> {
    ensure_default_coa_in_tx(tx, organization_id).await?;
    sqlx::query_as::<_, Account>(
        "update accounts set is_active = $3 where id = $1 and organization_id = $2 returning id, organization_id, code, name, account_type, is_system, is_active, parent_id, requires_party_type, created_at",
    )
    .bind(id)
    .bind(organization_id)
    .bind(input.is_active)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database)?
    .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "找不到會計科目"))
}

pub async fn delete_account(
    pool: &PgPool,
    organization_id: Uuid,
    id: Uuid,
) -> Result<(), ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    delete_account_in_tx(&mut tx, organization_id, id).await?;
    tx.commit().await.map_err(database)
}

pub async fn delete_account_in_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    organization_id: Uuid,
    id: Uuid,
) -> Result<(), ApiError> {
    ensure_default_coa_in_tx(tx, organization_id).await?;
    let protected: Option<(bool, bool)> = sqlx::query_as(
        "select a.is_system, exists(select 1 from journal_lines l where l.account_id = a.id) from accounts a where a.id = $1 and a.organization_id = $2 for update of a",
    )
    .bind(id)
    .bind(organization_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database)?;
    let Some((is_system, posted)) = protected else {
        return Err(ApiError::new(ErrorCode::NotFound, "找不到會計科目"));
    };
    if is_system || posted {
        return Err(conflict("系統或已過帳科目只可停用，不可物理刪除"));
    }
    sqlx::query("delete from accounts where id = $1 and organization_id = $2")
        .bind(id)
        .bind(organization_id)
        .execute(&mut **tx)
        .await
        .map_err(database)?;
    Ok(())
}

#[derive(Debug, sqlx::FromRow)]
struct JournalEntryRow {
    id: Uuid,
    organization_id: Uuid,
    entry_no: String,
    entry_date: NaiveDate,
    memo: String,
    source_type: String,
    source_id: Option<String>,
    base_currency: String,
    orig_currency: Option<String>,
    exchange_rate: Option<Decimal>,
    idempotency_key: String,
    status: String,
    reversal_of_entry_id: Option<Uuid>,
    posted_at: DateTime<Utc>,
    actor_id: Uuid,
}

#[derive(Debug, sqlx::FromRow)]
struct JournalLineRow {
    id: Uuid,
    entry_id: Uuid,
    line_no: i32,
    account_id: Uuid,
    account_code: String,
    side: String,
    amount: Decimal,
    party_type: Option<String>,
    party_id: Option<Uuid>,
    party_name: Option<String>,
}

fn line_model(row: JournalLineRow) -> JournalLine {
    JournalLine {
        id: row.id,
        entry_id: row.entry_id,
        line_no: row.line_no,
        account_id: row.account_id,
        account_code: row.account_code,
        side: row.side,
        amount: row.amount,
        party_type: row.party_type,
        party_id: row.party_id,
        party_name: row.party_name,
    }
}

async fn journal_lines_tx(
    tx: &mut PgConnection,
    entry_id: Uuid,
) -> Result<Vec<JournalLine>, ApiError> {
    let rows = sqlx::query_as::<_, JournalLineRow>(
        "select l.id, l.entry_id, l.line_no, l.account_id, a.code account_code, l.side, l.amount, l.party_type, l.party_id, l.party_name from journal_lines l join accounts a on a.id = l.account_id where l.entry_id = $1 order by l.line_no",
    )
    .bind(entry_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(database)?;
    Ok(rows.into_iter().map(line_model).collect())
}

fn entry_model(row: JournalEntryRow, lines: Vec<JournalLine>) -> JournalEntry {
    JournalEntry {
        id: row.id,
        organization_id: row.organization_id,
        entry_no: row.entry_no,
        entry_date: row.entry_date,
        memo: row.memo,
        source_type: row.source_type,
        source_id: row.source_id,
        base_currency: row.base_currency,
        orig_currency: row.orig_currency,
        exchange_rate: row.exchange_rate,
        idempotency_key: row.idempotency_key,
        status: row.status,
        reversal_of_entry_id: row.reversal_of_entry_id,
        posted_at: row.posted_at,
        actor_id: row.actor_id,
        lines,
    }
}

async fn load_journal_tx(
    tx: &mut PgConnection,
    organization_id: Uuid,
    id: Uuid,
) -> Result<JournalEntry, ApiError> {
    let row = sqlx::query_as::<_, JournalEntryRow>(lt_core::sql::audited_dynamic(format!(
        "select {ENTRY_COLUMNS} from journal_entries where id = $1 and organization_id = $2"
    )))
    .bind(id)
    .bind(organization_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database)?
    .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "找不到會計分錄"))?;
    let lines = journal_lines_tx(&mut *tx, id).await?;
    Ok(entry_model(row, lines))
}

async fn validate_required_parties(
    tx: &mut PgConnection,
    organization_id: Uuid,
    lines: &[PostJournalLine],
) -> Result<(), ApiError> {
    let codes = lines
        .iter()
        .map(|line| line.account_code.clone())
        .collect::<Vec<_>>();
    let rows = sqlx::query_as::<_, (String, Option<String>)>(
        "select code, requires_party_type from accounts where organization_id = $1 and code = any($2)",
    )
    .bind(organization_id)
    .bind(codes)
    .fetch_all(&mut *tx)
    .await
    .map_err(database)?;
    let requirements = rows.into_iter().collect::<BTreeMap<_, _>>();
    for (index, line) in lines.iter().enumerate() {
        let Some(required) = requirements.get(&line.account_code).and_then(Clone::clone) else {
            continue;
        };
        if line.party_type.as_deref() != Some(required.as_str())
            || line.party_id.is_none()
            || line.party_name.as_deref().map_or(true, str::is_empty)
        {
            return Err(validation(
                &format!("lines[{index}].party"),
                format!("科目 {} 必須標注 {required} 往來對象", line.account_code),
            ));
        }
    }
    Ok(())
}

/// 核心共享介面：M06／M09 在自己的交易內先寫 M04，再以本函式過帳；不自行 begin／commit。
pub async fn post_journal_in_tx(
    tx: &mut PgConnection,
    request: PostJournalRequest,
) -> Result<JournalEntry, ApiError> {
    let request = normalize_posting(request)?;
    ensure_default_coa_in_tx(&mut *tx, request.organization_id).await?;
    validate_required_parties(&mut *tx, request.organization_id, &request.lines).await?;
    let base_currency: String =
        sqlx::query_scalar("select base_currency from organizations where id = $1")
            .bind(request.organization_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(database)?
            .ok_or_else(|| validation("organization_id", "組織不存在"))?;
    if base_currency != request.base_currency {
        return Err(validation(
            "base_currency",
            "分錄幣種必須等於組織單一基準幣種",
        ));
    }
    let fingerprint = request.fingerprint()?;
    let lines = serde_json::to_value(&request.lines)
        .map_err(|error| validation("lines", format!("明細無法序列化：{error}")))?;
    let id = sqlx::query_scalar::<_, Uuid>(
        "select append_journal($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12::jsonb, null)",
    )
    .bind(request.organization_id)
    .bind(request.actor_id)
    .bind(request.entry_date)
    .bind(&request.memo)
    .bind(&request.source_type)
    .bind(&request.source_id)
    .bind(&request.base_currency)
    .bind(&request.orig_currency)
    .bind(request.exchange_rate)
    .bind(&request.idempotency_key)
    .bind(fingerprint)
    .bind(lines)
    .fetch_one(&mut *tx)
    .await
    .map_err(database)?;
    load_journal_tx(&mut *tx, request.organization_id, id).await
}

pub async fn post_journal(
    pool: &PgPool,
    request: PostJournalRequest,
) -> Result<JournalEntry, ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    let posted = post_journal_in_tx(&mut tx, request).await?;
    tx.commit().await.map_err(database)?;
    Ok(posted)
}

pub async fn get_journal(
    pool: &PgPool,
    organization_id: Uuid,
    id: Uuid,
) -> Result<JournalEntry, ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    ensure_default_coa_in_tx(&mut tx, organization_id).await?;
    let journal = load_journal_tx(&mut tx, organization_id, id).await?;
    tx.commit().await.map_err(database)?;
    Ok(journal)
}

fn validate_filters(
    start_date: Option<NaiveDate>,
    end_date: Option<NaiveDate>,
    party_type: Option<&str>,
) -> Result<(), ApiError> {
    if start_date
        .zip(end_date)
        .is_some_and(|(start, end)| start > end)
    {
        return Err(validation("date", "開始日期不可晚於結束日期"));
    }
    if party_type.is_some_and(|kind| !["client", "supplier"].contains(&kind)) {
        return Err(validation("party_type", "往來對象只允許 client／supplier"));
    }
    Ok(())
}

pub async fn list_journals(
    pool: &PgPool,
    organization_id: Uuid,
    query: &JournalQuery,
) -> Result<Page<JournalEntry>, ApiError> {
    validate_filters(
        query.start_date,
        query.end_date,
        query.party_type.as_deref(),
    )?;
    ensure_default_coa(pool, organization_id).await?;
    let (page, per_page, offset) = query.normalized()?;
    let total = sqlx::query_scalar(
        "select count(*) from journal_entries e where e.organization_id = $1 and ($2::date is null or e.entry_date >= $2) and ($3::date is null or e.entry_date <= $3) and ($4::text is null or exists(select 1 from journal_lines l where l.entry_id = e.id and l.party_type = $4)) and ($5::uuid is null or exists(select 1 from journal_lines l where l.entry_id = e.id and l.party_id = $5))",
    )
    .bind(organization_id).bind(query.start_date).bind(query.end_date).bind(&query.party_type).bind(query.party_id)
    .fetch_one(pool).await.map_err(database)?;
    let rows = sqlx::query_as::<_, JournalEntryRow>(
        lt_core::sql::audited_dynamic(format!("select {ENTRY_COLUMNS} from journal_entries e where e.organization_id = $1 and ($2::date is null or e.entry_date >= $2) and ($3::date is null or e.entry_date <= $3) and ($4::text is null or exists(select 1 from journal_lines l where l.entry_id = e.id and l.party_type = $4)) and ($5::uuid is null or exists(select 1 from journal_lines l where l.entry_id = e.id and l.party_id = $5)) order by e.sequence desc limit $6 offset $7")),
    )
    .bind(organization_id).bind(query.start_date).bind(query.end_date).bind(&query.party_type).bind(query.party_id).bind(per_page).bind(offset)
    .fetch_all(pool).await.map_err(database)?;
    let mut tx = pool.begin().await.map_err(database)?;
    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        let lines = journal_lines_tx(&mut tx, row.id).await?;
        items.push(entry_model(row, lines));
    }
    tx.commit().await.map_err(database)?;
    Ok(Page::new(items, total, page, per_page))
}

pub async fn reverse_journal(
    pool: &PgPool,
    organization_id: Uuid,
    actor_id: Uuid,
    original_id: Uuid,
    idempotency_key: String,
) -> Result<JournalEntry, ApiError> {
    let mut tx = pool.begin().await.map_err(database)?;
    let original = load_journal_tx(&mut tx, organization_id, original_id).await?;
    let lines = original
        .lines
        .iter()
        .map(|line| PostJournalLine {
            account_code: line.account_code.clone(),
            side: match line.side.as_str() {
                "debit" => EntrySide::Credit,
                "credit" => EntrySide::Debit,
                _ => EntrySide::Debit,
            },
            amount: line.amount,
            party_type: line.party_type.clone(),
            party_id: line.party_id,
            party_name: line.party_name.clone(),
        })
        .collect::<Vec<_>>();
    let request = PostJournalRequest {
        organization_id,
        actor_id,
        entry_date: original.entry_date,
        memo: format!("Reversal of {}", original.entry_no),
        source_type: "reversal".into(),
        source_id: Some(original.entry_no.clone()),
        base_currency: original.base_currency.clone(),
        orig_currency: original.orig_currency.clone(),
        exchange_rate: original.exchange_rate,
        idempotency_key: idempotency_key.trim().to_string(),
        lines,
    };
    if request.idempotency_key.is_empty() || request.idempotency_key.chars().count() > 200 {
        return Err(validation(
            "idempotency_key",
            "紅沖必須提供有效 Idempotency-Key",
        ));
    }
    let fingerprint = request.fingerprint()?;
    let id = sqlx::query_scalar::<_, Uuid>("select reverse_journal($1, $2, $3, $4, $5)")
        .bind(organization_id)
        .bind(actor_id)
        .bind(original_id)
        .bind(&request.idempotency_key)
        .bind(fingerprint)
        .fetch_one(&mut *tx)
        .await
        .map_err(database)?;
    let reversed = load_journal_tx(&mut tx, organization_id, id).await?;
    tx.commit().await.map_err(database)?;
    Ok(reversed)
}

pub async fn list_account_ledger(
    pool: &PgPool,
    organization_id: Uuid,
    account_id: Uuid,
    query: &AccountLedgerQuery,
) -> Result<Page<AccountLedgerLine>, ApiError> {
    validate_filters(
        query.start_date,
        query.end_date,
        query.party_type.as_deref(),
    )?;
    ensure_default_coa(pool, organization_id).await?;
    let exists: bool = sqlx::query_scalar(
        "select exists(select 1 from accounts where id = $1 and organization_id = $2)",
    )
    .bind(account_id)
    .bind(organization_id)
    .fetch_one(pool)
    .await
    .map_err(database)?;
    if !exists {
        return Err(ApiError::new(ErrorCode::NotFound, "找不到會計科目"));
    }
    let (page, per_page, offset) = query.normalized()?;
    let total = sqlx::query_scalar(
        "select count(*) from journal_lines l join journal_entries e on e.id = l.entry_id where l.account_id = $1 and e.organization_id = $2 and ($3::date is null or e.entry_date >= $3) and ($4::date is null or e.entry_date <= $4) and ($5::text is null or l.party_type = $5) and ($6::uuid is null or l.party_id = $6)",
    )
    .bind(account_id).bind(organization_id).bind(query.start_date).bind(query.end_date).bind(&query.party_type).bind(query.party_id)
    .fetch_one(pool).await.map_err(database)?;
    let items = sqlx::query_as::<_, AccountLedgerLine>(
        "select e.id entry_id, e.entry_no, e.entry_date, e.memo, l.line_no, l.side, l.amount, l.party_type, l.party_id, l.party_name, e.posted_at from journal_lines l join journal_entries e on e.id = l.entry_id where l.account_id = $1 and e.organization_id = $2 and ($3::date is null or e.entry_date >= $3) and ($4::date is null or e.entry_date <= $4) and ($5::text is null or l.party_type = $5) and ($6::uuid is null or l.party_id = $6) order by e.sequence, l.line_no limit $7 offset $8",
    )
    .bind(account_id).bind(organization_id).bind(query.start_date).bind(query.end_date).bind(&query.party_type).bind(query.party_id).bind(per_page).bind(offset)
    .fetch_all(pool).await.map_err(database)?;
    Ok(Page::new(items, total, page, per_page))
}

pub async fn trial_balance(
    pool: &PgPool,
    organization_id: Uuid,
    query: &TrialBalanceQuery,
) -> Result<TrialBalance, ApiError> {
    validate_filters(
        query.start_date,
        query.end_date,
        query.party_type.as_deref(),
    )?;
    ensure_default_coa(pool, organization_id).await?;
    // party 篩選以「含該 party 的完整分錄」為單位，故總借貸仍然平衡；closing 只受 end_date 影響。
    let items = sqlx::query_as::<_, TrialBalanceRow>(
        "select a.id account_id, a.code, a.name, a.account_type, coalesce(p.debit, 0)::numeric(30,4) period_debit, coalesce(p.credit, 0)::numeric(30,4) period_credit, coalesce(p.debit - p.credit, 0)::numeric(30,4) period_net, coalesce(c.balance, 0)::numeric(30,4) closing_balance from accounts a left join lateral (select sum(case when l.side = 'debit' then l.amount else 0 end) debit, sum(case when l.side = 'credit' then l.amount else 0 end) credit from journal_lines l join journal_entries e on e.id = l.entry_id where l.account_id = a.id and e.organization_id = $1 and ($2::date is null or e.entry_date >= $2) and ($3::date is null or e.entry_date <= $3) and (($4::text is null and $5::uuid is null) or exists (select 1 from journal_lines pf where pf.entry_id = e.id and ($4::text is null or pf.party_type = $4) and ($5::uuid is null or pf.party_id = $5)))) p on true left join lateral (select sum(case when l.side = 'debit' then l.amount else -l.amount end) balance from journal_lines l join journal_entries e on e.id = l.entry_id where l.account_id = a.id and e.organization_id = $1 and ($3::date is null or e.entry_date <= $3) and (($4::text is null and $5::uuid is null) or exists (select 1 from journal_lines pf where pf.entry_id = e.id and ($4::text is null or pf.party_type = $4) and ($5::uuid is null or pf.party_id = $5)))) c on true where a.organization_id = $1 and (($4::text is null and $5::uuid is null) or exists (select 1 from journal_lines al join journal_entries ae on ae.id = al.entry_id where al.account_id = a.id and ae.organization_id = $1 and ($2::date is null or ae.entry_date >= $2) and ($3::date is null or ae.entry_date <= $3) and exists (select 1 from journal_lines pf where pf.entry_id = ae.id and ($4::text is null or pf.party_type = $4) and ($5::uuid is null or pf.party_id = $5)))) order by a.code",
    )
    .bind(organization_id).bind(query.start_date).bind(query.end_date).bind(&query.party_type).bind(query.party_id)
    .fetch_all(pool).await.map_err(database)?;
    let sub_ledgers = sqlx::query_as::<_, PartyBalanceRow>(
        "select a.id account_id, a.code account_code, b.party_type, b.party_id, b.party_name, p.debit::numeric(30,4) period_debit, p.credit::numeric(30,4) period_credit, (p.debit - p.credit)::numeric(30,4) period_net, coalesce(c.balance, 0)::numeric(30,4) closing_balance from party_balances b join accounts a on a.id = b.account_id join lateral (select sum(case when l.side = 'debit' then l.amount else 0 end) debit, sum(case when l.side = 'credit' then l.amount else 0 end) credit from journal_lines l join journal_entries e on e.id = l.entry_id where l.account_id = b.account_id and l.party_type = b.party_type and l.party_id = b.party_id and e.organization_id = $1 and ($2::date is null or e.entry_date >= $2) and ($3::date is null or e.entry_date <= $3)) p on true left join lateral (select sum(case when l.side = 'debit' then l.amount else -l.amount end) balance from journal_lines l join journal_entries e on e.id = l.entry_id where l.account_id = b.account_id and l.party_type = b.party_type and l.party_id = b.party_id and e.organization_id = $1 and ($3::date is null or e.entry_date <= $3)) c on true where b.organization_id = $1 and a.requires_party_type is not null and p.debit is not null and ($4::text is null or b.party_type = $4) and ($5::uuid is null or b.party_id = $5) order by a.code, b.party_type, b.party_id",
    )
    .bind(organization_id).bind(query.start_date).bind(query.end_date).bind(&query.party_type).bind(query.party_id)
    .fetch_all(pool).await.map_err(database)?;
    let (total_debit, total_credit): (Decimal, Decimal) = sqlx::query_as(
        "select coalesce(sum(case when l.side = 'debit' then l.amount else 0 end), 0)::numeric(30,4), coalesce(sum(case when l.side = 'credit' then l.amount else 0 end), 0)::numeric(30,4) from journal_lines l join journal_entries e on e.id = l.entry_id where e.organization_id = $1 and ($2::date is null or e.entry_date >= $2) and ($3::date is null or e.entry_date <= $3) and (($4::text is null and $5::uuid is null) or exists (select 1 from journal_lines pf where pf.entry_id = e.id and ($4::text is null or pf.party_type = $4) and ($5::uuid is null or pf.party_id = $5)))",
    )
    .bind(organization_id).bind(query.start_date).bind(query.end_date).bind(&query.party_type).bind(query.party_id)
    .fetch_one(pool).await.map_err(database)?;
    let items = items
        .into_iter()
        .map(|mut row| {
            row.period_debit.rescale(MONEY_SCALE);
            row.period_credit.rescale(MONEY_SCALE);
            row.period_net.rescale(MONEY_SCALE);
            row.closing_balance.rescale(MONEY_SCALE);
            row
        })
        .collect();
    let sub_ledgers = sub_ledgers
        .into_iter()
        .map(|mut row| {
            row.period_debit.rescale(MONEY_SCALE);
            row.period_credit.rescale(MONEY_SCALE);
            row.period_net.rescale(MONEY_SCALE);
            row.closing_balance.rescale(MONEY_SCALE);
            row
        })
        .collect();
    let mut total_debit = total_debit;
    let mut total_credit = total_credit;
    total_debit.rescale(MONEY_SCALE);
    total_credit.rescale(MONEY_SCALE);
    Ok(TrialBalance {
        items,
        sub_ledgers,
        total_debit,
        total_credit,
    })
}
