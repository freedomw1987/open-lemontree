//! 離線 License 簽發工具；私鑰只由環境變數讀取，不寫 log。

use chrono::{Duration, Utc};
use lt_enterprise::ee::{issue_license, LicenseKeypair, LicensePayload};

fn argument(name: &str, default: &str) -> String {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2)
        .find(|pair| pair[0] == name)
        .map(|pair| pair[1].clone())
        .unwrap_or_else(|| default.to_string())
}

fn main() {
    let private_key = match std::env::var("LT_EE_LICENSE_PRIVATE_KEY") {
        Ok(value) if !value.trim().is_empty() => value,
        _ => {
            eprintln!("必須由 LT_EE_LICENSE_PRIVATE_KEY 提供 base64／hex Ed25519 私鑰");
            std::process::exit(78);
        }
    };
    let keys = match LicenseKeypair::from_private_key(&private_key) {
        Ok(keys) => keys,
        Err(error) => {
            eprintln!("私鑰格式錯誤：{error}");
            std::process::exit(78);
        }
    };
    let days = argument("--days", "365").parse::<i64>().unwrap_or(-1);
    if !(1..=3650).contains(&days) {
        eprintln!("--days 必須為 1..=3650");
        std::process::exit(78);
    }
    let now = Utc::now();
    let payload = LicensePayload {
        version: 1,
        tier: "EE".into(),
        features: argument(
            "--features",
            "offline_license,audit_log,ops_diagnostics,sso,official_plugins",
        )
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(String::from)
        .collect(),
        organization: argument("--organization", "Open LemonTree Customer"),
        issued_at: now,
        expires_at: now + Duration::days(days),
        license_id: argument("--license-id", &format!("LIC-{}", uuid::Uuid::new_v4())),
    };
    match issue_license(&keys, &payload) {
        Ok(license) => {
            let output = serde_json::json!({
                "license": license,
                "public_key": keys.public_key_base64(),
                "payload": payload,
                "usage": "將 license 設為 LT_EE_LICENSE、public_key 設為 LT_EE_LICENSE_PUBLIC_KEY；無須連外網。"
            });
            println!("{}", serde_json::to_string_pretty(&output).unwrap());
        }
        Err(error) => {
            eprintln!("簽發失敗：{error}");
            std::process::exit(1);
        }
    }
}
