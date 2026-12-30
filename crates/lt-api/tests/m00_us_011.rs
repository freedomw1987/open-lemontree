//! M00-US-011（M09 purchasing）AC／DoD：供應商、原子收貨、退貨、對帳與 DB 護欄。

mod common;

use std::str::FromStr;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use rust_decimal::Decimal;
use serde_json::{json, Value};
use uuid::Uuid;

const PASSWORD: &str = "Str0ng-Passw0rd!2026";
type JournalRow = (String, String, Decimal, Option<String>, Option<Uuid>);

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

#[derive(Clone)]
struct Fixture {
    admin: String,
    actor_id: Uuid,
    organization_id: Uuid,
    store_id: Uuid,
    warehouse_id: Uuid,
    products: [Uuid; 3],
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
    for index in 1..=3 {
        let sku = format!("M09-P{index}");
        let (status, product) = call(
            db.router(),
            "POST",
            "/api/v1/catalog/products",
            Some(&admin),
            None,
            Some(json!({"sku":sku,"barcode":format!("{sku}-BAR"),"name":format!("採購商品 {index}"),"price":"100.00","currency":"HKD","unit":"件","custom_fields":{}})),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "product: {product}");
        products.push(Uuid::parse_str(product["id"].as_str().unwrap()).unwrap());
    }
    let ids: (Uuid, Uuid, Uuid, Uuid) = sqlx::query_as(
        "select o.id,s.id,w.id,u.id from organizations o join stores s on s.organization_id=o.id join warehouses w on w.store_id=s.id join users u on u.organization_id=o.id where u.is_super_admin limit 1",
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
        products: [products[0], products[1], products[2]],
    }
}

