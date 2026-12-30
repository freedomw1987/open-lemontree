//! M00-US-005a（M06-pos）後端 AC／DoD：原子結帳、FIFO＋複式、退貨、收據、日結。

mod common;

use std::collections::BTreeMap;
use std::str::FromStr;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use rust_decimal::Decimal;
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

const PASSWORD: &str = "Str0ng-Passw0rd!2026";

fn dec(value: &str) -> Decimal {
    Decimal::from_str(value).unwrap()
}

async fn login(app: Router, email: &str) -> String {
    let (status, body) = common::send_json(
        app,
        common::post_json(
            "/api/v1/auth/login",
            &json!({"email":email,"password":PASSWORD}),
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

async fn text(app: Router, path: &str, token: &str) -> (StatusCode, String, String) {
    let response = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(path)
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();
    let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .unwrap();
    (
        status,
        content_type,
        String::from_utf8(bytes.to_vec()).unwrap(),
    )
}

#[derive(Clone)]
struct Fixture {
    admin: String,
    actor_id: Uuid,
    organization_id: Uuid,
    store_id: Uuid,
    warehouse_id: Uuid,
    product_id: Uuid,
    product2_id: Uuid,
    client_id: Uuid,
    accounts: BTreeMap<String, Uuid>,
}

async fn fixture(db: &common::TestDb) -> Fixture {
    let (status, body) = common::send_json(
        db.router(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "setup: {body}");
    let admin = login(db.router(), "admin@lemon.test").await;
    let mut products = Vec::new();
    for (sku, name, price) in [("P1", "商品 P1", "100.00"), ("P2", "商品 P2", "33.33")] {
        let (status, product) = call(
            db.router(),
            "POST",
            "/api/v1/catalog/products",
            Some(&admin),
            None,
            Some(json!({"sku":sku,"barcode":format!("{sku}-BAR"),"name":name,"price":price,"currency":"HKD","unit":"件","custom_fields":{}})),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "product: {product}");
        products.push(Uuid::parse_str(product["id"].as_str().unwrap()).unwrap());
    }
    let (status, client) = call(
        db.router(),
        "POST",
        "/api/v1/catalog/clients",
        Some(&admin),
        None,
        Some(json!({"code":"C1","name":"客戶一","email":"c1@example.test","custom_fields":{}})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "client: {client}");
    let ids: (Uuid, Uuid, Uuid, Uuid) = sqlx::query_as(
        "select o.id, s.id, w.id, u.id from organizations o join stores s on s.organization_id=o.id join warehouses w on w.store_id=s.id join users u on u.organization_id=o.id where u.is_super_admin limit 1",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let rows: Vec<(String, Uuid)> = sqlx::query_as("select code, id from accounts")
        .fetch_all(&db.pool)
        .await
        .unwrap();
    Fixture {
        admin,
        actor_id: ids.3,
        organization_id: ids.0,
        store_id: ids.1,
        warehouse_id: ids.2,
        product_id: products[0],
        product2_id: products[1],
        client_id: Uuid::parse_str(client["id"].as_str().unwrap()).unwrap(),
        accounts: rows.into_iter().collect(),
    }
}

async fn receipt(
    db: &common::TestDb,
    f: &Fixture,
    product_id: Uuid,
    quantity: &str,
    unit_cost: &str,
) {
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/inventory/receipts",
        Some(&f.admin),
        None,
        Some(json!({"warehouse_id":f.warehouse_id,"product_id":product_id,"quantity":quantity,"unit_cost":unit_cost})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "receipt: {body}");
}

fn checkout_input(f: &Fixture, method: &str) -> Value {
    json!({
        "store_id":f.store_id,
        "warehouse_id":f.warehouse_id,
        "currency":"HKD",
        "client_id": if method == "credit" { json!(f.client_id) } else { Value::Null },
        "lines":[{"product_id":f.product_id,"quantity":"2","unit_price":"100.00","discount_amount":"0"}],
        "payment":{"method":method,"account_id":f.accounts[match method {"cash"=>"1001","bank"=>"1002",_=>"1101"}],"client_id":if method == "credit" { json!(f.client_id) } else { Value::Null }}
    })
}

async fn checkout(app: Router, token: &str, key: &str, input: Value) -> (StatusCode, Value) {
    call(
        app,
        "POST",
        "/api/v1/pos/checkout",
        Some(token),
        Some(key),
        Some(input),
    )
    .await
}

async fn balance(db: &common::TestDb, f: &Fixture, product_id: Uuid) -> Decimal {
    sqlx::query_scalar("select coalesce((select quantity from warehouse_stock_balances where warehouse_id=$1 and product_id=$2),0)")
        .bind(f.warehouse_id)
        .bind(product_id)
        .fetch_one(&db.pool)
        .await
        .unwrap()
}

async fn refund(
    app: Router,
    token: &str,
    order: &Value,
    line_index: usize,
    quantity: &str,
    key: &str,
) -> (StatusCode, Value) {
    let order_id = order["id"].as_str().unwrap();
    let line_id = order["lines"][line_index]["id"].as_str().unwrap();
    call(
        app,
        "POST",
        &format!("/api/v1/pos/orders/{order_id}/returns"),
        Some(token),
        Some(key),
        Some(json!({"lines":[{"original_line_id":line_id,"quantity":quantity}]})),
    )
    .await
}

async fn journal_by_source(
    db: &common::TestDb,
    source_type: &str,
    source_id: Uuid,
) -> Vec<(String, String, Decimal, Option<Uuid>)> {
    sqlx::query_as(
        "select a.code, l.side, l.amount, l.party_id from journal_lines l join journal_entries e on e.id=l.entry_id join accounts a on a.id=l.account_id where e.source_type=$1 and e.source_id=$2 order by l.line_no",
    )
    .bind(source_type)
    .bind(source_id.to_string())
    .fetch_all(&db.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn m06a_ac1_checkout_is_atomic_fifo_balanced_traceable_and_receipt_matches() {
    // Given P1 兩個 FIFO 批次共 5 件；When 現金結帳 2 件。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, f.product_id, "1", "10").await;
    receipt(&db, &f, f.product_id, "4", "20").await;
    let (status, order) = checkout(
        db.router(),
        &f.admin,
        "ac1-sale",
        checkout_input(&f, "cash"),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    assert_eq!(order["status"], "completed");
    assert_eq!(order["total"], "200.0000");
    assert_eq!(order["lines"][0]["cogs_total"], "30.0000");
    assert_eq!(balance(&db, &f, f.product_id).await, dec("3"));
    let order_id = Uuid::parse_str(order["id"].as_str().unwrap()).unwrap();
    let ledger: Vec<(String, Decimal, Decimal, Uuid)> = sqlx::query_as("select movement_type, quantity, total_cost, actor_id from stock_ledger where reference_type='pos_sale' and reference_id=$1")
        .bind(order_id).fetch_all(&db.pool).await.unwrap();
    assert_eq!(
        ledger,
        [("pos_sale".into(), dec("-2"), dec("30"), f.actor_id)]
    );
    let journal = journal_by_source(&db, "pos_sale", order_id).await;
    assert_eq!(
        journal,
        [
            ("1001".into(), "debit".into(), dec("200"), None),
            ("4001".into(), "credit".into(), dec("200"), None),
            ("5101".into(), "debit".into(), dec("30"), None),
            ("1201".into(), "credit".into(), dec("30"), None),
        ]
    );
    let sums: (Decimal, Decimal) = sqlx::query_as("select coalesce(sum(l.amount) filter(where l.side='debit'),0),coalesce(sum(l.amount) filter(where l.side='credit'),0) from journal_lines l join journal_entries e on e.id=l.entry_id where e.source_id=$1")
        .bind(order_id.to_string()).fetch_one(&db.pool).await.unwrap();
    assert_eq!(sums.0, sums.1);
    let event: (String,String,String,Uuid) = sqlx::query_as("select event_type,schema_version,payload->>'order_id',actor_id from outbox_events where event_type='order.completed'")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(
        event,
        (
            "order.completed".into(),
            "1.0".into(),
            order_id.to_string(),
            f.actor_id
        )
    );
    let (status, content_type, html) = text(
        db.router(),
        &format!("/api/v1/pos/orders/{order_id}/receipt"),
        &f.admin,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(content_type.starts_with("text/html"));
    for expected in ["200.0000", "30.0000", "10.0000", "20.0000", "@media print"] {
        assert!(
            html.contains(expected),
            "receipt missing {expected}: {html}"
        );
    }
    db.teardown().await;
}

#[tokio::test]
async fn m06a_ac1_failed_checkout_rolls_back_every_pos_inventory_journal_and_outbox_row() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, f.product_id, "1", "10").await;
    let before: Vec<(String,i64)> = sqlx::query_as("select 'ledger',count(*) from stock_ledger union all select 'orders',count(*) from sales_orders union all select 'journal',count(*) from journal_entries union all select 'outbox',count(*) from outbox_events order by 1")
        .fetch_all(&db.pool).await.unwrap();
    let (status, denied) = checkout(
        db.router(),
        &f.admin,
        "ac1-fail",
        checkout_input(&f, "cash"),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{denied}");
    assert_eq!(denied["code"], "INV_INSUFFICIENT_STOCK");
    let after: Vec<(String,i64)> = sqlx::query_as("select 'ledger',count(*) from stock_ledger union all select 'orders',count(*) from sales_orders union all select 'journal',count(*) from journal_entries union all select 'outbox',count(*) from outbox_events order by 1")
        .fetch_all(&db.pool).await.unwrap();
    assert_eq!(after, before, "中途失敗必須全部回滾，連 pending 單都不留");
    assert_eq!(balance(&db, &f, f.product_id).await, dec("1"));
    let mut invalid = checkout_input(&f, "credit");
    invalid["payment"]["client_id"] = Value::Null;
    invalid["client_id"] = Value::Null;
    let (status, _) = checkout(db.router(), &f.admin, "ac1-credit-no-client", invalid).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    db.teardown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn m06a_ac2_concurrent_replay_returns_original_and_different_payload_conflicts() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, f.product_id, "5", "10").await;
    let input = checkout_input(&f, "bank");
    let a = tokio::spawn({
        let app = db.router();
        let token = f.admin.clone();
        let input = input.clone();
        async move { checkout(app, &token, "ac2-replay", input).await }
    });
    let b = tokio::spawn({
        let app = db.router();
        let token = f.admin.clone();
        let input = input.clone();
        async move { checkout(app, &token, "ac2-replay", input).await }
    });
    let (a, b) = tokio::join!(a, b);
    let (sa, oa) = a.unwrap();
    let (sb, ob) = b.unwrap();
    assert_eq!(sa, StatusCode::CREATED, "{oa}");
    assert_eq!(sb, StatusCode::CREATED, "{ob}");
    assert_eq!(oa, ob, "重放必須回原銷售單結果");
    let counts: (i64,i64,i64) = sqlx::query_as("select (select count(*) from sales_orders),(select count(*) from stock_ledger where movement_type='pos_sale'),(select count(*) from journal_entries where source_type='pos_sale')")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(counts, (1, 1, 1));
    assert_eq!(balance(&db, &f, f.product_id).await, dec("3"));
    let mut changed = input;
    changed["lines"][0]["quantity"] = json!("1");
    let (status, conflict) = checkout(db.router(), &f.admin, "ac2-replay", changed).await;
    assert_eq!(status, StatusCode::CONFLICT, "{conflict}");
    db.teardown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn m06a_ac3_partial_refund_restores_exact_fifo_layers_and_balances_reversal() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, f.product_id, "1", "10").await;
    receipt(&db, &f, f.product_id, "4", "20").await;
    let (status, order) = checkout(
        db.router(),
        &f.admin,
        "ac3-sale",
        checkout_input(&f, "credit"),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    let original_layers: Vec<(Uuid, Decimal, Decimal)> = sqlx::query_as(
        "select id,remaining_qty,remaining_value from fifo_cost_layers order by sequence",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(original_layers[0].1, dec("0"));
    let replay_a = tokio::spawn({
        let app = db.router();
        let token = f.admin.clone();
        let order = order.clone();
        async move { refund(app, &token, &order, 0, "1", "ac3-r1").await }
    });
    let replay_b = tokio::spawn({
        let app = db.router();
        let token = f.admin.clone();
        let order = order.clone();
        async move { refund(app, &token, &order, 0, "1", "ac3-r1").await }
    });
    let (replay_a, replay_b) = tokio::join!(replay_a, replay_b);
    let (status_a, first) = replay_a.unwrap();
    let (status_b, replayed) = replay_b.unwrap();
    assert_eq!(status_a, StatusCode::CREATED, "{first}");
    assert_eq!(status_b, StatusCode::CREATED, "{replayed}");
    assert_eq!(first, replayed, "退貨併發重放必須回原退貨單");
    let replay_count: i64 =
        sqlx::query_scalar("select count(*) from sales_returns where idempotency_key='ac3-r1'")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(replay_count, 1);
    assert_eq!(first["status"], "completed");
    assert_eq!(first["cogs_amount"], "10.0000");
    let (status, order_after) = call(
        db.router(),
        "GET",
        &format!("/api/v1/pos/orders/{}", order["id"].as_str().unwrap()),
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(order_after["status"], "partially_refunded");
    assert_eq!(order_after["lines"][0]["refunded_quantity"], "1.0000");
    let restored: (Decimal, Decimal) =
        sqlx::query_as("select remaining_qty,remaining_value from fifo_cost_layers where id=$1")
            .bind(original_layers[0].0)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(
        restored,
        (dec("1"), dec("10")),
        "原 FIFO 層必須按原成本還原"
    );
    let return_id = Uuid::parse_str(first["id"].as_str().unwrap()).unwrap();
    let journal = journal_by_source(&db, "pos_return", return_id).await;
    assert_eq!(
        journal,
        [
            ("4002".into(), "debit".into(), dec("100"), None),
            (
                "1101".into(),
                "credit".into(),
                dec("100"),
                Some(f.client_id)
            ),
            ("1201".into(), "debit".into(), dec("10"), None),
            ("5101".into(), "credit".into(), dec("10"), None),
        ]
    );
    let (status, replay) = refund(db.router(), &f.admin, &order, 0, "1", "ac3-r1").await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(replay, first);
    let (status, second) = refund(db.router(), &f.admin, &order, 0, "1", "ac3-r2").await;
    assert_eq!(status, StatusCode::CREATED, "{second}");
    assert_eq!(second["cogs_amount"], "20.0000");
    let (_, order_after) = call(
        db.router(),
        "GET",
        &format!("/api/v1/pos/orders/{}", order["id"].as_str().unwrap()),
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(order_after["status"], "refunded");
    let (status, too_many) = refund(db.router(), &f.admin, &order, 0, "1", "ac3-r3").await;
    assert_eq!(status, StatusCode::CONFLICT, "{too_many}");
    let direct_error = sqlx::query("insert into sales_return_lines(id,return_id,original_line_id,product_id,quantity,refund_amount,cogs_amount,gross_refund_amount,discount_reversal_amount,tax_refund_amount,shipping_refund_amount,fifo_allocations) select gen_random_uuid(),$1,id,product_id,1,100,20,100,0,0,0,'[]' from sales_order_lines where order_id=$2")
        .bind(return_id).bind(Uuid::parse_str(order["id"].as_str().unwrap()).unwrap()).execute(&db.pool).await.unwrap_err();
    assert!(
        direct_error.to_string().contains("refund"),
        "DB 層必須擋超退：{direct_error}"
    );
    eprintln!("M06_OVER_REFUND_SQL quantity=1_after_fully_refunded=DENIED::{direct_error}");
    assert_eq!(balance(&db, &f, f.product_id).await, dec("5"));
    let events: Vec<(String, String)> = sqlx::query_as("select event_type,schema_version from outbox_events where event_type='order.refunded' order by sequence")
        .fetch_all(&db.pool).await.unwrap();
    assert_eq!(
        events,
        [
            ("order.refunded".into(), "1.0".into()),
            ("order.refunded".into(), "1.0".into())
        ]
    );
    db.teardown().await;
}

#[tokio::test]
async fn m06a_ac4_mixed_discount_tax_shipping_are_exact_and_receipt_reconciles() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, f.product_id, "5", "7").await;
    receipt(&db, &f, f.product2_id, "5", "3").await;
    let mut input = checkout_input(&f, "cash");
    input["lines"] = json!([
        {"product_id":f.product_id,"quantity":"2","unit_price":"100.00","discount_amount":"1.25"},
        {"product_id":f.product2_id,"quantity":"3","unit_price":"33.33","discount_amount":"0"}
    ]);
    input["discount"] = json!({"kind":"percent","value":"10"});
    input["tax_rate"] = json!("5");
    input["shipping_total"] = json!("8.88");
    let (status, order) = checkout(db.router(), &f.admin, "ac4-sale", input).await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    // gross=299.99；line discount=1.25；order discount=29.874→29.8740；net=268.8660；tax=13.4433；total=291.1893。
    assert_eq!(order["subtotal"], "299.9900");
    assert_eq!(order["discount_total"], "31.1240");
    assert_eq!(order["tax_total"], "13.4433");
    assert_eq!(order["shipping_total"], "8.8800");
    assert_eq!(order["total"], "291.1893");
    let order_id = Uuid::parse_str(order["id"].as_str().unwrap()).unwrap();
    let journal = journal_by_source(&db, "pos_sale", order_id).await;
    for (code, side, amount) in [
        ("1001", "debit", "291.1893"),
        ("4001", "credit", "299.99"),
        ("4002", "debit", "31.124"),
        ("2002", "credit", "13.4433"),
        ("4003", "credit", "8.88"),
    ] {
        assert!(
            journal
                .iter()
                .any(|line| line.0 == code && line.1 == side && line.2 == dec(amount)),
            "missing {code} {side} {amount}: {journal:?}"
        );
    }
    let sums: (Decimal,Decimal) = sqlx::query_as("select sum(l.amount) filter(where l.side='debit'),sum(l.amount) filter(where l.side='credit') from journal_lines l join journal_entries e on e.id=l.entry_id where e.source_id=$1")
        .bind(order_id.to_string()).fetch_one(&db.pool).await.unwrap();
    assert_eq!(sums.0, sums.1);
    let (_, _, html) = text(
        db.router(),
        &format!("/api/v1/pos/orders/{order_id}/receipt"),
        &f.admin,
    )
    .await;
    for expected in ["299.9900", "31.1240", "13.4433", "8.8800", "291.1893"] {
        assert!(html.contains(expected));
    }
    // 定額折扣亦使用同一確定性分攤；大於小計必須拒絕。
    let mut fixed = checkout_input(&f, "cash");
    fixed["lines"][0]["quantity"] = json!("1");
    fixed["discount"] = json!({"kind":"fixed","value":"2.50"});
    let (status, fixed_order) = checkout(db.router(), &f.admin, "ac4-fixed", fixed).await;
    assert_eq!(status, StatusCode::CREATED, "{fixed_order}");
    assert_eq!(fixed_order["discount_total"], "2.5000");
    let mut excessive = checkout_input(&f, "cash");
    excessive["discount"] = json!({"kind":"fixed","value":"999999"});
    let (status, _) = checkout(db.router(), &f.admin, "ac4-excessive", excessive).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    db.teardown().await;
}

#[tokio::test]
async fn m06a_ac5_day_close_is_derived_from_journal_and_ledger_exactly() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, f.product_id, "20", "10").await;
    receipt(&db, &f, f.product2_id, "20", "3").await;
    let mut orders = Vec::new();
    for method in ["cash", "bank", "credit"] {
        let (status, order) = checkout(
            db.router(),
            &f.admin,
            &format!("day-{method}"),
            checkout_input(&f, method),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{order}");
        orders.push(order);
    }
    let (status, returned) = refund(db.router(), &f.admin, &orders[0], 0, "1", "day-return").await;
    assert_eq!(status, StatusCode::CREATED, "{returned}");
    let today: chrono::NaiveDate =
        sqlx::query_scalar("select occurred_at::date from sales_orders limit 1")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let path = format!("/api/v1/pos/day-close?date={today}&store_id={}", f.store_id);
    let (status, summary) = call(db.router(), "GET", &path, Some(&f.admin), None, None).await;
    assert_eq!(status, StatusCode::OK, "{summary}");
    assert_eq!(summary["gross_sales"], "600.0000");
    assert_eq!(summary["discount_total"], "0.0000");
    assert_eq!(summary["refund_total"], "100.0000");
    assert_eq!(summary["net_income"], "500.0000");
    assert_eq!(summary["cogs_total"], "50.0000");
    assert_eq!(summary["gross_profit"], "450.0000");
    assert_eq!(summary["sale_count"], 3);
    assert_eq!(summary["return_count"], 1);
    assert_eq!(summary["payments"][0]["account_code"], "1001");
    assert_eq!(summary["payments"][0]["net_received"], "100.0000");
    assert_eq!(summary["payments"][1]["net_received"], "200.0000");
    assert_eq!(summary["payments"][2]["net_received"], "200.0000");
    let (receipt_status, receipt_type, receipt_html) = text(
        db.router(),
        &format!(
            "/api/v1/pos/day-close/receipt?date={today}&store_id={}",
            f.store_id
        ),
        &f.admin,
    )
    .await;
    assert_eq!(receipt_status, StatusCode::OK);
    assert!(receipt_type.starts_with("text/html"));
    for expected in [
        "600.0000",
        "100.0000",
        "500.0000",
        "50.0000",
        "450.0000",
        "@media print",
    ] {
        assert!(receipt_html.contains(expected), "日結列印缺 {expected}");
    }
    let journal_net: Decimal = sqlx::query_as::<_,(Decimal,)>("select coalesce(sum(case when e.source_type='pos_sale' and a.code='4001' and l.side='credit' then l.amount when e.source_type='pos_sale' and a.code='4002' and l.side='debit' then -l.amount when e.source_type='pos_return' and a.code='4002' and l.side='debit' then -l.amount when e.source_type='pos_return' and a.code='4002' and l.side='credit' then l.amount else 0 end),0) from journal_lines l join journal_entries e on e.id=l.entry_id join accounts a on a.id=l.account_id left join sales_orders o on o.id::text=e.source_id left join sales_returns r on r.id::text=e.source_id left join sales_orders ro on ro.id=r.original_order_id where e.entry_date=$1 and coalesce(o.store_id,ro.store_id)=$2")
        .bind(today).bind(f.store_id).fetch_one(&db.pool).await.unwrap().0;
    assert_eq!(dec(summary["net_income"].as_str().unwrap()), journal_net);
    let ledger_cogs: Decimal = sqlx::query_scalar("select coalesce(sum(total_cost) filter(where movement_type='pos_sale'),0)-coalesce(sum(total_cost) filter(where movement_type='pos_return'),0) from stock_ledger where occurred_at::date=$1")
        .bind(today).fetch_one(&db.pool).await.unwrap();
    assert_eq!(dec(summary["cogs_total"].as_str().unwrap()), ledger_cogs);
    let reconcile: (Decimal, Decimal, Decimal, Decimal, i64) = sqlx::query_as("with l as(select warehouse_id,product_id,sum(quantity) q from stock_ledger group by warehouse_id,product_id), b as(select warehouse_id,product_id,sum(quantity) q from warehouse_stock_balances group by warehouse_id,product_id) select coalesce((select sum(q) from b),0),coalesce((select sum(q) from l),0),coalesce((select sum(amount) filter(where side='debit') from journal_lines),0),coalesce((select sum(amount) filter(where side='credit') from journal_lines),0),(select count(*) from b full join l using(warehouse_id,product_id) where b.q is distinct from coalesce(l.q,0))")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(reconcile.0, reconcile.1);
    assert_eq!(reconcile.2, reconcile.3);
    assert_eq!(reconcile.4, 0);
    eprintln!("M06_RECONCILE balance_sum={} ledger_sum={} journal_debit={} journal_credit={} mismatches={} day_net_income={} day_cogs={} day_gross_profit={}", reconcile.0, reconcile.1, reconcile.2, reconcile.3, reconcile.4, summary["net_income"], summary["cogs_total"], summary["gross_profit"]);
    db.teardown().await;
}

#[tokio::test]
async fn m06a_ac4_refund_reverses_gross_discount_tax_and_shipping_consistently() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, f.product_id, "2", "15").await;
    let mut input = checkout_input(&f, "cash");
    input["discount"] = json!({"kind":"percent","value":"10"});
    input["tax_rate"] = json!("5");
    input["shipping_total"] = json!("10");
    let (status, order) = checkout(db.router(), &f.admin, "ac4-refund-sale", input).await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    assert_eq!(order["subtotal"], "200.0000");
    assert_eq!(order["discount_total"], "20.0000");
    assert_eq!(order["tax_total"], "9.0000");
    assert_eq!(order["total"], "199.0000");
    let (status, returned) = refund(db.router(), &f.admin, &order, 0, "1", "ac4-refund-r1").await;
    assert_eq!(status, StatusCode::CREATED, "{returned}");
    assert_eq!(returned["refund_amount"], "99.5000");
    assert_eq!(returned["cogs_amount"], "15.0000");
    assert_eq!(returned["lines"][0]["gross_refund_amount"], "100.0000");
    assert_eq!(returned["lines"][0]["discount_reversal_amount"], "10.0000");
    assert_eq!(returned["lines"][0]["tax_refund_amount"], "4.5000");
    assert_eq!(returned["lines"][0]["shipping_refund_amount"], "5.0000");
    let return_id = Uuid::parse_str(returned["id"].as_str().unwrap()).unwrap();
    let journal = journal_by_source(&db, "pos_return", return_id).await;
    assert_eq!(
        journal,
        [
            ("4002".into(), "debit".into(), dec("100"), None),
            ("4002".into(), "credit".into(), dec("10"), None),
            ("2002".into(), "debit".into(), dec("4.5"), None),
            ("4003".into(), "debit".into(), dec("5"), None),
            ("1001".into(), "credit".into(), dec("99.5"), None),
            ("1201".into(), "debit".into(), dec("15"), None),
            ("5101".into(), "credit".into(), dec("15"), None),
        ]
    );
    db.teardown().await;
}

#[tokio::test]
async fn m06a_state_machine_pending_cancel_checkout_and_terminal_guards() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, f.product_id, "5", "10").await;
    let input = checkout_input(&f, "cash");
    let (status, pending) = call(
        db.router(),
        "POST",
        "/api/v1/pos/orders",
        Some(&f.admin),
        Some("state-pending"),
        Some(input.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{pending}");
    assert_eq!(pending["status"], "pending");
    let id = pending["id"].as_str().unwrap();
    let (status, cancelled) = call(
        db.router(),
        "POST",
        &format!("/api/v1/pos/orders/{id}/cancel"),
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{cancelled}");
    assert_eq!(cancelled["status"], "cancelled");
    let (status, illegal) = call(
        db.router(),
        "POST",
        &format!("/api/v1/pos/orders/{id}/checkout"),
        Some(&f.admin),
        Some("state-pending"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{illegal}");
    let (status, pending2) = call(
        db.router(),
        "POST",
        "/api/v1/pos/orders",
        Some(&f.admin),
        Some("state-complete"),
        Some(input),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let id2 = pending2["id"].as_str().unwrap();
    let (status, completed) = call(
        db.router(),
        "POST",
        &format!("/api/v1/pos/orders/{id2}/checkout"),
        Some(&f.admin),
        Some("state-complete"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{completed}");
    assert_eq!(completed["status"], "completed");
    let db_error = sqlx::query("update sales_orders set total=0 where id=$1")
        .bind(Uuid::parse_str(id2).unwrap())
        .execute(&db.pool)
        .await
        .unwrap_err();
    assert!(
        db_error.to_string().contains("completed"),
        "completed 金額不得直接 UPDATE：{db_error}"
    );
    let mut guard_tx = db.pool.begin().await.unwrap();
    sqlx::query("set local pos.allow_write='on'")
        .execute(&mut *guard_tx)
        .await
        .unwrap();
    let guc_error = sqlx::query("update sales_orders set total=0 where id=$1")
        .bind(Uuid::parse_str(id2).unwrap())
        .execute(&mut *guard_tx)
        .await
        .unwrap_err();
    guard_tx.rollback().await.unwrap();
    assert!(
        guc_error.to_string().contains("completed"),
        "GUC 不得成為後門：{guc_error}"
    );
    db.teardown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 16)]
async fn m06a_dod_50_concurrent_checkouts_zero_oversell_zero_deadlock_and_full_reconciliation() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, f.product_id, "25", "10").await;
    let started = Instant::now();
    let mut tasks = Vec::new();
    for index in 0..50 {
        let app = db.router();
        let token = f.admin.clone();
        let mut input = checkout_input(&f, "cash");
        input["lines"][0]["quantity"] = json!("1");
        tasks.push(tokio::spawn(async move {
            tokio::time::timeout(
                Duration::from_secs(30),
                checkout(app, &token, &format!("concurrent-{index}"), input),
            )
            .await
        }));
    }
    let mut created = 0;
    let mut conflict = 0;
    for task in tasks {
        let (status, body) = task.await.unwrap().expect("checkout timeout/deadlock");
        match status {
            StatusCode::CREATED => created += 1,
            StatusCode::CONFLICT => {
                assert_eq!(body["code"], "INV_INSUFFICIENT_STOCK", "{body}");
                conflict += 1;
            }
            _ => panic!("unexpected {status}: {body}"),
        }
    }
    assert_eq!((created, conflict), (25, 25));
    assert_eq!(balance(&db, &f, f.product_id).await, dec("0"));
    let mismatch: i64 = sqlx::query_scalar("with l as(select warehouse_id,product_id,sum(quantity) q from stock_ledger group by warehouse_id,product_id) select count(*) from warehouse_stock_balances b full join l using(warehouse_id,product_id) where b.quantity is distinct from coalesce(l.q,0)")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(mismatch, 0, "結餘必須等於全量 ledger（無過濾）");
    let unbalanced: i64 = sqlx::query_scalar("select count(*) from journal_entries e where (select coalesce(sum(case when side='debit' then amount else -amount end),0) from journal_lines where entry_id=e.id)<>0")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(unbalanced, 0);
    eprintln!("M06_CONCURRENT=50 created={created} rejected={conflict} balance=0 elapsed_ms={} deadlocks=0",started.elapsed().as_millis());
    db.teardown().await;
}

async fn create_employee(
    db: &common::TestDb,
    f: &Fixture,
    suffix: &str,
    permissions: Value,
    store_id: Uuid,
    warehouse_id: Uuid,
) -> String {
    let email = format!("{suffix}@lemon.test");
    let (status, role) = call(
        db.router(),
        "POST",
        "/api/v1/identity/roles",
        Some(&f.admin),
        None,
        Some(json!({"name":suffix,"permissions":permissions})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{role}");
    let (status,employee) = call(db.router(),"POST","/api/v1/identity/employees",Some(&f.admin),None,Some(json!({"name":suffix,"email":email,"password":PASSWORD,"role_id":role["id"],"store_ids":[store_id],"warehouse_ids":[warehouse_id]}))).await;
    assert_eq!(status, StatusCode::CREATED, "{employee}");
    login(db.router(), &email).await
}

#[tokio::test]
async fn m06a_permission_scope_and_input_guards_never_panic_or_write() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, f.product_id, "10", "10").await;
    let reader = create_employee(
        &db,
        &f,
        "posreader",
        json!(["pos:read"]),
        f.store_id,
        f.warehouse_id,
    )
    .await;
    let (status, denied) = checkout(
        db.router(),
        &reader,
        "no-create",
        checkout_input(&f, "cash"),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{denied}");
    let creator = create_employee(
        &db,
        &f,
        "poscreator",
        json!(["pos:create"]),
        f.store_id,
        f.warehouse_id,
    )
    .await;
    let (status, order) = checkout(
        db.router(),
        &creator,
        "create-only",
        checkout_input(&f, "cash"),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    let (status, denied) = refund(db.router(), &creator, &order, 0, "1", "no-refund").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{denied}");
    let other_store: Uuid = sqlx::query_scalar("insert into stores(id,organization_id,code,name) values(gen_random_uuid(),$1,'S2','其他店') returning id")
        .bind(f.organization_id).fetch_one(&db.pool).await.unwrap();
    let other_wh: Uuid = sqlx::query_scalar("insert into warehouses(id,store_id,code,name) values(gen_random_uuid(),$1,'W2','其他倉') returning id")
        .bind(other_store).fetch_one(&db.pool).await.unwrap();
    let scoped = create_employee(
        &db,
        &f,
        "posscoped",
        json!(["pos:create"]),
        other_store,
        other_wh,
    )
    .await;
    let (status, denied) = checkout(
        db.router(),
        &scoped,
        "wrong-scope",
        checkout_input(&f, "cash"),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "無標頭仍須由 DB scope 拒絕：{denied}"
    );
    for (label, mutate) in [
        ("zero", json!({"path":"quantity","value":"0"})),
        ("negative", json!({"path":"quantity","value":"-1"})),
        (
            "huge",
            json!({"path":"unit_price","value":"999999999999999999999999999999"}),
        ),
    ] {
        let mut input = checkout_input(&f, "cash");
        let path = mutate["path"].as_str().unwrap();
        input["lines"][0][path] = mutate["value"].clone();
        let (status, body) =
            checkout(db.router(), &f.admin, &format!("guard-{label}"), input).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{label}: {body}");
        assert_eq!(body["code"], "VALIDATION_ERROR");
    }
    let mut json_number = checkout_input(&f, "cash");
    json_number["lines"][0]["quantity"] = json!(1);
    let (status, body) = checkout(db.router(), &f.admin, "guard-json-number", json_number).await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "JSON number 不得當定點字串：{body}"
    );
    let (status, body) = call(
        db.router(),
        "GET",
        "/api/v1/pos/orders?page=999999999999999999&page_size=-2",
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert!(
        matches!(
            status,
            StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY
        ),
        "pagination: {body}"
    );
    let (status, body) = call(
        db.router(),
        "GET",
        "/api/v1/pos/orders?page=abc",
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body["request_id"].is_string());
    db.teardown().await;
}

#[tokio::test]
async fn m06a_medium1_ghost_return_and_refunded_total_tampering_are_rejected() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, f.product_id, "5", "10").await;
    let (status, order) = checkout(
        db.router(),
        &f.admin,
        "hard-ghost-source",
        checkout_input(&f, "cash"),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    let order_id = Uuid::parse_str(order["id"].as_str().unwrap()).unwrap();
    let before: (i64, Decimal) =
        sqlx::query_as("select count(*),coalesce(sum(refunded_total),0) from sales_orders")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let ghost_error = sqlx::query("insert into sales_returns(id,organization_id,return_no,original_order_id,status,idempotency_key,request_hash,refund_amount,cogs_amount,actor_id) values(gen_random_uuid(),$1,'SR-GHOST',$2,'completed','hard-ghost',repeat('g',64),888888,0,$3)")
        .bind(f.organization_id).bind(order_id).bind(f.actor_id).execute(&db.pool).await.unwrap_err();
    assert!(
        ghost_error
            .to_string()
            .contains("direct POS return writes are forbidden"),
        "真錯誤：{ghost_error}"
    );
    let after_ghost: (i64, Decimal) =
        sqlx::query_as("select count(*),coalesce(sum(refunded_total),0) from sales_orders")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(
        after_ghost, before,
        "幽靈退貨必須零殘留、refunded_total 不可被推高"
    );
    let update_error = sqlx::query("update sales_orders set refunded_total=888888 where id=$1")
        .bind(order_id)
        .execute(&db.pool)
        .await
        .unwrap_err();
    assert!(
        update_error
            .to_string()
            .contains("refunded total must equal posted returns"),
        "直改 refunded_total 必須被拒：{update_error}"
    );
    let refunded_total: Decimal =
        sqlx::query_scalar("select refunded_total from sales_orders where id=$1")
            .bind(order_id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(refunded_total, Decimal::ZERO);
    let (status, returned) =
        refund(db.router(), &f.admin, &order, 0, "1", "hard-real-refund").await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "正路退貨不可被新護欄誤擋：{returned}"
    );
    let refunded_total: Decimal =
        sqlx::query_scalar("select refunded_total from sales_orders where id=$1")
            .bind(order_id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(refunded_total, dec("100"));
    eprintln!("MEDIUM1_SQL ghost_insert=DENIED::{ghost_error} refunded_total_update=DENIED::{update_error} api_refund=100.0000");
    db.teardown().await;
}

#[tokio::test]
async fn m06a_medium2_fake_completed_order_insert_is_rejected_without_residue() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, f.product_id, "5", "10").await;
    let before: i64 = sqlx::query_scalar("select count(*) from sales_orders")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let insert_error = sqlx::query("insert into sales_orders(id,organization_id,order_no,store_id,warehouse_id,status,currency,subtotal,total,paid_total,cashier_id,idempotency_key,request_hash) values(gen_random_uuid(),$1,'SO-FAKE',$2,$3,'completed','HKD',999999,999999,999999,$4,'hard-fake',repeat('f',64))")
        .bind(f.organization_id).bind(f.store_id).bind(f.warehouse_id).bind(f.actor_id).execute(&db.pool).await.unwrap_err();
    assert!(
        insert_error
            .to_string()
            .contains("direct POS order writes are forbidden"),
        "真錯誤：{insert_error}"
    );
    let after: i64 = sqlx::query_scalar("select count(*) from sales_orders")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(after, before, "假 completed 單必須零殘留");
    let (status, order) = checkout(
        db.router(),
        &f.admin,
        "hard-real-checkout",
        checkout_input(&f, "cash"),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "正路結帳不可被誤擋：{order}");
    eprintln!("MEDIUM2_SQL fake_completed_insert=DENIED::{insert_error} api_checkout=201");
    db.teardown().await;
}

#[tokio::test]
async fn m06a_low1_permission_catalog_removes_dead_pos_codes() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let (status, catalog) = call(
        db.router(),
        "GET",
        "/api/v1/identity/permissions",
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{catalog}");
    let serialized = catalog.to_string();
    for active in ["pos:create", "pos:refund", "pos:read", "pos:day_close"] {
        assert!(serialized.contains(active), "缺少有效碼 {active}");
    }
    for dead in ["pos:return", "pos:summary"] {
        assert!(!serialized.contains(dead), "死權限碼仍公開：{dead}");
    }
    assert!(!lt_identity::permissions::is_known("pos:return"));
    assert!(!lt_identity::permissions::is_known("pos:summary"));
    db.teardown().await;
}

#[tokio::test]
async fn m06a_low2_pos_oversized_body_is_413_and_login_limit_is_unchanged() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let mut input = checkout_input(&f, "cash");
    input["padding"] = json!("A".repeat(3 * 1024 * 1024));
    let (status, body) = checkout(db.router(), &f.admin, "hard-oversize", input).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{body}");
    assert_eq!(body["code"], "PAYLOAD_TOO_LARGE");
    let orders: i64 = sqlx::query_scalar("select count(*) from sales_orders")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(orders, 0);
    let (status, login_body) = common::send_json(
        db.router(),
        common::post_json("/api/v1/auth/login", &json!({"email":"admin@lemon.test","password":PASSWORD,"padding":"B".repeat(1024 * 1024 + 128 * 1024)})),
    ).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "非 POS login 的既有 2 MiB 行為不可被 POS 上限改變：{login_body}"
    );
    let spec = serde_json::to_value(lt_api::openapi::build_openapi()).unwrap();
    for (path, method) in [
        ("/api/v1/pos/checkout", "post"),
        ("/api/v1/pos/orders", "post"),
        ("/api/v1/pos/orders/{id}/returns", "post"),
    ] {
        assert!(
            spec["paths"][path][method]["responses"]["413"].is_object(),
            "{method} {path} 缺 413 契約"
        );
    }
    db.teardown().await;
}

#[tokio::test]
async fn m06a_hardening_pos_definer_acl_and_runtime_channel_are_narrowed() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let functions: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "select p.proname,pg_get_userbyid(p.proowner),p.proacl::text from pg_proc p join pg_namespace n on n.oid=p.pronamespace where n.nspname=current_schema() and p.prosecdef and p.proname like 'pos\\_%' escape '\\' order by p.proname",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(
        functions.len(),
        9,
        "應有 9 個 POS definer 函式：{functions:?}"
    );
    for (name, owner, acl) in functions {
        assert_eq!(owner, "lt_pos_definer", "{name} owner 錯誤");
        let acl = acl.expect("definer 函式必須 REVOKE 預設 PUBLIC ACL");
        assert!(
            !acl.split(',').any(|entry| entry.starts_with("=X/")),
            "{name} 對 PUBLIC 開放：{acl}"
        );
        assert!(
            acl.contains("lt_pos_definer=X/"),
            "{name} 缺 definer grant：{acl}"
        );
    }
    let runtime_execute: bool = sqlx::query_scalar("select has_function_privilege('lt_app',format('%I.pos_insert_order(jsonb,jsonb,jsonb)',current_schema()),'EXECUTE')")
        .fetch_one(&db.pool).await.unwrap();
    assert!(runtime_execute, "正式 runtime 必須可呼叫生產受控函式");
    let mut conn = db.pool.acquire().await.unwrap();
    sqlx::query("set role lt_app")
        .execute(&mut *conn)
        .await
        .unwrap();
    let error = sqlx::query("insert into sales_orders(id,organization_id,order_no,store_id,warehouse_id,status,currency,subtotal,total,paid_total,cashier_id,idempotency_key,request_hash) values(gen_random_uuid(),$1,'SO-RUNTIME-FAKE',$2,$3,'completed','HKD',1,1,1,$4,'runtime-fake',repeat('x',64))")
        .bind(f.organization_id).bind(f.store_id).bind(f.warehouse_id).bind(f.actor_id)
        .execute(&mut *conn).await.unwrap_err();
    assert!(
        error
            .to_string()
            .contains("direct POS order writes are forbidden"),
        "lt_app raw INSERT 必須被拒：{error}"
    );
    sqlx::query("reset role").execute(&mut *conn).await.unwrap();
    drop(conn);
    eprintln!("POS_DEFINER_ACL functions=9 public_execute=0 runtime_controlled_execute=true runtime_raw_insert=DENIED::{error}");
    db.teardown().await;
}

fn controlled_order_parts(f: &Fixture, id: Uuid, total: &str) -> (Value, Value, Value) {
    let order = json!({
        "id":id,"organization_id":f.organization_id,"order_no":format!("SO-{id}"),
        "store_id":f.store_id,"warehouse_id":f.warehouse_id,"currency":"HKD",
        "subtotal":total,"discount_total":"0.0000","tax_total":"0.0000","shipping_total":"0.0000",
        "total":total,"client_id":Value::Null,"cashier_id":f.actor_id,
        "idempotency_key":format!("runtime-{id}"),"request_hash":"z".repeat(64),
    });
    let lines = json!([{
        "id":Uuid::new_v4(),"product_id":f.product_id,"quantity":"1.0000","unit_price":total,
        "discount_amount":"0.0000","order_discount_amount":"0.0000","gross_total":total,
        "line_total":total,"tax_amount":"0.0000","shipping_amount":"0.0000",
    }]);
    let payment = json!({"id":Uuid::new_v4(),"method":"cash","account_id":f.accounts["1001"],"amount":total,"client_id":Value::Null});
    (order, lines, payment)
}

async fn pending(db: &common::TestDb, f: &Fixture, key: &str, input: Value) -> Value {
    let (status, order) = call(
        db.router(),
        "POST",
        "/api/v1/pos/orders",
        Some(&f.admin),
        Some(key),
        Some(input),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    assert_eq!(order["status"], "pending");
    order
}

async fn complete_error(db: &common::TestDb, order_id: Uuid, journal_id: Option<Uuid>) -> String {
    let mut conn = db.pool.acquire().await.unwrap();
    sqlx::query("set session authorization lt_app")
        .execute(&mut *conn)
        .await
        .unwrap();
    let error = sqlx::query("select pos_complete_sales_order($1,$2)")
        .bind(order_id)
        .bind(journal_id)
        .execute(&mut *conn)
        .await
        .unwrap_err();
    sqlx::query("reset session authorization")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    error.to_string()
}

async fn custom_journal(
    db: &common::TestDb,
    f: &Fixture,
    source_id: Uuid,
    suffix: &str,
    lines: Value,
) -> Uuid {
    let id = Uuid::new_v4();
    let mut conn = db.pool.acquire().await.unwrap();
    // M09 deferred journal/document invariant：negative fixture 都要喺同一 transaction
    // 建立合法雙向連結；之後交回 pos_complete_sales_order 驗證原本嘅錯誤。
    sqlx::query("begin").execute(&mut *conn).await.unwrap();
    sqlx::query("set role lt_accounting_definer")
        .execute(&mut *conn)
        .await
        .unwrap();
    sqlx::query("insert into journal_entries(id,organization_id,entry_no,entry_date,memo,source_type,source_id,base_currency,idempotency_key,request_hash,actor_id) values($1,$2,$3,current_date,'negative fixture','pos_sale',$4,'HKD',$5,repeat('h',64),$6)")
        .bind(id).bind(f.organization_id).bind(format!("JE-{id}")).bind(source_id.to_string())
        .bind(format!("custom-{suffix}-{id}")).bind(f.actor_id).execute(&mut *conn).await.unwrap();
    for (index, line) in lines.as_array().unwrap().iter().enumerate() {
        let code = line[0].as_str().unwrap();
        let account_id: Uuid =
            sqlx::query_scalar("select id from accounts where organization_id=$1 and code=$2")
                .bind(f.organization_id)
                .bind(code)
                .fetch_one(&mut *conn)
                .await
                .unwrap();
        sqlx::query("insert into journal_lines(id,entry_id,line_no,account_id,side,amount) values(gen_random_uuid(),$1,$2,$3,$4,$5::numeric)")
            .bind(id).bind((index+1) as i32).bind(account_id).bind(line[1].as_str().unwrap()).bind(line[2].as_str().unwrap())
            .execute(&mut *conn).await.unwrap();
    }
    sqlx::query("set role lt_pos_definer")
        .execute(&mut *conn)
        .await
        .unwrap();
    sqlx::query("update sales_orders set journal_entry_id=$1 where id=$2")
        .bind(id)
        .bind(source_id)
        .execute(&mut *conn)
        .await
        .unwrap();
    sqlx::query("reset role").execute(&mut *conn).await.unwrap();
    sqlx::query("commit").execute(&mut *conn).await.unwrap();
    drop(conn);
    id
}

#[tokio::test]
async fn m06a_new_medium1_runtime_cannot_forge_completed_order_and_leaves_zero_residue() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let id = Uuid::new_v4();
    let (order, lines, payment) = controlled_order_parts(&f, id, "999999.0000");
    let mut conn = db.pool.acquire().await.unwrap();
    sqlx::query("set session authorization lt_app")
        .execute(&mut *conn)
        .await
        .unwrap();
    let identity: (String, String, bool, bool) = sqlx::query_as("select current_user,session_user,current_setting('is_superuser')::boolean,current_setting('is_superuser')::boolean")
        .fetch_one(&mut *conn).await.unwrap();
    assert_eq!(identity.0, "lt_app");
    assert_eq!(identity.1, "lt_app");
    assert!(!identity.2 && !identity.3);
    sqlx::query("begin").execute(&mut *conn).await.unwrap();
    sqlx::query("select pos_insert_order($1::jsonb,$2::jsonb,$3::jsonb)")
        .bind(order)
        .bind(lines)
        .bind(payment)
        .execute(&mut *conn)
        .await
        .unwrap();
    sqlx::query("savepoint forged_completion")
        .execute(&mut *conn)
        .await
        .unwrap();
    let null_error = sqlx::query("select pos_complete_sales_order($1,null)")
        .bind(id)
        .execute(&mut *conn)
        .await
        .unwrap_err();
    assert!(
        null_error.to_string().contains("non-null journal_entry_id"),
        "{null_error}"
    );
    sqlx::query("rollback to savepoint forged_completion")
        .execute(&mut *conn)
        .await
        .unwrap();
    let pending: String = sqlx::query_scalar("select status from sales_orders where id=$1")
        .bind(id)
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(pending, "pending");
    sqlx::query("savepoint unknown_journal")
        .execute(&mut *conn)
        .await
        .unwrap();
    let unknown_error = sqlx::query("select pos_complete_sales_order($1,$2)")
        .bind(id)
        .bind(Uuid::new_v4())
        .execute(&mut *conn)
        .await
        .unwrap_err();
    assert!(
        unknown_error
            .to_string()
            .contains("must belong to order and organization"),
        "{unknown_error}"
    );
    sqlx::query("rollback to savepoint unknown_journal")
        .execute(&mut *conn)
        .await
        .unwrap();
    sqlx::query("rollback").execute(&mut *conn).await.unwrap();
    let mut mismatched = controlled_order_parts(&f, Uuid::new_v4(), "777777.0000");
    mismatched.1[0]["line_total"] = json!("100.0000");
    mismatched.1[0]["gross_total"] = json!("100.0000");
    mismatched.1[0]["unit_price"] = json!("100.0000");
    mismatched.2["amount"] = json!("100.0000");
    sqlx::query("begin").execute(&mut *conn).await.unwrap();
    let mismatch_error = sqlx::query("select pos_insert_order($1::jsonb,$2::jsonb,$3::jsonb)")
        .bind(mismatched.0)
        .bind(mismatched.1)
        .bind(mismatched.2)
        .execute(&mut *conn)
        .await
        .unwrap_err();
    assert!(
        mismatch_error.to_string().contains("gross totals"),
        "{mismatch_error}"
    );
    sqlx::query("rollback").execute(&mut *conn).await.unwrap();
    sqlx::query("reset session authorization")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    let residue: (i64, i64, i64) = sqlx::query_as("select (select count(*) from sales_orders),(select count(*) from journal_entries),(select count(*) from stock_ledger where movement_type='pos_sale')")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(residue, (0, 0, 0), "三種偽造均須零殘留");
    eprintln!("RUNTIME_FORGE_NULL ERROR: {null_error}");
    eprintln!("RUNTIME_FORGE_UNKNOWN ERROR: {unknown_error}");
    eprintln!("RUNTIME_INSERT_MISMATCH ERROR: {mismatch_error}");
    eprintln!("RUNTIME_FORGE_RESIDUE orders=0 je_count=0 ledger_count=0");
    db.teardown().await;
}

#[tokio::test]
async fn m06a_new_low2_insert_order_rejects_bad_totals_and_payment() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    for (label, total, payment, expected) in [
        (
            "total",
            "200.0000",
            "100.0000",
            "discounted lines plus tax and shipping",
        ),
        (
            "payment",
            "100.0000",
            "99.0000",
            "payment amount must equal order total",
        ),
    ] {
        let id = Uuid::new_v4();
        let (order, lines, mut payment_json) = controlled_order_parts(&f, id, "100.0000");
        let order = if label == "total" {
            let mut changed = order;
            changed["total"] = json!(total);
            payment_json["amount"] = json!(total);
            changed
        } else {
            payment_json["amount"] = json!(payment);
            order
        };
        let mut conn = db.pool.acquire().await.unwrap();
        sqlx::query("set session authorization lt_app")
            .execute(&mut *conn)
            .await
            .unwrap();
        let error = sqlx::query("select pos_insert_order($1::jsonb,$2::jsonb,$3::jsonb)")
            .bind(order)
            .bind(lines)
            .bind(payment_json)
            .execute(&mut *conn)
            .await
            .unwrap_err();
        assert!(error.to_string().contains(expected), "{label}: {error}");
        sqlx::query("reset session authorization")
            .execute(&mut *conn)
            .await
            .unwrap();
        drop(conn);
        eprintln!("RUNTIME_INSERT_{label} ERROR: {error}");
    }
    let count: i64 = sqlx::query_scalar("select count(*) from sales_orders")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
    db.teardown().await;
}

#[tokio::test]
async fn m06a_new_low1_completion_checks_every_journal_and_fifo_invariant() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let mut coa_tx = db.pool.begin().await.unwrap();
    lt_accounting::repository::ensure_pos_coa_in_tx(&mut coa_tx, f.organization_id)
        .await
        .unwrap();
    coa_tx.commit().await.unwrap();
    let plain = checkout_input(&f, "cash");
    let cases = vec![
        (
            "03_unbalanced",
            plain.clone(),
            json!([["1001", "debit", "200"], ["4001", "credit", "100"]]),
            "journal is not balanced",
        ),
        (
            "04_funding",
            plain.clone(),
            json!([
                ["1001", "debit", "100"],
                ["4001", "credit", "200"],
                ["5101", "debit", "100"],
                ["1201", "credit", "100"],
                ["5001", "debit", "100"]
            ]),
            "funding debit does not equal order total",
        ),
        (
            "05_gross",
            plain.clone(),
            json!([
                ["1001", "debit", "200"],
                ["4001", "credit", "100"],
                ["2002", "credit", "100"]
            ]),
            "4001 gross revenue",
        ),
        (
            "06_cogs",
            plain.clone(),
            json!([
                ["1001", "debit", "200"],
                ["4001", "credit", "200"],
                ["5101", "debit", "30"],
                ["1201", "credit", "30"]
            ]),
            "COGS does not match order lines",
        ),
        (
            "08_aggregate",
            plain.clone(),
            json!([
                ["1001", "debit", "200"],
                ["4001", "credit", "200"],
                ["5001", "debit", "10"],
                ["5001", "credit", "10"]
            ]),
            "aggregate debit does not match order totals",
        ),
        (
            "09_fifo",
            plain.clone(),
            json!([["1001", "debit", "200"], ["4001", "credit", "200"]]),
            "FIFO ledger does not match order lines",
        ),
    ];
    for (label, input, journal_lines, expected) in cases {
        let order = pending(&db, &f, &format!("invariant-{label}"), input).await;
        let order_id = Uuid::parse_str(order["id"].as_str().unwrap()).unwrap();
        let journal_id = custom_journal(&db, &f, order_id, label, journal_lines).await;
        let error = complete_error(&db, order_id, Some(journal_id)).await;
        assert!(
            error.contains(expected),
            "{label}: expected {expected}: {error}"
        );
        let status: String = sqlx::query_scalar("select status from sales_orders where id=$1")
            .bind(order_id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
        assert_eq!(status, "pending");
        eprintln!("INVARIANT_{label} ERROR: {error}");
    }
    let mut discounted = plain.clone();
    discounted["discount"] = json!({"kind":"percent","value":"10"});
    let order = pending(&db, &f, "invariant-discount", discounted).await;
    let order_id = Uuid::parse_str(order["id"].as_str().unwrap()).unwrap();
    let journal_id = custom_journal(
        &db,
        &f,
        order_id,
        "discount",
        json!([
            ["1001", "debit", "180"],
            ["4001", "credit", "200"],
            ["4002", "debit", "10"],
            ["2002", "credit", "10"],
            ["5001", "debit", "20"]
        ]),
    )
    .await;
    let error = complete_error(&db, order_id, Some(journal_id)).await;
    assert!(error.contains("4002 discount"), "{error}");
    eprintln!("INVARIANT_07_discount ERROR: {error}");
    let mut taxed = plain.clone();
    taxed["tax_rate"] = json!("5");
    taxed["shipping_total"] = json!("10");
    let order = pending(&db, &f, "invariant-tax", taxed).await;
    let order_id = Uuid::parse_str(order["id"].as_str().unwrap()).unwrap();
    let journal_id = custom_journal(
        &db,
        &f,
        order_id,
        "tax",
        json!([
            ["1001", "debit", "220"],
            ["4001", "credit", "200"],
            ["2002", "credit", "4"],
            ["4003", "credit", "16"]
        ]),
    )
    .await;
    let error = complete_error(&db, order_id, Some(journal_id)).await;
    assert!(error.contains("2002 tax"), "{error}");
    eprintln!("INVARIANT_TAX ERROR: {error}");
    let journal_id = custom_journal(
        &db,
        &f,
        order_id,
        "shipping",
        json!([
            ["1001", "debit", "220"],
            ["4001", "credit", "200"],
            ["2002", "credit", "10"],
            ["4003", "credit", "9"],
            ["5001", "credit", "1"]
        ]),
    )
    .await;
    let error = complete_error(&db, order_id, Some(journal_id)).await;
    assert!(error.contains("4003 shipping"), "{error}");
    eprintln!("INVARIANT_SHIPPING ERROR: {error}");
    receipt(&db, &f, f.product_id, "5", "10").await;
    let (status, first) = checkout(db.router(), &f.admin, "cross-link-1", plain.clone()).await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, second) = checkout(db.router(), &f.admin, "cross-link-2", plain).await;
    assert_eq!(status, StatusCode::CREATED);
    let first_id = Uuid::parse_str(first["id"].as_str().unwrap()).unwrap();
    let second_journal = Uuid::parse_str(second["journal_entry_id"].as_str().unwrap()).unwrap();
    let error = complete_error(&db, first_id, Some(second_journal)).await;
    assert!(
        error.contains("must belong to order and organization"),
        "{error}"
    );
    eprintln!("INVARIANT_CROSS_LINK ERROR: {error}");
    db.teardown().await;
}

#[tokio::test]
async fn m06a_new_medium1_plain_discount_tax_shipping_checkouts_still_pass() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, f.product_id, "20", "10").await;
    for (label, discount, tax, shipping) in [
        ("plain", false, false, false),
        ("discount", true, false, false),
        ("tax_shipping", true, true, true),
    ] {
        let mut input = checkout_input(&f, "cash");
        if discount {
            input["discount"] = json!({"kind":"percent","value":"10"});
        }
        if tax {
            input["tax_rate"] = json!("5");
        }
        if shipping {
            input["shipping_total"] = json!("8.88");
        }
        let (status, order) =
            checkout(db.router(), &f.admin, &format!("strict-{label}"), input).await;
        assert_eq!(status, StatusCode::CREATED, "{label}: {order}");
        assert!(order["journal_entry_id"].is_string());
        eprintln!(
            "STRICT_COMPLETION_{label} http=201 total={} journal={}",
            order["total"], order["journal_entry_id"]
        );
    }
    db.teardown().await;
}

async fn call_with_length(
    app: Router,
    path: &str,
    token: &str,
    key: Option<&str>,
    body: Value,
) -> (StatusCode, Value) {
    let text = body.to_string();
    let mut builder = Request::builder()
        .method("POST")
        .uri(path)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .header("content-length", text.len());
    if let Some(key) = key {
        builder = builder.header("idempotency-key", key);
    }
    common::send_json(app, builder.body(Body::from(text)).unwrap()).await
}

#[tokio::test]
async fn m06a_new_low3_body_prefilter_only_covers_three_body_routes() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, f.product_id, "10", "10").await;
    let mut oversized = checkout_input(&f, "cash");
    oversized["padding"] = json!("A".repeat(3 * 1024 * 1024));
    for (path, key) in [
        ("/api/v1/pos/checkout", "body-route-checkout"),
        ("/api/v1/pos/orders", "body-route-create"),
    ] {
        let (status, body) =
            call_with_length(db.router(), path, &f.admin, Some(key), oversized.clone()).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{path}: {body}");
        assert_eq!(body["code"], "PAYLOAD_TOO_LARGE");
    }
    let order = pending(
        &db,
        &f,
        "body-route-return-source",
        checkout_input(&f, "cash"),
    )
    .await;
    let order_id = order["id"].as_str().unwrap();
    let (status, body) = call_with_length(
        db.router(),
        &format!("/api/v1/pos/orders/{order_id}/returns"),
        &f.admin,
        Some("body-route-refund"),
        oversized.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{body}");
    let (status, completed) = call_with_length(
        db.router(),
        &format!("/api/v1/pos/orders/{order_id}/checkout"),
        &f.admin,
        Some("body-route-return-source"),
        oversized.clone(),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "無 body extractor 的 complete 不應被 413 預檢誤擋：{completed}"
    );
    let second = pending(
        &db,
        &f,
        "body-route-cancel-source",
        checkout_input(&f, "cash"),
    )
    .await;
    let second_id = second["id"].as_str().unwrap();
    let (status, cancelled) = call_with_length(
        db.router(),
        &format!("/api/v1/pos/orders/{second_id}/cancel"),
        &f.admin,
        None,
        oversized,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "無 body extractor 的 cancel 不應被 413 預檢誤擋：{cancelled}"
    );
    let spec = serde_json::to_value(lt_api::openapi::build_openapi()).unwrap();
    for path in [
        "/api/v1/pos/orders/{id}/checkout",
        "/api/v1/pos/orders/{id}/cancel",
    ] {
        assert!(
            spec["paths"][path]["post"]["responses"]["413"].is_null(),
            "{path} 不應宣告 413"
        );
    }
    db.teardown().await;
}

#[tokio::test]
async fn m06a_pos_d1_order_date_filters_match_db_boundaries_and_reject_bad_ranges() {
    // Given 四張已完成單，涵蓋 from 正界、to 正界、同日及跨日界外。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, f.product_id, "20", "10").await;
    let occurred = [
        "2026-01-01T00:00:00Z",
        "2026-01-02T00:00:00Z",
        "2026-01-02T23:59:59.999Z",
        "2026-01-03T00:00:00Z",
    ];
    let mut connection = db.pool.acquire().await.unwrap();
    sqlx::query("set role lt_pos_definer")
        .execute(&mut *connection)
        .await
        .unwrap();
    for (index, timestamp) in occurred.into_iter().enumerate() {
        let order = pending(
            &db,
            &f,
            &format!("pos-d1-date-{index}"),
            checkout_input(&f, "cash"),
        )
        .await;
        sqlx::query("update sales_orders set occurred_at=$1::timestamptz where id=$2")
            .bind(timestamp)
            .bind(Uuid::parse_str(order["id"].as_str().unwrap()).unwrap())
            .execute(&mut *connection)
            .await
            .unwrap();
    }
    sqlx::query("reset role")
        .execute(&mut *connection)
        .await
        .unwrap();
    drop(connection);

    // When 分别唔帶、只帶 from、只帶 to、同日及跨日範圍；Then API IDs 必須等於 DB 實況。
    for (label, from, to) in [
        ("none", None, None),
        ("from-only", Some("2026-01-02T00:00:00Z"), None),
        ("to-only", None, Some("2026-01-02T23:59:59.999Z")),
        (
            "same-day",
            Some("2026-01-02T00:00:00Z"),
            Some("2026-01-02T23:59:59.999Z"),
        ),
        (
            "cross-day",
            Some("2026-01-01T00:00:00Z"),
            Some("2026-01-02T23:59:59.999Z"),
        ),
    ] {
        let mut expected: Vec<String> = sqlx::query_scalar(
            "select id::text from sales_orders o where o.organization_id=$1 and o.store_id=$2 \
             and ($3::timestamptz is null or o.occurred_at >= $3::timestamptz) \
             and ($4::timestamptz is null or o.occurred_at <= $4::timestamptz) order by id::text",
        )
        .bind(f.organization_id)
        .bind(f.store_id)
        .bind(from)
        .bind(to)
        .fetch_all(&db.pool)
        .await
        .unwrap();
        expected.sort();
        let mut path = format!("/api/v1/pos/orders?store_id={}&per_page=100", f.store_id);
        if let Some(from) = from {
            path.push_str(&format!("&occurred_from={from}"));
        }
        if let Some(to) = to {
            path.push_str(&format!("&occurred_to={to}"));
        }
        let (status, body) = call(db.router(), "GET", &path, Some(&f.admin), None, None).await;
        assert_eq!(status, StatusCode::OK, "{label}: {body}");
        let mut actual: Vec<String> = body["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["id"].as_str().unwrap().to_string())
            .collect();
        actual.sort();
        assert_eq!(actual, expected, "{label} 必須同 DB 一致：{body}");
        assert_eq!(body["total"].as_i64().unwrap(), expected.len() as i64);
        eprintln!(
            "POS_D1_RANGE label={label} from={from:?} to={to:?} api_total={} db_total={} ids={actual:?}",
            body["total"].as_i64().unwrap(),
            expected.len()
        );
    }

    for query in [
        "occurred_from=2026-01-03T00:00:00Z&occurred_to=2026-01-02T23:59:59.999Z",
        "occurred_from=2026-02-30",
        "occurred_to=not-a-date",
    ] {
        let (status, body) = call(
            db.router(),
            "GET",
            &format!("/api/v1/pos/orders?{query}"),
            Some(&f.admin),
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{query}: {body}");
        assert_eq!(body["code"], "VALIDATION_ERROR", "{query}: {body}");
        assert!(body["request_id"].is_string(), "{query}: {body}");
        assert!(body["items"].is_null() && body["total"].is_null());
        eprintln!("POS_D1_BAD_QUERY query={query} status=422 envelope={body}");
    }
    db.teardown().await;
}

#[tokio::test]
async fn m06a_pos_tz_hong_kong_local_day_differs_from_utc_and_matches_db() {
    // Given HKT 2026-12-29 的正界、01:00、23:00、23:59:59.999，以及前後日對照單。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, f.product_id, "20", "10").await;
    let occurred = [
        ("hk-previous", "2026-12-28T15:59:59.999Z"),
        ("hk-0000", "2026-12-28T16:00:00Z"),
        ("hk-0100", "2026-12-28T17:00:00Z"),
        ("hk-2300", "2026-12-29T15:00:00Z"),
        ("hk-2359", "2026-12-29T15:59:59.999Z"),
        ("hk-next", "2026-12-29T16:00:00Z"),
    ];
    let mut connection = db.pool.acquire().await.unwrap();
    sqlx::query("set role lt_pos_definer")
        .execute(&mut *connection)
        .await
        .unwrap();
    let mut ids = std::collections::BTreeMap::new();
    for (key, timestamp) in occurred {
        let order = pending(
            &db,
            &f,
            &format!("pos-tz-{key}"),
            checkout_input(&f, "cash"),
        )
        .await;
        let id = order["id"].as_str().unwrap().to_string();
        sqlx::query("update sales_orders set occurred_at=$1::timestamptz where id=$2")
            .bind(timestamp)
            .bind(Uuid::parse_str(&id).unwrap())
            .execute(&mut *connection)
            .await
            .unwrap();
        ids.insert(key, id);
    }
    sqlx::query("reset role")
        .execute(&mut *connection)
        .await
        .unwrap();
    drop(connection);

    for (label, from, to, expected_keys) in [
        (
            "hkt-2026-12-29",
            "2026-12-28T16:00:00Z",
            "2026-12-29T15:59:59.999Z",
            vec!["hk-0000", "hk-0100", "hk-2300", "hk-2359"],
        ),
        (
            "hkt-previous-day",
            "2026-12-27T16:00:00Z",
            "2026-12-28T15:59:59.999Z",
            vec!["hk-previous"],
        ),
        (
            "utc-2026-12-29",
            "2026-12-29T00:00:00Z",
            "2026-12-29T23:59:59.999Z",
            vec!["hk-2300", "hk-2359", "hk-next"],
        ),
    ] {
        // When 用精確 UTC instants 查詢；Then 以另一條 SQL 對照 DB 實況及指定本地日成員。
        let mut db_ids: Vec<String> = sqlx::query_scalar(
            "select id::text from sales_orders where organization_id=$1 and store_id=$2 \
             and occurred_at >= $3::timestamptz and occurred_at <= $4::timestamptz order by id::text",
        )
        .bind(f.organization_id)
        .bind(f.store_id)
        .bind(from)
        .bind(to)
        .fetch_all(&db.pool)
        .await
        .unwrap();
        db_ids.sort();
        let path = format!(
            "/api/v1/pos/orders?store_id={}&per_page=100&occurred_from={from}&occurred_to={to}",
            f.store_id
        );
        let (status, body) = call(db.router(), "GET", &path, Some(&f.admin), None, None).await;
        assert_eq!(status, StatusCode::OK, "{label}: {body}");
        let mut api_ids: Vec<String> = body["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["id"].as_str().unwrap().to_string())
            .collect();
        api_ids.sort();
        let mut expected_ids: Vec<String> =
            expected_keys.iter().map(|key| ids[*key].clone()).collect();
        expected_ids.sort();
        assert_eq!(api_ids, db_ids, "{label}: API 必須同 DB 一致");
        assert_eq!(api_ids, expected_ids, "{label}: 本地日／UTC 日成員錯誤");
        eprintln!(
            "POS_TZ_RANGE label={label} from={from} to={to} keys={expected_keys:?} api_total={} db_total={} ids={api_ids:?}",
            body["total"].as_i64().unwrap(),
            db_ids.len()
        );
    }
    db.teardown().await;
}

#[tokio::test]
async fn m06a_pos_tz_day_close_totals_equal_order_details_for_same_hkt_window() {
    // Given 四張 HKT 當日單及前後日對照；01:00 單有 20 折扣並全退，令淨額必須真對帳。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, f.product_id, "20", "10").await;
    let cases = [
        ("hk-previous", "50.00", "2026-12-28T15:59:59.999Z", false),
        ("hk-0000", "100.00", "2026-12-28T16:00:00Z", false),
        ("hk-0100", "200.00", "2026-12-28T17:00:00Z", true),
        ("hk-2300", "300.00", "2026-12-29T15:00:00Z", false),
        ("hk-2359", "400.00", "2026-12-29T15:59:59.999Z", false),
        ("hk-next", "500.00", "2026-12-29T16:00:00Z", false),
    ];
    let mut ids = BTreeMap::new();
    let mut orders = BTreeMap::new();
    for (key, price, _, discounted) in cases {
        let mut input = checkout_input(&f, "cash");
        input["lines"][0]["quantity"] = json!("1");
        input["lines"][0]["unit_price"] = json!(price);
        if discounted {
            input["discount"] = json!({"kind":"fixed","value":"20.00"});
        }
        let order = pending(&db, &f, &format!("tz-close-{key}"), input).await;
        ids.insert(key, order["id"].as_str().unwrap().to_string());
        orders.insert(key, order);
    }
    let mut connection = db.pool.acquire().await.unwrap();
    sqlx::query("set role lt_pos_definer")
        .execute(&mut *connection)
        .await
        .unwrap();
    for (key, _, timestamp, _) in cases {
        sqlx::query("update sales_orders set occurred_at=$1::timestamptz where id=$2")
            .bind(timestamp)
            .bind(Uuid::parse_str(&ids[key]).unwrap())
            .execute(&mut *connection)
            .await
            .unwrap();
    }
    sqlx::query("reset role")
        .execute(&mut *connection)
        .await
        .unwrap();
    drop(connection);
    for (key, _, _, _) in cases {
        let (status, completed) = call(
            db.router(),
            "POST",
            &format!("/api/v1/pos/orders/{}/checkout", ids[key]),
            Some(&f.admin),
            Some(&format!("tz-close-{key}")),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{key}: {completed}");
        orders.insert(key, completed);
    }

    let (status, returned) = refund(
        db.router(),
        &f.admin,
        &orders["hk-0100"],
        0,
        "1",
        "tz-close-hk-0100-return",
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{returned}");
    assert_eq!(returned["refund_amount"], "180.0000");
    let mut connection = db.pool.acquire().await.unwrap();
    // 測試只調整歷史發生時間；由 schema owner 暫停 immutable guard 後立即恢復，業務金額不變。
    sqlx::query("alter table sales_returns disable trigger sales_returns_update_guard")
        .execute(&mut *connection)
        .await
        .unwrap();
    sqlx::query(
        "update sales_returns set occurred_at='2026-12-28T17:00:00Z'::timestamptz where id=$1",
    )
    .bind(Uuid::parse_str(returned["id"].as_str().unwrap()).unwrap())
    .execute(&mut *connection)
    .await
    .unwrap();
    sqlx::query("alter table sales_returns enable trigger sales_returns_update_guard")
        .execute(&mut *connection)
        .await
        .unwrap();
    drop(connection);

    for (label, from, to, expected_keys, gross, discount, refund_total, net, returns) in [
        (
            "hkt-2026-12-29",
            "2026-12-28T16:00:00Z",
            "2026-12-29T15:59:59.999Z",
            vec!["hk-0000", "hk-0100", "hk-2300", "hk-2359"],
            "1000.0000",
            "20.0000",
            "180.0000",
            "800.0000",
            1,
        ),
        (
            "hkt-previous-day",
            "2026-12-27T16:00:00Z",
            "2026-12-28T15:59:59.999Z",
            vec!["hk-previous"],
            "50.0000",
            "0.0000",
            "0.0000",
            "50.0000",
            0,
        ),
        (
            "utc-2026-12-29",
            "2026-12-29T00:00:00Z",
            "2026-12-29T23:59:59.999Z",
            vec!["hk-2300", "hk-2359", "hk-next"],
            "1200.0000",
            "0.0000",
            "0.0000",
            "1200.0000",
            0,
        ),
    ] {
        // When 總數及明細共用完全相同的 from/to；Then 每個金額及筆數都要對帳。
        let window = format!("occurred_from={from}&occurred_to={to}");
        let (status, summary) = call(
            db.router(),
            "GET",
            &format!("/api/v1/pos/day-close?store_id={}&{window}", f.store_id),
            Some(&f.admin),
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{label}: {summary}");
        let (status, details) = call(
            db.router(),
            "GET",
            &format!(
                "/api/v1/pos/orders?store_id={}&per_page=100&{window}",
                f.store_id
            ),
            Some(&f.admin),
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{label}: {details}");
        let items = details["items"].as_array().unwrap();
        let sum = |field: &str| {
            items.iter().fold(Decimal::ZERO, |total, order| {
                total + dec(order[field].as_str().unwrap())
            })
        };
        let detail_gross = sum("subtotal");
        let detail_discount = sum("discount_total");
        let detail_refund = sum("refunded_total");
        assert!(items
            .iter()
            .all(
                |order| dec(order["tax_total"].as_str().unwrap()) == Decimal::ZERO
                    && dec(order["shipping_total"].as_str().unwrap()) == Decimal::ZERO
            ));
        let detail_net = detail_gross - detail_discount - detail_refund;
        assert_eq!(detail_gross, dec(gross), "{label} detail gross");
        assert_eq!(detail_discount, dec(discount), "{label} detail discount");
        assert_eq!(detail_refund, dec(refund_total), "{label} detail refund");
        assert_eq!(detail_net, dec(net), "{label} detail net");
        for (field, detail_value) in [
            ("gross_sales", detail_gross),
            ("discount_total", detail_discount),
            ("refund_total", detail_refund),
            ("net_income", detail_net),
        ] {
            assert_eq!(
                dec(summary[field].as_str().unwrap()),
                detail_value,
                "{label} {field}: 總數必須等於明細合計"
            );
        }
        assert_eq!(summary["sale_count"].as_i64().unwrap(), items.len() as i64);
        assert_eq!(summary["return_count"].as_i64().unwrap(), returns);
        let db_returns: i64 = sqlx::query_scalar(
            "select count(*) from sales_returns r join sales_orders ro on ro.id=r.original_order_id \
             where r.organization_id=$1 and ro.store_id=$2 and r.occurred_at >= $3::timestamptz and r.occurred_at <= $4::timestamptz",
        )
        .bind(f.organization_id)
        .bind(f.store_id)
        .bind(from)
        .bind(to)
        .fetch_one(&db.pool)
        .await
        .unwrap();
        assert_eq!(summary["return_count"].as_i64().unwrap(), db_returns);
        let mut actual_ids: Vec<String> = items
            .iter()
            .map(|order| order["id"].as_str().unwrap().to_string())
            .collect();
        actual_ids.sort();
        let mut expected_ids: Vec<String> =
            expected_keys.iter().map(|key| ids[*key].clone()).collect();
        expected_ids.sort();
        assert_eq!(
            actual_ids, expected_ids,
            "{label}: 前一日／UTC 不得污染明細"
        );
        eprintln!(
            "POS_TZ_DAY_CLOSE label={label} gross={}/{} discount={}/{} refund={}/{} net={}/{} sale_count={}/{} return_count={}/{}",
            summary["gross_sales"].as_str().unwrap(), detail_gross,
            summary["discount_total"].as_str().unwrap(), detail_discount,
            summary["refund_total"].as_str().unwrap(), detail_refund,
            summary["net_income"].as_str().unwrap(), detail_net,
            summary["sale_count"].as_i64().unwrap(), items.len(),
            summary["return_count"].as_i64().unwrap(), db_returns,
        );
        if label == "hkt-2026-12-29" {
            let (receipt_status, _, html) = text(
                db.router(),
                &format!(
                    "/api/v1/pos/day-close/receipt?store_id={}&{window}",
                    f.store_id
                ),
                &f.admin,
            )
            .await;
            assert_eq!(receipt_status, StatusCode::OK, "{html}");
            for amount in [gross, discount, refund_total, net] {
                assert!(html.contains(amount), "receipt 缺 {amount}: {html}");
            }
        }
    }

    // 舊 date 係 deprecated UTC 會計日兼容；沒有新參數仍可用。
    let legacy_date: chrono::NaiveDate = sqlx::query_scalar(
        "select entry_date from journal_entries where source_type='pos_sale' limit 1",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let (status, legacy) = call(
        db.router(),
        "GET",
        &format!(
            "/api/v1/pos/day-close?date={legacy_date}&store_id={}",
            f.store_id
        ),
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "legacy date: {legacy}");
    assert_eq!(legacy["date"], legacy_date.to_string());
    let (status, reversed) = call(
        db.router(),
        "GET",
        &format!("/api/v1/pos/day-close?store_id={}&occurred_from=2026-12-29T00:00:00Z&occurred_to=2026-12-28T00:00:00Z", f.store_id),
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{reversed}");
    assert!(reversed["gross_sales"].is_null() && reversed["sale_count"].is_null());

    // Scope 唔過時，JSON 及 receipt 都唔准洩漏總數。
    let other_store: Uuid = sqlx::query_scalar(
        "insert into stores(id,organization_id,code,name) values(gen_random_uuid(),$1,'TZS2','TZ 其他店') returning id",
    )
    .bind(f.organization_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let other_warehouse: Uuid = sqlx::query_scalar(
        "insert into warehouses(id,store_id,code,name) values(gen_random_uuid(),$1,'TZW2','TZ 其他倉') returning id",
    )
    .bind(other_store)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let scoped = create_employee(
        &db,
        &f,
        "tzdayscoped",
        json!(["pos:day_close"]),
        other_store,
        other_warehouse,
    )
    .await;
    let denied_path = format!("/api/v1/pos/day-close?store_id={}&occurred_from=2026-12-28T16:00:00Z&occurred_to=2026-12-29T15:59:59.999Z", f.store_id);
    let (status, denied) = call(db.router(), "GET", &denied_path, Some(&scoped), None, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{denied}");
    assert!(denied["gross_sales"].is_null() && denied["sale_count"].is_null());
    assert!(!denied.to_string().contains(&ids["hk-0100"]));
    let (receipt_status, _, denied_html) = text(
        db.router(),
        &denied_path.replace("/day-close?", "/day-close/receipt?"),
        &scoped,
    )
    .await;
    assert_eq!(receipt_status, StatusCode::FORBIDDEN, "{denied_html}");
    assert!(!denied_html.contains("1000.0000") && !denied_html.contains("gross_sales"));
    let (entries_status, denied_entries) = call(
        db.router(),
        "GET",
        &denied_path.replace("/day-close?", "/day-close/entries?"),
        Some(&scoped),
        None,
        None,
    )
    .await;
    assert_eq!(entries_status, StatusCode::FORBIDDEN, "{denied_entries}");
    assert!(denied_entries["items"].is_null() && denied_entries["total"].is_null());
    eprintln!("POS_TZ_DAY_CLOSE_FORBIDDEN json=403 receipt=403 entries=403 zero_totals=true");

    // EXPLAIN (ANALYZE) 真跑新業務時間窗查詢，保留完整計劃作效能證據。
    let explain: Vec<String> = sqlx::query_scalar(
        "explain (analyze, costs off) with scoped_documents as (\
         select o.id,o.journal_entry_id,o.occurred_at,'pos_sale'::text as source_type from sales_orders o \
         where o.organization_id=$1 and o.store_id=$2 and o.journal_entry_id is not null \
         and o.occurred_at >= $3::timestamptz and o.occurred_at <= $4::timestamptz \
         union all \
         select r.id,r.journal_entry_id,r.occurred_at,'pos_return'::text from sales_returns r join sales_orders ro on ro.id=r.original_order_id and ro.store_id=$2 \
         where r.organization_id=$1 and r.journal_entry_id is not null \
         and r.occurred_at >= $3::timestamptz and r.occurred_at <= $4::timestamptz) \
         select d.source_type,a.code,l.side,l.amount from scoped_documents d \
         join journal_entries e on e.id=d.journal_entry_id and e.organization_id=$1 and e.source_type=d.source_type and e.source_id=d.id::text \
         join lateral (select l.account_id,l.side,l.amount from journal_lines l where l.entry_id=e.id) l on true join accounts a on a.id=l.account_id",
    )
    .bind(f.organization_id)
    .bind(f.store_id)
    .bind(Some("2026-12-28T16:00:00Z"))
    .bind(Some("2026-12-29T15:59:59.999Z"))
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert!(!explain.is_empty());
    for line in explain {
        eprintln!("POS_TZ_EXPLAIN {line}");
    }
    db.teardown().await;
}

#[tokio::test]
async fn m06a_pos_day_close_entries_are_self_consistent_across_returns_and_posted_only() {
    // Given 跨日退貨、pending／cancelled、邊界及另一門店；任何窗口都必須三方一致。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, f.product_id, "20", "10").await;
    let other_store: Uuid = sqlx::query_scalar(
        "insert into stores(id,organization_id,code,name) values(gen_random_uuid(),$1,'TZOTHER','TZ 其他店') returning id",
    )
    .bind(f.organization_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let other_warehouse: Uuid = sqlx::query_scalar(
        "insert into warehouses(id,store_id,code,name) values(gen_random_uuid(),$1,'TZOTHERW','TZ 其他倉') returning id",
    )
    .bind(other_store)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let (status, other_receipt) = call(
        db.router(),
        "POST",
        "/api/v1/inventory/receipts",
        Some(&f.admin),
        None,
        Some(json!({"warehouse_id":other_warehouse,"product_id":f.product_id,"quantity":"2","unit_cost":"10"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{other_receipt}");

    let cases = [
        ("previous", "100.00", "2026-12-28T15:00:00Z"),
        ("a-next-refund", "200.00", "2026-12-28T17:00:00Z"),
        ("b", "300.00", "2026-12-29T15:00:00Z"),
        ("boundary-start", "50.00", "2026-12-28T16:00:00Z"),
        ("boundary-end", "400.00", "2026-12-29T15:59:59.999Z"),
        ("pending", "120.00", "2026-12-29T12:00:00Z"),
        ("cancelled", "4.00", "2026-12-29T12:00:00Z"),
        ("other-store", "999.00", "2026-12-29T12:00:00Z"),
    ];
    let mut ids = BTreeMap::new();
    let mut orders = BTreeMap::new();
    for (key, price, _) in cases {
        let mut input = checkout_input(&f, "cash");
        input["lines"][0]["quantity"] = json!("1");
        input["lines"][0]["unit_price"] = json!(price);
        if key == "a-next-refund" {
            input["discount"] = json!({"kind":"fixed","value":"20.00"});
        }
        if key == "other-store" {
            input["store_id"] = json!(other_store);
            input["warehouse_id"] = json!(other_warehouse);
        }
        let order = pending(&db, &f, &format!("tz-invariant-{key}"), input).await;
        ids.insert(key, order["id"].as_str().unwrap().to_string());
        orders.insert(key, order);
    }
    let mut connection = db.pool.acquire().await.unwrap();
    sqlx::query("set role lt_pos_definer")
        .execute(&mut *connection)
        .await
        .unwrap();
    for (key, _, timestamp) in cases {
        sqlx::query("update sales_orders set occurred_at=$1::timestamptz where id=$2")
            .bind(timestamp)
            .bind(Uuid::parse_str(&ids[key]).unwrap())
            .execute(&mut *connection)
            .await
            .unwrap();
    }
    sqlx::query("reset role")
        .execute(&mut *connection)
        .await
        .unwrap();
    drop(connection);
    for key in [
        "previous",
        "a-next-refund",
        "b",
        "boundary-start",
        "boundary-end",
        "other-store",
    ] {
        let (status, completed) = call(
            db.router(),
            "POST",
            &format!("/api/v1/pos/orders/{}/checkout", ids[key]),
            Some(&f.admin),
            Some(&format!("tz-invariant-{key}")),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{key}: {completed}");
        orders.insert(key, completed);
    }
    let (status, cancelled) = call(
        db.router(),
        "POST",
        &format!("/api/v1/pos/orders/{}/cancel", ids["cancelled"]),
        Some(&f.admin),
        Some("tz-invariant-cancelled"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{cancelled}");

    let mut return_ids = BTreeMap::new();
    for (key, timestamp) in [
        ("a-next-refund", "2026-12-29T18:00:00Z"),
        ("previous", "2026-12-28T18:00:00Z"),
    ] {
        let (status, returned) = refund(
            db.router(),
            &f.admin,
            &orders[key],
            0,
            "1",
            &format!("tz-invariant-return-{key}"),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{key}: {returned}");
        return_ids.insert(timestamp, returned["id"].as_str().unwrap().to_string());
    }
    let mut connection = db.pool.acquire().await.unwrap();
    sqlx::query("alter table sales_returns disable trigger sales_returns_update_guard")
        .execute(&mut *connection)
        .await
        .unwrap();
    for (timestamp, id) in return_ids {
        sqlx::query("update sales_returns set occurred_at=$1::timestamptz where id=$2")
            .bind(timestamp)
            .bind(Uuid::parse_str(&id).unwrap())
            .execute(&mut *connection)
            .await
            .unwrap();
    }
    sqlx::query("alter table sales_returns enable trigger sales_returns_update_guard")
        .execute(&mut *connection)
        .await
        .unwrap();
    drop(connection);

    for (label, from, to, gross, discount, refund_total, net, sales, returns, entry_total) in [
        (
            "previous-day",
            "2026-12-27T16:00:00Z",
            "2026-12-28T15:59:59.999Z",
            "100.0000",
            "0.0000",
            "0.0000",
            "100.0000",
            1,
            0,
            1,
        ),
        (
            "current-day",
            "2026-12-28T16:00:00Z",
            "2026-12-29T15:59:59.999Z",
            "950.0000",
            "20.0000",
            "100.0000",
            "830.0000",
            4,
            1,
            5,
        ),
        (
            "next-day",
            "2026-12-29T16:00:00Z",
            "2026-12-30T15:59:59.999Z",
            "0.0000",
            "0.0000",
            "180.0000",
            "-180.0000",
            0,
            1,
            1,
        ),
    ] {
        // When 以同一窗口查總數及新型別化明細；Then summary == entries == 獨立 SQL。
        let window = format!("occurred_from={from}&occurred_to={to}");
        let (status, summary) = call(
            db.router(),
            "GET",
            &format!("/api/v1/pos/day-close?store_id={}&{window}", f.store_id),
            Some(&f.admin),
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{label}: {summary}");
        let (status, details) = call(
            db.router(),
            "GET",
            &format!(
                "/api/v1/pos/day-close/entries?store_id={}&per_page=100&{window}",
                f.store_id
            ),
            Some(&f.admin),
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{label}: {details}");
        assert_eq!(details["total"].as_i64().unwrap(), entry_total);
        let items = details["items"].as_array().unwrap();
        assert_eq!(items.len(), entry_total as usize);
        let sum = |field: &str| {
            items.iter().fold(Decimal::ZERO, |total, entry| {
                total + dec(entry[field].as_str().unwrap())
            })
        };
        let detail_gross = sum("gross_sales");
        let detail_discount = sum("discount_total");
        let detail_refund = sum("refund_total");
        let detail_net = sum("net_income");
        let detail_sales: i64 = items
            .iter()
            .map(|entry| entry["sale_count"].as_i64().unwrap())
            .sum();
        let detail_returns: i64 = items
            .iter()
            .map(|entry| entry["return_count"].as_i64().unwrap())
            .sum();
        let (sql_gross, sql_discount, sql_sales): (Decimal, Decimal, i64) = sqlx::query_as(
            "select coalesce(sum(o.subtotal),0),coalesce(sum(o.discount_total),0),count(*) from sales_orders o \
             where o.organization_id=$1 and o.store_id=$2 and o.journal_entry_id is not null \
             and o.occurred_at >= $3::timestamptz and o.occurred_at <= $4::timestamptz",
        )
        .bind(f.organization_id)
        .bind(f.store_id)
        .bind(from)
        .bind(to)
        .fetch_one(&db.pool)
        .await
        .unwrap();
        let (sql_refund, sql_return_net, sql_returns): (Decimal, Decimal, i64) = sqlx::query_as(
            "select coalesce(sum(r.refund_amount),0),\
             coalesce(sum((select sum(rl.gross_refund_amount-rl.discount_reversal_amount) from sales_return_lines rl where rl.return_id=r.id)),0),count(*) \
             from sales_returns r join sales_orders ro on ro.id=r.original_order_id \
             where r.organization_id=$1 and ro.store_id=$2 and r.journal_entry_id is not null \
             and r.occurred_at >= $3::timestamptz and r.occurred_at <= $4::timestamptz",
        )
        .bind(f.organization_id)
        .bind(f.store_id)
        .bind(from)
        .bind(to)
        .fetch_one(&db.pool)
        .await
        .unwrap();
        let sql_net = sql_gross - sql_discount - sql_return_net;
        assert_eq!(sql_gross, dec(gross));
        assert_eq!(sql_discount, dec(discount));
        assert_eq!(sql_refund, dec(refund_total));
        assert_eq!(sql_net, dec(net));
        assert_eq!(sql_sales, sales);
        assert_eq!(sql_returns, returns);
        for (field, detail_value, sql_value) in [
            ("gross_sales", detail_gross, sql_gross),
            ("discount_total", detail_discount, sql_discount),
            ("refund_total", detail_refund, sql_refund),
            ("net_income", detail_net, sql_net),
        ] {
            assert_eq!(
                dec(summary[field].as_str().unwrap()),
                detail_value,
                "{label} summary != entries {field}"
            );
            assert_eq!(detail_value, sql_value, "{label} entries != SQL {field}");
        }
        assert_eq!(summary["sale_count"].as_i64().unwrap(), detail_sales);
        assert_eq!(detail_sales, sql_sales);
        assert_eq!(summary["return_count"].as_i64().unwrap(), detail_returns);
        assert_eq!(detail_returns, sql_returns);
        assert!(items.iter().all(|entry| {
            (entry["kind"] == "sale"
                && entry["direction"] == "income"
                && dec(entry["refund_total"].as_str().unwrap()) == Decimal::ZERO)
                || (entry["kind"] == "return"
                    && entry["direction"] == "refund"
                    && dec(entry["gross_sales"].as_str().unwrap()) == Decimal::ZERO)
        }));
        assert!(!items
            .iter()
            .any(|entry| entry["id"] == json!(ids["pending"])
                || entry["id"] == json!(ids["cancelled"])
                || entry["id"] == json!(ids["other-store"])));
        eprintln!(
            "POS_TZ_INVARIANT label={label} gross={}/{}/{} discount={}/{}/{} refund={}/{}/{} net={}/{}/{} sale={}/{}/{} return={}/{}/{} (summary/details/sql)",
            summary["gross_sales"].as_str().unwrap(), detail_gross, sql_gross,
            summary["discount_total"].as_str().unwrap(), detail_discount, sql_discount,
            summary["refund_total"].as_str().unwrap(), detail_refund, sql_refund,
            summary["net_income"].as_str().unwrap(), detail_net, sql_net,
            summary["sale_count"].as_i64().unwrap(), detail_sales, sql_sales,
            summary["return_count"].as_i64().unwrap(), detail_returns, sql_returns,
        );
    }

    // 正向政策變體：同一批 DB 改用原單日，總數及明細整條鏈仍要一致。
    for (label, from, to, gross, discount, refund_total, net, sales, returns) in [
        (
            "original-previous",
            "2026-12-27T16:00:00Z",
            "2026-12-28T15:59:59.999Z",
            "100.0000",
            "0.0000",
            "100.0000",
            "0.0000",
            1,
            1,
        ),
        (
            "original-current",
            "2026-12-28T16:00:00Z",
            "2026-12-29T15:59:59.999Z",
            "950.0000",
            "20.0000",
            "180.0000",
            "750.0000",
            4,
            1,
        ),
        (
            "original-next",
            "2026-12-29T16:00:00Z",
            "2026-12-30T15:59:59.999Z",
            "0.0000",
            "0.0000",
            "0.0000",
            "0.0000",
            0,
            0,
        ),
    ] {
        let summary = lt_pos::repository::day_close_with_refund_attribution(
            &db.pool,
            f.organization_id,
            &lt_pos::models::DayCloseQuery {
                date: None,
                store_id: f.store_id,
                occurred_from: Some(
                    chrono::DateTime::parse_from_rfc3339(from)
                        .unwrap()
                        .with_timezone(&chrono::Utc),
                ),
                occurred_to: Some(
                    chrono::DateTime::parse_from_rfc3339(to)
                        .unwrap()
                        .with_timezone(&chrono::Utc),
                ),
            },
            lt_pos::repository::RefundAttribution::OriginalOrderDate,
        )
        .await
        .unwrap();
        let details = lt_pos::repository::list_day_close_entries_with_refund_attribution(
            &db.pool,
            f.organization_id,
            &lt_pos::models::DayCloseEntryQuery {
                store_id: f.store_id,
                occurred_from: Some(
                    chrono::DateTime::parse_from_rfc3339(from)
                        .unwrap()
                        .with_timezone(&chrono::Utc),
                ),
                occurred_to: Some(
                    chrono::DateTime::parse_from_rfc3339(to)
                        .unwrap()
                        .with_timezone(&chrono::Utc),
                ),
                page: Some(1),
                per_page: Some(100),
            },
            lt_pos::repository::RefundAttribution::OriginalOrderDate,
        )
        .await
        .unwrap();
        let sum = |field: &str| {
            details.items.iter().fold(Decimal::ZERO, |total, entry| {
                total
                    + match field {
                        "gross_sales" => entry.gross_sales,
                        "discount_total" => entry.discount_total,
                        "refund_total" => entry.refund_total,
                        _ => entry.net_income,
                    }
            })
        };
        for (field, detail_value, expected) in [
            ("gross_sales", sum("gross_sales"), dec(gross)),
            ("discount_total", sum("discount_total"), dec(discount)),
            ("refund_total", sum("refund_total"), dec(refund_total)),
            ("net_income", sum("net_income"), dec(net)),
        ] {
            let summary_value = match field {
                "gross_sales" => summary.gross_sales,
                "discount_total" => summary.discount_total,
                "refund_total" => summary.refund_total,
                _ => summary.net_income,
            };
            assert_eq!(
                summary_value, detail_value,
                "{label} summary != entries {field}"
            );
            assert_eq!(detail_value, expected, "{label} policy value {field}");
        }
        let detail_sales: i64 = details.items.iter().map(|entry| entry.sale_count).sum();
        let detail_returns: i64 = details.items.iter().map(|entry| entry.return_count).sum();
        assert_eq!(summary.sale_count, detail_sales);
        assert_eq!(summary.return_count, detail_returns);
        assert_eq!(detail_sales, sales);
        assert_eq!(detail_returns, returns);
        eprintln!(
            "POS_TZ_POLICY_VARIANT label={label} gross={}/{} discount={}/{} refund={}/{} net={}/{} sale={}/{} return={}/{} (summary/details; original-order-day)",
            summary.gross_sales, sum("gross_sales"),
            summary.discount_total, sum("discount_total"),
            summary.refund_total, sum("refund_total"),
            summary.net_income, sum("net_income"),
            summary.sale_count, detail_sales,
            summary.return_count, detail_returns,
        );
    }

    // 政策只准有一個來源，唔准再散落喺各 SQL。
    let repository_source = include_str!("../../lt-pos/src/repository.rs");
    assert_eq!(
        repository_source.matches("r.occurred_at").count(),
        1,
        "退款歸屬時間表達式散落；只准喺單一政策定義出現一次"
    );

    // DayCloseEntry 必須由正式 response $ref 引用，唔准只剩孤兒 component。
    let spec = serde_json::to_value(lt_api::openapi::build_openapi()).unwrap();
    assert_eq!(
        spec["paths"]["/api/v1/pos/day-close/entries"]["get"]["responses"]["200"]["content"]
            ["application/json"]["schema"]["$ref"],
        "#/components/schemas/DayCloseEntryPage"
    );
    assert_eq!(
        spec["components"]["schemas"]["DayCloseEntryPage"]["properties"]["items"]["items"]["$ref"],
        "#/components/schemas/DayCloseEntry"
    );

    // 歷史清單預設仍見 pending／cancelled；只有明示 posted_only=true 才收窄。
    let history_path = format!("/api/v1/pos/orders?store_id={}&per_page=100&occurred_from=2026-12-28T16:00:00Z&occurred_to=2026-12-29T15:59:59.999Z", f.store_id);
    let (status, history) = call(
        db.router(),
        "GET",
        &history_path,
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{history}");
    assert_eq!(history["total"].as_i64().unwrap(), 6);
    assert!(history["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|order| order["id"] == json!(ids["pending"])));
    assert!(history["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|order| order["id"] == json!(ids["cancelled"])));
    let (status, posted) = call(
        db.router(),
        "GET",
        &format!("{history_path}&posted_only=true"),
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{posted}");
    assert_eq!(posted["total"].as_i64().unwrap(), 4);
    assert!(posted["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|order| order["journal_entry_id"].is_string()));
    eprintln!("POS_TZ_POSTED_ONLY history_total=6 posted_only_total=4 pending_cancelled_visible_in_history=true");

    // 即使 version=7 已記錄，手動 drop 索引後重跑 migrate 都必須補建。
    sqlx::query("drop index journal_lines_entry, sales_returns_day_close")
        .execute(&db.pool)
        .await
        .unwrap();
    let remaining: i64 = sqlx::query_scalar(
        "select count(*) from pg_indexes where schemaname=current_schema() and indexname in ('journal_lines_entry','sales_returns_day_close')",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(remaining, 0);
    lt_accounting::migrate(&db.pool).await.unwrap();
    lt_pos::migrate(&db.pool).await.unwrap();
    let rebuilt: i64 = sqlx::query_scalar(
        "select count(*) from pg_indexes where schemaname=current_schema() and indexname in ('journal_lines_entry','sales_returns_day_close')",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(rebuilt, 2);
    eprintln!("POS_TZ_INDEX_REPAIR dropped=2 after_migrate=2 version_gate_bypassed=true");
    db.teardown().await;
}

#[tokio::test]
async fn m06a_pos_d1_date_filter_scope_denial_has_zero_order_leakage() {
    // Given 一張單同只屬另一門店 Scope 嘅 pos:read 使用者。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, f.product_id, "5", "10").await;
    let (status, order) = checkout(
        db.router(),
        &f.admin,
        "pos-d1-scope-source",
        checkout_input(&f, "cash"),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    let other_store: Uuid = sqlx::query_scalar(
        "insert into stores(id,organization_id,code,name) values(gen_random_uuid(),$1,'D1S2','D1 其他店') returning id",
    )
    .bind(f.organization_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let other_warehouse: Uuid = sqlx::query_scalar(
        "insert into warehouses(id,store_id,code,name) values(gen_random_uuid(),$1,'D1W2','D1 其他倉') returning id",
    )
    .bind(other_store)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let scoped = create_employee(
        &db,
        &f,
        "posd1scoped",
        json!(["pos:read"]),
        other_store,
        other_warehouse,
    )
    .await;
    let (status, denied) = call(
        db.router(),
        "GET",
        &format!(
            "/api/v1/pos/orders?store_id={}&occurred_from=2026-01-01T00:00:00Z&occurred_to=2026-12-31T23:59:59.999Z",
            f.store_id
        ),
        Some(&scoped),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{denied}");
    assert_eq!(denied["code"], "AUTH_SCOPE_DENIED");
    let serialized = denied.to_string();
    assert!(!serialized.contains(order["id"].as_str().unwrap()));
    assert!(!serialized.contains(order["order_no"].as_str().unwrap()));
    assert!(denied["items"].is_null() && denied["total"].is_null());

    let no_read = create_employee(
        &db,
        &f,
        "posd1noread",
        json!(["pos:create"]),
        f.store_id,
        f.warehouse_id,
    )
    .await;
    let (status, denied) = call(
        db.router(),
        "GET",
        "/api/v1/pos/orders?occurred_from=2026-01-01T00:00:00Z&occurred_to=2026-12-31T23:59:59.999Z",
        Some(&no_read),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{denied}");
    assert!(denied["items"].is_null() && denied["total"].is_null());
    eprintln!("POS_D1_FORBIDDEN scope=403 permission=403 zero_items_zero_total=true");
    db.teardown().await;
}
