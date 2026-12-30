//! CE／EE 能力旗標。

/// 企業版（EE）能力。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EnterpriseFeature {
    /// 外部 SSO Auth Provider（M02）
    SsoProvider,
    /// Append-only Audit Log（M08）
    AuditLog,
    /// Ed25519 離線 License 驗證（M08）
    OfflineLicense,
    /// 官方行業插件（M08／M07；M07 尚未接入）
    OfficialPlugins,
    /// 去敏化運維診斷與備份指引。
    OpsDiagnostics,
}

impl EnterpriseFeature {
    /// License payload `features[]` 的穩定字串。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SsoProvider => "sso",
            Self::AuditLog => "audit_log",
            Self::OfflineLicense => "offline_license",
            Self::OfficialPlugins => "official_plugins",
            Self::OpsDiagnostics => "ops_diagnostics",
        }
    }

    pub const ALL: [Self; 5] = [
        Self::SsoProvider,
        Self::AuditLog,
        Self::OfflineLicense,
        Self::OfficialPlugins,
        Self::OpsDiagnostics,
    ];
}
