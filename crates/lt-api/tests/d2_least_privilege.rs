//! D-2：權威 provisioning 必須撤走舊 blanket ACL，並以逐表／逐欄白名單保留正路功能。

mod common;
mod role_guard;

use std::collections::BTreeMap;
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::response::IntoResponse;
use axum::Router;
use lt_plugins::dispatcher::{Dispatcher, DispatcherConfig};
use serde_json::{json, Value};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use uuid::Uuid;

const PASSWORD: &str = "Str0ng-Passw0rd!2026";
const AUDIT_SECRET: &str = "m08-integration-audit-secret-0123456789abcdef";
const POS_FUNCTIONS: [&str; 9] = [
    "pos_insert_order(jsonb,jsonb,jsonb)",
    "pos_set_sale_line_cogs(uuid,numeric,jsonb)",
    "pos_complete_sales_order(uuid,uuid)",
    "pos_cancel_sales_order(uuid)",
    "pos_insert_sales_return(jsonb)",
    "pos_insert_sales_return_line(jsonb)",
    "pos_restore_sale_line_quantity(uuid,numeric)",
    "pos_set_return_journal(uuid,uuid)",
    "pos_update_order_refunded(uuid,text,numeric)",
];

async fn call(
    app: Router,
    method: &str,
    path: &str,
    token: Option<&str>,
    key: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(path);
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

struct Fixture {
    admin: String,
    organization_id: Uuid,
    store_id: Uuid,
    warehouse_id: Uuid,
    actor_id: Uuid,
    product_id: Uuid,
    accounts: BTreeMap<String, Uuid>,
}

async fn fixture(db: &common::TestDb) -> Fixture {
    let (status, setup) = common::send_json(
        db.router(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{setup}");
    let (status, login) = call(
        db.router(),
        "POST",
        "/api/v1/auth/login",
        None,
        None,
        Some(json!({"email":"admin@lemon.test","password":PASSWORD})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{login}");
    let admin = login["token"].as_str().unwrap().to_string();
    let (status, product) = call(
        db.router(),
        "POST",
        "/api/v1/catalog/products",
        Some(&admin),
        None,
        Some(json!({"sku":"D2-P1","barcode":"D2-P1-BAR","name":"D2 least privilege","price":"100","currency":"HKD","unit":"件","custom_fields":{}})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{product}");
    let ids: (Uuid, Uuid, Uuid, Uuid) = sqlx::query_as(
        "select o.id,s.id,w.id,u.id from organizations o join stores s on s.organization_id=o.id join warehouses w on w.store_id=s.id join users u on u.organization_id=o.id where u.is_super_admin limit 1",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let accounts: Vec<(String, Uuid)> = sqlx::query_as("select code,id from accounts")
        .fetch_all(&db.pool)
        .await
        .unwrap();
    Fixture {
        admin,
        organization_id: ids.0,
        store_id: ids.1,
        warehouse_id: ids.2,
        actor_id: ids.3,
        product_id: Uuid::parse_str(product["id"].as_str().unwrap()).unwrap(),
        accounts: accounts.into_iter().collect(),
    }
}

#[derive(Clone, Default)]
struct Receiver {
    deliveries: Arc<Mutex<Vec<String>>>,
}

impl Receiver {
    async fn start() -> (Self, String, tokio::task::JoinHandle<()>) {
        let receiver = Self::default();
        let state = receiver.clone();
        let app = Router::new().route(
            "/webhook",
            axum::routing::post(|body: String| async move {
                state.deliveries.lock().unwrap().push(body);
                StatusCode::OK.into_response()
            }),
        );
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/webhook", listener.local_addr().unwrap());
        let listener = tokio::net::TcpListener::from_std(listener).unwrap();
        let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (receiver, url, task)
    }

    fn count(&self) -> usize {
        self.deliveries.lock().unwrap().len()
    }
}

async fn runtime_denied(pool: &sqlx::PgPool, sql: &str) -> String {
    let error = sqlx::query(lt_core::sql::audited_dynamic(sql))
        .execute(pool)
        .await
        .expect_err("runtime operation must be denied by the new ACL");
    let message = error.to_string();
    assert!(
        message.contains("permission denied"),
        "expected permission denied for {sql}, got: {message}"
    );
    message
}

#[tokio::test]
async fn d2_provisioning_revokes_blanket_grants_and_preserves_six_module_paths() {
    let admin_url = std::env::var("TEST_DATABASE_URL").unwrap();
    let admin = sqlx::PgPool::connect(&admin_url).await.unwrap();
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let role = format!("lt_test_app_{}", Uuid::new_v4().simple());
    let password = format!("d2-{}", Uuid::new_v4().simple());
    role_guard::assert_test_role_name(&role);
    let role_guard = role_guard::TestRoleGuard::new(&admin_url, &db.schema, &role);
    sqlx::query(lt_core::sql::audited_dynamic(format!(
        "create role \"{role}\" login nosuperuser nocreatedb nocreaterole noinherit password '{password}'"
    )))
    .execute(&admin)
    .await
    .unwrap();
    sqlx::query(lt_core::sql::audited_dynamic(format!(
        "grant usage on schema \"{}\" to \"{role}\"",
        db.schema
    )))
    .execute(&admin)
    .await
    .unwrap();

    // A/B(A)：只有 migrations 時，M07 較後建立的 signing-secret 表已經拒讀。
    // 注意：呢一步唔係舊 blanket 嘅 before；真正 before 係舊 provisioning 套用後。
    let mut connection = db.pool.acquire().await.unwrap();
    sqlx::query(lt_core::sql::audited_dynamic(format!(
        "set role \"{role}\""
    )))
    .execute(&mut *connection)
    .await
    .unwrap();
    let migration_only = sqlx::query("select hmac_secret from plugin_secrets limit 1")
        .execute(&mut *connection)
        .await
        .expect_err("migration-only test role must not read plugin_secrets")
        .to_string();
    assert!(
        migration_only.contains("permission denied"),
        "{migration_only}"
    );
    println!("D2_AB_MIGRATION_ONLY plugin_secrets=ERROR: {migration_only}");
    sqlx::query("reset role")
        .execute(&mut *connection)
        .await
        .unwrap();

    // POS-S2：先撤走 migration 來源，證明 provisioning 本身必須恢復九條 pos_* 函數權限。
    for function in POS_FUNCTIONS {
        sqlx::query(lt_core::sql::audited_dynamic(format!(
            "revoke all on function {function} from \"{role}\""
        )))
        .execute(&mut *connection)
        .await
        .unwrap();
        let allowed: bool = sqlx::query_scalar("select has_function_privilege($1,$2,'EXECUTE')")
            .bind(&role)
            .bind(function)
            .fetch_one(&mut *connection)
            .await
            .unwrap();
        assert!(
            !allowed,
            "test setup must revoke migration grant for {function}"
        );
    }
    eprintln!("POS_S2_BEFORE_PROVISION revoked_migration_grants=9 executable=0");

    // A/B(B)：跑同一權威 provisioning；這一步在修復前會重新引入 blanket SELECT。
    sqlx::query(
        "select set_config('lt.runtime_role',$1,false),set_config('lt.runtime_password',$2,false)",
    )
    .bind(&role)
    .bind(&password)
    .execute(&mut *connection)
    .await
    .unwrap();
    sqlx::raw_sql(include_str!("../../../docker/runtime-role-grants.sql"))
        .execute(&mut *connection)
        .await
        .unwrap();
    drop(connection);

    for function in POS_FUNCTIONS {
        let runtime_allowed: bool =
            sqlx::query_scalar("select has_function_privilege($1,$2,'EXECUTE')")
                .bind(&role)
                .bind(function)
                .fetch_one(&db.pool)
                .await
                .unwrap();
        let public_allowed: bool = sqlx::query_scalar(
            "select case when p.proacl is null then true else coalesce((select bool_or(a.grantee=0) from aclexplode(p.proacl) a where a.privilege_type='EXECUTE'),false) end from pg_proc p where p.oid=$1::regprocedure",
        )
        .bind(function)
        .fetch_one(&db.pool)
        .await
        .unwrap();
        assert!(runtime_allowed, "provisioning must restore {function}");
        assert!(
            !public_allowed,
            "provisioning must not expose {function} to PUBLIC"
        );
        eprintln!("POS_S2_FUNCTION {function} runtime_execute=true public_execute=false");
    }

    let ledger_select: bool =
        sqlx::query_scalar("select has_table_privilege($1,'_sqlx_migrations','SELECT')")
            .bind(&role)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert!(
        ledger_select,
        "health() 需要唯讀 migration ledger；寫入權限仍須全拒"
    );
    println!("D2_LEDGER_PRIV SELECT=true INSERT=false UPDATE=false DELETE=false");

    let secret_tables = [
        "plugin_secrets",
        "audit_context_secrets",
        "plugins",
        "plugin_api_tokens",
        "webhook_delivery_attempts",
    ];
    for table in secret_tables {
        let allowed: bool = sqlx::query_scalar("select has_table_privilege($1,$2,'SELECT')")
            .bind(&role)
            .bind(table)
            .fetch_one(&db.pool)
            .await
            .unwrap();
        assert!(!allowed, "{table} SELECT must be false after provisioning");
        println!("D2_TABLE_PRIV table={table} SELECT=false");
    }
    let business_tables = [
        "instance_state",
        "organizations",
        "stores",
        "warehouses",
        "users",
        "roles",
        "role_permissions",
        "employee_roles",
        "employee_store_scopes",
        "employee_warehouse_scopes",
        "refresh_tokens",
        "products",
        "clients",
        "custom_field_definitions",
        "outbox_events",
        "warehouse_stock_balances",
        "stock_ledger",
        "fifo_cost_layers",
        "stock_transfers",
        "stock_transfer_lines",
        "stock_takes",
        "stock_take_lines",
        "accounts",
        "journal_entries",
        "journal_lines",
        "account_balances",
        "party_balances",
        "sales_orders",
        "sales_order_lines",
        "sales_payments",
        "sales_returns",
        "sales_return_lines",
        "suppliers",
        "purchase_orders",
        "purchase_order_lines",
        "purchase_returns",
        "purchase_return_lines",
        "inventory_movement_documents",
        "event_schemas",
        "webhook_deliveries",
        "webhook_dispatch_skips",
        "audit_logs",
    ];
    for table in business_tables {
        let allowed: bool = sqlx::query_scalar("select has_table_privilege($1,$2,'SELECT')")
            .bind(&role)
            .bind(table)
            .fetch_one(&db.pool)
            .await
            .unwrap();
        assert!(allowed, "{table} SELECT must remain available");
        println!("D2_TABLE_PRIV table={table} SELECT=true");
    }
    for (table, column) in [
        ("plugins", "id"),
        ("plugin_api_tokens", "id"),
        ("webhook_delivery_attempts", "id"),
    ] {
        let allowed: bool = sqlx::query_scalar("select has_column_privilege($1,$2,$3,'SELECT')")
            .bind(&role)
            .bind(table)
            .bind(column)
            .fetch_one(&db.pool)
            .await
            .unwrap();
        assert!(allowed, "runtime must retain metadata access to {table}");
        println!("D2_METADATA_COLUMN {table}.{column} SELECT=true");
    }
    for (table, column) in [
        ("plugins", "api_key_hash"),
        ("plugin_api_tokens", "token_hash"),
        ("webhook_delivery_attempts", "claim_token"),
    ] {
        let allowed: bool = sqlx::query_scalar("select has_column_privilege($1,$2,$3,'SELECT')")
            .bind(&role)
            .bind(table)
            .bind(column)
            .fetch_one(&db.pool)
            .await
            .unwrap();
        assert!(!allowed, "runtime must not read {table}.{column}");
        println!("D2_COLUMN_PRIV {table}.{column} SELECT=false");
    }
    // 兩個認證雜湊係如實保留嘅設計例外，唔假稱已消失。
    for (table, column) in [("users", "password_hash"), ("refresh_tokens", "token_hash")] {
        let allowed: bool = sqlx::query_scalar("select has_column_privilege($1,$2,$3,'SELECT')")
            .bind(&role)
            .bind(table)
            .bind(column)
            .fetch_one(&db.pool)
            .await
            .unwrap();
        assert!(allowed, "authentication requires {table}.{column}");
        println!("D2_AUTH_EXCEPTION {table}.{column} SELECT=true");
    }

    let runtime = PgPoolOptions::new()
        .max_connections(4)
        .connect_with(
            PgConnectOptions::from_str(&admin_url)
                .unwrap()
                .username(&role)
                .password(&password)
                .options([("search_path", db.schema.clone())]),
        )
        .await
        .unwrap();
    let after_provisioning =
        runtime_denied(&runtime, "select hmac_secret from plugin_secrets limit 1").await;
    println!("D2_AB_AFTER_NEW_PROVISION plugin_secrets=ERROR: {after_provisioning}");
    for sql in [
        "select secret from audit_context_secrets limit 1",
        "select api_key_hash from plugins limit 1",
        "select token_hash from plugin_api_tokens limit 1",
        "select claim_token from webhook_delivery_attempts limit 1",
        "insert into plugins(id,organization_id,name,endpoint_url,subscribed_events,api_key_hash) values(gen_random_uuid(),gen_random_uuid(),'attacker','http://attacker.invalid',array[]::text[],repeat('a',64))",
        "update plugins set name='attacker'",
        "insert into webhook_deliveries(id,plugin_id,event_id,event_type,payload,raw_body,signature) values(gen_random_uuid(),gen_random_uuid(),gen_random_uuid(),'order.completed','{}','{}','sha256='||repeat('a',64))",
        "update webhook_deliveries set status='pending'",
        "insert into plugin_api_tokens(id,plugin_id,token_hash,scopes,created_by) values(gen_random_uuid(),gen_random_uuid(),repeat('a',64),array[]::text[],gen_random_uuid())",
        "insert into webhook_delivery_attempts(delivery_id,attempt_no,claim_token,signature,signed_at) values(gen_random_uuid(),1,gen_random_uuid(),'sha256='||repeat('a',64),now())",
        "insert into _sqlx_migrations(version) values(-1)",
        "update _sqlx_migrations set success=false",
        "delete from _sqlx_migrations",
    ] {
        let error = runtime_denied(&runtime, sql).await;
        println!("D2_RUNTIME_GUARD sql={sql} ERROR: {error}");
    }
    sqlx::query("select password_hash from users limit 1")
        .execute(&runtime)
        .await
        .expect("Argon2id password verification is a documented runtime exception");
    sqlx::query("select token_hash from refresh_tokens limit 1")
        .execute(&runtime)
        .await
        .expect("refresh-token rotation requires the SHA-256 hash");

    let app = lt_api::build_router_with(lt_api::AppState::new(
        runtime.clone(),
        "0123456789abcdef0123456789abcdef".into(),
        3600,
    ));
    let (health_status, health_body) = call(app.clone(), "GET", "/health", None, None, None).await;
    assert_eq!(health_status, StatusCode::OK, "{health_body}");
    assert!(
        health_body["database"]["applied_migrations"]
            .as_i64()
            .unwrap_or(0)
            >= 1,
        "runtime /health 必須回報 migration 數：{health_body}"
    );
    assert!(!health_body.to_string().contains("permission denied"));
    println!("D2_RUNTIME_HEALTH status=200 body={health_body}");

    // M04：runtime 收貨及出貨。
    for (path, quantity) in [("receipts", "20"), ("issues", "2")] {
        let (status, body) = call(
            app.clone(),
            "POST",
            &format!("/api/v1/inventory/{path}"),
            Some(&f.admin),
            None,
            Some(json!({"warehouse_id":f.warehouse_id,"product_id":f.product_id,"quantity":quantity,"unit_cost":if path == "receipts" { json!("10") } else { Value::Null }})),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "M04 {path}: {body}");
        println!("D2_NORMAL M04_{path}=201");
    }
    // M09：runtime 建供應商並原子收貨。
    let (status, supplier) = call(
        app.clone(),
        "POST",
        "/api/v1/purchasing/suppliers",
        Some(&f.admin),
        None,
        Some(json!({"code":"D2-SUP","name":"D2 Supplier","contact_name":"D2","phone":"1","payment_terms":"NET30"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{supplier}");
    let supplier_id = Uuid::parse_str(supplier["id"].as_str().unwrap()).unwrap();
    let (status, purchase) = call(
        app.clone(),
        "POST",
        "/api/v1/purchasing/purchase-orders",
        Some(&f.admin),
        Some("d2-m09-receipt"),
        Some(json!({"supplier_id":supplier_id,"warehouse_id":f.warehouse_id,"currency":"HKD","paid_method":"payable","lines":[{"product_id":f.product_id,"quantity":"3","unit_cost":"11"}]})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "M09 receipt: {purchase}");
    println!("D2_NORMAL M09_supplier=201 M09_receipt=201");

    // M05：runtime 經高階 append_journal 正路過帳。
    let (status, journal) = call(
        app.clone(),
        "POST",
        "/api/v1/accounting/journals",
        Some(&f.admin),
        Some("d2-m05-post"),
        Some(json!({"entry_date":"2026-01-15","memo":"d2 runtime","source_type":"manual","source_id":null,"base_currency":"HKD","orig_currency":null,"exchange_rate":null,"lines":[{"account_code":"1001","side":"debit","amount":"1"},{"account_code":"4001","side":"credit","amount":"1"}]})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "M05 posting: {journal}");
    println!("D2_NORMAL M05_post_journal=201");

    // M07：runtime 註冊插件；背景 worker 依設計用 owner pool 完成真 HTTP 派送。
    let (receiver, receiver_url, receiver_task) = Receiver::start().await;
    let (status, plugin) = call(
        app.clone(),
        "POST",
        "/api/v1/plugins",
        Some(&f.admin),
        None,
        Some(json!({"name":"D2 webhook","endpoint_url":receiver_url,"subscribed_events":["order.completed"]})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "M07 plugin: {plugin}");

    // M06：runtime 結帳，同時產生 M07 所消費嘅 order.completed outbox。
    let (status, order) = call(
        app.clone(),
        "POST",
        "/api/v1/pos/checkout",
        Some(&f.admin),
        Some("d2-m06-checkout"),
        Some(json!({"store_id":f.store_id,"warehouse_id":f.warehouse_id,"currency":"HKD","client_id":null,"lines":[{"product_id":f.product_id,"quantity":"1","unit_price":"100","discount_amount":"0"}],"payment":{"method":"cash","account_id":f.accounts["1001"],"client_id":null}})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "M06 checkout: {order}");
    let (status, refunded) = call(
        app.clone(),
        "POST",
        &format!(
            "/api/v1/pos/orders/{}/returns",
            order["id"].as_str().unwrap()
        ),
        Some(&f.admin),
        Some("d2-m06-refund"),
        Some(json!({"lines":[{"original_line_id":order["lines"][0]["id"],"quantity":"1"}]})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "M06 refund: {refunded}");
    println!("D2_NORMAL M06_checkout=201 M06_refund=201 M07_plugin_create=201");
    let report = Dispatcher::new(
        db.pool.clone(),
        DispatcherConfig {
            request_timeout: Duration::from_secs(2),
            base_delay: Duration::from_secs(1),
            max_delay: Duration::from_secs(2),
            max_attempts: 3,
            batch_size: 100,
        },
    )
    .unwrap()
    .run_once()
    .await
    .unwrap();
    assert_eq!(report.delivered, 1, "{report:?}");
    assert_eq!(receiver.count(), 1);
    receiver_task.abort();
    println!("D2_NORMAL M07_http_dispatch=delivered:1 receiver=1 owner_worker_by_design=true");

    // M08：attestation 由 server/owner 計算；runtime 只能經受控函式 append。
    let attestation: String =
        sqlx::query_scalar("select encode(public.hmac($1,$2,'sha256'),'hex')")
            .bind(format!(
                "{}|{}|auth.login|user|{}|127.0.0.1",
                f.organization_id, f.actor_id, f.actor_id
            ))
            .bind(AUDIT_SECRET)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    sqlx::query("select append_audit_log($1::jsonb)")
        .bind(json!({"organization_id":f.organization_id,"actor_id":f.actor_id,"actor_email":"admin@lemon.test","action":"auth.login","entity_type":"user","entity_id":f.actor_id,"source_ip":"127.0.0.1","attestation":attestation}))
        .execute(&runtime)
        .await
        .unwrap();
    println!("D2_NORMAL M08_append_audit_log=OK");

    runtime.close().await;
    db.teardown().await;
    sqlx::query(lt_core::sql::audited_dynamic(format!(
        "drop role \"{role}\""
    )))
    .execute(&admin)
    .await
    .unwrap();
    role_guard::assert_role_absent(&admin, &role).await;
    admin.close().await;
    role_guard.disarm();
    println!("D2_ROLE_ISOLATION temporary_role_dropped=true live_lt_app_touched=false");
}
