//! 首次系統初始化與**防重入鎖定**。
//!
//! 契約來源：`docs/ac/M00-US-001.md` AC-2／AC-3 —— 首次初始化建立
//! **組織 → 首位超級管理員 → 首間門店 → 預設倉庫**，完成後初始化端點**永久鎖定**
//! （重呼叫回 HTTP 403／409）；容器重啟資料完整保留且不會重複初始化。
//!
//! ## 鎖定機制（原子，併發安全）
//!
//! `instance_state` 為單列資料表；初始化於**單一交易**內先執行
//! `UPDATE instance_state SET initialized_at = now() WHERE id = 1 AND initialized_at IS NULL RETURNING ...`：
//! - 影響 0 列 → 已初始化 → [`SetupError::AlreadyInitialized`]（HTTP 403）
//! - 影響 1 列 → 取得鎖 → 於同一交易建立四項主檔後 commit
//!
//! 併發請求會在第一個交易持有列鎖時阻塞，待其 commit 後重新評估 `WHERE` 子句，
//! 因而必然看到 `initialized_at IS NOT NULL`，達成「恰好一個成功」。

use lt_core::ErrorDetail;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use utoipa::ToSchema;
use uuid::Uuid;

pub use crate::auth::SUPER_ADMIN_ROLE;

/// 基準幣種預設值。
pub const DEFAULT_BASE_CURRENCY: &str = "HKD";
/// 首間門店編號預設值。
pub const DEFAULT_STORE_CODE: &str = "S01";
/// 首個倉庫編號預設值。
pub const DEFAULT_WAREHOUSE_CODE: &str = "WH01";
/// 超級管理員密碼最短長度。
pub const MIN_PASSWORD_LEN: usize = 12;
/// 一般名稱欄位長度上限。
const MAX_NAME_LEN: usize = 200;

/// 初始化請求（Web 初始化精靈提交的內容）。
#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct SetupRequest {
    /// 公司／組織名稱。
    pub company_name: String,
    /// 基準幣種（ISO-4217 三碼；預設 `HKD`）。
    #[serde(default)]
    pub base_currency: Option<String>,
    /// 首位超級管理員姓名。
    pub admin_name: String,
    /// 首位超級管理員登入 Email。
    pub admin_email: String,
    /// 首位超級管理員密碼（≥ 12 字元；只會以 Argon2id 雜湊落庫）。
    pub admin_password: String,
    /// 首間門店名稱。
    pub store_name: String,
    /// 門店編號（預設 `S01`）。
    #[serde(default)]
    pub store_code: Option<String>,
    /// 首個預設倉庫名稱。
    pub warehouse_name: String,
    /// 倉庫編號（預設 `WH01`）。
    #[serde(default)]
    pub warehouse_code: Option<String>,
}

/// 正規化（trim ＋ 套用預設值）後的初始化輸入。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedSetup {
    pub company_name: String,
    pub base_currency: String,
    pub admin_name: String,
    pub admin_email: String,
    pub admin_password: String,
    pub store_name: String,
    pub store_code: String,
    pub warehouse_name: String,
    pub warehouse_code: String,
}

/// 已建立的組織。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Organization {
    pub id: Uuid,
    pub name: String,
    pub base_currency: String,
}

/// 已建立的首間門店。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Store {
    pub id: Uuid,
    pub name: String,
    pub code: String,
}

/// 已建立的首個倉庫。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Warehouse {
    pub id: Uuid,
    pub name: String,
    pub code: String,
    /// 首個倉庫即為預設倉庫。
    pub is_default: bool,
}

/// 已建立的首位超級管理員。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct AdminUser {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub role: String,
}

/// 初始化結果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct SetupResult {
    pub organization: Organization,
    pub admin: AdminUser,
    pub store: Store,
    pub warehouse: Warehouse,
}

/// 初始化狀態（供 Web 精靈判斷要顯示初始化表單抑或登入頁）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct SetupStatus {
    pub initialized: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub organization_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub store_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warehouse_name: Option<String>,
}

