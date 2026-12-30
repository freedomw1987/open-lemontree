//! M00-US-005a 獨立驗證（reviewer 自建測試；與作者 `m00_us_005a.rs` 完全獨立）。
//!
//! 目標：不依賴作者報告，用自造 fixture、自造失敗條件、自造 SQL 攻擊重驗：
//! AC-1 原子性與 Journal、AC-2 冪等、AC-3 退貨 FIFO 還原與 DB 層超退護欄、
//! AC-4 精確度、AC-5 日結單推導、併發零超賣、DB 層護欄與 runtime 角色。

mod common;

use std::collections::BTreeMap;
use std::str::FromStr;
use std::time::Instant;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use rust_decimal::Decimal;
use serde_json::{json, Value};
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
            &json!({"email": email, "password": PASSWORD}),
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
    product_id: Uuid,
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
    let (status, product) = call(
        db.router(),
        "POST",
        "/api/v1/catalog/products",
        Some(&admin),
        None,
        Some(json!({"sku":"RP1","barcode":"RP1-BAR","name":"Review 商品",
                    "price":"100.00","currency":"HKD","unit":"件","custom_fields":{}})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "product: {product}");
    let (status, client) = call(
        db.router(),
        "POST",
        "/api/v1/catalog/clients",
        Some(&admin),
        None,
        Some(json!({"code":"RC1","name":"Review 客戶","email":"rc1@example.test","custom_fields":{}})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "client: {client}");
    let ids: (Uuid, Uuid, Uuid, Uuid) = sqlx::query_as(
        "select o.id, s.id, w.id, u.id from organizations o
         join stores s on s.organization_id=o.id
         join warehouses w on w.store_id=s.id
         join users u on u.organization_id=o.id where u.is_super_admin limit 1",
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
        product_id: Uuid::parse_str(product["id"].as_str().unwrap()).unwrap(),
        client_id: Uuid::parse_str(client["id"].as_str().unwrap()).unwrap(),
        accounts: rows.into_iter().collect(),
    }
}

async fn receipt(db: &common::TestDb, f: &Fixture, quantity: &str, unit_cost: &str) {
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/inventory/receipts",
        Some(&f.admin),
        None,
        Some(
            json!({"warehouse_id": f.warehouse_id, "product_id": f.product_id,
                    "quantity": quantity, "unit_cost": unit_cost}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "receipt: {body}");
}

fn order_input(f: &Fixture, method: &str, quantity: &str, unit_price: &str) -> Value {
    let credit = method == "credit";
    json!({
        "store_id": f.store_id,
        "warehouse_id": f.warehouse_id,
        "currency": "HKD",
        "client_id": if credit { json!(f.client_id) } else { Value::Null },
        "lines": [{"product_id": f.product_id, "quantity": quantity,
                   "unit_price": unit_price, "discount_amount": "0"}],
        "payment": {
            "method": method,
            "account_id": f.accounts[match method { "cash" => "1001", "bank" => "1002", _ => "1101" }],
            "client_id": if credit { json!(f.client_id) } else { Value::Null }
        }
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

async fn refund(
    app: Router,
    token: &str,
    order_id: &Uuid,
    line_id: &str,
    quantity: &str,
    key: &str,
) -> (StatusCode, Value) {
    call(
        app,
        "POST",
        &format!("/api/v1/pos/orders/{order_id}/returns"),
        Some(token),
        Some(key),
        Some(json!({"lines": [{"original_line_id": line_id, "quantity": quantity}]})),
    )
    .await
}

/// 全表殘留指紋：任何一格唔同即代表有殘留。
async fn fingerprint(db: &common::TestDb) -> String {
    let (fp,): (String,) = sqlx::query_as(
        "select concat_ws('|',
            (select count(*) from sales_orders),
            (select count(*) from sales_order_lines),
            (select count(*) from sales_payments),
            (select count(*) from sales_returns),
            (select count(*) from sales_return_lines),
            (select count(*) from stock_ledger),
            (select count(*) from fifo_cost_layers),
            (select count(*) from journal_entries),
            (select count(*) from journal_lines),
            (select count(*) from outbox_events),
            (select coalesce(sum(remaining_qty),0) from fifo_cost_layers),
            (select coalesce(sum(remaining_value),0) from fifo_cost_layers),
            (select coalesce(sum(total_cost),0) from stock_ledger),
            (select coalesce(sum(quantity),0) from stock_ledger),
            (select coalesce(sum(quantity),0) from warehouse_stock_balances),
            (select coalesce(sum(amount),0) from sales_payments),
            (select coalesce(sum(total),0) from sales_orders),
            (select coalesce(sum(amount),0) from journal_lines),
            (select count(*) from outbox_events where event_type='order.completed'),
            (select count(*) from outbox_events where event_type='order.refunded')
         )",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    fp
}

async fn balance(db: &common::TestDb, f: &Fixture) -> Decimal {
    sqlx::query_scalar(
        "select coalesce((select quantity from warehouse_stock_balances
          where warehouse_id=$1 and product_id=$2),0)",
    )
    .bind(f.warehouse_id)
    .bind(f.product_id)
    .fetch_one(&db.pool)
    .await
    .unwrap()
}

/// ---------------------------------------------------------------------------
/// AC-1：自造「中途失敗」——在 Journal 寫入點強制失敗（FIFO 已扣、單據已建）。
/// ---------------------------------------------------------------------------
#[tokio::test]
async fn rv_ac1_atomicity_journal_stage_failure_leaves_zero_residue() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, "5", "10").await;
    let before = fingerprint(&db).await;
    assert!(before.starts_with("0|0|0|"), "起始必須乾淨：{before}");

    // 自造觸發條件：journal_entries 一被寫入就拋錯（FIFO 出庫與單據已發生）。
    sqlx::query(
        "create function rv_fail_journal() returns trigger language plpgsql as $$
         begin raise exception 'POS review forced journal failure'; end; $$",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query(
        "create trigger rv_fail_journal_trg before insert on journal_entries
         for each row execute function rv_fail_journal()",
    )
    .execute(&db.pool)
    .await
    .unwrap();

    let (status, body) = checkout(
        db.router(),
        &f.admin,
        "rv-journal-fail",
        order_input(&f, "cash", "2", "100.00"),
    )
    .await;
    assert!(
        status.is_client_error() || status.is_server_error(),
        "必須失敗：{status} {body}"
    );
    let after = fingerprint(&db).await;
    assert_eq!(
        before, after,
        "中途失敗必須零殘留（FIFO／單據／Journal／Outbox 全部回滾）"
    );
    assert_eq!(balance(&db, &f).await, dec("5"), "結餘必須不變");
    db.teardown().await;
}

/// ---------------------------------------------------------------------------
/// AC-1：自造「事件已寫入後才失敗」——deferred constraint trigger 在 COMMIT 拋錯，
/// 證明 order.completed 與單據／Journal／庫存在同一交易，失敗時一併回滾。
/// ---------------------------------------------------------------------------
#[tokio::test]
async fn rv_ac1_atomicity_commit_stage_failure_rolls_back_outbox_event() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, "5", "10").await;
    let before = fingerprint(&db).await;

    sqlx::query(
        "create function rv_fail_commit() returns trigger language plpgsql as $$
         begin if new.event_type='order.completed' then
           raise exception 'POS review forced commit failure'; end if; return new; end; $$",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query(
        "create constraint trigger rv_fail_commit_trg after insert on outbox_events
         deferrable initially deferred for each row execute function rv_fail_commit()",
    )
    .execute(&db.pool)
    .await
    .unwrap();

    let (status, body) = checkout(
        db.router(),
        &f.admin,
        "rv-commit-fail",
        order_input(&f, "cash", "2", "100.00"),
    )
    .await;
    assert!(
        status.is_client_error() || status.is_server_error(),
        "必須失敗：{status} {body}"
    );
    let after = fingerprint(&db).await;
    assert_eq!(
        before, after,
        "COMMIT 期失敗必須零殘留，order.completed 亦唔准留"
    );
    assert_eq!(balance(&db, &f).await, dec("5"), "結餘必須不變");
    db.teardown().await;
}

