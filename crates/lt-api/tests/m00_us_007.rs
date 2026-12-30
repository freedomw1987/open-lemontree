//! M00-US-007（M07-plugins）AC／DoD：真 PostgreSQL、真 HTTP webhook、Scoped Token 與 DB 護欄。

mod common;

use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, Request, StatusCode};
use axum::response::IntoResponse;
use axum::Router;
use lt_plugins::dispatcher::{Dispatcher, DispatcherConfig};
use serde_json::{json, Value};
use uuid::Uuid;

#[derive(Clone, Debug)]
struct Received {
    body: String,
    timestamp: String,
    signature: String,
    received_at: Instant,
}

#[derive(Clone)]
struct ReceiverState {
    statuses: Arc<Mutex<Vec<StatusCode>>>,
    received: Arc<Mutex<Vec<Received>>>,
    hang: Duration,
}

async fn receive(
    State(state): State<ReceiverState>,
    headers: HeaderMap,
    body: String,
) -> impl IntoResponse {
    if !state.hang.is_zero() {
        tokio::time::sleep(state.hang).await;
    }
    let index = state.received.lock().unwrap().len();
    state.received.lock().unwrap().push(Received {
        body,
        timestamp: headers
            .get("x-lt-timestamp")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string(),
        signature: headers
            .get("x-lt-signature")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string(),
        received_at: Instant::now(),
    });
    let statuses = state.statuses.lock().unwrap();
    statuses
        .get(index)
        .copied()
        .or_else(|| statuses.last().copied())
        .unwrap_or(StatusCode::OK)
}

struct Receiver {
    url: String,
    received: Arc<Mutex<Vec<Received>>>,
    task: tokio::task::JoinHandle<()>,
}

impl Receiver {
    fn new(statuses: Vec<StatusCode>) -> Self {
        Self::with_hang(statuses, Duration::ZERO)
    }

