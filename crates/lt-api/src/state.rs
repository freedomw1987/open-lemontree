//! API 共享狀態（資料庫連線池 ＋ JWT 設定）。

use std::sync::Arc;

use lt_enterprise::audit::{AsyncAuditHook, CeAsyncAuditHook};
use lt_enterprise::license::{CeLicenseValidator, LicenseValidator};
use lt_identity::auth::{AuthProvider, LocalAuthProvider};
use sqlx::PgPool;

/// 無資料庫狀態下使用的佔位密鑰（僅供不觸及認證的單元測試組裝 Router）。
const STATELESS_SECRET: &str = "stateless-test-only-secret-0123456789";

/// Axum handlers 共用的應用狀態。
#[derive(Clone)]
pub struct AppState {
    /// PostgreSQL 連線池；`None` 代表未設定資料庫（僅測試組裝用）。
    pub db: Option<PgPool>,
    /// JWT 簽名密鑰（來自 `LT_JWT_SECRET`）。
    pub jwt_secret: String,
    /// JWT 有效期（秒）。
    pub jwt_ttl_seconds: i64,
    /// CE 本機帳密或 EE 外掛 SSO Provider。
    pub auth_provider: Arc<dyn AuthProvider>,
    /// M08 可即時替換 License 的驗證器。
    pub license_validator: Arc<dyn LicenseValidator>,
    /// M08 敏感操作的非同步 Audit Log 掛點；CE 為真 No-op。
    pub audit_log: Arc<dyn AsyncAuditHook>,
}

impl AppState {
    /// 由啟動設定建立（生產路徑）。
    pub fn new(db: PgPool, jwt_secret: String, jwt_ttl_seconds: i64) -> Self {
        Self {
            db: Some(db),
            jwt_secret,
            jwt_ttl_seconds,
            auth_provider: Arc::new(LocalAuthProvider),
            license_validator: Arc::new(CeLicenseValidator),
            audit_log: Arc::new(CeAsyncAuditHook),
        }
    }

    /// 無資料庫狀態（供 TECH-401 骨架探針與純路由測試使用）。
    pub fn stateless() -> Self {
        Self {
            db: None,
            jwt_secret: String::from(STATELESS_SECRET),
            jwt_ttl_seconds: 3_600,
            auth_provider: Arc::new(LocalAuthProvider),
            license_validator: Arc::new(CeLicenseValidator),
            audit_log: Arc::new(CeAsyncAuditHook),
        }
    }

    /// 替換認證 Provider；核心路由與 RBAC 檢查保持不變。
    pub fn with_auth_provider(mut self, provider: Arc<dyn AuthProvider>) -> Self {
        self.auth_provider = provider;
        self
    }

    /// 一次組裝同一個即時 License 狀態所驅動的 EE validator 與 Audit Hook。
    pub fn with_enterprise_services(
        mut self,
        validator: Arc<dyn LicenseValidator>,
        audit_log: Arc<dyn AsyncAuditHook>,
    ) -> Self {
        self.license_validator = validator;
        self.audit_log = audit_log;
        self
    }
}

impl std::fmt::Debug for AppState {
    /// 手寫實作：**永不輸出 `jwt_secret`**（去敏）。
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppState")
            .field("db", &self.db.is_some())
            .field("jwt_secret", &"<redacted>")
            .field("jwt_ttl_seconds", &self.jwt_ttl_seconds)
            .field("auth_provider", &self.auth_provider.name())
            .field("license_validator", &"configured")
            .field("audit_log", &"configured")
            .finish()
    }
}
