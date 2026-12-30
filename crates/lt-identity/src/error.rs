//! M02 領域錯誤；API 層負責映射統一錯誤信封。

#[derive(Debug, thiserror::Error)]
pub enum IdentityError {
    #[error("帳號或認證憑證不正確")]
    Unauthorized,
    #[error("權限或門店／倉庫 Scope 不足")]
    Forbidden,
    #[error("不可授出 caller 未持有的權限碼：{0}")]
    PermissionEscalation(String),
    #[error("系統角色只能由 Super Admin 指派")]
    SystemRoleAssignment,
    #[error("找不到指定資料")]
    NotFound,
    #[error("資料衝突或使用中，無法完成操作：{0}")]
    Conflict(String),
    #[error("請求驗證失敗：{0}")]
    Validation(String),
    #[error("Token 無效或已過期")]
    Token(String),
    #[error("資料庫錯誤：{0}")]
    Database(#[from] sqlx::Error),
    #[error("認證處理失敗：{0}")]
    Authentication(String),
}

impl IdentityError {
    pub fn database(error: sqlx::Error) -> Self {
        if let sqlx::Error::Database(db) = &error {
            if db.constraint().is_some() {
                return Self::Conflict("代碼、Email 或名稱已存在，或資料仍被引用".into());
            }
        }
        Self::Database(error)
    }
}
