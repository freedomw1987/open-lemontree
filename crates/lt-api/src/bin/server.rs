//! Open LemonTree API 啟動二進位（M01-foundation／M00-US-001）。
//!
//! 啟動順序（**fail-fast**）：
//! 1. 初始化結構化日誌
//! 2. 驗證環境變數 —— 缺項／格式錯誤即**具名**輸出並以退出碼 78（`EX_CONFIG`）中止（AC-4）
//! 3. 連線 PostgreSQL（含短暫重試，容忍 compose 啟動競態）並**自動套用 migration**（DoD）
//! 4. 綁定並服務 HTTP（含 SIGTERM／SIGINT 優雅關閉）
//!
//! 退出碼：`78` 設定錯誤（`EX_CONFIG`）、`1` 其他啟動失敗（資料庫不可達／埠佔用）。

use std::net::SocketAddr;
use std::process::exit;
use std::time::Duration;

use lt_api::AppState;
use lt_foundation::config::EXIT_CONFIG_ERROR;

/// 資料庫連線重試間隔。
const DB_CONNECT_DELAY: Duration = Duration::from_secs(2);
/// 其他啟動失敗的退出碼。
const EXIT_STARTUP_ERROR: i32 = 1;

#[tokio::main]
async fn main() {
    let _ = lt_core::logging::init();

    let config = match lt_foundation::config::from_env() {
        Ok(config) => config,
        Err(errors) => abort_on_config_error(&errors),
    };

    let migration_pool = match connect_with_retry(
        &config.migrate_database_url,
        config.db_connect_attempts,
        true,
    )
    .await
    {
        Ok(pool) => pool,
        Err(err) => {
            tracing::error!(error = %err, "資料庫連線／migration 失敗，啟動中止");
            eprintln!("啟動中止：{err}");
            exit(EXIT_STARTUP_ERROR);
        }
    };

    if let Err(error) = lt_identity::migrate(&migration_pool).await {
        tracing::error!(%error, "identity migration 失敗，啟動中止");
        eprintln!("啟動中止：identity migration 失敗：{error}");
        exit(EXIT_STARTUP_ERROR);
    }

    if let Err(error) = lt_catalog::migrate(&migration_pool).await {
        tracing::error!(%error, "catalog migration 失敗，啟動中止");
        eprintln!("啟動中止：catalog migration 失敗：{error}");
        exit(EXIT_STARTUP_ERROR);
    }

    if let Err(error) = lt_inventory::migrate(&migration_pool).await {
        tracing::error!(%error, "inventory migration 失敗，啟動中止");
        eprintln!("啟動中止：inventory migration 失敗：{error}");
        exit(EXIT_STARTUP_ERROR);
    }

    if let Err(error) = lt_accounting::migrate(&migration_pool).await {
        tracing::error!(%error, "accounting migration 失敗，啟動中止");
        eprintln!("啟動中止：accounting migration 失敗：{error}");
        exit(EXIT_STARTUP_ERROR);
    }

    if let Err(error) = lt_pos::migrate(&migration_pool).await {
        tracing::error!(%error, "pos migration 失敗，啟動中止");
        eprintln!("啟動中止：pos migration 失敗：{error}");
        exit(EXIT_STARTUP_ERROR);
    }

    if let Err(error) = lt_purchasing::migrate(&migration_pool).await {
        tracing::error!(%error, "purchasing migration 失敗，啟動中止");
        eprintln!("啟動中止：purchasing migration 失敗：{error}");
        exit(EXIT_STARTUP_ERROR);
    }

    if let Err(error) = lt_plugins::migrate(&migration_pool).await {
        tracing::error!(%error, "plugins migration 失敗，啟動中止");
        eprintln!("啟動中止：plugins migration 失敗：{error}");
        exit(EXIT_STARTUP_ERROR);
    }

    if let Err(error) = lt_enterprise::migrate(&migration_pool).await {
        tracing::error!(%error, "enterprise migration 失敗，啟動中止");
        eprintln!("啟動中止：enterprise migration 失敗：{error}");
        exit(EXIT_STARTUP_ERROR);
    }
    if let Ok(secret) = std::env::var("LT_AUDIT_HMAC_SECRET") {
        if let Err(error) = lt_enterprise::configure_audit_secret(&migration_pool, &secret).await {
            tracing::error!(%error, "audit attestation secret 設定失敗，啟動中止");
            eprintln!("啟動中止：audit attestation secret 設定失敗");
            exit(EXIT_STARTUP_ERROR);
        }
    }

    let pool =
        match connect_with_retry(&config.database_url, config.db_connect_attempts, false).await {
            Ok(pool) => pool,
            Err(err) => {
                tracing::error!(error = %err, "runtime 資料庫連線失敗，啟動中止");
                eprintln!("啟動中止：runtime 資料庫連線失敗：{err}");
                exit(EXIT_STARTUP_ERROR);
            }
        };

    let state = AppState::new(
        pool.clone(),
        config.jwt_secret.clone(),
        config.jwt_ttl_seconds,
    );
    #[cfg(feature = "ee")]
    let state = {
        let runtime = lt_enterprise::ee::EnterpriseRuntime::from_env(pool);
        state.with_enterprise_services(runtime.license_validator(), runtime.audit_hook())
    };
    let router = lt_api::build_router_with(state);
    // Webhook 必須使用 migration/definer pool；runtime HTTP pool 無權 claim delivery。
    // worker 建立失敗只降級 webhook，不阻斷核心交易；錯誤會具名記錄。
    let dispatcher_worker = lt_api::dispatcher::start_dispatcher_from_env(migration_pool);

    let addr: SocketAddr = config.socket_addr();
    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(listener) => listener,
        Err(err) => {
            tracing::error!(%addr, error = %err, "綁定失敗，啟動中止");
            eprintln!("啟動中止：無法綁定 {addr}：{err}");
            exit(EXIT_STARTUP_ERROR);
        }
    };

    tracing::info!(
        %addr,
        jwt_ttl_seconds = config.jwt_ttl_seconds,
        "Open LemonTree API 已就緒（/health）"
    );

    let serve_result = axum::serve(
        listener,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await;

    if let Some(worker) = dispatcher_worker {
        worker.shutdown().await;
    }

    if let Err(err) = serve_result {
        tracing::error!(error = %err, "HTTP 服務異常結束");
        exit(EXIT_STARTUP_ERROR);
    }
}

