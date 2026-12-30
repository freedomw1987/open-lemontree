#![cfg(feature = "ee")]

//! M08 EE 真 Ed25519＋PostgreSQL＋API 整合探針。

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use chrono::{Duration, Utc};
use lt_enterprise::ee::{issue_license, Clock, LicenseKeypair, LicensePayload};
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

const PASSWORD: &str = "Str0ng-Passw0rd!2026";
const TEST_SECRET: &str = "JWT_SECRET_NEVER_LEAK_0123456789abcdef";

struct Fixture {
    keys: LicenseKeypair,
    public_key: String,
    app: Router,
    admin: String,
    actor_id: Uuid,
    store_id: Uuid,
    warehouse_id: Uuid,
}

fn signed(keys: &LicenseKeypair, days: i64) -> String {
    let now = Utc::now();
    issue_license(
        keys,
        &LicensePayload {
            version: 1,
            tier: "EE".into(),
            features: [
                "offline_license",
                "audit_log",
                "ops_diagnostics",
                "sso",
                "official_plugins",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
            organization: "M08 Integration Retail".into(),
            issued_at: now - Duration::days(30),
            expires_at: now + Duration::days(days),
            license_id: format!("LIC-M08-{}", Uuid::new_v4()),
        },
    )
    .unwrap()
}

async fn call(
    app: Router,
    method: &str,
    path: &str,
    token: Option<&str>,
    key: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(path)
        .header("x-forwarded-for", "203.0.113.8")
        .extension(axum::extract::ConnectInfo(std::net::SocketAddr::from((
            [198, 51, 100, 77],
            4242,
        ))));
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    if let Some(key) = key {
        builder = builder.header("idempotency-key", key);
    }
    let request = match body {
        Some(body) => builder
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };
    common::send_json(app, request).await
}

async fn text(app: Router, path: &str, token: &str) -> (StatusCode, String, String) {
    let response = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(path)
                .header("authorization", format!("Bearer {token}"))
                .header("x-forwarded-for", "203.0.113.8")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let bytes = axum::body::to_bytes(response.into_body(), 4 * 1024 * 1024)
        .await
        .unwrap();
    (
        status,
        content_type,
        String::from_utf8(bytes.to_vec()).unwrap(),
    )
}

async fn login(app: Router, email: &str) -> String {
    let (status, body) = call(
        app,
        "POST",
        "/api/v1/auth/login",
        None,
        None,
        Some(json!({"email":email,"password":PASSWORD})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "login: {body}");
    body["token"].as_str().unwrap().to_string()
}

async fn fixture(db: &common::TestDb, initial: Option<&str>) -> Fixture {
    let keys = LicenseKeypair::generate();
    let public_key = keys.public_key_base64();
    let runtime =
        lt_enterprise::ee::EnterpriseRuntime::new(db.pool.clone(), &public_key, initial, 14);
    let state = lt_api::AppState::new(db.pool.clone(), TEST_SECRET.into(), 3600)
        .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
    let app = lt_api::build_router_with(state);
    let (status, setup) = common::send_json(
        app.clone(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "setup: {setup}");
    let admin = login(app.clone(), "admin@lemon.test").await;
    let ids: (Uuid, Uuid, Uuid, Uuid) = sqlx::query_as(
        "select o.id,s.id,w.id,u.id from organizations o join stores s on s.organization_id=o.id join warehouses w on w.store_id=s.id join users u on u.organization_id=o.id where u.is_super_admin limit 1"
    ).fetch_one(&db.pool).await.unwrap();
    // 同一 schema 也能組裝默認 CE Router；EE 不會反向污染 CE 組裝點。
    let _ce_router = db.router();
    Fixture {
        keys,
        public_key,
        app,
        admin,
        actor_id: ids.3,
        store_id: ids.1,
        warehouse_id: ids.2,
    }
}

async fn create_product(db: &common::TestDb, f: &Fixture) -> Value {
    let (status, product) = call(f.app.clone(), "POST", "/api/v1/catalog/products", Some(&f.admin), None, Some(json!({
        "sku":"M08-P1","barcode":"M08-P1-BAR","name":"M08 商品","price":"100.00","currency":"HKD","unit":"件","custom_fields":{}
    }))).await;
    assert_eq!(status, StatusCode::CREATED, "product: {product}");
    let _ = db;
    product
}

async fn receipt(db: &common::TestDb, f: &Fixture, product_id: Uuid) {
    let (status, body) = call(
        f.app.clone(),
        "POST",
        "/api/v1/inventory/receipts",
        Some(&f.admin),
        None,
        Some(json!({
            "warehouse_id":f.warehouse_id,"product_id":product_id,"quantity":"20","unit_cost":"10"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "receipt: {body}");
    let _ = db;
}

async fn checkout(
    db: &common::TestDb,
    f: &Fixture,
    product_id: Uuid,
    key: &str,
) -> (StatusCode, Value) {
    let account_id: Uuid = sqlx::query_scalar("select id from accounts where code='1001'")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    call(f.app.clone(), "POST", "/api/v1/pos/checkout", Some(&f.admin), Some(key), Some(json!({
        "store_id":f.store_id,"warehouse_id":f.warehouse_id,"currency":"HKD","client_id":Value::Null,
        "lines":[{"product_id":product_id,"quantity":"2","unit_price":"100.00","discount_amount":"0"}],
        "payment":{"method":"cash","account_id":account_id,"client_id":Value::Null}
    }))).await
}

async fn refund(f: &Fixture, order: &Value, key: &str) -> (StatusCode, Value) {
    let order_id = order["id"].as_str().unwrap();
    let line_id = order["lines"][0]["id"].as_str().unwrap();
    call(
        f.app.clone(),
        "POST",
        &format!("/api/v1/pos/orders/{order_id}/returns"),
        Some(&f.admin),
        Some(key),
        Some(json!({
            "lines":[{"original_line_id":line_id,"quantity":"1"}]
        })),
    )
    .await
}

#[tokio::test]
async fn m08_ac1_valid_license_enables_ee_immediately_and_tamper_fails_closed() {
    let db = common::TestDb::new().await;
    let f = fixture(&db, None).await;
    let (status, _) = call(
        f.app.clone(),
        "GET",
        "/api/v1/enterprise/audit-logs/export",
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::PAYMENT_REQUIRED);

    // Given a license signed by the real issuer, importing it must enable EE on the same Router.
    let license = signed(&f.keys, 30);
    let (status, imported) = call(
        f.app.clone(),
        "POST",
        "/api/v1/enterprise/license",
        Some(&f.admin),
        None,
        Some(json!({"license":license})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{imported}");
    assert_eq!(imported["status"]["state"], "active");
    let _ = login(f.app.clone(), "admin@lemon.test").await;
    let (status, content_type, csv) = text(
        f.app.clone(),
        "/api/v1/enterprise/audit-logs/export?format=csv",
        &f.admin,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(content_type.starts_with("text/csv"));
    assert!(csv.contains("auth.login"));

    // Tampering never crashes or enables EE; the API remains in CE.
    let db2 = common::TestDb::new().await;
    let f2 = fixture(&db2, Some("not-a-license")).await;
    let (status, state) = call(
        f2.app.clone(),
        "GET",
        "/api/v1/enterprise/status",
        Some(&f2.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(state["state"], "invalid");
    let (status, error) = call(
        f2.app.clone(),
        "POST",
        "/api/v1/enterprise/license",
        Some(&f2.admin),
        None,
        Some(json!({"license":"tampered"})),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
    let (status, core) = call(
        f2.app.clone(),
        "GET",
        "/api/v1/catalog/products",
        Some(&f2.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "CE core must not crash: {core}");
    db.teardown().await;
    db2.teardown().await;
}

#[tokio::test]
async fn m08_ac2_five_sensitive_events_are_complete_filterable_exportable_and_immutable() {
    let db = common::TestDb::new().await;
    // Start with no license, then install a license signed by this fixture's key.
    let f = fixture(&db, None).await;
    let license = signed(&f.keys, 30);
    let (status, _) = call(
        f.app.clone(),
        "POST",
        "/api/v1/enterprise/license",
        Some(&f.admin),
        None,
        Some(json!({"license":license})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let _ = login(f.app.clone(), "admin@lemon.test").await;

    // Permission change.
    let (status, role) = call(
        f.app.clone(),
        "POST",
        "/api/v1/identity/roles",
        Some(&f.admin),
        None,
        Some(json!({"name":"M08 Auditor","permissions":["product:read"]})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{role}");
    let role_id = role["id"].as_str().unwrap();
    let (status, body) = call(f.app.clone(), "PUT", &format!("/api/v1/identity/roles/{role_id}"), Some(&f.admin), None, Some(json!({"name":"M08 Auditor","description":"changed","permissions":["product:read","product:write"],"is_active":true}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // Price change.
    let product = create_product(&db, &f).await;
    let product_id = Uuid::parse_str(product["id"].as_str().unwrap()).unwrap();
    let (status, body) = call(f.app.clone(), "PUT", &format!("/api/v1/catalog/products/{product_id}"), Some(&f.admin), None, Some(json!({
        "sku":"M08-P1","barcode":"M08-P1-BAR","name":"M08 商品","price":"120.00","currency":"HKD","unit":"件","custom_fields":{},"is_active":true
    }))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    receipt(&db, &f, product_id).await;

    // Inventory count adjustment.
    let (status, take) = call(f.app.clone(), "POST", "/api/v1/inventory/stock-takes", Some(&f.admin), None, Some(json!({
        "warehouse_id":f.warehouse_id,"idempotency_key":"m08-take","lines":[{"product_id":product_id,"actual_quantity":"18","unit_cost":"10"}]
    }))).await;
    assert_eq!(status, StatusCode::CREATED, "{take}");
    let take_id = take["id"].as_str().unwrap();
    for action in ["submit", "approve"] {
        let (status, body) = call(
            f.app.clone(),
            "POST",
            &format!("/api/v1/inventory/stock-takes/{take_id}/{action}"),
            Some(&f.admin),
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{action}: {body}");
    }

    // POS refund.
    let (status, order) = checkout(&db, &f, product_id, "m08-sale").await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    let (status, returned) = refund(&f, &order, "m08-refund").await;
    assert_eq!(status, StatusCode::CREATED, "{returned}");

    let actions: Vec<String> =
        sqlx::query_scalar("select action from audit_logs order by occurred_at,id")
            .fetch_all(&db.pool)
            .await
            .unwrap();
    for expected in [
        "auth.login",
        "identity.role.updated",
        "catalog.product.price_changed",
        "inventory.stock_take.approved",
        "pos.return.completed",
    ] {
        assert!(
            actions.iter().any(|action| action == expected),
            "missing {expected}: {actions:?}"
        );
    }
    let details: Vec<(Option<Uuid>, String, serde_json::Value, serde_json::Value, String)> = sqlx::query_as(
        "select actor_id,source_ip,before_snapshot,after_snapshot,request_id from audit_logs where action in('identity.role.updated','catalog.product.price_changed','inventory.stock_take.approved','pos.return.completed')"
    ).fetch_all(&db.pool).await.unwrap();
    assert!(details.iter().all(|(actor, ip, before, after, request)| {
        *actor == Some(f.actor_id)
            && ip == "198.51.100.77"
            && !before.is_null()
            && !after.is_null()
            && !request.is_empty()
    }));
    eprintln!("M08_AUDIT_SELECT_ACTIONS={actions:?}");
    eprintln!("M08_AUDIT_SELECT_ACTOR_IP_SNAPSHOTS={details:?}");

    // Actor/time filter and bounded pagination.
    let from = (Utc::now() - Duration::hours(1)).to_rfc3339();
    let to = (Utc::now() + Duration::hours(1)).to_rfc3339();
    let path = format!(
        "/api/v1/enterprise/audit-logs?actor_id={}&from={}&to={}&page=1&page_size=1",
        f.actor_id,
        urlencoding(&from),
        urlencoding(&to)
    );
    let (status, page) = call(f.app.clone(), "GET", &path, Some(&f.admin), None, None).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    assert!(page["total"].as_i64().unwrap() >= 5);
    eprintln!("M08_AUDIT_FILTER_PAGE={page}");
    let (status, _) = call(
        f.app.clone(),
        "GET",
        "/api/v1/enterprise/audit-logs?page_size=101",
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Export agrees with the append-only table and API has no mutation route.
    let (status, content_type, csv) = text(
        f.app.clone(),
        "/api/v1/enterprise/audit-logs/export?format=csv",
        &f.admin,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(content_type.starts_with("text/csv"));
    for action in [
        "identity.role.updated",
        "catalog.product.price_changed",
        "inventory.stock_take.approved",
        "pos.return.completed",
    ] {
        assert!(csv.contains(action), "export missing {action}");
    }
    eprintln!(
        "M08_AUDIT_EXPORT_CONTENT_TYPE={content_type} ROWS={}",
        csv.lines().count() - 1
    );
    for method in ["PUT", "DELETE"] {
        let (status, _) = call(
            f.app.clone(),
            method,
            "/api/v1/enterprise/audit-logs",
            Some(&f.admin),
            None,
            Some(json!({"action":"forged"})),
        )
        .await;
        assert!(matches!(
            status,
            StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED
        ));
    }
    let update = sqlx::query("update audit_logs set action='forged' where id=(select id from audit_logs order by occurred_at,id limit 1)").execute(&db.pool).await.unwrap_err();
    let delete = sqlx::query("delete from audit_logs where id=(select id from audit_logs order by occurred_at,id limit 1)").execute(&db.pool).await.unwrap_err();
    assert!(update.to_string().contains("append-only"), "{update}");
    assert!(delete.to_string().contains("append-only"), "{delete}");
    eprintln!("M08_AUDIT_DB UPDATE=ERROR:{update} DELETE=ERROR:{delete}");
    db.teardown().await;
}

fn urlencoding(value: &str) -> String {
    value.replace(':', "%3A").replace('+', "%2B")
}

#[tokio::test]
async fn m08_ac3_diagnostics_are_real_and_never_leak_config_secrets() {
    let _ = lt_core::logging::init();
    let db = common::TestDb::new().await;
    let f = fixture(&db, None).await;
    let license = signed(&f.keys, 30);
    let (status, _) = call(
        f.app.clone(),
        "POST",
        "/api/v1/enterprise/license",
        Some(&f.admin),
        None,
        Some(json!({"license":license})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let before: i64 =
        sqlx::query_scalar("select count(*) from outbox_events where published_at is null")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    for index in 0..4 {
        sqlx::query("insert into outbox_events(event_id,event_type,schema_version,occurred_at,payload,published_at) values(gen_random_uuid(),'m08.probe','1.0',now(),'{}',case when $1=3 then now() else null end)")
            .bind(index).execute(&db.pool).await.unwrap();
    }
    let (status, report) = call(
        f.app.clone(),
        "GET",
        "/api/v1/enterprise/diagnostics",
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["outbox"]["pending"], before + 3);
    assert!(report["outbox"]["failed"].is_null());
    assert_eq!(
        report["webhook"]["status"],
        "已接入；暫無已完成 Webhook 嘗試"
    );
    assert!(report["webhook"]["failure_rate"].is_null());
    assert_eq!(report["database"]["migration_versions"]["enterprise"], 5);
    assert!(report["database"]["connections"].as_i64().unwrap() >= 1);
    let serialized = report.to_string();
    for secret in [
        TEST_SECRET,
        "DB_PASSWORD_NEVER_LEAK",
        "API_KEY_NEVER_LEAK",
        "HMAC_SECRET_NEVER_LEAK",
        "postgres://lemon:",
    ] {
        assert!(
            !serialized.contains(secret),
            "diagnostic leaked {secret}: {serialized}"
        );
    }
    let runtime =
        lt_enterprise::ee::EnterpriseRuntime::new(db.pool.clone(), &f.public_key, None, 14);
    let state = db
        .app_state()
        .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
    let debug = format!("{state:?}");
    assert!(!debug.contains(TEST_SECRET));
    assert!(debug.contains("<redacted>"));
    let (status, backup) = call(
        f.app.clone(),
        "GET",
        "/api/v1/enterprise/backup-guide",
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{backup}");
    assert_eq!(backup["destructive_command_executed"], false);
    assert!(backup.to_string().contains("pg_restore --list"));
    assert!(!backup.to_string().contains(TEST_SECRET));
    eprintln!("M08_DIAGNOSTIC={report}");
    eprintln!("M08_SENSITIVE_SCAN=ZERO_HITS");

    // A real non-admin role without ops:read is rejected before the handler.
    let (status, role) = call(
        f.app.clone(),
        "POST",
        "/api/v1/identity/roles",
        Some(&f.admin),
        None,
        Some(json!({"name":"No Ops","permissions":["product:read"]})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, employee) = call(f.app.clone(), "POST", "/api/v1/identity/employees", Some(&f.admin), None, Some(json!({
        "name":"No Ops","email":"no-ops@lemon.test","password":PASSWORD,"role_id":role["id"],"store_ids":[f.store_id],"warehouse_ids":[f.warehouse_id]
    }))).await;
    assert_eq!(status, StatusCode::CREATED, "{employee}");
    let limited = login(f.app.clone(), "no-ops@lemon.test").await;
    let (status, denied) = call(
        f.app.clone(),
        "GET",
        "/api/v1/enterprise/diagnostics",
        Some(&limited),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{denied}");
    db.teardown().await;
}

#[tokio::test]
async fn m08_ac4_expired_license_degrades_to_ce_without_blocking_pos_refund_or_history() {
    let keys = LicenseKeypair::generate();
    let expired = signed(&keys, -20);
    // Fixture needs the same generated key; construct runtime directly for the expired pair.
    let db = common::TestDb::new().await;
    let runtime = lt_enterprise::ee::EnterpriseRuntime::new(
        db.pool.clone(),
        keys.public_key_base64(),
        Some(&expired),
        14,
    );
    let state = lt_api::AppState::new(db.pool.clone(), TEST_SECRET.into(), 3600)
        .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
    let app = lt_api::build_router_with(state);
    let (status, setup) = common::send_json(
        app.clone(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "invalid/expired license must not abort startup: {setup}"
    );
    let admin = login(app.clone(), "admin@lemon.test").await;
    let ids: (Uuid, Uuid, Uuid, Uuid) = sqlx::query_as("select o.id,s.id,w.id,u.id from organizations o join stores s on s.organization_id=o.id join warehouses w on w.store_id=s.id join users u on u.organization_id=o.id where u.is_super_admin limit 1").fetch_one(&db.pool).await.unwrap();
    let f = Fixture {
        keys,
        public_key: String::new(),
        app,
        admin,
        actor_id: ids.3,
        store_id: ids.1,
        warehouse_id: ids.2,
    };
    let (status, state) = call(
        f.app.clone(),
        "GET",
        "/api/v1/enterprise/status",
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(state["state"], "expired");
    assert_eq!(state["renewal_required"], true);

    let product = create_product(&db, &f).await;
    let product_id = Uuid::parse_str(product["id"].as_str().unwrap()).unwrap();
    receipt(&db, &f, product_id).await;
    let (status, order) = checkout(&db, &f, product_id, "expired-sale").await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "POS checkout must continue: {order}"
    );
    let (status, returned) = refund(&f, &order, "expired-refund").await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "POS refund must continue: {returned}"
    );
    for path in [
        "/api/v1/inventory/stock",
        "/api/v1/accounting/journals",
        "/api/v1/pos/orders",
    ] {
        let (status, body) = call(f.app.clone(), "GET", path, Some(&f.admin), None, None).await;
        assert_eq!(status, StatusCode::OK, "history {path}: {body}");
    }
    for path in [
        "/api/v1/enterprise/audit-logs/export",
        "/api/v1/enterprise/diagnostics",
    ] {
        let (status, body) = call(f.app.clone(), "GET", path, Some(&f.admin), None, None).await;
        assert_eq!(status, StatusCode::PAYMENT_REQUIRED, "{path}: {body}");
        assert_eq!(body["code"], "EE_LICENSE_REQUIRED");
    }
    let audit_counts: (i64, i64) = sqlx::query_as(
        "select count(*) filter(where action='accounting.journal.posted'),count(*) filter(where action<>'accounting.journal.posted') from audit_logs",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(
        audit_counts,
        (2, 0),
        "expired license disables EE Hook events; committed journals retain mandatory audit"
    );
    eprintln!("M08_EXPIRED pos_checkout=201 pos_refund=201 history=200 EE=402 journal_audit=2 ee_hook_audit=0");
    db.teardown().await;
}

#[tokio::test]
async fn m08_review_high1_same_process_rechecks_clock_and_stops_audit() {
    let clock = lt_enterprise::ee::ManualClock::new(Utc::now());
    let keys = LicenseKeypair::generate();
    let expires = clock.now() + Duration::hours(1);
    let license = issue_license(
        &keys,
        &LicensePayload {
            version: 1,
            tier: "EE".into(),
            features: ["offline_license", "audit_log", "ops_diagnostics"]
                .into_iter()
                .map(String::from)
                .collect(),
            organization: "Clock Retail".into(),
            issued_at: clock.now(),
            expires_at: expires,
            license_id: "LIC-CLOCK".into(),
        },
    )
    .unwrap();
    let db = common::TestDb::new().await;
    let runtime = lt_enterprise::ee::EnterpriseRuntime::with_clock(
        db.pool.clone(),
        keys.public_key_base64(),
        Some(&license),
        1,
        clock.clone(),
    );
    let state = lt_api::AppState::new(db.pool.clone(), TEST_SECRET.into(), 3600)
        .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
    let app = lt_api::build_router_with(state);
    let (status, setup) = common::send_json(
        app.clone(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{setup}");
    let admin = login(app.clone(), "admin@lemon.test").await;

    clock.set(expires + Duration::seconds(1));
    let (status, grace) = call(
        app.clone(),
        "GET",
        "/api/v1/enterprise/status",
        Some(&admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(grace["state"], "grace_period");
    assert_eq!(grace["renewal_required"], true);
    let _ = login(app.clone(), "admin@lemon.test").await;
    let before: i64 = sqlx::query_scalar("select count(*) from audit_logs")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    // setup.initialized + active login + grace-period login；expired 後不得再增加。
    assert_eq!(before, 3);

    clock.set(expires + Duration::days(2));
    let (status, expired) = call(
        app.clone(),
        "GET",
        "/api/v1/enterprise/status",
        Some(&admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(expired["tier"], "CE");
    assert_eq!(expired["state"], "expired");
    let (status, denied) = call(
        app.clone(),
        "GET",
        "/api/v1/enterprise/diagnostics",
        Some(&admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::PAYMENT_REQUIRED, "{denied}");
    let _ = login(app.clone(), "admin@lemon.test").await;
    let after: i64 = sqlx::query_scalar("select count(*) from audit_logs")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(
        after, before,
        "expired process must stop Audit writes immediately"
    );
    let (status, core) = call(
        app.clone(),
        "GET",
        "/api/v1/inventory/stock",
        Some(&admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{core}");
    eprintln!("M08_HIGH1 active->grace_period(EE,audit=3)->expired(CE,402,audit=3,same process)");
    db.teardown().await;
}

#[tokio::test]
async fn m08_review_medium2_connect_info_is_authoritative_and_low1_official_plugins_not_enabled() {
    let db = common::TestDb::new().await;
    let f = fixture(&db, None).await;
    let license = signed(&f.keys, 30);
    let (status, _) = call(
        f.app.clone(),
        "POST",
        "/api/v1/enterprise/license",
        Some(&f.admin),
        None,
        Some(json!({"license":license})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let product = create_product(&db, &f).await;
    let product_id = product["id"].as_str().unwrap();
    let (status, updated) = call(f.app.clone(), "PUT", &format!("/api/v1/catalog/products/{product_id}"), Some(&f.admin), None, Some(json!({
        "sku":"M08-P1","barcode":"M08-P1-BAR","name":"M08 商品","price":"120.00","currency":"HKD","unit":"件","custom_fields":{},"is_active":true,"source_ip":"6.6.6.6"
    }))).await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    let ip: String = sqlx::query_scalar("select source_ip from audit_logs where action='catalog.product.price_changed' order by occurred_at desc limit 1").fetch_one(&db.pool).await.unwrap();
    assert_eq!(
        ip, "198.51.100.77",
        "body/header cannot replace actual peer IP"
    );
    let (status, flags) = call(
        f.app.clone(),
        "GET",
        "/api/v1/enterprise/features",
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let official = flags["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["feature"] == "official_plugins")
        .unwrap();
    assert_eq!(official["enabled"], true);
    assert_eq!(official["available"], true);
    eprintln!("M08_MEDIUM2 source_ip={ip}; M07 official_plugins.enabled=true available=true");
    db.teardown().await;
}

#[test]
fn m08_openapi_has_security_permissions_and_no_audit_mutation_contract() {
    let spec = serde_json::to_value(lt_api::openapi::build_openapi()).unwrap();
    for (path, method, permission) in [
        ("/api/v1/enterprise/status", "get", "ops:read"),
        ("/api/v1/enterprise/license", "post", "identity:manage"),
        ("/api/v1/enterprise/audit-logs", "get", "audit:read"),
        (
            "/api/v1/enterprise/audit-logs/export",
            "get",
            "audit:export",
        ),
        ("/api/v1/enterprise/diagnostics", "get", "ops:read"),
        ("/api/v1/enterprise/backup-guide", "get", "ops:read"),
    ] {
        let operation = &spec["paths"][path][method];
        assert_eq!(operation["x-permission"], permission, "{path}");
        assert!(operation["security"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item.get("bearerAuth").is_some()));
    }
    assert!(spec["paths"]["/api/v1/enterprise/audit-logs"]["put"].is_null());
    assert!(spec["paths"]["/api/v1/enterprise/audit-logs"]["delete"].is_null());
    assert!(lt_identity::permissions::is_known("audit:read"));
    assert!(lt_identity::permissions::is_known("audit:export"));
}
