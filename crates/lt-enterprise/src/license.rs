//! 離線 License 驗證抽象；CE fallback 永遠優雅降級。

use crate::features::EnterpriseFeature;
use lt_core::{ApiError, ErrorCode};
use serde::{Deserialize, Serialize};

/// 授權層級。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum LicenseTier {
    /// 社群版（Apache-2.0 核心）。
    Ce,
    /// 企業版。
    Ee,
}

/// 目前 License 生命週期；無效簽名與過期均不影響 CE。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LicenseState {
    Unlicensed,
    Invalid,
    Active,
    GracePeriod,
    Expired,
}

/// 授權狀態（去敏；絕不包含私鑰或完整 License）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicenseStatus {
    pub tier: LicenseTier,
    pub expires_at: Option<String>,
    pub state: LicenseState,
    pub license_id: Option<String>,
    pub organization: Option<String>,
    pub grace_period_ends_at: Option<String>,
    pub renewal_required: bool,
    pub features: Vec<String>,
}

impl LicenseStatus {
    pub fn ce(state: LicenseState) -> Self {
        Self {
            tier: LicenseTier::Ce,
            expires_at: None,
            state,
            license_id: None,
            organization: None,
            grace_period_ends_at: None,
            renewal_required: false,
            features: Vec::new(),
        }
    }
}

/// License 驗證邊界。
pub trait LicenseValidator: Send + Sync {
    fn tier(&self) -> LicenseTier;
    fn status(&self) -> LicenseStatus;
    fn is_feature_enabled(&self, feature: EnterpriseFeature) -> bool;
    fn require(&self, feature: EnterpriseFeature) -> Result<(), ApiError>;

    /// 即時匯入 License；CE 預設拒絕，EE 實作以 Ed25519 驗證後原子替換狀態。
    fn install(&self, _encoded_license: &str) -> Result<LicenseStatus, ApiError> {
        Err(ApiError::new(
            ErrorCode::EeLicenseRequired,
            "CE build 不包含 EE License 實作；核心功能不受影響。",
        ))
    }
}

/// CE 預設實作：無 EE 能力，但 CE 核心照常運作。
pub struct CeLicenseValidator;

impl LicenseValidator for CeLicenseValidator {
    fn tier(&self) -> LicenseTier {
        LicenseTier::Ce
    }

    fn status(&self) -> LicenseStatus {
        LicenseStatus::ce(LicenseState::Unlicensed)
    }

    fn is_feature_enabled(&self, _feature: EnterpriseFeature) -> bool {
        false
    }

    fn require(&self, feature: EnterpriseFeature) -> Result<(), ApiError> {
        Err(ApiError::new(
            ErrorCode::EeLicenseRequired,
            format!("企業功能 {feature:?} 需要有效 EE 授權；CE 核心不受影響。"),
        ))
    }
}