/// 環境設定驗證失敗：逐項具名輸出後以退出碼 78 中止（AC-4）。
fn abort_on_config_error(errors: &[lt_foundation::config::ConfigError]) -> ! {
    for error in errors {
        tracing::error!(env_var = error.key(), "{}", error.reason());
        eprintln!("  ✗ {}", error.reason());
    }
    let summary = format!(
        "啟動中止：環境設定驗證失敗，共 {} 項（退出碼 {EXIT_CONFIG_ERROR}）。\
         請對照 .env.example 補齊後重新啟動。",
        errors.len()
    );
    tracing::error!("{summary}");
    eprintln!("{summary}");
    exit(EXIT_CONFIG_ERROR);
}

/// 連線資料庫並自動套用 migration（含重試，容忍 compose 內 postgres 尚未 ready）。
async fn connect_with_retry(
    database_url: &str,
    attempts: u32,
    migrate: bool,
) -> Result<sqlx::PgPool, lt_foundation::db::DbError> {
    let mut last_error = None;

    for attempt in 1..=attempts {
        let result = if migrate {
            lt_foundation::db::connect_and_migrate(database_url).await
        } else {
            lt_foundation::db::connect(database_url).await
        };
        match result {
            Ok(pool) => {
                tracing::info!(attempt, migrate, "資料庫連線成功");
                return Ok(pool);
            }
            Err(err) => {
                tracing::warn!(attempt, max = attempts, error = %err, "資料庫尚未就緒，重試中");
                last_error = Some(err);
                if attempt < attempts {
                    tokio::time::sleep(DB_CONNECT_DELAY).await;
                }
            }
        }
    }

    Err(last_error.expect("至少嘗試過一次"))
}

/// 等待 SIGTERM／SIGINT（`docker compose restart`／`stop` 會送 SIGTERM）。
async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(err) => {
                tracing::warn!(error = %err, "無法註冊 SIGTERM handler");
                std::future::pending::<()>().await;
            }
        }
    };

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }

    tracing::info!("收到關閉訊號，優雅關閉中");
}
