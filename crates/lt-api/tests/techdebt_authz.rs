//! 技術債硬化：M02 Scope 子集、角色權限升級防線、守衛命名與 M04 入出庫契約。

mod common;

use std::collections::BTreeSet;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use uuid::Uuid;

const PASSWORD: &str = "Clerk-Passw0rd!2026";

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

async fn setup_admin(db: &common::TestDb) -> String {
    let (status, body) = common::send_json(
        db.router(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "setup: {body}");
    login(db.router(), "admin@lemon.test", "Str0ng-Passw0rd!2026").await
}

async fn initial_ids(db: &common::TestDb) -> (Uuid, Uuid) {
    sqlx::query_as("select s.id, w.id from stores s join warehouses w on w.store_id = s.id")
        .fetch_one(&db.pool)
        .await
        .unwrap()
}

async fn employee_by_email(db: &common::TestDb, token: &str, email: &str) -> Value {
    let (status, page) = call(
        db.router(),
        "GET",
        &format!("/api/v1/identity/employees?q={email}&status=all"),
        Some(token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    page["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|employee| employee["email"] == email)
        .unwrap()
        .clone()
}

async fn create_role(db: &common::TestDb, admin: &str, name: &str, permissions: Value) -> Value {
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/identity/roles",
        Some(admin),
        Some(json!({"name":name,"description":"技術債測試角色","permissions":permissions})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create role {name}: {body}");
    body
}

async fn create_employee(
    db: &common::TestDb,
    admin: &str,
    email: &str,
    role_id: &str,
    store_ids: &[Uuid],
    warehouse_ids: &[Uuid],
) -> Value {
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/identity/employees",
        Some(admin),
        Some(json!({
            "name":email,"email":email,"password":PASSWORD,"role_id":role_id,
            "store_ids":store_ids,"warehouse_ids":warehouse_ids
        })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "create employee {email}: {body}"
    );
    body
}

fn employee_update(
    employee: &Value,
    name: &str,
    store_ids: &[Uuid],
    warehouse_ids: &[Uuid],
) -> Value {
    json!({
        "name":name,"email":employee["email"],"role_id":employee["role_id"],
        "store_ids":store_ids,"warehouse_ids":warehouse_ids,"is_active":true
    })
}

async fn employee_state(db: &common::TestDb, id: &str) -> Value {
    let id = Uuid::parse_str(id).unwrap();
    let (name, is_active): (String, bool) =
        sqlx::query_as("select name, is_active from users where id = $1")
            .bind(id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let stores: Vec<Uuid> = sqlx::query_scalar(
        "select store_id from employee_store_scopes where user_id = $1 order by store_id",
    )
    .bind(id)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let warehouses: Vec<Uuid> = sqlx::query_scalar(
        "select warehouse_id from employee_warehouse_scopes where user_id = $1 order by warehouse_id",
    )
    .bind(id)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    json!({"name":name,"is_active":is_active,"store_ids":stores,"warehouse_ids":warehouses})
}

async fn identity_write_state(db: &common::TestDb) -> Value {
    let users = sqlx::query_as::<_, (String, String, String, String, String, bool, String)>(
        "select id::text, organization_id::text, name, email, role, is_active, updated_at::text from users order by id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let employee_roles = sqlx::query_as::<_, (String, String)>(
        "select user_id::text, role_id::text from employee_roles order by user_id, role_id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let role_permissions = sqlx::query_as::<_, (String, String)>(
        "select role_id::text, permission_code from role_permissions order by role_id, permission_code",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let roles = sqlx::query_as::<_, (String, String, String, String, bool, bool, String)>(
        "select id::text, organization_id::text, name, description, is_system, is_active, updated_at::text from roles order by id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let stores = sqlx::query_as::<_, (String, String, String, String, bool, String)>(
        "select id::text, organization_id::text, code, name, is_active, updated_at::text from stores order by id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let warehouses = sqlx::query_as::<_, (String, String, String, String, bool, bool, bool, String)>(
        "select id::text, store_id::text, code, name, is_default, allow_negative_stock, is_active, updated_at::text from warehouses order by id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    json!({"users":users,"roles":roles,"employee_roles":employee_roles,"role_permissions":role_permissions,"stores":stores,"warehouses":warehouses})
}

async fn identity_assignment_state(db: &common::TestDb) -> Value {
    let mut state = identity_write_state(db).await;
    let object = state.as_object_mut().unwrap();
    object.remove("roles");
    object.remove("stores");
    object.remove("warehouses");
    state
}

#[cfg(feature = "ee")]
async fn assert_app_write_denied_with_audit(
    db: &common::TestDb,
    app: Router,
    token: &str,
    method: &str,
    path: &str,
    body: Value,
    label: &str,
) {
    let before = identity_write_state(db).await;
    let audit_before = sqlx::query_scalar::<_, i64>("select count(*) from audit_logs")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let (status, response) = call(app, method, path, Some(token), Some(body)).await;
    let after = identity_write_state(db).await;
    let audit_after = sqlx::query_scalar::<_, i64>("select count(*) from audit_logs")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    println!("{label} status={status} body={response} before={before} after={after} audit_before={audit_before} audit_after={audit_after}");
    assert_eq!(status, StatusCode::FORBIDDEN, "{label}: {response}");
    assert_ne!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(before, after, "{label} 必須全部資源表零變更");
    assert_eq!(audit_before, audit_after, "{label} 必須零新增審計");
}

async fn assert_identity_write_denied(
    db: &common::TestDb,
    token: &str,
    method: &str,
    path: &str,
    body: Value,
    expected: StatusCode,
    label: &str,
) {
    let before = identity_assignment_state(db).await;
    let (status, response) = call(db.router(), method, path, Some(token), Some(body)).await;
    let after = identity_assignment_state(db).await;
    println!("{label} status={status} body={response} before={before} after={after}");
    assert_eq!(status, expected, "{label}: {response}");
    assert_eq!(before, after, "{label} 必須三表零變更");
}

#[tokio::test]
async fn m02_n1_employee_scope_requires_subset_and_preserves_denied_target() {
    // Given manager 只有 S1/W1；target 分別覆蓋嚴格子集、相等、超集與組織層級空 Scope。
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    let (store1, warehouse1) = initial_ids(&db).await;
    let (_, store2) = call(
        db.router(),
        "POST",
        "/api/v1/identity/stores",
        Some(&admin),
        Some(json!({"code":"S02","name":"第二門店"})),
    )
    .await;
    let (_, warehouse2) = call(
        db.router(),
        "POST",
        "/api/v1/identity/warehouses",
        Some(&admin),
        Some(json!({"store_id":store2["id"],"code":"WH02","name":"第二倉庫","allow_negative_stock":false})),
    )
    .await;
    let store2 = Uuid::parse_str(store2["id"].as_str().unwrap()).unwrap();
    let warehouse2 = Uuid::parse_str(warehouse2["id"].as_str().unwrap()).unwrap();
    let manager_role = create_role(&db, &admin, "N1 受限管理員", json!(["identity:manage"])).await;
    let staff_role = create_role(&db, &admin, "N1 店員", json!(["identity:manage"])).await;
    let manager = create_employee(
        &db,
        &admin,
        "n1-manager@lemon.test",
        manager_role["id"].as_str().unwrap(),
        &[store1],
        &[warehouse1],
    )
    .await;
    let manager_token = login(db.router(), "n1-manager@lemon.test", PASSWORD).await;
    let cross = create_employee(
        &db,
        &admin,
        "n1-cross@lemon.test",
        staff_role["id"].as_str().unwrap(),
        &[store1, store2],
        &[warehouse1, warehouse2],
    )
    .await;

    // When caller Scope 係 target Scope 嘅真子集，Then 403 且姓名與兩類 Scope 全不變。
    let before = employee_state(&db, cross["id"].as_str().unwrap()).await;
    let (status, body) = call(
        db.router(),
        "PUT",
        &format!(
            "/api/v1/identity/employees/{}",
            cross["id"].as_str().unwrap()
        ),
        Some(&manager_token),
        Some(employee_update(
            &cross,
            "N1 越權改名",
            &[store1],
            &[warehouse1],
        )),
    )
    .await;
    let after = employee_state(&db, cross["id"].as_str().unwrap()).await;
    println!("N1_CROSS_DENIAL status={status} body={body} before={before} after={after}");
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["code"], "AUTH_SCOPE_DENIED");
    assert_eq!(before, after, "403 必須零資料變更");

    // Given 嚴格子集（S1，無倉庫）與相等 Scope（S1/W1），Then 兩者都可正常更新。
    for (email, stores, warehouses, label) in [
        (
            "n1-subset@lemon.test",
            vec![store1],
            vec![],
            "STRICT_SUBSET",
        ),
        (
            "n1-equal@lemon.test",
            vec![store1],
            vec![warehouse1],
            "EQUAL",
        ),
    ] {
        let target = create_employee(
            &db,
            &admin,
            email,
            staff_role["id"].as_str().unwrap(),
            &stores,
            &warehouses,
        )
        .await;
        let (status, body) = call(
            db.router(),
            "PUT",
            &format!(
                "/api/v1/identity/employees/{}",
                target["id"].as_str().unwrap()
            ),
            Some(&manager_token),
            Some(employee_update(
                &target,
                &format!("{label} 成功"),
                &stores,
                &warehouses,
            )),
        )
        .await;
        println!("N1_{label} status={status} body={body}");
        assert_eq!(status, StatusCode::OK, "{label}: {body}");
    }

    // 空 Scope 代表組織層級帳號，唔係「空集所以任何受限 caller 都可改」。
    let org_account = create_employee(
        &db,
        &admin,
        "n1-org@lemon.test",
        staff_role["id"].as_str().unwrap(),
        &[],
        &[],
    )
    .await;
    let org_before = employee_state(&db, org_account["id"].as_str().unwrap()).await;
    let (status, body) = call(
        db.router(),
        "PUT",
        &format!(
            "/api/v1/identity/employees/{}",
            org_account["id"].as_str().unwrap()
        ),
        Some(&manager_token),
        Some(employee_update(&org_account, "組織帳號越權", &[], &[])),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(
        org_before,
        employee_state(&db, org_account["id"].as_str().unwrap()).await
    );
    println!("N1_EMPTY_SCOPE_DENIAL status={status} body={body} zero_change=true");

    // Super Admin 係組織層級管理員，可更新跨門店與組織層級帳號。
    for (target, stores, warehouses, label) in [
        (&cross, vec![store1], vec![warehouse1], "SUPER_CROSS"),
        (&org_account, vec![], vec![], "SUPER_ORG"),
    ] {
        let (status, body) = call(
            db.router(),
            "PUT",
            &format!(
                "/api/v1/identity/employees/{}",
                target["id"].as_str().unwrap()
            ),
            Some(&admin),
            Some(employee_update(
                target,
                &format!("{label} 成功"),
                &stores,
                &warehouses,
            )),
        )
        .await;
        println!("N1_{label} status={status} body={body}");
        assert_eq!(status, StatusCode::OK, "{label}: {body}");
    }
    assert!(manager["id"].is_string());
    db.teardown().await;
}

#[tokio::test]
async fn m02_n2_role_grants_are_limited_to_caller_permissions_create_and_update() {
    // Given 非 Super Admin caller 只有 identity:manage。
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    let (store1, warehouse1) = initial_ids(&db).await;
    let manager_role = create_role(&db, &admin, "N2 受限管理員", json!(["identity:manage"])).await;
    create_employee(
        &db,
        &admin,
        "n2-manager@lemon.test",
        manager_role["id"].as_str().unwrap(),
        &[store1],
        &[warehouse1],
    )
    .await;
    let manager = login(db.router(), "n2-manager@lemon.test", PASSWORD).await;
    let count_roles = || async {
        sqlx::query_scalar::<_, i64>("select count(*) from roles")
            .fetch_one(&db.pool)
            .await
            .unwrap()
    };
    let count_permissions = || async {
        sqlx::query_scalar::<_, i64>("select count(*) from role_permissions")
            .fetch_one(&db.pool)
            .await
            .unwrap()
    };

    // When POST 含 caller 未持有嘅 product:read，Then 403、明確訊息、兩表零變更。
    let before = (count_roles().await, count_permissions().await);
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/identity/roles",
        Some(&manager),
        Some(json!({"name":"N2 提權角色","description":"attack","permissions":["identity:manage","product:read"]})),
    )
    .await;
    let after = (count_roles().await, count_permissions().await);
    println!("N2_CREATE_DENIAL status={status} body={body} before={before:?} after={after:?}");
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["code"], "AUTH_SCOPE_DENIED");
    assert!(body["message"].as_str().unwrap().contains("product:read"));
    assert_eq!(before, after, "角色與權限表必須零變更");

    // Given 只授出 caller 自己持有嘅碼，Then POST 201。
    let (status, owned) = call(
        db.router(),
        "POST",
        "/api/v1/identity/roles",
        Some(&manager),
        Some(json!({"name":"N2 自有權限角色","description":"owned","permissions":["identity:manage"]})),
    )
    .await;
    println!("N2_CREATE_OWNED status={status} body={owned}");
    assert_eq!(status, StatusCode::CREATED, "{owned}");
    let role_id = owned["id"].as_str().unwrap();

    // PUT 同樣拒絕提權；角色名、描述與權限碼全部不變。
    let update_denial = call(
        db.router(),
        "PUT",
        &format!("/api/v1/identity/roles/{role_id}"),
        Some(&manager),
        Some(json!({"name":"N2 被提權","description":"attack","permissions":["identity:manage","product:read"],"is_active":true})),
    )
    .await;
    let (role_name, role_description): (String, String) =
        sqlx::query_as("select name, description from roles where id = $1")
            .bind(Uuid::parse_str(role_id).unwrap())
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let permissions: Vec<String> = sqlx::query_scalar(
        "select permission_code from role_permissions where role_id = $1 order by permission_code",
    )
    .bind(Uuid::parse_str(role_id).unwrap())
    .fetch_all(&db.pool)
    .await
    .unwrap();
    println!("N2_UPDATE_DENIAL status={} body={} role=({role_name},{role_description}) permissions={permissions:?}", update_denial.0, update_denial.1);
    assert_eq!(
        update_denial.0,
        StatusCode::FORBIDDEN,
        "{}",
        update_denial.1
    );
    assert_eq!(update_denial.1["code"], "AUTH_SCOPE_DENIED");
    assert_eq!(
        (role_name.as_str(), role_description.as_str()),
        ("N2 自有權限角色", "owned")
    );
    assert_eq!(permissions, ["identity:manage"]);

    // PUT 自有權限成功；Super Admin 建立及更新任意已知碼亦照常成功。
    let (status, updated) = call(
        db.router(),
        "PUT",
        &format!("/api/v1/identity/roles/{role_id}"),
        Some(&manager),
        Some(json!({"name":"N2 自有權限角色（更新）","description":"owned update","permissions":["identity:manage"],"is_active":true})),
    )
    .await;
    println!("N2_UPDATE_OWNED status={status} body={updated}");
    assert_eq!(status, StatusCode::OK, "{updated}");
    let (status, super_role) = call(
        db.router(),
        "POST",
        "/api/v1/identity/roles",
        Some(&admin),
        Some(json!({"name":"N2 Super 建立","description":"super","permissions":["product:read","stock:adjust"]})),
    )
    .await;
    println!("N2_SUPER_CREATE status={status} body={super_role}");
    assert_eq!(status, StatusCode::CREATED, "{super_role}");
    let (status, super_updated) = call(
        db.router(),
        "PUT",
        &format!("/api/v1/identity/roles/{}", super_role["id"].as_str().unwrap()),
        Some(&admin),
        Some(json!({"name":"N2 Super 更新","description":"super update","permissions":["product:read","pos:create"],"is_active":true})),
    )
    .await;
    println!("N2_SUPER_UPDATE status={status} body={super_updated}");
    assert_eq!(status, StatusCode::OK, "{super_updated}");
    db.teardown().await;
}

#[test]
fn m02_n3_unrestricted_helper_name_does_not_impersonate_a_guard() {
    let source = include_str!("../src/routes/identity.rs");
    assert!(
        source.contains("no_scope_restriction"),
        "恆真 helper 必須明確命名"
    );
    assert!(!source.contains("allow_create"), "舊恆真守衛名仍殘留");
    assert!(!source.contains("allow_delete"), "舊恆真守衛名仍殘留");
}

#[test]
fn m04_r01_receipt_and_issue_have_distinct_exact_openapi_contracts() {
    let spec = serde_json::to_value(lt_api::openapi::build_openapi()).unwrap();
    for (path, schema, unit_cost_required) in [
        ("/api/v1/inventory/receipts", "StockReceiptInput", true),
        ("/api/v1/inventory/issues", "StockIssueInput", false),
    ] {
        let operation = &spec["paths"][path]["post"];
        assert!(
            operation["security"][0]["bearerAuth"].is_array(),
            "{path} 缺 security"
        );
        assert_eq!(operation["x-permission"], "stock:adjust");
        assert_eq!(
            operation["requestBody"]["content"]["application/json"]["schema"]["$ref"],
            format!("#/components/schemas/{schema}")
        );
        let required: BTreeSet<&str> = spec["components"]["schemas"][schema]["required"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap())
            .collect();
        assert_eq!(
            required.contains("unit_cost"),
            unit_cost_required,
            "{schema} required={required:?}"
        );
        assert_eq!(
            required,
            BTreeSet::from_iter(
                ["warehouse_id", "product_id", "quantity"]
                    .into_iter()
                    .chain(unit_cost_required.then_some("unit_cost"))
            )
        );
        let responses: BTreeSet<&str> = operation["responses"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            responses,
            BTreeSet::from(["201", "401", "403", "409", "422"]),
            "{path}"
        );
        for status in responses {
            if status != "201" {
                assert!(
                    operation["responses"][status]["content"]["application/json"].is_object(),
                    "{path} {status} 必須係 ErrorEnvelope"
                );
            }
        }
    }
}

#[tokio::test]
async fn m04_r01_runtime_matches_receipt_and_issue_contracts() {
    // Given 超級管理員、商品及一個無倉庫 Scope 嘅 stock:adjust caller。
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    let (_, warehouse_id) = initial_ids(&db).await;
    let (_, product) = call(
        db.router(),
        "POST",
        "/api/v1/catalog/products",
        Some(&admin),
        Some(json!({"sku":"R01-P1","barcode":"R01-P1-BAR","name":"R01 商品","price":"100","currency":"HKD","unit":"件","custom_fields":{}})),
    )
    .await;
    let product_id = product["id"].clone();
    let movement = json!({"warehouse_id":warehouse_id,"product_id":product_id,"quantity":"10"});
    let ledger_count = || async {
        sqlx::query_scalar::<_, i64>("select count(*) from stock_ledger")
            .fetch_one(&db.pool)
            .await
            .unwrap()
    };

    // 入庫缺 unit_cost → 已宣告 422、欄位訊息清楚、零流水。
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/inventory/receipts",
        Some(&admin),
        Some(movement.clone()),
    )
    .await;
    println!(
        "R01_RECEIPT_MISSING_COST status={status} body={body} ledger_count={}",
        ledger_count().await
    );
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["code"], "VALIDATION_ERROR");
    assert!(body["message"].as_str().unwrap().contains("unit_cost"));
    assert_eq!(ledger_count().await, 0);

    // 合法入庫 → 201；出庫帶唔帶 unit_cost 都按 FIFO，唔受客戶端假成本影響。
    let mut receipt = movement.clone();
    receipt["unit_cost"] = json!("12.5");
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/inventory/receipts",
        Some(&admin),
        Some(receipt),
    )
    .await;
    println!("R01_RECEIPT_VALID status={status} body={body}");
    assert_eq!(status, StatusCode::CREATED, "{body}");
    for supplied_cost in [None, Some("999")] {
        let mut issue = movement.clone();
        issue["quantity"] = json!("1");
        if let Some(cost) = supplied_cost {
            issue["unit_cost"] = json!(cost);
        }
        let (status, body) = call(
            db.router(),
            "POST",
            "/api/v1/inventory/issues",
            Some(&admin),
            Some(issue),
        )
        .await;
        println!("R01_ISSUE supplied_cost={supplied_cost:?} status={status} body={body}");
        assert_eq!(status, StatusCode::CREATED, "{body}");
        assert_eq!(body["unit_cost"], "12.5000");
    }
    let mut excessive = movement.clone();
    excessive["quantity"] = json!("999");
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/inventory/issues",
        Some(&admin),
        Some(excessive),
    )
    .await;
    println!("R01_ISSUE_INSUFFICIENT status={status} body={body}");
    assert_eq!(status, StatusCode::CONFLICT, "{body}");

    // 未認證 → 401；有 stock:adjust 但目標倉越界 → 403，全部係 OpenAPI 已宣告回應。
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/inventory/receipts",
        None,
        Some(movement.clone()),
    )
    .await;
    println!("R01_RECEIPT_UNAUTHENTICATED status={status} body={body}");
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    let stock_role = create_role(&db, &admin, "R01 無倉庫 Scope", json!(["stock:adjust"])).await;
    create_employee(
        &db,
        &admin,
        "r01-scope@lemon.test",
        stock_role["id"].as_str().unwrap(),
        &[],
        &[],
    )
    .await;
    let scoped = login(db.router(), "r01-scope@lemon.test", PASSWORD).await;
    let before = ledger_count().await;
    let mut scoped_movement = movement;
    scoped_movement["unit_cost"] = json!("12.5");
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/inventory/receipts",
        Some(&scoped),
        Some(scoped_movement),
    )
    .await;
    println!(
        "R01_RECEIPT_SCOPE_DENIED status={status} body={body} before={before} after={}",
        ledger_count().await
    );
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(ledger_count().await, before);
    db.teardown().await;
}