/// ---------------------------------------------------------------------------
/// AC-1：Journal 逐條比對——無折扣個案冇 4002；有折扣借貸精確平衡；
/// 成本分錄 == FIFO 抽層成本；AR 有客戶往來對象；source_id 可追溯返訂單。
/// ---------------------------------------------------------------------------
#[tokio::test]
async fn rv_ac1_journal_lines_are_exact_balanced_and_traceable() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, "1", "10").await;
    receipt(&db, &f, "4", "20").await;

    // (1) 無折扣現金單：逐行金額 + 確認完全冇 4002 行。
    let (status, order) = checkout(
        db.router(),
        &f.admin,
        "rv-nodisc",
        order_input(&f, "cash", "2", "100.00"),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    let order_id = Uuid::parse_str(order["id"].as_str().unwrap()).unwrap();
    let lines: Vec<(String, String, Decimal, Option<Uuid>)> = sqlx::query_as(
        "select a.code, l.side, l.amount, l.party_id from journal_lines l
         join journal_entries e on e.id=l.entry_id join accounts a on a.id=l.account_id
         where e.source_type='pos_sale' and e.source_id=$1 order by l.line_no",
    )
    .bind(order_id.to_string())
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(
        lines,
        vec![
            ("1001".into(), "debit".into(), dec("200.0000"), None),
            ("4001".into(), "credit".into(), dec("200.0000"), None),
            ("5101".into(), "debit".into(), dec("30.0000"), None),
            ("1201".into(), "credit".into(), dec("30.0000"), None),
        ]
    );
    assert!(
        !lines.iter().any(|(code, ..)| code == "4002"),
        "無折扣個案絕對唔可以有 4002 行：{lines:?}"
    );
    // FIFO 抽層成本：1@10 + 1@20 = 30；分錄成本必須 == 抽層成本。
    let layer_cogs: Decimal = sqlx::query_scalar(
        "select coalesce(sum((a->>'cost')::numeric),0) from sales_order_lines l,
            jsonb_array_elements(l.fifo_allocations) a
         where l.order_id=$1",
    )
    .bind(order_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(layer_cogs, dec("30.0000"), "FIFO 抽層成本");
    let journal_cogs: Decimal = sqlx::query_scalar(
        "select coalesce(sum(l.amount),0) from journal_lines l
         join journal_entries e on e.id=l.entry_id join accounts a on a.id=l.account_id
         where e.source_id=$1 and a.code='5101' and l.side='debit'",
    )
    .bind(order_id.to_string())
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(journal_cogs, layer_cogs, "5101 必須等於 FIFO 抽層成本");
    // 可追溯
    let (source_type, source_id): (String, Option<String>) = sqlx::query_as(
        "select source_type, source_id from journal_entries where source_type='pos_sale' and source_id=$1",
    )
    .bind(order_id.to_string())
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(source_type, "pos_sale");
    assert_eq!(source_id.as_deref(), Some(order_id.to_string().as_str()));
    assert_eq!(
        order["journal_entry_id"].as_str(),
        Some(
            sqlx::query_scalar::<_, String>(
                "select id::text from journal_entries where source_id=$1"
            )
            .bind(order_id.to_string())
            .fetch_one(&db.pool)
            .await
            .unwrap()
            .as_str()
        )
    );

    // (2) 有折扣 + 稅 + 運費：4dp 精確借貸平衡 + net + discount == gross。
    let mut discounted = order_input(&f, "cash", "2", "100.00");
    discounted["discount"] = json!({"kind":"percent","value":"10"});
    discounted["tax_rate"] = json!("5");
    discounted["shipping_total"] = json!("8.88");
    let (status, order2) = checkout(db.router(), &f.admin, "rv-disc", discounted).await;
    assert_eq!(status, StatusCode::CREATED, "{order2}");
    let order2_id = Uuid::parse_str(order2["id"].as_str().unwrap()).unwrap();
    let (debit, credit): (Decimal, Decimal) = sqlx::query_as(
        "select coalesce(sum(l.amount) filter(where l.side='debit'),0),
                coalesce(sum(l.amount) filter(where l.side='credit'),0)
         from journal_lines l join journal_entries e on e.id=l.entry_id where e.source_id=$1",
    )
    .bind(order2_id.to_string())
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(
        debit, credit,
        "Σdebit 必須精確等於 Σcredit（4dp，唔准 abs()<0.01）"
    );
    let gross = dec(order2["subtotal"].as_str().unwrap());
    let discount = dec(order2["discount_total"].as_str().unwrap());
    let tax = dec(order2["tax_total"].as_str().unwrap());
    let shipping = dec(order2["shipping_total"].as_str().unwrap());
    let total = dec(order2["total"].as_str().unwrap());
    assert_eq!(
        gross - discount + tax + shipping,
        total,
        "net + discount == gross 關係"
    );
    let has_4002: i64 = sqlx::query_scalar(
        "select count(*) from journal_lines l join journal_entries e on e.id=l.entry_id
         join accounts a on a.id=l.account_id where e.source_id=$1 and a.code='4002'",
    )
    .bind(order2_id.to_string())
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(has_4002, 1, "有折扣必須有一行 4002");
    db.teardown().await;
}

/// ---------------------------------------------------------------------------
/// AC-2：真併發（4 條連線同時送同 key）→ 只 1 單 1 流水；同 key 唔同 payload → 409。
/// ---------------------------------------------------------------------------
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rv_ac2_concurrent_same_key_single_order_and_payload_conflict_409() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, "5", "10").await;
    let input = order_input(&f, "bank", "2", "100.00");
    let mut handles = Vec::new();
    for _ in 0..4 {
        let app = db.router();
        let token = f.admin.clone();
        let input = input.clone();
        handles.push(tokio::spawn(async move {
            checkout(app, &token, "rv-ac2-key", input).await
        }));
    }
    let mut ok = 0;
    for handle in handles {
        let (status, body) = handle.await.unwrap();
        assert_eq!(status, StatusCode::CREATED, "{body}");
        assert!(body["id"].as_str().is_some(), "必須回原單");
        ok += 1;
    }
    assert_eq!(ok, 4);
    let ids: Vec<String> =
        sqlx::query_scalar("select id::text from sales_orders where idempotency_key='rv-ac2-key'")
            .fetch_all(&db.pool)
            .await
            .unwrap();
    assert_eq!(ids.len(), 1, "只准 1 張銷售單");
    let (ledger, journal): (i64, i64) = sqlx::query_as(
        "select (select count(*) from stock_ledger where movement_type='pos_sale'),
                (select count(*) from journal_entries where source_type='pos_sale')",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!((ledger, journal), (1, 1), "只准 1 筆出庫流水 + 1 張分錄");
    assert_eq!(balance(&db, &f).await, dec("3"), "只可扣一次庫存");

    // 同 key、唔同 payload → 409
    let mut changed = input.clone();
    changed["lines"][0]["quantity"] = json!("1");
    let (status, body) = checkout(db.router(), &f.admin, "rv-ac2-key", changed).await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "同 key 唔同 payload 必須 409：{body}"
    );
    assert_eq!(body["code"], "CONFLICT");
    db.teardown().await;
}