/// 初始化失敗原因。
#[derive(Debug, thiserror::Error)]
pub enum SetupError {
    /// 已初始化；端點永久鎖定（HTTP 403）。
    #[error("系統已完成初始化，初始化端點已永久鎖定")]
    AlreadyInitialized,
    /// 請求欄位驗證失敗（HTTP 422，逐欄回報）。
    #[error("初始化請求驗證失敗（{} 個欄位）", .0.len())]
    Validation(Vec<ErrorDetail>),
    /// 資料庫錯誤。
    #[error("資料庫錯誤：{0}")]
    Database(#[from] sqlx::Error),
    /// 密碼雜湊失敗。
    #[error("密碼雜湊失敗：{0}")]
    Hash(String),
    /// 由 API 注入的 CoA seeder 在同一交易失敗。
    #[error("預設會計科目表建立失敗：{0}")]
    Seeding(#[from] lt_core::ApiError),
}

/// 逐欄驗證初始化請求（**純函式**，不觸碰資料庫）。
pub fn validate_request(req: &SetupRequest) -> Result<(), Vec<ErrorDetail>> {
    let mut details = Vec::new();

    check_name(&mut details, "company_name", &req.company_name, "公司名稱");
    check_name(&mut details, "admin_name", &req.admin_name, "管理員姓名");
    check_name(&mut details, "store_name", &req.store_name, "門店名稱");
    check_name(
        &mut details,
        "warehouse_name",
        &req.warehouse_name,
        "倉庫名稱",
    );

    let email = req.admin_email.trim();
    if email.is_empty() {
        details.push(ErrorDetail::new("admin_email", "管理員 Email 不可為空"));
    } else if !is_valid_email(email) {
        details.push(ErrorDetail::new(
            "admin_email",
            "管理員 Email 格式不正確（例：admin@example.com）",
        ));
    }

    let password_len = req.admin_password.chars().count();
    if req.admin_password.is_empty() {
        details.push(ErrorDetail::new("admin_password", "管理員密碼不可為空"));
    } else if password_len < MIN_PASSWORD_LEN {
        details.push(ErrorDetail::new(
            "admin_password",
            format!("管理員密碼長度必須 ≥ {MIN_PASSWORD_LEN} 字元（目前 {password_len}）"),
        ));
    }

    if let Some(currency) = req.base_currency.as_deref().map(str::trim) {
        if !currency.is_empty() && !is_currency_code(currency) {
            details.push(ErrorDetail::new(
                "base_currency",
                "基準幣種必須為 3 個大寫英文字母（ISO-4217，例：HKD）",
            ));
        }
    }

    if details.is_empty() {
        Ok(())
    } else {
        Err(details)
    }
}

/// 驗證並正規化（trim、補預設值）。
pub fn normalize(req: SetupRequest) -> Result<NormalizedSetup, Vec<ErrorDetail>> {
    validate_request(&req)?;

    let currency = req
        .base_currency
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_ascii_uppercase)
        .unwrap_or_else(|| String::from(DEFAULT_BASE_CURRENCY));

    let code = |value: Option<&str>, fallback: &str| {
        value
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_ascii_uppercase)
            .unwrap_or_else(|| String::from(fallback))
    };

    Ok(NormalizedSetup {
        company_name: req.company_name.trim().to_string(),
        base_currency: currency,
        admin_name: req.admin_name.trim().to_string(),
        admin_email: req.admin_email.trim().to_lowercase(),
        admin_password: req.admin_password,
        store_name: req.store_name.trim().to_string(),
        store_code: code(req.store_code.as_deref(), DEFAULT_STORE_CODE),
        warehouse_name: req.warehouse_name.trim().to_string(),
        warehouse_code: code(req.warehouse_code.as_deref(), DEFAULT_WAREHOUSE_CODE),
    })
}

/// 系統是否已完成初始化。
pub async fn is_initialized(pool: &PgPool) -> Result<bool, sqlx::Error> {
    let initialized_at: Option<chrono::DateTime<chrono::Utc>> =
        sqlx::query_scalar("select initialized_at from instance_state where id = 1")
            .fetch_optional(pool)
            .await?
            .flatten();
    Ok(initialized_at.is_some())
}

/// 讀取初始化狀態（含組織／門店／倉庫名稱，供 Web 精靈顯示）。
pub async fn status(pool: &PgPool) -> Result<SetupStatus, sqlx::Error> {
    let row: Option<(chrono::DateTime<chrono::Utc>, String, String, String)> = sqlx::query_as(
        "select i.initialized_at, o.name, s.name, w.name \
         from instance_state i \
         left join organizations o on true \
         left join stores s on s.organization_id = o.id \
         left join warehouses w on w.store_id = s.id \
         where i.id = 1 and i.initialized_at is not null",
    )
    .fetch_optional(pool)
    .await?;

    Ok(match row {
        Some((_, organization_name, store_name, warehouse_name)) => SetupStatus {
            initialized: true,
            organization_name: Some(organization_name),
            store_name: Some(store_name),
            warehouse_name: Some(warehouse_name),
        },
        None => SetupStatus {
            initialized: false,
            organization_name: None,
            store_name: None,
            warehouse_name: None,
        },
    })
}

/// 執行首次初始化（**單一交易**：鎖定 ＋ 建立四項主檔，要麼全成功、要麼全回滾）。
pub async fn run(pool: &PgPool, req: SetupRequest) -> Result<SetupResult, SetupError> {
    run_with_seeder(pool, req, &lt_core::setup::NoopCoaSeeder).await
}