#[tokio::test]
async fn m02_n4_self_role_escalation_is_denied_and_receipt_stays_denied() {
    // Given manager 只有 identity:manage；新強角色額外有 stock:adjust。
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    let (store_id, warehouse_id) = initial_ids(&db).await;
    let manager_role = create_role(&db, &admin, "N4 受限管理員", json!(["identity:manage"])).await;
    let strong_role = create_role(
        &db,
        &admin,
        "N4 新建立全能店員",
        json!(["identity:manage", "stock:adjust"]),
    )
    .await;
    let manager = create_employee(
        &db,
        &admin,
        "n4-manager@lemon.test",
        manager_role["id"].as_str().unwrap(),
        &[store_id],
        &[warehouse_id],
    )
    .await;
    let (_, product) = call(
        db.router(),
        "POST",
        "/api/v1/catalog/products",
        Some(&admin),
        Some(json!({"sku":"N4-P1","barcode":"N4-P1-BAR","name":"N4 商品","price":"100","currency":"HKD","unit":"件","custom_fields":{}})),
    )
    .await;
    let receipt = json!({"warehouse_id":warehouse_id,"product_id":product["id"],"quantity":"1","unit_cost":"10"});
    let manager_token = login(db.router(), "n4-manager@lemon.test", PASSWORD).await;
    let (before_status, before_body) = call(
        db.router(),
        "POST",
        "/api/v1/inventory/receipts",
        Some(&manager_token),
        Some(receipt.clone()),
    )
    .await;
    println!("N4_RECEIPT_BEFORE status={before_status} body={before_body}");
    assert_eq!(before_status, StatusCode::FORBIDDEN, "{before_body}");

    // When manager 同時改名並將自己指向新強角色，Then 三表不變；其後收貨仍 403、零流水。
    let before = identity_write_state(&db).await;
    let mut attack = employee_update(&manager, "N4 自我提權", &[store_id], &[warehouse_id]);
    attack["role_id"] = strong_role["id"].clone();
    let (attack_status, attack_body) = call(
        db.router(),
        "PUT",
        &format!(
            "/api/v1/identity/employees/{}",
            manager["id"].as_str().unwrap()
        ),
        Some(&manager_token),
        Some(attack),
    )
    .await;
    let after = identity_write_state(&db).await;
    let (receipt_status, receipt_body) = call(
        db.router(),
        "POST",
        "/api/v1/inventory/receipts",
        Some(&manager_token),
        Some(receipt),
    )
    .await;
    let ledger_count = sqlx::query_scalar::<_, i64>("select count(*) from stock_ledger")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    println!("N4_SELF_ESCALATION status={attack_status} body={attack_body} before={before} after={after}");
    println!("N4_RECEIPT_AFTER_ATTACK status={receipt_status} body={receipt_body} ledger_count={ledger_count}");
    assert_eq!(attack_status, StatusCode::FORBIDDEN, "{attack_body}");
    assert_eq!(attack_body["code"], "AUTH_SCOPE_DENIED");
    assert!(attack_body["message"]
        .as_str()
        .unwrap()
        .contains("stock:adjust"));
    assert_eq!(
        before, after,
        "自我提權必須 users／employee_roles／role_permissions 零變更"
    );
    assert_eq!(receipt_status, StatusCode::FORBIDDEN, "{receipt_body}");
    assert_eq!(ledger_count, 0, "提權失敗後收貨不得寫流水");
    db.teardown().await;
}