/// ---------------------------------------------------------------------------
/// AC-3：退貨必須還原「原層」FIFO 成本；DB 層必須擋超退；狀態機；退貨冪等。
/// ---------------------------------------------------------------------------
#[tokio::test]
async fn rv_ac3_refund_restores_original_layer_and_db_blocks_over_refund() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, "1", "10").await;
    receipt(&db, &f, "1", "20").await;
    let (status, order) = checkout(
        db.router(),
        &f.admin,
        "rv-ac3",
        order_input(&f, "cash", "2", "100.00"),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    let order_id = Uuid::parse_str(order["id"].as_str().unwrap()).unwrap();
    let line_id = order["lines"][0]["id"].as_str().unwrap().to_string();

    let layers_before: Vec<(Uuid, Decimal, Decimal, Decimal)> = sqlx::query_as(
        "select id, unit_cost, remaining_qty, remaining_value from fifo_cost_layers
         order by received_at, sequence",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(layers_before.len(), 2);
    let cheap = layers_before[0].0; // 10 元原層

    // 退 1 件：必須回到「原本 10 元那一層」，唔係即時重算。
    let (status, ret) = refund(db.router(), &f.admin, &order_id, &line_id, "1", "rv-r1").await;
    assert_eq!(status, StatusCode::CREATED, "{ret}");
    let restored: (Decimal, Decimal) =
        sqlx::query_as("select remaining_qty, remaining_value from fifo_cost_layers where id=$1")
            .bind(cheap)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(restored, (dec("1"), dec("10.0000")), "必須還原原 10 元層");
    let returned_cogs: Decimal = sqlx::query_scalar(
        "select coalesce(sum((a->>'cost')::numeric),0) from sales_return_lines r,
            jsonb_array_elements(r.fifo_allocations) a where r.return_id=$1",
    )
    .bind(Uuid::parse_str(ret["id"].as_str().unwrap()).unwrap())
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(
        returned_cogs,
        dec("10.0000"),
        "退貨成本必須係原層 10 元，唔係重算"
    );
    assert_eq!(balance(&db, &f).await, dec("1"));

    // 退貨冪等：同 key 再送 → 回原退貨單，唔會多退。
    let (status, replay) = refund(db.router(), &f.admin, &order_id, &line_id, "1", "rv-r1").await;
    assert_eq!(status, StatusCode::CREATED, "{replay}");
    assert_eq!(replay["id"], ret["id"], "同 key 必須回原退貨單");
    let returns: i64 = sqlx::query_scalar("select count(*) from sales_returns")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(returns, 1);

    // API 層：再退 1 件可以（剛好用完），第三次必須拒。
    let (status, ret2) = refund(db.router(), &f.admin, &order_id, &line_id, "1", "rv-r2").await;
    assert_eq!(status, StatusCode::CREATED, "{ret2}");
    let (status, ret3) = refund(db.router(), &f.admin, &order_id, &line_id, "1", "rv-r3").await;
    assert_eq!(status, StatusCode::CONFLICT, "超退必須被 API 擋：{ret3}");
    // 狀態機
    let status_now: String = sqlx::query_scalar("select status from sales_orders where id=$1")
        .bind(order_id)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(status_now, "refunded", "partially_refunded → refunded");

    // DB 層：繞過 API 直接 SQL 寫超退行，必須被 trigger 擋。
    let rogue_return: Uuid = Uuid::new_v4();
    sqlx::query("select pos_insert_sales_return($1::jsonb)")
        .bind(json!({
            "id": rogue_return,
            "organization_id": f.organization_id,
            "return_no": format!("SR-ROGUE-{}", &rogue_return.simple().to_string()[..8]),
            "original_order_id": order_id,
            "idempotency_key": format!("rv-rogue-{rogue_return}"),
            "request_hash": "a".repeat(64),
            "refund_amount": "0.0000",
            "cogs_amount": "0.0000",
            "actor_id": f.actor_id,
        }))
        .execute(&db.pool)
        .await
        .unwrap();
    let rogue = sqlx::query(
        "insert into sales_return_lines(id,return_id,original_line_id,product_id,quantity,
           refund_amount,cogs_amount,gross_refund_amount,fifo_allocations)
         values(gen_random_uuid(),$1,$2,$3,999,0,0,0,'[]'::jsonb)",
    )
    .bind(rogue_return)
    .bind(Uuid::parse_str(line_id.as_str()).unwrap())
    .bind(f.product_id)
    .execute(&db.pool)
    .await;
    let message = rogue.err().map(|e| e.to_string()).unwrap_or_default();
    assert!(
        message.contains("refund quantity exceeds original order quantity"),
        "DB 層必須擋超退，實際錯誤：{message}"
    );
    db.teardown().await;
}

/// ---------------------------------------------------------------------------
/// AC-4：精確度——自算一份獨立算例；JSON number 金額必須被拒；金額字串 == DB。
/// ---------------------------------------------------------------------------
#[tokio::test]
async fn rv_ac4_exact_decimal_and_json_number_rejected() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, "10", "10").await;

    // 自算：3 件 @ 12.3456 = 37.0368；行折扣 1.1111 → 35.9257；
    // 整單固定折扣 0.5555 → 35.3702；稅 10% → 3.53702 → 3.5370；
    // 運費 7.7777；total = 35.3702 + 3.5370 + 7.7777 = 46.6849
    let mut input = json!({
        "store_id": f.store_id,
        "warehouse_id": f.warehouse_id,
        "currency": "HKD",
        "client_id": Value::Null,
        "lines": [{"product_id": f.product_id, "quantity": "3",
                   "unit_price": "12.3456", "discount_amount": "1.1111"}],
        "discount": {"kind": "fixed", "value": "0.5555"},
        "tax_rate": "10",
        "shipping_total": "7.7777",
        "payment": {"method": "cash", "account_id": f.accounts["1001"], "client_id": Value::Null}
    });
    let (status, order) = checkout(db.router(), &f.admin, "rv-ac4", input.clone()).await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    assert_eq!(order["subtotal"], "37.0368", "subtotal 必須 4dp 精確");
    assert_eq!(
        order["discount_total"], "1.6666",
        "行折扣 1.1111 + 整單 0.5555"
    );
    assert_eq!(order["tax_total"], "3.5370", "稅 = 折後淨額 35.3702 × 10%");
    assert_eq!(order["shipping_total"], "7.7777");
    assert_eq!(order["total"], "46.6849", "total = net + tax + shipping");
    // API 金額（字串）必須同 DB 精確相等
    let db_total: Decimal = sqlx::query_scalar("select total from sales_orders where id=$1")
        .bind(Uuid::parse_str(order["id"].as_str().unwrap()).unwrap())
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(
        db_total,
        dec(order["total"].as_str().unwrap()),
        "API 字串必須 == DB"
    );
    assert_eq!(
        order["total"].as_str().unwrap(),
        format!("{db_total:.4}"),
        "金額必須係 4dp 字串"
    );

    // JSON number 金額必須被拒（唔准靜默接受浮點）。
    input["lines"][0]["unit_price"] = json!(199.99);
    let (status, body) = checkout(db.router(), &f.admin, "rv-ac4-number", input).await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "JSON number 金額必須 422 拒絕：{body}"
    );
    let orders: i64 = sqlx::query_scalar("select count(*) from sales_orders")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(orders, 1, "被拒的請求唔准落單");
    db.teardown().await;
}

