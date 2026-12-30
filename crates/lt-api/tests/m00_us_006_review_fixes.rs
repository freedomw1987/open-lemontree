//! US-006 review LOW-7：M04 runtime EXECUTE grant 與真 least-privilege 庫存寫入。

mod common;
mod role_guard;

use std::str::FromStr;
use std::time::Duration;

use rust_decimal::Decimal;
use serde_json::json;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use uuid::Uuid;

#[tokio::test]
async fn m06_review_low_7_lt_app_execute_grants_and_least_privilege_inventory_write() {
    let admin_url = std::env::var("TEST_DATABASE_URL").unwrap();
    let db = common::TestDb::new().await;
    for signature in [
        "append_stock_ledger(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb)",
        "set_stock_transfer_status(uuid,text)",
        "set_stock_take_status(uuid,text)",
    ] {
        let (app_allowed, public_allowed): (bool, bool) = sqlx::query_as(
            "select has_function_privilege('lt_app', $1, 'execute'), has_function_privilege('public', $1, 'execute')",
        )
        .bind(signature)
        .fetch_one(&db.pool)
        .await
        .unwrap();
        assert!(app_allowed, "lt_app 必須可執行 {signature}");
        assert!(!public_allowed, "PUBLIC 不得執行 {signature}");
    }

    let (status, setup) = common::send_json(
        db.router(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::CREATED, "{setup}");
    let (status, login) = common::send_json(
        db.router(),
        common::post_json(
            "/api/v1/auth/login",
            &json!({"email":"admin@lemon.test","password":"Str0ng-Passw0rd!2026"}),
        ),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK, "{login}");
    let token = login["token"].as_str().unwrap();
    let request = axum::http::Request::builder()
        .method("POST")
        .uri("/api/v1/catalog/products")
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(axum::body::Body::from(
            json!({"sku":"LEAST-P1","barcode":"LEAST-B1","name":"最小權限商品","price":"1.0000","currency":"HKD","unit":"件","custom_fields":{}}).to_string(),
        ))
        .unwrap();
    let (status, product) = common::send_json(db.router(), request).await;
    assert_eq!(status, axum::http::StatusCode::CREATED, "{product}");
    let (organization_id, warehouse_id, actor_id): (Uuid, Uuid, Uuid) = sqlx::query_as(
        "select o.id, w.id, u.id from organizations o join stores s on s.organization_id=o.id join warehouses w on w.store_id=s.id join users u on u.organization_id=o.id where u.is_super_admin limit 1",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let product_id = Uuid::parse_str(product["id"].as_str().unwrap()).unwrap();

    let role = format!("lt_m06_least_{}", Uuid::new_v4().simple());
    let password = format!("probe-{}", Uuid::new_v4().simple());
    let cleanup = role_guard::TestRoleGuard::new(&admin_url, &db.schema, &role);
    sqlx::query(lt_core::sql::audited_dynamic(format!(
        "create role {role} login nosuperuser nocreatedb nocreaterole noinherit password '{password}'"
    )))
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::raw_sql(lt_core::sql::audited_dynamic(format!(
        "grant usage on schema \"{}\" to {role}; grant select, insert, update, delete on all tables in schema \"{}\" to {role}; grant usage on all sequences in schema \"{}\" to {role};",
        db.schema, db.schema, db.schema
    )))
    .execute(&db.pool)
    .await
    .unwrap();
    for signature in [
        "append_stock_ledger(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb)",
        "set_stock_transfer_status(uuid,text)",
        "set_stock_take_status(uuid,text)",
    ] {
        sqlx::query(lt_core::sql::audited_dynamic(format!(
            "grant execute on function {signature} to {role}"
        )))
        .execute(&db.pool)
        .await
        .unwrap();
    }
    let runtime = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_secs(3))
        .connect_with(
            PgConnectOptions::from_str(&admin_url)
                .unwrap()
                .username(&role)
                .password(&password)
                .options([("search_path", db.schema.clone())]),
        )
        .await
        .unwrap();
    let current_user: String = sqlx::query_scalar("select current_user")
        .fetch_one(&runtime)
        .await
        .unwrap();
    assert_eq!(current_user, role);
    let (superuser, createdb, createrole): (bool, bool, bool) = sqlx::query_as(
        "select rolsuper, rolcreatedb, rolcreaterole from pg_roles where rolname = $1",
    )
    .bind(&role)
    .fetch_one(&runtime)
    .await
    .unwrap();
    assert_eq!((superuser, createdb, createrole), (false, false, false));

    let ledger = lt_inventory::repository::receipt(
        &runtime,
        &lt_inventory::models::StockReceiptInput {
            warehouse_id,
            product_id,
            quantity: Decimal::new(3, 0),
            unit_cost: Decimal::new(125, 1),
        },
        actor_id,
    )
    .await
    .unwrap();
    assert_eq!(ledger.quantity, Decimal::new(3, 0));
    assert_eq!(ledger.total_cost, Decimal::new(375, 1));
    assert_eq!(ledger.organization_id, organization_id);
    let balance: Decimal = sqlx::query_scalar(
        "select quantity from warehouse_stock_balances where warehouse_id = $1 and product_id = $2",
    )
    .bind(warehouse_id)
    .bind(product_id)
    .fetch_one(&runtime)
    .await
    .unwrap();
    assert_eq!(balance, Decimal::new(3, 0));
    println!("M06_LOW7 lt_app_execute=3/3 public_execute=0/3 least_priv_user={role} receipt=3.0000 balance=3.0000 total_cost=37.5000");

    runtime.close().await;
    db.teardown().await;
    let admin = sqlx::PgPool::connect(&admin_url).await.unwrap();
    sqlx::query(lt_core::sql::audited_dynamic(format!("drop role {role}")))
        .execute(&admin)
        .await
        .unwrap();
    role_guard::assert_role_absent(&admin, &role).await;
    cleanup.disarm();
}