#[tokio::test]
async fn m02_n4_every_employee_role_assignment_side_path_is_guarded() {
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    let (store_id, warehouse_id) = initial_ids(&db).await;
    let manager_role = create_role(&db, &admin, "N4 Side 管理員", json!(["identity:manage"])).await;
    let staff_role = create_role(&db, &admin, "N4 Side 店員", json!(["product:read"])).await;
    let strong_role = create_role(
        &db,
        &admin,
        "N4 Side 強角色",
        json!(["identity:manage", "stock:adjust"]),
    )
    .await;
    let subset_role =
        create_role(&db, &admin, "N4 Side 子集角色", json!(["identity:manage"])).await;
    let manager = create_employee(
        &db,
        &admin,
        "n4-side-manager@lemon.test",
        manager_role["id"].as_str().unwrap(),
        &[store_id],
        &[warehouse_id],
    )
    .await;
    let target = create_employee(
        &db,
        &admin,
        "n4-side-target@lemon.test",
        staff_role["id"].as_str().unwrap(),
        &[store_id],
        &[warehouse_id],
    )
    .await;
    let strong_target = create_employee(
        &db,
        &admin,
        "n4-side-strong@lemon.test",
        strong_role["id"].as_str().unwrap(),
        &[store_id],
        &[warehouse_id],
    )
    .await;
    let manager_token = login(db.router(), "n4-side-manager@lemon.test", PASSWORD).await;
    let manager_path = format!(
        "/api/v1/identity/employees/{}",
        manager["id"].as_str().unwrap()
    );
    let target_path = format!(
        "/api/v1/identity/employees/{}",
        target["id"].as_str().unwrap()
    );
    let strong_target_path = format!(
        "/api/v1/identity/employees/{}",
        strong_target["id"].as_str().unwrap()
    );

    // PATCH 未註冊，必須 405 且同樣零變更；PUT 多欄更新則必須 403。
    let mut patch_attack = employee_update(&manager, "N4 PATCH 提權", &[store_id], &[warehouse_id]);
    patch_attack["role_id"] = strong_role["id"].clone();
    assert_identity_write_denied(
        &db,
        &manager_token,
        "PATCH",
        &manager_path,
        patch_attack,
        StatusCode::METHOD_NOT_ALLOWED,
        "N4_PATCH_UNREGISTERED",
    )
    .await;
    let mut target_attack =
        employee_update(&target, "N4 PUT 多欄提權", &[store_id], &[warehouse_id]);
    target_attack["role_id"] = strong_role["id"].clone();
    assert_identity_write_denied(
        &db,
        &manager_token,
        "PUT",
        &target_path,
        target_attack,
        StatusCode::FORBIDDEN,
        "N4_PUT_MULTI_FIELD_NEW_STRONG_ROLE",
    )
    .await;
    let same_strong = employee_update(
        &strong_target,
        "N4 同一強角色仍須擋",
        &[store_id],
        &[warehouse_id],
    );
    assert_identity_write_denied(
        &db,
        &manager_token,
        "PUT",
        &strong_target_path,
        same_strong,
        StatusCode::FORBIDDEN,
        "N4_PUT_UNCHANGED_STRONG_ROLE",
    )
    .await;
    assert_identity_write_denied(
        &db,
        &manager_token,
        "POST",
        "/api/v1/identity/employees",
        json!({"name":"N4 建立強員工","email":"n4-create-strong@lemon.test","password":PASSWORD,"role_id":strong_role["id"],"store_ids":[store_id],"warehouse_ids":[warehouse_id]}),
        StatusCode::FORBIDDEN,
        "N4_CREATE_WITH_STRONG_ROLE",
    )
    .await;

    // 真跨組織 employee：直接建立第二個 organization／role／user／employee_roles。
    let other_org = Uuid::new_v4();
    let other_role = Uuid::new_v4();
    let other_user = Uuid::new_v4();
    sqlx::query(
        "insert into organizations (id, name, base_currency) values ($1, 'Other Org', 'HKD')",
    )
    .bind(other_org)
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query("insert into roles (id, organization_id, name, description) values ($1, $2, 'Other Strong', 'cross org')")
        .bind(other_role)
        .bind(other_org)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query(
        "insert into role_permissions (role_id, permission_code) values ($1, 'stock:adjust')",
    )
    .bind(other_role)
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query("insert into users (id, organization_id, name, email, role, password_hash) values ($1, $2, 'Other User', 'n4-other-org@lemon.test', 'Other Strong', 'unused')")
        .bind(other_user)
        .bind(other_org)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("insert into employee_roles (user_id, role_id) values ($1, $2)")
        .bind(other_user)
        .bind(other_role)
        .execute(&db.pool)
        .await
        .unwrap();
    assert_identity_write_denied(
        &db,
        &manager_token,
        "PUT",
        &format!("/api/v1/identity/employees/{other_user}"),
        json!({"name":"Cross Org Attack","email":"n4-other-org@lemon.test","role_id":other_role,"store_ids":[],"warehouse_ids":[],"is_active":true}),
        StatusCode::FORBIDDEN,
        "N4_CROSS_ORGANIZATION_EMPLOYEE",
    )
    .await;

    // 正路子集角色：manager PUT 200、POST 201；Super Admin 強角色 PUT／POST 均成功。
    let mut subset_update =
        employee_update(&target, "N4 子集更新成功", &[store_id], &[warehouse_id]);
    subset_update["role_id"] = subset_role["id"].clone();
    let (status, body) = call(
        db.router(),
        "PUT",
        &target_path,
        Some(&manager_token),
        Some(subset_update),
    )
    .await;
    println!("N4_SUBSET_UPDATE status={status} body={body}");
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/identity/employees",
        Some(&manager_token),
        Some(json!({"name":"N4 子集建立成功","email":"n4-create-subset@lemon.test","password":PASSWORD,"role_id":subset_role["id"],"store_ids":[store_id],"warehouse_ids":[warehouse_id]})),
    )
    .await;
    println!("N4_SUBSET_CREATE status={status} body={body}");
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let super_update = employee_update(
        &strong_target,
        "N4 Super 更新成功",
        &[store_id],
        &[warehouse_id],
    );
    let (status, body) = call(
        db.router(),
        "PUT",
        &strong_target_path,
        Some(&admin),
        Some(super_update),
    )
    .await;
    println!("N4_SUPER_UPDATE status={status} body={body}");
    assert_eq!(status, StatusCode::OK, "{body}");
    let super_created = create_employee(
        &db,
        &admin,
        "n4-super-create@lemon.test",
        strong_role["id"].as_str().unwrap(),
        &[store_id],
        &[warehouse_id],
    )
    .await;
    println!("N4_SUPER_CREATE status=201 body={super_created}");
    db.teardown().await;
}

