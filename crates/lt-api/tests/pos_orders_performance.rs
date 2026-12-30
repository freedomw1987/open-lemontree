//! M06 `/pos/orders` 批次 hydration 與全路徑分頁索引回歸探針。

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use lt_pos::models::OrderQuery;
use serde_json::{json, Value};
use std::fmt;
use std::future::Future;
use std::sync::{Arc, Mutex};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata, Subscriber};
use uuid::Uuid;

const PASSWORD: &str = "Str0ng-Passw0rd!2026";

/// sqlx 會在真 query 完成後發 `sqlx::query` event；BEGIN 走 simple-query 無 event，
/// 所以以 COMMIT event 數成功 transaction。呢度只觀察執行事件，不檢查實作源碼。
#[derive(Clone, Debug, Default)]
struct SqlCounts {
    statements: usize,
    transactions: usize,
    events: Vec<String>,
}

#[derive(Clone, Default)]
struct SqlCounter(Arc<Mutex<SqlCounts>>);

#[derive(Default)]
struct MessageVisitor(String);

impl Visit for MessageVisitor {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        if matches!(field.name(), "message" | "summary") {
            self.0 = format!("{value:?}");
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        if matches!(field.name(), "message" | "summary") {
            self.0 = value.to_owned();
        }
    }
}

impl Subscriber for SqlCounter {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.target() == "sqlx::query"
    }

    fn new_span(&self, _span: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }

    fn record(&self, _span: &Id, _values: &Record<'_>) {}

    fn record_follows_from(&self, _span: &Id, _follows: &Id) {}

    fn event(&self, event: &Event<'_>) {
        if event.metadata().target() != "sqlx::query" {
            return;
        }
        let mut visitor = MessageVisitor::default();
        event.record(&mut visitor);
        let summary = visitor.0;
        let mut counts = self.0.lock().unwrap();
        match summary.split_whitespace().next() {
            Some("COMMIT") => counts.transactions += 1,
            Some("BEGIN" | "ROLLBACK") => {}
            _ => counts.statements += 1,
        }
        counts.events.push(summary);
    }

    fn enter(&self, _span: &Id) {}

    fn exit(&self, _span: &Id) {}
}

impl SqlCounter {
    async fn measure<F: Future>(future: F) -> (F::Output, SqlCounts) {
        let counter = Self::default();
        let guard = tracing::subscriber::set_default(counter.clone());
        let output = future.await;
        drop(guard);
        let counts = counter.0.lock().unwrap().clone();
        (output, counts)
    }
}

