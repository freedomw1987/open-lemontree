//! 純 Ed25519 離線簽發與驗證；本模組沒有任何網絡 client 或外網呼叫。

use std::sync::{Arc, RwLock};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use chrono::{DateTime, Duration, Utc};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use lt_core::{ApiError, ErrorCode};
use serde::{Deserialize, Serialize};

use crate::features::EnterpriseFeature;
use crate::license::{LicenseState, LicenseStatus, LicenseTier, LicenseValidator};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LicensePayload {
    pub version: u32,
    pub tier: String,
    pub features: Vec<String>,
    pub organization: String,
    pub issued_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub license_id: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct SignedLicense {
    payload: String,
    signature: String,
}

#[derive(Debug, thiserror::Error)]
pub enum LicenseError {
    #[error("license encoding is invalid")]
    Encoding,
    #[error("license payload is invalid")]
    Payload,
    #[error("license public key is invalid")]
    PublicKey,
    #[error("license private key is invalid")]
    PrivateKey,
    #[error("license signature verification failed")]
    Signature,
}

pub struct LicenseKeypair {
    signing: SigningKey,
}

impl LicenseKeypair {
    pub fn generate() -> Self {
        Self {
            signing: SigningKey::generate(&mut rand_core::OsRng),
        }
    }

    pub fn from_private_key(encoded: &str) -> Result<Self, LicenseError> {
        let bytes = decode_key(encoded).ok_or(LicenseError::PrivateKey)?;
        let bytes: [u8; 32] = bytes.try_into().map_err(|_| LicenseError::PrivateKey)?;
        Ok(Self {
            signing: SigningKey::from_bytes(&bytes),
        })
    }

    pub fn private_key_base64(&self) -> String {
        BASE64.encode(self.signing.to_bytes())
    }

    pub fn public_key_base64(&self) -> String {
        BASE64.encode(self.signing.verifying_key().to_bytes())
    }
}

fn decode_key(encoded: &str) -> Option<Vec<u8>> {
    BASE64
        .decode(encoded.trim())
        .ok()
        .or_else(|| hex::decode(encoded.trim()).ok())
}

/// 簽署原始 payload bytes；輸出本身為 base64(JSON envelope)，可離線保存。
pub fn issue_license(
    keys: &LicenseKeypair,
    payload: &LicensePayload,
) -> Result<String, LicenseError> {
    let payload_bytes = serde_json::to_vec(payload).map_err(|_| LicenseError::Payload)?;
    let signature = keys.signing.sign(&payload_bytes);
    let envelope = SignedLicense {
        payload: BASE64.encode(payload_bytes),
        signature: BASE64.encode(signature.to_bytes()),
    };
    Ok(BASE64.encode(serde_json::to_vec(&envelope).map_err(|_| LicenseError::Encoding)?))
}

/// 以指定時間評估有效、寬限與過期；只用純函數，方便邊界測試。
pub fn evaluate_payload_at(
    payload: &LicensePayload,
    now: DateTime<Utc>,
    grace_days: i64,
) -> LicenseStatus {
    let grace_days = grace_days.clamp(0, 3650);
    let grace_end = payload.expires_at + Duration::days(grace_days);
    let state = if now < payload.expires_at {
        LicenseState::Active
    } else if now <= grace_end {
        LicenseState::GracePeriod
    } else {
        LicenseState::Expired
    };
    let enabled = matches!(state, LicenseState::Active | LicenseState::GracePeriod);
    LicenseStatus {
        tier: if enabled {
            LicenseTier::Ee
        } else {
            LicenseTier::Ce
        },
        expires_at: Some(payload.expires_at.to_rfc3339()),
        state,
        license_id: Some(payload.license_id.clone()),
        organization: Some(payload.organization.clone()),
        grace_period_ends_at: Some(grace_end.to_rfc3339()),
        renewal_required: now >= payload.expires_at - Duration::days(30),
        features: if enabled {
            payload.features.clone()
        } else {
            Vec::new()
        },
    }
}

pub fn verify_license(
    public_key: &str,
    encoded_license: &str,
    grace_days: i64,
) -> Result<LicenseStatus, LicenseError> {
    let key_bytes = decode_key(public_key).ok_or(LicenseError::PublicKey)?;
    let key_bytes: [u8; 32] = key_bytes.try_into().map_err(|_| LicenseError::PublicKey)?;
    let key = VerifyingKey::from_bytes(&key_bytes).map_err(|_| LicenseError::PublicKey)?;
    let payload = verified_payload(&key, encoded_license)?;
    Ok(evaluate_payload_at(&payload, Utc::now(), grace_days))
}

fn verified_payload(
    key: &VerifyingKey,
    encoded_license: &str,
) -> Result<LicensePayload, LicenseError> {
    let envelope_bytes = BASE64
        .decode(encoded_license.trim())
        .map_err(|_| LicenseError::Encoding)?;
    let envelope: SignedLicense =
        serde_json::from_slice(&envelope_bytes).map_err(|_| LicenseError::Encoding)?;
    let payload_bytes = BASE64
        .decode(envelope.payload)
        .map_err(|_| LicenseError::Encoding)?;
    let signature_bytes = BASE64
        .decode(envelope.signature)
        .map_err(|_| LicenseError::Encoding)?;
    let signature_bytes: [u8; 64] = signature_bytes
        .try_into()
        .map_err(|_| LicenseError::Encoding)?;
    let signature = Signature::from_bytes(&signature_bytes);
    key.verify(&payload_bytes, &signature)
        .map_err(|_| LicenseError::Signature)?;
    let payload: LicensePayload =
        serde_json::from_slice(&payload_bytes).map_err(|_| LicenseError::Payload)?;
    if payload.version != 1
        || !payload.tier.eq_ignore_ascii_case("EE")
        || payload.organization.trim().is_empty()
        || payload.license_id.trim().is_empty()
        || payload.issued_at > payload.expires_at
    {
        return Err(LicenseError::Payload);
    }
    Ok(payload)
}

/// 可注入時鐘；每次狀態查詢都重評，無需背景定時器，亦無過期窗口。
pub trait Clock: Send + Sync {
    fn now(&self) -> DateTime<Utc>;
}

#[derive(Debug)]
pub struct SystemClock;
impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

#[derive(Debug)]
pub struct ManualClock {
    now: RwLock<DateTime<Utc>>,
}

impl ManualClock {
    pub fn new(now: DateTime<Utc>) -> Arc<Self> {
        Arc::new(Self {
            now: RwLock::new(now),
        })
    }

    pub fn set(&self, now: DateTime<Utc>) {
        *self.now.write().unwrap_or_else(|e| e.into_inner()) = now;
    }
}

impl Clock for ManualClock {
    fn now(&self) -> DateTime<Utc> {
        *self.now.read().unwrap_or_else(|e| e.into_inner())
    }
}

/// 保留已驗證 payload，並在 status/tier/require/is_feature_enabled 每次按當前時間重評。
pub struct EeLicenseValidator {
    public_key: String,
    grace_days: i64,
    current: RwLock<LicenseStatus>,
    payload: RwLock<Option<LicensePayload>>,
    clock: Arc<dyn Clock>,
}

impl EeLicenseValidator {
    pub fn new(public_key: impl Into<String>, grace_days: i64) -> Self {
        Self::with_clock(public_key, grace_days, Arc::new(SystemClock))
    }

    pub fn with_clock(
        public_key: impl Into<String>,
        grace_days: i64,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            public_key: public_key.into(),
            grace_days: grace_days.clamp(0, 3650),
            current: RwLock::new(LicenseStatus::ce(LicenseState::Unlicensed)),
            payload: RwLock::new(None),
            clock,
        }
    }

    pub fn mark_invalid(&self) {
        *self.payload.write().unwrap_or_else(|e| e.into_inner()) = None;
        *self.current.write().unwrap_or_else(|e| e.into_inner()) =
            LicenseStatus::ce(LicenseState::Invalid);
    }

    fn snapshot(&self) -> LicenseStatus {
        let payload = self
            .payload
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let Some(payload) = payload else {
            return self
                .current
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
        };
        let status = evaluate_payload_at(&payload, self.clock.now(), self.grace_days);
        *self.current.write().unwrap_or_else(|e| e.into_inner()) = status.clone();
        status
    }

    fn decode_public_key(&self) -> Result<VerifyingKey, LicenseError> {
        let bytes = decode_key(&self.public_key).ok_or(LicenseError::PublicKey)?;
        let bytes: [u8; 32] = bytes.try_into().map_err(|_| LicenseError::PublicKey)?;
        VerifyingKey::from_bytes(&bytes).map_err(|_| LicenseError::PublicKey)
    }
}