#[tokio::test]
async fn m03_low_r6_catalog_unknown_status_is_explicit_422() {
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    let (_, product) = call(
        db.router(),
        "POST",
        "/api/v1/catalog/products",
        Some(&admin),
        Some(json!({"sku":"R6-P1","barcode":"R6-P1-BAR","name":"R6 商品","price":"1","currency":"HKD","unit":"件","custom_fields":{}})),
    )
    .await;
    let (status, body) = call(
        db.router(),
        "DELETE",
        &format!(
            "/api/v1/catalog/products/{}",
            product["id"].as_str().unwrap()
        ),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    for resource in ["products", "clients", "custom-fields"] {
        let (status, body) = call(
            db.router(),
            "GET",
            &format!("/api/v1/catalog/{resource}?status=bogus"),
            Some(&admin),
            None,
        )
        .await;
        println!("LOW_R6_CATALOG_{resource} status={status} body={body}");
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{resource}: {body}"
        );
        assert_eq!(body["code"], "VALIDATION_ERROR");
        assert!(body["message"].as_str().unwrap().contains("bogus"));
    }
    let (status, body) = call(
        db.router(),
        "GET",
        "/api/v1/catalog/products?status=all",
        Some(&admin),
        None,
    )
    .await;
    println!("LOW_R6_CATALOG_ALL status={status} total={}", body["total"]);
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["total"], 1);
    let spec = serde_json::to_value(lt_api::openapi::build_openapi()).unwrap();
    for resource in ["products", "clients", "custom-fields"] {
        assert!(
            spec["paths"][format!("/api/v1/catalog/{resource}")]["get"]["responses"]["422"]
                ["content"]["application/json"]
                .is_object()
        );
    }
    db.teardown().await;
}

#[tokio::test]
async fn m02_low_r6_identity_unknown_status_is_explicit_422() {
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    let role = create_role(&db, &admin, "R6 停用角色", json!(["product:read"])).await;
    let (status, body) = call(
        db.router(),
        "PUT",
        &format!("/api/v1/identity/roles/{}", role["id"].as_str().unwrap()),
        Some(&admin),
        Some(json!({"name":role["name"],"description":"","permissions":["product:read"],"is_active":false})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    for resource in ["employees", "roles", "stores", "warehouses"] {
        let (status, body) = call(
            db.router(),
            "GET",
            &format!("/api/v1/identity/{resource}?status=bogus"),
            Some(&admin),
            None,
        )
        .await;
        println!("LOW_R6_IDENTITY_{resource} status={status} body={body}");
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{resource}: {body}"
        );
        assert_eq!(body["code"], "VALIDATION_ERROR");
        assert!(body["message"].as_str().unwrap().contains("bogus"));
    }
    let (status, body) = call(
        db.router(),
        "GET",
        "/api/v1/identity/roles?status=all",
        Some(&admin),
        None,
    )
    .await;
    println!(
        "LOW_R6_IDENTITY_ALL status={status} total={}",
        body["total"]
    );
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["total"], 2);
    let spec = serde_json::to_value(lt_api::openapi::build_openapi()).unwrap();
    for resource in ["employees", "roles", "stores", "warehouses"] {
        assert!(
            spec["paths"][format!("/api/v1/identity/{resource}")]["get"]["responses"]["422"]
                ["content"]["application/json"]
                .is_object()
        );
    }
    db.teardown().await;
}

