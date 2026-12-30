#![cfg(feature = "ee")]

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use chrono::{Duration, Utc};
use lt_enterprise::ee::{
    evaluate_payload_at, issue_license, verify_license, LicenseKeypair, LicensePayload,
    LicenseState,
};

fn payload(expires_at: chrono::DateTime<Utc>) -> LicensePayload {
    LicensePayload {
        version: 1,
        tier: "EE".into(),
        features: vec!["audit_log".into(), "ops_diagnostics".into()],
        organization: "Offline Retail Ltd.".into(),
        issued_at: Utc::now() - Duration::days(30),
        expires_at,
        license_id: "LIC-OFFLINE-001".into(),
    }
}

#[test]
fn m08_license_issue_verify_tamper_and_grace_boundaries() {
    // Given a real vendor keypair and a license signed by the issuer implementation.
    let keys = LicenseKeypair::generate();
    let expires = Utc::now() + Duration::days(1);
    let signed = issue_license(&keys, &payload(expires)).unwrap();

    // When the signed license is verified entirely offline, then it is active.
    let verified = verify_license(&keys.public_key_base64(), &signed, 14).unwrap();
    assert_eq!(verified.state, LicenseState::Active);
    assert!(verified
        .features
        .iter()
        .any(|feature| feature == "audit_log"));

    // One second before expiry is active; one second after it is still in grace;
    // after the grace period only CE remains available.
    let before = evaluate_payload_at(&payload(expires), expires - Duration::seconds(1), 14);
    let grace = evaluate_payload_at(&payload(expires), expires + Duration::seconds(1), 14);
    let expired = evaluate_payload_at(&payload(expires), expires + Duration::days(15), 14);
    assert_eq!(before.state, LicenseState::Active);
    assert_eq!(grace.state, LicenseState::GracePeriod);
    assert!(grace.renewal_required);
    assert_eq!(expired.state, LicenseState::Expired);
    assert!(!expired
        .features
        .iter()
        .any(|feature| feature == "audit_log"));

    // Any payload tampering fails closed instead of preserving the old signature.
    let envelope: serde_json::Value =
        serde_json::from_slice(&BASE64.decode(&signed).unwrap()).unwrap();
    let payload_bytes = BASE64
        .decode(envelope["payload"].as_str().unwrap())
        .unwrap();
    let mut tampered_payload: serde_json::Value = serde_json::from_slice(&payload_bytes).unwrap();
    tampered_payload["organization"] = serde_json::json!("Forged Org");
    let forged = serde_json::json!({
        "payload": BASE64.encode(serde_json::to_vec(&tampered_payload).unwrap()),
        "signature": envelope["signature"],
    });
    let forged = BASE64.encode(serde_json::to_vec(&forged).unwrap());
    let error = verify_license(&keys.public_key_base64(), &forged, 14).unwrap_err();
    assert!(error.to_string().contains("signature"));
    eprintln!(
        "M08_TAMPER=ERROR:{error}; EXPIRED_STATE={:?}",
        expired.state
    );
}

#[test]
fn m08_issuer_binary_emits_a_real_license_accepted_by_the_offline_verifier() {
    // Given the actual lt-license-issue binary (not a hard-coded verified state).
    let keys = LicenseKeypair::generate();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_lt-license-issue"))
        .env("LT_EE_LICENSE_PRIVATE_KEY", keys.private_key_base64())
        .args(["--organization", "Binary Signed Org", "--days", "30"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let issued: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();

    // When its emitted key and license are used, then signature verification succeeds.
    let status = verify_license(
        issued["public_key"].as_str().unwrap(),
        issued["license"].as_str().unwrap(),
        14,
    )
    .unwrap();
    assert_eq!(status.organization.as_deref(), Some("Binary Signed Org"));
    assert_eq!(status.state, LicenseState::Active);
    eprintln!("M08_ISSUER_OUTPUT={issued}");
    eprintln!("M08_VERIFY_STATUS={status:?}");
}

#[test]
fn m08_offline_verification_makes_no_network_connection() {
    // Given a local listener standing in for an unreachable license server.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    std::env::set_var(
        "LT_EE_LICENSE_SERVER",
        format!("http://{}", listener.local_addr().unwrap()),
    );
    let keys = LicenseKeypair::generate();
    let signed = issue_license(&keys, &payload(Utc::now() + Duration::days(1))).unwrap();

    // When verification succeeds, then no peer ever connected to that listener.
    let status = verify_license(&keys.public_key_base64(), &signed, 14).unwrap();
    assert_eq!(status.state, LicenseState::Active);
    assert!(
        listener.accept().is_err(),
        "offline verification attempted a network connection"
    );
    std::env::remove_var("LT_EE_LICENSE_SERVER");
    eprintln!("M08_OFFLINE_NETWORK_CONNECTIONS=0");
}
