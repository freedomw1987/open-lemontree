//! lt-enterprise 探針（Module M01-foundation，EE 擴展介面邊界）。

use lt_core::error::ErrorCode;
use lt_enterprise::audit::{AsyncAuditHook, AuditEvent, CeAsyncAuditHook};
use lt_enterprise::features::EnterpriseFeature;
use lt_enterprise::license::{CeLicenseValidator, LicenseTier, LicenseValidator};

#[test]
fn m01_ee_ce_mode_degrades_gracefully_without_license() {
    let lic = CeLicenseValidator;

    assert_eq!(lic.tier(), LicenseTier::Ce);
    assert_eq!(lic.status().tier, LicenseTier::Ce);
    assert_eq!(lic.status().expires_at, None);

    // 未授權時，EE 能力一律不可用（唔可以錯誤地開放）
    assert!(!lic.is_feature_enabled(EnterpriseFeature::SsoProvider));
    assert!(!lic.is_feature_enabled(EnterpriseFeature::AuditLog));
    assert!(!lic.is_feature_enabled(EnterpriseFeature::OfficialPlugins));

    // 要求 EE 能力時，回 EE_LICENSE_REQUIRED（優雅降級訊號）
    let err = lic.require(EnterpriseFeature::SsoProvider).unwrap_err();
    assert_eq!(err.code(), ErrorCode::EeLicenseRequired);
}

#[tokio::test]
async fn m01_ee_audit_hook_is_noop_in_ce_without_failing_core() {
    let hook = CeAsyncAuditHook;
    assert!(hook
        .record(&AuditEvent::new("user.login", Some("user-1")))
        .await
        .is_ok());
    assert!(hook
        .record(&AuditEvent::new("settings.updated", None))
        .await
        .is_ok());
}

#[tokio::test]
async fn m01_ee_traits_are_object_safe_extension_points() {
    let lic: &dyn LicenseValidator = &CeLicenseValidator;
    assert_eq!(lic.tier(), LicenseTier::Ce);

    let hook: &dyn AsyncAuditHook = &CeAsyncAuditHook;
    assert!(hook
        .record(&AuditEvent::new("settings.updated", None))
        .await
        .is_ok());
}
