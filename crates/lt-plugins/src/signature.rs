//! HMAC-SHA256 Webhook 簽名與時間戳防重放。

use hmac::{Hmac, Mac};
use sha2::Sha256;

/// 回傳 `sha256=<lowercase hex>` 標頭值；輸入必須係實際送出的 raw body。
pub fn signature_header(secret: &str, timestamp: &str, raw_body: &str) -> String {
    format!(
        "sha256={}",
        lt_events::signature::sign_webhook(secret, timestamp, raw_body)
    )
}

/// 同時驗證 ISO epoch 秒時間窗、標頭格式及 HMAC；HMAC 比較由 MAC crate constant-time 完成。
pub fn verify_webhook(
    secret: &str,
    timestamp: &str,
    raw_body: &str,
    presented: &str,
    now_unix: i64,
    window_seconds: i64,
) -> Result<(), &'static str> {
    if !(1..=3_600).contains(&window_seconds) {
        return Err("invalid replay window");
    }
    let timestamp_unix = timestamp.parse::<i64>().map_err(|_| "invalid timestamp")?;
    if timestamp_unix.abs_diff(now_unix) > window_seconds as u64 {
        return Err("timestamp outside replay window");
    }
    let Some(hex_signature) = presented.strip_prefix("sha256=") else {
        return Err("signature must use sha256 prefix");
    };
    if hex_signature.len() != 64 || !hex_signature.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("invalid signature encoding");
    }
    let signature = hex::decode(hex_signature).map_err(|_| "invalid signature encoding")?;
    let mut mac =
        Hmac::<Sha256>::new_from_slice(secret.as_bytes()).map_err(|_| "invalid HMAC key")?;
    mac.update(timestamp.as_bytes());
    mac.update(b".");
    mac.update(raw_body.as_bytes());
    mac.verify_slice(&signature)
        .map_err(|_| "signature mismatch")
}