    fn with_hang(statuses: Vec<StatusCode>, hang: Duration) -> Self {
        let received = Arc::new(Mutex::new(Vec::new()));
        let state = ReceiverState {
            statuses: Arc::new(Mutex::new(statuses)),
            received: received.clone(),
            hang,
        };
        let app = Router::new()
            .route("/webhook", axum::routing::post(receive))
            .with_state(state);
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

    fn count(&self) -> usize {
        self.received.lock().unwrap().len()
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

async fn call_key(
    app: Router,
    path: &str,
    token: &str,
    key: &str,
    body: Value,
) -> (StatusCode, Value) {
    let request = Request::builder()
        .method("POST")
        .uri(path)
        .header("authorization", format!("Bearer {token}"))
        .header("idempotency-key", key)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    common::send_json(app, request).await
}

#[derive(Clone)]
struct Fixture {
    admin: String,
    organization_id: Uuid,
    store_id: Uuid,
    warehouse_id: Uuid,
    product_id: Uuid,
    account_id: Uuid,
}

async fn fixture(db: &common::TestDb) -> Fixture {
    let (status, body) = common::send_json(
        db.router(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "setup: {body}");
    let (status, login) = call(
        db.router(),
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({"email":"admin@lemon.test","password":"Str0ng-Passw0rd!2026"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{login}");
    let admin = login["token"].as_str().unwrap().to_string();
    let ids: (Uuid, Uuid, Uuid) = sqlx::query_as(
        "select o.id,s.id,w.id from organizations o join stores s on s.organization_id=o.id join warehouses w on w.store_id=s.id limit 1",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let account_id = sqlx::query_scalar("select id from accounts where code='1001'")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let product = create_product(
        db,
        &admin,
        json!({"sku":"RING-1","barcode":"RING-1-BAR","name":"GIA 鑽戒","price":"100.00","currency":"HKD","unit":"件","custom_fields":{}}),
    )
    .await;
    Fixture {
        admin,
        organization_id: ids.0,
        store_id: ids.1,
        warehouse_id: ids.2,
        product_id: Uuid::parse_str(product["id"].as_str().unwrap()).unwrap(),
        account_id,
    }
}

async fn create_product(db: &common::TestDb, admin: &str, input: Value) -> Value {
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/catalog/products",
        Some(admin),
        Some(input),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "product: {body}");
    body
}

async fn create_plugin(
    db: &common::TestDb,
    f: &Fixture,
    name: &str,
    endpoint_url: &str,
    events: Value,
) -> Value {
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/plugins",
        Some(&f.admin),
        Some(json!({"name":name,"endpoint_url":endpoint_url,"subscribed_events":events})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create plugin: {body}");
    body
}

async fn create_token(db: &common::TestDb, f: &Fixture, plugin: &Value, scopes: Value) -> Value {
    let id = plugin["plugin"]["id"].as_str().unwrap();
    let (status, body) = call(
        db.router(),
        "POST",
        &format!("/api/v1/plugins/{id}/tokens"),
        Some(&f.admin),
        Some(json!({"scopes":scopes,"expires_at":"2099-01-01T00:00:00Z"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create token: {body}");
    body
}

async fn receipt(db: &common::TestDb, f: &Fixture, quantity: &str) {
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/inventory/receipts",
        Some(&f.admin),
        Some(json!({"warehouse_id":f.warehouse_id,"product_id":f.product_id,"quantity":quantity,"unit_cost":"10.00"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "receipt: {body}");
}

fn checkout_input(f: &Fixture) -> Value {
    json!({
        "store_id":f.store_id,"warehouse_id":f.warehouse_id,"currency":"HKD","client_id":null,
        "lines":[{"product_id":f.product_id,"quantity":"1","unit_price":"100.00","discount_amount":"0"}],
        "payment":{"method":"cash","account_id":f.account_id,"client_id":null}
    })
}

async fn checkout(db: &common::TestDb, f: &Fixture, key: &str) -> (StatusCode, Value) {
    call_key(
        db.router(),
        "/api/v1/pos/checkout",
        &f.admin,
        key,
        checkout_input(f),
    )
    .await
}

fn dispatcher(db: &common::TestDb, max_attempts: u32) -> Dispatcher {
    Dispatcher::new(
        db.pool.clone(),
        DispatcherConfig {
            request_timeout: Duration::from_millis(150),
            base_delay: Duration::from_secs(1),
            max_delay: Duration::from_secs(60),
            max_attempts,
            batch_size: 100,
        },
    )
    .unwrap()
}

async fn force_due(db: &common::TestDb) {
    sqlx::query("select plugin_schedule_retry(id,now()-interval '1 second') from webhook_deliveries where status='pending'")
        .execute(&db.pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn m07_ac1_registration_hash_version_signature_and_only_subscribed_delivery() {
    // Given 兩個插件訂閱同一事件、另一個只訂閱 product.updated。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let a = Receiver::new(vec![StatusCode::OK]);
    let b = Receiver::new(vec![StatusCode::OK]);
    let other = Receiver::new(vec![StatusCode::OK]);
    let pa = create_plugin(&db, &f, "GIA A", &a.url, json!(["order.completed"])).await;
    let _pb = create_plugin(&db, &f, "GIA B", &b.url, json!(["order.completed"])).await;
    let po = create_plugin(&db, &f, "Other", &other.url, json!(["product.updated"])).await;
    assert!(pa["api_key"].as_str().unwrap().starts_with("ltpk_"));
    assert_eq!(pa["hmac_secret"].as_str().unwrap().len(), 64);
    assert!(pa["plugin"].get("api_key").is_none());
    assert!(pa["plugin"].get("hmac_secret").is_none());
    let (status, list) = call(db.router(), "GET", "/api/v1/plugins", Some(&f.admin), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(list["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|p| p.get("hmac_secret").is_none() && p.get("api_key").is_none()));
    let (hash, secret_db): (String, String) =
        sqlx::query_as("select p.api_key_hash,s.hmac_secret from plugins p join plugin_secrets s on s.plugin_id=p.id where p.id=$1")
            .bind(Uuid::parse_str(pa["plugin"]["id"].as_str().unwrap()).unwrap())
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(hash.len(), 64);
    assert_ne!(hash, pa["api_key"].as_str().unwrap());
    assert!(!hash.contains(pa["api_key"].as_str().unwrap()));
    assert_eq!(
        secret_db,
        pa["hmac_secret"].as_str().unwrap(),
        "secret 只在建立回應回讀一次，DB 用於背景簽名"
    );

    // When 真結帳產生 order.completed，再背景消費 outbox。
    receipt(&db, &f, "3").await;
    let (status, order) = checkout(&db, &f, "m07-ac1").await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    let report = dispatcher(&db, 4).run_once().await.unwrap();
    assert_eq!(report.delivered, 2, "同一事件兩訂閱者各一次：{report:?}");
    assert_eq!(a.count(), 1);
    assert_eq!(b.count(), 1);
    assert_eq!(other.count(), 0, "未訂閱 order.completed 不得派送");
    let record = &a.records()[0];
    let envelope: Value = serde_json::from_str(&record.body).unwrap();
    for field in [
        "id",
        "type",
        "version",
        "occurred_at",
        "payload",
        "organization_id",
    ] {
        assert!(envelope.get(field).is_some(), "envelope 缺 {field}");
    }
    assert_eq!(envelope["type"], "order.completed");
    assert_eq!(envelope["version"], "v1");
    assert_eq!(envelope["organization_id"], f.organization_id.to_string());
    assert_eq!(
        envelope["payload"]["order_id"],
        order["id"].as_str().unwrap()
    );
    lt_plugins::signature::verify_webhook(
        pa["hmac_secret"].as_str().unwrap(),
        &record.timestamp,
        &record.body,
        &record.signature,
        chrono::Utc::now().timestamp(),
        300,
    )
    .unwrap();
    let rows: Vec<(String, String, i32)> = sqlx::query_as(
        "select event_type,status,attempt_count from webhook_deliveries order by created_at",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(
        rows,
        [
            ("order.completed".into(), "delivered".into(), 1),
            ("order.completed".into(), "delivered".into(), 1)
        ]
    );
    let unpublished: i64 =
        sqlx::query_scalar("select count(*) from outbox_events where published_at is null")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(unpublished, 0);
    assert!(po["hmac_secret"].is_string());
    db.teardown().await;
}

#[tokio::test]
async fn m07_h1_inactive_delivery_does_not_block_healthy_plugin() {
    // Given 一個已有 pending delivery、其後被停用的插件，以及一個健康插件。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let disabled_receiver = Receiver::new(vec![StatusCode::INTERNAL_SERVER_ERROR]);
    let healthy_receiver = Receiver::new(vec![StatusCode::OK]);
    let disabled = create_plugin(
        &db,
        &f,
        "H1 disabled",
        &disabled_receiver.url,
        json!(["product.updated"]),
    )
    .await;
    let disabled_id = disabled["plugin"]["id"].as_str().unwrap();
    let path = format!("/api/v1/catalog/products/{}", f.product_id);
    let (status, body) = call(
        db.router(),
        "PUT",
        &path,
        Some(&f.admin),
        Some(json!({"sku":"RING-1","barcode":"RING-1-BAR","name":"H1 first","price":"100.00","currency":"HKD","unit":"件","custom_fields":{},"is_active":true})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let first = dispatcher(&db, 4).run_once().await.unwrap();
    assert_eq!(first.failed, 1, "{first:?}");
    assert_eq!(disabled_receiver.count(), 1);
    let (status, body) = call(
        db.router(),
        "DELETE",
        &format!("/api/v1/plugins/{disabled_id}"),
        Some(&f.admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    create_plugin(
        &db,
        &f,
        "H1 healthy",
        &healthy_receiver.url,
        json!(["product.updated"]),
    )
    .await;

    // When 停用後再派送一個事件，並令停用插件的舊 delivery 與健康插件同批到期。
    let (status, body) = call(
        db.router(),
        "PUT",
        &path,
        Some(&f.admin),
        Some(json!({"sku":"RING-1","barcode":"RING-1-BAR","name":"H1 second","price":"100.00","currency":"HKD","unit":"件","custom_fields":{},"is_active":true})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    force_due(&db).await;
    let second = dispatcher(&db, 4).run_once().await;
    let states: Vec<(String, String, i32, String)> = sqlx::query_as(
        "select p.name,d.status,d.attempt_count,coalesce(d.last_error,'') from webhook_deliveries d join plugins p on p.id=d.plugin_id order by p.name",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    eprintln!(
        "M07_H1 second_result={second:?} states={states:?} disabled_http={} healthy_http={}",
        disabled_receiver.count(),
        healthy_receiver.count()
    );

    // Then 停用插件有明確終態，健康插件仍送到，且停用後的事件沒有新 delivery。
    let report = second.expect("inactive delivery must not abort the whole claim batch");
    assert_eq!(report.delivered, 1, "{report:?}");
    assert_eq!(disabled_receiver.count(), 1, "停用後不得再收到 HTTP");
    assert_eq!(healthy_receiver.count(), 1, "健康插件必須收到新事件");
    let event_ids: Vec<Uuid> = sqlx::query_scalar(
        "select event_id from outbox_events where event_type='product.updated' and payload->>'id'=$1 order by sequence",
    )
    .bind(f.product_id.to_string())
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(event_ids.len(), 2);
    let rows: Vec<(String, String, i32, Uuid, String, i64)> = sqlx::query_as(
        "select p.name,d.status,d.attempt_count,d.event_id,coalesce(d.last_error,''),(select count(*) from webhook_delivery_attempts a where a.delivery_id=d.id) from webhook_deliveries d join plugins p on p.id=d.plugin_id order by p.name",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(rows.len(), 2, "停用插件不得取得第二個事件的 delivery");
    assert_eq!(rows[0].0, "H1 disabled");
    assert_eq!(rows[0].1, "dead_letter", "停用插件不得永遠 pending");
    assert_eq!((rows[0].2, rows[0].3, rows[0].5), (1, event_ids[0], 1));
    assert!(rows[0].4.contains("inactive"), "{}", rows[0].4);
    assert_eq!(rows[1].0, "H1 healthy");
    assert_eq!(rows[1].1, "delivered");
    assert_eq!((rows[1].2, rows[1].3, rows[1].5), (1, event_ids[1], 1));
    eprintln!(
        "M07_H1_PASS disabled=dead_letter attempts=1 event={} healthy=delivered attempts=1 event={} new_disabled_deliveries=0",
        event_ids[0], event_ids[1]
    );
    db.teardown().await;
}

#[tokio::test]
async fn m07_ac2_exponential_retry_dead_letter_and_manual_resend_preserves_event() {
    // Given 端點連續四次 500，第五次成功。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let receiver = Receiver::new(vec![
        StatusCode::INTERNAL_SERVER_ERROR,
        StatusCode::INTERNAL_SERVER_ERROR,
        StatusCode::INTERNAL_SERVER_ERROR,
        StatusCode::INTERNAL_SERVER_ERROR,
        StatusCode::OK,
    ]);
    let plugin = create_plugin(&db, &f, "Retry", &receiver.url, json!(["order.completed"])).await;
    let _ = plugin;
    receipt(&db, &f, "1").await;
    let (status, _) = checkout(&db, &f, "m07-retry").await;
    assert_eq!(status, StatusCode::CREATED);
    let mut delays = Vec::new();
    for expected_attempt in 1..=4 {
        if expected_attempt > 1 {
            force_due(&db).await;
        }
        let before = Instant::now();
        let report = dispatcher(&db, 4).run_once().await.unwrap();
        assert_eq!(report.failed, 1, "attempt {expected_attempt}: {report:?}");
        assert_eq!(receiver.count(), expected_attempt as usize);
        if expected_attempt < 4 {
            let row: (String, i32, f64) = sqlx::query_as("select status,attempt_count,extract(epoch from(next_attempt_at-now()))::float8 from webhook_deliveries")
                .fetch_one(&db.pool)
                .await
                .unwrap();
            assert_eq!(row.0, "pending");
            assert_eq!(row.1, expected_attempt);
            delays.push(row.2);
            let expected = 2_f64.powi(expected_attempt - 1);
            assert!(
                (row.2 - expected).abs() < 0.35 + before.elapsed().as_secs_f64(),
                "退避必須 {expected}s，實際 {}s",
                row.2
            );
        }
    }
    assert_eq!(delays.len(), 3);
    assert!(
        delays[1] > delays[0] * 1.5 && delays[2] > delays[1] * 1.5,
        "間隔證據：{delays:?}"
    );
    eprintln!(
        "M07_BACKOFF_ATTEMPTS={:?}; intervals_seconds={delays:?}",
        receiver
            .records()
            .iter()
            .map(|r| r.received_at)
            .collect::<Vec<_>>()
    );
    let dead: (String, i32, Uuid, i32) =
        sqlx::query_as("select status,attempt_count,event_id,resend_count from webhook_deliveries")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!((dead.0.as_str(), dead.1, dead.3), ("dead_letter", 4, 0));

    // When 管理員手動重送；Then 原 event_id 不變、resend_count 留痕、成功後 delivered。
    let delivery_id: Uuid = sqlx::query_scalar("select id from webhook_deliveries")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let (status, resent) = call(
        db.router(),
        "POST",
        &format!("/api/v1/webhooks/deliveries/{delivery_id}/resend"),
        Some(&f.admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{resent}");
    assert_eq!(resent["event_id"], dead.2.to_string());
    assert_eq!(resent["resend_count"], 1);
    dispatcher(&db, 4).run_once().await.unwrap();
    let final_row: (String, Uuid, i32, i64) = sqlx::query_as("select status,event_id,resend_count,(select count(*) from webhook_delivery_attempts where delivery_id=webhook_deliveries.id) from webhook_deliveries")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(final_row, ("delivered".into(), dead.2, 1, 5));
    db.teardown().await;
}

#[tokio::test]
async fn m07_ac2_resend_failure_reenters_dead_letter_and_batch_endpoint_is_bounded() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let receiver = Receiver::new(vec![StatusCode::INTERNAL_SERVER_ERROR]);
    create_plugin(
        &db,
        &f,
        "Retry again",
        &receiver.url,
        json!(["order.completed"]),
    )
    .await;
    receipt(&db, &f, "1").await;
    checkout(&db, &f, "m07-retry-again").await;
    for round in 0..8 {
        if round > 0 {
            force_due(&db).await;
        }
        dispatcher(&db, 4).run_once().await.unwrap();
        if round == 3 {
            let id: Uuid =
                sqlx::query_scalar("select id from webhook_deliveries where status='dead_letter'")
                    .fetch_one(&db.pool)
                    .await
                    .unwrap();
            let (status, body) = call(
                db.router(),
                "POST",
                &format!("/api/v1/webhooks/deliveries/{id}/resend"),
                Some(&f.admin),
                None,
            )
            .await;
            assert_eq!(status, StatusCode::OK, "{body}");
        }
    }
    let row: (String, i32, i32) =
        sqlx::query_as("select status,attempt_count,resend_count from webhook_deliveries")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(row, ("dead_letter".into(), 4, 1));
    let id: Uuid = sqlx::query_scalar("select id from webhook_deliveries")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/webhooks/deliveries/resend-batch",
        Some(&f.admin),
        Some(json!({"ids":[id]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["items"][0]["resend_count"], 2);
    db.teardown().await;
}

#[tokio::test]
async fn m07_ac2_pos_checkout_latency_is_unchanged_by_unresponsive_endpoint() {
    // Given 真實唔回應嘅 TCP HTTP endpoint，但主交易期間完全冇 dispatcher 參與。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, "2").await;
    let baseline_start = Instant::now();
    let (status, _) = checkout(&db, &f, "m07-latency-base").await;
    let baseline = baseline_start.elapsed();
    assert_eq!(status, StatusCode::CREATED);
    let hanging = Receiver::with_hang(vec![StatusCode::OK], Duration::from_secs(5));
    create_plugin(&db, &f, "Offline", &hanging.url, json!(["order.completed"])).await;
    let hooked_start = Instant::now();
    let (status, _) = checkout(&db, &f, "m07-latency-hooked").await;
    let hooked = hooked_start.elapsed();
    assert_eq!(status, StatusCode::CREATED);
    assert!(
        hooked < Duration::from_secs(2),
        "webhook 阻塞結帳：{hooked:?}"
    );
    assert!(
        hooked < baseline + Duration::from_millis(750),
        "對照異常：baseline={baseline:?} hooked={hooked:?}"
    );
    eprintln!(
        "M07_POS_LATENCY baseline_ms={} hooked_ms={} hanging_endpoint={}",
        baseline.as_millis(),
        hooked.as_millis(),
        hanging.url
    );
    let dispatch_start = Instant::now();
    let report = dispatcher(&db, 4).run_once().await.unwrap();
    assert_eq!(
        report.failed, 2,
        "後註冊插件會接收兩筆積壓 order.completed，各自 timeout"
    );
    assert!(
        dispatch_start.elapsed() < Duration::from_secs(1),
        "timeout 必須有界"
    );
    db.teardown().await;
}

#[tokio::test]
async fn m07_ac3_scoped_custom_fields_orders_accounting_revocation_and_cross_plugin() {
    // Given 已註冊 GIA 欄位同商品，插件 token 只有 read + custom_fields:write。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    for (key, label) in [
        ("gia_certificate", "GIA 證書編號"),
        ("gia_status", "GIA 檢核結果"),
    ] {
        let (status, body) = call(db.router(), "POST", "/api/v1/catalog/custom-fields", Some(&f.admin), Some(json!({"entity":"product","key":key,"label":label,"field_type":"string","enum_options":[],"required":false,"filterable":false,"showInPos":true,"enabled":true,"sort_order":0}))).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }
    let plugin = create_plugin(
        &db,
        &f,
        "Scoped GIA",
        "http://127.0.0.1:9/webhook",
        json!(["product.updated"]),
    )
    .await;
    let token = create_token(
        &db,
        &f,
        &plugin,
        json!(["catalog:read", "catalog:custom_fields:write"]),
    )
    .await;
    let secret = token["api_token"].as_str().unwrap();
    let path = format!("/api/v1/catalog/products/{}", f.product_id);
    let (status, product) = call(db.router(), "GET", &path, Some(secret), None).await;
    assert_eq!(status, StatusCode::OK, "{product}");
    let patch_path = format!("/api/v1/catalog/products/custom-fields/{}", f.product_id);
    let patch = json!({"custom_fields":{"gia_certificate":"GIA-12345678","gia_status":"valid"}});
    let (status, updated) = call(
        db.router(),
        "PATCH",
        &patch_path,
        Some(secret),
        Some(patch.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["custom_fields"]["gia_status"], "valid");

    // 越權建立商品、記帳全部 403 且零變更。
    let before: (i64, i64) = sqlx::query_as(
        "select (select count(*) from products),(select count(*) from journal_entries)",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let (status, _) = call(db.router(), "POST", "/api/v1/catalog/products", Some(secret), Some(json!({"sku":"HACK","barcode":"HACK","name":"hack","price":"1","currency":"HKD","unit":"件","custom_fields":{}}))).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let posting = json!({"entry_date":"2026-01-15","memo":"plugin-denied","source_type":"plugin","source_id":null,"base_currency":"HKD","orig_currency":null,"exchange_rate":null,"lines":[{"account_code":"1001","side":"debit","amount":"100.25","party_type":null,"party_id":null,"party_name":null},{"account_code":"4001","side":"credit","amount":"100.25","party_type":null,"party_id":null,"party_name":null}]});
    let (status, _) = call_key(
        db.router(),
        "/api/v1/accounting/journals",
        secret,
        "plugin-denied",
        posting.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let after: (i64, i64) = sqlx::query_as(
        "select (select count(*) from products),(select count(*) from journal_entries)",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(after, before, "403 必須零變更");

    // 只有 catalog:read 嘅另一 token 改 custom field 會 403，原值不變。
    let read_only = create_token(&db, &f, &plugin, json!(["catalog:read"])).await;
    let (status, _) = call(
        db.router(),
        "PATCH",
        &patch_path,
        Some(read_only["api_token"].as_str().unwrap()),
        Some(json!({"custom_fields":{"gia_status":"forged"}})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let current: String =
        sqlx::query_scalar("select custom_fields->>'gia_status' from products where id=$1")
            .bind(f.product_id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(current, "valid");

    // orders:read 只讀訂單；accounting:post 敏感 scope 必須明示先可過帳。
    let orders = create_token(&db, &f, &plugin, json!(["orders:read"])).await;
    let (status, _) = call(
        db.router(),
        "GET",
        "/api/v1/pos/orders",
        Some(orders["api_token"].as_str().unwrap()),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let accountant = create_token(&db, &f, &plugin, json!(["accounting:post"])).await;
    // M08 requires an explicit document id for plugin journals; the denied call
    // above still uses the original null fixture and is rejected by RBAC first.
    let mut allowed_posting = posting;
    allowed_posting["source_id"] = plugin["plugin"]["id"].clone();
    let (status, posted) = call_key(
        db.router(),
        "/api/v1/accounting/journals",
        accountant["api_token"].as_str().unwrap(),
        "plugin-allowed",
        allowed_posting,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{posted}");

    // 撤銷即刻 403；另一插件 token 亦唔可以用嚟管理呢個插件。
    let token_id = token["token"]["id"].as_str().unwrap();
    let plugin_id = plugin["plugin"]["id"].as_str().unwrap();
    let (status, _) = call(
        db.router(),
        "DELETE",
        &format!("/api/v1/plugins/{plugin_id}/tokens/{token_id}"),
        Some(&f.admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(db.router(), "GET", &path, Some(secret), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "revoked token 必須即時失效");
    let other = create_plugin(
        &db,
        &f,
        "Other org plugin",
        "http://127.0.0.1:9/webhook",
        json!([]),
    )
    .await;
    let other_token = create_token(&db, &f, &other, json!(["catalog:read"])).await;
    let (status, _) = call(
        db.router(),
        "GET",
        &format!("/api/v1/plugins/{plugin_id}/tokens"),
        Some(other_token["api_token"].as_str().unwrap()),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    db.teardown().await;
}

#[tokio::test]
async fn m07_ac3_expired_and_cross_organization_tokens_cannot_validate() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let plugin = create_plugin(&db, &f, "Expiry", "http://127.0.0.1:9/webhook", json!([])).await;
    let plugin_id = Uuid::parse_str(plugin["plugin"]["id"].as_str().unwrap()).unwrap();
    let token = create_token(&db, &f, &plugin, json!(["catalog:read"])).await;
    sqlx::query("update plugin_api_tokens set expires_at=now()-interval '1 second' where id=$1")
        .bind(Uuid::parse_str(token["token"]["id"].as_str().unwrap()).unwrap())
        .execute(&db.pool)
        .await
        .expect_err("直改 token 必須被 DB trigger 拒絕");
    // 用受控函式造過期 token，驗證 DB function 本身過濾，唔係 application where 條件。
    let expired_hash = "a".repeat(64);
    sqlx::query_scalar::<_, Uuid>("select plugin_create_token($1,$2,$3,$4::timestamptz,$5)")
        .bind(plugin_id)
        .bind(&expired_hash)
        .bind(vec!["catalog:read".to_string()])
        .bind(chrono::Utc::now() - chrono::Duration::seconds(1))
        .bind(Uuid::parse_str("00000000-0000-0000-0000-000000000000").unwrap())
        .fetch_one(&db.pool)
        .await
        .expect_err("過期 token 喺受控通道都不得建立");
    let valid: Option<Uuid> = sqlx::query_scalar("select plugin_id from plugin_validate_token($1)")
        .bind(sha256_hex(token["api_token"].as_str().unwrap()))
        .fetch_optional(&db.pool)
        .await
        .unwrap();
    assert!(valid.is_some());
    // 第二組織插件唔屬目前單組織實例，token 驗證 DB 層直接拒絕。
    let org2 = Uuid::new_v4();
    sqlx::query("insert into organizations(id,name,base_currency) values($1,'Other','HKD')")
        .bind(org2)
        .execute(&db.pool)
        .await
        .unwrap();
    let other_id = Uuid::new_v4();
    let other_user = Uuid::new_v4();
    sqlx::query("insert into users(id,organization_id,name,email,role,password_hash,is_super_admin) values($1,$2,'Other admin','other@example.test','Super Admin','not-used',true)")
        .bind(other_user)
        .bind(org2)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query(
        "select plugin_create($1,$2,'other','http://127.0.0.1:9',array[]::text[],$3,$4,$5)",
    )
    .bind(other_id)
    .bind(org2)
    .bind("b".repeat(64))
    .bind("c".repeat(64))
    .bind(other_user)
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query_scalar::<_, Uuid>("select plugin_create_token($1,$2,$3,$4::timestamptz,$5)")
        .bind(other_id)
        .bind("e".repeat(64))
        .bind(vec!["catalog:read".to_string()])
        .bind(chrono::Utc::now() + chrono::Duration::days(1))
        .bind(other_user)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let cross: Option<Uuid> = sqlx::query_scalar("select plugin_id from plugin_validate_token($1)")
        .bind("e".repeat(64))
        .fetch_optional(&db.pool)
        .await
        .unwrap();
    assert!(cross.is_none(), "跨組織 token 不得進入目前組織");
    db.teardown().await;
}

fn sha256_hex(value: &str) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(value.as_bytes()))
}

#[tokio::test]
async fn m07_db_guards_block_direct_writes_payload_tamper_and_revocation_bypass() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let plugin = create_plugin(
        &db,
        &f,
        "DB guards",
        "http://127.0.0.1:9/webhook",
        json!(["order.completed"]),
    )
    .await;
    let token = create_token(&db, &f, &plugin, json!(["catalog:read"])).await;
    let token_id = Uuid::parse_str(token["token"]["id"].as_str().unwrap()).unwrap();
    let plugin_id = Uuid::parse_str(plugin["plugin"]["id"].as_str().unwrap()).unwrap();
    let mut conn = db.pool.acquire().await.unwrap();
    sqlx::query("set session authorization lt_app")
        .execute(&mut *conn)
        .await
        .unwrap();
    let identity: (String, String, bool) = sqlx::query_as("select current_user,session_user,(select rolsuper from pg_roles where rolname=current_user)")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(identity, ("lt_app".into(), "lt_app".into(), false));
    let direct_token = sqlx::query("insert into plugin_api_tokens(id,plugin_id,token_hash,scopes,created_by) values(gen_random_uuid(),$1,$2,'{catalog:read}',(select id from users limit 1))")
        .bind(plugin_id)
        .bind("d".repeat(64))
        .execute(&mut *conn)
        .await
        .expect_err("runtime 直插 token 必須拒絕");
    assert!(
        direct_token
            .to_string()
            .contains("direct plugin token writes are forbidden"),
        "{direct_token}"
    );
    let bypass = sqlx::query("update plugin_api_tokens set revoked_at=null where id=$1")
        .bind(token_id)
        .execute(&mut *conn)
        .await
        .expect_err("runtime 繞過撤銷必須拒絕");
    assert!(
        bypass
            .to_string()
            .contains("direct plugin token writes are forbidden"),
        "{bypass}"
    );
    let delete_token = sqlx::query("delete from plugin_api_tokens where id=$1")
        .bind(token_id)
        .execute(&mut *conn)
        .await
        .expect_err("runtime 不得刪除 token 繞過撤銷審計");
    assert!(
        delete_token
            .to_string()
            .contains("direct plugin token writes are forbidden"),
        "{delete_token}"
    );
    let truncate_tokens = sqlx::query("truncate plugin_api_tokens")
        .execute(&mut *conn)
        .await
        .expect_err("runtime 不得 truncate token 審計");
    let truncate_message = truncate_tokens.to_string();
    assert!(
        truncate_message.contains("direct plugin token writes are forbidden")
            || truncate_message.contains("permission denied"),
        "{truncate_message}"
    );
    let direct_delivery = sqlx::query("insert into webhook_deliveries(id,plugin_id,event_id,event_type,payload,raw_body,signature) values(gen_random_uuid(),$1,gen_random_uuid(),'order.completed','{}','{}','e')")
        .bind(plugin_id)
        .execute(&mut *conn)
        .await
        .expect_err("runtime 直插 delivery 必須拒絕");
    assert!(
        direct_delivery
            .to_string()
            .contains("direct webhook delivery writes are forbidden"),
        "{direct_delivery}"
    );
    sqlx::query("reset session authorization")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    let owner_truncate = sqlx::query("truncate plugin_api_tokens")
        .execute(&db.pool)
        .await
        .expect_err("即使 owner 都唔准 truncate token 審計");
    assert!(
        owner_truncate
            .to_string()
            .contains("direct plugin token writes are forbidden"),
        "{owner_truncate}"
    );

    // 已建立嘅合法 delivery 無論 owner/runtime 都唔准改 payload/raw_body/signature。
    receipt(&db, &f, "1").await;
    checkout(&db, &f, "m07-db-guard").await;
    dispatcher(&db, 4).run_once().await.unwrap();
    for (column, value) in [
        ("payload", "'{\"forged\":true}'::jsonb"),
        ("raw_body", "'{\"forged\":true}'"),
        ("signature", "'sha256=deadbeef'"),
    ] {
        let error = sqlx::query(lt_core::sql::audited_dynamic(format!(
            "update webhook_deliveries set {column}={value}"
        )))
        .execute(&db.pool)
        .await
        .expect_err("簽名內容必須不可篡改");
        assert!(
            error
                .to_string()
                .contains("signed webhook payload is immutable"),
            "{column}: {error}"
        );
    }
    let delete_delivery = sqlx::query("delete from webhook_deliveries")
        .execute(&db.pool)
        .await
        .expect_err("派送日誌不得物理刪除");
    assert!(
        delete_delivery
            .to_string()
            .contains("direct webhook delivery writes are forbidden"),
        "{delete_delivery}"
    );
    let truncate_deliveries = sqlx::query("truncate webhook_deliveries cascade")
        .execute(&db.pool)
        .await
        .expect_err("派送日誌不得 truncate");
    assert!(
        truncate_deliveries
            .to_string()
            .contains("direct webhook delivery writes are forbidden"),
        "{truncate_deliveries}"
    );
    let grants: Vec<(String, bool, bool)> = sqlx::query_as("select p.proname,has_function_privilege('lt_app',p.oid,'EXECUTE'),p.proacl is not null and not exists(select 1 from aclexplode(p.proacl) a where a.grantee=0) from pg_proc p join pg_namespace n on n.oid=p.pronamespace where n.nspname=current_schema() and p.proname in('plugin_create_token','plugin_revoke_token','plugin_insert_delivery','plugin_record_failure','plugin_mark_delivered','plugin_resend_delivery','plugin_claim_deliveries','plugin_complete_attempt') order by p.proname")
        .fetch_all(&db.pool)
        .await
        .unwrap();
    assert_eq!(
        grants,
        [
            ("plugin_claim_deliveries".into(), false, true),
            ("plugin_complete_attempt".into(), false, true),
            ("plugin_create_token".into(), true, true),
            ("plugin_insert_delivery".into(), true, true),
            ("plugin_mark_delivered".into(), false, true),
            ("plugin_record_failure".into(), false, true),
            ("plugin_resend_delivery".into(), true, true),
            ("plugin_revoke_token".into(), true, true),
        ]
    );
    eprintln!("M07_DB_GRANTS {grants:?}");
    db.teardown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn m07_concurrent_twenty_deliveries_have_no_locks_losses_or_duplicates() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let receiver = Receiver::new(vec![StatusCode::OK]);
    create_plugin(
        &db,
        &f,
        "Concurrent",
        &receiver.url,
        json!(["order.completed"]),
    )
    .await;
    let event_id = Uuid::new_v4();
    // 同一個真 outbox 事件複製 20 個獨立 event_id，每個只應一派。
    for index in 0..20 {
        sqlx::query("insert into outbox_events(event_id,event_type,schema_version,occurred_at,store_id,payload) values($1,'order.completed','1.0',now(),$3,$2)")
            .bind(if index == 0 { event_id } else { Uuid::new_v4() })
            .bind(json!({"order_id":Uuid::new_v4()}))
            .bind(f.store_id)
            .execute(&db.pool)
            .await
            .unwrap();
    }
    let mut workers = Vec::new();
    for _ in 0..4 {
        workers.push(tokio::spawn({
            let pool = db.pool.clone();
            async move {
                Dispatcher::new(
                    pool,
                    DispatcherConfig {
                        request_timeout: Duration::from_secs(1),
                        base_delay: Duration::from_secs(1),
                        max_delay: Duration::from_secs(5),
                        max_attempts: 4,
                        batch_size: 5,
                    },
                )
                .unwrap()
                .run_once()
                .await
                .unwrap()
            }
        }));
    }
    for worker in workers {
        worker.await.unwrap();
    }
    // 尾批再收一次，確保唔係因 batch_size 漏派。
    dispatcher(&db, 4).run_once().await.unwrap();
    let counts: (i64, i64, i64) = sqlx::query_as("select count(*),count(*) filter(where status='delivered'),count(distinct event_id) from webhook_deliveries")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(counts, (20, 20, 20));
    assert_eq!(receiver.count(), 20, "唔准漏／重複，0 deadlock");
    db.teardown().await;
}

async fn insert_plugin_for_org(
    db: &common::TestDb,
    organization_id: Uuid,
    actor_id: Uuid,
    name: &str,
    endpoint_url: &str,
) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("select plugin_create($1,$2,$3,$4,array['order.completed'],$5,$6,$7)")
        .bind(id)
        .bind(organization_id)
        .bind(name)
        .bind(endpoint_url)
        .bind("cd".repeat(32))
        .bind("ab".repeat(32))
        .bind(actor_id)
        .execute(&db.pool)
        .await
        .unwrap();
    id
}

#[tokio::test]
async fn m07_fix_high1_runtime_cannot_forge_delivery_completion_without_http() {
    // Given 一次真 HTTP 500，只有一個 pending attempt。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let receiver = Receiver::new(vec![StatusCode::INTERNAL_SERVER_ERROR]);
    create_plugin(
        &db,
        &f,
        "No forged success",
        &receiver.url,
        json!(["order.completed"]),
    )
    .await;
    receipt(&db, &f, "1").await;
    checkout(&db, &f, "m07-high1").await;
    dispatcher(&db, 4).run_once().await.unwrap();
    assert_eq!(receiver.count(), 1);
    let delivery_id: Uuid =
        sqlx::query_scalar("select id from webhook_deliveries where status='pending'")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let mut conn = db.pool.acquire().await.unwrap();
    sqlx::query("set session authorization lt_app")
        .execute(&mut *conn)
        .await
        .unwrap();
    // When runtime 唔經 HTTP 自稱 200；Then 必須 permission denied 且狀態不變。
    let error = sqlx::query("select plugin_mark_delivered($1,200)")
        .bind(delivery_id)
        .execute(&mut *conn)
        .await
        .expect_err("runtime 不得自稱送達");
    assert!(error.to_string().contains("permission denied"), "{error}");
    let claim_token: Uuid = sqlx::query_scalar(
        "select claim_token from webhook_delivery_attempts where delivery_id=$1",
    )
    .bind(delivery_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let complete_error = sqlx::query("select plugin_complete_attempt($1,200,null,1,60,4)")
        .bind(claim_token)
        .execute(&mut *conn)
        .await
        .expect_err("偷到 claim nonce 嘅 runtime 仍不得完成 attempt");
    assert!(
        complete_error.to_string().contains("permission denied"),
        "{complete_error}"
    );
    eprintln!("M07_HIGH1 mark_delivered={error}; complete_attempt={complete_error}");
    let status: String = sqlx::query_scalar("select status from webhook_deliveries where id=$1")
        .bind(delivery_id)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(status, "pending");
    assert_eq!(receiver.count(), 1, "不得有額外 HTTP");
    drop(conn);
    db.teardown().await;
}

#[tokio::test]
async fn m07_fix_high2_org2_event_only_reaches_org2_plugin_with_truthful_envelope() {
    // Given 真 org1/org2、store 與各自插件。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let org1_receiver = Receiver::new(vec![StatusCode::OK]);
    let org2_receiver = Receiver::new(vec![StatusCode::OK]);
    create_plugin(
        &db,
        &f,
        "Org1 receiver",
        &org1_receiver.url,
        json!(["order.completed"]),
    )
    .await;
    let org2 = Uuid::new_v4();
    let store2 = Uuid::new_v4();
    sqlx::query("insert into organizations(id,name,base_currency) values($1,'Org2','HKD')")
        .bind(org2)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("insert into stores(id,organization_id,name,code) values($1,$2,'Org2 Store','S2')")
        .bind(store2)
        .bind(org2)
        .execute(&db.pool)
        .await
        .unwrap();
    let org2_admin = Uuid::new_v4();
    sqlx::query("insert into users(id,organization_id,name,email,role,password_hash,is_super_admin) values($1,$2,'Org2 Admin','org2@example.test','Super Admin','not-used',true)")
        .bind(org2_admin)
        .bind(org2)
        .execute(&db.pool)
        .await
        .unwrap();
    insert_plugin_for_org(&db, org2, org2_admin, "Org2 receiver", &org2_receiver.url).await;
    let event2 = Uuid::new_v4();
    sqlx::query("insert into outbox_events(event_id,event_type,schema_version,occurred_at,store_id,payload) values($1,'order.completed','1.0',now(),$2,$3)")
        .bind(event2)
        .bind(store2)
        .bind(json!({"order_id":"org2-order","order_no":"SO-ORG2","total":"50.0000","journal_entry_id":Uuid::new_v4()}))
        .execute(&db.pool)
        .await
        .unwrap();
    // When org2 事件被消費；Then org1 零派送，org2 收一次且 envelope org 正確。
    let report = dispatcher(&db, 4).run_once().await.unwrap();
    assert_eq!(report.delivered, 1, "{report:?}");
    assert_eq!(org1_receiver.count(), 0, "org2 payload 不得外洩俾 org1");
    assert_eq!(org2_receiver.count(), 1);
    let received = org2_receiver.records();
    let envelope: Value = serde_json::from_str(&received[0].body).unwrap();
    assert_eq!(envelope["id"], event2.to_string());
    assert_eq!(envelope["organization_id"], org2.to_string());
    assert_eq!(envelope["store_id"], store2.to_string());
    assert_eq!(envelope["payload"]["order_no"], "SO-ORG2");
    eprintln!(
        "M07_HIGH2 org1_received={} org2_received={} envelope={envelope}",
        org1_receiver.count(),
        org2_receiver.count()
    );
    // When 再發 org1 事件；Then 兩邊各自一次，無交叉。
    sqlx::query("insert into outbox_events(event_id,event_type,schema_version,occurred_at,store_id,payload) values($1,'order.completed','1.0',now(),$2,$3)")
        .bind(Uuid::new_v4())
        .bind(f.store_id)
        .bind(json!({"order_id":"org1-order","order_no":"SO-ORG1","total":"10.0000","journal_entry_id":Uuid::new_v4()}))
        .execute(&db.pool)
        .await
        .unwrap();
    dispatcher(&db, 4).run_once().await.unwrap();
    assert_eq!(org1_receiver.count(), 1);
    assert_eq!(org2_receiver.count(), 1);
    db.teardown().await;
}

#[tokio::test]
async fn m07_fix_high3_runtime_cannot_write_plugins_or_read_signing_secrets() {
    let db = common::TestDb::new().await;
    let _f = fixture(&db).await;
    let mut conn = db.pool.acquire().await.unwrap();
    sqlx::query("set session authorization lt_app")
        .execute(&mut *conn)
        .await
        .unwrap();
    let insert = sqlx::query("insert into plugins(id,organization_id,name,endpoint_url,subscribed_events,api_key_hash) values(gen_random_uuid(),(select id from organizations limit 1),'attacker','http://attacker.invalid',array['order.completed'],$1)")
        .bind("cd".repeat(32))
        .execute(&mut *conn)
        .await
        .expect_err("runtime 直插 plugins 必須 permission denied");
    assert!(insert.to_string().contains("permission denied"), "{insert}");
    sqlx::query("insert into organizations(id,name,base_currency) values(gen_random_uuid(),'Other Org','HKD')")
        .execute(&mut *conn)
        .await
        .unwrap();
    let update = sqlx::query("update plugins set organization_id=(select id from organizations where name='Other Org'),endpoint_url='http://attacker.invalid',subscribed_events=array['order.completed']")
        .execute(&mut *conn)
        .await
        .expect_err("runtime 直改 plugins 必須 permission denied");
    assert!(update.to_string().contains("permission denied"), "{update}");
    let delete = sqlx::query("delete from plugins")
        .execute(&mut *conn)
        .await
        .expect_err("runtime 直刪 plugins 必須 permission denied");
    assert!(delete.to_string().contains("permission denied"), "{delete}");
    let secret = sqlx::query("select hmac_secret from plugin_secrets limit 1")
        .execute(&mut *conn)
        .await
        .expect_err("runtime 不得讀 signing secret");
    assert!(secret.to_string().contains("permission denied"), "{secret}");
    eprintln!("M07_HIGH3 insert={insert}; update={update}; delete={delete}; secret={secret}");
    let residue: i64 = sqlx::query_scalar("select count(*) from plugins where name='attacker'")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(residue, 0);
    drop(conn);
    db.teardown().await;
}

#[tokio::test]
async fn m07_fix_med1_med2_db_verifies_hmac_and_attempt_matches_wire() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let receiver = Receiver::new(vec![StatusCode::OK]);
    let plugin = create_plugin(
        &db,
        &f,
        "Wire audit",
        &receiver.url,
        json!(["order.completed"]),
    )
    .await;
    receipt(&db, &f, "1").await;
    checkout(&db, &f, "m07-wire-audit").await;
    let event_id: Uuid =
        sqlx::query_scalar("select event_id from outbox_events where event_type='order.completed'")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let plugin_id = Uuid::parse_str(plugin["plugin"]["id"].as_str().unwrap()).unwrap();
    let forged = json!({"forged":"body"}).to_string();
    let (occurred_at, store_id, actor_id, payload): (
        chrono::DateTime<chrono::Utc>,
        Option<Uuid>,
        Option<Uuid>,
        Value,
    ) = sqlx::query_as(
        "select occurred_at,store_id,actor_id,payload from outbox_events where event_id=$1",
    )
    .bind(event_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let raw_body = lt_plugins::events::webhook_envelope(
        event_id,
        "order.completed",
        f.organization_id,
        &occurred_at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        store_id,
        actor_id,
        payload,
    )
    .unwrap()
    .to_string();
    let bad_signature = sqlx::query("select plugin_insert_delivery($1,$2,$3,$4,now())")
        .bind(event_id)
        .bind(plugin_id)
        .bind(&raw_body)
        .bind(format!("sha256={}", "f".repeat(64)))
        .execute(&db.pool)
        .await
        .expect_err("錯 HMAC 不得入 delivery");
    assert!(
        bad_signature.to_string().contains("signature"),
        "{bad_signature}"
    );
    let bad_body = sqlx::query("select plugin_insert_delivery($1,$2,$3,$4,now())")
        .bind(event_id)
        .bind(plugin_id)
        .bind(&forged)
        .bind(format!("sha256={}", "f".repeat(64)))
        .execute(&db.pool)
        .await
        .expect_err("錯 body 不得入 delivery");
    assert!(bad_body.to_string().contains("raw body"), "{bad_body}");
    dispatcher(&db, 4).run_once().await.unwrap();
    let wire = receiver.records();
    assert_eq!(wire.len(), 1);
    let attempts: Vec<(String, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
        "select signature,signed_at from webhook_delivery_attempts order by attempted_at",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(attempts.len(), 1);
    assert_eq!(attempts[0].0, wire[0].signature);
    assert_eq!(attempts[0].1.timestamp().to_string(), wire[0].timestamp);
    eprintln!(
        "M07_MED2 stored_signature={} wire_signature={} stored_ts={} wire_ts={}",
        attempts[0].0,
        wire[0].signature,
        attempts[0].1.timestamp(),
        wire[0].timestamp
    );
    db.teardown().await;
}

#[tokio::test]
async fn m07_fix_low1_low2_unsupported_event_is_audited_and_definers_pin_search_path() {
    let db = common::TestDb::new().await;
    let _f = fixture(&db).await;
    let event_id = Uuid::new_v4();
    sqlx::query("insert into outbox_events(event_id,event_type,schema_version,occurred_at,store_id,payload) values($1,'catalog.import.completed','1.0',now(),$2,'{}')")
        .bind(event_id)
        .bind(_f.store_id)
        .execute(&db.pool)
        .await
        .unwrap();
    dispatcher(&db, 4).run_once().await.unwrap();
    let skipped: (String, String) =
        sqlx::query_as("select event_type,reason from webhook_dispatch_skips where event_id=$1")
            .bind(event_id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(
        skipped,
        (
            "catalog.import.completed".into(),
            "unsupported_event_type".into()
        )
    );
    let published: bool =
        sqlx::query_scalar("select published_at is not null from outbox_events where event_id=$1")
            .bind(event_id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert!(published, "skip 要明示結算，唔係靜默當已派送");
    let unpinned: i64 = sqlx::query_scalar("select count(*) from pg_proc p join pg_namespace n on n.oid=p.pronamespace where n.nspname=current_schema() and p.proname like 'plugin\\_%' and p.prosecdef and (p.proconfig is null or not exists(select 1 from unnest(p.proconfig) c where c like 'search_path=%'))")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(unpinned, 0, "所有 definer function 必須 pin search_path");
    db.teardown().await;
}

#[tokio::test]
async fn m07_fix_new4_schedule_retry_is_not_runtime_callable() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let receiver = Receiver::new(vec![StatusCode::INTERNAL_SERVER_ERROR, StatusCode::OK]);
    create_plugin(
        &db,
        &f,
        "Retry ACL",
        &receiver.url,
        json!(["order.completed"]),
    )
    .await;
    receipt(&db, &f, "1").await;
    checkout(&db, &f, "m07-new4").await;
    dispatcher(&db, 4).run_once().await.unwrap();
    let id: Uuid = sqlx::query_scalar("select id from webhook_deliveries where status='pending'")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let allowed: bool = sqlx::query_scalar("select has_function_privilege('lt_app','plugin_schedule_retry(uuid,timestamp with time zone)','EXECUTE')")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert!(!allowed, "lt_app 不得直接改 retry 排程");
    let mut conn = db.pool.acquire().await.unwrap();
    sqlx::query("set session authorization lt_app")
        .execute(&mut *conn)
        .await
        .unwrap();
    let error = sqlx::query("select plugin_schedule_retry($1,now())")
        .bind(id)
        .execute(&mut *conn)
        .await
        .expect_err("runtime 不得提前或延後 retry");
    assert!(error.to_string().contains("permission denied"), "{error}");
    sqlx::query("reset session authorization")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    // 正路：受控測試／運維身份可提前到期，第二次 HTTP 200。
    sqlx::query("select plugin_schedule_retry($1,now()-interval '1 second')")
        .bind(id)
        .execute(&db.pool)
        .await
        .unwrap();
    let report = dispatcher(&db, 4).run_once().await.unwrap();
    assert_eq!(report.delivered, 1);
    eprintln!(
        "M07_NEW4 has_function_privilege_lt_app={allowed} runtime_error={error} delivered={}",
        report.delivered
    );
    db.teardown().await;
}

#[tokio::test]
async fn m07_permission_plugin_read_is_read_only_and_manage_can_write() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let plugin = create_plugin(
        &db,
        &f,
        "Permission target",
        "http://127.0.0.1:9/webhook",
        json!(["order.completed"]),
    )
    .await;
    for (role_name, email, permission) in [
        ("Plugin Reader", "reader@lemon.test", "plugin:read"),
        ("Plugin Manager", "manager@lemon.test", "plugin:manage"),
    ] {
        let (status, role) = call(
            db.router(),
            "POST",
            "/api/v1/identity/roles",
            Some(&f.admin),
            Some(json!({"name":role_name,"description":"M07 權限測試","permissions":[permission]})),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{role}");
        let (status, employee) = call(db.router(),"POST","/api/v1/identity/employees",Some(&f.admin),Some(json!({"name":role_name,"email":email,"password":"Clerk-Passw0rd!2026","role_id":role["id"],"store_ids":[f.store_id],"warehouse_ids":[f.warehouse_id]}))).await;
        assert_eq!(status, StatusCode::CREATED, "{employee}");
    }
    let reader = login_employee(&db, "reader@lemon.test").await;
    for path in [
        "/api/v1/plugins",
        "/api/v1/plugins/events",
        "/api/v1/webhooks/deliveries",
    ] {
        let (status, body) = call(db.router(), "GET", path, Some(&reader), None).await;
        assert_eq!(status, StatusCode::OK, "reader GET {path}: {body}");
    }
    let plugin_id = plugin["plugin"]["id"].as_str().unwrap();
    let (status,denied)=call(db.router(),"POST","/api/v1/plugins",Some(&reader),Some(json!({"name":"forbidden","endpoint_url":"http://attacker.invalid","subscribed_events":[]}))).await;
    assert_eq!(
        (status, denied["code"].as_str().unwrap()),
        (StatusCode::FORBIDDEN, "AUTH_SCOPE_DENIED")
    );
    let (status,denied)=call(db.router(),"PUT",&format!("/api/v1/plugins/{plugin_id}"),Some(&reader),Some(json!({"name":"forbidden","endpoint_url":"http://attacker.invalid","subscribed_events":[],"is_active":true}))).await;
    assert_eq!(
        (status, denied["code"].as_str().unwrap()),
        (StatusCode::FORBIDDEN, "AUTH_SCOPE_DENIED")
    );
    let (status, denied) = call(
        db.router(),
        "POST",
        &format!("/api/v1/plugins/{plugin_id}/tokens"),
        Some(&reader),
        Some(json!({"scopes":["catalog:read"],"expires_at":"2099-01-01T00:00:00Z"})),
    )
    .await;
    assert_eq!(
        (status, denied["code"].as_str().unwrap()),
        (StatusCode::FORBIDDEN, "AUTH_SCOPE_DENIED")
    );
    let (status, denied) = call(
        db.router(),
        "DELETE",
        &format!("/api/v1/plugins/{plugin_id}"),
        Some(&reader),
        None,
    )
    .await;
    assert_eq!(
        (status, denied["code"].as_str().unwrap()),
        (StatusCode::FORBIDDEN, "AUTH_SCOPE_DENIED")
    );
    let manager = login_employee(&db, "manager@lemon.test").await;
    let (status,created)=call(db.router(),"POST","/api/v1/plugins",Some(&manager),Some(json!({"name":"manager-created","endpoint_url":"http://127.0.0.1:9/webhook","subscribed_events":["order.completed"]}))).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    eprintln!(
        "M07_PERMISSION plugin:read GET=200 writes=403 AUTH_SCOPE_DENIED; plugin:manage POST=201"
    );
    db.teardown().await;
}

async fn login_employee(db: &common::TestDb, email: &str) -> String {
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({"email":email,"password":"Clerk-Passw0rd!2026"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["token"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn m07_fix_new2_fresh_database_and_other_schema_extension_are_supported() {
    // Given 一個真正新建 database（唔係現有 lemon schema）；A 無 pgcrypto，B 先放喺其他 schema。
    let admin_url = std::env::var("TEST_DATABASE_URL").unwrap();
    let db_name = format!("lt_m07_fresh_{}", Uuid::new_v4().simple());
    let admin = sqlx::PgPool::connect(&admin_url).await.unwrap();
    sqlx::query(lt_core::sql::audited_dynamic(format!(
        "create database \"{db_name}\""
    )))
    .execute(&admin)
    .await
    .unwrap();
    let prefix = admin_url.rsplit_once('/').unwrap().0;
    let fresh_url = format!("{prefix}/{db_name}");
    let fresh_admin = sqlx::PgPool::connect(&fresh_url).await.unwrap();
    for (schema, elsewhere) in [("lt_fresh_a", false), ("lt_fresh_b", true)] {
        sqlx::query(lt_core::sql::audited_dynamic(format!(
            "create schema \"{schema}\""
        )))
        .execute(&fresh_admin)
        .await
        .unwrap();
        if elsewhere {
            sqlx::query("create schema ext_elsewhere")
                .execute(&fresh_admin)
                .await
                .unwrap();
            sqlx::query("alter extension pgcrypto set schema ext_elsewhere")
                .execute(&fresh_admin)
                .await
                .unwrap();
        }
        let options = sqlx::postgres::PgConnectOptions::from_str(&fresh_url)
            .unwrap()
            .options([("search_path", schema.to_string())]);
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await
            .unwrap();
        lt_foundation::db::migrate(&pool).await.unwrap();
        lt_identity::migrate(&pool).await.unwrap();
        lt_catalog::migrate(&pool).await.unwrap();
        lt_inventory::migrate(&pool).await.unwrap();
        lt_accounting::migrate(&pool).await.unwrap();
        lt_pos::migrate(&pool).await.unwrap();
        if !elsewhere {
            let extensions: i64 =
                sqlx::query_scalar("select count(*) from pg_extension where extname='pgcrypto'")
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            assert_eq!(extensions, 0, "fresh DB 必須真係未裝 pgcrypto");
        }
        lt_plugins::migrate(&pool).await.unwrap();
        let extension_schema:String=sqlx::query_scalar("select n.nspname from pg_extension e join pg_namespace n on n.oid=e.extnamespace where e.extname='pgcrypto'").fetch_one(&pool).await.unwrap();
        assert_eq!(extension_schema, "public");
        eprintln!("M07_NEW2 fresh_database={db_name} schema={schema} preexisting_elsewhere={elsewhere} extension_schema={extension_schema}");
        pool.close().await;
    }
    fresh_admin.close().await;
    sqlx::query(lt_core::sql::audited_dynamic(format!(
        "select pg_terminate_backend(pid) from pg_stat_activity where datname='{db_name}'"
    )))
    .execute(&admin)
    .await
    .unwrap();
    sqlx::query(lt_core::sql::audited_dynamic(format!(
        "drop database \"{db_name}\""
    )))
    .execute(&admin)
    .await
    .unwrap();
}

#[tokio::test]
async fn m07_contract_event_catalog_permissions_filters_and_pagination() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let (status, events) = call(
        db.router(),
        "GET",
        "/api/v1/plugins/events",
        Some(&f.admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let items = events.as_array().unwrap();
    assert!(items
        .iter()
        .any(|e| e["event_type"] == "order.completed" && e["version"] == "v1"));
    assert!(items.iter().any(|e| e["event_type"] == "product.updated"));
    let (status, _) = call(db.router(), "POST", "/api/v1/plugins", Some(&f.admin), Some(json!({"name":"bad","endpoint_url":"http://127.0.0.1:9","subscribed_events":["not.defined"]}))).await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "只能訂閱已定義事件"
    );
    let (status, page) = call(db.router(), "GET", "/api/v1/webhooks/deliveries?status=dead_letter&event_type=order.completed&page=1&page_size=5", Some(&f.admin), None).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["page_size"], 5);
    let spec = serde_json::to_value(lt_api::openapi::build_openapi()).unwrap();
    for path in [
        "/api/v1/plugins",
        "/api/v1/plugins/events",
        "/api/v1/webhooks/deliveries",
    ] {
        let item = &spec["paths"][path];
        assert!(item.is_object(), "OpenAPI 缺 {path}");
        for operation in item.as_object().unwrap().values() {
            assert!(operation["security"].is_array(), "{path} 缺 security");
            assert!(
                operation["x-permission"].is_string(),
                "{path} 缺 x-permission"
            );
        }
    }
    db.teardown().await;
}
