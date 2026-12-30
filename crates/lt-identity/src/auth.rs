//! AuthProvider 抽象、CE 本機帳密、外部 Stub、Access／Refresh Token 與即時 RBAC context。

use std::collections::HashSet;

use async_trait::async_trait;
use chrono::{Duration, Utc};
use lt_foundation::auth::{AuthenticatedUser, Claims};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::error::IdentityError;
use crate::repository;

pub const REFRESH_TTL_SECONDS: i64 = 30 * 24 * 3_600;

/// Provider 共用的認證輸入；外部 Provider 可把 password 視為 assertion。
#[derive(Debug, Clone)]
pub struct AuthCredentials {
    pub email: String,
    pub password: String,
}

/// Provider 驗證後只回傳本機用戶映射，角色與 Scope 一律由本機資料庫決定。
#[derive(Debug, Clone)]
pub struct AuthenticatedIdentity {
    pub user_id: Uuid,
    pub provider_subject: String,
}

/// EE SSO（OIDC／LDAP）掛載點；核心登入路由只依賴此 Trait。
#[async_trait]
pub trait AuthProvider: Send + Sync {
    fn name(&self) -> &str;
    async fn authenticate(
        &self,
        pool: &PgPool,
        credentials: &AuthCredentials,
    ) -> Result<AuthenticatedIdentity, IdentityError>;
}

/// CE 預設本機帳密 Provider。
#[derive(Debug, Default)]
pub struct LocalAuthProvider;

#[async_trait]
impl AuthProvider for LocalAuthProvider {
    fn name(&self) -> &str {
        "local"
    }

    async fn authenticate(
        &self,
        pool: &PgPool,
        credentials: &AuthCredentials,
    ) -> Result<AuthenticatedIdentity, IdentityError> {
        let email = credentials.email.trim().to_lowercase();
        let row: Option<(Uuid, String)> = sqlx::query_as(
            "select id, password_hash from users where lower(email) = $1 and is_active",
        )
        .bind(email)
        .fetch_optional(pool)
        .await?;
        let Some((user_id, hash)) = row else {
            return Err(IdentityError::Unauthorized);
        };
        if !lt_foundation::auth::verify_password(&credentials.password, &hash) {
            return Err(IdentityError::Unauthorized);
        }
        Ok(AuthenticatedIdentity {
            user_id,
            provider_subject: credentials.email.clone(),
        })
    }
}

/// 測試／EE 整合用外部 Provider Stub，模擬 OIDC 已驗證 assertion 並映射本機用戶。
#[derive(Debug)]
pub struct ExternalAuthProviderStub {
    user_id: Uuid,
}

impl ExternalAuthProviderStub {
    pub fn new(user_id: Uuid) -> Self {
        Self { user_id }
    }
}

#[async_trait]
impl AuthProvider for ExternalAuthProviderStub {
    fn name(&self) -> &str {
        "oidc-stub"
    }

    async fn authenticate(
        &self,
        _pool: &PgPool,
        credentials: &AuthCredentials,
    ) -> Result<AuthenticatedIdentity, IdentityError> {
        Ok(AuthenticatedIdentity {
            user_id: self.user_id,
            provider_subject: credentials.email.clone(),
        })
    }
}

/// Access Token 與一次性的 Refresh Token。
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct TokenPair {
    pub token: String,
    pub token_type: String,
    pub expires_in: i64,
    pub refresh_token: String,
    pub refresh_expires_in: i64,
    pub user: AuthenticatedUser,
}

/// 以指定 Provider 登入；核心路由不需知道 CE／EE Provider 類型。
pub async fn login(
    pool: &PgPool,
    provider: &dyn AuthProvider,
    secret: &str,
    ttl_seconds: i64,
    credentials: &AuthCredentials,
) -> Result<TokenPair, IdentityError> {
    let mut tx = pool.begin().await?;
    let pair = login_in_tx(pool, &mut tx, provider, secret, ttl_seconds, credentials).await?;
    tx.commit().await?;
    Ok(pair)
}

pub async fn login_in_tx(
    pool: &PgPool,
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    provider: &dyn AuthProvider,
    secret: &str,
    ttl_seconds: i64,
    credentials: &AuthCredentials,
) -> Result<TokenPair, IdentityError> {
    repository::ensure_baseline(pool).await?;
    let identity = provider.authenticate(pool, credentials).await?;
    let user = repository::authenticated_user(&mut **tx, identity.user_id).await?;
    let token = lt_foundation::auth::issue_token(secret, ttl_seconds, &user)
        .map_err(|error| IdentityError::Token(error.to_string()))?;
    let refresh_token = create_refresh_token(&mut **tx, user.id).await?;
    tracing::info!(user_id = %user.id, provider = provider.name(), subject = %identity.provider_subject, "身分驗證成功");
    Ok(TokenPair {
        token,
        token_type: "Bearer".into(),
        expires_in: ttl_seconds,
        refresh_token,
        refresh_expires_in: REFRESH_TTL_SECONDS,
        user,
    })
}

