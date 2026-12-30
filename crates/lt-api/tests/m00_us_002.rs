//! M00-US-002（M02-identity）AC 探針：登入刷新、RBAC、Scope、SSO Provider 與四大主檔 CRUD。

mod common;

use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Extension, State};
use axum::http::{Request, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use lt_api::middleware::RequiredPermission;
use lt_api::{AppState, AuthContext, ExternalAuthProviderStub};
use serde_json::{json, Value};
use uuid::Uuid;

async fn setup_admin(db: &common::TestDb) -> String {
    let (status, body) = common::send_json(
        db.router(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "setup: {body}");
    login(db.router(), "admin@lemon.test", "Str0ng-Passw0rd!2026").await["token"]
        .as_str()
        .unwrap()
        .to_string()
}

async fn login(app: Router, email: &str, password: &str) -> Value {
    let (status, body) = common::send_json(
        app,
        common::post_json(
            "/api/v1/auth/login",
            &json!({ "email": email, "password": password }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "login: {body}");
    body
}

fn request(method: &str, path: &str, token: Option<&str>, body: Option<Value>) -> Request<Body> {
    let mut builder = Request::builder().method(method).uri(path);
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    if let Some(body) = body {
        builder
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    } else {
        builder.body(Body::empty()).unwrap()
    }
}

async fn call(
    app: Router,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    common::send_json(app, request(method, path, token, body)).await
}

async fn initial_ids(db: &common::TestDb) -> (Uuid, Uuid, Uuid) {
    sqlx::query_as("select o.id, s.id, w.id from organizations o, stores s, warehouses w where s.organization_id = o.id and w.store_id = s.id")
        .fetch_one(&db.pool)
        .await
        .unwrap()
}

async fn baseline_snapshot(db: &common::TestDb) -> Vec<(String, i64, i64)> {
    sqlx::query_as::<_, (String, i64, i64)>("select 'roles', count(*), coalesce(sum(xmax::text::bigint),0)::bigint from roles union all select 'employee_roles', count(*), coalesce(sum(xmax::text::bigint),0)::bigint from employee_roles union all select 'stores', count(*), coalesce(sum(xmax::text::bigint),0)::bigint from stores order by 1")
        .fetch_all(&db.pool)
        .await
        .unwrap()
}

async fn create_role(app: Router, token: &str, name: &str, permissions: Value) -> Value {
    let (status, body) = call(
        app,
        "POST",
        "/api/v1/identity/roles",
        Some(token),
        Some(json!({ "name": name, "description": "店員權限", "permissions": permissions })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create role: {body}");
    body
}

async fn create_employee(
    app: Router,
    token: &str,
    role_id: &str,
    store_id: Uuid,
    warehouse_id: Uuid,
    email: &str,
) -> Value {
    let (status, body) = call(
        app,
        "POST",
        "/api/v1/identity/employees",
        Some(token),
        Some(json!({
            "name": "店員甲", "email": email, "password": "Clerk-Passw0rd!2026",
            "role_id": role_id, "store_ids": [store_id], "warehouse_ids": [warehouse_id]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create employee: {body}");
    body
}

async fn probe_router(state: AppState) -> Router {
    Router::new()
        .route("/api/v1/stock/records", get(list_stock).post(adjust_stock))
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            lt_api::middleware::rbac_scope,
        ))
        .layer(Extension(RequiredPermission::new("stock:adjust")))
        .with_state(state)
}

async fn list_stock(
    Extension(auth): Extension<AuthContext>,
    State(state): State<AppState>,
) -> Json<Value> {
    let pool = state.db.unwrap();
    let rows: Vec<(Uuid, Uuid)> = if auth.is_super_admin {
        sqlx::query_as("select id, warehouse_id from stock_adjustment_probe order by id")
            .fetch_all(&pool)
            .await
            .unwrap()
    } else {
        sqlx::query_as("select id, warehouse_id from stock_adjustment_probe where warehouse_id = any($1) order by id")
            .bind(&auth.warehouse_ids).fetch_all(&pool).await.unwrap()
    };
    Json(json!(rows
        .into_iter()
        .map(|(id, warehouse_id)| json!({"id": id, "warehouse_id": warehouse_id}))
        .collect::<Vec<_>>()))
}

async fn adjust_stock(State(state): State<AppState>) -> impl IntoResponse {
    let pool = state.db.unwrap();
    sqlx::query("insert into stock_adjustment_probe (id, warehouse_id) values ($1, (select warehouse_id from stock_adjustment_probe limit 1))")
        .bind(Uuid::new_v4()).execute(&pool).await.unwrap();
    StatusCode::CREATED
}

#[tokio::test]
async fn m02_ac1_login_and_session_validation() {
    // Given 初始化管理員與啟用員工，密碼以 Argon2id 儲存
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    let (_, store_id, warehouse_id) = initial_ids(&db).await;
    let role = create_role(db.router(), &admin, "店員", json!(["product:read"])).await;
    create_employee(
        db.router(),
        &admin,
        role["id"].as_str().unwrap(),
        store_id,
        warehouse_id,
        "clerk@lemon.test",
    )
    .await;
    let hash: String =
        sqlx::query_scalar("select password_hash from users where email = 'clerk@lemon.test'")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert!(hash.starts_with("$argon2id$"), "密碼必須使用 Argon2id");

    // F-5：空欄位保留 M01 的欄位級 details 契約
    let (status, validation) = call(
        db.router(),
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({"email":"","password":""})),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let fields: Vec<&str> = validation["details"]
        .as_array()
        .unwrap()
        .iter()
        .map(|detail| detail["field"].as_str().unwrap())
        .collect();
    assert_eq!(fields, ["email", "password"]);

    // When 正確憑證登入並刷新，Then access token 可用且 refresh 會輪換
    let session = login(db.router(), "clerk@lemon.test", "Clerk-Passw0rd!2026").await;
    assert!(session["expires_in"].as_i64().unwrap() > 0);
    assert!(!session["refresh_token"].as_str().unwrap().is_empty());
    let (status, me) = call(
        db.router(),
        "GET",
        "/api/v1/auth/me",
        Some(session["token"].as_str().unwrap()),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{me}");
    let (status, refreshed) = call(
        db.router(),
        "POST",
        "/api/v1/auth/refresh",
        None,
        Some(json!({"refresh_token": session["refresh_token"]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{refreshed}");
    assert_ne!(refreshed["refresh_token"], session["refresh_token"]);
    let (status, _) = call(
        db.router(),
        "POST",
        "/api/v1/auth/refresh",
        None,
        Some(json!({"refresh_token": session["refresh_token"]})),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // 錯密碼與停用帳號皆 401
    let (status, _) = call(
        db.router(),
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({"email":"clerk@lemon.test","password":"wrong"})),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let employee_id: Uuid =
        sqlx::query_scalar("select id from users where email = 'clerk@lemon.test'")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let (status, _) = call(
        db.router(),
        "DELETE",
        &format!("/api/v1/identity/employees/{employee_id}"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(
        db.router(),
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({"email":"clerk@lemon.test","password":"Clerk-Passw0rd!2026"})),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    db.teardown().await;
}

#[tokio::test]
async fn m02_ac2_rbac_denies_stock_adjust_without_data_change() {
    // Given 店員只有 pos:create 與 product:read，沒有 stock:adjust
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    let (_, store_id, warehouse_id) = initial_ids(&db).await;
    sqlx::query(
        "create table stock_adjustment_probe (id uuid primary key, warehouse_id uuid not null)",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query("insert into stock_adjustment_probe values ($1, $2)")
        .bind(Uuid::new_v4())
        .bind(warehouse_id)
        .execute(&db.pool)
        .await
        .unwrap();
    let role = create_role(
        db.router(),
        &admin,
        "POS Cashier",
        json!(["pos:create", "product:read"]),
    )
    .await;
    create_employee(
        db.router(),
        &admin,
        role["id"].as_str().unwrap(),
        store_id,
        warehouse_id,
        "cashier@lemon.test",
    )
    .await;
    let token = login(db.router(), "cashier@lemon.test", "Clerk-Passw0rd!2026").await["token"]
        .as_str()
        .unwrap()
        .to_string();

    // When 直接呼叫盤點調整端點，Then 中介層 403 且零資料變更
    let before: i64 = sqlx::query_scalar("select count(*) from stock_adjustment_probe")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let (status, body) = call(
        probe_router(db.app_state()).await,
        "POST",
        "/api/v1/stock/records",
        Some(&token),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["code"], "AUTH_SCOPE_DENIED");
    let after: i64 = sqlx::query_scalar("select count(*) from stock_adjustment_probe")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(before, after, "403 請求不得進入 handler 寫資料");
    db.teardown().await;
}

#[tokio::test]
async fn m02_ac3_store_and_warehouse_scope_isolation() {
    // Given 員工 A 只有門店 1／倉庫 1，資料庫另有門店 2／倉庫 2
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    let (_, store1, warehouse1) = initial_ids(&db).await;
    let (status, store2) = call(
        db.router(),
        "POST",
        "/api/v1/identity/stores",
        Some(&admin),
        Some(json!({"code":"S02","name":"門店 2"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{store2}");
    let (status, warehouse2) = call(db.router(), "POST", "/api/v1/identity/warehouses", Some(&admin), Some(json!({"store_id":store2["id"],"code":"WH02","name":"倉庫 2","allow_negative_stock":false}))).await;
    assert_eq!(status, StatusCode::CREATED, "{warehouse2}");
    sqlx::query(
        "create table stock_adjustment_probe (id uuid primary key, warehouse_id uuid not null)",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    for warehouse in [
        warehouse1,
        Uuid::parse_str(warehouse2["id"].as_str().unwrap()).unwrap(),
    ] {
        sqlx::query("insert into stock_adjustment_probe values ($1, $2)")
            .bind(Uuid::new_v4())
            .bind(warehouse)
            .execute(&db.pool)
            .await
            .unwrap();
    }
    let role = create_role(
        db.router(),
        &admin,
        "倉管",
        json!(["stock:read", "stock:adjust"]),
    )
    .await;
    create_employee(
        db.router(),
        &admin,
        role["id"].as_str().unwrap(),
        store1,
        warehouse1,
        "scope@lemon.test",
    )
    .await;
    let token = login(db.router(), "scope@lemon.test", "Clerk-Passw0rd!2026").await["token"]
        .as_str()
        .unwrap()
        .to_string();

    // When 查詢库存，Then 只回授權倉庫；When 跨倉寫入，Then 403 且零變更
    let (status, rows) = call(
        probe_router(db.app_state()).await,
        "GET",
        "/api/v1/stock/records",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{rows}");
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(rows[0]["warehouse_id"], warehouse1.to_string());
    let before: i64 = sqlx::query_scalar("select count(*) from stock_adjustment_probe")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let mut req = request(
        "POST",
        "/api/v1/stock/records",
        Some(&token),
        Some(json!({})),
    );
    req.headers_mut().insert(
        "x-warehouse-id",
        warehouse2["id"].as_str().unwrap().parse().unwrap(),
    );
    let (status, body) = common::send_json(probe_router(db.app_state()).await, req).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let after: i64 = sqlx::query_scalar("select count(*) from stock_adjustment_probe")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(before, after);

    // 跨門店寫入同樣由中介層 403 攔截，且零資料變更
    let mut req = request(
        "POST",
        "/api/v1/stock/records",
        Some(&token),
        Some(json!({})),
    );
    req.headers_mut().insert(
        "x-store-id",
        store2["id"].as_str().unwrap().parse().unwrap(),
    );
    let (status, body) = common::send_json(probe_router(db.app_state()).await, req).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let final_count: i64 = sqlx::query_scalar("select count(*) from stock_adjustment_probe")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(before, final_count);
    db.teardown().await;
}

#[tokio::test]
async fn m02_ac4_external_auth_provider_stub_maps_local_role() {
    // Given CE 本機帳密可用；掛載 OIDC Stub 時不改登入路由與 RBAC
    let db = common::TestDb::new().await;
    let admin_token = setup_admin(&db).await;
    let me = call(
        db.router(),
        "GET",
        "/api/v1/auth/me",
        Some(&admin_token),
        None,
    )
    .await
    .1;
    let admin_id = Uuid::parse_str(me["id"].as_str().unwrap()).unwrap();
    let state = db
        .app_state()
        .with_auth_provider(Arc::new(ExternalAuthProviderStub::new(admin_id)));

    // When 用外部 Provider 完成身分驗證，Then 映射同一本機 Super Admin 與權限
    let session = login(
        lt_api::build_router_with(state),
        "oidc-admin@external.test",
        "external-assertion",
    )
    .await;
    assert_eq!(session["user"]["role"], "Super Admin");
    assert_eq!(session["user"]["id"], admin_id.to_string());
    let (status, body) = call(
        db.router(),
        "GET",
        "/api/v1/identity/roles",
        Some(session["token"].as_str().unwrap()),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    db.teardown().await;
}

#[tokio::test]
async fn m02_ac5_master_crud_filters_and_immediate_role_changes() {
    // Given identity:manage 管理員
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    let (_, store1, warehouse1) = initial_ids(&db).await;
    let (status, metadata) = call(
        db.router(),
        "GET",
        "/api/v1/identity/permissions",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        metadata.as_array().unwrap().len(),
        6,
        "必須提供六大模組權限矩陣"
    );

    // When 建立／編輯角色與員工，Then 權限變更對同一 access token 即時生效
    let role = create_role(
        db.router(),
        &admin,
        "即時權限店員",
        json!(["pos:create", "product:read"]),
    )
    .await;
    let role_id = role["id"].as_str().unwrap();
    let employee = create_employee(
        db.router(),
        &admin,
        role_id,
        store1,
        warehouse1,
        "instant@lemon.test",
    )
    .await;
    let token = login(db.router(), "instant@lemon.test", "Clerk-Passw0rd!2026").await["token"]
        .as_str()
        .unwrap()
        .to_string();
    let (status, _) = call(
        db.router(),
        "GET",
        "/api/v1/identity/employees",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = call(db.router(), "PUT", &format!("/api/v1/identity/roles/{role_id}"), Some(&admin), Some(json!({"name":"即時權限店員","description":"已加管理權","permissions":["identity:manage"],"is_active":true}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, page) = call(
        db.router(),
        "GET",
        "/api/v1/identity/employees?q=instant&status=active&page=1&page_size=1",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["total"], 1);
    assert_eq!(page["items"][0]["email"], "instant@lemon.test");

    // 使用中角色與 Super Admin 不可刪
    let (status, _) = call(
        db.router(),
        "DELETE",
        &format!("/api/v1/identity/roles/{role_id}"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let super_id: Uuid = sqlx::query_scalar("select id from roles where name = 'Super Admin'")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let (status, _) = call(
        db.router(),
        "DELETE",
        &format!("/api/v1/identity/roles/{super_id}"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // 門店綁定 POS 預設倉庫、倉庫負庫存開關與員工 Scope 更新
    let (status, store2) = call(
        db.router(),
        "POST",
        "/api/v1/identity/stores",
        Some(&admin),
        Some(json!({"code":"S02","name":"第二門店"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{store2}");
    let (status, warehouse2) = call(db.router(), "POST", "/api/v1/identity/warehouses", Some(&admin), Some(json!({"store_id":store2["id"],"code":"WH02","name":"第二倉庫","allow_negative_stock":true}))).await;
    assert_eq!(status, StatusCode::CREATED, "{warehouse2}");
    let (status, body) = call(db.router(), "PUT", &format!("/api/v1/identity/stores/{}", store2["id"].as_str().unwrap()), Some(&admin), Some(json!({"code":"S02","name":"第二門店（更新）","default_pos_warehouse_id":warehouse2["id"],"is_active":true}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["default_pos_warehouse_id"], warehouse2["id"]);
    let (status, body) = call(db.router(), "PUT", &format!("/api/v1/identity/warehouses/{}", warehouse2["id"].as_str().unwrap()), Some(&admin), Some(json!({"store_id":store2["id"],"code":"WH02","name":"第二倉庫（更新）","allow_negative_stock":false,"is_active":true}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["allow_negative_stock"], false);
    let (status, body) = call(db.router(), "PUT", &format!("/api/v1/identity/employees/{}", employee["id"].as_str().unwrap()), Some(&admin), Some(json!({"name":"店員甲（更新）","email":"instant@lemon.test","role_id":role_id,"store_ids":[store1,store2["id"]],"warehouse_ids":[warehouse1,warehouse2["id"]],"is_active":true}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["store_ids"].as_array().unwrap().len(), 2);

    // F-4：四大篩選斷言明確集合（命中項存在、非命中項不存在、空集合與越界頁）
    for (resource, keyword, expected_id) in [
        ("roles", "即時", role["id"].as_str().unwrap()),
        ("stores", "第二", store2["id"].as_str().unwrap()),
        ("warehouses", "WH02", warehouse2["id"].as_str().unwrap()),
        ("employees", "更新", employee["id"].as_str().unwrap()),
    ] {
        let (status, page) = call(
            db.router(),
            "GET",
            &format!("/api/v1/identity/{resource}?q={keyword}&status=active&page=1&page_size=1"),
            Some(&admin),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{resource}: {page}");
        assert_eq!(page["page"], 1);
        assert_eq!(page["page_size"], 1);
        assert_eq!(page["total"], 1, "{resource} 必須只命中一項：{page}");
        assert_eq!(page["items"].as_array().unwrap().len(), 1);
        assert_eq!(page["items"][0]["id"], expected_id);

        let (_, misses) = call(
            db.router(),
            "GET",
            &format!("/api/v1/identity/{resource}?q=絕不存在&status=active&page=1&page_size=1"),
            Some(&admin),
            None,
        )
        .await;
        assert_eq!(misses["total"], 0, "{resource} 不可混入非命中項");
        assert!(misses["items"].as_array().unwrap().is_empty());
    }
    let (_, out_of_range) = call(
        db.router(),
        "GET",
        "/api/v1/identity/stores?page=99&page_size=1",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(out_of_range["page"], 99);
    assert!(out_of_range["items"].as_array().unwrap().is_empty());
    for (kind, id) in [
        ("warehouses", warehouse2["id"].as_str().unwrap()),
        ("stores", store2["id"].as_str().unwrap()),
        ("employees", employee["id"].as_str().unwrap()),
    ] {
        let (status, _) = call(
            db.router(),
            "DELETE",
            &format!("/api/v1/identity/{kind}/{id}"),
            Some(&admin),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{kind}");
    }
    let empty = create_role(db.router(), &admin, "空白角色", json!([])).await;
    let (status, _) = call(
        db.router(),
        "DELETE",
        &format!("/api/v1/identity/roles/{}", empty["id"].as_str().unwrap()),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    db.teardown().await;
}

#[tokio::test]
async fn m02_f1_meta_requires_bearer() {
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    let (status, body) = call(db.router(), "GET", "/api/v1/meta", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    let (status, body) = call(db.router(), "GET", "/api/v1/meta", Some(&admin), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["name"], "open-lemontree");
    db.teardown().await;
}

#[tokio::test]
async fn m02_f2_identity_scope_enforced_without_client_headers() {
    // Given 受限管理員只有 store1／warehouse1，另有員工 B 與主檔在 store2／warehouse2
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    let (_, store1, warehouse1) = initial_ids(&db).await;
    let (_, store2) = call(
        db.router(),
        "POST",
        "/api/v1/identity/stores",
        Some(&admin),
        Some(json!({"code":"S02","name":"越界門店"})),
    )
    .await;
    let (_, warehouse2) = call(db.router(), "POST", "/api/v1/identity/warehouses", Some(&admin), Some(json!({"store_id":store2["id"],"code":"WH02","name":"越界倉庫","allow_negative_stock":false}))).await;
    let role = create_role(
        db.router(),
        &admin,
        "受限管理員",
        json!(["identity:manage"]),
    )
    .await;
    let role_id = role["id"].as_str().unwrap();
    let employee_a = create_employee(
        db.router(),
        &admin,
        role_id,
        store1,
        warehouse1,
        "manager-a@lemon.test",
    )
    .await;
    let store2_id = Uuid::parse_str(store2["id"].as_str().unwrap()).unwrap();
    let warehouse2_id = Uuid::parse_str(warehouse2["id"].as_str().unwrap()).unwrap();
    let employee_b = create_employee(
        db.router(),
        &admin,
        role_id,
        store2_id,
        warehouse2_id,
        "manager-b@lemon.test",
    )
    .await;
    let token = login(db.router(), "manager-a@lemon.test", "Clerk-Passw0rd!2026").await["token"]
        .as_str()
        .unwrap()
        .to_string();

    // Then 三個列表只回授權範圍，絕不混入 store2／warehouse2／employee B 或無 scope 管理員
    for (resource, expected_id, forbidden_id) in [
        (
            "stores",
            store1.to_string(),
            store2["id"].as_str().unwrap().to_string(),
        ),
        (
            "warehouses",
            warehouse1.to_string(),
            warehouse2["id"].as_str().unwrap().to_string(),
        ),
        (
            "employees",
            employee_a["id"].as_str().unwrap().to_string(),
            employee_b["id"].as_str().unwrap().to_string(),
        ),
    ] {
        let (status, page) = call(
            db.router(),
            "GET",
            &format!("/api/v1/identity/{resource}?page=1&page_size=100"),
            Some(&token),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{resource}: {page}");
        let ids: Vec<&str> = page["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, [expected_id.as_str()], "{resource} 必須只有授權項");
        assert!(!ids.contains(&forbidden_id.as_str()));
    }

    // When 目標資源越界但完全沒帶 scope 標頭，Then 仍 403 且主檔保持啟用
    let (status, body) = call(
        db.router(),
        "PUT",
        &format!("/api/v1/identity/stores/{store2_id}"),
        Some(&token),
        Some(json!({"code":"S02","name":"越界改名","is_active":true})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let (status, body) = call(
        db.router(),
        "DELETE",
        &format!("/api/v1/identity/warehouses/{warehouse2_id}"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let (status, body) = call(
        db.router(),
        "DELETE",
        &format!(
            "/api/v1/identity/employees/{}",
            employee_b["id"].as_str().unwrap()
        ),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let active: (bool, bool, bool) = sqlx::query_as("select (select is_active from stores where id=$1), (select is_active from warehouses where id=$2), (select is_active from users where id=$3)")
        .bind(store2_id).bind(warehouse2_id).bind(Uuid::parse_str(employee_b["id"].as_str().unwrap()).unwrap()).fetch_one(&db.pool).await.unwrap();
    assert_eq!(active, (true, true, true));
    db.teardown().await;
}

#[tokio::test]
async fn m02_f3_repeated_denied_requests_have_zero_baseline_writes() {
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    let (_, store1, warehouse1) = initial_ids(&db).await;
    let role = create_role(db.router(), &admin, "唯讀店員", json!(["product:read"])).await;
    create_employee(
        db.router(),
        &admin,
        role["id"].as_str().unwrap(),
        store1,
        warehouse1,
        "readonly@lemon.test",
    )
    .await;
    let token = login(db.router(), "readonly@lemon.test", "Clerk-Passw0rd!2026").await["token"]
        .as_str()
        .unwrap()
        .to_string();
    let (status, _) = call(
        db.router(),
        "GET",
        "/api/v1/identity/stores",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let before = baseline_snapshot(&db).await;
    let (status, _) = call(
        db.router(),
        "GET",
        "/api/v1/identity/stores",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let after = baseline_snapshot(&db).await;
    assert_eq!(before, after, "第二次已認證請求不得改 row 數或產生 UPDATE");
    // 外鍵 KEY SHARE 可讓歷史 xmax 非零；關鍵係第二次請求前後整份 snapshot 不變。
    assert!(after.iter().all(|(_, count, _)| *count > 0));
    db.teardown().await;
}

#[test]
fn m02_openapi_marks_identity_permissions_and_refresh() {
    let spec = serde_json::to_value(lt_api::openapi::build_openapi()).unwrap();
    for (path, method, permission) in [
        ("/api/v1/identity/employees", "get", "identity:manage"),
        ("/api/v1/identity/roles", "post", "identity:manage"),
        ("/api/v1/identity/stores", "post", "identity:manage"),
        ("/api/v1/identity/warehouses", "post", "identity:manage"),
        ("/api/v1/identity/permissions", "get", "identity:manage"),
    ] {
        let operation = &spec["paths"][path][method];
        assert!(
            operation["security"][0]["bearerAuth"].is_array(),
            "{path} 缺 Bearer security"
        );
        assert_eq!(operation["x-permission"], permission, "{path} 缺權限碼");
    }
    assert!(spec["paths"]["/api/v1/auth/refresh"]["post"].is_object());
    assert!(spec["paths"]["/api/v1/meta"]["get"]["security"][0]["bearerAuth"].is_array());
    assert!(spec["components"]["schemas"]["LoginResponse"]
        .to_string()
        .contains("refresh_token"));
}