#[tokio::test]
async fn m02_n5_super_admin_takeover_chain_is_blocked_without_self_lockout() {
    // Given 受限 manager 與 Super Admin 同店；系統 Super Admin role 的權限碼集本來就是空。
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    let (store_id, warehouse_id) = initial_ids(&db).await;
    let manager_role = create_role(&db, &admin, "N5 受限管理員", json!(["identity:manage"])).await;
    let manager = create_employee(
        &db,
        &admin,
        "n5-manager@lemon.test",
        manager_role["id"].as_str().unwrap(),
        &[store_id],
        &[warehouse_id],
    )
    .await;
    let manager_token = login(db.router(), "n5-manager@lemon.test", PASSWORD).await;
    let admin_employee = employee_by_email(&db, &admin, "admin@lemon.test").await;
    let super_role_id = admin_employee["role_id"].clone();
    let empty_system_permissions: Vec<String> = sqlx::query_scalar(
        "select permission_code from role_permissions where role_id = $1 order by permission_code",
    )
    .bind(Uuid::parse_str(super_role_id.as_str().unwrap()).unwrap())
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert!(empty_system_permissions.is_empty());

    // A：非 Super Admin 指派系統角色給自己，必須 403；其後 identity:manage 仍有效。
    let mut self_attack = employee_update(&manager, "N5 A 自我提權", &[store_id], &[warehouse_id]);
    self_attack["role_id"] = super_role_id.clone();
    assert_identity_write_denied(
        &db,
        &manager_token,
        "PUT",
        &format!(
            "/api/v1/identity/employees/{}",
            manager["id"].as_str().unwrap()
        ),
        self_attack,
        StatusCode::FORBIDDEN,
        "N5_A_SELF_SYSTEM_ROLE",
    )
    .await;
    let (status, legal) = call(
        db.router(),
        "GET",
        "/api/v1/identity/roles?status=all",
        Some(&manager_token),
        None,
    )
    .await;
    println!("N5_A_MANAGER_STILL_VALID status={status} body={legal}");
    assert_eq!(
        status,
        StatusCode::OK,
        "攻擊後 identity:manage 必須仍有效：{legal}"
    );

    // E：真正 Super Admin 合法幫自己加同店 Scope，必須 200。
    let (status, scoped_admin) = call(
        db.router(),
        "PUT",
        &format!(
            "/api/v1/identity/employees/{}",
            admin_employee["id"].as_str().unwrap()
        ),
        Some(&admin),
        Some(employee_update(
            &admin_employee,
            "N5 E Super Admin 合法加 Scope",
            &[store_id],
            &[warehouse_id],
        )),
    )
    .await;
    println!("N5_E_SUPER_ADMIN_ADD_SCOPE status={status} body={scoped_admin}");
    assert_eq!(status, StatusCode::OK, "{scoped_admin}");

    // F：即使受保護帳號有重疊 Scope，受限 manager 改密碼／多欄仍 403，三表不變。
    let mut takeover = employee_update(
        &scoped_admin,
        "N5 F 接管 Super Admin",
        &[store_id],
        &[warehouse_id],
    );
    takeover["password"] = json!("N5-Attacker-Passw0rd!2026");
    takeover["role_id"] = super_role_id;
    assert_identity_write_denied(
        &db,
        &manager_token,
        "PUT",
        &format!(
            "/api/v1/identity/employees/{}",
            scoped_admin["id"].as_str().unwrap()
        ),
        takeover,
        StatusCode::FORBIDDEN,
        "N5_F_SUPER_ADMIN_TAKEOVER",
    )
    .await;

    // G：攻擊者新密碼 401；舊密碼仍可登入，證明 password_hash 沒被改。
    let (status, attack_login) = call(
        db.router(),
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({"email":"admin@lemon.test","password":"N5-Attacker-Passw0rd!2026"})),
    )
    .await;
    println!("N5_G_ATTACKER_PASSWORD status={status} body={attack_login}");
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{attack_login}");
    let old_admin = login(db.router(), "admin@lemon.test", "Str0ng-Passw0rd!2026").await;
    println!(
        "N5_G_OLD_PASSWORD status=200 token_present={}",
        !old_admin.is_empty()
    );
    db.teardown().await;
}

