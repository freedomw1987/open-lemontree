//! Webhook HMAC-SHA256 簽名。
//!
//! 契約（`docs/system-design.md` §5）：
//! `X-LT-Signature = HMAC-SHA256(secret, timestamp + "." + raw_body)`，
//! 另附 `X-LT-Timestamp`。

use hmac::{Hmac, Mac};
use sha2::Sha256;

/// 時間戳標頭名稱。
pub const HEADER_TIMESTAMP: &str = "X-LT-Timestamp";
/// 簽名標頭名稱。
pub const HEADER_SIGNATURE: &str = "X-LT-Signature";

/// 計算 Webhook 簽名（回傳小寫 hex）。
///
/// 訊息為 `"{timestamp}.{raw_body}"`；`secret` 為每個插件訂閱的共用密鑰。
/// 驗證端須以**原始 body bytes** 重算（不可先反序列化再序列化）。
pub fn sign_webhook(secret: &str, timestamp: &str, raw_body: &str) -> String {
    let mut mac =
        Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC-SHA256 接受任意長度金鑰");
    mac.update(timestamp.as_bytes());
    mac.update(b".");
    mac.update(raw_body.as_bytes());
    hex::encode(mac.finalize().into_bytes())
}