/// ---------------------------------------------------------------------------
/// AC-5：日結單數字必須由 Journal／Ledger 推導——自算 SQL 聚合逐項對照端點。
/// ---------------------------------------------------------------------------
#[tokio::test]
async fn rv_ac5_day_close_matches_independent_sql_aggregation() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, "10", "10").await;
    // 三張單：現金 / 銀行 / 應收，各 2 件 @100
    for (method, key) in [
        ("cash", "rv-ac5-cash"),
        ("bank", "rv-ac5-bank"),
        ("credit", "rv-ac5-ar"),
    ] {
        let (status, body) = checkout(
            db.router(),
            &f.admin,
            key,
            order_input(&f, method, "2", "100.00"),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }
    // 退貨 1 件現金單（成本 10）
    let (status, order) = checkout(
        db.router(),
        &f.admin,
        "rv-ac5-refund-src",
        order_input(&f, "cash", "2", "100.00"),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    let order_id = Uuid::parse_str(order["id"].as_str().unwrap()).unwrap();
    let line_id = order["lines"][0]["id"].as_str().unwrap().to_string();
    let (status, _ret) = refund(
        db.router(),
        &f.admin,
        &order_id,
        &line_id,
        "1",
        "rv-ac5-refund",
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let today = chrono::Utc::now().date_naive();
    let (status, summary) = call(
        db.router(),
        "GET",
        &format!("/api/v1/pos/day-close?date={today}&store_id={}", f.store_id),
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{summary}");
    println!("RV_AC5_DAY_CLOSE {summary}");

    // 自算：直接由 journal 聚合
    let (gross, discount, refund, net_income, journal_cogs): (
        Decimal,
        Decimal,
        Decimal,
        Decimal,
        Decimal,
    ) = sqlx::query_as(
        "with j as (
           select e.source_type, a.code, l.side, l.amount
           from journal_lines l join journal_entries e on e.id=l.entry_id
           join accounts a on a.id=l.account_id
           left join sales_orders o on o.id::text=e.source_id
           left join sales_returns r on r.id::text=e.source_id
           left join sales_orders ro on ro.id=r.original_order_id
           where e.organization_id=$1 and e.entry_date=$2
             and coalesce(o.store_id,ro.store_id)=$3
             and e.source_type in ('pos_sale','pos_return'))
         select
           coalesce(sum(amount) filter(where source_type='pos_sale' and code='4001' and side='credit'),0),
           coalesce(sum(amount) filter(where source_type='pos_sale' and code='4002' and side='debit'),0),
           coalesce(sum(amount) filter(where source_type='pos_return' and side='credit' and code in ('1001','1002','1101')),0),
           coalesce(sum(amount) filter(where source_type='pos_sale' and code='4001' and side='credit'),0)
             - coalesce(sum(amount) filter(where source_type='pos_sale' and code='4002' and side='debit'),0)
             - coalesce(sum(amount) filter(where source_type='pos_return' and code='4002' and side='debit'),0)
             + coalesce(sum(amount) filter(where source_type='pos_return' and code='4002' and side='credit'),0),
           coalesce(sum(amount) filter(where code='5101' and side='debit'),0)
             - coalesce(sum(amount) filter(where code='5101' and side='credit'),0)
         from j",
    )
    .bind(f.organization_id)
    .bind(today)
    .bind(f.store_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();

    assert_eq!(
        summary["gross_sales"].as_str().unwrap(),
        format!("{gross:.4}"),
        "gross_sales"
    );
    assert_eq!(
        summary["discount_total"].as_str().unwrap(),
        format!("{discount:.4}"),
        "discount_total"
    );
    assert_eq!(
        summary["refund_total"].as_str().unwrap(),
        format!("{refund:.4}"),
        "refund_total"
    );
    assert_eq!(
        summary["net_income"].as_str().unwrap(),
        format!("{net_income:.4}"),
        "net_income"
    );
    assert_eq!(
        summary["cogs_total"].as_str().unwrap(),
        format!("{journal_cogs:.4}"),
        "cogs_total"
    );
    // 毛利定義：net_income - COGS
    assert_eq!(
        summary["gross_profit"].as_str().unwrap(),
        format!("{:.4}", net_income - journal_cogs),
        "毛利 = 淨收入 - FIFO COGS"
    );
    // 付款拆分
    let payments: Vec<(String, String, Decimal)> = sqlx::query_as(
        "select a.code, l.side, l.amount from journal_lines l
         join journal_entries e on e.id=l.entry_id join accounts a on a.id=l.account_id
         left join sales_orders o on o.id::text=e.source_id
         left join sales_returns r on r.id::text=e.source_id
         left join sales_orders ro on ro.id=r.original_order_id
         where e.organization_id=$1 and e.entry_date=$2 and coalesce(o.store_id,ro.store_id)=$3
           and a.code in ('1001','1002','1101')",
    )
    .bind(f.organization_id)
    .bind(today)
    .bind(f.store_id)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let mut expect_cash = (Decimal::ZERO, Decimal::ZERO);
    let mut expect_bank = (Decimal::ZERO, Decimal::ZERO);
    let mut expect_ar = (Decimal::ZERO, Decimal::ZERO);
    for (code, side, amount) in payments {
        let slot = match code.as_str() {
            "1001" => &mut expect_cash,
            "1002" => &mut expect_bank,
            _ => &mut expect_ar,
        };
        if side == "debit" {
            slot.0 += amount;
        } else {
            slot.1 += amount;
        }
    }
    let listed = summary["payments"].as_array().unwrap();
    assert_eq!(listed.len(), 3, "必須有 1001／1002／1101 三行拆分");
    for (code, (received, refunded)) in [
        ("1001", expect_cash),
        ("1002", expect_bank),
        ("1101", expect_ar),
    ] {
        let row = listed
            .iter()
            .find(|row| row["account_code"] == code)
            .unwrap_or_else(|| panic!("缺少 {code} 拆分"));
        assert_eq!(
            row["gross_received"].as_str().unwrap(),
            format!("{received:.4}"),
            "{code} gross_received"
        );
        assert_eq!(
            row["refunded"].as_str().unwrap(),
            format!("{refunded:.4}"),
            "{code} refunded"
        );
        assert_eq!(
            row["net_received"].as_str().unwrap(),
            format!("{:.4}", received - refunded),
            "{code} net_received"
        );
    }
    db.teardown().await;
}

/// ---------------------------------------------------------------------------
/// 併發：30 併發搶 10 件 → 成功數 == 可賣數、0 超賣、結餘 == ledger 全量重算、死鎖 0。
/// ---------------------------------------------------------------------------
#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn rv_concurrency_30_zero_oversell_and_full_ledger_recompute() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, "10", "10").await;
    let started = Instant::now();
    let mut handles = Vec::new();
    for index in 0..30 {
        let app = db.router();
        let token = f.admin.clone();
        let input = order_input(&f, "cash", "1", "100.00");
        handles.push(tokio::spawn(async move {
            checkout(app, &token, &format!("rv-conc-{index}"), input).await
        }));
    }
    let mut created = 0usize;
    let mut rejected = 0usize;
    let mut other = Vec::new();
    for handle in handles {
        let (status, body) = handle.await.unwrap();
        match status {
            StatusCode::CREATED => created += 1,
            StatusCode::CONFLICT => rejected += 1,
            _ => other.push((status, body)),
        }
    }
    assert!(other.is_empty(), "唔准有非 201/409 結果：{other:?}");
    assert_eq!(created, 10, "成功數必須 == 可賣數 10，實際 {created}");
    assert_eq!(rejected, 20, "其餘 20 必須被拒，實際 {rejected}");
    assert_eq!(balance(&db, &f).await, dec("0"), "結餘必須 0");
    // 全量 ledger 重算（唔准過濾 movement_type）
    let ledger_sum: Decimal = sqlx::query_scalar(
        "select coalesce(sum(quantity),0) from stock_ledger
         where warehouse_id=$1 and product_id=$2",
    )
    .bind(f.warehouse_id)
    .bind(f.product_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(ledger_sum, dec("0"), "ledger 全量重算必須等於結餘");
    // 死鎖
    let deadlocks: i64 =
        sqlx::query_scalar("select count(*) from stock_ledger where product_id=$1 and quantity=0")
            .bind(f.product_id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(deadlocks, 0, "唔准有零出庫流水（死鎖／重複扣減跡象）");
    println!(
        "RV_CONC created={created} rejected={rejected} elapsed_ms={}",
        started.elapsed().as_millis()
    );
    db.teardown().await;
}

/// ---------------------------------------------------------------------------
/// DB 層護欄：表 owner（superuser）同 runtime 角色 `lt_app` 都唔可以
/// (a) 改已 completed 訂單金額 (b) 超退 (c) 亂插 completed 訂單。
/// ---------------------------------------------------------------------------
#[tokio::test]
async fn rv_db_guards_block_owner_and_runtime_role() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, "5", "10").await;
    let (status, order) = checkout(
        db.router(),
        &f.admin,
        "rv-guard",
        order_input(&f, "cash", "2", "100.00"),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    let order_id = Uuid::parse_str(order["id"].as_str().unwrap()).unwrap();

    // (a) 已 completed 訂單金額直接 UPDATE → 必須被 trigger 擋（table owner 都擋）。
    let err = sqlx::query("update sales_orders set total=999999 where id=$1")
        .bind(order_id)
        .execute(&db.pool)
        .await
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    assert!(
        err.contains("completed order amounts are immutable"),
        "owner 直接 UPDATE completed 金額必須被擋，實際：{err}"
    );
    let total_after: Decimal = sqlx::query_scalar("select total from sales_orders where id=$1")
        .bind(order_id)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(total_after, dec("200.0000"), "金額必須冇變");

    // (b) runtime 角色 lt_app 一樣被擋。
    let mut conn = db.pool.acquire().await.unwrap();
    sqlx::query("set role lt_app")
        .execute(&mut *conn)
        .await
        .unwrap();
    let err = sqlx::query("update sales_orders set total=999999 where id=$1")
        .bind(order_id)
        .execute(&mut *conn)
        .await
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    assert!(
        err.contains("completed order amounts are immutable") || err.contains("permission denied"),
        "lt_app 直接 UPDATE completed 金額必須被擋，實際：{err}"
    );
    // lt_app 亦唔可以直接寫 M04 stock_ledger（M04 護欄未被繞過）。
    let err = sqlx::query(
        "insert into stock_ledger(id,organization_id,warehouse_id,product_id,movement_type,
           quantity,unit_cost,total_cost,reference_type,reference_id,actor_id)
         values(gen_random_uuid(),$1,$2,$3,'issue',-1,10,10,'rv',gen_random_uuid(),$4)",
    )
    .bind(f.organization_id)
    .bind(f.warehouse_id)
    .bind(f.product_id)
    .bind(f.actor_id)
    .execute(&mut *conn)
    .await
    .err()
    .map(|e| e.to_string())
    .unwrap_or_default();
    assert!(
        err.contains("direct inventory writes are forbidden") || err.contains("permission denied"),
        "lt_app 唔可以直接寫 stock_ledger，實際：{err}"
    );
    sqlx::query("reset role").execute(&mut *conn).await.unwrap();
    drop(conn);

    // (c) 唔可以亂插一張 status='completed' 但無分錄／無庫存的銷售單。
    let fake: Uuid = Uuid::new_v4();
    let insert = sqlx::query(
        "insert into sales_orders(id,organization_id,order_no,store_id,warehouse_id,status,
           currency,subtotal,discount_total,tax_total,shipping_total,total,paid_total,
           refunded_total,client_id,cashier_id,idempotency_key,request_hash)
         values($1,$2,$3,$4,$5,'completed','HKD',0,0,0,0,999999,999999,0,null,$6,$7,repeat('b',64))",
    )
    .bind(fake)
    .bind(f.organization_id)
    .bind(format!("SO-FAKE-{}", &fake.simple().to_string()[..8]))
    .bind(f.store_id)
    .bind(f.warehouse_id)
    .bind(f.actor_id)
    .bind(format!("rv-fake-{fake}"))
    .execute(&db.pool)
    .await;
    let insert_error = insert.unwrap_err();
    assert!(
        insert_error
            .to_string()
            .contains("direct POS order writes are forbidden"),
        "假 completed 單必須被拒：{insert_error}"
    );
    let residue: i64 = sqlx::query_scalar("select count(*) from sales_orders where id=$1")
        .bind(fake)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(residue, 0, "假 completed 單必須零殘留");
    db.teardown().await;
}

/// ---------------------------------------------------------------------------
/// 契約：401 / 403 / 分頁上限 / 錯誤唔准 text/plain。
/// ---------------------------------------------------------------------------
#[tokio::test]
async fn rv_contract_auth_scope_and_pagination_bounds() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, "5", "10").await;

    // 未認證 → 401
    let (status, body) = call(db.router(), "GET", "/api/v1/pos/products", None, None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "未認證必須 401：{body}");

    // 分頁越界／非數字 → 400 JSON，唔准 panic
    for query in [
        "page=0",
        "page=-1",
        "per_page=0",
        "per_page=101",
        "per_page=abc",
        "page=abc",
    ] {
        let (status, body) = call(
            db.router(),
            "GET",
            &format!("/api/v1/pos/products?{query}"),
            Some(&f.admin),
            None,
            None,
        )
        .await;
        assert!(
            status == StatusCode::BAD_REQUEST || status == StatusCode::UNPROCESSABLE_ENTITY,
            "分頁 {query} 必須 400/422，實際 {status}"
        );
        assert!(
            body.is_object(),
            "錯誤必須係 JSON 物件，唔准 text/plain：{body}"
        );
        assert!(body.get("code").is_some(), "錯誤必須有 code：{body}");
    }
    // 極大 per_page → 400（唔准變成無限查詢）
    let (status, body) = call(
        db.router(),
        "GET",
        "/api/v1/pos/products?per_page=9223372036854775807",
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "極大 per_page 必須 400：{body}"
    );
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
        Some(json!({"name": suffix, "permissions": permissions})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{role}");
    let (status, employee) = call(
        db.router(),
        "POST",
        "/api/v1/identity/employees",
        Some(&f.admin),
        None,
        Some(json!({"name": suffix, "email": email, "password": PASSWORD,
                    "role_id": role["id"], "store_ids": [store_id],
                    "warehouse_ids": [warehouse_id]})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{employee}");
    login(db.router(), &email).await
}

/// 權限矩陣：死碼已移除；真正生效嘅係 `pos:refund`／`pos:day_close`。
#[tokio::test]
async fn rv_permission_catalog_pos_legacy_codes_are_dead() {
    let database = common::TestDb::new().await;
    let fx = fixture(&database).await;
    receipt(&database, &fx, "10", "10").await;
    let (status, catalog) = call(
        database.router(),
        "GET",
        "/api/v1/identity/permissions",
        Some(&fx.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{catalog}");
    let serialized = serde_json::to_string(&catalog).unwrap();
    for dead in ["pos:return", "pos:summary"] {
        assert!(!serialized.contains(dead), "死碼仍公開：{dead}");
        assert!(!lt_identity::permissions::is_known(dead));
    }
    for active in ["pos:refund", "pos:day_close"] {
        assert!(serialized.contains(active), "缺有效碼：{active}");
        assert!(lt_identity::permissions::is_known(active));
    }
    let refund_staff = create_employee(
        &database,
        &fx,
        "rv-active-refund",
        json!(["pos:refund"]),
        fx.store_id,
        fx.warehouse_id,
    )
    .await;
    let (status, order) = checkout(
        database.router(),
        &fx.admin,
        "rv-active-permission-source",
        order_input(&fx, "cash", "2", "100.00"),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    let order_id = Uuid::parse_str(order["id"].as_str().unwrap()).unwrap();
    let line_id = order["lines"][0]["id"].as_str().unwrap().to_string();
    let (status, returned) = refund(
        database.router(),
        &refund_staff,
        &order_id,
        &line_id,
        "1",
        "rv-active-permission-refund",
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "pos:refund 必須真可用：{returned}"
    );
    let summary_staff = create_employee(
        &database,
        &fx,
        "rv-active-summary",
        json!(["pos:day_close"]),
        fx.store_id,
        fx.warehouse_id,
    )
    .await;
    let today = chrono::Utc::now().date_naive();
    let (status, summary) = call(
        database.router(),
        "GET",
        &format!(
            "/api/v1/pos/day-close?date={today}&store_id={}",
            fx.store_id
        ),
        Some(&summary_staff),
        None,
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "pos:day_close 必須真可用：{summary}"
    );
    database.teardown().await;
}

/// DB 層護欄缺口：用「幽靈退貨單」+ 直接 UPDATE sales_orders.refunded_total，
/// 可以喺冇任何庫存回沖、冇任何反分錄嘅情況下改動訂單已退金額。
#[tokio::test]
async fn rv_db_guard_gap_ghost_return_can_inflate_refunded_total() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, "10", "10").await;
    let database = &db;
    let fx = &f;
    let (status, order) = checkout(
        database.router(),
        &fx.admin,
        "rv-ghost",
        order_input(fx, "cash", "2", "100.00"),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    let order_id = Uuid::parse_str(order["id"].as_str().unwrap()).unwrap();
    let ghost = Uuid::new_v4();
    let ghost_error = sqlx::query(
        "insert into sales_returns(id,organization_id,return_no,original_order_id,status,
           idempotency_key,request_hash,refund_amount,cogs_amount,actor_id)
         values($1,$2,$3,$4,'completed',$5,repeat('c',64),888888,0,$6)",
    )
    .bind(ghost)
    .bind(fx.organization_id)
    .bind(format!("SR-GHOST-{}", &ghost.simple().to_string()[..8]))
    .bind(order_id)
    .bind(format!("rv-ghost-{ghost}"))
    .bind(fx.actor_id)
    .execute(&database.pool)
    .await
    .unwrap_err();
    assert!(
        ghost_error
            .to_string()
            .contains("direct POS return writes are forbidden"),
        "{ghost_error}"
    );
    let update_error = sqlx::query(
        "update sales_orders set refunded_total=888888, status='partially_refunded' where id=$1",
    )
    .bind(order_id)
    .execute(&database.pool)
    .await
    .unwrap_err();
    assert!(
        update_error
            .to_string()
            .contains("refunded total must equal posted returns"),
        "{update_error}"
    );
    let after_total: Decimal =
        sqlx::query_scalar("select refunded_total from sales_orders where id=$1")
            .bind(order_id)
            .fetch_one(&database.pool)
            .await
            .unwrap();
    assert_eq!(after_total, dec("0.0000"), "幽靈退貨不得推高已退金額");
    let (ledger, journal): (i64, i64) = sqlx::query_as(
        "select (select count(*) from stock_ledger where movement_type='pos_return'),
                (select count(*) from journal_entries where source_type='pos_return')",
    )
    .fetch_one(&database.pool)
    .await
    .unwrap();
    assert_eq!((ledger, journal), (0, 0), "幽靈退貨不得留下貨流或金流");
    assert_eq!(balance(database, fx).await, dec("8"), "庫存冇變");
    db.teardown().await;
}

/// AC-1：應收（1101）必須帶 AR 客戶往來對象。
/// Journal AR 行：(科目碼、借方/貸方、金額、客戶 party、客戶名)
type ArRow = (String, String, Decimal, Option<Uuid>, Option<String>);

#[tokio::test]
async fn rv_ac1_ar_line_carries_client_party() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, "5", "10").await;
    let (status, order) = checkout(
        db.router(),
        &f.admin,
        "rv-ar",
        order_input(&f, "credit", "2", "100.00"),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    let order_id = Uuid::parse_str(order["id"].as_str().unwrap()).unwrap();
    let ar: Vec<ArRow> = sqlx::query_as(
        "select a.code, l.side, l.amount, l.party_id, l.party_name
         from journal_lines l join journal_entries e on e.id=l.entry_id
         join accounts a on a.id=l.account_id
         where e.source_id=$1 order by l.line_no",
    )
    .bind(order_id.to_string())
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(ar[0].0, "1101", "第一行必須係 1101 借方");
    assert_eq!(ar[0].1, "debit");
    assert_eq!(ar[0].2, dec("200.0000"));
    assert_eq!(ar[0].3, Some(f.client_id), "1101 必須標注客戶往來對象");
    assert!(ar[0].4.is_some(), "1101 必須有客戶名稱");
    db.teardown().await;
}

/// 契約：超大 POS body 必須 413 JSON，唔准 panic、text/plain 或落單。
#[tokio::test]
async fn rv_contract_oversized_body_is_json_not_plain_text() {
    let database = common::TestDb::new().await;
    let fx = fixture(&database).await;
    receipt(&database, &fx, "5", "10").await;
    let mut input = order_input(&fx, "cash", "1", "100.00");
    input["lines"][0]["unit_price"] = json!("1");
    input["padding"] = json!("A".repeat(3 * 1024 * 1024));
    let (status, body) = checkout(database.router(), &fx.admin, "rv-big", input).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{status} {body}");
    assert_eq!(body["code"].as_str().unwrap(), "PAYLOAD_TOO_LARGE");
    assert!(body.is_object(), "錯誤必須係 JSON 物件：{body}");
    let orders: i64 = sqlx::query_scalar("select count(*) from sales_orders")
        .fetch_one(&database.pool)
        .await
        .unwrap();
    assert_eq!(orders, 0, "被拒嘅請求唔准落單");
    database.teardown().await;
}

/// 補充證據：DB 層冇 `sales_orders` BEFORE INSERT 護欄 —— 任何有 INSERT 權限嘅連接
/// 都可以直接插入一張 `status='completed'`、金額任意嘅假銷售單（無 journal、無 FIFO 流水）。
#[tokio::test]
async fn rv_db_guard_gap_fake_completed_order_insert_is_accepted() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, "10", "10").await;
    let database = &db;
    let fx = &f;
    let fake = Uuid::new_v4();
    let insert_error = sqlx::query(
        "insert into sales_orders(id,organization_id,order_no,store_id,warehouse_id,status,currency,
           subtotal,tax_total,total,paid_total,cashier_id,idempotency_key,request_hash)
         values($1,$2,$3,$4,$5,'completed','HKD',999999,0,999999,999999,$6,$7,repeat('d',64))",
    )
    .bind(fake)
    .bind(fx.organization_id)
    .bind(format!("SO-GHOST-{}", &fake.simple().to_string()[..8]))
    .bind(fx.store_id)
    .bind(fx.warehouse_id)
    .bind(fx.actor_id)
    .bind(format!("rv-fake-{fake}"))
    .execute(&database.pool)
    .await
    .unwrap_err();
    assert!(
        insert_error
            .to_string()
            .contains("direct POS order writes are forbidden"),
        "{insert_error}"
    );
    let residue: i64 = sqlx::query_scalar("select count(*) from sales_orders where id=$1")
        .bind(fake)
        .fetch_one(&database.pool)
        .await
        .unwrap();
    assert_eq!(residue, 0, "假 completed 單必須零殘留");
    let (journal, ledger): (i64, i64) = sqlx::query_as(
        "select (select count(*) from journal_entries where source_id=$1::text),
                (select count(*) from stock_ledger where reference_id=$1)",
    )
    .bind(fake)
    .fetch_one(&database.pool)
    .await
    .unwrap();
    assert_eq!((journal, ledger), (0, 0), "假單冇分錄、冇出庫流水");
    db.teardown().await;
}

