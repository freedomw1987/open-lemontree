//! TD-A1／TD-A2：identity 全寫入審計、原子 rollback 與交易內 before snapshot。

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use serde_json::{json, Value};
#[cfg(feature = "ee")]
use uuid::Uuid;

const PASSWORD: &str = "Audit-Clerk-Passw0rd!2026";
const ADMIN_PASSWORD: &str = "Str0ng-Passw0rd!2026";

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

async fn login(app: Router, email: &str, password: &str) -> String {
    let (status, body) = call(
        app,
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({"email":email,"password":password})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "login {email}: {body}");
    body["token"].as_str().unwrap().to_string()
}

async fn setup_admin(app: Router) -> String {
    let (status, body) = common::send_json(
        app.clone(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "setup: {body}");
    login(app, "admin@lemon.test", ADMIN_PASSWORD).await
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
            organization: "TD Audit Hardening".into(),
            issued_at: now - Duration::days(1),
            expires_at: now + Duration::days(30),
            license_id: format!("LIC-TD-A1-{}", Uuid::new_v4()),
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

async fn create_role(app: Router, admin: &str, name: &str) -> Value {
    let (status, body) = call(
        app,
        "POST",
        "/api/v1/identity/roles",
        Some(admin),
        Some(json!({"name":name,"description":"TD-A1 role","permissions":["product:read"]})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create role: {body}");
    body
}

async fn create_employee(app: Router, admin: &str, role_id: &str, email: &str) -> Value {
    let (status, body) = call(
        app,
        "POST",
        "/api/v1/identity/employees",
        Some(admin),
        Some(json!({
            "name":"TD-A1 employee","email":email,"password":PASSWORD,
            "role_id":role_id,"store_ids":[],"warehouse_ids":[]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create employee: {body}");
    body
}

async fn create_store(app: Router, admin: &str, code: &str) -> Value {
    let (status, body) = call(
        app,
        "POST",
        "/api/v1/identity/stores",
        Some(admin),
        Some(json!({"code":code,"name":"TD-A1 store"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create store: {body}");
    body
}

async fn create_warehouse(app: Router, admin: &str, store_id: &str, code: &str) -> Value {
    let (status, body) = call(
        app,
        "POST",
        "/api/v1/identity/warehouses",
        Some(admin),
        Some(json!({
            "store_id":store_id,"code":code,"name":"TD-A1 warehouse",
            "is_default":false,"allow_negative_stock":false
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create warehouse: {body}");
    body
}

#[cfg(feature = "ee")]
fn entity_id(model: &Value) -> Uuid {
    Uuid::parse_str(model["id"].as_str().unwrap()).unwrap()
}

#[cfg(feature = "ee")]
async fn audit_row(db: &common::TestDb, action: &str, id: Uuid) -> (Value, Value) {
    let rows: Vec<(Value, Value)> = sqlx::query_as(
        "select before_snapshot,after_snapshot from audit_logs where action=$1 and entity_id=$2",
    )
    .bind(action)
    .bind(id.to_string())
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(rows.len(), 1, "{action} 必須恰好一行審計：{rows:?}");
    let (before, after) = rows.into_iter().next().unwrap();
    let serialized = format!("{before}{after}");
    let password_hash_hits = serialized.matches("password_hash").count();
    let token_hits = serialized.to_lowercase().matches("token").count();
    let argon2_hits = serialized.to_lowercase().matches("argon2").count();
    let plaintext_hits =
        serialized.matches(PASSWORD).count() + serialized.matches(ADMIN_PASSWORD).count();
    println!(
        "AUDIT_SQL action={action} entity_id={id} before={before} after={after} password_hash_hits={password_hash_hits} token_hits={token_hits} argon2_hits={argon2_hits} plaintext_hits={plaintext_hits}"
    );
    assert_eq!(password_hash_hits, 0);
    assert_eq!(token_hits, 0);
    assert_eq!(argon2_hits, 0);
    assert_eq!(plaintext_hits, 0);
    (before, after)
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn td_a1_role_create_writes_safe_before_after_audit() {
    let (db, app, admin) = ee_fixture().await;
    let role = create_role(app, &admin, "TD-A1 role create").await;
    let (before, after) = audit_row(&db, "identity.role.created", entity_id(&role)).await;
    assert_eq!(before, json!({}));
    assert_eq!(after, role);
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn td_a1_role_update_writes_safe_before_after_audit() {
    let (db, app, admin) = ee_fixture().await;
    let role = create_role(app.clone(), &admin, "TD-A1 role before").await;
    let (status, updated) = call(
        app,
        "PUT",
        &format!("/api/v1/identity/roles/{}", role["id"].as_str().unwrap()),
        Some(&admin),
        Some(json!({"name":"TD-A1 role after","description":"changed","permissions":["product:read","product:write"],"is_active":true})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    let (before, after) = audit_row(&db, "identity.role.updated", entity_id(&role)).await;
    let mut expected_after = updated.clone();
    expected_after["affected_employee_ids"] = json!([]);
    assert_eq!(before, role);
    assert_eq!(after, expected_after);
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn td_a1_role_delete_writes_safe_before_after_audit() {
    let (db, app, admin) = ee_fixture().await;
    let role = create_role(app.clone(), &admin, "TD-A1 role delete").await;
    let (status, body) = call(
        app,
        "DELETE",
        &format!("/api/v1/identity/roles/{}", role["id"].as_str().unwrap()),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (before, after) = audit_row(&db, "identity.role.deleted", entity_id(&role)).await;
    let organization_id = sqlx::query_scalar::<_, String>(
        "select organization_id::text from users where email='admin@lemon.test'",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let mut expected_before = role.clone();
    expected_before["organization_id"] = json!(organization_id);
    assert_eq!(before, expected_before);
    assert_eq!(after, json!({}));
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn td_a1_employee_create_writes_safe_before_after_audit() {
    let (db, app, admin) = ee_fixture().await;
    let role = create_role(app.clone(), &admin, "TD-A1 employee create role").await;
    let employee = create_employee(
        app,
        &admin,
        role["id"].as_str().unwrap(),
        "td-a1-employee-create@lemon.test",
    )
    .await;
    let (before, after) = audit_row(&db, "identity.employee.created", entity_id(&employee)).await;
    assert_eq!(before, json!({}));
    assert_eq!(after, employee);
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn td_a1_employee_update_writes_safe_before_after_audit() {
    let (db, app, admin) = ee_fixture().await;
    let role = create_role(app.clone(), &admin, "TD-A1 employee update role").await;
    let employee = create_employee(
        app.clone(),
        &admin,
        role["id"].as_str().unwrap(),
        "td-a1-employee-update@lemon.test",
    )
    .await;
    let (status, updated) = call(
        app,
        "PUT",
        &format!(
            "/api/v1/identity/employees/{}",
            employee["id"].as_str().unwrap()
        ),
        Some(&admin),
        Some(json!({
            "name":"TD-A1 employee after","email":employee["email"],"role_id":employee["role_id"],
            "store_ids":[],"warehouse_ids":[],"is_active":true
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    let (before, after) = audit_row(&db, "identity.employee.updated", entity_id(&employee)).await;
    let mut expected = updated.clone();
    expected["password_changed"] = json!(false);
    let mut expected_before = employee.clone();
    expected_before["password_changed"] = json!(false);
    assert_eq!(before, expected_before);
    assert_eq!(after, expected);
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn td_a1_employee_delete_writes_safe_before_after_audit() {
    let (db, app, admin) = ee_fixture().await;
    let role = create_role(app.clone(), &admin, "TD-A1 employee delete role").await;
    let employee = create_employee(
        app.clone(),
        &admin,
        role["id"].as_str().unwrap(),
        "td-a1-employee-delete@lemon.test",
    )
    .await;
    let (status, body) = call(
        app,
        "DELETE",
        &format!(
            "/api/v1/identity/employees/{}",
            employee["id"].as_str().unwrap()
        ),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (before, after) = audit_row(&db, "identity.employee.deleted", entity_id(&employee)).await;
    assert_eq!(before, employee);
    assert_eq!(after, json!({}));
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn td_a1_store_create_writes_safe_before_after_audit() {
    let (db, app, admin) = ee_fixture().await;
    let store = create_store(app, &admin, "TDC").await;
    let (before, after) = audit_row(&db, "identity.store.created", entity_id(&store)).await;
    assert_eq!(before, json!({}));
    assert_eq!(after, store);
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn td_a1_store_update_writes_safe_before_after_audit() {
    let (db, app, admin) = ee_fixture().await;
    let store = create_store(app.clone(), &admin, "TDU").await;
    let (status, updated) = call(
        app,
        "PUT",
        &format!("/api/v1/identity/stores/{}", store["id"].as_str().unwrap()),
        Some(&admin),
        Some(json!({"code":"TDU","name":"TD-A1 store after","default_pos_warehouse_id":null,"is_active":true})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    let (before, after) = audit_row(&db, "identity.store.updated", entity_id(&store)).await;
    assert_eq!(before, store);
    assert_eq!(after, updated);
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn td_a1_store_delete_writes_safe_before_after_audit() {
    let (db, app, admin) = ee_fixture().await;
    let store = create_store(app.clone(), &admin, "TDD").await;
    let (status, body) = call(
        app,
        "DELETE",
        &format!("/api/v1/identity/stores/{}", store["id"].as_str().unwrap()),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (before, after) = audit_row(&db, "identity.store.deleted", entity_id(&store)).await;
    assert_eq!(before, store);
    assert_eq!(after, json!({}));
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn td_a1_warehouse_create_writes_safe_before_after_audit() {
    let (db, app, admin) = ee_fixture().await;
    let store = create_store(app.clone(), &admin, "TDWC").await;
    let warehouse = create_warehouse(app, &admin, store["id"].as_str().unwrap(), "WHC").await;
    let (before, after) = audit_row(&db, "identity.warehouse.created", entity_id(&warehouse)).await;
    assert_eq!(before, json!({}));
    assert_eq!(after, warehouse);
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn td_a1_warehouse_update_writes_safe_before_after_audit() {
    let (db, app, admin) = ee_fixture().await;
    let store = create_store(app.clone(), &admin, "TDWU").await;
    let warehouse =
        create_warehouse(app.clone(), &admin, store["id"].as_str().unwrap(), "WHU").await;
    let (status, updated) = call(
        app,
        "PUT",
        &format!(
            "/api/v1/identity/warehouses/{}",
            warehouse["id"].as_str().unwrap()
        ),
        Some(&admin),
        Some(json!({
            "store_id":warehouse["store_id"],"code":"WHU","name":"TD-A1 warehouse after",
            "is_default":true,"allow_negative_stock":true,"is_active":true
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    let (before, after) = audit_row(&db, "identity.warehouse.updated", entity_id(&warehouse)).await;
    assert_eq!(before, warehouse);
    assert_eq!(after, updated);
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn td_a1_warehouse_delete_writes_safe_before_after_audit() {
    let (db, app, admin) = ee_fixture().await;
    let store = create_store(app.clone(), &admin, "TDWD").await;
    let warehouse =
        create_warehouse(app.clone(), &admin, store["id"].as_str().unwrap(), "WHD").await;
    let (status, body) = call(
        app,
        "DELETE",
        &format!(
            "/api/v1/identity/warehouses/{}",
            warehouse["id"].as_str().unwrap()
        ),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (before, after) = audit_row(&db, "identity.warehouse.deleted", entity_id(&warehouse)).await;
    assert_eq!(before, warehouse);
    assert_eq!(after, json!({}));
    db.teardown().await;
}

async fn identity_write_state(db: &common::TestDb) -> Value {
    let users = sqlx::query_as::<_, (String, String, String, String, String, bool, String)>(
        "select id::text,organization_id::text,name,email,role,is_active,updated_at::text from users order by id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let employee_roles = sqlx::query_as::<_, (String, String)>(
        "select user_id::text,role_id::text from employee_roles order by user_id,role_id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let role_permissions = sqlx::query_as::<_, (String, String)>(
        "select role_id::text,permission_code from role_permissions order by role_id,permission_code",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let roles = sqlx::query_as::<_, (String, String, String, String, bool, bool, String)>(
        "select id::text,organization_id::text,name,description,is_system,is_active,updated_at::text from roles order by id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let stores = sqlx::query_as::<_, (String, String, String, String, bool, String)>(
        "select id::text,organization_id::text,code,name,is_active,updated_at::text from stores order by id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let warehouses = sqlx::query_as::<_, (String, String, String, String, bool, bool, bool, String)>(
        "select id::text,store_id::text,code,name,is_default,allow_negative_stock,is_active,updated_at::text from warehouses order by id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    json!({"users":users,"employee_roles":employee_roles,"role_permissions":role_permissions,"roles":roles,"stores":stores,"warehouses":warehouses})
}

async fn assert_write_rollback(
    db: &common::TestDb,
    app: Router,
    admin: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
    label: &str,
) {
    let before = identity_write_state(db).await;
    let audit_before = sqlx::query_scalar::<_, i64>("select count(*) from audit_logs")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let (status, response) = call(app, method, path, Some(admin), body).await;
    let after = identity_write_state(db).await;
    let audit_after = sqlx::query_scalar::<_, i64>("select count(*) from audit_logs")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    println!("TD_A1_ROLLBACK {label} status={status} body={response} business_changed={} audit_before={audit_before} audit_after={audit_after}", before != after);
    assert_eq!(
        status,
        StatusCode::INTERNAL_SERVER_ERROR,
        "{label}: {response}"
    );
    assert_eq!(before, after, "{label} 業務必須零半寫入");
    assert_eq!(audit_before, audit_after, "{label} 審計必須零半寫入");
}

#[tokio::test]
async fn td_a1_audit_failure_rolls_back_every_identity_write() {
    use lt_core::{ApiError, ErrorCode};

    struct FailingAudit;
    #[async_trait::async_trait]
    impl lt_enterprise::audit::AsyncAuditHook for FailingAudit {
        async fn record(&self, _event: &lt_enterprise::audit::AuditEvent) -> Result<(), ApiError> {
            Err(ApiError::new(
                ErrorCode::InternalError,
                "forced audit failure",
            ))
        }

        async fn record_in_transaction(
            &self,
            _connection: &mut sqlx::PgConnection,
            _event: &lt_enterprise::audit::AuditEvent,
        ) -> Result<(), ApiError> {
            Err(ApiError::new(
                ErrorCode::InternalError,
                "forced audit failure",
            ))
        }
    }

    let db = common::TestDb::new().await;
    let admin = setup_admin(db.router()).await;
    let role = create_role(db.router(), &admin, "TD-A1 rollback role").await;
    let delete_role = create_role(db.router(), &admin, "TD-A1 rollback delete role").await;
    let employee = create_employee(
        db.router(),
        &admin,
        role["id"].as_str().unwrap(),
        "td-a1-rollback@lemon.test",
    )
    .await;
    let store = create_store(db.router(), &admin, "TDR").await;
    let warehouse =
        create_warehouse(db.router(), &admin, store["id"].as_str().unwrap(), "WHR").await;
    let state = db.app_state().with_enterprise_services(
        std::sync::Arc::new(lt_enterprise::license::CeLicenseValidator),
        std::sync::Arc::new(FailingAudit),
    );
    let app = lt_api::build_router_with(state);

    assert_write_rollback(
        &db,
        app.clone(),
        &admin,
        "POST",
        "/api/v1/identity/roles",
        Some(json!({"name":"must rollback create","permissions":["product:read"]})),
        "ROLE_CREATE",
    )
    .await;
    assert_write_rollback(
        &db,
        app.clone(),
        &admin,
        "PUT",
        &format!("/api/v1/identity/roles/{}", role["id"].as_str().unwrap()),
        Some(
            json!({"name":"must rollback update","permissions":["product:read"],"is_active":true}),
        ),
        "ROLE_UPDATE",
    )
    .await;
    assert_write_rollback(
        &db,
        app.clone(),
        &admin,
        "DELETE",
        &format!(
            "/api/v1/identity/roles/{}",
            delete_role["id"].as_str().unwrap()
        ),
        None,
        "ROLE_DELETE",
    )
    .await;
    assert_write_rollback(&db, app.clone(), &admin, "POST", "/api/v1/identity/employees", Some(json!({"name":"must rollback create","email":"td-a1-rollback-create@lemon.test","password":PASSWORD,"role_id":role["id"],"store_ids":[],"warehouse_ids":[]})), "EMPLOYEE_CREATE").await;
    assert_write_rollback(&db, app.clone(), &admin, "PUT", &format!("/api/v1/identity/employees/{}", employee["id"].as_str().unwrap()), Some(json!({"name":"must rollback update","email":employee["email"],"role_id":employee["role_id"],"store_ids":[],"warehouse_ids":[],"is_active":true})), "EMPLOYEE_UPDATE").await;
    assert_write_rollback(
        &db,
        app.clone(),
        &admin,
        "DELETE",
        &format!(
            "/api/v1/identity/employees/{}",
            employee["id"].as_str().unwrap()
        ),
        None,
        "EMPLOYEE_DELETE",
    )
    .await;
    assert_write_rollback(
        &db,
        app.clone(),
        &admin,
        "POST",
        "/api/v1/identity/stores",
        Some(json!({"code":"TDF","name":"must rollback create"})),
        "STORE_CREATE",
    )
    .await;
    assert_write_rollback(&db, app.clone(), &admin, "PUT", &format!("/api/v1/identity/stores/{}", store["id"].as_str().unwrap()), Some(json!({"code":"TDR","name":"must rollback update","default_pos_warehouse_id":null,"is_active":true})), "STORE_UPDATE").await;
    assert_write_rollback(
        &db,
        app.clone(),
        &admin,
        "DELETE",
        &format!("/api/v1/identity/stores/{}", store["id"].as_str().unwrap()),
        None,
        "STORE_DELETE",
    )
    .await;
    assert_write_rollback(&db, app.clone(), &admin, "POST", "/api/v1/identity/warehouses", Some(json!({"store_id":store["id"],"code":"WHF","name":"must rollback create","allow_negative_stock":false})), "WAREHOUSE_CREATE").await;
    assert_write_rollback(&db, app.clone(), &admin, "PUT", &format!("/api/v1/identity/warehouses/{}", warehouse["id"].as_str().unwrap()), Some(json!({"store_id":store["id"],"code":"WHR","name":"must rollback update","is_default":false,"allow_negative_stock":false,"is_active":true})), "WAREHOUSE_UPDATE").await;
    assert_write_rollback(
        &db,
        app,
        &admin,
        "DELETE",
        &format!(
            "/api/v1/identity/warehouses/{}",
            warehouse["id"].as_str().unwrap()
        ),
        None,
        "WAREHOUSE_DELETE",
    )
    .await;
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn td_a2_role_before_snapshot_is_the_row_version_actually_overwritten() {
    let (db, app, admin) = ee_fixture().await;
    let role = create_role(app.clone(), &admin, "TD-A2 initial").await;
    let id = entity_id(&role);
    let path = format!("/api/v1/identity/roles/{id}");

    // Given 另一條連線先鎖住目標列，令 API 必定喺真正覆寫前等待。
    let mut competing = db.pool.begin().await.unwrap();
    let locked: Uuid = sqlx::query_scalar("select id from roles where id=$1 for update")
        .bind(id)
        .fetch_one(&mut *competing)
        .await
        .unwrap();
    assert_eq!(locked, id);

    // When API 開始更新；等到佢實際喺 PostgreSQL Lock queue 先交錯寫入。
    let request_app = app.clone();
    let request_admin = admin.clone();
    let request_path = path.clone();
    let request = tokio::spawn(async move {
        call(
            request_app,
            "PUT",
            &request_path,
            Some(&request_admin),
            Some(json!({"name":"TD-A2 API after","description":"","permissions":["product:read"],"is_active":true})),
        )
        .await
    });
    let mut observed_lock = false;
    for _ in 0..200 {
        let blocked: i64 = sqlx::query_scalar(
            "select count(*) from pg_stat_activity where datname=current_database() and pid<>pg_backend_pid() and wait_event_type='Lock' and query like '%roles%'",
        )
        .fetch_one(&db.pool)
        .await
        .unwrap();
        if blocked > 0 {
            observed_lock = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert!(observed_lock, "API 必須實際等待目標 role row lock");
    sqlx::query("update roles set name=$2,updated_at=now() where id=$1")
        .bind(id)
        .bind("TD-A2 actual overwritten")
        .execute(&mut *competing)
        .await
        .unwrap();
    competing.commit().await.unwrap();

    let (status, body) = tokio::time::timeout(std::time::Duration::from_secs(10), request)
        .await
        .expect("API 喺 competing commit 後必須完成")
        .unwrap();
    assert_eq!(status, StatusCode::OK, "{body}");

    // Then 審計 before 必須係真正被 API 覆寫嘅值，而唔係較早 tx 外讀到嘅 initial。
    let (before, after) = audit_row(&db, "identity.role.updated", id).await;
    println!(
        "TD_A2_CONCURRENCY before_name={} after_name={} expected_before=TD-A2 actual overwritten",
        before["name"].as_str().unwrap(),
        after["name"].as_str().unwrap()
    );
    assert_eq!(before["name"], "TD-A2 actual overwritten");
    assert_eq!(after["name"], "TD-A2 API after");
    db.teardown().await;
}