#[tokio::test]
async fn m02_n5_system_empty_scope_and_protected_account_side_paths() {
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    let (store_id, warehouse_id) = initial_ids(&db).await;
    let manager_role = create_role(&db, &admin, "N5 Side 管理員", json!(["identity:manage"])).await;
    let staff_role = create_role(&db, &admin, "N5 Side 店員", json!(["identity:manage"])).await;
    let empty_role = create_role(&db, &admin, "N5 明示零權限角色", json!([])).await;
    let manager = create_employee(
        &db,
        &admin,
        "n5-side-manager@lemon.test",
        manager_role["id"].as_str().unwrap(),
        &[store_id],
        &[warehouse_id],
    )
    .await;
    let target = create_employee(
        &db,
        &admin,
        "n5-side-target@lemon.test",
        staff_role["id"].as_str().unwrap(),
        &[store_id],
        &[warehouse_id],
    )
    .await;
    let manager_token = login(db.router(), "n5-side-manager@lemon.test", PASSWORD).await;
    let admin_employee = employee_by_email(&db, &admin, "admin@lemon.test").await;
    let organization_id: Uuid =
        sqlx::query_scalar("select organization_id from users where id = $1")
            .bind(Uuid::parse_str(admin_employee["id"].as_str().unwrap()).unwrap())
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let other_system_role = Uuid::new_v4();
    sqlx::query("insert into roles (id, organization_id, name, description, is_system) values ($1, $2, 'N5 Other System', 'system fixture', true)")
        .bind(other_system_role)
        .bind(organization_id)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query(
        "insert into role_permissions (role_id, permission_code) values ($1, 'identity:manage')",
    )
    .bind(other_system_role)
    .execute(&db.pool)
    .await
    .unwrap();
    let target_path = format!(
        "/api/v1/identity/employees/{}",
        target["id"].as_str().unwrap()
    );

    // 任何 is_system=true 角色（唔止 Super Admin）都禁止受限 caller 指派。
    let mut other_system =
        employee_update(&target, "N5 其他系統角色", &[store_id], &[warehouse_id]);
    other_system["role_id"] = json!(other_system_role);
    assert_identity_write_denied(
        &db,
        &manager_token,
        "PUT",
        &target_path,
        other_system,
        StatusCode::FORBIDDEN,
        "N5_OTHER_SYSTEM_ROLE",
    )
    .await;
    assert_identity_write_denied(
        &db,
        &manager_token,
        "POST",
        "/api/v1/identity/employees",
        json!({"name":"N5 POST 系統角色","email":"n5-post-system@lemon.test","password":PASSWORD,"role_id":other_system_role,"store_ids":[store_id],"warehouse_ids":[warehouse_id]}),
        StatusCode::FORBIDDEN,
        "N5_POST_SYSTEM_ROLE",
    )
    .await;
    let mut patch = employee_update(&manager, "N5 PATCH", &[store_id], &[warehouse_id]);
    patch["role_id"] = admin_employee["role_id"].clone();
    assert_identity_write_denied(
        &db,
        &manager_token,
        "PATCH",
        &format!(
            "/api/v1/identity/employees/{}",
            manager["id"].as_str().unwrap()
        ),
        patch,
        StatusCode::METHOD_NOT_ALLOWED,
        "N5_PATCH_SYSTEM_ROLE",
    )
    .await;

    // B：只改名都不得修改受保護帳號，唔使帶密碼或改角色。
    assert_identity_write_denied(
        &db,
        &manager_token,
        "PUT",
        &format!(
            "/api/v1/identity/employees/{}",
            admin_employee["id"].as_str().unwrap()
        ),
        employee_update(&admin_employee, "N5 B 只改名", &[], &[]),
        StatusCode::FORBIDDEN,
        "N5_B_PROTECTED_NAME_ONLY",
    )
    .await;

    // 非系統空權限角色係明示嘅「零權限／降權角色」，可授但唔會帶來任何新權限。
    let mut empty_update = employee_update(&target, "N5 零權限角色", &[store_id], &[warehouse_id]);
    empty_update["role_id"] = empty_role["id"].clone();
    let (status, empty_body) = call(
        db.router(),
        "PUT",
        &target_path,
        Some(&manager_token),
        Some(empty_update),
    )
    .await;
    println!("N5_NON_SYSTEM_EMPTY_ROLE status={status} body={empty_body} rule=explicit_zero_permission_role_allowed");
    assert_eq!(status, StatusCode::OK, "{empty_body}");

    // Super Admin 可以指派其他系統角色，亦可改受保護帳號。
    let mut super_assign = employee_update(
        &target,
        "N5 Super 指派系統角色",
        &[store_id],
        &[warehouse_id],
    );
    super_assign["role_id"] = json!(other_system_role);
    let (status, super_body) = call(
        db.router(),
        "PUT",
        &target_path,
        Some(&admin),
        Some(super_assign),
    )
    .await;
    println!("N5_SUPER_ASSIGN_SYSTEM status={status} body={super_body}");
    assert_eq!(status, StatusCode::OK, "{super_body}");
    let (status, super_body) = call(
        db.router(),
        "PUT",
        &format!(
            "/api/v1/identity/employees/{}",
            admin_employee["id"].as_str().unwrap()
        ),
        Some(&admin),
        Some(employee_update(
            &admin_employee,
            "N5 Super 改受保護帳號",
            &[],
            &[],
        )),
    )
    .await;
    println!("N5_SUPER_UPDATE_PROTECTED status={status} body={super_body}");
    assert_eq!(status, StatusCode::OK, "{super_body}");
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn m08_f01_employee_update_password_flag_and_denied_attempt() {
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
            organization: "N5 Audit".into(),
            issued_at: now - Duration::days(1),
            expires_at: now + Duration::days(30),
            license_id: format!("LIC-N5-{}", Uuid::new_v4()),
        },
    )
    .unwrap();
    let runtime = lt_enterprise::ee::EnterpriseRuntime::new(
        db.pool.clone(),
        keys.public_key_base64(),
        Some(&license),
        14,
    );
    let state = lt_api::AppState::new(
        db.pool.clone(),
        "0123456789abcdef0123456789abcdef".into(),
        3600,
    )
    .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
    let app = lt_api::build_router_with(state);
    let (status, setup) = common::send_json(
        app.clone(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{setup}");
    let admin = login(app.clone(), "admin@lemon.test", "Str0ng-Passw0rd!2026").await;
    let mut roles = Vec::new();
    for (name, permissions) in [
        ("N5 Audit Staff", json!(["product:read"])),
        ("N5 Audit Stock", json!(["stock:adjust"])),
        ("N5 Audit Manager", json!(["identity:manage"])),
    ] {
        let (status, role) = call(
            app.clone(),
            "POST",
            "/api/v1/identity/roles",
            Some(&admin),
            Some(json!({"name":name,"description":"audit","permissions":permissions})),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{role}");
        roles.push(role);
    }
    let (status, target) = call(
        app.clone(),
        "POST",
        "/api/v1/identity/employees",
        Some(&admin),
        Some(json!({"name":"N5 Audit Target","email":"n5-audit-target@lemon.test","password":PASSWORD,"role_id":roles[0]["id"],"store_ids":[],"warehouse_ids":[]})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{target}");
    let target_path = format!(
        "/api/v1/identity/employees/{}",
        target["id"].as_str().unwrap()
    );

    // 三次成功更新：只改名（false）、只改密碼（true）、密碼＋角色／名稱（true）。
    let name_update = employee_update(&target, "N5 Audit Name Only", &[], &[]);
    let (status, name_body) = call(
        app.clone(),
        "PUT",
        &target_path,
        Some(&admin),
        Some(name_update),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{name_body}");
    let mut password_only = employee_update(&name_body, "N5 Audit Name Only", &[], &[]);
    password_only["password"] = json!("N5-New-Passw0rd!2026");
    let (status, password_body) = call(
        app.clone(),
        "PUT",
        &target_path,
        Some(&admin),
        Some(password_only),
    )
    .await;
    println!("F01_PASSWORD_ONLY status={status} body={password_body}");
    assert_eq!(status, StatusCode::OK, "{password_body}");
    let mut role_password_update =
        employee_update(&password_body, "N5 Audit Role And Password", &[], &[]);
    role_password_update["role_id"] = roles[1]["id"].clone();
    role_password_update["password"] = json!("N5-Final-Passw0rd!2026");
    let (status, role_password_body) = call(
        app.clone(),
        "PUT",
        &target_path,
        Some(&admin),
        Some(role_password_update),
    )
    .await;
    println!("F01_PASSWORD_AND_ROLE status={status} body={role_password_body}");
    assert_eq!(status, StatusCode::OK, "{role_password_body}");

    // 非 Super Admin 攻擊受保護帳號不得產生成功 employee.updated audit。
    let (status, _manager) = call(
        app.clone(),
        "POST",
        "/api/v1/identity/employees",
        Some(&admin),
        Some(json!({"name":"N5 Audit Manager","email":"n5-audit-manager@lemon.test","password":PASSWORD,"role_id":roles[2]["id"],"store_ids":[],"warehouse_ids":[]})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let manager_token = login(app.clone(), "n5-audit-manager@lemon.test", PASSWORD).await;
    let admin_employee = {
        let (status, page) = call(
            app.clone(),
            "GET",
            "/api/v1/identity/employees?q=admin@lemon.test&status=all",
            Some(&admin),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{page}");
        page["items"][0].clone()
    };
    let mut denied = employee_update(&admin_employee, "N5 Audit Denied", &[], &[]);
    denied["password"] = json!("N5-Denied-Passw0rd!2026");
    let (status, denied_body) = call(
        app.clone(),
        "PUT",
        &format!(
            "/api/v1/identity/employees/{}",
            admin_employee["id"].as_str().unwrap()
        ),
        Some(&manager_token),
        Some(denied),
    )
    .await;
    println!("N5_AUDIT_DENIED status={status} body={denied_body}");
    assert_eq!(status, StatusCode::FORBIDDEN, "{denied_body}");

    let rows: Vec<(String, Value, Value)> = sqlx::query_as(
        "select action,before_snapshot,after_snapshot from audit_logs where action='identity.employee.updated' order by occurred_at,id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    println!("F01_AUDIT_ROWS count={} rows={rows:?}", rows.len());
    assert_eq!(
        rows.len(),
        3,
        "失敗攻擊不得寫成功 audit；只能有三次成功更新"
    );
    assert_eq!(rows[0].1["role"], "N5 Audit Staff");
    assert_eq!(rows[0].2["role"], "N5 Audit Staff");
    assert_eq!(rows[0].2["password_changed"], false);
    assert_eq!(rows[1].2["password_changed"], true);
    assert_eq!(rows[2].2["password_changed"], true);
    assert_eq!(rows[2].1["role"], "N5 Audit Staff");
    assert_eq!(rows[2].2["role"], "N5 Audit Stock");
    assert!(rows
        .iter()
        .all(|(_, before, after)| !before.is_null() && !after.is_null()));
    assert!(!rows.iter().any(
        |(_, before, after)| before.to_string().contains("password_hash")
            || after.to_string().contains("password_hash")
    ));
    db.teardown().await;
}

#[tokio::test]
async fn m02_f03_unknown_role_id_is_422_and_unassignable_role_is_403() {
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    let (store_id, warehouse_id) = initial_ids(&db).await;
    let manager_role = create_role(&db, &admin, "F03 管理員", json!(["identity:manage"])).await;
    let strong_role = create_role(&db, &admin, "F03 合法不可授角色", json!(["stock:adjust"])).await;
    let manager = create_employee(
        &db,
        &admin,
        "f03-manager@lemon.test",
        manager_role["id"].as_str().unwrap(),
        &[store_id],
        &[warehouse_id],
    )
    .await;
    let target = create_employee(
        &db,
        &admin,
        "f03-target@lemon.test",
        manager_role["id"].as_str().unwrap(),
        &[store_id],
        &[warehouse_id],
    )
    .await;
    let manager_token = login(db.router(), "f03-manager@lemon.test", PASSWORD).await;
    let unknown_role = Uuid::new_v4();
    let mut unknown_update = employee_update(&target, "F03 Unknown", &[store_id], &[warehouse_id]);
    unknown_update["role_id"] = json!(unknown_role);
    assert_identity_write_denied(
        &db,
        &manager_token,
        "PUT",
        &format!(
            "/api/v1/identity/employees/{}",
            target["id"].as_str().unwrap()
        ),
        unknown_update,
        StatusCode::UNPROCESSABLE_ENTITY,
        "F03_UNKNOWN_ROLE_PUT",
    )
    .await;
    assert_identity_write_denied(
        &db,
        &manager_token,
        "POST",
        "/api/v1/identity/employees",
        json!({"name":"F03 Unknown POST","email":"f03-unknown@lemon.test","password":PASSWORD,"role_id":unknown_role,"store_ids":[store_id],"warehouse_ids":[warehouse_id]}),
        StatusCode::UNPROCESSABLE_ENTITY,
        "F03_UNKNOWN_ROLE_POST",
    )
    .await;
    let mut strong_update = employee_update(&target, "F03 Strong", &[store_id], &[warehouse_id]);
    strong_update["role_id"] = strong_role["id"].clone();
    assert_identity_write_denied(
        &db,
        &manager_token,
        "PUT",
        &format!(
            "/api/v1/identity/employees/{}",
            target["id"].as_str().unwrap()
        ),
        strong_update,
        StatusCode::FORBIDDEN,
        "F03_LEGAL_UNASSIGNABLE_ROLE",
    )
    .await;
    assert!(manager["id"].is_string());
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn m08_f04_cross_org_employee_write_is_403_without_partial_commit_or_audit() {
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
            organization: "F04 Audit".into(),
            issued_at: now - Duration::days(1),
            expires_at: now + Duration::days(30),
            license_id: format!("LIC-F04-{}", Uuid::new_v4()),
        },
    )
    .unwrap();
    let runtime = lt_enterprise::ee::EnterpriseRuntime::new(
        db.pool.clone(),
        keys.public_key_base64(),
        Some(&license),
        14,
    );
    let state = lt_api::AppState::new(
        db.pool.clone(),
        "0123456789abcdef0123456789abcdef".into(),
        3600,
    )
    .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
    let app = lt_api::build_router_with(state);
    let (status, setup) = common::send_json(
        app.clone(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{setup}");
    let admin = login(app.clone(), "admin@lemon.test", "Str0ng-Passw0rd!2026").await;
    let (store_id, warehouse_id) = initial_ids(&db).await;
    let (_, manager_role) = call(
        app.clone(),
        "POST",
        "/api/v1/identity/roles",
        Some(&admin),
        Some(json!({"name":"F04 Manager","description":"","permissions":["identity:manage"]})),
    )
    .await;
    let (_, manager) = call(
        app.clone(),
        "POST",
        "/api/v1/identity/employees",
        Some(&admin),
        Some(json!({"name":"F04 Manager","email":"f04-manager@lemon.test","password":PASSWORD,"role_id":manager_role["id"],"store_ids":[store_id],"warehouse_ids":[warehouse_id]})),
    )
    .await;
    let manager_token = login(app.clone(), "f04-manager@lemon.test", PASSWORD).await;

    // 以 SQL 造第二個 org 的 role／employee／store／warehouse，繞過 single_organization()。
    let other_org = Uuid::new_v4();
    let other_store = Uuid::new_v4();
    let other_warehouse = Uuid::new_v4();
    let other_role = Uuid::new_v4();
    let other_user = Uuid::new_v4();
    for (sql, binds) in [
        ("insert into organizations (id,name,base_currency) values ($1,'F04 Other Org','HKD')", vec![other_org]),
        ("insert into stores (id,organization_id,name,code) values ($1,$2,'F04 Other Store','F04S')", vec![other_store, other_org]),
        ("insert into warehouses (id,store_id,name,code) values ($1,$2,'F04 Other Warehouse','F04W')", vec![other_warehouse, other_store]),
        ("insert into roles (id,organization_id,name,description) values ($1,$2,'F04 Other Role','cross org')", vec![other_role, other_org]),
        ("insert into role_permissions (role_id,permission_code) values ($1,'identity:manage')", vec![other_role]),
        ("insert into users (id,organization_id,name,email,role,password_hash) values ($1,$2,'F04 Other User','f04-other@lemon.test','F04 Other Role','unused')", vec![other_user, other_org]),
        ("insert into employee_roles (user_id,role_id) values ($1,$2)", vec![other_user, other_role]),
        ("insert into employee_store_scopes (user_id,store_id) values ($1,$2)", vec![other_user, other_store]),
        ("insert into employee_warehouse_scopes (user_id,warehouse_id) values ($1,$2)", vec![other_user, other_warehouse]),
    ] {
        let mut query = sqlx::query(sql);
        for bind in binds {
            query = query.bind(bind);
        }
        query.execute(&db.pool).await.unwrap();
    }
    let target = json!({"id":other_user,"email":"f04-other@lemon.test","role_id":other_role});
    let target_path = format!("/api/v1/identity/employees/{other_user}");
    let audit_count = || async {
        sqlx::query_scalar::<_, i64>(
            "select count(*) from audit_logs where action='identity.employee.updated'",
        )
        .fetch_one(&db.pool)
        .await
        .unwrap()
    };

    // Super Admin 舊路徑會先 commit，再因 actor/entity 不同 org 而 audit 500；必須改為寫入前 403。
    let before = identity_assignment_state(&db).await;
    let audit_before = audit_count().await;
    let mut super_attack = employee_update(
        &target,
        "F04 Cross Org Commit",
        &[other_store],
        &[other_warehouse],
    );
    super_attack["password"] = json!("F04-Attack-Passw0rd!2026");
    let (super_status, super_body) = call(
        app.clone(),
        "PUT",
        &target_path,
        Some(&admin),
        Some(super_attack),
    )
    .await;
    let super_after = identity_assignment_state(&db).await;
    let super_audit_after = audit_count().await;
    println!("F04_SUPER_CROSS_ORG status={super_status} body={super_body} before={before} after={super_after} audit_before={audit_before} audit_after={super_audit_after}");
    assert_eq!(super_status, StatusCode::FORBIDDEN, "{super_body}");
    assert_eq!(before, super_after, "跨 org 寫入必須三表零變更");
    assert_eq!(
        super_audit_after, audit_before,
        "跨 org 失敗不得新增成功審計"
    );

    // 受限 manager 同樣 403 零變更；POST 帶跨 org role／scope 亦在寫入前拒絕。
    let manager_attack = employee_update(
        &target,
        "F04 Manager Cross Org",
        &[other_store],
        &[other_warehouse],
    );
    assert_identity_write_denied(
        &db,
        &manager_token,
        "PUT",
        &target_path,
        manager_attack,
        StatusCode::FORBIDDEN,
        "F04_MANAGER_CROSS_ORG",
    )
    .await;
    assert_identity_write_denied(
        &db,
        &admin,
        "POST",
        "/api/v1/identity/employees",
        json!({"name":"F04 Cross Org POST","email":"f04-cross-post@lemon.test","password":PASSWORD,"role_id":other_role,"store_ids":[other_store],"warehouse_ids":[other_warehouse]}),
        StatusCode::FORBIDDEN,
        "F04_CROSS_ORG_POST",
    )
    .await;
    assert_eq!(
        audit_count().await,
        audit_before,
        "所有失敗路徑均零成功審計"
    );
    assert!(manager["id"].is_string());
    db.teardown().await;
}

#[cfg(feature = "ee")]
#[tokio::test]
async fn m08_identity_all_cross_org_resource_writes_are_403_and_same_org_paths_work() {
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
            organization: "Identity Org Guard".into(),
            issued_at: now - Duration::days(1),
            expires_at: now + Duration::days(30),
            license_id: format!("LIC-ORG-{}", Uuid::new_v4()),
        },
    )
    .unwrap();
    let runtime = lt_enterprise::ee::EnterpriseRuntime::new(
        db.pool.clone(),
        keys.public_key_base64(),
        Some(&license),
        14,
    );
    let state = lt_api::AppState::new(
        db.pool.clone(),
        "0123456789abcdef0123456789abcdef".into(),
        3600,
    )
    .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
    let app = lt_api::build_router_with(state);
    let (status, setup) = common::send_json(
        app.clone(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{setup}");
    let admin = login(app.clone(), "admin@lemon.test", "Str0ng-Passw0rd!2026").await;
    let (store_id, warehouse_id) = initial_ids(&db).await;
    let (_, role) = call(
        app.clone(),
        "POST",
        "/api/v1/identity/roles",
        Some(&admin),
        Some(json!({"name":"Org Guard Target","description":"","permissions":["identity:manage"]})),
    )
    .await;
    let (_, employee) = call(
        app.clone(),
        "POST",
        "/api/v1/identity/employees",
        Some(&admin),
        Some(json!({"name":"Org Guard Employee","email":"org-guard-employee@lemon.test","password":PASSWORD,"role_id":role["id"],"store_ids":[store_id],"warehouse_ids":[warehouse_id]})),
    )
    .await;

    // 第二個 org 的 Super Admin；primary org 仍是 org#1，POST 不得靜默落 org#1。
    let other_org = Uuid::new_v4();
    let other_admin = Uuid::new_v4();
    sqlx::query("insert into organizations (id,name,base_currency) values ($1,'Other Org','HKD')")
        .bind(other_org)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("insert into users (id,organization_id,name,email,role,password_hash,is_super_admin) values ($1,$2,'Other Admin','other-admin@lemon.test','Super Admin',$3,true)")
        .bind(other_admin)
        .bind(other_org)
        .bind(lt_foundation::auth::hash_password(PASSWORD).unwrap())
        .execute(&db.pool)
        .await
        .unwrap();
    let other_token = login(app.clone(), "other-admin@lemon.test", PASSWORD).await;

    // Role：跨 org update/delete；org#2 caller create 不得落 org#1。
    assert_app_write_denied_with_audit(&db, app.clone(), &other_token, "PUT", &format!("/api/v1/identity/roles/{}", role["id"].as_str().unwrap()), json!({"name":"Cross Org Role","description":"","permissions":["product:read"],"is_active":true}), "CLASS_ROLE_PUT").await;
    assert_app_write_denied_with_audit(
        &db,
        app.clone(),
        &other_token,
        "DELETE",
        &format!("/api/v1/identity/roles/{}", role["id"].as_str().unwrap()),
        json!(null),
        "CLASS_ROLE_DELETE",
    )
    .await;
    assert_app_write_denied_with_audit(
        &db,
        app.clone(),
        &other_token,
        "POST",
        "/api/v1/identity/roles",
        json!({"name":"Cross Org Create Role","description":"","permissions":["product:read"]}),
        "CLASS_ROLE_POST",
    )
    .await;

    // Employee：跨 org update/delete/create。
    let employee_path = format!(
        "/api/v1/identity/employees/{}",
        employee["id"].as_str().unwrap()
    );
    assert_app_write_denied_with_audit(
        &db,
        app.clone(),
        &other_token,
        "PUT",
        &employee_path,
        employee_update(
            &employee,
            "Cross Org Employee",
            &[store_id],
            &[warehouse_id],
        ),
        "CLASS_EMPLOYEE_PUT",
    )
    .await;
    assert_app_write_denied_with_audit(
        &db,
        app.clone(),
        &other_token,
        "DELETE",
        &employee_path,
        json!(null),
        "CLASS_EMPLOYEE_DELETE",
    )
    .await;
    assert_app_write_denied_with_audit(&db, app.clone(), &other_token, "POST", "/api/v1/identity/employees", json!({"name":"Cross Org Employee Create","email":"cross-org-employee@lemon.test","password":PASSWORD,"role_id":role["id"],"store_ids":[store_id],"warehouse_ids":[warehouse_id]}), "CLASS_EMPLOYEE_POST").await;

    // Store：跨 org update/delete/create。
    let store_path = format!("/api/v1/identity/stores/{store_id}");
    assert_app_write_denied_with_audit(&db, app.clone(), &other_token, "PUT", &store_path, json!({"code":"S01","name":"Cross Org Store","default_pos_warehouse_id":null,"is_active":true}), "CLASS_STORE_PUT").await;
    assert_app_write_denied_with_audit(
        &db,
        app.clone(),
        &other_token,
        "DELETE",
        &store_path,
        json!(null),
        "CLASS_STORE_DELETE",
    )
    .await;
    assert_app_write_denied_with_audit(
        &db,
        app.clone(),
        &other_token,
        "POST",
        "/api/v1/identity/stores",
        json!({"code":"OTHER","name":"Cross Org Store Create"}),
        "CLASS_STORE_POST",
    )
    .await;

    // Warehouse：跨 org update/delete/create。
    let warehouse_path = format!("/api/v1/identity/warehouses/{warehouse_id}");
    assert_app_write_denied_with_audit(&db, app.clone(), &other_token, "PUT", &warehouse_path, json!({"store_id":store_id,"code":"WH01","name":"Cross Org Warehouse","is_default":true,"allow_negative_stock":false,"is_active":true}), "CLASS_WAREHOUSE_PUT").await;
    assert_app_write_denied_with_audit(
        &db,
        app.clone(),
        &other_token,
        "DELETE",
        &warehouse_path,
        json!(null),
        "CLASS_WAREHOUSE_DELETE",
    )
    .await;
    assert_app_write_denied_with_audit(&db, app.clone(), &other_token, "POST", "/api/v1/identity/warehouses", json!({"store_id":store_id,"code":"OTHER","name":"Cross Org Warehouse Create","allow_negative_stock":false}), "CLASS_WAREHOUSE_POST").await;

    // 同 org 正路：role／employee／store／warehouse 的 201／200／204 全部不得誤殺。
    let (status, positive_role) = call(
        app.clone(),
        "POST",
        "/api/v1/identity/roles",
        Some(&admin),
        Some(json!({"name":"Org Guard Positive","description":"","permissions":["product:read"]})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{positive_role}");
    let positive_role_id = positive_role["id"].as_str().unwrap();
    let (status, body) = call(app.clone(), "PUT", &format!("/api/v1/identity/roles/{positive_role_id}"), Some(&admin), Some(json!({"name":"Org Guard Positive Updated","description":"","permissions":["product:read","product:write"],"is_active":true}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, positive_employee) = call(app.clone(), "POST", "/api/v1/identity/employees", Some(&admin), Some(json!({"name":"Org Guard Positive Employee","email":"org-guard-positive@lemon.test","password":PASSWORD,"role_id":positive_role_id,"store_ids":[],"warehouse_ids":[]}))).await;
    assert_eq!(status, StatusCode::CREATED, "{positive_employee}");
    let (status, body) = call(
        app.clone(),
        "PUT",
        &format!(
            "/api/v1/identity/employees/{}",
            positive_employee["id"].as_str().unwrap()
        ),
        Some(&admin),
        Some(employee_update(
            &positive_employee,
            "Org Guard Positive Employee Updated",
            &[],
            &[],
        )),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = call(
        app.clone(),
        "DELETE",
        &format!(
            "/api/v1/identity/employees/{}",
            positive_employee["id"].as_str().unwrap()
        ),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (status, positive_store) = call(
        app.clone(),
        "POST",
        "/api/v1/identity/stores",
        Some(&admin),
        Some(json!({"code":"S99","name":"Org Guard Positive Store"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{positive_store}");
    let positive_store_id = Uuid::parse_str(positive_store["id"].as_str().unwrap()).unwrap();
    let (status, body) = call(app.clone(), "PUT", &format!("/api/v1/identity/stores/{positive_store_id}"), Some(&admin), Some(json!({"code":"S99","name":"Org Guard Positive Store Updated","default_pos_warehouse_id":null,"is_active":true}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, positive_warehouse) = call(app.clone(), "POST", "/api/v1/identity/warehouses", Some(&admin), Some(json!({"store_id":positive_store_id,"code":"WH99","name":"Org Guard Positive Warehouse","allow_negative_stock":false}))).await;
    assert_eq!(status, StatusCode::CREATED, "{positive_warehouse}");
    let positive_warehouse_id =
        Uuid::parse_str(positive_warehouse["id"].as_str().unwrap()).unwrap();
    let (status, body) = call(app.clone(), "PUT", &format!("/api/v1/identity/warehouses/{positive_warehouse_id}"), Some(&admin), Some(json!({"store_id":positive_store_id,"code":"WH99","name":"Org Guard Positive Warehouse Updated","is_default":false,"allow_negative_stock":false,"is_active":true}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    for (kind, id) in [
        ("warehouses", positive_warehouse_id),
        ("stores", positive_store_id),
    ] {
        let (status, body) = call(
            app.clone(),
            "DELETE",
            &format!("/api/v1/identity/{kind}/{id}"),
            Some(&admin),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{kind}: {body}");
    }
    let (status, delete_role) = call(
        app.clone(),
        "POST",
        "/api/v1/identity/roles",
        Some(&admin),
        Some(json!({"name":"Org Guard Positive Delete","description":"","permissions":[]})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{delete_role}");
    let (status, body) = call(
        app.clone(),
        "DELETE",
        &format!(
            "/api/v1/identity/roles/{}",
            delete_role["id"].as_str().unwrap()
        ),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");

    // 真實 EE Audit Log 寫入失敗：商業更新與 audit 必須同時 rollback。
    let before_failed_audit = identity_write_state(&db).await;
    let audit_before_failed_audit: i64 = sqlx::query_scalar("select count(*) from audit_logs")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    sqlx::query("drop function append_audit_log(jsonb)")
        .execute(&db.pool)
        .await
        .unwrap();
    let (status, body) = call(
        app.clone(),
        "PUT",
        &format!("/api/v1/identity/roles/{positive_role_id}"),
        Some(&admin),
        Some(json!({"name":"Must Roll Back Real EE Audit","description":"","permissions":["product:read"],"is_active":true})),
    )
    .await;
    let after_failed_audit = identity_write_state(&db).await;
    let audit_after_failed_audit: i64 = sqlx::query_scalar("select count(*) from audit_logs")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    println!("REAL_EE_AUDIT_FAILURE status={status} before={before_failed_audit} after={after_failed_audit} audit_before={audit_before_failed_audit} audit_after={audit_after_failed_audit}");
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
    assert_eq!(before_failed_audit, after_failed_audit);
    assert_eq!(audit_before_failed_audit, audit_after_failed_audit);
    println!("CLASS_SAME_ORG_POSITIVE role=201/200/204 employee=201/200/204 store=201/200/204 warehouse=201/200/204");
    db.teardown().await;
}

#[tokio::test]
async fn m02_audit_failure_rolls_back_employee_and_role_updates() {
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
    let admin = setup_admin(&db).await;
    let (store_id, warehouse_id) = initial_ids(&db).await;
    let role = create_role(&db, &admin, "Audit Rollback Role", json!(["product:read"])).await;
    let employee = create_employee(
        &db,
        &admin,
        "audit-rollback@lemon.test",
        role["id"].as_str().unwrap(),
        &[store_id],
        &[warehouse_id],
    )
    .await;
    let state = lt_api::AppState::new(
        db.pool.clone(),
        "0123456789abcdef0123456789abcdef".into(),
        3600,
    )
    .with_enterprise_services(
        std::sync::Arc::new(lt_enterprise::license::CeLicenseValidator),
        std::sync::Arc::new(FailingAudit),
    );
    let failing_app = lt_api::build_router_with(state);

    let before_employee = identity_write_state(&db).await;
    let (status, body) = call(
        failing_app.clone(),
        "PUT",
        &format!(
            "/api/v1/identity/employees/{}",
            employee["id"].as_str().unwrap()
        ),
        Some(&admin),
        Some(employee_update(
            &employee,
            "Audit Must Roll Back",
            &[store_id],
            &[warehouse_id],
        )),
    )
    .await;
    let after_employee = identity_write_state(&db).await;
    println!("AUDIT_FAILURE_EMPLOYEE status={status} body={body} before={before_employee} after={after_employee}");
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
    assert_eq!(
        before_employee, after_employee,
        "audit 失敗時 employee 必須 rollback"
    );

    let before_role = identity_write_state(&db).await;
    let (status, body) = call(failing_app, "PUT", &format!("/api/v1/identity/roles/{}", role["id"].as_str().unwrap()), Some(&admin), Some(json!({"name":"Audit Must Roll Back Role","description":"","permissions":["product:read"],"is_active":true}))).await;
    let after_role = identity_write_state(&db).await;
    println!(
        "AUDIT_FAILURE_ROLE status={status} body={body} before={before_role} after={after_role}"
    );
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
    assert_eq!(before_role, after_role, "audit 失敗時 role 必須 rollback");
    db.teardown().await;
}