/// Refresh Token 輪換：舊 Token 立即撤銷，重放一律 401。
pub async fn refresh(
    pool: &PgPool,
    secret: &str,
    ttl_seconds: i64,
    presented: &str,
) -> Result<TokenPair, IdentityError> {
    let mut tx = pool.begin().await?;
    let pair = refresh_in_tx(&mut tx, secret, ttl_seconds, presented).await?;
    tx.commit().await?;
    Ok(pair)
}

pub async fn refresh_in_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    secret: &str,
    ttl_seconds: i64,
    presented: &str,
) -> Result<TokenPair, IdentityError> {
    let hash = token_hash(presented);
    let row: Option<(Uuid, Uuid)> = sqlx::query_as(
        "update refresh_tokens set revoked_at = now() \
         where token_hash = $1 and revoked_at is null and expires_at > now() \
         returning id, user_id",
    )
    .bind(hash)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((_, user_id)) = row else {
        return Err(IdentityError::Unauthorized);
    };
    let user = repository::authenticated_user(&mut **tx, user_id).await?;
    let token = lt_foundation::auth::issue_token(secret, ttl_seconds, &user)
        .map_err(|error| IdentityError::Token(error.to_string()))?;
    let refresh_token = create_refresh_token(&mut **tx, user.id).await?;
    Ok(TokenPair {
        token,
        token_type: "Bearer".into(),
        expires_in: ttl_seconds,
        refresh_token,
        refresh_expires_in: REFRESH_TTL_SECONDS,
        user,
    })
}

async fn create_refresh_token(
    executor: impl sqlx::PgExecutor<'_>,
    user_id: Uuid,
) -> Result<String, IdentityError> {
    let token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    sqlx::query(
        "insert into refresh_tokens (id, user_id, token_hash, expires_at) values ($1, $2, $3, $4)",
    )
    .bind(Uuid::new_v4())
    .bind(user_id)
    .bind(token_hash(&token))
    .bind(Utc::now() + Duration::seconds(REFRESH_TTL_SECONDS))
    .execute(executor)
    .await?;
    Ok(token)
}

fn token_hash(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

/// 每個請求由 DB 重讀的權限與 Scope，角色修改後同一 Token 立即生效。
#[derive(Debug, Clone)]
pub struct AuthContext {
    pub user: AuthenticatedUser,
    pub permissions: HashSet<String>,
    pub store_ids: Vec<Uuid>,
    pub warehouse_ids: Vec<Uuid>,
    pub is_super_admin: bool,
}

impl AuthContext {
    pub fn can(&self, permission: &str) -> bool {
        self.is_super_admin || self.permissions.contains(permission)
    }

    /// `None` 代表 Super Admin 可見全部；`Some` 為 DB 查詢必須套用的白名單。
    pub fn allowed_store_ids(&self) -> Option<&[Uuid]> {
        (!self.is_super_admin).then_some(self.store_ids.as_slice())
    }

    /// `None` 代表 Super Admin 可見全部；`Some` 為 DB 查詢必須套用的白名單。
    pub fn allowed_warehouse_ids(&self) -> Option<&[Uuid]> {
        (!self.is_super_admin).then_some(self.warehouse_ids.as_slice())
    }

    pub fn allows_store(&self, id: Uuid) -> bool {
        match self.allowed_store_ids() {
            None => true,
            Some(ids) => ids.contains(&id),
        }
    }

    pub fn allows_warehouse(&self, id: Uuid) -> bool {
        match self.allowed_warehouse_ids() {
            None => true,
            Some(ids) => ids.contains(&id),
        }
    }

    /// 產品端點在解析出目標 ID 後必須呼叫；不依賴 client scope 標頭。
    pub fn ensure_store_in_scope(&self, id: Uuid) -> Result<(), IdentityError> {
        self.allows_store(id)
            .then_some(())
            .ok_or(IdentityError::Forbidden)
    }

    /// 產品端點在解析出目標 ID 後必須呼叫；不依賴 client scope 標頭。
    pub fn ensure_warehouse_in_scope(&self, id: Uuid) -> Result<(), IdentityError> {
        self.allows_warehouse(id)
            .then_some(())
            .ok_or(IdentityError::Forbidden)
    }
}

/// 驗證 Bearer JWT 並載入即時本機角色權限與門店／倉庫 Scope。
pub async fn context_from_claims(
    pool: &PgPool,
    claims: &Claims,
) -> Result<AuthContext, IdentityError> {
    let user_id = Uuid::parse_str(&claims.sub).map_err(|_| IdentityError::Unauthorized)?;
    repository::auth_context(pool, user_id).await
}

/// Refresh 請求 schema。
#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct RefreshRequest {
    pub refresh_token: String,
}
