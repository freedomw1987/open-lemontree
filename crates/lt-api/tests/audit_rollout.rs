//! Audit rollout：全模組同 tx 審計、F-04／F-06 語意與 rollback 探針。

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use serde_json::{json, Value};

const ADMIN_PASSWORD: &str = "Str0ng-Passw0rd!2026";
#[cfg(feature = "ee")]
const EMPLOYEE_PASSWORD: &str = "Audit-Rollout-Passw0rd!";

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
    let request = match body {
        Some(body) => builder
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };
    common::send_json(app, request).await
}

async fn call_idempotent(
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

async fn call_bytes(
    app: Router,
    path: &str,
    token: &str,
    content_type: &str,
    body: impl Into<Body>,
) -> (StatusCode, Value) {
    let request = Request::builder()
        .method("POST")
        .uri(path)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", content_type)
        .body(body.into())
        .unwrap();
    common::send_json(app, request).await
}

async fn get_raw(app: Router, path: &str, token: &str) -> (StatusCode, Vec<u8>) {
    use tower::ServiceExt;
    let request = Request::builder()
        .method("GET")
        .uri(path)
        .header("authorization", format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 8 * 1024 * 1024)
        .await
        .unwrap()
        .to_vec();
    (status, bytes)
}

async fn setup_admin(app: Router) -> String {
    let (status, body) = common::send_json(
        app.clone(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "setup: {body}");
    let (status, body) = call(
        app,
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({"email":"admin@lemon.test","password":ADMIN_PASSWORD})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "login: {body}");
    body["token"].as_str().unwrap().to_string()
}

#[cfg(feature = "ee")]
async fn ee_fixture() -> (common::TestDb, Router, String) {
    use chrono::{Duration, Utc};
    use lt_enterprise::ee::{issue_license, LicenseKeypair, LicensePayload};

    let db = common::TestDb::new().await;
    let keys = LicenseKeypair::generate();
    let now = Utc::now();
    let license = issue_license(
        &keys,
        &LicensePayload {
            version: 1,
            tier: "EE".into(),
            features: ["offline_license", "audit_log"]
                .into_iter()
                .map(String::from)
                .collect(),
            organization: "Audit Rollout".into(),
            issued_at: now - Duration::days(1),
            expires_at: now + Duration::days(30),
            license_id: format!("LIC-AUDIT-ROLLOUT-{}", uuid::Uuid::new_v4()),
        },
    )
    .unwrap();
    let runtime = lt_enterprise::ee::EnterpriseRuntime::new(
        db.pool.clone(),
        keys.public_key_base64(),
        Some(&license),
        14,
    );
    let state = db
        .app_state()
        .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
    let app = lt_api::build_router_with(state);
    let admin = setup_admin(app.clone()).await;
    (db, app, admin)
}

#[cfg(feature = "ee")]
async fn create_role(app: Router, admin: &str, name: &str) -> Value {
    let (status, body) = call(
        app,
        "POST",
        "/api/v1/identity/roles",
        Some(admin),
        Some(json!({"name":name,"description":"audit rollout","permissions":["product:read","product:write"]})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create role: {body}");
    body
}

#[cfg(feature = "ee")]
async fn create_employee(app: Router, admin: &str, role: &Value, email: &str) -> Value {
    let (status, body) = call(
        app,
        "POST",
        "/api/v1/identity/employees",
        Some(admin),
        Some(json!({
            "name":"Audit employee","email":email,"password":EMPLOYEE_PASSWORD,
            "role_id":role["id"],"store_ids":[],"warehouse_ids":[]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create employee: {body}");
    body
}

async fn create_product(app: Router, admin: &str, sku: &str) -> Value {
    let (status, body) = call(
        app,
        "POST",
        "/api/v1/catalog/products",
        Some(admin),
        Some(json!({"sku":sku,"barcode":format!("{sku}-BAR"),"name":format!("Product {sku}"),"price":"100.0000","currency":"HKD","unit":"件","custom_fields":{}})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create product: {body}");
    body
}

#[cfg(feature = "ee")]
async fn create_warehouse(app: Router, admin: &str, store_id: &str, code: &str) -> Value {
    let (status, body) = call(
        app,
        "POST",
        "/api/v1/identity/warehouses",
        Some(admin),
        Some(json!({"store_id":store_id,"code":code,"name":format!("Warehouse {code}"),"is_default":false,"allow_negative_stock":false})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create warehouse: {body}");
    body
}

async fn fixture_ids(db: &common::TestDb) -> (String, String, String, String) {
    let ids: (uuid::Uuid, uuid::Uuid, uuid::Uuid, uuid::Uuid) = sqlx::query_as(
        "select o.id,s.id,w.id,u.id from organizations o join stores s on s.organization_id=o.id join warehouses w on w.store_id=s.id join users u on u.organization_id=o.id where u.is_super_admin limit 1",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    (
        ids.0.to_string(),
        ids.1.to_string(),
        ids.2.to_string(),
        ids.3.to_string(),
    )
}

#[cfg(feature = "ee")]
async fn receipt(
    app: Router,
    admin: &str,
    warehouse_id: &str,
    product_id: &str,
    quantity: &str,
) -> Value {
    let (status, body) = call(
        app,
        "POST",
        "/api/v1/inventory/receipts",
        Some(admin),
        Some(json!({"warehouse_id":warehouse_id,"product_id":product_id,"quantity":quantity,"unit_cost":"10.0000"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "receipt: {body}");
    body
}

#[cfg(feature = "ee")]
async fn latest_audit(db: &common::TestDb, action: &str, entity_id: &str) -> (Value, Value) {
    sqlx::query_as(
        "select before_snapshot,after_snapshot from audit_logs where action=$1 and entity_id=$2 order by occurred_at desc,id desc limit 1",
    )
    .bind(action)
    .bind(entity_id)
    .fetch_one(&db.pool)
    .await
    .unwrap()
}

#[cfg(feature = "ee")]
async fn assert_audit(
    db: &common::TestDb,
    action: &str,
    entity_id: &str,
    expect_before: Option<&Value>,
    expect_after: Option<&Value>,
) -> (Value, Value) {
    let (before, after) = latest_audit(db, action, entity_id).await;
    println!("AUDIT_SQL action={action} entity_id={entity_id} before={before} after={after}");
    if let Some(expected) = expect_before {
        assert_eq!(&before, expected, "{action} before");
    }
    if let Some(expected) = expect_after {
        assert_eq!(&after, expected, "{action} after");
    }
    (before, after)
}

#[cfg(feature = "ee")]
async fn assert_exactly_one_audit(db: &common::TestDb, action: &str, entity_id: &str) {
    let count: i64 =
        sqlx::query_scalar("select count(*) from audit_logs where action = $1 and entity_id = $2")
            .bind(action)
            .bind(entity_id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    println!(
        "TD_AU1_SQL select count(*) from audit_logs where action = '{action}' and entity_id = '{entity_id}'; -- count={count}"
    );
    assert_eq!(
        count, 1,
        "{action} must have exactly one in-transaction audit row; remove any second audit channel"
    );
}

#[cfg(feature = "ee")]
async fn assert_no_sensitive_snapshots(db: &common::TestDb) {
    let hits: i64 = sqlx::query_scalar(
        "select count(*) from audit_logs where lower(coalesce(before_snapshot::text,'')||coalesce(after_snapshot::text,'')) ~ '(password_hash|token|secret|refresh|argon2)'",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    println!("SENSITIVE_SQL hits={hits} predicate=password_hash|token|secret|refresh|argon2");
    assert_eq!(hits, 0);
}

struct FailingAudit;

#[async_trait::async_trait]
impl lt_enterprise::audit::AsyncAuditHook for FailingAudit {
    async fn record(&self, _event: &lt_enterprise::AuditEvent) -> Result<(), lt_core::ApiError> {
        Err(lt_core::ApiError::new(
            lt_core::ErrorCode::InternalError,
            "forced audit failure",
        ))
    }

    async fn record_in_transaction(
        &self,
        _connection: &mut sqlx::PgConnection,
        _event: &lt_enterprise::AuditEvent,
    ) -> Result<(), lt_core::ApiError> {
        Err(lt_core::ApiError::new(
            lt_core::ErrorCode::InternalError,
            "forced audit failure",
        ))
    }
}

fn failing_app(db: &common::TestDb) -> Router {
    let state = db.app_state().with_enterprise_services(
        std::sync::Arc::new(lt_enterprise::license::CeLicenseValidator),
        std::sync::Arc::new(FailingAudit),
    );
    lt_api::build_router_with(state)
}

#[derive(Debug, PartialEq, sqlx::FromRow)]
struct BusinessState {
    organizations: i64,
    products: i64,
    stock_ledger: i64,
    balances: i64,
    layers: i64,
    sales_orders: i64,
    plugins: i64,
    suppliers: i64,
    accounts: i64,
    outbox: i64,
    audit: i64,
    refresh_tokens: i64,
}

async fn business_state(db: &common::TestDb) -> BusinessState {
    sqlx::query_as(
        "select (select count(*) from organizations) organizations,(select count(*) from products) products,(select count(*) from stock_ledger) stock_ledger,(select count(*) from warehouse_stock_balances) balances,(select count(*) from fifo_cost_layers) layers,(select count(*) from sales_orders) sales_orders,(select count(*) from plugins) plugins,(select count(*) from suppliers) suppliers,(select count(*) from accounts) accounts,(select count(*) from outbox_events) outbox,(select count(*) from audit_logs) audit,(select count(*) from refresh_tokens) refresh_tokens",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap()
}

fn assert_rollback(
    label: &str,
    before: BusinessState,
    after: BusinessState,
    status: StatusCode,
    body: &Value,
) {
    println!("F01_ROLLBACK {label} status={status} business_changed={} audit_before={} audit_after={} body={body}", before != after, before.audit, after.audit);
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{label}: {body}");
    assert_eq!(
        before, after,
        "{label} business and audit must roll back together"
    );
}

#[tokio::test]
async fn f01_setup_audit_failure_rolls_back_initialization() {
    let db = common::TestDb::new().await;
    let before = business_state(&db).await;
    let (status, body) = call(
        failing_app(&db),
        "POST",
        "/api/v1/setup",
        None,
        Some(common::setup_payload()),
    )
    .await;
    let after = business_state(&db).await;
    assert_rollback("SETUP", before, after, status, &body);
    db.teardown().await;
}

#[tokio::test]
async fn f01_every_non_identity_module_rolls_back_when_audit_fails() {
    let db = common::TestDb::new().await;
    let admin = setup_admin(db.router()).await;
    let product = create_product(db.router(), &admin, "F01-EXISTING").await;
    let product_id = product["id"].as_str().unwrap();
    let (_org, store, warehouse, _actor) = fixture_ids(&db).await;
    let cash_account =
        sqlx::query_scalar::<_, String>("select id::text from accounts where code='1001'")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let app = failing_app(&db);

    let before = business_state(&db).await;
    let (status, body) = call(
        app.clone(),
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({"email":"admin@lemon.test","password":ADMIN_PASSWORD})),
    )
    .await;
    let after = business_state(&db).await;
    assert_rollback("AUTH_LOGIN", before, after, status, &body);

    let before = business_state(&db).await;
    let (status, body) = call(app.clone(), "POST", "/api/v1/catalog/products", Some(&admin), Some(json!({"sku":"F01-CATALOG","barcode":"F01-CATALOG","name":"rollback","price":"1","currency":"HKD","unit":"件","custom_fields":{}}))).await;
    let after = business_state(&db).await;
    assert_rollback("CATALOG", before, after, status, &body);

    let before = business_state(&db).await;
    let (status, body) = call(app.clone(), "POST", "/api/v1/inventory/receipts", Some(&admin), Some(json!({"warehouse_id":warehouse,"product_id":product_id,"quantity":"1","unit_cost":"1"}))).await;
    let after = business_state(&db).await;
    assert_rollback("INVENTORY", before, after, status, &body);

    let input = json!({"store_id":store,"warehouse_id":warehouse,"currency":"HKD","client_id":null,"lines":[{"product_id":product_id,"quantity":"1","unit_price":"100.00","discount_amount":"0"}],"payment":{"method":"cash","account_id":cash_account,"client_id":null}});
    let before = business_state(&db).await;
    let (status, body) =
        call_idempotent(app.clone(), "/api/v1/pos/orders", &admin, "f01-pos", input).await;
    let after = business_state(&db).await;
    assert_rollback("POS", before, after, status, &body);

    let before = business_state(&db).await;
    let (status, body) = call(app.clone(), "POST", "/api/v1/plugins", Some(&admin), Some(json!({"name":"F01 plugin","endpoint_url":"https://plugin.lemon.test/hook","subscribed_events":["product.created"]}))).await;
    let after = business_state(&db).await;
    assert_rollback("PLUGINS", before, after, status, &body);

    let before = business_state(&db).await;
    let (status, body) = call(app.clone(), "POST", "/api/v1/purchasing/suppliers", Some(&admin), Some(json!({"code":"F01-SUP","name":"rollback","contact_name":"","phone":"","payment_terms":"COD"}))).await;
    let after = business_state(&db).await;
    assert_rollback("PURCHASING", before, after, status, &body);

    let before = business_state(&db).await;
    let (status, body) = call(
        app.clone(),
        "POST",
        "/api/v1/accounting/accounts",
        Some(&admin),
        Some(json!({"code":"9902","name":"rollback","account_type":"asset","parent_id":null})),
    )
    .await;
    let after = business_state(&db).await;
    assert_rollback("ACCOUNTING", before, after, status, &body);

    let before = business_state(&db).await;
    let csv =
        "sku,barcode,name,price,currency,unit\nF01-IMPORT,F01-IMPORT,rollback,1.0000,HKD,件\n";
    let (status, body) = call_bytes(
        app.clone(),
        "/api/v1/import-export/products/commit",
        &admin,
        "text/csv",
        csv,
    )
    .await;
    let after = business_state(&db).await;
    assert_rollback("IMPORT_EXPORT", before, after, status, &body);

    let before = business_state(&db).await;
    let (status, bytes) = get_raw(
        app.clone(),
        "/api/v1/import-export/products/export?format=csv&page=1&page_size=100",
        &admin,
    )
    .await;
    let after = business_state(&db).await;
    let body = json!(String::from_utf8_lossy(&bytes));
    assert_rollback("EXPORT", before, after, status, &body);
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn f04_password_flag_is_symmetric_and_empty_password_is_noop() {
    let (db, app, admin) = ee_fixture().await;
    let role = create_role(app.clone(), &admin, "F04 role").await;
    let employee = create_employee(app.clone(), &admin, &role, "f04-empty@lemon.test").await;
    let id = employee["id"].as_str().unwrap();
    let (status, body) = call(
        app.clone(),
        "PUT",
        &format!("/api/v1/identity/employees/{id}"),
        Some(&admin),
        Some(json!({
            "name":"Audit employee","email":employee["email"],"password":"",
            "role_id":employee["role_id"],"store_ids":[],"warehouse_ids":[],"is_active":true
        })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "empty password must be a no-op: {body}"
    );
    let (before, after) = latest_audit(&db, "identity.employee.updated", id).await;
    println!("F04_EMPTY before={before} after={after}");
    assert_eq!(before["password_changed"], false);
    assert_eq!(after["password_changed"], false);
    assert_eq!(before.get("password_hash"), None);
    assert_eq!(after.get("password_hash"), None);

    let old_hash = sqlx::query_scalar::<_, String>("select password_hash from users where id=$1")
        .bind(uuid::Uuid::parse_str(id).unwrap())
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let (status, body) = call(
        app,
        "PUT",
        &format!("/api/v1/identity/employees/{id}"),
        Some(&admin),
        Some(json!({"name":"Audit employee","email":employee["email"],"password":EMPLOYEE_PASSWORD,"role_id":employee["role_id"],"store_ids":[],"warehouse_ids":[],"is_active":true})),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "same password must be a no-op: {body}"
    );
    let new_hash = sqlx::query_scalar::<_, String>("select password_hash from users where id=$1")
        .bind(uuid::Uuid::parse_str(id).unwrap())
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(old_hash, new_hash);
    let (before, after) = latest_audit(&db, "identity.employee.updated", id).await;
    println!("F04_EQUIVALENT_NOOP before={before} after={after}");
    assert_eq!(before["password_changed"], false);
    assert_eq!(after["password_changed"], false);
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn f06_role_rename_audit_contains_every_cascaded_employee() {
    let (db, app, admin) = ee_fixture().await;
    let role = create_role(app.clone(), &admin, "F06 before").await;
    let first = create_employee(app.clone(), &admin, &role, "f06-a@lemon.test").await;
    let second = create_employee(app.clone(), &admin, &role, "f06-b@lemon.test").await;
    let role_id = role["id"].as_str().unwrap();
    let (status, body) = call(
        app,
        "PUT",
        &format!("/api/v1/identity/roles/{role_id}"),
        Some(&admin),
        Some(json!({"name":"F06 after","description":"audit rollout","permissions":["product:read"],"is_active":true})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_before, after) = latest_audit(&db, "identity.role.updated", role_id).await;
    println!("F06_CASCADE after={after}");
    let mut actual = after["affected_employee_ids"]
        .as_array()
        .expect("summary event must include affected employee ids")
        .iter()
        .map(|value| value.as_str().unwrap().to_string())
        .collect::<Vec<_>>();
    actual.sort();
    let mut expected = vec![
        first["id"].as_str().unwrap().to_string(),
        second["id"].as_str().unwrap().to_string(),
    ];
    expected.sort();
    assert_eq!(actual, expected);
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn f02_catalog_create_writes_full_in_transaction_audit() {
    let (db, app, admin) = ee_fixture().await;
    let (status, product) = call(
        app,
        "POST",
        "/api/v1/catalog/products",
        Some(&admin),
        Some(json!({"sku":"F02-CATALOG","barcode":"F02-CATALOG","name":"Catalog audit","price":"12.3400","currency":"HKD","unit":"件","custom_fields":{}})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{product}");
    let id = product["id"].as_str().unwrap();
    let (before, after) = latest_audit(&db, "catalog.product.created", id).await;
    println!("F02_CATALOG_CREATE before={before} after={after}");
    assert_eq!(before, json!({}));
    assert_eq!(after, product);
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn f02_every_catalog_write_has_before_after_audit() {
    let (db, app, admin) = ee_fixture().await;
    let field_input = json!({"entity":"product","key":"weight","label":"重量","field_type":"number","default_value":1.5,"required":false,"filterable":true,"showInPos":true,"enabled":true,"sort_order":3});
    let (status, field) = call(
        app.clone(),
        "POST",
        "/api/v1/catalog/custom-fields",
        Some(&admin),
        Some(field_input.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{field}");
    let field_id = field["id"].as_str().unwrap();
    assert_audit(
        &db,
        "catalog.custom_field.created",
        field_id,
        Some(&json!({})),
        Some(&field),
    )
    .await;

    let product = create_product(app.clone(), &admin, "CAT-ALL").await;
    let product_id = product["id"].as_str().unwrap();
    assert_audit(
        &db,
        "catalog.product.created",
        product_id,
        Some(&json!({})),
        Some(&product),
    )
    .await;
    let (status, client) = call(app.clone(), "POST", "/api/v1/catalog/clients", Some(&admin), Some(json!({"code":"CAT-CLIENT","name":"Catalog client","contact_name":"陳客","phone":"123","email":"cat@lemon.test","address":"HK","custom_fields":{}}))).await;
    assert_eq!(status, StatusCode::CREATED, "{client}");
    let client_id = client["id"].as_str().unwrap();
    assert_audit(
        &db,
        "catalog.client.created",
        client_id,
        Some(&json!({})),
        Some(&client),
    )
    .await;

    let (status, updated_field) = call(app.clone(), "PUT", &format!("/api/v1/catalog/custom-fields/{field_id}"), Some(&admin), Some(json!({"entity":"product","key":"weight","label":"重量（公斤）","field_type":"number","default_value":2,"required":false,"filterable":true,"showInPos":false,"enabled":true,"sort_order":4}))).await;
    assert_eq!(status, StatusCode::OK, "{updated_field}");
    assert_audit(
        &db,
        "catalog.custom_field.updated",
        field_id,
        Some(&field),
        Some(&updated_field),
    )
    .await;
    let (status, updated_product) = call(app.clone(), "PUT", &format!("/api/v1/catalog/products/{product_id}"), Some(&admin), Some(json!({"sku":"CAT-ALL","barcode":"CAT-ALL-BAR","name":"Catalog updated","price":"120.0000","currency":"HKD","unit":"件","custom_fields":{"weight":2},"is_active":true}))).await;
    assert_eq!(status, StatusCode::OK, "{updated_product}");
    let (product_before, _) = assert_audit(
        &db,
        "catalog.product.updated",
        product_id,
        None,
        Some(&updated_product),
    )
    .await;
    assert_eq!(product_before["custom_fields"], product["custom_fields"]);
    assert_eq!(product_before["price"], product["price"]);
    assert_audit(
        &db,
        "catalog.product.price_changed",
        product_id,
        Some(&product_before),
        Some(&updated_product),
    )
    .await;
    let (status, updated_client) = call(app.clone(), "PUT", &format!("/api/v1/catalog/clients/{client_id}"), Some(&admin), Some(json!({"code":"CAT-CLIENT","name":"Catalog client updated","contact_name":"李客","phone":"456","email":"cat@lemon.test","address":"Kowloon","custom_fields":{},"is_active":true}))).await;
    assert_eq!(status, StatusCode::OK, "{updated_client}");
    assert_audit(
        &db,
        "catalog.client.updated",
        client_id,
        Some(&client),
        Some(&updated_client),
    )
    .await;

    let (status, patched_product) = call(
        app.clone(),
        "PATCH",
        &format!("/api/v1/catalog/products/custom-fields/{product_id}"),
        Some(&admin),
        Some(json!({"custom_fields":{"weight":3}})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{patched_product}");
    assert_audit(
        &db,
        "catalog.product.updated",
        product_id,
        Some(&updated_product),
        Some(&patched_product),
    )
    .await;
    let (status, patched_client) = call(
        app.clone(),
        "PATCH",
        &format!("/api/v1/catalog/clients/{client_id}/custom-fields"),
        Some(&admin),
        Some(json!({"custom_fields":{}})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{patched_client}");
    assert_audit(
        &db,
        "catalog.client.updated",
        client_id,
        Some(&updated_client),
        Some(&patched_client),
    )
    .await;

    for (path, action, id, before) in [
        (
            format!("/api/v1/catalog/products/{product_id}"),
            "catalog.product.deleted",
            product_id,
            patched_product,
        ),
        (
            format!("/api/v1/catalog/clients/{client_id}"),
            "catalog.client.deleted",
            client_id,
            patched_client,
        ),
        (
            format!("/api/v1/catalog/custom-fields/{field_id}"),
            "catalog.custom_field.deleted",
            field_id,
            updated_field,
        ),
    ] {
        let (status, body) = call(app.clone(), "DELETE", &path, Some(&admin), None).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
        let (actual_before, _after) = assert_audit(&db, action, id, None, Some(&json!({}))).await;
        assert_eq!(actual_before["id"], before["id"]);
    }
    assert_no_sensitive_snapshots(&db).await;
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn f02_every_inventory_write_has_before_after_audit() {
    let (db, app, admin) = ee_fixture().await;
    let (_org, store, warehouse, _actor) = fixture_ids(&db).await;
    let product = create_product(app.clone(), &admin, "INV-ALL").await;
    let product_id = product["id"].as_str().unwrap();
    let second = create_warehouse(app.clone(), &admin, &store, "INV-W2").await;
    let second_id = second["id"].as_str().unwrap();

    let received = receipt(app.clone(), &admin, &warehouse, product_id, "100").await;
    assert_audit(
        &db,
        "inventory.receipt.created",
        received["id"].as_str().unwrap(),
        Some(&json!({})),
        Some(&received),
    )
    .await;
    let (status, issued) = call(
        app.clone(),
        "POST",
        "/api/v1/inventory/issues",
        Some(&admin),
        Some(json!({"warehouse_id":warehouse,"product_id":product_id,"quantity":"1"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{issued}");
    assert_audit(
        &db,
        "inventory.issue.created",
        issued["id"].as_str().unwrap(),
        Some(&json!({})),
        Some(&issued),
    )
    .await;

    let transfer_input = |key: &str, quantity: &str| json!({"source_warehouse_id":warehouse,"destination_warehouse_id":second_id,"idempotency_key":key,"lines":[{"product_id":product_id,"quantity":quantity}]});
    let (status, completed_draft) = call(
        app.clone(),
        "POST",
        "/api/v1/inventory/transfers",
        Some(&admin),
        Some(transfer_input("inv-complete", "2")),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{completed_draft}");
    let complete_id = completed_draft["id"].as_str().unwrap();
    assert_audit(
        &db,
        "inventory.transfer.created",
        complete_id,
        Some(&json!({})),
        Some(&completed_draft),
    )
    .await;
    let (status, completed) = call(
        app.clone(),
        "POST",
        &format!("/api/v1/inventory/transfers/{complete_id}/complete"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{completed}");
    assert_audit(
        &db,
        "inventory.transfer.completed",
        complete_id,
        Some(&completed_draft),
        Some(&completed),
    )
    .await;
    let (status, cancelled_draft) = call(
        app.clone(),
        "POST",
        "/api/v1/inventory/transfers",
        Some(&admin),
        Some(transfer_input("inv-cancel", "1")),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{cancelled_draft}");
    let cancel_id = cancelled_draft["id"].as_str().unwrap();
    let (status, cancelled) = call(
        app.clone(),
        "POST",
        &format!("/api/v1/inventory/transfers/{cancel_id}/cancel"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{cancelled}");
    assert_audit(
        &db,
        "inventory.transfer.cancelled",
        cancel_id,
        Some(&cancelled_draft),
        Some(&cancelled),
    )
    .await;

    let take_input = |key: &str| json!({"warehouse_id":warehouse,"idempotency_key":key,"lines":[{"product_id":product_id,"actual_quantity":"97"}]});
    let (status, take) = call(
        app.clone(),
        "POST",
        "/api/v1/inventory/stock-takes",
        Some(&admin),
        Some(take_input("inv-take-approve")),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{take}");
    let take_id = take["id"].as_str().unwrap();
    assert_audit(
        &db,
        "inventory.stock_take.created",
        take_id,
        Some(&json!({})),
        Some(&take),
    )
    .await;
    let (status, submitted) = call(
        app.clone(),
        "POST",
        &format!("/api/v1/inventory/stock-takes/{take_id}/submit"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{submitted}");
    assert_audit(
        &db,
        "inventory.stock_take.submitted",
        take_id,
        Some(&take),
        Some(&submitted),
    )
    .await;
    let (status, approved) = call(
        app.clone(),
        "POST",
        &format!("/api/v1/inventory/stock-takes/{take_id}/approve"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{approved}");
    assert_audit(
        &db,
        "inventory.stock_take.approved",
        take_id,
        Some(&submitted),
        Some(&approved),
    )
    .await;
    let (status, cancel_take) = call(
        app.clone(),
        "POST",
        "/api/v1/inventory/stock-takes",
        Some(&admin),
        Some(take_input("inv-take-cancel")),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{cancel_take}");
    let cancel_take_id = cancel_take["id"].as_str().unwrap();
    let (status, cancelled_take) = call(
        app.clone(),
        "POST",
        &format!("/api/v1/inventory/stock-takes/{cancel_take_id}/cancel"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{cancelled_take}");
    assert_audit(
        &db,
        "inventory.stock_take.cancelled",
        cancel_take_id,
        Some(&cancel_take),
        Some(&cancelled_take),
    )
    .await;
    assert_no_sensitive_snapshots(&db).await;
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn f02_every_pos_write_has_before_after_audit() {
    let (db, app, admin) = ee_fixture().await;
    let (_org, store, warehouse, _actor) = fixture_ids(&db).await;
    let product = create_product(app.clone(), &admin, "POS-ALL").await;
    let product_id = product["id"].as_str().unwrap();
    receipt(app.clone(), &admin, &warehouse, product_id, "20").await;
    let cash_account =
        sqlx::query_scalar::<_, String>("select id::text from accounts where code='1001'")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let input = json!({"store_id":store,"warehouse_id":warehouse,"currency":"HKD","client_id":null,"lines":[{"product_id":product_id,"quantity":"1","unit_price":"100.00","discount_amount":"0"}],"payment":{"method":"cash","account_id":cash_account,"client_id":null}});

    let (status, direct) = call_idempotent(
        app.clone(),
        "/api/v1/pos/checkout",
        &admin,
        "pos-direct",
        input.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{direct}");
    let direct_id = direct["id"].as_str().unwrap();
    assert_audit(
        &db,
        "pos.checkout.completed",
        direct_id,
        Some(&json!({})),
        Some(&direct),
    )
    .await;
    let (status, cancel_pending) = call_idempotent(
        app.clone(),
        "/api/v1/pos/orders",
        &admin,
        "pos-cancel",
        input.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{cancel_pending}");
    let cancel_id = cancel_pending["id"].as_str().unwrap();
    assert_audit(
        &db,
        "pos.order.created",
        cancel_id,
        Some(&json!({})),
        Some(&cancel_pending),
    )
    .await;
    let (status, cancelled) = call(
        app.clone(),
        "POST",
        &format!("/api/v1/pos/orders/{cancel_id}/cancel"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{cancelled}");
    assert_audit(
        &db,
        "pos.order.cancelled",
        cancel_id,
        Some(&cancel_pending),
        Some(&cancelled),
    )
    .await;
    let (status, complete_pending) = call_idempotent(
        app.clone(),
        "/api/v1/pos/orders",
        &admin,
        "pos-complete",
        input.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{complete_pending}");
    let complete_id = complete_pending["id"].as_str().unwrap();
    let (status, completed) = call_idempotent(
        app.clone(),
        &format!("/api/v1/pos/orders/{complete_id}/checkout"),
        &admin,
        "pos-complete",
        json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{completed}");
    assert_audit(
        &db,
        "pos.order.completed",
        complete_id,
        Some(&complete_pending),
        Some(&completed),
    )
    .await;

    let line_id = direct["lines"][0]["id"].as_str().unwrap();
    let (status, returned) = call_idempotent(
        app.clone(),
        &format!("/api/v1/pos/orders/{direct_id}/returns"),
        &admin,
        "pos-refund",
        json!({"lines":[{"original_line_id":line_id,"quantity":"1"}]}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{returned}");
    assert_audit(
        &db,
        "pos.return.completed",
        returned["id"].as_str().unwrap(),
        Some(&direct),
        Some(&returned),
    )
    .await;
    assert_no_sensitive_snapshots(&db).await;
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn f02_every_purchasing_write_has_before_after_audit() {
    let (db, app, admin) = ee_fixture().await;
    let (_org, _store, warehouse, _actor) = fixture_ids(&db).await;
    let product = create_product(app.clone(), &admin, "PO-ALL").await;
    let product_id = product["id"].as_str().unwrap();
    let supplier_input = json!({"code":"PO-SUP","name":"採購供應商","contact_name":"陳採購","phone":"123","payment_terms":"NET30"});
    let (status, supplier) = call(
        app.clone(),
        "POST",
        "/api/v1/purchasing/suppliers",
        Some(&admin),
        Some(supplier_input),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{supplier}");
    let supplier_id = supplier["id"].as_str().unwrap();
    assert_audit(
        &db,
        "purchasing.supplier.created",
        supplier_id,
        Some(&json!({})),
        Some(&supplier),
    )
    .await;
    let (status, updated_supplier) = call(app.clone(), "PUT", &format!("/api/v1/purchasing/suppliers/{supplier_id}"), Some(&admin), Some(json!({"name":"採購供應商（更新）","contact_name":"李採購","phone":"456","payment_terms":"NET60","is_active":true}))).await;
    assert_eq!(status, StatusCode::OK, "{updated_supplier}");
    assert_audit(
        &db,
        "purchasing.supplier.updated",
        supplier_id,
        Some(&supplier),
        Some(&updated_supplier),
    )
    .await;
    let (status, deleted_supplier) = call(app.clone(), "POST", "/api/v1/purchasing/suppliers", Some(&admin), Some(json!({"code":"PO-DELETE","name":"可刪供應商","contact_name":"","phone":"","payment_terms":"COD"}))).await;
    assert_eq!(status, StatusCode::CREATED, "{deleted_supplier}");
    let delete_id = deleted_supplier["id"].as_str().unwrap();
    let (status, body) = call(
        app.clone(),
        "DELETE",
        &format!("/api/v1/purchasing/suppliers/{delete_id}"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert_audit(
        &db,
        "purchasing.supplier.deleted",
        delete_id,
        Some(&deleted_supplier),
        Some(&json!({})),
    )
    .await;

    let receive_input = json!({"supplier_id":supplier_id,"warehouse_id":warehouse,"currency":"HKD","paid_method":"payable","lines":[{"product_id":product_id,"quantity":"5","unit_cost":"12.5000"}]});
    let (status, order) = call_idempotent(
        app.clone(),
        "/api/v1/purchasing/purchase-orders",
        &admin,
        "po-receive",
        receive_input,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    let order_id = order["id"].as_str().unwrap();
    assert_audit(
        &db,
        "purchase.received",
        order_id,
        Some(&json!({})),
        Some(&order),
    )
    .await;
    let line_id = order["lines"][0]["id"].as_str().unwrap();
    let (status, returned) = call_idempotent(
        app.clone(),
        &format!("/api/v1/purchasing/purchase-orders/{order_id}/returns"),
        &admin,
        "po-return",
        json!({"lines":[{"original_line_id":line_id,"quantity":"1"}]}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{returned}");
    assert_audit(
        &db,
        "purchase.returned",
        returned["id"].as_str().unwrap(),
        Some(&order),
        Some(&returned),
    )
    .await;
    assert_no_sensitive_snapshots(&db).await;
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn f02_accounting_master_and_every_journal_have_atomic_audit() {
    let (db, app, admin) = ee_fixture().await;
    let (status, account) = call(app.clone(), "POST", "/api/v1/accounting/accounts", Some(&admin), Some(json!({"code":"9901","name":"審計自訂科目","account_type":"asset","parent_id":null,"requires_party_type":null}))).await;
    assert_eq!(status, StatusCode::CREATED, "{account}");
    let account_id = account["id"].as_str().unwrap();
    assert_audit(
        &db,
        "accounting.account.created",
        account_id,
        Some(&json!({})),
        Some(&account),
    )
    .await;
    let (status, updated) = call(
        app.clone(),
        "PUT",
        &format!("/api/v1/accounting/accounts/{account_id}"),
        Some(&admin),
        Some(json!({"is_active":false})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_audit(
        &db,
        "accounting.account.updated",
        account_id,
        Some(&account),
        Some(&updated),
    )
    .await;
    let (status, body) = call(
        app.clone(),
        "DELETE",
        &format!("/api/v1/accounting/accounts/{account_id}"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert_audit(
        &db,
        "accounting.account.deleted",
        account_id,
        Some(&updated),
        Some(&json!({})),
    )
    .await;

    let posting = json!({"entry_date":"2026-01-15","memo":"audit rollout journal","source_type":"manual","source_id":null,"base_currency":"HKD","orig_currency":null,"exchange_rate":null,"lines":[{"account_code":"1001","side":"debit","amount":"100.25","party_type":null,"party_id":null,"party_name":null},{"account_code":"4001","side":"credit","amount":"100.25","party_type":null,"party_id":null,"party_name":null}]});
    let (status, journal) = call_idempotent(
        app.clone(),
        "/api/v1/accounting/journals",
        &admin,
        "audit-journal",
        posting,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{journal}");
    let journal_id = journal["id"].as_str().unwrap();
    let (before, after) = assert_audit(
        &db,
        "accounting.journal.posted",
        journal_id,
        Some(&json!({})),
        None,
    )
    .await;
    assert_eq!(after["id"], journal["id"]);
    assert_eq!(after["lines"].as_array().unwrap().len(), 2);
    println!("JOURNAL_TRIGGER before={before} after={after}");
    let (status, reversal) = call_idempotent(
        app.clone(),
        &format!("/api/v1/accounting/journals/{journal_id}/reverse"),
        &admin,
        "audit-reversal",
        json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{reversal}");
    let reversal_id = reversal["id"].as_str().unwrap();
    let (_, reversal_after) = assert_audit(
        &db,
        "accounting.journal.posted",
        reversal_id,
        Some(&json!({})),
        None,
    )
    .await;
    assert_eq!(reversal_after["reversal_of_entry_id"], journal["id"]);
    assert_no_sensitive_snapshots(&db).await;
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn f02_every_plugin_write_has_safe_before_after_audit() {
    let (db, app, admin) = ee_fixture().await;
    let (organization_id, _store, _warehouse, _actor) = fixture_ids(&db).await;
    create_product(app.clone(), &admin, "PLUGIN-EVENT-A").await;
    create_product(app.clone(), &admin, "PLUGIN-EVENT-B").await;
    let (status, created) = call(app.clone(), "POST", "/api/v1/plugins", Some(&admin), Some(json!({"name":"Audit plugin","endpoint_url":"https://plugin.lemon.test/hook","subscribed_events":["product.created"]}))).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let plugin = created["plugin"].clone();
    let plugin_id = plugin["id"].as_str().unwrap();
    assert_audit(
        &db,
        "plugins.plugin.registered",
        plugin_id,
        Some(&json!({})),
        Some(&plugin),
    )
    .await;
    let (status, updated) = call(app.clone(), "PUT", &format!("/api/v1/plugins/{plugin_id}"), Some(&admin), Some(json!({"name":"Audit plugin updated","endpoint_url":"https://plugin.lemon.test/hook","subscribed_events":["product.created"],"is_active":true}))).await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_audit(
        &db,
        "plugins.plugin.updated",
        plugin_id,
        Some(&plugin),
        Some(&updated),
    )
    .await;
    let expires = (chrono::Utc::now() + chrono::Duration::days(1)).to_rfc3339();
    let (status, token) = call(
        app.clone(),
        "POST",
        &format!("/api/v1/plugins/{plugin_id}/tokens"),
        Some(&admin),
        Some(json!({"scopes":["catalog:custom_fields:write"],"expires_at":expires})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{token}");
    let token_model = token["token"].clone();
    let token_id = token_model["id"].as_str().unwrap();
    assert_audit(
        &db,
        "plugins.token.created",
        token_id,
        Some(&json!({})),
        Some(&token_model),
    )
    .await;
    let (status, body) = call(
        app.clone(),
        "DELETE",
        &format!("/api/v1/plugins/{plugin_id}/tokens/{token_id}"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (_, revoked_after) = assert_audit(
        &db,
        "plugins.token.revoked",
        token_id,
        Some(&token_model),
        None,
    )
    .await;
    assert!(revoked_after["revoked_at"].is_string());

    let events = sqlx::query_as::<_, (uuid::Uuid, String, chrono::DateTime<chrono::Utc>, Option<uuid::Uuid>, Option<uuid::Uuid>, Value)>("select event_id,event_type,occurred_at,store_id,actor_id,payload from outbox_events where event_type='product.created' order by occurred_at,event_id")
        .fetch_all(&db.pool)
        .await
        .unwrap();
    assert_eq!(events.len(), 2);
    let organization_id = uuid::Uuid::parse_str(&organization_id).unwrap();
    let plugin_uuid = uuid::Uuid::parse_str(plugin_id).unwrap();
    let mut delivery_ids = Vec::new();
    for (event_id, event_type, occurred_at, store_id, actor_id, payload) in events {
        let raw_body = lt_plugins::events::webhook_envelope(
            event_id,
            &event_type,
            organization_id,
            &occurred_at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            store_id,
            actor_id,
            payload,
        )
        .unwrap()
        .to_string();
        let delivery_id =
            sqlx::query_scalar::<_, uuid::Uuid>("select plugin_insert_delivery($1,$2,$3,'',now())")
                .bind(event_id)
                .bind(plugin_uuid)
                .bind(raw_body)
                .fetch_one(&db.pool)
                .await
                .unwrap();
        for attempt in 0..3 {
            let claim_token = sqlx::query_scalar::<_, uuid::Uuid>(
                "select claim_token from plugin_claim_deliveries(100) where id=$1",
            )
            .bind(delivery_id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
            sqlx::query("select plugin_complete_attempt($1,500,'forced test failure',1,60,3)")
                .bind(claim_token)
                .execute(&db.pool)
                .await
                .unwrap();
            if attempt < 2 {
                sqlx::query("select plugin_schedule_retry($1,now())")
                    .bind(delivery_id)
                    .execute(&db.pool)
                    .await
                    .unwrap();
            }
        }
        delivery_ids.push(delivery_id);
    }
    let (status, resent) = call(
        app.clone(),
        "POST",
        &format!("/api/v1/webhooks/deliveries/{}/resend", delivery_ids[0]),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{resent}");
    let (resent_before, resent_after) = assert_audit(
        &db,
        "plugins.delivery.resent",
        &delivery_ids[0].to_string(),
        None,
        None,
    )
    .await;
    assert_eq!(resent_before["resend_count"], 0);
    assert_eq!(resent_after["resend_count"], 1);
    assert_eq!(resent_after.get("signature"), None);
    let (status, batch) = call(
        app.clone(),
        "POST",
        "/api/v1/webhooks/deliveries/resend-batch",
        Some(&admin),
        Some(json!({"ids":[delivery_ids[1]]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{batch}");
    let (_, batch_after) = assert_audit(
        &db,
        "plugins.delivery.resent",
        &delivery_ids[1].to_string(),
        None,
        None,
    )
    .await;
    assert_eq!(batch_after["resend_count"], 1);
    let (status, body) = call(
        app.clone(),
        "DELETE",
        &format!("/api/v1/plugins/{plugin_id}"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert_audit(
        &db,
        "plugins.plugin.deleted",
        plugin_id,
        Some(&updated),
        Some(&json!({})),
    )
    .await;
    assert_no_sensitive_snapshots(&db).await;
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn td_au1_f02_setup_import_and_export_have_exactly_one_in_transaction_audit() {
    for (path, forbidden) in [
        (
            concat!(env!("CARGO_MANIFEST_DIR"), "/src/routes/import_export.rs"),
            "state.audit_hook.record",
        ),
        (
            concat!(env!("CARGO_MANIFEST_DIR"), "/src/state.rs"),
            "pub audit_hook:",
        ),
        (
            concat!(env!("CARGO_MANIFEST_DIR"), "/src/state.rs"),
            "with_audit_hook",
        ),
        (
            concat!(env!("CARGO_MANIFEST_DIR"), "/../lt-enterprise/src/audit.rs"),
            "pub trait AuditHook",
        ),
        (
            concat!(env!("CARGO_MANIFEST_DIR"), "/../lt-enterprise/src/audit.rs"),
            "pub struct CeAuditHook",
        ),
    ] {
        let source = std::fs::read_to_string(path).unwrap();
        assert!(
            !source.contains(forbidden),
            "TD-AU1: {path} still contains `{forbidden}`; keep audit writes on AsyncAuditHook::record_in_transaction only"
        );
    }

    let (db, app, admin) = ee_fixture().await;
    let (organization_id, _store, _warehouse, _actor) = fixture_ids(&db).await;
    let (_, setup_after) = assert_audit(
        &db,
        "setup.initialized",
        &organization_id,
        Some(&json!({})),
        None,
    )
    .await;
    assert_eq!(setup_after["organization"]["id"], organization_id);
    assert_eq!(setup_after["admin"].get("password"), None);

    let csv =
        "sku,barcode,name,price,currency,unit\nIMPORT-ALL,IMPORT-ALL-BAR,匯入商品,10.0000,HKD,件\n";
    let (status, report) = call_bytes(
        app.clone(),
        "/api/v1/import-export/products/commit",
        &admin,
        "text/csv",
        csv,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["imported_rows"], 1);
    assert_exactly_one_audit(&db, "catalog.import.completed", &organization_id).await;
    let (_, import_after) = assert_audit(
        &db,
        "catalog.import.completed",
        &organization_id,
        Some(&json!({})),
        None,
    )
    .await;
    assert_eq!(import_after["dataset"], "products");
    assert_eq!(import_after["imported_rows"], 1);
    assert!(import_after["batch_id"].is_string());

    let (status, bytes) = get_raw(
        app.clone(),
        "/api/v1/import-export/products/export?format=csv&page=1&page_size=100",
        &admin,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    assert!(String::from_utf8_lossy(&bytes).contains("IMPORT-ALL"));
    assert_exactly_one_audit(&db, "catalog.export.completed", &organization_id).await;
    let (_, export_after) = assert_audit(
        &db,
        "catalog.export.completed",
        &organization_id,
        Some(&json!({})),
        None,
    )
    .await;
    assert_eq!(export_after["dataset"], "products");
    assert_eq!(export_after["format"], "csv");
    assert_no_sensitive_snapshots(&db).await;
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn f07_scope_check_and_cancel_share_one_locked_snapshot() {
    let (db, app, admin) = ee_fixture().await;
    let (_org, store, source, _actor) = fixture_ids(&db).await;
    let product = create_product(app.clone(), &admin, "F07-TOCTOU").await;
    let second = create_warehouse(app.clone(), &admin, &store, "F07-W2").await;
    let (status, transfer) = call(app.clone(), "POST", "/api/v1/inventory/transfers", Some(&admin), Some(json!({"source_warehouse_id":source,"destination_warehouse_id":second["id"],"idempotency_key":"f07-transfer","lines":[{"product_id":product["id"],"quantity":"1"}]}))).await;
    assert_eq!(status, StatusCode::CREATED, "{transfer}");
    let id = uuid::Uuid::parse_str(transfer["id"].as_str().unwrap()).unwrap();

    let mut competing = db.pool.begin().await.unwrap();
    let locked: uuid::Uuid =
        sqlx::query_scalar("select id from stock_transfers where id=$1 for update")
            .bind(id)
            .fetch_one(&mut *competing)
            .await
            .unwrap();
    assert_eq!(locked, id);
    let request_app = app.clone();
    let request_admin = admin.clone();
    let request = tokio::spawn(async move {
        call(
            request_app,
            "POST",
            &format!("/api/v1/inventory/transfers/{id}/cancel"),
            Some(&request_admin),
            None,
        )
        .await
    });
    let mut observed_lock = false;
    for _ in 0..200 {
        let blocked: i64 = sqlx::query_scalar("select count(*) from pg_stat_activity where datname=current_database() and pid<>pg_backend_pid() and wait_event_type='Lock' and query like '%stock_transfers%'")
            .fetch_one(&db.pool)
            .await
            .unwrap();
        if blocked > 0 {
            observed_lock = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert!(
        observed_lock,
        "cancel API must wait for the transfer row lock"
    );
    sqlx::query("select set_stock_transfer_status($1,'cancelled')")
        .bind(id)
        .execute(&mut *competing)
        .await
        .unwrap();
    competing.commit().await.unwrap();
    let (status, body) = tokio::time::timeout(std::time::Duration::from_secs(10), request)
        .await
        .expect("cancel must finish after competing commit")
        .unwrap();
    assert_eq!(status, StatusCode::OK, "{body}");
    let (before, after) = assert_audit(
        &db,
        "inventory.transfer.cancelled",
        &id.to_string(),
        None,
        None,
    )
    .await;
    println!(
        "F07_TOCTOU before_status={} expected=cancelled after_status={}",
        before["status"], after["status"]
    );
    assert_eq!(before["status"], "cancelled");
    assert_eq!(after["status"], "cancelled");
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn f02_enterprise_license_import_has_safe_audit() {
    let db = common::TestDb::new().await;
    let keys = lt_enterprise::ee::LicenseKeypair::generate();
    let now = chrono::Utc::now();
    let payload = |id: String| lt_enterprise::ee::LicensePayload {
        version: 1,
        tier: "EE".into(),
        features: ["offline_license".to_string(), "audit_log".to_string()]
            .into_iter()
            .collect(),
        organization: "Audit Rollout".into(),
        issued_at: now - chrono::Duration::days(1),
        expires_at: now + chrono::Duration::days(30),
        license_id: id,
    };
    let initial = lt_enterprise::ee::issue_license(
        &keys,
        &payload(format!("LIC-INITIAL-{}", uuid::Uuid::new_v4())),
    )
    .unwrap();
    let runtime = lt_enterprise::ee::EnterpriseRuntime::new(
        db.pool.clone(),
        keys.public_key_base64(),
        Some(&initial),
        14,
    );
    let state = db
        .app_state()
        .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
    let app = lt_api::build_router_with(state);
    let admin = setup_admin(app.clone()).await;
    let (organization_id, _store, _warehouse, _actor) = fixture_ids(&db).await;
    let license = lt_enterprise::ee::issue_license(
        &keys,
        &payload(format!("LIC-ROLLOUT-{}", uuid::Uuid::new_v4())),
    )
    .unwrap();
    let (status, body) = call(
        app.clone(),
        "POST",
        "/api/v1/enterprise/license",
        Some(&admin),
        Some(json!({"license":license})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, after) = assert_audit(
        &db,
        "enterprise.license.imported",
        &organization_id,
        Some(&json!({})),
        None,
    )
    .await;
    assert_eq!(after["verified"], true);
    assert_eq!(after["status"]["tier"], "EE");
    assert_no_sensitive_snapshots(&db).await;
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn f02_auth_login_and_refresh_share_transaction_with_audit() {
    let (db, app, admin) = ee_fixture().await;
    let (_org, _store, _warehouse, actor) = fixture_ids(&db).await;
    let (status, login) = call(
        app.clone(),
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({"email":"admin@lemon.test","password":ADMIN_PASSWORD})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{login}");
    let (_, login_after) = assert_audit(&db, "auth.login", &actor, Some(&json!({})), None).await;
    assert_eq!(login_after["email"], "admin@lemon.test");
    let (status, refreshed) = call(
        app.clone(),
        "POST",
        "/api/v1/auth/refresh",
        None,
        Some(json!({"refresh_token":login["refresh_token"]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{refreshed}");
    let (_, refresh_after) =
        assert_audit(&db, "auth.refreshed", &actor, Some(&json!({})), None).await;
    assert_eq!(refresh_after["email"], "admin@lemon.test");
    let (status, _) = call(
        app.clone(),
        "POST",
        "/api/v1/auth/refresh",
        None,
        Some(json!({"refresh_token":login["refresh_token"]})),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    drop(admin);
    assert_no_sensitive_snapshots(&db).await;
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn f04_real_password_change_sets_both_flags_without_hash_material() {
    let (db, app, admin) = ee_fixture().await;
    let role = create_role(app.clone(), &admin, "F04 real role").await;
    let employee = create_employee(app.clone(), &admin, &role, "f04-real@lemon.test").await;
    let id = employee["id"].as_str().unwrap();
    let old_hash = sqlx::query_scalar::<_, String>("select password_hash from users where id=$1")
        .bind(uuid::Uuid::parse_str(id).unwrap())
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let (status, body) = call(
        app,
        "PUT",
        &format!("/api/v1/identity/employees/{id}"),
        Some(&admin),
        Some(json!({"name":"Audit employee","email":employee["email"],"password":"New-Passw0rd!2026","role_id":employee["role_id"],"store_ids":[],"warehouse_ids":[],"is_active":true})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let new_hash = sqlx::query_scalar::<_, String>("select password_hash from users where id=$1")
        .bind(uuid::Uuid::parse_str(id).unwrap())
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_ne!(old_hash, new_hash);
    let (before, after) = assert_audit(&db, "identity.employee.updated", id, None, None).await;
    assert_eq!(before["password_changed"], true);
    assert_eq!(after["password_changed"], true);
    assert_no_sensitive_snapshots(&db).await;
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn f05_hard_deleted_role_still_requires_snapshot_organization_match() {
    let (db, _app, admin) = ee_fixture().await;
    let (organization_id, _store_id, _warehouse_id, actor_id) = fixture_ids(&db).await;
    let role_id = uuid::Uuid::new_v4();
    let source_ip = "203.0.113.5";
    let attestation = lt_enterprise::ee::audit_attestation(
        "m08-integration-audit-secret-0123456789abcdef",
        &organization_id,
        &actor_id,
        "identity.role.deleted",
        "role",
        &role_id.to_string(),
        source_ip,
    );
    let actor_email: String = sqlx::query_scalar("select email from users where id=$1")
        .bind(uuid::Uuid::parse_str(&actor_id).unwrap())
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let payload = json!({
        "organization_id":organization_id,
        "actor_id":actor_id,
        "actor_email":actor_email,
        "source_ip":source_ip,
        "action":"identity.role.deleted",
        "entity_type":"role",
        "entity_id":role_id,
        "before_snapshot":{"id":role_id,"organization_id":uuid::Uuid::new_v4()},
        "after_snapshot":{},
        "attestation":attestation,
    });
    let error = sqlx::query("select append_audit_log($1::jsonb)")
        .bind(payload)
        .execute(&db.pool)
        .await
        .unwrap_err();
    println!("F05_CROSS_ORG error={error}");
    assert!(error
        .to_string()
        .contains("audit entity does not match action and organization"));
    let rows: i64 = sqlx::query_scalar(
        "select count(*) from audit_logs where action='identity.role.deleted' and entity_id=$1",
    )
    .bind(role_id.to_string())
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(rows, 0);
    drop(admin);
    db.teardown().await;
}