async fn supplier(db: &common::TestDb, f: &Fixture, code: &str) -> Value {
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/purchasing/suppliers",
        Some(&f.admin),
        None,
        Some(json!({"code":code,"name":format!("供應商 {code}"),"contact_name":"陳採購","phone":"+852 2345 6789","payment_terms":"NET30"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "supplier: {body}");
    body
}

fn receipt_input(f: &Fixture, supplier_id: Uuid) -> Value {
    json!({
        "supplier_id":supplier_id,
        "warehouse_id":f.warehouse_id,
        "currency":"HKD",
        "paid_method":"payable",
        "lines":[
            {"product_id":f.products[0],"quantity":"2","unit_cost":"10.0001"},
            {"product_id":f.products[1],"quantity":"3","unit_cost":"12.3456"},
            {"product_id":f.products[2],"quantity":"1","unit_cost":"0.3333"}
        ]
    })
}

async fn receive(app: Router, token: &str, key: &str, input: Value) -> (StatusCode, Value) {
    call(
        app,
        "POST",
        "/api/v1/purchasing/purchase-orders",
        Some(token),
        Some(key),
        Some(input),
    )
    .await
}

async fn simple_receipt(
    db: &common::TestDb,
    f: &Fixture,
    supplier_id: Uuid,
    product_id: Uuid,
    quantity: &str,
    unit_cost: &str,
    key: &str,
) -> Value {
    let (status, order) = receive(
        db.router(),
        &f.admin,
        key,
        json!({"supplier_id":supplier_id,"warehouse_id":f.warehouse_id,"currency":"HKD","paid_method":"payable","lines":[{"product_id":product_id,"quantity":quantity,"unit_cost":unit_cost}]}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "receipt: {order}");
    order
}

async fn return_po(
    app: Router,
    token: &str,
    order: &Value,
    quantity: &str,
    key: &str,
) -> (StatusCode, Value) {
    let id = order["id"].as_str().unwrap();
    let line_id = order["lines"][0]["id"].as_str().unwrap();
    call(
        app,
        "POST",
        &format!("/api/v1/purchasing/purchase-orders/{id}/returns"),
        Some(token),
        Some(key),
        Some(json!({"lines":[{"original_line_id":line_id,"quantity":quantity}]})),
    )
    .await
}

#[tokio::test]
async fn m09_ac1_supplier_crud_unique_soft_delete_and_history() {
    // Given 管理員有 purchasing:manage；When 建、改、查、停用及刪除供應商。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let first = supplier(&db, &f, "SUP-001").await;
    let supplier_id = Uuid::parse_str(first["id"].as_str().unwrap()).unwrap();
    let (status, duplicate) = call(
        db.router(),
        "POST",
        "/api/v1/purchasing/suppliers",
        Some(&f.admin),
        None,
        Some(json!({"code":"SUP-001","name":"重複代碼","contact_name":"甲","phone":"1","payment_terms":"COD"})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "duplicate: {duplicate}");
    let (status, updated) = call(
        db.router(),
        "PUT",
        &format!("/api/v1/purchasing/suppliers/{supplier_id}"),
        Some(&f.admin),
        None,
        Some(json!({"name":"供應商一（已更新）","contact_name":"李聯絡","phone":"999","payment_terms":"NET60","is_active":true})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["contact_name"], "李聯絡");
    let (status, page) = call(
        db.router(),
        "GET",
        "/api/v1/purchasing/suppliers?q=SUP-001&status=active&page=1&page_size=1",
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(
        (page["total"].as_i64(), page["page_size"].as_i64()),
        (Some(1), Some(1))
    );
    assert_eq!(page["items"][0]["id"], first["id"]);

    let order = simple_receipt(
        &db,
        &f,
        supplier_id,
        f.products[0],
        "2",
        "10",
        "ac1-receipt",
    )
    .await;
    let (status, protected) = call(
        db.router(),
        "DELETE",
        &format!("/api/v1/purchasing/suppliers/{supplier_id}"),
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "有入貨單只准軟刪除：{protected}"
    );
    let db_delete = sqlx::query("select purchasing_delete_supplier($1,$2)")
        .bind(f.organization_id)
        .bind(supplier_id)
        .execute(&db.pool)
        .await
        .unwrap_err();
    assert!(
        db_delete.to_string().contains("can only be soft deleted"),
        "DB 層物理刪除必須被擋：{db_delete}"
    );
    eprintln!("M09_SUPPLIER_DB_DELETE ERROR: {db_delete}");
    let (status, disabled) = call(
        db.router(),
        "PUT",
        &format!("/api/v1/purchasing/suppliers/{supplier_id}"),
        Some(&f.admin),
        None,
        Some(json!({"name":"供應商一（已更新）","contact_name":"李聯絡","phone":"999","payment_terms":"NET60","is_active":false})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{disabled}");
    assert_eq!(disabled["is_active"], false);
    let (status, inactive_receipt) =
        simple_receipt_result(&db, &f, supplier_id, "inactive-po").await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{inactive_receipt}"
    );
    let order_id = order["id"].as_str().unwrap();
    let (status, history) = call(
        db.router(),
        "GET",
        &format!("/api/v1/purchasing/purchase-orders/{order_id}"),
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "停用後歷史單仍可查：{history}");
    assert_eq!(history["supplier_id"], first["id"]);
    let ap: i64 = sqlx::query_scalar("select count(*) from journal_lines l join journal_entries e on e.id=l.entry_id join accounts a on a.id=l.account_id where a.code='2001' and l.party_type='supplier' and l.party_id=$1")
        .bind(supplier_id).fetch_one(&db.pool).await.unwrap();
    assert_eq!(ap, 1, "AP sub-ledger 必須保留原供應商");

    let disposable = supplier(&db, &f, "SUP-DELETE").await;
    let (status, deleted) = call(
        db.router(),
        "DELETE",
        &format!(
            "/api/v1/purchasing/suppliers/{}",
            disposable["id"].as_str().unwrap()
        ),
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{deleted}");
    db.teardown().await;
}

async fn simple_receipt_result(
    db: &common::TestDb,
    f: &Fixture,
    supplier_id: Uuid,
    key: &str,
) -> (StatusCode, Value) {
    receive(
        db.router(),
        &f.admin,
        key,
        json!({"supplier_id":supplier_id,"warehouse_id":f.warehouse_id,"currency":"HKD","paid_method":"payable","lines":[{"product_id":f.products[0],"quantity":"1","unit_cost":"10"}]}),
    )
    .await
}

#[tokio::test]
async fn m09_ac2_multi_item_receipt_fifo_journal_party_outbox_and_idempotency() {
    // Given 啟用供應商、倉庫及三項商品；When 一張多商品入貨單確認收貨。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let supplier = supplier(&db, &f, "SUP-AC2").await;
    let supplier_id = Uuid::parse_str(supplier["id"].as_str().unwrap()).unwrap();
    let input = receipt_input(&f, supplier_id);
    let (status, order) = receive(db.router(), &f.admin, "ac2-multi", input.clone()).await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    assert_eq!(order["status"], "received");
    assert_eq!(order["total_cost"], "57.3703");
    assert_eq!(order["lines"].as_array().unwrap().len(), 3);
    assert_eq!(order["ledger_ids"].as_array().unwrap().len(), 3);
    let order_id = Uuid::parse_str(order["id"].as_str().unwrap()).unwrap();
    let db_total: Decimal =
        sqlx::query_scalar("select total_cost from purchase_orders where id=$1")
            .bind(order_id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(
        db_total.to_string(),
        order["total_cost"].as_str().unwrap(),
        "API 金額字串必須與 DB NUMERIC 精確相等"
    );
    let expected = [
        ("2", "10.0001", "20.0002"),
        ("3", "12.3456", "37.0368"),
        ("1", "0.3333", "0.3333"),
    ];
    for (index, product_id) in f.products.iter().enumerate() {
        let (quantity, unit_cost, remaining_value): (Decimal, Decimal, Decimal) = sqlx::query_as("select f.remaining_qty,f.unit_cost,f.remaining_value from fifo_cost_layers f join stock_ledger l on l.id=f.source_ledger_id where l.reference_type='purchase_receipt' and l.reference_id=$1 and f.product_id=$2")
            .bind(order_id).bind(product_id).fetch_one(&db.pool).await.unwrap();
        assert_eq!(
            (quantity, unit_cost, remaining_value),
            (
                dec(expected[index].0),
                dec(expected[index].1),
                dec(expected[index].2)
            )
        );
        let (ledger_qty, ledger_cost): (Decimal, Decimal) = sqlx::query_as("select quantity,total_cost from stock_ledger where reference_type='purchase_receipt' and reference_id=$1 and product_id=$2")
            .bind(order_id).bind(product_id).fetch_one(&db.pool).await.unwrap();
        assert_eq!(
            (ledger_qty, ledger_cost),
            (dec(expected[index].0), dec(expected[index].2))
        );
    }
    let journal: Vec<JournalRow> = sqlx::query_as("select a.code,l.side,l.amount,l.party_type,l.party_id from journal_lines l join accounts a on a.id=l.account_id where l.entry_id=$1 order by l.line_no")
        .bind(Uuid::parse_str(order["journal_entry_id"].as_str().unwrap()).unwrap()).fetch_all(&db.pool).await.unwrap();
    assert_eq!(journal.len(), 2);
    assert_eq!(
        (journal[0].0.as_str(), journal[0].1.as_str(), journal[0].2),
        ("1201", "debit", dec("57.3703"))
    );
    assert_eq!(
        (
            journal[1].0.as_str(),
            journal[1].1.as_str(),
            journal[1].2,
            journal[1].3.as_deref(),
            journal[1].4
        ),
        (
            "2001",
            "credit",
            dec("57.3703"),
            Some("supplier"),
            Some(supplier_id)
        )
    );
    let event: (String, String, String, Uuid, Uuid) = sqlx::query_as("select event_type,schema_version,payload->>'purchase_order_id',actor_id,store_id from outbox_events where event_type='purchase.received'")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(
        (event.0.as_str(), event.1.as_str(), event.2),
        ("purchase.received", "1.0", order_id.to_string())
    );
    assert_eq!((event.3, event.4), (f.actor_id, f.store_id));

    let (status, replay) = receive(db.router(), &f.admin, "ac2-multi", input.clone()).await;
    assert_eq!(status, StatusCode::CREATED, "{replay}");
    assert_eq!(replay["id"], order["id"]);
    let mut changed = input;
    changed["lines"][0]["quantity"] = json!("9");
    let (status, conflict) = receive(db.router(), &f.admin, "ac2-multi", changed).await;
    assert_eq!(status, StatusCode::CONFLICT, "{conflict}");
    let counts: (i64, i64) = sqlx::query_as("select count(*),(select count(*) from stock_ledger where movement_type='purchase_receipt') from purchase_orders")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(counts, (1, 3));

    // 銀行付款必須 Credit 1002，而不是供應商 AP。
    let (status, bank) = receive(db.router(), &f.admin, "ac2-bank", json!({"supplier_id":supplier_id,"warehouse_id":f.warehouse_id,"currency":"HKD","paid_method":"bank","lines":[{"product_id":f.products[0],"quantity":"1","unit_cost":"2.5"}]})).await;
    assert_eq!(status, StatusCode::CREATED, "{bank}");
    let credit: (String, Decimal, Option<Uuid>) = sqlx::query_as("select a.code,l.amount,l.party_id from journal_lines l join accounts a on a.id=l.account_id join journal_entries e on e.id=l.entry_id where e.source_type='purchase_receipt' and e.source_id=$1 and l.side='credit'")
        .bind(bank["id"].as_str().unwrap()).fetch_one(&db.pool).await.unwrap();
    assert_eq!(
        (credit.0.as_str(), credit.1, credit.2),
        ("1002", dec("2.5000"), None)
    );
    db.teardown().await;
}

#[tokio::test]
async fn m09_ac2_atomic_rollback_input_guards_and_concurrent_replay() {
    // Given 一個不存在的商品令 M04 中途失敗；Then PO／雙帳本／事件全部零殘留。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let supplier = supplier(&db, &f, "SUP-ROLLBACK").await;
    let supplier_id = Uuid::parse_str(supplier["id"].as_str().unwrap()).unwrap();
    let mut invalid = receipt_input(&f, supplier_id);
    invalid["lines"][1]["product_id"] = json!(Uuid::new_v4());
    let (status, failure) = receive(db.router(), &f.admin, "ac2-rollback", invalid).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{failure}");
    let residue: (i64, i64, i64, i64, i64, i64, i64, i64) = sqlx::query_as("select (select count(*) from purchase_orders),(select count(*) from purchase_order_lines),(select count(*) from stock_ledger),(select count(*) from fifo_cost_layers),(select count(*) from journal_entries),(select count(*) from journal_lines),(select count(*) from outbox_events where event_type in('purchase.received','purchase.returned')),(select count(*) from warehouse_stock_balances)")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(residue, (0, 0, 0, 0, 0, 0, 0, 0), "中途失敗不可留任何殘骸");
    for (label, quantity, cost) in [
        ("negative", "-1", "10"),
        ("zero-cost", "1", "0"),
        ("huge", "999999999999999999999", "10"),
    ] {
        let mut bad = receipt_input(&f, supplier_id);
        bad["lines"][0]["quantity"] = json!(quantity);
        bad["lines"][0]["unit_cost"] = json!(cost);
        let (status, body) = receive(db.router(), &f.admin, &format!("guard-{label}"), bad).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{label}: {body}");
        assert_eq!(body["code"], "VALIDATION_ERROR");
    }
    let (status, missing_key) = call(
        db.router(),
        "POST",
        "/api/v1/purchasing/purchase-orders",
        Some(&f.admin),
        None,
        Some(receipt_input(&f, supplier_id)),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{missing_key}");
    let mut json_number = receipt_input(&f, supplier_id);
    json_number["lines"][0]["unit_cost"] = json!(10.0001);
    let (status, number) = receive(db.router(), &f.admin, "json-number", json_number).await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "JSON number 必拒：{number}"
    );

    // 30 條獨立連線同 key 重放：只准一單、三條流水。
    let started = Instant::now();
    let mut tasks = Vec::new();
    for _ in 0..30 {
        let app = db.router();
        let token = f.admin.clone();
        let input = receipt_input(&f, supplier_id);
        tasks.push(tokio::spawn(async move {
            receive(app, &token, "ac2-concurrent-replay", input).await
        }));
    }
    let results = futures_collect(tasks).await;
    assert!(
        results
            .iter()
            .all(|(status, _)| *status == StatusCode::CREATED),
        "{results:?}"
    );
    assert!(results
        .iter()
        .all(|(_, body)| body["id"] == results[0].1["id"]));
    let counts: (i64, i64, i64) = sqlx::query_as("select (select count(*) from purchase_orders),(select count(*) from stock_ledger),(select count(*) from outbox_events where event_type='purchase.received')")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(counts, (1, 3, 1));
    eprintln!(
        "M09_REPLAY_CONCURRENT=30 succeeded=30 orders=1 ledger=3 elapsed_ms={} deadlocks=0",
        started.elapsed().as_millis()
    );
    db.teardown().await;
}

async fn futures_collect(
    tasks: Vec<tokio::task::JoinHandle<(StatusCode, Value)>>,
) -> Vec<(StatusCode, Value)> {
    let mut result = Vec::new();
    for task in tasks {
        result.push(task.await.unwrap());
    }
    result
}

#[tokio::test]
async fn m09_ac3_original_po_fifo_return_status_reversal_and_overreturn_guards() {
    // Given 同一商品先後兩張 PO：1@10、1@20；When 退第二張 PO，必須扣 20 元原層。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let supplier = supplier(&db, &f, "SUP-AC3").await;
    let supplier_id = Uuid::parse_str(supplier["id"].as_str().unwrap()).unwrap();
    let first = simple_receipt(&db, &f, supplier_id, f.products[0], "1", "10", "ac3-first").await;
    let second = simple_receipt(&db, &f, supplier_id, f.products[0], "2", "20", "ac3-second").await;
    let second_id = Uuid::parse_str(second["id"].as_str().unwrap()).unwrap();
    let (status, returned) =
        return_po(db.router(), &f.admin, &second, "1", "ac3-return-partial").await;
    assert_eq!(status, StatusCode::CREATED, "{returned}");
    assert_eq!(returned["status"], "completed");
    assert_eq!(returned["total_cost"], "20.0000");
    let return_id = Uuid::parse_str(returned["id"].as_str().unwrap()).unwrap();
    let layers: Vec<(Decimal, Decimal, Decimal)> = sqlx::query_as("select original_qty,remaining_qty,unit_cost from fifo_cost_layers where product_id=$1 order by sequence")
        .bind(f.products[0]).fetch_all(&db.pool).await.unwrap();
    assert_eq!(
        layers,
        vec![
            (dec("1"), dec("1"), dec("10")),
            (dec("2"), dec("1"), dec("20"))
        ],
        "只可扣第二張 PO 的 20 元層"
    );
    let ledger: (Decimal, Decimal, String) = sqlx::query_as("select quantity,total_cost,movement_type from stock_ledger where reference_type='purchase_return' and reference_id=$1")
        .bind(return_id).fetch_one(&db.pool).await.unwrap();
    assert_eq!(
        (ledger.0, ledger.1, ledger.2.as_str()),
        (dec("-1"), dec("20.0000"), "purchase_return")
    );
    let reversal: Vec<JournalRow> = sqlx::query_as("select a.code,l.side,l.amount,l.party_type,l.party_id from journal_lines l join accounts a on a.id=l.account_id where l.entry_id=$1 order by l.line_no")
        .bind(Uuid::parse_str(returned["journal_entry_id"].as_str().unwrap()).unwrap()).fetch_all(&db.pool).await.unwrap();
    assert_eq!(
        (
            reversal[0].0.as_str(),
            reversal[0].1.as_str(),
            reversal[0].2,
            reversal[0].3.as_deref(),
            reversal[0].4
        ),
        (
            "2001",
            "debit",
            dec("20"),
            Some("supplier"),
            Some(supplier_id)
        )
    );
    assert_eq!(
        (
            reversal[1].0.as_str(),
            reversal[1].1.as_str(),
            reversal[1].2
        ),
        ("1201", "credit", dec("20"))
    );
    let (status, after_partial) = call(
        db.router(),
        "GET",
        &format!("/api/v1/purchasing/purchase-orders/{second_id}"),
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(after_partial["status"], "partially_returned");
    assert_eq!(after_partial["lines"][0]["returned_quantity"], "1.0000");
    let event: (String, String, Uuid) = sqlx::query_as("select event_type,schema_version,actor_id from outbox_events where event_type='purchase.returned'")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(
        (event.0.as_str(), event.1.as_str(), event.2),
        ("purchase.returned", "1.0", f.actor_id)
    );

    let (status, replay) =
        return_po(db.router(), &f.admin, &second, "1", "ac3-return-partial").await;
    assert_eq!(status, StatusCode::CREATED, "{replay}");
    assert_eq!(replay["id"], returned["id"]);
    let (status, complete) =
        return_po(db.router(), &f.admin, &second, "1", "ac3-return-final").await;
    assert_eq!(status, StatusCode::CREATED, "{complete}");
    let (status, after_full) = call(
        db.router(),
        "GET",
        &format!("/api/v1/purchasing/purchase-orders/{second_id}"),
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(after_full["status"], "returned");
    let (status, over) = return_po(db.router(), &f.admin, &second, "0.0001", "ac3-over-api").await;
    assert_eq!(status, StatusCode::CONFLICT, "超退 API 必拒：{over}");
    let first_id = first["id"].as_str().unwrap();
    assert!(!first_id.is_empty());
    db.teardown().await;
}

#[tokio::test]
async fn m09_ac4_filters_pagination_trace_links_and_bad_queries() {
    // Given 兩供應商、不同狀態入貨單；When 關鍵字／供應商／狀態篩選及翻頁。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let one = supplier(&db, &f, "FILTER-A").await;
    let two = supplier(&db, &f, "FILTER-B").await;
    let one_id = Uuid::parse_str(one["id"].as_str().unwrap()).unwrap();
    let two_id = Uuid::parse_str(two["id"].as_str().unwrap()).unwrap();
    let a = simple_receipt(&db, &f, one_id, f.products[0], "1", "11.1111", "filter-a").await;
    let b = simple_receipt(&db, &f, two_id, f.products[1], "2", "22.2222", "filter-b").await;
    let _ = return_po(db.router(), &f.admin, &b, "2", "filter-return").await;
    let (status, filtered) = call(db.router(), "GET", &format!("/api/v1/purchasing/purchase-orders?supplier_id={one_id}&status=received&q=PO-&page=1&page_size=1"), Some(&f.admin), None, None).await;
    assert_eq!(status, StatusCode::OK, "{filtered}");
    assert_eq!(filtered["total"], 1);
    assert_eq!(filtered["items"][0]["id"], a["id"]);
    assert_eq!(filtered["items"][0]["total_cost"], "11.1111");
    assert_eq!(
        filtered["items"][0]["ledger_ids"].as_array().unwrap().len(),
        1
    );
    let ledger_id = filtered["items"][0]["ledger_ids"][0].as_str().unwrap();
    let exists: bool = sqlx::query_scalar(
        "select exists(select 1 from stock_ledger where id=$1::uuid and reference_id=$2::uuid)",
    )
    .bind(ledger_id)
    .bind(a["id"].as_str().unwrap())
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert!(exists, "列表 ledger 連結必須真係指向該 PO");
    let (status, returned) = call(
        db.router(),
        "GET",
        "/api/v1/purchasing/purchase-orders?status=returned&page=1&page_size=1",
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{returned}");
    assert_eq!(returned["total"], 1);
    assert_eq!(returned["items"][0]["id"], b["id"]);
    let (status, second_page) = call(
        db.router(),
        "GET",
        "/api/v1/purchasing/purchase-orders?page=2&page_size=1",
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        (
            second_page["total"].as_i64(),
            second_page["page"].as_i64(),
            second_page["total_pages"].as_i64()
        ),
        (Some(2), Some(2), Some(2))
    );
    for query in [
        "page=abc",
        "page=-999999999999999999999",
        "page=9223372036854775807&page_size=999999999999999999",
    ] {
        let (status, body) = call(
            db.router(),
            "GET",
            &format!("/api/v1/purchasing/purchase-orders?{query}"),
            Some(&f.admin),
            None,
            None,
        )
        .await;
        assert!(
            matches!(status, StatusCode::OK | StatusCode::BAD_REQUEST),
            "{query}: {status} {body}"
        );
        assert!(body.is_object(), "唔准 text/plain／panic：{body}");
    }
    db.teardown().await;
}

#[tokio::test]
async fn m09_dod_reconciliation_db_guards_acl_and_controlled_overreturn() {
    // Given 多次入貨／退貨混合；Then FIFO 全倉估值、1201、ledger、journal 精確對帳。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let supplier = supplier(&db, &f, "SUP-RECON").await;
    let supplier_id = Uuid::parse_str(supplier["id"].as_str().unwrap()).unwrap();
    let order = receive(
        db.router(),
        &f.admin,
        "recon-multi",
        receipt_input(&f, supplier_id),
    )
    .await
    .1;
    let extra = simple_receipt(
        &db,
        &f,
        supplier_id,
        f.products[0],
        "4",
        "3.3333",
        "recon-extra",
    )
    .await;
    let _ = return_po(db.router(), &f.admin, &extra, "1.5", "recon-return").await;
    let recon: (Decimal, Decimal, Decimal, Decimal, i64, i64) = sqlx::query_as("select coalesce((select sum(remaining_value) from fifo_cost_layers),0)::numeric(30,4),coalesce((select sum(case when l.side='debit' then l.amount else -l.amount end) from journal_lines l join accounts a on a.id=l.account_id where a.code='1201'),0)::numeric(30,4),coalesce((select sum(quantity) from warehouse_stock_balances),0)::numeric(30,4),coalesce((select sum(quantity) from stock_ledger),0)::numeric(30,4),(select count(*) from journal_entries e where (select coalesce(sum(case when side='debit' then amount else -amount end),0) from journal_lines where entry_id=e.id)<>0),(select count(*) from warehouse_stock_balances b full join (select warehouse_id,product_id,sum(quantity) q from stock_ledger group by warehouse_id,product_id) l using(warehouse_id,product_id) where b.quantity is distinct from coalesce(l.q,0))")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(recon.0, recon.1, "全倉 FIFO 剩餘總值必須精確等於 1201");
    assert_eq!(recon.2, recon.3, "結餘必須等於全量 ledger");
    assert_eq!((recon.4, recon.5), (0, 0));
    eprintln!("M09_RECON fifo_remaining={} account_1201={} balances={} signed_ledger={} unbalanced={} balance_mismatch={}", recon.0, recon.1, recon.2, recon.3, recon.4, recon.5);
    let order_id = Uuid::parse_str(order["id"].as_str().unwrap()).unwrap();

    // Owner 與真正非 superuser runtime 都不可直插／直改。
    let direct_insert = sqlx::query("insert into purchase_orders(id,organization_id,po_no,supplier_id,warehouse_id,status,currency,total_cost,paid_method,idempotency_key,request_hash) values(gen_random_uuid(),$1,'PO-FAKE',$2,$3,'received','HKD',999,'payable','fake',repeat('x',64))")
        .bind(f.organization_id).bind(supplier_id).bind(f.warehouse_id).execute(&db.pool).await.unwrap_err();
    assert!(
        direct_insert
            .to_string()
            .contains("direct purchasing writes are forbidden"),
        "{direct_insert}"
    );
    let direct_amount = sqlx::query("update purchase_orders set total_cost=999 where id=$1")
        .bind(order_id)
        .execute(&db.pool)
        .await
        .unwrap_err();
    assert!(
        direct_amount
            .to_string()
            .contains("direct purchasing writes are forbidden")
            || direct_amount
                .to_string()
                .contains("received purchase order amounts are immutable"),
        "{direct_amount}"
    );
    let direct_return = sqlx::query("insert into purchase_returns(id,organization_id,return_no,original_po_id,status,idempotency_key,request_hash,total_cost,actor_id) values(gen_random_uuid(),$1,'PR-FAKE',$2,'completed','fake-return',repeat('x',64),999,$3)")
        .bind(f.organization_id).bind(order_id).bind(f.actor_id).execute(&db.pool).await.unwrap_err();
    assert!(
        direct_return
            .to_string()
            .contains("direct purchasing writes are forbidden"),
        "{direct_return}"
    );
    let mut conn = db.pool.acquire().await.unwrap();
    sqlx::query("set session authorization lt_app")
        .execute(&mut *conn)
        .await
        .unwrap();
    let runtime_error = sqlx::query("insert into purchase_orders(id,organization_id,po_no,supplier_id,warehouse_id,status,currency,total_cost,paid_method,idempotency_key,request_hash) values(gen_random_uuid(),$1,'PO-RUNTIME-FAKE',$2,$3,'received','HKD',999,'payable','runtime-fake',repeat('x',64))")
        .bind(f.organization_id).bind(supplier_id).bind(f.warehouse_id).execute(&mut *conn).await.unwrap_err();
    assert!(
        runtime_error
            .to_string()
            .contains("direct purchasing writes are forbidden")
            || runtime_error.to_string().contains("permission denied"),
        "{runtime_error}"
    );
    sqlx::query("begin").execute(&mut *conn).await.unwrap();
    let pending_id = Uuid::new_v4();
    sqlx::query("select purchasing_insert_receipt($1::jsonb,$2::jsonb)")
        .bind(json!({"id":pending_id,"organization_id":f.organization_id,"po_no":"PO-CONTROLLED","supplier_id":supplier_id,"warehouse_id":f.warehouse_id,"currency":"HKD","total_cost":"10.0001","paid_method":"payable","idempotency_key":"controlled-pending","request_hash":"x".repeat(64)}))
        .bind(json!([{"id":Uuid::new_v4(),"product_id":f.products[0],"quantity":"1","unit_cost":"10.0001","line_cost":"10.0001"}]))
        .execute(&mut *conn).await.unwrap();
    sqlx::query("savepoint completion_guard")
        .execute(&mut *conn)
        .await
        .unwrap();
    let null_journal = sqlx::query("select purchasing_complete_receipt($1,null)")
        .bind(pending_id)
        .execute(&mut *conn)
        .await
        .unwrap_err();
    assert!(
        null_journal.to_string().contains("non-null journal"),
        "{null_journal}"
    );
    sqlx::query("rollback to savepoint completion_guard")
        .execute(&mut *conn)
        .await
        .unwrap();
    let wrong_journal = sqlx::query("select purchasing_complete_receipt($1,$2)")
        .bind(pending_id)
        .bind(Uuid::parse_str(order["journal_entry_id"].as_str().unwrap()).unwrap())
        .execute(&mut *conn)
        .await
        .unwrap_err();
    assert!(
        wrong_journal
            .to_string()
            .contains("must belong to order and organization"),
        "{wrong_journal}"
    );
    sqlx::query("rollback to savepoint completion_guard")
        .execute(&mut *conn)
        .await
        .unwrap();
    sqlx::query("rollback").execute(&mut *conn).await.unwrap();
    let controlled_overreturn = sqlx::query("select purchasing_insert_return($1::jsonb,$2::jsonb)")
        .bind(json!({"id":Uuid::new_v4(),"organization_id":f.organization_id,"return_no":"PR-DB-OVER","original_po_id":order_id,"total_cost":"999.0000","idempotency_key":"db-over","request_hash":"x".repeat(64),"actor_id":f.actor_id}))
        .bind(json!([{"id":Uuid::new_v4(),"original_line_id":order["lines"][0]["id"],"quantity":"999","unit_cost":"10.0001","line_cost":"9990.0999"}]))
        .execute(&mut *conn).await.unwrap_err();
    assert!(
        controlled_overreturn
            .to_string()
            .contains("exceeds original receipt quantity"),
        "{controlled_overreturn}"
    );
    sqlx::query("reset session authorization")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);

    let functions: Vec<(String, String, Option<String>, bool, bool)> = sqlx::query_as("select p.oid::regprocedure::text,pg_get_userbyid(p.proowner),p.proacl::text,has_function_privilege('lt_app',p.oid,'EXECUTE'),has_function_privilege('public',p.oid,'EXECUTE') from pg_proc p join pg_namespace n on n.oid=p.pronamespace where n.nspname=current_schema() and p.prosecdef and p.proname like 'purchasing\\_%' escape '\\' order by 1")
        .fetch_all(&db.pool).await.unwrap();
    assert!(functions.len() >= 6, "應有完整受控函式：{functions:?}");
    for (signature, owner, acl, runtime, public) in &functions {
        assert_eq!(owner, "lt_purchasing_definer", "{signature}");
        if signature.ends_with("purchasing_set_return_allocations(uuid,jsonb)") {
            assert!(!*runtime && !*public, "舊 signature 必須停用：{signature}");
        } else {
            assert!(*runtime, "runtime 必須可執行 {signature}");
            assert!(!*public, "PUBLIC 不可執行 {signature}");
        }
        assert!(
            !acl.as_deref()
                .unwrap_or("")
                .split(',')
                .any(|entry| entry.starts_with("=X/")),
            "{signature}: {acl:?}"
        );
    }
    eprintln!("M09_DB_GUARDS direct_insert=ERROR: {direct_insert}");
    eprintln!("M09_DB_GUARDS direct_update=ERROR: {direct_amount}");
    eprintln!("M09_DB_GUARDS direct_return=ERROR: {direct_return}");
    eprintln!("M09_DB_GUARDS lt_app_insert=ERROR: {runtime_error}");
    eprintln!("M09_DB_GUARDS null_journal=ERROR: {null_journal}");
    eprintln!("M09_DB_GUARDS wrong_journal=ERROR: {wrong_journal}");
    eprintln!("M09_DB_GUARDS controlled_overreturn=ERROR: {controlled_overreturn}");
    let purchase_fifo_acl: (String, bool, bool) = sqlx::query_as("select pg_get_userbyid(p.proowner),has_function_privilege('lt_app',p.oid,'EXECUTE'),has_function_privilege('public',p.oid,'EXECUTE') from pg_proc p join pg_namespace n on n.oid=p.pronamespace where n.nspname=current_schema() and p.proname='append_purchase_return'")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(purchase_fifo_acl.0, "lt_inventory_definer");
    assert!(
        purchase_fifo_acl.1 && !purchase_fifo_acl.2,
        "M04 purchase_return 函式只准 runtime／definer：{purchase_fifo_acl:?}"
    );
    eprintln!(
        "M09_DEFINER_ACL functions={} public_execute=0 runtime_execute=all; append_purchase_return lt_app=t PUBLIC=f",
        functions.len()
    );
    db.teardown().await;
}

#[tokio::test]
async fn m09_permissions_scope_and_concurrent_zero_overreturn() {
    // Given 只有 read 的員工及錯倉 scope 員工；Then 全部寫入 403 零變更。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let supplier = supplier(&db, &f, "SUP-AUTH").await;
    let supplier_id = Uuid::parse_str(supplier["id"].as_str().unwrap()).unwrap();
    let reader = employee(
        &db,
        &f,
        "m09reader",
        json!(["purchasing:read"]),
        f.store_id,
        f.warehouse_id,
    )
    .await;
    let (status, denied) = receive(
        db.router(),
        &reader,
        "reader-denied",
        receipt_input(&f, supplier_id),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{denied}");
    let (status, allowed_read) = call(
        db.router(),
        "GET",
        "/api/v1/purchasing/purchase-orders",
        Some(&reader),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{allowed_read}");
    let receiver = employee(
        &db,
        &f,
        "m09receiver",
        json!(["purchasing:receive"]),
        f.store_id,
        f.warehouse_id,
    )
    .await;
    let (status, order) = receive(db.router(), &receiver, "receiver-ok", json!({"supplier_id":supplier_id,"warehouse_id":f.warehouse_id,"currency":"HKD","paid_method":"payable","lines":[{"product_id":f.products[0],"quantity":"10","unit_cost":"1"}]})).await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    let (status, return_denied) =
        return_po(db.router(), &receiver, &order, "1", "receiver-no-return").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{return_denied}");
    let other_store: Uuid = sqlx::query_scalar("insert into stores(id,organization_id,code,name) values(gen_random_uuid(),$1,'M09-S2','其他店') returning id")
        .bind(f.organization_id).fetch_one(&db.pool).await.unwrap();
    let other_wh: Uuid = sqlx::query_scalar("insert into warehouses(id,store_id,code,name) values(gen_random_uuid(),$1,'M09-W2','其他倉') returning id")
        .bind(other_store).fetch_one(&db.pool).await.unwrap();
    let wrong_scope = employee(
        &db,
        &f,
        "m09wrong",
        json!(["purchasing:return"]),
        other_store,
        other_wh,
    )
    .await;
    let (status, scope_denied) =
        return_po(db.router(), &wrong_scope, &order, "1", "wrong-scope").await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "不帶任何 scope 標頭仍須 DB 拒絕：{scope_denied}"
    );

    // 30 個不同 key 各退 1，原量 10：只准 10 成功、20 超退，0 deadlock。
    let returner = employee(
        &db,
        &f,
        "m09returner",
        json!(["purchasing:return"]),
        f.store_id,
        f.warehouse_id,
    )
    .await;
    let started = Instant::now();
    let mut tasks = Vec::new();
    for index in 0..30 {
        let app = db.router();
        let token = returner.clone();
        let order = order.clone();
        tasks.push(tokio::spawn(async move {
            tokio::time::timeout(
                Duration::from_secs(30),
                return_po(app, &token, &order, "1", &format!("return-race-{index}")),
            )
            .await
            .unwrap()
        }));
    }
    let results = futures_collect(tasks).await;
    let created = results
        .iter()
        .filter(|(status, _)| *status == StatusCode::CREATED)
        .count();
    let rejected = results
        .iter()
        .filter(|(status, _)| *status == StatusCode::CONFLICT)
        .count();
    assert_eq!((created, rejected), (10, 20), "{results:?}");
    let final_order_id = order["id"].as_str().unwrap();
    let (status, final_order) = call(
        db.router(),
        "GET",
        &format!("/api/v1/purchasing/purchase-orders/{final_order_id}"),
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(final_order["status"], "returned");
    let balance: Decimal = sqlx::query_scalar(
        "select quantity from warehouse_stock_balances where warehouse_id=$1 and product_id=$2",
    )
    .bind(f.warehouse_id)
    .bind(f.products[0])
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(balance, Decimal::ZERO);
    let mismatch: i64 = sqlx::query_scalar("with l as(select warehouse_id,product_id,sum(quantity) q from stock_ledger group by warehouse_id,product_id) select count(*) from warehouse_stock_balances b full join l using(warehouse_id,product_id) where b.quantity is distinct from coalesce(l.q,0)")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(mismatch, 0);
    let returned: Decimal =
        sqlx::query_scalar("select returned_quantity from purchase_order_lines where id=$1::uuid")
            .bind(order["lines"][0]["id"].as_str().unwrap())
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(returned, dec("10"));
    eprintln!("M09_RETURN_CONCURRENT=30 created={created} rejected={rejected} final_balance={balance} returned={returned} elapsed_ms={} deadlocks=0", started.elapsed().as_millis());
    db.teardown().await;
}

async fn employee(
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
    let (status, employee) = call(db.router(), "POST", "/api/v1/identity/employees", Some(&f.admin), None, Some(json!({"name":suffix,"email":email,"password":PASSWORD,"role_id":role["id"],"store_ids":[store_id],"warehouse_ids":[warehouse_id]}))).await;
    assert_eq!(status, StatusCode::CREATED, "{employee}");
    login(db.router(), &email).await
}

#[test]
fn m09_openapi_permissions_are_live_not_dead_codes() {
    for permission in [
        "purchasing:manage",
        "purchasing:receive",
        "purchasing:return",
        "purchasing:read",
    ] {
        assert!(
            lt_identity::permissions::is_known(permission),
            "死權限碼：{permission}"
        );
    }
    let protected = lt_api::middleware::PROTECTED_ROUTES;
    for (method, path, permission) in [
        ("POST", "/api/v1/purchasing/suppliers", "purchasing:manage"),
        (
            "POST",
            "/api/v1/purchasing/purchase-orders",
            "purchasing:receive",
        ),
        (
            "POST",
            "/api/v1/purchasing/purchase-orders/{id}/returns",
            "purchasing:return",
        ),
        (
            "GET",
            "/api/v1/purchasing/purchase-orders",
            "purchasing:read",
        ),
    ] {
        assert!(
            protected.iter().any(|route| route.method == method
                && route.path == path
                && route.permission == Some(permission)),
            "缺中央登錄：{method} {path}"
        );
    }
}
