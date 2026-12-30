//! M05 領域模型與純函式不變式；金額統一為四位小數的 `Decimal`。

use std::str::FromStr;

use chrono::{DateTime, NaiveDate, Utc};
use lt_core::{ApiError, ErrorCode, ErrorDetail};
use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer, Serialize};
use sha2::{Digest, Sha256};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

pub const MONEY_SCALE: u32 = 4;
fn deserialize_decimal_string<'de, D>(deserializer: D) -> Result<Decimal, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = String::deserialize(deserializer)?;
    Decimal::from_str(&raw).map_err(serde::de::Error::custom)
}

fn deserialize_optional_decimal_string<'de, D>(deserializer: D) -> Result<Option<Decimal>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Option::<String>::deserialize(deserializer)?;
    raw.map(|value| Decimal::from_str(&value).map_err(serde::de::Error::custom))
        .transpose()
}

pub const SOURCE_TYPES: [&str; 8] = [
    "opening",
    "purchase_receipt",
    "purchase_return",
    "pos_sale",
    "pos_return",
    "manual",
    "reversal",
    "plugin",
];

fn validation(field: &str, message: impl Into<String>) -> ApiError {
    let message = message.into();
    ApiError::new(ErrorCode::ValidationError, message.clone())
        .with_detail(ErrorDetail::new(field, message))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum EntrySide {
    Debit,
    Credit,
}

impl EntrySide {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Debit => "debit",
            Self::Credit => "credit",
        }
    }

    pub fn reversed(self) -> Self {
        match self {
            Self::Debit => Self::Credit,
            Self::Credit => Self::Debit,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct PostJournalLine {
    pub account_code: String,
    pub side: EntrySide,
    #[schema(value_type = String)]
    #[serde(deserialize_with = "deserialize_decimal_string")]
    pub amount: Decimal,
    pub party_type: Option<String>,
    pub party_id: Option<Uuid>,
    pub party_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct PostJournalInput {
    pub entry_date: NaiveDate,
    pub memo: String,
    pub source_type: String,
    pub source_id: Option<String>,
    pub base_currency: String,
    pub orig_currency: Option<String>,
    #[schema(value_type = Option<String>)]
    #[serde(default, deserialize_with = "deserialize_optional_decimal_string")]
    pub exchange_rate: Option<Decimal>,
    pub lines: Vec<PostJournalLine>,
}

impl PostJournalInput {
    pub fn into_request(
        self,
        organization_id: Uuid,
        actor_id: Uuid,
        idempotency_key: String,
    ) -> PostJournalRequest {
        PostJournalRequest {
            organization_id,
            actor_id,
            entry_date: self.entry_date,
            memo: self.memo,
            source_type: self.source_type,
            source_id: self.source_id,
            base_currency: self.base_currency,
            orig_currency: self.orig_currency,
            exchange_rate: self.exchange_rate,
            idempotency_key,
            lines: self.lines,
        }
    }
}

/// M06／M09 共享交易介面的完整記帳請求；組織與 actor 由呼叫者可信上下文提供。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PostJournalRequest {
    pub organization_id: Uuid,
    pub actor_id: Uuid,
    pub entry_date: NaiveDate,
    pub memo: String,
    pub source_type: String,
    pub source_id: Option<String>,
    pub base_currency: String,
    pub orig_currency: Option<String>,
    pub exchange_rate: Option<Decimal>,
    pub idempotency_key: String,
    pub lines: Vec<PostJournalLine>,
}

impl PostJournalRequest {
    /// 穩定 payload 指紋，防止同一冪等鍵重用於不同帳務內容。
    pub fn fingerprint(&self) -> Result<String, ApiError> {
        let bytes = serde_json::to_vec(self)
            .map_err(|error| validation("payload", format!("分錄無法序列化：{error}")))?;
        Ok(format!("{:x}", Sha256::digest(bytes)))
    }
}

/// 驗證並統一金額標度；此函式是服務層與 DB 防線前的純業務規則。
pub fn normalize_posting(mut req: PostJournalRequest) -> Result<PostJournalRequest, ApiError> {
    req.idempotency_key = req.idempotency_key.trim().to_string();
    req.base_currency = req.base_currency.trim().to_string();
    req.source_type = req.source_type.trim().to_lowercase();
    if req.idempotency_key.is_empty() || req.idempotency_key.chars().count() > 200 {
        return Err(validation(
            "idempotency_key",
            "Idempotency-Key 必填且不可超過 200 字元",
        ));
    }
    if req.base_currency.chars().count() != 3
        || !req.base_currency.chars().all(|c| c.is_ascii_uppercase())
    {
        return Err(validation(
            "base_currency",
            "基準幣種必須為三個大寫英文字母",
        ));
    }
    if !SOURCE_TYPES.contains(&req.source_type.as_str()) || req.source_type == "reversal" {
        return Err(validation(
            "source_type",
            "來源類型無效；紅沖請使用專用 reversing 介面",
        ));
    }
    if req.memo.chars().count() > 1_000
        || req
            .source_id
            .as_ref()
            .is_some_and(|id| id.chars().count() > 200)
    {
        return Err(validation("memo", "摘要或來源 ID 超過長度上限"));
    }
    if let Some(currency) = &req.orig_currency {
        if currency.chars().count() != 3 || !currency.chars().all(|c| c.is_ascii_uppercase()) {
            return Err(validation(
                "orig_currency",
                "外幣代碼必須為三個大寫英文字母",
            ));
        }
    }
    if req.exchange_rate.is_some_and(|rate| rate <= Decimal::ZERO) {
        return Err(validation("exchange_rate", "匯率必須大於零"));
    }
    if req.lines.len() < 2 || req.lines.len() > 1_000 {
        return Err(validation("lines", "每筆複式分錄必須有 2 至 1000 行明細"));
    }

    let maximum = Decimal::from_str("999999999999999.9999")
        .map_err(|error| ApiError::new(ErrorCode::InternalError, error.to_string()))?;
    let mut debit = Decimal::ZERO;
    let mut credit = Decimal::ZERO;
    for (index, line) in req.lines.iter_mut().enumerate() {
        let field = format!("lines[{index}]");
        line.account_code = line.account_code.trim().to_string();
        if line.account_code.is_empty() || line.account_code.chars().count() > 20 {
            return Err(validation(
                &format!("{field}.account_code"),
                "科目代碼必填且不可超過 20 字元",
            ));
        }
        if line.amount <= Decimal::ZERO {
            return Err(validation(
                &format!("{field}.amount"),
                "金額必須為正數定點十進位",
            ));
        }
        if line.amount.scale() > MONEY_SCALE {
            return Err(validation(
                &format!("{field}.amount"),
                "金額最多四位小數，系統不會靜默捨入",
            ));
        }
        if line.amount > maximum {
            return Err(validation(
                &format!("{field}.amount"),
                "金額超出 NUMERIC(19,4) 安全上限",
            ));
        }
        line.amount.rescale(MONEY_SCALE);
        match line.side {
            EntrySide::Debit => {
                debit = debit
                    .checked_add(line.amount)
                    .ok_or_else(|| validation(&format!("{field}.amount"), "總借方金額溢出"))?;
            }
            EntrySide::Credit => {
                credit = credit
                    .checked_add(line.amount)
                    .ok_or_else(|| validation(&format!("{field}.amount"), "總貸方金額溢出"))?;
            }
        }

        let has_party =
            line.party_type.is_some() || line.party_id.is_some() || line.party_name.is_some();
        if has_party
            && (line.party_type.is_none() || line.party_id.is_none() || line.party_name.is_none())
        {
            return Err(validation(
                &format!("{field}.party"),
                "往來對象類型、UUID 與名稱必須同時提供",
            ));
        }
        if let Some(name) = &mut line.party_name {
            *name = name.trim().to_string();
            if name.is_empty() || name.chars().count() > 200 {
                return Err(validation(
                    &format!("{field}.party_name"),
                    "往來對象名稱不可為空或超過 200 字元",
                ));
            }
        }
        if line
            .party_type
            .as_deref()
            .is_some_and(|kind| !["client", "supplier"].contains(&kind))
        {
            return Err(validation(
                &format!("{field}.party_type"),
                "往來對象類型只允許 client 或 supplier",
            ));
        }
    }
    debit.rescale(MONEY_SCALE);
    credit.rescale(MONEY_SCALE);
    if debit != credit {
        return Err(ApiError::new(
            ErrorCode::AccUnbalancedJournal,
            format!("借貸必須完全相等：總借方 {debit}，總貸方 {credit}"),
        ));
    }
    Ok(req)
}

pub fn signed_delta(side: EntrySide, amount: Decimal) -> Decimal {
    match side {
        EntrySide::Debit => amount,
        EntrySide::Credit => -amount,
    }
}

pub fn reverse_lines(lines: &[PostJournalLine]) -> Vec<PostJournalLine> {
    lines
        .iter()
        .map(|line| PostJournalLine {
            side: line.side.reversed(),
            ..line.clone()
        })
        .collect()
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: i64,
    pub page: i64,
    pub per_page: i64,
    pub total_pages: i64,
}

impl<T> Page<T> {
    pub fn new(items: Vec<T>, total: i64, page: i64, per_page: i64) -> Self {
        Self {
            items,
            total,
            page,
            per_page,
            total_pages: if total == 0 {
                0
            } else {
                (total + per_page - 1) / per_page
            },
        }
    }
}

pub const MAX_PAGE: i64 = 1_000_000;
pub const MAX_PER_PAGE: i64 = 100;

pub fn page_offset(page: i64, per_page: i64) -> Result<(i64, i64, i64), ApiError> {
    if !(1..=MAX_PAGE).contains(&page) || !(1..=MAX_PER_PAGE).contains(&per_page) {
        let message = format!(
            "page 必須為 1..={MAX_PAGE}，per_page 必須為 1..={MAX_PER_PAGE}；不接受 0、負數或超上限"
        );
        return Err(ApiError::new(ErrorCode::InvalidPagination, message.clone())
            .with_detail(ErrorDetail::new("pagination", message)));
    }
    let offset = (page - 1).checked_mul(per_page).ok_or_else(|| {
        ApiError::new(ErrorCode::InvalidPagination, "分頁 offset 溢出，請縮小頁碼")
    })?;
    Ok((page, per_page, offset))
}

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AccountQuery {
    pub account_type: Option<String>,
    pub status: Option<String>,
    #[param(minimum = 1, maximum = 1000000)]
    pub page: Option<i64>,
    #[param(minimum = 1, maximum = 100)]
    pub per_page: Option<i64>,
}

impl AccountQuery {
    pub fn normalized(&self) -> Result<(i64, i64, i64), ApiError> {
        page_offset(self.page.unwrap_or(1), self.per_page.unwrap_or(20))
    }
}

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct JournalQuery {
    pub start_date: Option<NaiveDate>,
    pub end_date: Option<NaiveDate>,
    pub party_type: Option<String>,
    pub party_id: Option<Uuid>,
    #[param(minimum = 1, maximum = 1000000)]
    pub page: Option<i64>,
    #[param(minimum = 1, maximum = 100)]
    pub per_page: Option<i64>,
}

impl JournalQuery {
    pub fn normalized(&self) -> Result<(i64, i64, i64), ApiError> {
        page_offset(self.page.unwrap_or(1), self.per_page.unwrap_or(20))
    }
}

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TrialBalanceQuery {
    /// 區間發生額開始日期（包含）；不影響截至期末餘額。
    pub start_date: Option<NaiveDate>,
    /// 區間發生額結束日期（包含），亦係 closing_balance 的截至日期。
    pub end_date: Option<NaiveDate>,
    /// 按含此 party 類型的完整分錄過濾 items/totals，並過濾 Sub-ledger。
    pub party_type: Option<String>,
    /// 按含此 party UUID 的完整分錄過濾 items/totals，並過濾 Sub-ledger。
    pub party_id: Option<Uuid>,
}

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AccountLedgerQuery {
    pub start_date: Option<NaiveDate>,
    pub end_date: Option<NaiveDate>,
    pub party_type: Option<String>,
    pub party_id: Option<Uuid>,
    #[param(minimum = 1, maximum = 1000000)]
    pub page: Option<i64>,
    #[param(minimum = 1, maximum = 100)]
    pub per_page: Option<i64>,
}

impl AccountLedgerQuery {
    pub fn normalized(&self) -> Result<(i64, i64, i64), ApiError> {
        page_offset(self.page.unwrap_or(1), self.per_page.unwrap_or(20))
    }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, ToSchema)]
pub struct Account {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub code: String,
    pub name: String,
    pub account_type: String,
    pub is_system: bool,
    pub is_active: bool,
    pub parent_id: Option<Uuid>,
    pub requires_party_type: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateAccount {
    pub code: String,
    pub name: String,
    pub account_type: String,
    pub parent_id: Option<Uuid>,
    pub requires_party_type: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpdateAccount {
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct JournalLine {
    pub id: Uuid,
    pub entry_id: Uuid,
    pub line_no: i32,
    pub account_id: Uuid,
    pub account_code: String,
    pub side: String,
    #[schema(value_type = String)]
    pub amount: Decimal,
    pub party_type: Option<String>,
    pub party_id: Option<Uuid>,
    pub party_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct JournalEntry {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub entry_no: String,
    pub entry_date: NaiveDate,
    pub memo: String,
    pub source_type: String,
    pub source_id: Option<String>,
    pub base_currency: String,
    pub orig_currency: Option<String>,
    #[schema(value_type = Option<String>)]
    pub exchange_rate: Option<Decimal>,
    pub idempotency_key: String,
    pub status: String,
    pub reversal_of_entry_id: Option<Uuid>,
    pub posted_at: DateTime<Utc>,
    pub actor_id: Uuid,
    pub lines: Vec<JournalLine>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, ToSchema)]
pub struct AccountLedgerLine {
    pub entry_id: Uuid,
    pub entry_no: String,
    pub entry_date: NaiveDate,
    pub memo: String,
    pub line_no: i32,
    pub side: String,
    #[schema(value_type = String)]
    pub amount: Decimal,
    pub party_type: Option<String>,
    pub party_id: Option<Uuid>,
    pub party_name: Option<String>,
    pub posted_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, ToSchema)]
pub struct TrialBalanceRow {
    pub account_id: Uuid,
    pub code: String,
    pub name: String,
    pub account_type: String,
    #[schema(value_type = String)]
    pub period_debit: Decimal,
    #[schema(value_type = String)]
    pub period_credit: Decimal,
    #[schema(value_type = String)]
    pub period_net: Decimal,
    #[schema(value_type = String)]
    pub closing_balance: Decimal,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, ToSchema)]
pub struct PartyBalanceRow {
    pub account_id: Uuid,
    pub account_code: String,
    pub party_type: String,
    pub party_id: Uuid,
    pub party_name: String,
    #[schema(value_type = String)]
    pub period_debit: Decimal,
    #[schema(value_type = String)]
    pub period_credit: Decimal,
    #[schema(value_type = String)]
    pub period_net: Decimal,
    #[schema(value_type = String)]
    pub closing_balance: Decimal,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct TrialBalance {
    pub items: Vec<TrialBalanceRow>,
    pub sub_ledgers: Vec<PartyBalanceRow>,
    #[schema(value_type = String)]
    pub total_debit: Decimal,
    #[schema(value_type = String)]
    pub total_credit: Decimal,
}
