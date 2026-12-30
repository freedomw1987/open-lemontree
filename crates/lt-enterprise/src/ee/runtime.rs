//! 生產與測試共用的 EE service 組裝；無效 License 永遠只影響狀態，不中止啟動。

use std::sync::Arc;

use sqlx::PgPool;

use crate::audit::AsyncAuditHook;
use crate::ee::{EeAuditHook, EeLicenseValidator};
use crate::license::LicenseValidator;

pub struct EnterpriseRuntime {
    validator: Arc<EeLicenseValidator>,
    audit: Arc<EeAuditHook>,
}

impl EnterpriseRuntime {
    pub fn new(
        pool: PgPool,
        public_key: impl Into<String>,
        initial_license: Option<&str>,
        grace_days: i64,
    ) -> Self {
        Self::with_clock(
            pool,
            public_key,
            initial_license,
            grace_days,
            Arc::new(crate::ee::SystemClock),
        )
    }

    pub fn with_clock(
        pool: PgPool,
        public_key: impl Into<String>,
        initial_license: Option<&str>,
        grace_days: i64,
        clock: Arc<dyn crate::ee::Clock>,
    ) -> Self {
        let validator = Arc::new(EeLicenseValidator::with_clock(
            public_key, grace_days, clock,
        ));
        if let Some(license) = initial_license.filter(|value| !value.trim().is_empty()) {
            if validator.install(license).is_err() {
                // `install` 已 fail-closed 標記 invalid；這裡刻意不回傳啟動錯誤。
                tracing::warn!("EE License 無效，按 CE 模式繼續啟動");
            }
        }
        let audit = Arc::new(EeAuditHook::new(pool, validator.clone()));
        Self { validator, audit }
    }

    /// 從環境或本機檔案載入；不連接任何授權伺服器。
    pub fn from_env(pool: PgPool) -> Self {
        let public_key = std::env::var("LT_EE_LICENSE_PUBLIC_KEY").unwrap_or_default();
        let initial = std::env::var("LT_EE_LICENSE").ok().or_else(|| {
            std::env::var("LT_EE_LICENSE_FILE")
                .ok()
                .and_then(|path| std::fs::read_to_string(path).ok())
        });
        let grace_days = std::env::var("LT_EE_LICENSE_GRACE_DAYS")
            .ok()
            .and_then(|value| value.parse::<i64>().ok())
            .unwrap_or(14);
        Self::new(pool, public_key, initial.as_deref(), grace_days)
    }

    pub fn validator(&self) -> Arc<EeLicenseValidator> {
        self.validator.clone()
    }

    pub fn license_validator(&self) -> Arc<dyn LicenseValidator> {
        self.validator.clone()
    }

    pub fn audit_hook(&self) -> Arc<dyn AsyncAuditHook> {
        self.audit.clone()
    }
}