async fn call(
    app: Router,
    method: &str,
    path: &str,
    token: &str,
    key: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(path)
        .header("authorization", format!("Bearer {token}"));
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

#[tokio::test]
async fn m06_pos_orders_list_sql_count_is_independent_of_page_size() {
    // Given 100 張真銷售單；When 實際執行 20／100 張分頁；Then SQL 與 tx 數恆定且有上限。
    let db = common::TestDb::new().await;
    let (status, body) = common::send_json(
        db.router(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "setup: {body}");
    let (status, login) = call(
        db.router(),
        "POST",
        "/api/v1/auth/login",
        "",
        None,
        Some(json!({"email":"admin@lemon.test","password":PASSWORD})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "login: {login}");
    let admin = login["token"].as_str().unwrap();
    let (organization_id, store_id, warehouse_id): (Uuid, Uuid, Uuid) = sqlx::query_as(
        "select o.id,s.id,w.id from organizations o join stores s on s.organization_id=o.id join warehouses w on w.store_id=s.id limit 1",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let cash_account: Uuid = sqlx::query_scalar("select id from accounts where code='1001'")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let (status, product) = call(
        db.router(),
        "POST",
        "/api/v1/catalog/products",
        admin,
        None,
        Some(json!({"sku":"PERF-COUNT-P1","barcode":"PERF-COUNT-P1-BAR","name":"計數商品","price":"10.00","currency":"HKD","unit":"件","custom_fields":{}})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "product: {product}");
    let product_id = Uuid::parse_str(product["id"].as_str().unwrap()).unwrap();
    for index in 0..100 {
        let (status, order) = call(
            db.router(),
            "POST",
            "/api/v1/pos/orders",
            admin,
            Some(&format!("perf-sql-count-{index}")),
            Some(json!({
                "store_id":store_id,"warehouse_id":warehouse_id,"currency":"HKD",
                "lines":[{"product_id":product_id,"quantity":"1","unit_price":"10.00","discount_amount":"0"}],
                "payment":{"method":"cash","account_id":cash_account,"client_id":null}
            })),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "pending order: {order}");
    }

    let mut measurements = Vec::new();
    for per_page in [20, 100] {
        let query = OrderQuery {
            per_page: Some(per_page),
            ..OrderQuery::default()
        };
        let (result, counts) = SqlCounter::measure(lt_pos::repository::list_orders(
            &db.pool,
            organization_id,
            &query,
            None,
        ))
        .await;
        let page = result.unwrap();
        assert_eq!(page.items.len(), usize::try_from(per_page).unwrap());
        println!(
            "SQL_COUNT per_page={per_page} statements={} transactions={} events={:?}",
            counts.statements, counts.transactions, counts.events
        );
        measurements.push((per_page, counts));
    }
    db.teardown().await;

    let (_, twenty) = &measurements[0];
    let (_, hundred) = &measurements[1];
    for (per_page, counts) in &measurements {
        assert!(
            counts.statements <= 5,
            "N+1 回歸：per_page={per_page} 實際發出 {} 條 SQL（上限 5）；請恢復頁級 orders/lines/payments batch hydration；events={:?}",
            counts.statements,
            counts.events
        );
        assert_eq!(
            counts.transactions, 1,
            "per_page={per_page} 應只有 1 個 hydration transaction；events={:?}",
            counts.events
        );
    }
    assert_eq!(
        twenty.statements, hundred.statements,
        "SQL 條數不得隨頁大小增長：20={}、100={}",
        twenty.statements, hundred.statements
    );
    assert_eq!(
        twenty.transactions, hundred.transactions,
        "transaction 數不得隨頁大小增長：20={}、100={}",
        twenty.transactions, hundred.transactions
    );
}

#[tokio::test]
async fn m06_pos_orders_batch_models_scope_posted_only_and_org_index_stay_compatible() {
    // Given 兩店 pending 單；When 用四種 filter/scope 組合查頁；Then IDs、欄位及 posted_only 不變。
    let db = common::TestDb::new().await;
    let (status, body) = common::send_json(
        db.router(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "setup: {body}");
    let (status, login) = call(
        db.router(),
        "POST",
        "/api/v1/auth/login",
        "",
        None,
        Some(json!({"email":"admin@lemon.test","password":PASSWORD})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "login: {login}");
    let admin = login["token"].as_str().unwrap();
    let (organization_id, store_id, warehouse_id, _actor_id): (Uuid, Uuid, Uuid, Uuid) =
        sqlx::query_as("select o.id,s.id,w.id,u.id from organizations o join stores s on s.organization_id=o.id join warehouses w on w.store_id=s.id join users u on u.organization_id=o.id where u.is_super_admin limit 1")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let cash_account: Uuid = sqlx::query_scalar("select id from accounts where code='1001'")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let (status, product) = call(
        db.router(),
        "POST",
        "/api/v1/catalog/products",
        admin,
        None,
        Some(json!({"sku":"PERF-P1","barcode":"PERF-P1-BAR","name":"批次商品","price":"10.00","currency":"HKD","unit":"件","custom_fields":{}})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "product: {product}");
    let product_id = Uuid::parse_str(product["id"].as_str().unwrap()).unwrap();
    let other_store: Uuid = sqlx::query_scalar("insert into stores(id,organization_id,code,name) values(gen_random_uuid(),$1,'PERF-S2','第二店') returning id")
        .bind(organization_id)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let other_warehouse: Uuid = sqlx::query_scalar("insert into warehouses(id,store_id,code,name) values(gen_random_uuid(),$1,'PERF-W2','第二倉') returning id")
        .bind(other_store)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    for index in 0..3 {
        let (store, warehouse) = if index == 2 {
            (other_store, other_warehouse)
        } else {
            (store_id, warehouse_id)
        };
        let (status, order) = call(
            db.router(),
            "POST",
            "/api/v1/pos/orders",
            admin,
            Some(&format!("perf-batch-{index}")),
            Some(json!({
                "store_id":store,"warehouse_id":warehouse,"currency":"HKD",
                "lines":[{"product_id":product_id,"quantity":"1","unit_price":"10.00","discount_amount":"0"}],
                "payment":{"method":"cash","account_id":cash_account,"client_id":null}
            })),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "pending order: {order}");
    }

    let page = lt_pos::repository::list_orders(
        &db.pool,
        organization_id,
        &OrderQuery {
            per_page: Some(100),
            ..OrderQuery::default()
        },
        None,
    )
    .await
    .unwrap();
    assert_eq!(page.total, 3);
    assert_eq!(page.items.len(), 3);
    for order in &page.items {
        let single = lt_pos::repository::get_order(&db.pool, organization_id, order.id)
            .await
            .unwrap();
        assert_eq!(
            serde_json::to_value(order).unwrap(),
            serde_json::to_value(single).unwrap(),
            "batch model 與單張 get_order 欄位／行序不一致"
        );
    }
    let scoped = lt_pos::repository::list_orders(
        &db.pool,
        organization_id,
        &OrderQuery::default(),
        Some(&[store_id]),
    )
    .await
    .unwrap();
    assert_eq!(scoped.total, 2);
    assert!(scoped.items.iter().all(|order| order.store_id == store_id));
    let store = lt_pos::repository::list_orders(
        &db.pool,
        organization_id,
        &OrderQuery {
            store_id: Some(store_id),
            ..OrderQuery::default()
        },
        Some(&[store_id]),
    )
    .await
    .unwrap();
    assert_eq!(store.total, 2);
    let posted = lt_pos::repository::list_orders(
        &db.pool,
        organization_id,
        &OrderQuery {
            posted_only: Some(true),
            ..OrderQuery::default()
        },
        None,
    )
    .await
    .unwrap();
    assert_eq!(posted.total, 0, "pending 單不得混入 posted_only");

    // 0008 必須同 0007 一樣可重複修復；缺失時 fail-loud 指出修復方法。
    let index: Option<String> = sqlx::query_scalar("select indexname from pg_indexes where schemaname=current_schema() and tablename='sales_orders' and indexname='sales_orders_org_occurred_page'")
        .fetch_optional(&db.pool)
        .await
        .unwrap();
    assert_eq!(
        index.as_deref(),
        Some("sales_orders_org_occurred_page"),
        "無 store_id 路徑缺少 organization_id+occurred_at 索引；請新增 idempotent 0008 migration"
    );
    sqlx::query("drop index sales_orders_org_occurred_page")
        .execute(&db.pool)
        .await
        .unwrap();
    lt_pos::migrate(&db.pool).await.unwrap();
    let rebuilt: i64 = sqlx::query_scalar("select count(*) from pg_indexes where schemaname=current_schema() and indexname='sales_orders_org_occurred_page'")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(rebuilt, 1, "0008 重跑後必須補建無 store 分頁索引");
    db.teardown().await;
}
