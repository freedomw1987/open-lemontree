//! M00-US-006（M03-catalog）標準 CSV／JSON 匯入匯出 AC／DoD 整合探針。

mod common;

use std::convert::Infallible;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use axum::body::{Body, Bytes};
use axum::http::{header, Request, Response, StatusCode};
use axum::Router;
use http_body::Frame;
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

async fn call_json(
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

async fn raw(
    app: Router,
    method: &str,
    path: &str,
    token: Option<&str>,
    content_type: Option<&str>,
    body: Vec<u8>,
) -> Response<Body> {
    let mut builder = Request::builder().method(method).uri(path);
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    if let Some(content_type) = content_type {
        builder = builder.header("content-type", content_type);
    }
    app.oneshot(builder.body(Body::from(body)).unwrap())
        .await
        .unwrap()
}

async fn response_bytes(response: Response<Body>) -> Vec<u8> {
    axum::body::to_bytes(response.into_body(), 12 * 1024 * 1024)
        .await
        .unwrap()
        .to_vec()
}

async fn dry_run(
    db: &common::TestDb,
    token: &str,
    dataset: &str,
    content_type: &str,
    bytes: Vec<u8>,
) -> (StatusCode, Value) {
    let response = raw(
        db.router(),
        "POST",
        &format!("/api/v1/import-export/{dataset}/dry-run"),
        Some(token),
        Some(content_type),
        bytes,
    )
    .await;
    let status = response.status();
    let bytes = response_bytes(response).await;
    (status, serde_json::from_slice(&bytes).unwrap())
}

async fn commit(
    db: &common::TestDb,
    token: &str,
    dataset: &str,
    content_type: &str,
    bytes: Vec<u8>,
) -> (StatusCode, Value) {
    let response = raw(
        db.router(),
        "POST",
        &format!("/api/v1/import-export/{dataset}/commit"),
        Some(token),
        Some(content_type),
        bytes,
    )
    .await;
    let status = response.status();
    let bytes = response_bytes(response).await;
    (status, serde_json::from_slice(&bytes).unwrap())
}

struct Fixture {
    admin: String,
    actor_id: Uuid,
    warehouse_id: Uuid,
    store_id: Uuid,
}

async fn fixture(db: &common::TestDb) -> Fixture {
    let (status, body) = common::send_json(
        db.router(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "setup: {body}");
    let admin = login(db.router(), "admin@lemon.test", "Str0ng-Passw0rd!2026").await;
    let (actor_id, warehouse_id, store_id): (Uuid, Uuid, Uuid) = sqlx::query_as(
        "select u.id, w.id, s.id from users u join organizations o on o.id = u.organization_id join stores s on s.organization_id = o.id join warehouses w on w.store_id = s.id where u.is_super_admin limit 1",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    Fixture {
        admin,
        actor_id,
        warehouse_id,
        store_id,
    }
}

async fn formal_counts(db: &common::TestDb) -> [i64; 5] {
    let mut counts = [0; 5];
    for (index, table) in [
        "products",
        "clients",
        "stock_ledger",
        "fifo_cost_layers",
        "warehouse_stock_balances",
    ]
    .iter()
    .enumerate()
    {
        counts[index] = sqlx::query_scalar(lt_core::sql::audited_dynamic(format!(
            "select count(*) from {table}"
        )))
        .fetch_one(&db.pool)
        .await
        .unwrap();
    }
    counts
}

fn products_csv(count: usize) -> Vec<u8> {
    let mut csv = String::from("sku,barcode,name,price,currency,unit\n");
    for data_row in 1..=count {
        let physical_row = data_row + 1;
        let sku = if physical_row == 12 {
            String::new()
        } else {
            format!("SKU-{data_row:03}")
        };
        let price = if physical_row == 45 { "-1" } else { "12.3400" };
        csv.push_str(&format!(
            "{sku},BC-{data_row:03},中文商品 {data_row:03},{price},HKD,件\n"
        ));
    }
    csv.into_bytes()
}

#[tokio::test]
async fn m06_ac1_csv_dry_run_reports_exact_rows_and_writes_nothing() {
    // Given 100 筆商品；CSV header 是實體第 1 行，錯誤在實體第 12／45 行。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let before = formal_counts(&db).await;
    // When Dry-Run；Then 恰好兩個錯、98 可匯入、正式表與事件零變化。
    let (status, report) = dry_run(
        &db,
        &f.admin,
        "products",
        "text/csv; charset=utf-8",
        products_csv(100),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["total_rows"], 100);
    assert_eq!(report["importable_rows"], 98);
    assert_eq!(report["transaction_mode"], "atomic");
    let errors = report["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 2, "{report}");
    assert_eq!(errors[0]["row_number"], 12);
    assert_eq!(errors[0]["field"], "sku");
    assert_eq!(errors[0]["code"], "required");
    assert_eq!(errors[1]["row_number"], 45);
    assert_eq!(errors[1]["field"], "price");
    assert_eq!(errors[1]["code"], "negative_decimal");
    assert_eq!(formal_counts(&db).await, before);
    let events: i64 = sqlx::query_scalar("select count(*) from outbox_events")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(events, 0, "Dry-Run 連 Outbox 也不可寫");
    db.teardown().await;
}

#[tokio::test]
async fn m06_ac1_json_dry_run_uses_one_based_array_positions() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let mut rows = (1..=100)
        .map(|n| {
            json!({"sku":format!("J-{n:03}"),"barcode":format!("JB-{n:03}"),"name":format!("商品{n}"),"price":"10.00","currency":"HKD","unit":"件"})
        })
        .collect::<Vec<_>>();
    rows[11]["sku"] = json!("");
    rows[44]["price"] = json!("-2.00");
    let (status, report) = dry_run(
        &db,
        &f.admin,
        "products",
        "application/json",
        serde_json::to_vec(&rows).unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["importable_rows"], 98);
    assert_eq!(report["errors"].as_array().unwrap().len(), 2);
    assert_eq!(report["errors"][0]["row_number"], 12);
    assert_eq!(report["errors"][1]["row_number"], 45);
    assert_eq!(formal_counts(&db).await, [0; 5]);
    db.teardown().await;
}

#[tokio::test]
async fn m06_ac2_atomic_import_opening_balance_reconciles_without_legacy_audit_hook() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let state = db.app_state();
    let app = || lt_api::build_router_with(state.clone());
    let products = "sku,barcode,name,price,currency,unit\nP-OPEN,BC-OPEN,期初商品,88.0000,HKD,件\n"
        .as_bytes()
        .to_vec();
    let response = raw(
        app(),
        "POST",
        "/api/v1/import-export/products/commit",
        Some(&f.admin),
        Some("text/csv"),
        products,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let clients = serde_json::to_vec(
        &json!([{"code":"C-OPEN","name":"期初客戶","email":"client@example.com"}]),
    )
    .unwrap();
    let response = raw(
        app(),
        "POST",
        "/api/v1/import-export/clients/commit",
        Some(&f.admin),
        Some("application/json"),
        clients,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let opening = serde_json::to_vec(&json!([{"product_sku":"P-OPEN","warehouse_code":"WH01","quantity":"7.2500","unit_cost":"12.5000"}])).unwrap();
    let response = raw(
        app(),
        "POST",
        "/api/v1/import-export/opening_balances/commit",
        Some(&f.admin),
        Some("application/json"),
        opening,
    )
    .await;
    let opening_body = response_bytes(response).await;
    assert!(!opening_body.is_empty());
    let opening_json: Value = serde_json::from_slice(&opening_body).unwrap();
    assert_eq!(opening_json["imported_rows"], 1, "{opening_json}");

    let product_id: Uuid = sqlx::query_scalar("select id from products where sku = 'P-OPEN'")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let ledger: (String, Decimal, Decimal, Uuid) = sqlx::query_as("select movement_type, quantity, total_cost, actor_id from stock_ledger where product_id = $1")
        .bind(product_id).fetch_one(&db.pool).await.unwrap();
    assert_eq!(ledger.0, "opening_balance");
    assert_eq!(ledger.1, Decimal::new(725, 2));
    assert_eq!(ledger.2, Decimal::new(906250, 4));
    assert_eq!(ledger.3, f.actor_id);
    let layer: (Decimal, Decimal) = sqlx::query_as(
        "select remaining_qty, remaining_value from fifo_cost_layers where product_id = $1",
    )
    .bind(product_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(layer, (Decimal::new(725, 2), Decimal::new(906250, 4)));
    // 全量、無正負過濾：結餘 == Σledger == ΣFIFO 層。
    let mismatches: i64 = sqlx::query_scalar(
        "with l as (select warehouse_id, product_id, sum(quantity) q from stock_ledger group by warehouse_id, product_id), f as (select warehouse_id, product_id, sum(remaining_qty) q from fifo_cost_layers group by warehouse_id, product_id) select count(*) from warehouse_stock_balances b full join l using (warehouse_id, product_id) full join f using (warehouse_id, product_id) where b.quantity is distinct from coalesce(l.q, 0) or b.quantity is distinct from coalesce(f.q, 0)",
    ).fetch_one(&db.pool).await.unwrap();
    assert_eq!(mismatches, 0);
    let events: Vec<(String, Uuid, String)> = sqlx::query_as(
        "select event_type, actor_id, schema_version from outbox_events order by sequence",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(
        events.len(),
        4,
        "三次 import event＋一筆 M04 stock.ledger.created"
    );
    let import_events = events
        .iter()
        .filter(|event| event.0 == "catalog.import.completed")
        .count();
    assert_eq!(import_events, 3);
    assert_eq!(events[0].0, "catalog.import.completed");
    assert_eq!(events[3].0, "catalog.import.completed");
    assert!(events
        .iter()
        .all(|event| event.1 == f.actor_id && event.2 == "1.0"));
    let audit_rows: i64 = sqlx::query_scalar(
        "select count(*) from audit_logs where action = 'catalog.import.completed'",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(
        audit_rows, 0,
        "CE app state must not write an out-of-transaction audit channel"
    );
    db.teardown().await;
}

#[tokio::test]
async fn m06_ac2_mid_batch_database_failure_rolls_back_every_row_and_event() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    sqlx::query("create function reject_second_import_product() returns trigger language plpgsql as $$ begin if new.sku = 'P2' then raise exception 'forced row two failure'; end if; return new; end; $$")
        .execute(&db.pool).await.unwrap();
    sqlx::query("create trigger reject_second_import_product before insert on products for each row execute function reject_second_import_product()")
        .execute(&db.pool).await.unwrap();
    let csv =
        "sku,barcode,name,price,currency,unit\nP1,B1,第一,1.00,HKD,件\nP2,B2,第二,2.00,HKD,件\n"
            .as_bytes()
            .to_vec();
    let (status, body) = commit(&db, &f.admin, "products", "text/csv", csv).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
    assert_eq!(body["code"], "INTERNAL_ERROR");
    assert_eq!(formal_counts(&db).await, [0; 5]);
    let events: i64 = sqlx::query_scalar("select count(*) from outbox_events")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(events, 0, "整批原子模式不可留下 import event");
    db.teardown().await;
}

async fn create_product_fields(db: &common::TestDb, token: &str) {
    for input in [
        json!({"entity":"product","key":"material","label":"材質","field_type":"string","enum_options":[],"required":true,"filterable":false,"showInPos":true,"enabled":true,"sort_order":1}),
        json!({"entity":"product","key":"weight","label":"重量","field_type":"number","enum_options":[],"required":true,"filterable":true,"showInPos":false,"enabled":true,"sort_order":2}),
        json!({"entity":"product","key":"grade","label":"等級","field_type":"enum","enum_options":["甲","乙"],"required":true,"filterable":false,"showInPos":false,"enabled":true,"sort_order":3}),
    ] {
        let (status, body) = call_json(
            db.router(),
            "POST",
            "/api/v1/catalog/custom-fields",
            Some(token),
            Some(input),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }
}

async fn create_optional_product_fields(db: &common::TestDb, token: &str) {
    for input in [
        json!({"entity":"product","key":"material","label":"材質","field_type":"string","enum_options":[],"required":false,"filterable":false,"showInPos":false,"enabled":true,"sort_order":1}),
        json!({"entity":"product","key":"weight","label":"重量","field_type":"number","enum_options":[],"required":false,"filterable":false,"showInPos":false,"enabled":true,"sort_order":2}),
        json!({"entity":"product","key":"grade","label":"等級","field_type":"enum","enum_options":["甲","乙"],"required":false,"filterable":false,"showInPos":false,"enabled":true,"sort_order":3}),
        json!({"entity":"product","key":"active_flag","label":"啟用標記","field_type":"boolean","enum_options":[],"required":false,"filterable":false,"showInPos":false,"enabled":true,"sort_order":4}),
    ] {
        let (status, body) = call_json(
            db.router(),
            "POST",
            "/api/v1/catalog/custom-fields",
            Some(token),
            Some(input),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }
}

#[tokio::test]
async fn m06_review_medium_1_2_csv_round_trip_preserves_missing_custom_fields() {
    // Given 四種 optional Custom Fields，B 商品全部冇填；A 商品全部有值。
    let source = common::TestDb::new().await;
    let sf = fixture(&source).await;
    create_optional_product_fields(&source, &sf.admin).await;
    let input = serde_json::to_vec(&json!([
        {"sku":"FULL","barcode":"FB","name":"填滿","price":"1.0000","currency":"HKD","unit":"件","custom_fields":{"material":"足金","weight":12.5,"grade":"甲","active_flag":true}},
        {"sku":"EMPTY","barcode":"EB","name":"冇填","price":"2.0000","currency":"HKD","unit":"件","custom_fields":{}}
    ])).unwrap();
    let (status, body) = commit(&source, &sf.admin, "products", "application/json", input).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let response = raw(
        source.router(),
        "GET",
        "/api/v1/import-export/products/export?format=csv&page=1&page_size=100",
        Some(&sf.admin),
        None,
        Vec::new(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let exported = response_bytes(response).await;

    // When CSV 原樣匯入另一組織；Then number/enum/boolean 空格不再令整批 422，string 空值也不憑空變 ""。
    let target = common::TestDb::new().await;
    let tf = fixture(&target).await;
    create_optional_product_fields(&target, &tf.admin).await;
    let (status, body) = commit(&target, &tf.admin, "products", "text/csv", exported).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "optional empty CSV cells 必須可整批重新匯入：{body}"
    );
    assert_eq!(body["imported_rows"], 2);
    for sku in ["FULL", "EMPTY"] {
        let before: Value = sqlx::query_scalar("select custom_fields from products where sku = $1")
            .bind(sku)
            .fetch_one(&source.pool)
            .await
            .unwrap();
        let after: Value = sqlx::query_scalar("select custom_fields from products where sku = $1")
            .bind(sku)
            .fetch_one(&target.pool)
            .await
            .unwrap();
        assert_eq!(after, before, "{sku} 原始與 CSV round-trip 必須完全等價");
    }
    let empty: Value = sqlx::query_scalar("select custom_fields from products where sku = 'EMPTY'")
        .fetch_one(&target.pool)
        .await
        .unwrap();
    assert_eq!(
        empty,
        json!({}),
        "原本冇值不可變成 material/weight/grade/active_flag 的空字串 key"
    );
    source.teardown().await;
    target.teardown().await;
}

#[tokio::test]
async fn m06_ac3_csv_json_round_trip_preserves_chinese_and_custom_field_types() {
    let source = common::TestDb::new().await;
    let f = fixture(&source).await;
    create_product_fields(&source, &f.admin).await;
    let input = serde_json::to_vec(&json!([{"sku":"ROUND-1","barcode":"RB-1","name":"中文「報價」，第二行\n測試","price":"123.4500","currency":"HKD","unit":"件","custom_fields":{"material":"足金","weight":12.5,"grade":"甲"}}])).unwrap();
    let (status, body) = commit(&source, &f.admin, "products", "application/json", input).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = commit(
        &source,
        &f.admin,
        "clients",
        "application/json",
        serde_json::to_vec(&json!([{"code":"RC-1","name":"中文客戶","contact_name":"陳小姐"}]))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    for format in ["csv", "json"] {
        let target = common::TestDb::new().await;
        let tf = fixture(&target).await;
        create_product_fields(&target, &tf.admin).await;
        for dataset in ["products", "clients"] {
            let response = raw(
                source.router(),
                "GET",
                &format!(
                    "/api/v1/import-export/{dataset}/export?format={format}&page=1&page_size=100"
                ),
                Some(&f.admin),
                None,
                Vec::new(),
            )
            .await;
            assert_eq!(response.status(), StatusCode::OK);
            assert!(
                !response_bytes(response)
                    .await
                    .starts_with(&[0xef, 0xbb, 0xbf]),
                "匯出統一無 BOM"
            );
            let response = raw(
                source.router(),
                "GET",
                &format!(
                    "/api/v1/import-export/{dataset}/export?format={format}&page=1&page_size=100"
                ),
                Some(&f.admin),
                None,
                Vec::new(),
            )
            .await;
            let exported = response_bytes(response).await;
            let content_type = if format == "csv" {
                "text/csv"
            } else {
                "application/json"
            };
            let (status, body) = commit(&target, &tf.admin, dataset, content_type, exported).await;
            assert_eq!(status, StatusCode::OK, "{format}/{dataset}: {body}");
        }
        let row: (String, Decimal, Value) =
            sqlx::query_as("select name, price, custom_fields from products where sku = 'ROUND-1'")
                .fetch_one(&target.pool)
                .await
                .unwrap();
        assert_eq!(row.0, "中文「報價」，第二行\n測試");
        assert_eq!(row.1, Decimal::new(1234500, 4));
        assert_eq!(row.2["material"], "足金");
        assert_eq!(row.2["weight"], json!(12.5));
        assert_eq!(row.2["grade"], "甲");
        let client: String = sqlx::query_scalar("select name from clients where code = 'RC-1'")
            .fetch_one(&target.pool)
            .await
            .unwrap();
        assert_eq!(client, "中文客戶");
        target.teardown().await;
    }
    source.teardown().await;
}

#[tokio::test]
async fn m06_ac3_bom_and_non_bom_csv_both_preserve_utf8() {
    for bom in [false, true] {
        let db = common::TestDb::new().await;
        let f = fixture(&db).await;
        let mut bytes =
            "sku,barcode,name,price,currency,unit\nBOM-1,BB-1,中文無亂碼,1.0000,HKD,件\n"
                .as_bytes()
                .to_vec();
        if bom {
            bytes.splice(0..0, [0xef, 0xbb, 0xbf]);
        }
        let (status, body) = commit(&db, &f.admin, "products", "text/csv", bytes).await;
        assert_eq!(status, StatusCode::OK, "bom={bom}: {body}");
        let name: String = sqlx::query_scalar("select name from products where sku = 'BOM-1'")
            .fetch_one(&db.pool)
            .await
            .unwrap();
        assert_eq!(name, "中文無亂碼");
        db.teardown().await;
    }
}

#[tokio::test]
async fn m06_ac3_opening_balance_export_can_be_imported_into_fresh_organization() {
    let source = common::TestDb::new().await;
    let sf = fixture(&source).await;
    let (status, body) = commit(
        &source,
        &sf.admin,
        "products",
        "text/csv",
        "sku,barcode,name,price,currency,unit\nEXP-1,EB-1,匯出商品,1,HKD,件\n"
            .as_bytes()
            .to_vec(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = commit(&source, &sf.admin, "opening_balances", "application/json", serde_json::to_vec(&json!([{"product_sku":"EXP-1","warehouse_code":"WH01","quantity":"3.0000","unit_cost":"9.5000"}])).unwrap()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let response = raw(
        source.router(),
        "GET",
        "/api/v1/import-export/opening_balances/export?format=csv&page=1&page_size=100",
        Some(&sf.admin),
        None,
        Vec::new(),
    )
    .await;
    let exported = response_bytes(response).await;
    let target = common::TestDb::new().await;
    let tf = fixture(&target).await;
    let (status, body) = commit(
        &target,
        &tf.admin,
        "products",
        "text/csv",
        "sku,barcode,name,price,currency,unit\nEXP-1,EB-1,匯出商品,1,HKD,件\n"
            .as_bytes()
            .to_vec(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = commit(&target, &tf.admin, "opening_balances", "text/csv", exported).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let quantity: Decimal = sqlx::query_scalar("select quantity from warehouse_stock_balances")
        .fetch_one(&target.pool)
        .await
        .unwrap();
    assert_eq!(quantity, Decimal::new(3, 0));
    source.teardown().await;
    target.teardown().await;
}

#[tokio::test]
async fn m06_ac3_opening_export_never_emits_nonpositive_unimportable_rows() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let csv = "sku,barcode,name,price,currency,unit\nPOS-1,PB-1,正數商品,1,HKD,件\nNEG-1,NB-1,負數商品,1,HKD,件\n".as_bytes().to_vec();
    let (status, body) = commit(&db, &f.admin, "products", "text/csv", csv).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = commit(&db, &f.admin, "opening_balances", "application/json", serde_json::to_vec(&json!([{"product_sku":"POS-1","warehouse_code":"WH01","quantity":"3","unit_cost":"10"}])).unwrap()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, warehouse) = call_json(db.router(), "POST", "/api/v1/identity/warehouses", Some(&f.admin), Some(json!({"store_id":f.store_id,"code":"NEGWH","name":"負數倉","is_default":false,"allow_negative_stock":true}))).await;
    assert_eq!(status, StatusCode::CREATED, "{warehouse}");
    let negative_product: Uuid = sqlx::query_scalar("select id from products where sku = 'NEG-1'")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let negative_warehouse = Uuid::parse_str(warehouse["id"].as_str().unwrap()).unwrap();
    for (path, quantity, cost) in [("receipts", "2", Some("10")), ("issues", "5", None)] {
        let (status, body) = call_json(db.router(), "POST", &format!("/api/v1/inventory/{path}"), Some(&f.admin), Some(json!({"warehouse_id":negative_warehouse,"product_id":negative_product,"quantity":quantity,"unit_cost":cost}))).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }
    let response = raw(
        db.router(),
        "GET",
        "/api/v1/import-export/opening_balances/export?format=csv&page=1&page_size=100",
        Some(&f.admin),
        None,
        Vec::new(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()["x-export-rule"],
        "positive-opening-balances-only"
    );
    assert_eq!(response.headers()["x-total-count"], "1");
    let exported = String::from_utf8(response_bytes(response).await).unwrap();
    assert!(exported.contains("POS-1"));
    assert!(!exported.contains("NEG-1"));
    db.teardown().await;
}

#[tokio::test]
async fn m06_ac3_export_is_bounded_and_paginated() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let csv = "sku,barcode,name,price,currency,unit\nE1,EB1,一,1,HKD,件\nE2,EB2,二,2,HKD,件\nE3,EB3,三,3,HKD,件\n".as_bytes().to_vec();
    let (status, body) = commit(&db, &f.admin, "products", "text/csv", csv).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    for (page, expected, skus) in [(1, 2, vec!["E1", "E2"]), (2, 1, vec!["E3"])] {
        let response = raw(
            db.router(),
            "GET",
            &format!("/api/v1/import-export/products/export?format=json&page={page}&page_size=2"),
            Some(&f.admin),
            None,
            Vec::new(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["x-total-count"], "3");
        assert_eq!(response.headers()["x-page-size"], "2");
        let body: Value = serde_json::from_slice(&response_bytes(response).await).unwrap();
        assert_eq!(body.as_array().unwrap().len(), expected);
        assert_eq!(body[0]["sku"], skus[0]);
    }
    let response = raw(
        db.router(),
        "GET",
        "/api/v1/import-export/products/export?format=json&page=1&page_size=999999999999999999999",
        Some(&f.admin),
        None,
        Vec::new(),
    )
    .await;
    assert_eq!(
        response.status(),
        StatusCode::BAD_REQUEST,
        "超界分頁必須 400，不可 panic"
    );
    db.teardown().await;
}

struct NeverReadBody {
    polls: Arc<Mutex<usize>>,
}

impl http_body::Body for NeverReadBody {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        *self.polls.lock().unwrap() += 1;
        Poll::Ready(Some(Ok(Frame::data(Bytes::from(vec![b'x'; 1024])))))
    }

    fn is_end_stream(&self) -> bool {
        false
    }
}

#[tokio::test]
async fn m06_ac4_known_oversize_is_rejected_before_any_body_poll() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let polls = Arc::new(Mutex::new(0));
    let body = NeverReadBody {
        polls: polls.clone(),
    };
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/import-export/products/commit")
        .header("authorization", format!("Bearer {}", f.admin))
        .header("content-type", "text/csv")
        .header("content-length", 10 * 1024 * 1024 + 1)
        .body(Body::new(body))
        .unwrap();
    let response = db.router().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
    let body: Value = serde_json::from_slice(&response_bytes(response).await).unwrap();
    assert_eq!(body["code"], "PAYLOAD_TOO_LARGE");
    assert_eq!(
        *polls.lock().unwrap(),
        0,
        "Content-Length 已知超標時不得讀取任何 chunk"
    );
    db.teardown().await;
}

#[tokio::test]
async fn m06_ac4_chunked_oversize_bad_format_and_excess_rows_are_json_errors() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let response = raw(
        db.router(),
        "POST",
        "/api/v1/import-export/products/commit",
        Some(&f.admin),
        Some("text/csv"),
        vec![b'x'; 10 * 1024 * 1024 + 1],
    )
    .await;
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
    let body: Value = serde_json::from_slice(&response_bytes(response).await).unwrap();
    assert_eq!(body["code"], "PAYLOAD_TOO_LARGE");
    for (content_type, bytes, expected_code) in [
        ("application/xml", b"<xml/>".to_vec(), "UNSUPPORTED_FORMAT"),
        ("text/csv", vec![0xff, 0xfe, 0xfa], "INVALID_ENCODING"),
    ] {
        let response = raw(
            db.router(),
            "POST",
            "/api/v1/import-export/products/dry-run",
            Some(&f.admin),
            Some(content_type),
            bytes,
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
        let body: Value = serde_json::from_slice(&response_bytes(response).await).unwrap();
        assert_eq!(body["code"], expected_code);
    }
    let (status, body) = dry_run(&db, &f.admin, "products", "text/csv", products_csv(50_001)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], "TOO_MANY_ROWS");
    db.teardown().await;
}

#[tokio::test]
async fn m06_review_low_1_2_body_limit_is_route_local_and_auth_precedes_body_guards() {
    let db = common::TestDb::new().await;
    let _f = fixture(&db).await;
    // 未認證＋錯 Content-Type：RBAC 必須先回 401，不可由 body guard 洩漏 400 規則。
    let response = raw(
        db.router(),
        "POST",
        "/api/v1/import-export/products/dry-run",
        None,
        Some("application/xml"),
        b"<xml/>".to_vec(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
    // 非匯入端點維持 axum 預設 2 MiB；3 MiB 合法 JSON 會被 length limit 拒絕（422），而非放到 10 MiB 後登入 401。
    let payload = format!(
        "{{\"email\":\"nobody@lemon.test\",\"password\":\"{}\"}}",
        "x".repeat(3 * 1024 * 1024)
    );
    let response = raw(
        db.router(),
        "POST",
        "/api/v1/auth/login",
        None,
        Some("application/json"),
        payload.into_bytes(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body: Value = serde_json::from_slice(&response_bytes(response).await).unwrap();
    assert_eq!(body["code"], "VALIDATION_ERROR");
    assert!(
        body["message"].as_str().unwrap().contains("length limit"),
        "3 MiB 必須撞原本 2 MiB，而非 10 MiB：{body}"
    );
    db.teardown().await;
}

#[tokio::test]
async fn m06_dod_all_six_templates_download_and_parse_with_their_own_importer() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let (status, body) = commit(
        &db,
        &f.admin,
        "products",
        "text/csv",
        "sku,barcode,name,price,currency,unit\nSKU-001,BC-001,範本商品,10.0000,HKD,件\n"
            .as_bytes()
            .to_vec(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    for dataset in ["products", "clients", "opening_balances"] {
        for format in ["csv", "json"] {
            let response = raw(
                db.router(),
                "GET",
                &format!("/api/v1/import-export/{dataset}/template?format={format}"),
                Some(&f.admin),
                None,
                Vec::new(),
            )
            .await;
            assert_eq!(response.status(), StatusCode::OK, "{dataset}/{format}");
            assert_eq!(
                response.headers()[header::CONTENT_TYPE],
                if format == "csv" {
                    "text/csv; charset=utf-8"
                } else {
                    "application/json"
                }
            );
            let bytes = response_bytes(response).await;
            let (status, report) = dry_run(
                &db,
                &f.admin,
                dataset,
                if format == "csv" {
                    "text/csv"
                } else {
                    "application/json"
                },
                bytes,
            )
            .await;
            assert_eq!(status, StatusCode::OK, "{dataset}/{format}: {report}");
            assert_eq!(report["total_rows"], 1);
            assert_eq!(
                report["errors"].as_array().unwrap().len(),
                0,
                "{dataset}/{format}: {report}"
            );
        }
    }
    db.teardown().await;
}

async fn employee(
    db: &common::TestDb,
    f: &Fixture,
    permissions: Vec<&str>,
    suffix: &str,
) -> String {
    let (status, role) = call_json(db.router(), "POST", "/api/v1/identity/roles", Some(&f.admin), Some(json!({"name":format!("匯入角色{suffix}"),"description":"M06","permissions":permissions}))).await;
    assert_eq!(status, StatusCode::CREATED, "{role}");
    let email = format!("data-{suffix}@lemon.test");
    let (status, body) = call_json(db.router(), "POST", "/api/v1/identity/employees", Some(&f.admin), Some(json!({"name":"資料員","email":email,"password":"Data-Passw0rd!2026","role_id":role["id"],"store_ids":[f.store_id],"warehouse_ids":[f.warehouse_id]}))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    login(db.router(), &email, "Data-Passw0rd!2026").await
}

#[tokio::test]
async fn m06_dod_missing_import_or_export_permission_is_403_with_zero_changes() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let export_only = employee(&db, &f, vec!["data:export"], "export").await;
    let import_only = employee(&db, &f, vec!["data:import"], "import").await;
    let before = formal_counts(&db).await;
    let (status, body) = commit(
        &db,
        &export_only,
        "products",
        "text/csv",
        "sku,barcode,name,price,currency,unit\nNO,NB,不可,1,HKD,件\n"
            .as_bytes()
            .to_vec(),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(formal_counts(&db).await, before);
    let response = raw(
        db.router(),
        "GET",
        "/api/v1/import-export/products/export?format=csv",
        Some(&import_only),
        None,
        Vec::new(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
    db.teardown().await;
}

#[tokio::test]
async fn m06_dod_extreme_inputs_never_panic_and_return_explicit_json_errors() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let long = format!(
        "sku,barcode,name,price,currency,unit\nLONG,LB,{},1,HKD,件\n",
        "長".repeat(30_000)
    );
    for (content_type, bytes) in [
        ("text/csv", Vec::new()),
        (
            "text/csv",
            b"sku,barcode,name,price,currency,unit\n".to_vec(),
        ),
        ("text/csv", long.into_bytes()),
        (
            "text/csv",
            "sku,sku,name,price,currency,unit\nD,D,重複,1,HKD,件\n"
                .as_bytes()
                .to_vec(),
        ),
        (
            "text/csv",
            "sku,barcode,name\nD,B,缺欄\n".as_bytes().to_vec(),
        ),
        ("application/json", b"{}".to_vec()),
        ("application/json", b"[null]".to_vec()),
    ] {
        let response = raw(
            db.router(),
            "POST",
            "/api/v1/import-export/products/dry-run",
            Some(&f.admin),
            Some(content_type),
            bytes,
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
        let body: Value = serde_json::from_slice(&response_bytes(response).await).unwrap();
        assert!(body["code"].as_str().is_some());
        assert!(body["message"].as_str().is_some());
    }
    db.teardown().await;
}

#[test]
fn m06_openapi_import_export_contract_is_reachable_and_bounded() {
    let spec = serde_json::to_value(lt_api::openapi::build_openapi()).unwrap();
    let paths = spec["paths"].as_object().unwrap();
    let mut operations = 0;
    for (path, item) in paths {
        if !path.starts_with("/api/v1/import-export/") {
            continue;
        }
        for method in ["get", "post"] {
            let operation = &item[method];
            if !operation.is_object() {
                continue;
            }
            operations += 1;
            assert!(operation["security"][0]["bearerAuth"].is_array());
            let permission = operation["x-permission"].as_str().unwrap();
            assert!(lt_identity::permissions::is_known(permission));
            for status in ["400", "401", "403"] {
                assert!(
                    operation["responses"][status]["content"]["application/json"].is_object(),
                    "{method} {path} 缺 {status} JSON"
                );
            }
            if method == "post" {
                for status in ["413", "422", "500"] {
                    assert!(
                        operation["responses"][status]["content"]["application/json"].is_object(),
                        "{path} 缺 {status}"
                    );
                }
            }
            if path.ends_with("/template") {
                for status in ["500", "503"] {
                    assert!(
                        operation["responses"][status]["content"]["application/json"].is_object(),
                        "template 缺 {status}"
                    );
                }
            }
        }
    }
    assert_eq!(operations, 4);
    let description = paths["/api/v1/import-export/{dataset}/commit"]["post"]["description"]
        .as_str()
        .unwrap();
    assert!(description.contains("50,000"));
    assert!(description.contains("10 MiB"));
    let template_description = paths["/api/v1/import-export/{dataset}/template"]["get"]
        ["description"]
        .as_str()
        .unwrap();
    assert!(template_description.contains("SKU-001"));
    assert!(template_description.contains("WH01"));
    assert!(template_description.contains("前置"));
    let report = &spec["components"]["schemas"]["DryRunReport"];
    for required in ["total_rows", "importable_rows", "errors"] {
        assert!(report["required"]
            .as_array()
            .unwrap()
            .contains(&json!(required)));
    }
    let registry = lt_api::middleware::PROTECTED_ROUTES
        .iter()
        .filter(|route| route.path.starts_with("/api/v1/import-export/"))
        .count();
    assert_eq!(registry, 4);
}

#[tokio::test]
async fn m06_dod_export_emits_actor_timestamp_without_legacy_audit_hook() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let state = db.app_state();
    let response = raw(
        lt_api::build_router_with(state),
        "GET",
        "/api/v1/import-export/products/export?format=json&page=1&page_size=100",
        Some(&f.admin),
        None,
        Vec::new(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let event: (String, Uuid, String, Option<chrono::DateTime<chrono::Utc>>) = sqlx::query_as("select event_type, actor_id, schema_version, occurred_at from outbox_events where event_type = 'catalog.export.completed'")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(event.0, "catalog.export.completed");
    assert_eq!(event.1, f.actor_id);
    assert_eq!(event.2, "1.0");
    assert!(event.3.is_some());
    let audit_rows: i64 = sqlx::query_scalar(
        "select count(*) from audit_logs where action = 'catalog.export.completed'",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(
        audit_rows, 0,
        "CE app state must not write an out-of-transaction audit channel"
    );
    db.teardown().await;
}
