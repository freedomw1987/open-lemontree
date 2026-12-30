//! 只在 Cargo `ee` feature 下編譯的企業實作。

mod audit;
mod license;
mod runtime;

pub use crate::license::LicenseState;
pub use audit::{audit_attestation, EeAuditHook};
pub use license::{
    evaluate_payload_at, issue_license, verify_license, Clock, EeLicenseValidator, LicenseError,
    LicenseKeypair, LicensePayload, ManualClock, SystemClock,
};
pub use runtime::EnterpriseRuntime;
