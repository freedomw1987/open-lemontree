//! 結構化日誌（`tracing`）。
//!
//! 生產環境預設輸出 JSON（方便 CloudWatch／Loki 蒐集），本機開發可用人類可讀格式。
//! 由環境變數 `LT_LOG_FORMAT` 控制：`json`（預設）／`pretty`；
//! 過濾級別由 `RUST_LOG` 控制（未設定時預設 `info`）。

use tracing_subscriber::EnvFilter;

/// 日誌輸出格式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    /// 結構化 JSON（生產預設）。
    Json,
    /// 人類可讀（本機開發）。
    Pretty,
}

impl LogFormat {
    /// 解析 `LT_LOG_FORMAT` 的值（大小寫不敏感；未知值回退人類可讀）。
    pub fn parse(raw: Option<&str>) -> Self {
        match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
            Some("json") => Self::Json,
            _ => Self::Pretty,
        }
    }

    /// 由環境變數 `LT_LOG_FORMAT` 決定格式。
    pub fn from_env() -> Self {
        Self::parse(std::env::var("LT_LOG_FORMAT").ok().as_deref())
    }
}

/// 日誌初始化失敗。
#[derive(Debug, thiserror::Error)]
pub enum InitError {
    /// 全域 subscriber 已安裝過。
    #[error("tracing subscriber 已經初始化過：{0}")]
    AlreadyInitialized(String),
}

/// 安裝全域結構化日誌 subscriber。
///
/// 於 API／Worker 啟動時呼叫一次。格式取 [`LogFormat::from_env`]，
/// 過濾級別取 `RUST_LOG`（未設定時 `info`）。
pub fn init() -> Result<(), InitError> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));

    let result = match LogFormat::from_env() {
        LogFormat::Json => tracing_subscriber::fmt()
            .json()
            .with_env_filter(filter)
            .try_init(),
        LogFormat::Pretty => tracing_subscriber::fmt().with_env_filter(filter).try_init(),
    };

    result.map_err(|err| InitError::AlreadyInitialized(err.to_string()))
}
