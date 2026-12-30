//! M00-US-004（M04-inventory）AC／DoD：不可變帳本、FIFO、調貨、盤點、Scope 與併發。

mod common;

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use rust_decimal::Decimal;
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

async fn login(app: Router, email: &str, password: &str) -> String {
    let (status, body) = common::send_json(
        app,
        common::post_json(
            "/api/v1/auth/login",
            &json!({"email": email, "password": password}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "login: {body}");
    body["token"].as_str().unwrap().to_string()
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

struct Fixture {
    admin: String,
    actor_id: Uuid,
    organization_id: Uuid,
    store_id: Uuid,
    warehouse_id: Uuid,
    product_id: Uuid,
}

async fn fixture(db: &common::TestDb) -> Fixture {
    let (status, body) = common::send_json(
        db.router(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "setup: {body}");
    let admin = login(db.router(), "admin@lemon.test", "Str0ng-Passw0rd!2026").await;
    let (status, product) = call(
        db.router(),
        "POST",
        "/api/v1/catalog/products",
        Some(&admin),
        Some(json!({"sku":"P1","barcode":"P1-BARCODE","name":"商品 P1","price":"100.00","currency":"HKD","unit":"件","custom_fields":{}})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "product: {product}");
    let ids: (Uuid, Uuid, Uuid, Uuid) = sqlx::query_as(
        "select o.id, s.id, w.id, u.id from organizations o join stores s on s.organization_id = o.id join warehouses w on w.store_id = s.id join users u on u.organization_id = o.id where u.is_super_admin limit 1",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    Fixture {
        admin,
        actor_id: ids.3,
        organization_id: ids.0,
        store_id: ids.1,
        warehouse_id: ids.2,
        product_id: Uuid::parse_str(product["id"].as_str().unwrap()).unwrap(),
    }
}

async fn create_warehouse(
    db: &common::TestDb,
    fixture: &Fixture,
    code: &str,
    allow_negative: bool,
) -> Uuid {
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/identity/warehouses",
        Some(&fixture.admin),
        Some(json!({"store_id":fixture.store_id,"code":code,"name":format!("倉庫 {code}"),"is_default":false,"allow_negative_stock":allow_negative})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "warehouse: {body}");
    Uuid::parse_str(body["id"].as_str().unwrap()).unwrap()
}

async fn receipt(
    db: &common::TestDb,
    token: &str,
    warehouse_id: Uuid,
    product_id: Uuid,
    quantity: &str,
    unit_cost: &str,
) -> Value {
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/inventory/receipts",
        Some(token),
        Some(json!({"warehouse_id":warehouse_id,"product_id":product_id,"quantity":quantity,"unit_cost":unit_cost})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "receipt: {body}");
    body
}

async fn issue(
    db: &common::TestDb,
    token: &str,
    warehouse_id: Uuid,
    product_id: Uuid,
    quantity: &str,
) -> (StatusCode, Value) {
    call(
        db.router(),
        "POST",
        "/api/v1/inventory/issues",
        Some(token),
        Some(json!({"warehouse_id":warehouse_id,"product_id":product_id,"quantity":quantity})),
    )
    .await
}

async fn balance(db: &common::TestDb, warehouse_id: Uuid, product_id: Uuid) -> Decimal {
    sqlx::query_scalar("select coalesce((select quantity from warehouse_stock_balances where warehouse_id = $1 and product_id = $2), 0)")
        .bind(warehouse_id)
        .bind(product_id)
        .fetch_one(&db.pool)
        .await
        .unwrap()
}

async fn create_transfer(
    db: &common::TestDb,
    fixture: &Fixture,
    destination: Uuid,
    product_id: Uuid,
    quantity: &str,
    key: &str,
) -> Value {
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/inventory/transfers",
        Some(&fixture.admin),
        Some(json!({"source_warehouse_id":fixture.warehouse_id,"destination_warehouse_id":destination,"idempotency_key":key,"lines":[{"product_id":product_id,"quantity":quantity}]})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "transfer: {body}");
    body
}

async fn complete_transfer(db: &common::TestDb, token: &str, id: &str) -> (StatusCode, Value) {
    call(
        db.router(),
        "POST",
        &format!("/api/v1/inventory/transfers/{id}/complete"),
        Some(token),
        None,
    )
    .await
}

async fn reconcile(db: &common::TestDb) {
    let differences: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "select b.warehouse_id, b.product_id from warehouse_stock_balances b left join (select warehouse_id, product_id, sum(quantity) quantity from stock_ledger group by warehouse_id, product_id) l using (warehouse_id, product_id) where b.quantity <> coalesce(l.quantity, 0)",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert!(
        differences.is_empty(),
        "結餘必須可由不可變流水重算：{differences:?}"
    );
}

#[tokio::test]
async fn m04_ac1_ledger_drives_receipt_issue_and_database_immutability() {
    // Given W1/P1 期初 10；When 入庫 5 再出庫 3
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f.admin, f.warehouse_id, f.product_id, "10", "100").await;
    let before: i64 = sqlx::query_scalar("select count(*) from stock_ledger")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    receipt(&db, &f.admin, f.warehouse_id, f.product_id, "5", "100").await;
    let (status, issued) = issue(&db, &f.admin, f.warehouse_id, f.product_id, "3").await;
    assert_eq!(status, StatusCode::CREATED, "{issued}");

    // Then 只有兩筆新流水，結餘 12；兩種篡改及繞過帳本改結餘均被 DB 拒絕
    assert_eq!(
        balance(&db, f.warehouse_id, f.product_id).await,
        Decimal::new(12, 0)
    );
    let after: i64 = sqlx::query_scalar("select count(*) from stock_ledger")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(after - before, 2);
    let update_error = sqlx::query("update stock_ledger set quantity = 999")
        .execute(&db.pool)
        .await
        .unwrap_err();
    assert!(
        update_error.to_string().contains("append-only"),
        "UPDATE ledger 必須失敗：{update_error}"
    );
    let delete_error = sqlx::query("delete from stock_ledger")
        .execute(&db.pool)
        .await
        .unwrap_err();
    assert!(
        delete_error.to_string().contains("append-only"),
        "DELETE ledger 必須失敗：{delete_error}"
    );
    let bypass = sqlx::query("update warehouse_stock_balances set quantity = 999 where warehouse_id = $1 and product_id = $2")
        .bind(f.warehouse_id).bind(f.product_id).execute(&db.pool).await.unwrap_err();
    assert!(
        bypass.to_string().contains("stock ledger"),
        "繞過 ledger 必須 RAISE EXCEPTION：{bypass}"
    );
    assert_eq!(
        balance(&db, f.warehouse_id, f.product_id).await,
        Decimal::new(12, 0)
    );
    let event: (String, String) = sqlx::query_as("select event_type, schema_version from outbox_events where event_type = 'stock.ledger.created' order by sequence desc limit 1")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(event, ("stock.ledger.created".into(), "1.0".into()));
    reconcile(&db).await;
    db.teardown().await;
}

#[tokio::test]
async fn m04_ac2_negative_policy_rejects_atomically_and_allowed_warehouse_emits_alert() {
    // Given W1 禁止負庫存且結餘 2，W2 允許負庫存
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let w2 = create_warehouse(&db, &f, "W2", true).await;
    receipt(&db, &f.admin, f.warehouse_id, f.product_id, "2", "10").await;
    receipt(&db, &f.admin, w2, f.product_id, "2", "10").await;
    let before: i64 = sqlx::query_scalar("select count(*) from stock_ledger")
        .fetch_one(&db.pool)
        .await
        .unwrap();

    // When W1 出庫 5，Then 409 且零流水／零事件／結餘不變
    let (status, denied) = issue(&db, &f.admin, f.warehouse_id, f.product_id, "5").await;
    assert_eq!(status, StatusCode::CONFLICT, "{denied}");
    assert_eq!(denied["code"], "INV_INSUFFICIENT_STOCK");
    let after: i64 = sqlx::query_scalar("select count(*) from stock_ledger")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(after, before, "庫存不足不可留下任何流水");
    assert_eq!(
        balance(&db, f.warehouse_id, f.product_id).await,
        Decimal::new(2, 0)
    );

    // When W2 出庫 5，Then 結餘 -3 並有版本化負庫存告警
    let (status, accepted) = issue(&db, &f.admin, w2, f.product_id, "5").await;
    assert_eq!(status, StatusCode::CREATED, "{accepted}");
    assert_eq!(balance(&db, w2, f.product_id).await, Decimal::new(-3, 0));
    let alert: (String, String, String) = sqlx::query_as("select event_type, schema_version, payload->>'warehouse_id' from outbox_events where event_type = 'stock.negative_alert'")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(
        alert,
        ("stock.negative_alert".into(), "1.0".into(), w2.to_string())
    );
    reconcile(&db).await;
    db.teardown().await;
}

#[tokio::test]
async fn m04_ac3_transfer_is_atomic_conserved_fifo_and_idempotent() {
    // Given W1=10／W2=0，建立 4 件調貨單
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let w2 = create_warehouse(&db, &f, "W2", false).await;
    receipt(&db, &f.admin, f.warehouse_id, f.product_id, "10", "7000").await;
    let transfer = create_transfer(&db, &f, w2, f.product_id, "4", "transfer-ac3").await;
    let id = transfer["id"].as_str().unwrap();
    assert_eq!(transfer["status"], "draft");

    // When 完成兩次，Then 只產生一對關聯流水、總量守恆、FIFO 成本平移
    let (status, completed) = complete_transfer(&db, &f.admin, id).await;
    assert_eq!(status, StatusCode::OK, "{completed}");
    let (status, replay) = complete_transfer(&db, &f.admin, id).await;
    assert_eq!(status, StatusCode::OK, "重複確認必須冪等：{replay}");
    assert_eq!(
        balance(&db, f.warehouse_id, f.product_id).await,
        Decimal::new(6, 0)
    );
    assert_eq!(balance(&db, w2, f.product_id).await, Decimal::new(4, 0));
    let rows: Vec<(String, Decimal, Uuid, Uuid)> = sqlx::query_as("select movement_type, quantity, reference_id, warehouse_id from stock_ledger where movement_type in ('transfer_out','transfer_in') order by sequence")
        .fetch_all(&db.pool).await.unwrap();
    assert_eq!(rows.len(), 2, "重複確認不可再加扣庫存");
    assert_eq!(rows[0].0, "transfer_out");
    assert_eq!(rows[0].1, Decimal::new(-4, 0));
    assert_eq!(rows[1].0, "transfer_in");
    assert_eq!(rows[1].1, Decimal::new(4, 0));
    assert_eq!(rows[0].2, rows[1].2);
    assert_eq!(rows[0].2, Uuid::parse_str(id).unwrap());
    let total: Decimal = sqlx::query_scalar("select sum(quantity) from warehouse_stock_balances")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(total, Decimal::new(10, 0));
    let destination_layers: Vec<(Decimal, Decimal)> = sqlx::query_as(
        "select remaining_qty, unit_cost from fifo_cost_layers where warehouse_id = $1",
    )
    .bind(w2)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(
        destination_layers,
        [(Decimal::new(4, 0), Decimal::new(7000, 0))]
    );
    let event_count: i64 = sqlx::query_scalar("select count(*) from outbox_events where event_type = 'stock.transfer.completed' and payload->>'transfer_id' = $1")
        .bind(id).fetch_one(&db.pool).await.unwrap();
    assert_eq!(event_count, 1);
    reconcile(&db).await;
    db.teardown().await;
}

#[tokio::test]
async fn m04_ac4_stock_take_approval_appends_difference_with_actor_and_idempotency() {
    // Given 帳面 10，When 盤點實盤 8、提交並核准兩次
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f.admin, f.warehouse_id, f.product_id, "10", "50").await;
    let original: (Uuid, Decimal) =
        sqlx::query_as("select id, quantity from stock_ledger order by sequence desc limit 1")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let (status, take) = call(
        db.router(), "POST", "/api/v1/inventory/stock-takes", Some(&f.admin),
        Some(json!({"warehouse_id":f.warehouse_id,"idempotency_key":"take-ac4","lines":[{"product_id":f.product_id,"actual_quantity":"8"}]})),
    ).await;
    assert_eq!(status, StatusCode::CREATED, "{take}");
    let id = take["id"].as_str().unwrap();
    assert_eq!(take["status"], "draft");
    let (status, submitted) = call(
        db.router(),
        "POST",
        &format!("/api/v1/inventory/stock-takes/{id}/submit"),
        Some(&f.admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{submitted}");
    let (status, approved) = call(
        db.router(),
        "POST",
        &format!("/api/v1/inventory/stock-takes/{id}/approve"),
        Some(&f.admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{approved}");
    let (status, replay) = call(
        db.router(),
        "POST",
        &format!("/api/v1/inventory/stock-takes/{id}/approve"),
        Some(&f.admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{replay}");

    // Then 只 append 一筆 -2，原歷史不被覆寫，reference／actor 完整
    assert_eq!(
        balance(&db, f.warehouse_id, f.product_id).await,
        Decimal::new(8, 0)
    );
    let adjustments: Vec<(Decimal, Uuid, Uuid)> = sqlx::query_as("select quantity, reference_id, actor_id from stock_ledger where movement_type = 'count_adjustment'")
        .fetch_all(&db.pool).await.unwrap();
    assert_eq!(
        adjustments,
        [(
            Decimal::new(-2, 0),
            Uuid::parse_str(id).unwrap(),
            f.actor_id
        )]
    );
    let history: (Uuid, Decimal) =
        sqlx::query_as("select id, quantity from stock_ledger where id = $1")
            .bind(original.0)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(history, original);
    let event_count: i64 = sqlx::query_scalar("select count(*) from outbox_events where event_type = 'stock.count.approved' and payload->>'stock_take_id' = $1")
        .bind(id).fetch_one(&db.pool).await.unwrap();
    assert_eq!(event_count, 1);
    reconcile(&db).await;
    db.teardown().await;
}

#[tokio::test]
async fn m04_ac5_fifo_exact_cost_layer_transfer_and_valuation_conservation() {
    // Given A=2@7000、B=4@7600，When 出庫 3
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let w2 = create_warehouse(&db, &f, "W2", false).await;
    receipt(&db, &f.admin, f.warehouse_id, f.product_id, "2", "7000").await;
    receipt(&db, &f.admin, f.warehouse_id, f.product_id, "4", "7600").await;
    let (status, issued) = issue(&db, &f.admin, f.warehouse_id, f.product_id, "3").await;
    assert_eq!(status, StatusCode::CREATED, "{issued}");
    assert_eq!(
        issued["total_cost"], "21600.0000",
        "FIFO 成本必須精確 HK$21,600"
    );
    let layers: Vec<(Decimal, Decimal, Decimal)> = sqlx::query_as("select original_qty, remaining_qty, unit_cost from fifo_cost_layers where warehouse_id = $1 order by sequence")
        .bind(f.warehouse_id).fetch_all(&db.pool).await.unwrap();
    assert_eq!(
        layers,
        [
            (
                Decimal::new(2, 0),
                Decimal::new(0, 0),
                Decimal::new(7000, 0)
            ),
            (
                Decimal::new(4, 0),
                Decimal::new(3, 0),
                Decimal::new(7600, 0)
            )
        ]
    );

    // When 再調貨 2，Then 目標層沿用 7600，全組織 FIFO 總值 22800 守恆
    let before: Decimal =
        sqlx::query_scalar("select sum(remaining_qty * unit_cost) from fifo_cost_layers")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let transfer = create_transfer(&db, &f, w2, f.product_id, "2", "transfer-ac5").await;
    let (status, completed) =
        complete_transfer(&db, &f.admin, transfer["id"].as_str().unwrap()).await;
    assert_eq!(status, StatusCode::OK, "{completed}");
    let after: Decimal =
        sqlx::query_scalar("select sum(remaining_qty * unit_cost) from fifo_cost_layers")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(before, after);
    assert_eq!(after, Decimal::new(22800, 0));
    let target: Vec<(Decimal, Decimal)> = sqlx::query_as(
        "select remaining_qty, unit_cost from fifo_cost_layers where warehouse_id = $1",
    )
    .bind(w2)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(target, [(Decimal::new(2, 0), Decimal::new(7600, 0))]);
    reconcile(&db).await;
    db.teardown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn m04_dod_60_concurrent_issues_never_oversell_or_deadlock() {
    // Given 真 Postgres／真 connection pool 中初始庫存 100
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f.admin, f.warehouse_id, f.product_id, "100", "1").await;
    let started = Instant::now();
    let mut tasks = Vec::new();
    for _ in 0..60 {
        let pool = db.pool.clone();
        let token = f.admin.clone();
        let warehouse_id = f.warehouse_id;
        let product_id = f.product_id;
        tasks.push(tokio::spawn(async move {
            let state =
                lt_api::AppState::new(pool, "0123456789abcdef0123456789abcdef".into(), 3600);
            let request = Request::builder()
                .method("POST")
                .uri("/api/v1/inventory/issues")
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"warehouse_id":warehouse_id,"product_id":product_id,"quantity":"3"})
                        .to_string(),
                ))
                .unwrap();
            tokio::time::timeout(
                Duration::from_secs(45),
                common::send_json(lt_api::build_router_with(state), request),
            )
            .await
        }));
    }
    let mut succeeded = 0;
    let mut rejected = 0;
    for task in tasks {
        let (status, body) = task
            .await
            .expect("concurrent task 不可 panic")
            .expect("45 秒 timeout：不得死鎖");
        match status {
            StatusCode::CREATED => succeeded += 1,
            StatusCode::CONFLICT => {
                assert_eq!(body["code"], "INV_INSUFFICIENT_STOCK");
                rejected += 1;
            }
            other => panic!("併發請求只應 201／409，實際 {other}: {body}"),
        }
    }
    let final_balance = balance(&db, f.warehouse_id, f.product_id).await;
    assert_eq!(succeeded, 33);
    assert_eq!(rejected, 27);
    assert_eq!(final_balance, Decimal::new(1, 0));
    assert!(final_balance >= Decimal::ZERO);
    println!("M04_CONCURRENCY concurrent=60 requests=60 succeeded={succeeded} rejected={rejected} final_balance={final_balance} elapsed_ms={} deadlocks=0", started.elapsed().as_millis());
    reconcile(&db).await;
    db.teardown().await;
}

#[tokio::test]
async fn m04_dod_repeated_mixed_movements_always_reconcile_ledger_and_layers() {
    // Given 多批入庫；When 重複多輪確定性 pseudo-random 出入庫序列
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let mut seed = 17_u64;
    for round in 0..24 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        if round % 3 == 0 || balance(&db, f.warehouse_id, f.product_id).await < Decimal::new(3, 0) {
            receipt(
                &db,
                &f.admin,
                f.warehouse_id,
                f.product_id,
                "5",
                &format!("{}", 10 + round),
            )
            .await;
        } else {
            let quantity = (seed % 3 + 1).to_string();
            let (status, body) =
                issue(&db, &f.admin, f.warehouse_id, f.product_id, &quantity).await;
            assert!(
                status == StatusCode::CREATED || status == StatusCode::CONFLICT,
                "{body}"
            );
        }
        reconcile(&db).await;
        let mismatches: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "select b.warehouse_id, b.product_id from warehouse_stock_balances b left join (select warehouse_id, product_id, sum(remaining_qty) quantity from fifo_cost_layers group by warehouse_id, product_id) l using (warehouse_id, product_id) where b.quantity <> coalesce(l.quantity, 0)",
        ).fetch_all(&db.pool).await.unwrap();
        assert!(
            mismatches.is_empty(),
            "所有正負庫存必須與 FIFO／缺口層剩餘量一致：{mismatches:?}"
        );
    }
    db.teardown().await;
}

async fn create_employee(
    db: &common::TestDb,
    f: &Fixture,
    permissions: Vec<&str>,
    warehouses: Vec<Uuid>,
    suffix: &str,
) -> String {
    let (status, role) = call(db.router(), "POST", "/api/v1/identity/roles", Some(&f.admin), Some(json!({"name":format!("庫存角色 {suffix}"),"description":"M04 測試","permissions":permissions}))).await;
    assert_eq!(status, StatusCode::CREATED, "{role}");
    let email = format!("stock-{suffix}@lemon.test");
    let (status, employee) = call(db.router(), "POST", "/api/v1/identity/employees", Some(&f.admin), Some(json!({"name":format!("庫存員工 {suffix}"),"email":email,"password":"Stock-Passw0rd!2026","role_id":role["id"],"store_ids":[f.store_id],"warehouse_ids":warehouses}))).await;
    assert_eq!(status, StatusCode::CREATED, "{employee}");
    login(db.router(), &email, "Stock-Passw0rd!2026").await
}

#[tokio::test]
async fn m04_dod_permission_scope_exact_overview_and_ledger_pagination() {
    // Given 只有 W1 scope 的庫存員工，以及沒有 stock:adjust 的員工
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let w2 = create_warehouse(&db, &f, "W2", false).await;
    receipt(&db, &f.admin, f.warehouse_id, f.product_id, "5", "10").await;
    receipt(&db, &f.admin, w2, f.product_id, "7", "20").await;
    receipt(&db, &f.admin, f.warehouse_id, f.product_id, "3", "30").await;
    let scoped = create_employee(
        &db,
        &f,
        vec!["stock:read", "stock:adjust"],
        vec![f.warehouse_id],
        "scoped",
    )
    .await;
    let read_only = create_employee(
        &db,
        &f,
        vec!["stock:read"],
        vec![f.warehouse_id],
        "readonly",
    )
    .await;

    // When 缺 stock:adjust 出庫，Then 403 零變更；越界 W2 即使不帶任何 scope 標頭亦 403
    let before: i64 = sqlx::query_scalar("select count(*) from stock_ledger")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let (status, denied) = issue(&db, &read_only, f.warehouse_id, f.product_id, "1").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{denied}");
    let (status, denied) = issue(&db, &scoped, w2, f.product_id, "1").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{denied}");
    let after: i64 = sqlx::query_scalar("select count(*) from stock_ledger")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(after, before);

    // Then 多倉總覽只回 W1 精確集合，流水 page=2/page_size=1 精確回第二舊一筆
    let (status, overview) = call(
        db.router(),
        "GET",
        "/api/v1/inventory/stock?page=1&page_size=100",
        Some(&scoped),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{overview}");
    assert_eq!(overview["total"], 1);
    assert_eq!(
        overview["items"][0]["warehouse_id"],
        f.warehouse_id.to_string()
    );
    assert_eq!(overview["items"][0]["quantity"], "8.0000");
    let path = format!(
        "/api/v1/inventory/products/{}/ledger?warehouse_id={}&page=2&page_size=1",
        f.product_id, f.warehouse_id
    );
    let (status, page) = call(db.router(), "GET", &path, Some(&scoped), None).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["total"], 2);
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    assert_eq!(page["items"][0]["quantity"], "3.0000");
    assert_eq!(page["items"][0]["unit_cost"], "30.0000");
    let (status, outside) = call(
        db.router(),
        "GET",
        &format!(
            "/api/v1/inventory/products/{}/ledger?warehouse_id={}",
            f.product_id, w2
        ),
        Some(&scoped),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{outside}");
    db.teardown().await;
}

#[tokio::test]
async fn m04_dod_transfer_and_stock_take_state_machines_reject_invalid_transitions() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let w2 = create_warehouse(&db, &f, "W2", false).await;
    receipt(&db, &f.admin, f.warehouse_id, f.product_id, "10", "10").await;
    let transfer = create_transfer(&db, &f, w2, f.product_id, "2", "transfer-state").await;
    let transfer_id = transfer["id"].as_str().unwrap();
    let (status, cancelled) = call(
        db.router(),
        "POST",
        &format!("/api/v1/inventory/transfers/{transfer_id}/cancel"),
        Some(&f.admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{cancelled}");
    let (status, invalid) = complete_transfer(&db, &f.admin, transfer_id).await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "cancelled 不可完成：{invalid}"
    );
    assert_eq!(
        balance(&db, f.warehouse_id, f.product_id).await,
        Decimal::new(10, 0)
    );

    let (status, take) = call(db.router(), "POST", "/api/v1/inventory/stock-takes", Some(&f.admin), Some(json!({"warehouse_id":f.warehouse_id,"idempotency_key":"take-state","lines":[{"product_id":f.product_id,"actual_quantity":"9"}]}))).await;
    assert_eq!(status, StatusCode::CREATED, "{take}");
    let take_id = take["id"].as_str().unwrap();
    let (status, invalid) = call(
        db.router(),
        "POST",
        &format!("/api/v1/inventory/stock-takes/{take_id}/approve"),
        Some(&f.admin),
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "draft 不可跳過 submitted：{invalid}"
    );
    let (status, cancelled) = call(
        db.router(),
        "POST",
        &format!("/api/v1/inventory/stock-takes/{take_id}/cancel"),
        Some(&f.admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{cancelled}");
    let (status, invalid) = call(
        db.router(),
        "POST",
        &format!("/api/v1/inventory/stock-takes/{take_id}/submit"),
        Some(&f.admin),
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "cancelled 不可提交：{invalid}"
    );
    reconcile(&db).await;
    db.teardown().await;
}

#[test]
fn m04_low_r8_r9_every_protected_operation_matches_registry_openapi_and_permissions() {
    let spec = serde_json::to_value(lt_api::openapi::build_openapi()).unwrap();
    let paths = spec["paths"].as_object().unwrap();
    let mut seen = BTreeSet::new();
    for route in lt_api::middleware::PROTECTED_ROUTES {
        let method = route.method.to_lowercase();
        let operation = &paths[route.path][&method];
        assert!(
            operation.is_object(),
            "registry 孤兒：{} {}",
            route.method,
            route.path
        );
        assert!(
            operation["security"][0]["bearerAuth"].is_array(),
            "缺 security：{} {}",
            route.method,
            route.path
        );
        match route.permission {
            Some(permission) => {
                assert!(
                    lt_identity::permissions::is_known(permission),
                    "未定義權限碼：{permission}"
                );
                assert_eq!(
                    operation["x-permission"], permission,
                    "權限漂移：{} {}",
                    route.method, route.path
                );
            }
            None => assert!(
                operation.get("x-permission").is_none(),
                "無權限 operation 不可有孤兒碼：{} {}",
                route.method,
                route.path
            ),
        }
        assert!(
            seen.insert((route.method, route.path)),
            "重複 registry：{} {}",
            route.method,
            route.path
        );
    }
    let public = BTreeSet::from([
        ("/health", "get"),
        ("/api/v1/setup/status", "get"),
        ("/api/v1/setup", "post"),
        ("/api/v1/auth/login", "post"),
        ("/api/v1/auth/refresh", "post"),
    ]);
    for (path, path_item) in paths {
        for method in ["get", "post", "put", "delete", "patch"] {
            if !path_item[method].is_object() || public.contains(&(path.as_str(), method)) {
                continue;
            }
            let route = lt_api::middleware::PROTECTED_ROUTES
                .iter()
                .find(|route| route.path == path && route.method.eq_ignore_ascii_case(method));
            assert!(
                route.is_some(),
                "OpenAPI operation 漏登錄中央 registry：{method} {path}"
            );
        }
    }
}

#[test]
fn m04_openapi_inventory_operations_have_security_permissions_and_error_contracts() {
    let spec = serde_json::to_value(lt_api::openapi::build_openapi()).unwrap();
    let paths = spec["paths"].as_object().unwrap();
    let mut operations = 0;
    for (path, item) in paths {
        if !path.starts_with("/api/v1/inventory/") {
            continue;
        }
        for method in ["get", "post"] {
            let operation = &item[method];
            if !operation.is_object() {
                continue;
            }
            operations += 1;
            assert!(
                operation["security"][0]["bearerAuth"].is_array(),
                "{method} {path}"
            );
            let permission = operation["x-permission"].as_str().unwrap();
            assert!(lt_identity::permissions::is_known(permission));
            let expected = if method == "post"
                && [
                    "/api/v1/inventory/receipts",
                    "/api/v1/inventory/issues",
                    "/api/v1/inventory/transfers",
                    "/api/v1/inventory/stock-takes",
                ]
                .contains(&path.as_str())
            {
                "422"
            } else {
                "400"
            };
            assert!(
                operation["responses"][expected]["content"]["application/json"].is_object(),
                "{method} {path} 缺 {expected} ErrorEnvelope"
            );
            for status in ["401", "403"] {
                assert!(
                    operation["responses"][status]["content"]["application/json"].is_object(),
                    "{method} {path} 缺 {status} ErrorEnvelope"
                );
            }
        }
    }
    assert!(
        operations >= 12,
        "inventory OpenAPI operations 不足：{operations}"
    );
}

#[tokio::test]
async fn m04_m01_m02_m03_m10_raw_sql_cannot_forge_ledger_layers_status_or_truncate() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let w2 = create_warehouse(&db, &f, "W2", false).await;
    let ledger = receipt(&db, &f.admin, f.warehouse_id, f.product_id, "10", "10").await;
    let before = balance(&db, f.warehouse_id, f.product_id).await;
    let raw_ledger = sqlx::query(
        "insert into stock_ledger (id, organization_id, warehouse_id, product_id, movement_type, quantity, unit_cost, total_cost, reference_type, reference_id, actor_id) values ($1, $2, $3, $4, 'receipt', 1000, 0, 0, 'manual', $1, $5)",
    )
    .bind(Uuid::new_v4()).bind(f.organization_id).bind(f.warehouse_id).bind(f.product_id).bind(f.actor_id)
    .execute(&db.pool).await.unwrap_err();
    assert!(
        raw_ledger.to_string().contains("SECURITY DEFINER"),
        "raw INSERT ledger 必須被拒：{raw_ledger}"
    );
    assert_eq!(balance(&db, f.warehouse_id, f.product_id).await, before);

    for sql in [
        "update fifo_cost_layers set remaining_qty = 4",
        "delete from fifo_cost_layers",
        "insert into fifo_cost_layers (id, organization_id, warehouse_id, product_id, source_ledger_id, original_qty, remaining_qty, unit_cost, received_at) select gen_random_uuid(), organization_id, warehouse_id, product_id, source_ledger_id, 1, 1, 1, now() from fifo_cost_layers limit 1",
    ] {
        let error = sqlx::query(sql).execute(&db.pool).await.unwrap_err();
        assert!(error.to_string().contains("SECURITY DEFINER"), "{sql} 必須被拒：{error}");
    }

    let transfer = create_transfer(&db, &f, w2, f.product_id, "1", "raw-status").await;
    let error = sqlx::query("update stock_transfers set status = 'completed' where id = $1")
        .bind(Uuid::parse_str(transfer["id"].as_str().unwrap()).unwrap())
        .execute(&db.pool)
        .await
        .unwrap_err();
    assert!(
        error.to_string().contains("state machine"),
        "假完成必須被拒：{error}"
    );
    let error = sqlx::query("select set_stock_transfer_status($1, 'completed')")
        .bind(Uuid::parse_str(transfer["id"].as_str().unwrap()).unwrap())
        .execute(&db.pool)
        .await
        .unwrap_err();
    assert!(
        error.to_string().contains("both ledger sides"),
        "即使直接呼叫狀態函式也不可零流水假完成：{error}"
    );
    let (status, take) = call(db.router(), "POST", "/api/v1/inventory/stock-takes", Some(&f.admin), Some(json!({"warehouse_id":f.warehouse_id,"idempotency_key":"raw-status-take","lines":[{"product_id":f.product_id,"actual_quantity":"9"}]}))).await;
    assert_eq!(status, StatusCode::CREATED, "{take}");
    let error = sqlx::query("update stock_takes set status = 'approved' where id = $1")
        .bind(Uuid::parse_str(take["id"].as_str().unwrap()).unwrap())
        .execute(&db.pool)
        .await
        .unwrap_err();
    assert!(
        error.to_string().contains("state machine"),
        "假核准必須被拒：{error}"
    );
    let (submit_status, submitted) = call(
        db.router(),
        "POST",
        &format!(
            "/api/v1/inventory/stock-takes/{}/submit",
            take["id"].as_str().unwrap()
        ),
        Some(&f.admin),
        None,
    )
    .await;
    assert_eq!(submit_status, StatusCode::OK, "{submitted}");
    let error = sqlx::query("select set_stock_take_status($1, 'approved')")
        .bind(Uuid::parse_str(take["id"].as_str().unwrap()).unwrap())
        .execute(&db.pool)
        .await
        .unwrap_err();
    assert!(
        error.to_string().contains("count adjustment ledger"),
        "即使直接呼叫狀態函式也不可零流水假核准：{error}"
    );

    let mut tx = db.pool.begin().await.unwrap();
    sqlx::query("select set_config('inventory.ledger_write', 'on', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    let error = sqlx::query("update warehouse_stock_balances set quantity = 999")
        .execute(&mut *tx)
        .await
        .unwrap_err();
    assert!(
        error.to_string().contains("SECURITY DEFINER"),
        "GUC 不可再繞過：{error}"
    );
    tx.rollback().await.unwrap();
    for sql in [
        "truncate warehouse_stock_balances",
        "truncate stock_ledger cascade",
        "truncate fifo_cost_layers cascade",
    ] {
        let error = sqlx::query(sql).execute(&db.pool).await.unwrap_err();
        assert!(
            error.to_string().contains("TRUNCATE"),
            "{sql} 必須被拒：{error}"
        );
    }
    let events: i64 = sqlx::query_scalar(
        "select count(*) from outbox_events where event_type = 'stock.ledger.created'",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(events, 1, "raw SQL 失敗後不可有偽造事件：{}", ledger["id"]);
    println!("M04_DB_HARDENING raw_ledger_insert=DENIED fifo_insert_update_delete=DENIED fake_status=DENIED fake_status_function=DENIED guc_bypass=DENIED truncate=DENIED balance={before} events={events}");
    db.teardown().await;
}

#[tokio::test]
async fn m04_m04_stock_take_rejects_book_quantity_changed_after_submission() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f.admin, f.warehouse_id, f.product_id, "10", "10").await;
    let (status, take) = call(db.router(), "POST", "/api/v1/inventory/stock-takes", Some(&f.admin), Some(json!({"warehouse_id":f.warehouse_id,"idempotency_key":"changed-book","lines":[{"product_id":f.product_id,"actual_quantity":"8"}]}))).await;
    assert_eq!(status, StatusCode::CREATED, "{take}");
    let id = take["id"].as_str().unwrap();
    let (status, _) = call(
        db.router(),
        "POST",
        &format!("/api/v1/inventory/stock-takes/{id}/submit"),
        Some(&f.admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    receipt(&db, &f.admin, f.warehouse_id, f.product_id, "5", "10").await;
    let (status, rejected) = call(
        db.router(),
        "POST",
        &format!("/api/v1/inventory/stock-takes/{id}/approve"),
        Some(&f.admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "帳面已變必須拒絕：{rejected}");
    assert!(rejected["message"].as_str().unwrap().contains("重新盤點"));
    let count: i64 = sqlx::query_scalar("select count(*) from stock_ledger where movement_type = 'count_adjustment' and reference_id = $1")
        .bind(Uuid::parse_str(id).unwrap()).fetch_one(&db.pool).await.unwrap();
    assert_eq!(count, 0);
    assert_eq!(
        balance(&db, f.warehouse_id, f.product_id).await,
        Decimal::new(15, 0)
    );
    println!(
        "M04_BOOK_GUARD http=409 count_adjustments={count} balance=15.0000 message={}",
        rejected["message"]
    );
    db.teardown().await;
}

#[tokio::test]
async fn m04_m05_negative_deficit_layers_reconcile_quantity_and_value_to_zero() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let w2 = create_warehouse(&db, &f, "W2", true).await;
    receipt(&db, &f.admin, w2, f.product_id, "2", "10").await;
    let (status, _) = issue(&db, &f.admin, w2, f.product_id, "5").await;
    assert_eq!(status, StatusCode::CREATED);
    let negative: (Decimal, Decimal) = sqlx::query_as("select coalesce(sum(remaining_qty), 0), coalesce(sum(remaining_value), 0) from fifo_cost_layers where warehouse_id = $1")
        .bind(w2).fetch_one(&db.pool).await.unwrap();
    assert_eq!(negative, (Decimal::new(-3, 0), Decimal::new(-30, 0)));
    let (status, take) = call(db.router(), "POST", "/api/v1/inventory/stock-takes", Some(&f.admin), Some(json!({"warehouse_id":w2,"idempotency_key":"negative-to-zero","lines":[{"product_id":f.product_id,"actual_quantity":"0"}]}))).await;
    assert_eq!(status, StatusCode::CREATED, "{take}");
    let id = take["id"].as_str().unwrap();
    for action in ["submit", "approve"] {
        let (status, body) = call(
            db.router(),
            "POST",
            &format!("/api/v1/inventory/stock-takes/{id}/{action}"),
            Some(&f.admin),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{action}: {body}");
    }
    let zero: (Decimal, Decimal) = sqlx::query_as("select coalesce(sum(remaining_qty), 0), coalesce(sum(remaining_value), 0) from fifo_cost_layers where warehouse_id = $1")
        .bind(w2).fetch_one(&db.pool).await.unwrap();
    assert_eq!(zero, (Decimal::ZERO, Decimal::ZERO));
    assert_eq!(balance(&db, w2, f.product_id).await, Decimal::ZERO);
    let mismatches: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "select b.warehouse_id, b.product_id from warehouse_stock_balances b left join (select warehouse_id, product_id, sum(remaining_qty) quantity, sum(remaining_value) value from fifo_cost_layers group by warehouse_id, product_id) l using (warehouse_id, product_id) where b.quantity <> coalesce(l.quantity, 0) or coalesce(l.value, 0) <> coalesce((select sum(case when l2.movement_type in ('receipt','transfer_in','opening_balance','purchase_receipt') or (l2.movement_type = 'count_adjustment' and l2.quantity > 0) then l2.total_cost when l2.movement_type in ('issue','transfer_out','purchase_return') or (l2.movement_type = 'count_adjustment' and l2.quantity < 0) then -l2.total_cost else 0 end) from stock_ledger l2 where l2.warehouse_id = b.warehouse_id and l2.product_id = b.product_id), 0)",
    ).fetch_all(&db.pool).await.unwrap();
    assert!(
        mismatches.is_empty(),
        "全量數量／估值皆要對帳：{mismatches:?}"
    );
    println!("M04_DEFICIT_RECONCILE before_qty={} before_value={} after_qty={} after_value={} mismatches={}", negative.0, negative.1, zero.0, zero.1, mismatches.len());
    db.teardown().await;
}

#[tokio::test]
async fn m04_m06_m07_m08_pagination_and_openapi_rejections_are_safe_and_exact() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f.admin, f.warehouse_id, f.product_id, "1", "1").await;
    let (status, page) = call(
        db.router(),
        "GET",
        "/api/v1/inventory/stock?page=9223372036854775807&page_size=100",
        Some(&f.admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "巨大 page 不得 panic／500：{page}");
    assert_eq!(page["items"].as_array().unwrap().len(), 0);
    let response = db
        .router()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v1/inventory/stock?page=abc")
                .header("authorization", format!("Bearer {}", f.admin))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(response.headers()["content-type"]
        .to_str()
        .unwrap()
        .starts_with("application/json"));
    let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let envelope: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(envelope["code"], "VALIDATION_ERROR");
    assert!(envelope["details"].is_array());
    let (status, malformed) = call(
        db.router(),
        "POST",
        "/api/v1/inventory/issues",
        Some(&f.admin),
        Some(json!({"warehouse_id":"bad"})),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{malformed}");
    let spec = serde_json::to_value(lt_api::openapi::build_openapi()).unwrap();
    for schema in ["StockIssueInput", "StockTakeLineInput", "StockTakeLine"] {
        let required = spec["components"]["schemas"][schema]["required"]
            .as_array()
            .unwrap();
        assert!(
            !required.contains(&json!("unit_cost")),
            "{schema} optional unit_cost 不可列 required"
        );
    }
    assert!(
        spec["paths"]["/api/v1/inventory/issues"]["post"]["responses"]
            .get("400")
            .is_none()
    );
    println!("M04_HTTP_CONTRACT huge_page=200 query_bad_type=400_JSON malformed_json=422 optional_unit_cost=true");
    db.teardown().await;
}

#[tokio::test]
async fn m04_l03_idempotency_replay_with_different_payload_is_conflict() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let w2 = create_warehouse(&db, &f, "W2", false).await;
    receipt(&db, &f.admin, f.warehouse_id, f.product_id, "10", "10").await;
    let first = create_transfer(&db, &f, w2, f.product_id, "2", "same-transfer-key").await;
    assert_eq!(first["lines"][0]["quantity"], "2.0000");
    let (status, mismatch) = call(db.router(), "POST", "/api/v1/inventory/transfers", Some(&f.admin), Some(json!({"source_warehouse_id":f.warehouse_id,"destination_warehouse_id":w2,"idempotency_key":"same-transfer-key","lines":[{"product_id":f.product_id,"quantity":"3"}]}))).await;
    assert_eq!(status, StatusCode::CONFLICT, "{mismatch}");
    let (status, first_take) = call(db.router(), "POST", "/api/v1/inventory/stock-takes", Some(&f.admin), Some(json!({"warehouse_id":f.warehouse_id,"idempotency_key":"same-take-key","lines":[{"product_id":f.product_id,"actual_quantity":"8"}]}))).await;
    assert_eq!(status, StatusCode::CREATED, "{first_take}");
    let (status, mismatch) = call(db.router(), "POST", "/api/v1/inventory/stock-takes", Some(&f.admin), Some(json!({"warehouse_id":f.warehouse_id,"idempotency_key":"same-take-key","lines":[{"product_id":f.product_id,"actual_quantity":"7"}]}))).await;
    assert_eq!(status, StatusCode::CONFLICT, "{mismatch}");
    println!("M04_IDEMPOTENCY_PAYLOAD transfer_same_key_different_qty=409 stock_take_same_key_different_actual=409");
    db.teardown().await;
}

#[test]
fn m04_l01_checked_in_openapi_matches_generated() {
    let generated = serde_json::to_value(lt_api::openapi::build_openapi()).unwrap();
    let checked_in: Value =
        serde_json::from_str(include_str!("../../../openapi/openapi.json")).unwrap();
    assert_eq!(
        checked_in, generated,
        "簽入 OpenAPI 與路由代碼漂移；請重新生成 openapi/openapi.json"
    );
}

#[tokio::test]
async fn m04_l06_layer_remaining_value_exactly_matches_signed_ledger_at_4dp() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let received = receipt(
        &db,
        &f.admin,
        f.warehouse_id,
        f.product_id,
        "0.3333",
        "10.0001",
    )
    .await;
    assert_eq!(received["total_cost"], "3.3330");
    let (status, issued) = issue(&db, &f.admin, f.warehouse_id, f.product_id, "0.1111").await;
    assert_eq!(status, StatusCode::CREATED, "{issued}");
    assert_eq!(issued["total_cost"], "1.1110");
    let layer_value: Decimal = sqlx::query_scalar(
        "select sum(remaining_value) from fifo_cost_layers where organization_id = $1",
    )
    .bind(f.organization_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let ledger_value: Decimal = sqlx::query_scalar("select sum(case when movement_type in ('receipt','transfer_in','opening_balance','purchase_receipt') or (movement_type = 'count_adjustment' and quantity > 0) then total_cost when movement_type in ('issue','transfer_out','purchase_return') or (movement_type = 'count_adjustment' and quantity < 0) then -total_cost else 0 end) from stock_ledger where organization_id = $1")
        .bind(f.organization_id).fetch_one(&db.pool).await.unwrap();
    assert_eq!(
        layer_value, ledger_value,
        "估值必須與 signed ledger 在 4dp 精確相等"
    );
    let (status, overview) = call(
        db.router(),
        "GET",
        "/api/v1/inventory/stock?page=1&page_size=10",
        Some(&f.admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{overview}");
    assert_eq!(overview["items"][0]["valuation"], ledger_value.to_string());
    println!("M04_VALUATION_PRECISION layer_remaining_value={layer_value} signed_ledger_value={ledger_value} scale=4 exact=true");
    db.teardown().await;
}
