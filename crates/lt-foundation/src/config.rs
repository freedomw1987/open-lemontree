//! 環境設定驗證（**fail-fast**）。
//!
//! 契約來源：`docs/ac/M00-US-001.md` AC-4 —— 必要環境變數缺失或格式錯誤時，
//! 服務必須於**啟動階段**即清楚輸出缺少的設定項目名稱，並以**非零退出碼**中止，
//! 絕不進入半啟動狀態。
//!
//! 設計要點：
//! - 驗證邏輯為**純函式**（輸入 `BTreeMap`，不讀 process env），因此可完整單元測試。
//! - 一次收集**全部**問題（非只報第一個），讓運維一次修完。
//! - 錯誤訊息一律以「**環境變數名稱**」為主詞，方便 grep。

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::str::FromStr;

/// 設定驗證失敗時的退出碼（`EX_CONFIG`，`sysexits.h`）。
///
/// 與一般 panic（101）區隔，方便 Docker／systemd／k8s 以退出碼判斷「設定錯」而非「程式 bug」。
pub const EXIT_CONFIG_ERROR: i32 = 78;

/// 必要環境變數清單（缺任何一項即拒絕啟動）。
pub const REQUIRED_KEYS: [&str; 2] = ["DATABASE_URL", "LT_JWT_SECRET"];

/// JWT secret 最短長度（HMAC-SHA256 建議 ≥ 256 bit）。
pub const MIN_JWT_SECRET_LEN: usize = 32;

/// 預設綁定位址（容器內部固定 8080；對外 host port 由 `docker-compose.yml` 決定）。
pub const DEFAULT_BIND_ADDR: &str = "0.0.0.0:8080";

/// 預設 JWT 有效期（秒）：24 小時。
pub const DEFAULT_JWT_TTL_SECONDS: i64 = 86_400;

/// 預設資料庫連線重試次數（容忍 compose 內 postgres 尚未 ready）。
pub const DEFAULT_DB_CONNECT_ATTEMPTS: u32 = 30;

/// 明顯的佔位密鑰（沿用即等於未設定）。
const PLACEHOLDER_SECRETS: [&str; 4] = [
    "change-me",
    "changeme",
    "please-change-me",
    "replace-with-a-random-32-byte-secret",
];

/// 驗證通過後的啟動設定。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppConfig {
    /// Runtime PostgreSQL 連線字串（建議非 superuser、非 owner）。
    pub database_url: String,
    /// Migration owner 連線；未設定時向後兼容 fallback 到 database_url。
    pub migrate_database_url: String,
    /// JWT 簽名密鑰（不落日誌）。
    pub jwt_secret: String,
    /// API 綁定位址。
    pub bind_addr: String,
    /// JWT 有效期（秒）。
    pub jwt_ttl_seconds: i64,
    /// 啟動時資料庫連線重試次數。
    pub db_connect_attempts: u32,
}

impl AppConfig {
    /// 綁定位址解析為 [`SocketAddr`]（啟動時才解析，錯誤已於驗證期攔截）。
    pub fn socket_addr(&self) -> SocketAddr {
        SocketAddr::from_str(&self.bind_addr).expect("已於驗證期確認格式")
    }
}

/// 單一設定問題（**必帶環境變數名稱**）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// 必要變數未設定。
    Missing {
        /// 環境變數名稱。
        key: String,
    },
    /// 變數存在但格式／值不合法。
    Invalid {
        /// 環境變數名稱。
        key: String,
        /// 人類可讀原因（含修正建議）。
        reason: String,
    },
}

impl ConfigError {
    /// 出問題的環境變數名稱（供日誌與運維 grep）。
    pub fn key(&self) -> &str {
        match self {
            Self::Missing { key } | Self::Invalid { key, .. } => key,
        }
    }

    /// 人類可讀說明（含修正建議）。
    pub fn reason(&self) -> String {
        match self {
            Self::Missing { key } => {
                format!("缺少必要環境變數 {key}；請於 .env 設定（可參考 .env.example）後重新啟動")
            }
            Self::Invalid { key, reason } => format!("環境變數 {key} 格式錯誤：{reason}"),
        }
    }
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.reason())
    }
}

/// 由 process 環境變數讀取並驗證（啟動入口用）。
pub fn from_env() -> Result<AppConfig, Vec<ConfigError>> {
    let map: BTreeMap<String, String> = std::env::vars().collect();
    validate(&map)
}

