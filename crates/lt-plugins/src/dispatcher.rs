//! Transactional Outbox → claimed HMAC HTTP attempt。核心交易從不呼叫此模組的 HTTP 路徑。
//! Secret 只在 DB definer 內使用；Rust worker 讀不到 secret，亦不能自報送達。

use std::time::Duration;

use chrono::{DateTime, SecondsFormat, Utc};
use lt_core::{ApiError, ErrorCode};
use serde_json::Value;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::events::{event_schema, webhook_envelope};
use crate::retry::RetryPolicy;

#[derive(Debug, Clone)]
pub struct DispatcherConfig {
    pub request_timeout: Duration,
    pub base_delay: Duration,
    pub max_delay: Duration,
    pub max_attempts: u32,
    pub batch_size: i64,
}

impl Default for DispatcherConfig {
    fn default() -> Self {
        Self {
            request_timeout: Duration::from_secs(5),
            base_delay: Duration::from_secs(60),
            max_delay: Duration::from_secs(3_600),
            max_attempts: 4,
            batch_size: 50,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct DispatchReport {
    pub enqueued: usize,
    pub delivered: usize,
    pub failed: usize,
    pub dead_letter: usize,
}

#[derive(Clone)]
pub struct Dispatcher {
    pool: PgPool,
    client: reqwest::Client,
    config: DispatcherConfig,
    retry: RetryPolicy,
}

#[derive(Debug, FromRow)]
struct OutboxRow {
    event_id: Uuid,
    event_type: String,
    occurred_at: DateTime<Utc>,
    store_id: Option<Uuid>,
    actor_id: Option<Uuid>,
    payload: Value,
}

#[derive(Debug, FromRow)]
struct DeliveryTask {
    event_type: String,
    raw_body: String,
    attempt_count: i32,
    endpoint_url: String,
    signed_at: DateTime<Utc>,
    signature: String,
    claim_token: Uuid,
}

impl Dispatcher {
    pub fn new(pool: PgPool, config: DispatcherConfig) -> Result<Self, ApiError> {
        let retry = RetryPolicy::new(config.base_delay, config.max_delay, config.max_attempts)
            .map_err(|error| ApiError::new(ErrorCode::InternalError, error))?;
        if config.request_timeout.is_zero()
            || config.request_timeout > Duration::from_secs(60)
            || !(1..=100).contains(&config.batch_size)
        {
            return Err(ApiError::new(
                ErrorCode::InternalError,
                "dispatcher timeout must be 1ms..60s and batch size 1..100",
            ));
        }
        let client = reqwest::Client::builder()
            .timeout(config.request_timeout)
            .connect_timeout(config.request_timeout)
            .build()
            .map_err(|error| ApiError::new(ErrorCode::InternalError, error.to_string()))?;
        Ok(Self {
            pool,
            client,
            config,
            retry,
        })
    }

    pub async fn run_once(&self) -> Result<DispatchReport, ApiError> {
        let mut report = DispatchReport::default();
        self.enqueue_outbox(&mut report).await?;
        self.deliver_due(&mut report).await?;
        Ok(report)
    }

    async fn skip(&self, event_id: Uuid, reason: &str) -> Result<(), ApiError> {
        sqlx::query("select plugin_mark_event_skipped($1,$2)")
            .bind(event_id)
            .bind(reason)
            .execute(&self.pool)
            .await
            .map_err(database)?;
        Ok(())
    }

    async fn enqueue_outbox(&self, report: &mut DispatchReport) -> Result<(), ApiError> {
        let events = sqlx::query_as::<_, OutboxRow>(
            "select event_id,event_type,occurred_at,store_id,actor_id,payload from outbox_events where published_at is null order by sequence limit $1",
        )
        .bind(self.config.batch_size)
        .fetch_all(&self.pool)
        .await
        .map_err(database)?;
        for event in events {
            if event_schema(&event.event_type).is_none() {
                tracing::warn!(event_id=%event.event_id,event_type=%event.event_type,"no v1 schema; recording explicit dispatch skip");
                self.skip(event.event_id, "unsupported_event_type").await?;
                continue;
            }
            let organization_id: Option<Uuid> =
                sqlx::query_scalar("select plugin_event_organization($1)")
                    .bind(event.event_id)
                    .fetch_one(&self.pool)
                    .await
                    .map_err(database)?;
            let Some(organization_id) = organization_id else {
                tracing::warn!(event_id=%event.event_id,event_type=%event.event_type,"organization unresolved; recording explicit dispatch skip");
                self.skip(event.event_id, "organization_unresolved").await?;
                continue;
            };
            let plugins: Vec<Uuid> = sqlx::query_scalar(
                "select id from plugins where is_active and organization_id=$1 and $2=any(subscribed_events) order by id",
            )
            .bind(organization_id)
            .bind(&event.event_type)
            .fetch_all(&self.pool)
            .await
            .map_err(database)?;
            if plugins.is_empty() {
                self.skip(event.event_id, "no_subscribers").await?;
                continue;
            }
            let occurred_at = event
                .occurred_at
                .to_rfc3339_opts(SecondsFormat::Millis, true);
            let mut tx = self.pool.begin().await.map_err(database)?;
            for plugin_id in plugins {
                let envelope = webhook_envelope(
                    event.event_id,
                    &event.event_type,
                    organization_id,
                    &occurred_at,
                    event.store_id,
                    event.actor_id,
                    event.payload.clone(),
                )
                .map_err(|error| ApiError::new(ErrorCode::InternalError, error))?;
                let raw_body = serde_json::to_string(&envelope)
                    .map_err(|error| ApiError::new(ErrorCode::InternalError, error.to_string()))?;
                // 空字串要求 DB 內部以分表 secret 計算 HMAC；caller 不能注入假簽名。
                sqlx::query("select plugin_insert_delivery($1,$2,$3,'',now())")
                    .bind(event.event_id)
                    .bind(plugin_id)
                    .bind(raw_body)
                    .execute(&mut *tx)
                    .await
                    .map_err(database)?;
                report.enqueued += 1;
            }
            sqlx::query("update outbox_events set published_at=now() where event_id=$1 and published_at is null")
                .bind(event.event_id)
                .execute(&mut *tx)
                .await
                .map_err(database)?;
            tx.commit().await.map_err(database)?;
        }
        Ok(())
    }

    async fn deliver_due(&self, report: &mut DispatchReport) -> Result<(), ApiError> {
        let tasks = sqlx::query_as::<_, DeliveryTask>(
            "select event_type,raw_body,attempt_count,endpoint_url,signed_at,signature,claim_token from plugin_claim_deliveries($1::integer)",
        )
        .bind(self.config.batch_size)
        .fetch_all(&self.pool)
        .await
        .map_err(database)?;
        for task in tasks {
            let timestamp = task.signed_at.timestamp().to_string();
            let response = self
                .client
                .post(&task.endpoint_url)
                .header("content-type", "application/json")
                .header("x-lt-timestamp", &timestamp)
                .header("x-lt-signature", &task.signature)
                .header("x-lt-event-type", &task.event_type)
                .body(task.raw_body.clone())
                .send()
                .await;
            let (status_code, error) = match response {
                Ok(response) if response.status().is_success() => {
                    report.delivered += 1;
                    (Some(response.status().as_u16() as i32), None)
                }
                Ok(response) => {
                    self.count_failure(report, task.attempt_count + 1);
                    (
                        Some(response.status().as_u16() as i32),
                        Some(format!("endpoint returned HTTP {}", response.status())),
                    )
                }
                Err(error) => {
                    self.count_failure(report, task.attempt_count + 1);
                    (None, Some(error.to_string()))
                }
            };
            sqlx::query("select plugin_complete_attempt($1,$2,$3,$4,$5,$6)")
                .bind(task.claim_token)
                .bind(status_code)
                .bind(error)
                .bind(self.config.base_delay.as_secs() as i32)
                .bind(self.config.max_delay.as_secs() as i32)
                .bind(self.retry.max_attempts() as i32)
                .execute(&self.pool)
                .await
                .map_err(database)?;
        }
        Ok(())
    }

    fn count_failure(&self, report: &mut DispatchReport, completed_attempts: i32) {
        report.failed += 1;
        if self.retry.is_dead_letter(completed_attempts as u32) {
            report.dead_letter += 1;
        }
    }
}

fn database(error: sqlx::Error) -> ApiError {
    tracing::error!(%error, "webhook dispatcher database failure");
    ApiError::new(ErrorCode::InternalError, "Webhook 派送資料庫操作失敗")
}

/// 生產背景 worker 必須使用 migration/dispatcher pool，不能使用受限 HTTP runtime pool。
pub fn spawn_worker(
    pool: PgPool,
    config: DispatcherConfig,
    poll_interval: Duration,
) -> Result<tokio::task::JoinHandle<()>, ApiError> {
    let dispatcher = Dispatcher::new(pool, config)?;
    Ok(tokio::spawn(async move {
        loop {
            if let Err(error) = dispatcher.run_once().await {
                tracing::error!(%error, "webhook worker iteration failed");
            }
            tokio::time::sleep(poll_interval.max(Duration::from_millis(50))).await;
        }
    }))
}

/// 與 `spawn_worker` 相同的 outbox 消費路徑，另接受 shutdown future。
///
/// API process 可藉此在 HTTP graceful shutdown 後停止輪詢，而不是依賴
/// runtime 結束時隱式中止背景工作。
pub fn spawn_worker_with_shutdown<F>(
    pool: PgPool,
    config: DispatcherConfig,
    poll_interval: Duration,
    shutdown: F,
) -> Result<tokio::task::JoinHandle<()>, ApiError>
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    let dispatcher = Dispatcher::new(pool, config)?;
    Ok(tokio::spawn(async move {
        tokio::pin!(shutdown);
        loop {
            tokio::select! {
                _ = &mut shutdown => break,
                result = dispatcher.run_once() => {
                    if let Err(error) = result {
                        tracing::error!(%error, "webhook worker iteration failed");
                    }
                }
            }
            tokio::select! {
                _ = &mut shutdown => break,
                _ = tokio::time::sleep(poll_interval.max(Duration::from_millis(50))) => {}
            }
        }
        tracing::info!("webhook dispatcher stopped");
    }))
}