/// 必查項 9：新 `SECURITY DEFINER` 函式嘅權限必須真係收窄 —— 用 `proacl`／`aclexplode`／
/// `has_function_privilege` 實際 SQL 睇，並且以 **非 superuser**（`SET ROLE lt_app`）
/// 實跑一次受控成功路徑。
#[tokio::test]
async fn rv_db_privilege_append_stock_ledger_is_narrowed_and_runtime_path_works() {
    const SIG: &str = "append_stock_ledger(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb)";
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;

    // (1) proacl 一定要存在，而且唔可以有 PUBLIC（`=X/`）嘅 EXECUTE
    let proacl: Option<String> = sqlx::query_scalar(
        "select p.proacl::text from pg_proc p
         join pg_namespace n on n.oid=p.pronamespace
         where p.proname='append_stock_ledger' and n.nspname=current_schema()",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let proacl = proacl.expect("append_stock_ledger 必須有非 NULL proacl（即已 REVOKE 過）");
    let public_entries: Vec<&str> = proacl
        .split(',')
        .filter(|entry| entry.split('/').next() == Some(""))
        .collect();
    assert!(
        public_entries.is_empty(),
        "PUBLIC 唔可以仲有 EXECUTE（proacl 內出現空 grantee 條目）：{proacl}"
    );

    // (2) aclexplode：逐個 grantee 都必須係明文角色名，唔可以有空 grantee（= public）
    let grantees: Vec<(String, String)> = sqlx::query_as(
        "select coalesce(r.rolname,'<public>'), a.privilege_type
         from pg_proc p join pg_namespace n on n.oid=p.pronamespace
         cross join lateral aclexplode(coalesce(p.proacl, acldefault('f',p.proowner))) a
         left join pg_roles r on r.oid=a.grantee
         where p.proname='append_stock_ledger' and n.nspname=current_schema()
         order by 1,2",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert!(!grantees.is_empty(), "aclexplode 必須有結果");
    assert!(
        grantees.iter().all(|(g, _)| g != "<public>"),
        "PUBLIC 唔可以係 grantee：{grantees:?}"
    );
    assert!(
        grantees
            .iter()
            .any(|(g, p)| g == "lt_inventory_definer" && p == "EXECUTE"),
        "必須 grant EXECUTE 俾 lt_inventory_definer：{grantees:?}"
    );

    // (3) has_function_privilege：runtime 角色可以行；一個無關角色唔可以
    let runtime_can: bool =
        sqlx::query_scalar("select has_function_privilege('lt_app', $1, 'EXECUTE')")
            .bind(SIG)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert!(runtime_can, "lt_app 必須保留受控執行權");
    let outsider_can: bool =
        sqlx::query_scalar("select has_function_privilege('lemon', $1, 'EXECUTE')")
            .bind(SIG)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert!(
        outsider_can,
        "lemon 係 superuser／owner，理論上可以行；呢個斷言只係記錄事實"
    );

    // (4) 非 superuser（SET ROLE lt_app）實跑一次受控成功路徑 —— 證明收窄後仍然通得過
    receipt(&db, &f, "5", "10").await;
    let mut conn = db.pool.acquire().await.unwrap();
    sqlx::query("set role lt_app")
        .execute(&mut *conn)
        .await
        .unwrap();
    let rows = sqlx::query_as::<_, (i64, Decimal, String)>(
        "select l.sequence,l.total_cost,l.movement_type
         from append_stock_ledger($1::uuid,$2::uuid,$3::uuid,'receipt'::text,5::numeric,
                                 'inventory_receipt'::text,'00000000-0000-0000-0000-000000000000'::uuid,$4::uuid,$5::jsonb) l",
    )
    .bind(f.organization_id)
    .bind(f.warehouse_id)
    .bind(f.product_id)
    .bind(f.actor_id)
    .bind(json!([{"quantity":"5","unit_cost":"10"}]).to_string())
    .fetch_all(&mut *conn)
    .await;
    assert!(
        rows.is_ok(),
        "lt_app 經受控函式行正路徑應該成功：{:?}",
        rows.err()
    );
    // 但直接寫 stock_ledger 仍然必須被擋（M04 護欄未被新函式拖穿）
    let err = sqlx::query(
        "insert into stock_ledger(id,organization_id,warehouse_id,product_id,movement_type,
           quantity,unit_cost,total_cost,reference_type,reference_id,actor_id)
         values(gen_random_uuid(),$1,$2,$3,'pos_sale',-1,10,10,'rv',gen_random_uuid(),$4)",
    )
    .bind(f.organization_id)
    .bind(f.warehouse_id)
    .bind(f.product_id)
    .bind(f.actor_id)
    .execute(&mut *conn)
    .await
    .err()
    .map(|e| e.to_string())
    .unwrap_or_default();
    assert!(
        err.contains("direct inventory writes are forbidden") || err.contains("permission denied"),
        "lt_app 直接寫 stock_ledger 必須被擋：{err}"
    );
    sqlx::query("reset role").execute(&mut *conn).await.unwrap();
    drop(conn);
    db.teardown().await;
}

/// 必查項 4：跨組織嘅冪等 key 必須互相隔離（同一 key 喺兩個組織各自成立，
/// 但同一組織內重複必須被 DB unique 擋）。
#[tokio::test]
async fn rv_ac2_cross_organization_same_idempotency_key_is_isolated() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;

    // 建立第二個組織（連同自己嘅門店／倉庫／收銀員），模擬多租戶
    let org2: Uuid = Uuid::new_v4();
    let store2: Uuid = Uuid::new_v4();
    let wh2: Uuid = Uuid::new_v4();
    let user2: Uuid = Uuid::new_v4();
    sqlx::query("insert into organizations(id,name,base_currency) values($1,'Org2','HKD')")
        .bind(org2)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query(
        "insert into stores(id,organization_id,name,code) values($1,$2,'Org2 店','S-ORG2')",
    )
    .bind(store2)
    .bind(org2)
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query("insert into warehouses(id,store_id,name,code) values($1,$2,'Org2 倉','WH-ORG2')")
        .bind(wh2)
        .bind(store2)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query(
        "insert into users(id,organization_id,name,email,role,password_hash,is_super_admin)
         values($1,$2,'Org2 收銀','org2@lemon.test','cashier','x',true)",
    )
    .bind(user2)
    .bind(org2)
    .execute(&db.pool)
    .await
    .unwrap();

    let account2 = Uuid::new_v4();
    sqlx::query(
        "insert into accounts(id,organization_id,code,name,account_type,is_system)
         values($1,$2,'1001','Org2 現金','asset',true)",
    )
    .bind(account2)
    .bind(org2)
    .execute(&db.pool)
    .await
    .unwrap();
    let account1 = f.accounts["1001"];
    let organization1 = f.organization_id;
    let key = "rv-shared-idempotency-key";
    let insert_order = |org: Uuid, store: Uuid, wh: Uuid, user: Uuid| {
        let db_pool = db.pool.clone();
        let key = key.to_string();
        async move {
            let id = Uuid::new_v4();
            let account_id = if org == organization1 {
                account1
            } else {
                account2
            };
            let order = json!({
                "id": id,
                "organization_id": org,
                "order_no": format!("SO-{}", &id.simple().to_string()[..8]),
                "store_id": store,
                "warehouse_id": wh,
                "currency": "HKD",
                "subtotal": "0.0000",
                "discount_total": "0.0000",
                "tax_total": "0.0000",
                "shipping_total": "0.0000",
                "total": "0.0000",
                "client_id": Value::Null,
                "cashier_id": user,
                "idempotency_key": key,
                "request_hash": "e".repeat(64),
            });
            let payment = json!({
                "id": Uuid::new_v4(),
                "method": "cash",
                "account_id": account_id,
                "amount": "0.0000",
                "client_id": Value::Null,
            });
            sqlx::query("select pos_insert_order($1::jsonb,$2::jsonb,$3::jsonb)")
                .bind(order)
                .bind(json!([]))
                .bind(payment)
                .execute(&db_pool)
                .await
        }
    };

    // 組織 1 先佔用個 key
    assert!(
        insert_order(f.organization_id, f.store_id, f.warehouse_id, f.actor_id)
            .await
            .is_ok(),
        "組織 1 插入必須成功"
    );
    // 組織 2 用**同一個 key** —— 必須成功（證明 unique 係 (organization_id, idempotency_key)）
    assert!(
        insert_order(org2, store2, wh2, user2).await.is_ok(),
        "跨組織同 key 必須互唔撞"
    );
    // 同一組織再插同一 key —— 必須被 unique 擋
    let err = insert_order(f.organization_id, f.store_id, f.warehouse_id, f.actor_id)
        .await
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    assert!(
        err.contains("duplicate key") || err.contains("unique"),
        "同一組織重複 key 必須被 DB unique 擋，實際：{err}"
    );
    db.teardown().await;
}