/// 驗證設定（純函式；`env` 為完整環境變數快照）。
///
/// 回傳 `Err` 時**包含所有**問題，且每個問題都帶有環境變數名稱。
pub fn validate(env: &BTreeMap<String, String>) -> Result<AppConfig, Vec<ConfigError>> {
    let mut errors = Vec::new();

    let database_url = required(env, "DATABASE_URL", &mut errors);
    if let Some(url) = database_url.as_deref() {
        if !(url.starts_with("postgres://") || url.starts_with("postgresql://")) {
            errors.push(ConfigError::Invalid {
                key: String::from("DATABASE_URL"),
                reason: String::from(
                    "必須以 postgres:// 或 postgresql:// 開頭（例：postgres://lemon:lemon@postgres:5432/lemon）",
                ),
            });
        }
    }

    let migrate_override = optional(env, "LT_MIGRATE_DATABASE_URL");
    if let Some(url) = migrate_override.as_deref() {
        if !(url.starts_with("postgres://") || url.starts_with("postgresql://")) {
            errors.push(ConfigError::Invalid {
                key: String::from("LT_MIGRATE_DATABASE_URL"),
                reason: String::from(
                    "必須以 postgres:// 或 postgresql:// 開頭；未設定時會沿用 DATABASE_URL",
                ),
            });
        }
    }

    let migrate_database_url = migrate_override.or_else(|| database_url.clone());

    let jwt_secret = required(env, "LT_JWT_SECRET", &mut errors);
    if let Some(secret) = jwt_secret.as_deref() {
        if secret.chars().count() < MIN_JWT_SECRET_LEN {
            errors.push(ConfigError::Invalid {
                key: String::from("LT_JWT_SECRET"),
                reason: format!(
                    "長度必須 ≥ {MIN_JWT_SECRET_LEN} 字元（目前 {}）；可用 `openssl rand -hex 32` 產生",
                    secret.chars().count()
                ),
            });
        } else if PLACEHOLDER_SECRETS.contains(&secret) {
            errors.push(ConfigError::Invalid {
                key: String::from("LT_JWT_SECRET"),
                reason: String::from(
                    "不可沿用 .env.example 的佔位值；請用 `openssl rand -hex 32` 產生",
                ),
            });
        }
    }

    let bind_addr =
        optional(env, "LT_BIND_ADDR").unwrap_or_else(|| String::from(DEFAULT_BIND_ADDR));
    if SocketAddr::from_str(&bind_addr).is_err() {
        errors.push(ConfigError::Invalid {
            key: String::from("LT_BIND_ADDR"),
            reason: format!("必須為 host:port（例：{DEFAULT_BIND_ADDR}），目前為 {bind_addr}"),
        });
    }

    let jwt_ttl_seconds = match optional(env, "LT_JWT_TTL_SECONDS") {
        None => DEFAULT_JWT_TTL_SECONDS,
        Some(raw) => match raw.parse::<i64>() {
            Ok(ttl) if ttl > 0 => ttl,
            _ => {
                errors.push(ConfigError::Invalid {
                    key: String::from("LT_JWT_TTL_SECONDS"),
                    reason: format!("必須為正整數秒數（目前為 {raw}）"),
                });
                DEFAULT_JWT_TTL_SECONDS
            }
        },
    };

    let db_connect_attempts = match optional(env, "LT_DB_CONNECT_ATTEMPTS") {
        None => DEFAULT_DB_CONNECT_ATTEMPTS,
        Some(raw) => match raw.parse::<u32>() {
            Ok(attempts) if attempts >= 1 => attempts,
            _ => {
                errors.push(ConfigError::Invalid {
                    key: String::from("LT_DB_CONNECT_ATTEMPTS"),
                    reason: format!("必須為 ≥ 1 的整數（目前為 {raw}）"),
                });
                DEFAULT_DB_CONNECT_ATTEMPTS
            }
        },
    };

    if !errors.is_empty() {
        return Err(errors);
    }

    Ok(AppConfig {
        database_url: database_url.clone().expect("已確認存在"),
        migrate_database_url: migrate_database_url.expect("已確認存在或已 fallback"),
        jwt_secret: jwt_secret.expect("已確認存在"),
        bind_addr,
        jwt_ttl_seconds,
        db_connect_attempts,
    })
}

/// 讀取必要變數；未設定或空白即記錄一筆 [`ConfigError::Missing`]。
fn required(
    env: &BTreeMap<String, String>,
    key: &str,
    errors: &mut Vec<ConfigError>,
) -> Option<String> {
    match optional(env, key) {
        Some(value) => Some(value),
        None => {
            errors.push(ConfigError::Missing {
                key: String::from(key),
            });
            None
        }
    }
}

/// 讀取選填變數（trim 後為空字串視同未設定）。
fn optional(env: &BTreeMap<String, String>, key: &str) -> Option<String> {
    env.get(key)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}
