//! `lt-server` 的 webhook dispatcher 啟動與關閉邊界。
//!
//! 這裡是唯一由出貨 server 與整合測試共用的 startup helper；測試不得再
//! 自行啟動另一套 outbox 消費者來冒充出貨路徑覆蓋。

use std::time::Duration;

use lt_plugins::dispatcher::{spawn_worker_with_shutdown, DispatcherConfig};
use sqlx::PgPool;

const DEFAULT_POLL_INTERVAL_MS: u64 = 1_000;
const DEFAULT_REQUEST_TIMEOUT_MS: u64 = 5_000;
const DEFAULT_BASE_DELAY_SECONDS: u64 = 60;
const DEFAULT_MAX_DELAY_SECONDS: u64 = 3_600;
const DEFAULT_MAX_ATTEMPTS: u64 = 4;

/// 出貨 worker 設定；輪詢與退避均可由環境調整，便於部署及真實 E2E。
#[derive(Debug, Clone)]
pub struct DispatcherSettings {
    pub poll_interval: Duration,
    pub config: DispatcherConfig,
}

impl Default for DispatcherSettings {
    fn default() -> Self {
        Self {
            poll_interval: Duration::from_millis(DEFAULT_POLL_INTERVAL_MS),
            config: DispatcherConfig::default(),
        }
    }
}

impl DispatcherSettings {
    /// 無設定時採用安全預設；單項格式錯誤只令該項回退預設並留下具名日誌。
    pub fn from_env() -> Self {
        let poll_interval = read_u64(
            "LT_PLUGIN_DISPATCH_POLL_INTERVAL_MS",
            DEFAULT_POLL_INTERVAL_MS,
            50,
            60_000,
        );
        let request_timeout = read_u64(
            "LT_PLUGIN_DISPATCH_REQUEST_TIMEOUT_MS",
            DEFAULT_REQUEST_TIMEOUT_MS,
            1,
            60_000,
        );
        let base_delay = read_u64(
            "LT_PLUGIN_DISPATCH_BASE_DELAY_SECONDS",
            DEFAULT_BASE_DELAY_SECONDS,
            1,
            86_400,
        );
        let max_delay = read_u64(
            "LT_PLUGIN_DISPATCH_MAX_DELAY_SECONDS",
            DEFAULT_MAX_DELAY_SECONDS,
            1,
            86_400,
        );
        let max_attempts = read_u64(
            "LT_PLUGIN_DISPATCH_MAX_ATTEMPTS",
            DEFAULT_MAX_ATTEMPTS,
            3,
            20,
        );
        Self {
            poll_interval: Duration::from_millis(poll_interval),
            config: DispatcherConfig {
                request_timeout: Duration::from_millis(request_timeout),
                base_delay: Duration::from_secs(base_delay),
                max_delay: Duration::from_secs(max_delay),
                max_attempts: max_attempts as u32,
                batch_size: 50,
            },
        }
    }
}

/// 可等待關閉的背景 worker。Drop 亦會中止任務，避免忘記關閉時洩漏輪詢。
pub struct DispatcherWorker {
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
    task: Option<tokio::task::JoinHandle<()>>,
}

impl DispatcherWorker {
    pub async fn shutdown(mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
        if let Some(task) = self.task.take() {
            if let Err(error) = task.await {
                tracing::error!(%error, "webhook dispatcher shutdown failed");
            }
        }
    }
}

impl Drop for DispatcherWorker {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

/// 啟動真正 `lt-plugins` outbox worker；server 與出貨路徑測試共用此入口。
pub fn start_dispatcher(
    migration_pool: PgPool,
    settings: DispatcherSettings,
) -> Result<DispatcherWorker, lt_core::ApiError> {
    let poll_interval = settings.poll_interval;
    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel();
    let task =
        spawn_worker_with_shutdown(migration_pool, settings.config, poll_interval, async move {
            let _ = shutdown_rx.await;
        })?;
    tracing::info!(
        poll_interval_ms = poll_interval.as_millis(),
        "webhook dispatcher started with migration pool"
    );
    Ok(DispatcherWorker {
        shutdown: Some(shutdown_tx),
        task: Some(task),
    })
}

/// HTTP 服務不應因非核心 webhook worker 無法建立而拒絕啟動；記錄具名錯誤後
/// 繼續提供核心交易。有效的 DB migration pool 與正常設定下不得走此降級路徑。
pub fn start_dispatcher_from_env(migration_pool: PgPool) -> Option<DispatcherWorker> {
    match start_dispatcher(migration_pool, DispatcherSettings::from_env()) {
        Ok(worker) => Some(worker),
        Err(error) => {
            tracing::error!(
                %error,
                "webhook dispatcher could not start; core API will continue, check LT_PLUGIN_DISPATCH_* settings"
            );
            None
        }
    }
}

fn read_u64(key: &str, default: u64, minimum: u64, maximum: u64) -> u64 {
    let Ok(raw) = std::env::var(key) else {
        return default;
    };
    match raw.parse::<u64>() {
        Ok(value) if (minimum..=maximum).contains(&value) => value,
        _ => {
            tracing::warn!(
                env_var = key,
                value = raw,
                minimum,
                maximum,
                "invalid dispatcher setting; using default"
            );
            default
        }
    }
}