impl LicenseValidator for EeLicenseValidator {
    fn tier(&self) -> LicenseTier {
        self.snapshot().tier
    }

    fn status(&self) -> LicenseStatus {
        self.snapshot()
    }

    fn is_feature_enabled(&self, feature: EnterpriseFeature) -> bool {
        let status = self.snapshot();
        matches!(
            status.state,
            LicenseState::Active | LicenseState::GracePeriod
        ) && status.features.iter().any(|item| item == feature.as_str())
    }

    fn require(&self, feature: EnterpriseFeature) -> Result<(), ApiError> {
        if self.is_feature_enabled(feature) {
            return Ok(());
        }
        Err(ApiError::new(
            ErrorCode::EeLicenseRequired,
            format!(
                "企業功能 {} 需要有效且未過寬限期的 EE 授權；CE 核心不受影響。",
                feature.as_str()
            ),
        ))
    }

    fn install(&self, encoded_license: &str) -> Result<LicenseStatus, ApiError> {
        let result = self
            .decode_public_key()
            .and_then(|key| verified_payload(&key, encoded_license));
        match result {
            Ok(payload) => {
                let status = evaluate_payload_at(&payload, self.clock.now(), self.grace_days);
                *self.payload.write().unwrap_or_else(|e| e.into_inner()) = Some(payload);
                *self.current.write().unwrap_or_else(|e| e.into_inner()) = status.clone();
                Ok(status)
            }
            Err(error) => {
                self.mark_invalid();
                Err(ApiError::new(
                    ErrorCode::ValidationError,
                    format!("License 驗證失敗，已維持 CE 模式：{error}"),
                ))
            }
        }
    }
}
