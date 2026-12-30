//! 認證基座：Argon2id 密碼雜湊與 JWT 簽發／驗證。
//!
//! **範圍**：只做 `M00-US-001` AC-2 所需嘅「首位超級管理員登入」。
//! 完整 RBAC 權限矩陣、門店／倉庫 Scope 與外部 SSO 抽象介面屬 `M00-US-002`（M02-identity）。
//!
//! 安全基線：
//! - 密碼一律以 **Argon2id** 雜湊儲存（每筆獨立 salt），明文永不落庫、永不寫日誌。
//! - JWT 採 HS256，密鑰來自 `LT_JWT_SECRET`（啟動期已驗證長度 ≥ 32）。
//! - 登入失敗一律回同一個 [`AuthError::InvalidCredentials`]，不洩漏帳號是否存在。

use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use utoipa::ToSchema;
use uuid::Uuid;

/// 系統保護角色：超級管理員（完整角色矩陣於 M02-identity 落地）。
pub const SUPER_ADMIN_ROLE: &str = "Super Admin";

/// 已認證使用者（最小集合，供登入回應與 `Authorization: Bearer` 解析）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct AuthenticatedUser {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub role: String,
    pub organization_id: Uuid,
}

/// JWT claims（`sub` = 使用者 ID）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String,
    pub email: String,
    pub name: String,
    pub role: String,
    pub org: String,
    pub iat: i64,
    pub exp: i64,
}

/// 認證相關錯誤。
#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    /// 帳號或密碼不正確（**不區分**兩者，防帳號列舉）。
    #[error("帳號或密碼不正確")]
    InvalidCredentials,
    /// 密碼雜湊失敗。
    #[error("密碼雜湊失敗：{0}")]
    Hash(String),
    /// Token 無效或已過期。
    #[error("Token 無效或已過期：{0}")]
    Token(String),
    /// 資料庫錯誤。
    #[error("資料庫錯誤：{0}")]
    Database(#[from] sqlx::Error),
}

/// 以 Argon2id 雜湊密碼（自動產生獨立 salt）。
pub fn hash_password(plain: &str) -> Result<String, AuthError> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(plain.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|err| AuthError::Hash(err.to_string()))
}

/// 驗證密碼是否匹配雜湊值（雜湊格式錯誤一律視為不匹配）。
pub fn verify_password(plain: &str, hash: &str) -> bool {
    match PasswordHash::new(hash) {
        Ok(parsed) => Argon2::default()
            .verify_password(plain.as_bytes(), &parsed)
            .is_ok(),
        Err(_) => false,
    }
}

/// 簽發 JWT（HS256）。
pub fn issue_token(
    secret: &str,
    ttl_seconds: i64,
    user: &AuthenticatedUser,
) -> Result<String, AuthError> {
    let issued_at = chrono::Utc::now();
    let claims = Claims {
        sub: user.id.to_string(),
        email: user.email.clone(),
        name: user.name.clone(),
        role: user.role.clone(),
        org: user.organization_id.to_string(),
        iat: issued_at.timestamp(),
        exp: (issued_at + chrono::Duration::seconds(ttl_seconds)).timestamp(),
    };

    encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .map_err(|err| AuthError::Token(err.to_string()))
}

/// 驗證 JWT（含有效期檢查）。
pub fn verify_token(secret: &str, token: &str) -> Result<Claims, AuthError> {
    decode::<Claims>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &Validation::new(Algorithm::HS256),
    )
    .map(|data| data.claims)
    .map_err(|err| AuthError::Token(err.to_string()))
}

/// 首位管理員登入：驗證帳密並簽發 token。
///
/// Email 比對大小寫不敏感；失敗一律回 [`AuthError::InvalidCredentials`]。
pub async fn login(
    pool: &PgPool,
    secret: &str,
    ttl_seconds: i64,
    email: &str,
    password: &str,
) -> Result<(String, AuthenticatedUser), AuthError> {
    let normalized_email = email.trim().to_lowercase();

    let row: Option<(Uuid, Uuid, String, String, String, String)> = sqlx::query_as(
        "select id, organization_id, name, email, role, password_hash \
         from users where lower(email) = $1 and is_active",
    )
    .bind(&normalized_email)
    .fetch_optional(pool)
    .await?;

    let Some((id, organization_id, name, stored_email, role, password_hash)) = row else {
        return Err(AuthError::InvalidCredentials);
    };

    if !verify_password(password, &password_hash) {
        return Err(AuthError::InvalidCredentials);
    }

    let user = AuthenticatedUser {
        id,
        name,
        email: stored_email,
        role,
        organization_id,
    };
    let token = issue_token(secret, ttl_seconds, &user)?;

    Ok((token, user))
}