/// 正式 API 由組裝層注入 M05 seeder；M01 本身不需知道任何業務 crate。
pub async fn run_with_seeder(
    pool: &PgPool,
    req: SetupRequest,
    seeder: &dyn lt_core::setup::CoaSeeder,
) -> Result<SetupResult, SetupError> {
    let tx = pool.begin().await?;
    let (tx, result) = run_with_seeder_in_tx(tx, req, seeder).await?;
    tx.commit().await?;
    Ok(result)
}

/// 呼叫方持有交易，令初始化業務與 Audit 可共用同一 commit。
pub async fn run_with_seeder_in_tx<'a>(
    mut tx: sqlx::Transaction<'a, sqlx::Postgres>,
    req: SetupRequest,
    seeder: &dyn lt_core::setup::CoaSeeder,
) -> Result<(sqlx::Transaction<'a, sqlx::Postgres>, SetupResult), SetupError> {
    let input = normalize(req).map_err(SetupError::Validation)?;
    let password_hash = crate::auth::hash_password(&input.admin_password)
        .map_err(|err| SetupError::Hash(err.to_string()))?;

    // 1. 原子鎖定：只有未初始化時才取得鎖（併發安全，見模組說明）
    let locked: Option<chrono::DateTime<chrono::Utc>> = sqlx::query_scalar(
        "update instance_state set initialized_at = now() \
         where id = 1 and initialized_at is null \
         returning initialized_at",
    )
    .fetch_optional(&mut *tx)
    .await?;

    if locked.is_none() {
        tx.rollback().await?;
        return Err(SetupError::AlreadyInitialized);
    }

    // 2. 組織
    let organization = Organization {
        id: Uuid::new_v4(),
        name: input.company_name,
        base_currency: input.base_currency,
    };
    sqlx::query("insert into organizations (id, name, base_currency) values ($1, $2, $3)")
        .bind(organization.id)
        .bind(&organization.name)
        .bind(&organization.base_currency)
        .execute(&mut *tx)
        .await?;

    // 3. 首位超級管理員
    let admin = AdminUser {
        id: Uuid::new_v4(),
        name: input.admin_name,
        email: input.admin_email,
        role: String::from(SUPER_ADMIN_ROLE),
    };
    sqlx::query(
        "insert into users (id, organization_id, name, email, role, password_hash, is_super_admin) \
         values ($1, $2, $3, $4, $5, $6, true)",
    )
    .bind(admin.id)
    .bind(organization.id)
    .bind(&admin.name)
    .bind(&admin.email)
    .bind(&admin.role)
    .bind(&password_hash)
    .execute(&mut *tx)
    .await?;

    // 4. 首間門店
    let store = Store {
        id: Uuid::new_v4(),
        name: input.store_name,
        code: input.store_code,
    };
    sqlx::query("insert into stores (id, organization_id, name, code) values ($1, $2, $3, $4)")
        .bind(store.id)
        .bind(organization.id)
        .bind(&store.name)
        .bind(&store.code)
        .execute(&mut *tx)
        .await?;

    // 5. 首個預設倉庫
    let warehouse = Warehouse {
        id: Uuid::new_v4(),
        name: input.warehouse_name,
        code: input.warehouse_code,
        is_default: true,
    };
    sqlx::query(
        "insert into warehouses (id, store_id, name, code, is_default) values ($1, $2, $3, $4, true)",
    )
    .bind(warehouse.id)
    .bind(store.id)
    .bind(&warehouse.name)
    .bind(&warehouse.code)
    .execute(&mut *tx)
    .await?;

    // 6. M05 預設 CoA 與組織主檔同一交易；全新安裝初始化即有開箱即用科目表。
    seeder.seed_default_coa(&mut tx, organization.id).await?;

    Ok((
        tx,
        SetupResult {
            organization,
            admin,
            store,
            warehouse,
        },
    ))
}

/// 檢查名稱欄位（非空、不超長）。
fn check_name(details: &mut Vec<ErrorDetail>, field: &str, value: &str, label: &str) {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        details.push(ErrorDetail::new(field, format!("{label}不可為空")));
    } else if trimmed.chars().count() > MAX_NAME_LEN {
        details.push(ErrorDetail::new(
            field,
            format!("{label}不可超過 {MAX_NAME_LEN} 字元"),
        ));
    }
}

/// 寬鬆但足夠嘅 email 檢查（單一 `@`、網域含 `.`、無空白）。
fn is_valid_email(email: &str) -> bool {
    if email.chars().any(char::is_whitespace) {
        return false;
    }
    let mut parts = email.split('@');
    let (Some(local), Some(domain), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    !local.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.')
}

/// ISO-4217 三碼大寫英文字母。
fn is_currency_code(currency: &str) -> bool {
    currency.chars().count() == 3 && currency.chars().all(|c| c.is_ascii_uppercase())
}