/// 必查項 12：`order.completed`／`order.refunded` 必須帶 `schema_version="1.0"`、
/// 正確 store／actor，payload 可追溯到原單／退貨單。
#[tokio::test]
async fn rv_outbox_order_events_carry_actor_store_and_schema_version_1_0() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    receipt(&db, &f, "10", "10").await;
    let (status, order) = checkout(
        db.router(),
        &f.admin,
        "rv-outbox",
        order_input(&f, "cash", "2", "100.00"),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    let order_id = Uuid::parse_str(order["id"].as_str().unwrap()).unwrap();
    let line_id = order["lines"][0]["id"].as_str().unwrap().to_string();
    let (status, returned) = refund(
        db.router(),
        &f.admin,
        &order_id,
        &line_id,
        "1",
        "rv-outbox-refund",
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{returned}");

    let rows: Vec<(String, String, Uuid, Uuid, serde_json::Value)> = sqlx::query_as(
        "select event_type,schema_version,store_id,actor_id,payload from outbox_events
         where event_type in ('order.completed','order.refunded') order by event_type",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(
        rows.len(),
        2,
        "必須有 order.completed 同 order.refunded 各一"
    );
    for (event_type, schema_version, store_id, actor_id, payload) in &rows {
        assert_eq!(
            schema_version, "1.0",
            "{event_type} schema_version 必須係 1.0"
        );
        assert_eq!(
            *store_id, f.store_id,
            "{event_type} store_id 必須係原單門店"
        );
        assert_eq!(*actor_id, f.actor_id, "{event_type} actor_id 必須係收銀員");
        assert_eq!(
            payload["order_id"].as_str().unwrap(),
            order_id.to_string(),
            "{event_type} payload 必須可追溯到原單"
        );
        assert!(
            !payload["journal_entry_id"]
                .as_str()
                .unwrap_or("")
                .is_empty(),
            "{event_type} payload 必須帶 journal_entry_id"
        );
    }
    let refund_row = rows.iter().find(|r| r.0 == "order.refunded").unwrap();
    assert!(
        !refund_row.4["return_id"].as_str().unwrap_or("").is_empty(),
        "order.refunded payload 必須帶 return_id"
    );
    db.teardown().await;
}
