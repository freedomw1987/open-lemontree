//! M00-US-007 出貨路徑探針：server 共用的 startup helper 必須真正消費 outbox。
//!
//! 本測試刻意不呼叫 `Dispatcher::run_once` 或 `spawn_worker`；否則會重演
//! 「測試自行啟動 worker、真實 lt-server 卻沒有派送」的覆蓋缺口。

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, Request, StatusCode};
use axum::response::IntoResponse;
use axum::Router;
use lt_api::dispatcher::{start_dispatcher, DispatcherSettings};
use lt_plugins::dispatcher::DispatcherConfig;
use serde_json::{json, Value};
use uuid::Uuid;

#[derive(Clone, Debug)]
struct Received {
    body: String,
    timestamp: String,
    signature: String,
}

async fn receive(
    State(received): State<Arc<Mutex<Vec<Received>>>>,
    headers: HeaderMap,
    body: String,
) -> impl IntoResponse {
    received.lock().unwrap().push(Received {
        body,
        timestamp: headers
            .get("x-lt-timestamp")
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_string(),
        signature: headers
            .get("x-lt-signature")
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_string(),
    });
    StatusCode::OK
}

struct Receiver {
    url: String,
    received: Arc<Mutex<Vec<Received>>>,
    task: tokio::task::JoinHandle<()>,
}

impl Receiver {
    fn new() -> Self {
        let received = Arc::new(Mutex::new(Vec::new()));
        let app = Router::new()
            .route("/webhook", axum::routing::post(receive))
            .with_state(received.clone());
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/webhook", listener.local_addr().unwrap());
        let listener = tokio::net::TcpListener::from_std(listener).unwrap();
        let task = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        Self {
            url,
            received,
            task,
        }
    }

    fn records(&self) -> Vec<Received> {
        self.received.lock().unwrap().clone()
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn call(
    app: Router,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(path);
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    let request = if let Some(body) = body {
        builder
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    } else {
        builder.body(Body::empty()).unwrap()
    };
    common::send_json(app, request).await
}

#[tokio::test]
async fn m07_shipping_startup_builds_router_and_dispatches_outbox() {
    // Given 真 PostgreSQL migrations、build_router_with 建立的 router，以及已註冊端點。
    let db = common::TestDb::new().await;
    let router = lt_api::build_router_with(db.app_state());
    let (status, setup) = common::send_json(
        db.router(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "setup: {setup}");
    let (status, login) = call(
        router.clone(),
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({"email":"admin@lemon.test","password":"Str0ng-Passw0rd!2026"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "login: {login}");
    let admin = login["token"].as_str().unwrap();
    let product_input = json!({
        "sku":"DISPATCH-STARTUP-1","barcode":"DISPATCH-STARTUP-1-BAR",
        "name":"Dispatcher startup probe","price":"100.00","currency":"HKD",
        "unit":"件","custom_fields":{}
    });
    let (status, product) = call(
        router.clone(),
        "POST",
        "/api/v1/catalog/products",
        Some(admin),
        Some(product_input.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "product: {product}");
    let receiver = Receiver::new();
    let (status, plugin) = call(
        router.clone(),
        "POST",
        "/api/v1/plugins",
        Some(admin),
        Some(json!({
            "name":"Shipping startup probe","endpoint_url":receiver.url,
            "subscribed_events":["product.updated"]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "plugin: {plugin}");

    // When 使用 lt-server 同一個 startup helper（不是測試自行 spawn worker）。
    let worker = start_dispatcher(
        db.pool.clone(),
        DispatcherSettings {
            poll_interval: Duration::from_millis(25),
            config: DispatcherConfig {
                request_timeout: Duration::from_secs(1),
                base_delay: Duration::from_secs(1),
                max_delay: Duration::from_secs(8),
                max_attempts: 4,
                batch_size: 50,
            },
        },
    )
    .expect("production startup helper must start the dispatcher");
    let product_id = product["id"].as_str().unwrap();
    let (status, updated) = call(
        router,
        "PUT",
        &format!("/api/v1/catalog/products/{product_id}"),
        Some(admin),
        Some(json!({
            "sku":product_input["sku"],"barcode":product_input["barcode"],
            "name":"Dispatcher startup probe updated","price":"100.00",
            "currency":"HKD","unit":"件","custom_fields":{},"is_active":true
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "update: {updated}");

    // Then 沒有任何手動 run_once，背景 worker 仍會簽名、HTTP 派送並寫 delivered。
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    let delivery = loop {
        let row: Option<(Uuid, String, i32)> = sqlx::query_as(
            "select event_id,status,attempt_count from webhook_deliveries where event_type='product.updated'",
        )
        .fetch_optional(&db.pool)
        .await
        .unwrap();
        if let Some(row) = row {
            if row.1 == "delivered" {
                break row;
            }
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "shipping startup did not deliver; records={:?}",
            receiver.records()
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    };
    assert_eq!(delivery.1, "delivered");
    assert_eq!(delivery.2, 1);
    let records = receiver.records();
    assert_eq!(records.len(), 1, "records: {records:?}");
    let envelope: Value = serde_json::from_str(&records[0].body).unwrap();
    assert_eq!(envelope["id"], delivery.0.to_string());
    assert_eq!(envelope["type"], "product.updated");
    lt_plugins::signature::verify_webhook(
        plugin["hmac_secret"].as_str().unwrap(),
        &records[0].timestamp,
        &records[0].body,
        &records[0].signature,
        chrono::Utc::now().timestamp(),
        300,
    )
    .expect("shipping path must emit a valid HMAC signature");
    eprintln!(
        "M07_SHIPPING_STARTUP_DELIVERY event_id={} status={} attempt_count={} signature_verified=true",
        delivery.0, delivery.1, delivery.2
    );

    // And shutdown 是可控的；關閉後不再消費新 outbox event。
    worker.shutdown().await;
    let before = receiver.records().len();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(receiver.records().len(), before);
    db.teardown().await;
}
