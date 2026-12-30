//! M00-US-011 review hardening：受控通道 reference／COMMIT 不變式與 allocations 不可變。

mod common;

use std::str::FromStr;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use rust_decimal::Decimal;
use serde_json::{json, Value};
use uuid::Uuid;

const PASSWORD: &str = "Str0ng-Passw0rd!2026";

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
    warehouse_id: Uuid,
    product_id: Uuid,
}

async fn fixture(db: &common::TestDb) -> Fixture {
    let (status, body) = common::send_json(
        db.router(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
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
        Some(json!({"sku":"RV-FIX-P1","barcode":"RV-FIX-P1-BAR","name":"Review hardening product","price":"10","currency":"HKD","unit":"件","custom_fields":{}})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{product}");
    let ids: (Uuid, Uuid, Uuid) = sqlx::query_as("select o.id,w.id,u.id from organizations o join stores s on s.organization_id=o.id join warehouses w on w.store_id=s.id join users u on u.organization_id=o.id where u.is_super_admin limit 1")
        .fetch_one(&db.pool).await.unwrap();
    Fixture {
        admin,
        actor_id: ids.2,
        organization_id: ids.0,
        warehouse_id: ids.1,
        product_id: Uuid::parse_str(product["id"].as_str().unwrap()).unwrap(),
    }
}

async fn supplier(db: &common::TestDb, f: &Fixture) -> Uuid {
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/purchasing/suppliers",
        Some(&f.admin),
        None,
        Some(json!({"code":"RV-FIX-SUP","name":"Review supplier","contact_name":"R","phone":"1","payment_terms":"NET30"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    Uuid::parse_str(body["id"].as_str().unwrap()).unwrap()
}

async fn purchase(
    db: &common::TestDb,
    f: &Fixture,
    supplier_id: Uuid,
    quantity: &str,
    unit_cost: &str,
    key: &str,
) -> Value {
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/purchasing/purchase-orders",
        Some(&f.admin),
        Some(key),
        Some(json!({"supplier_id":supplier_id,"warehouse_id":f.warehouse_id,"currency":"HKD","paid_method":"payable","lines":[{"product_id":f.product_id,"quantity":quantity,"unit_cost":unit_cost}]})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body
}

async fn purchase_return(
    db: &common::TestDb,
    f: &Fixture,
    order: &Value,
    quantity: &str,
    key: &str,
) -> Value {
    let order_id = order["id"].as_str().unwrap();
    let line_id = order["lines"][0]["id"].as_str().unwrap();
    let (status, body) = call(
        db.router(),
        "POST",
        &format!("/api/v1/purchasing/purchase-orders/{order_id}/returns"),
        Some(&f.admin),
        Some(key),
        Some(json!({"lines":[{"original_line_id":line_id,"quantity":quantity}]})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body
}

async fn residue(db: &common::TestDb) -> (i64, i64, i64, i64, i64, i64, i64) {
    sqlx::query_as("select (select count(*) from stock_ledger),(select count(*) from fifo_cost_layers),(select count(*) from purchase_orders),(select count(*) from purchase_order_lines),(select count(*) from purchase_returns),(select count(*) from journal_entries),(select count(*) from journal_lines)")
        .fetch_one(&db.pool).await.unwrap()
}

async fn purchase_return_effects(
    db: &common::TestDb,
    product_id: Uuid,
) -> (i64, i64, i64, i64, Decimal, Decimal) {
    sqlx::query_as("select (select count(*) from stock_ledger),(select count(*) from fifo_cost_layers),(select count(*) from purchase_return_lines),(select count(*) from outbox_events),coalesce((select remaining_qty from fifo_cost_layers where product_id=$1),0)::numeric,coalesce((select remaining_value from fifo_cost_layers where product_id=$1),0)::numeric")
        .bind(product_id).fetch_one(&db.pool).await.unwrap()
}

#[tokio::test]
async fn m09_f_high1_runtime_fake_references_and_commit_bypass_leave_zero_residue() {
    // Given 一張真 PO 及原 FIFO 層；When runtime 用假 reference／只有 pending 單據寫雙帳本。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let supplier_id = supplier(&db, &f).await;
    let order = purchase(&db, &f, supplier_id, "3", "7.7777", "high1-base").await;
    let order_id = Uuid::parse_str(order["id"].as_str().unwrap()).unwrap();
    let layer_id: Uuid = sqlx::query_scalar("select id from fifo_cost_layers where product_id=$1")
        .bind(f.product_id)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let before = residue(&db).await;
    let mut conn = db.pool.acquire().await.unwrap();
    sqlx::query("set session authorization lt_app")
        .execute(&mut *conn)
        .await
        .unwrap();

    let fake_receipt = sqlx::query("select * from append_stock_ledger($1,$2,$3,'receipt',5,'inventory_receipt',$4,$5,$6::jsonb)")
        .bind(f.organization_id).bind(f.warehouse_id).bind(f.product_id).bind(Uuid::new_v4()).bind(f.actor_id)
        .bind(json!([{"quantity":"5","unit_cost":"5"}]))
        .execute(&mut *conn).await.unwrap_err();
    eprintln!("F_HIGH1_M04_FAKE_RECEIPT ERROR: {fake_receipt}");
    assert!(
        fake_receipt.to_string().contains("reference"),
        "{fake_receipt}"
    );
    let fake_issue = sqlx::query("select * from append_stock_ledger($1,$2,$3,'issue',-1,'inventory_issue',$4,$5,'[]'::jsonb)")
        .bind(f.organization_id).bind(f.warehouse_id).bind(f.product_id).bind(Uuid::new_v4()).bind(f.actor_id)
        .execute(&mut *conn).await.unwrap_err();
    eprintln!("F_HIGH1_M04_FAKE_ISSUE ERROR: {fake_issue}");
    assert!(fake_issue.to_string().contains("reference"), "{fake_issue}");
    let fake_return =
        sqlx::query("select * from append_purchase_return($1,$2,$3,$4,-1,$5,$6,$7::jsonb)")
            .bind(f.organization_id)
            .bind(f.warehouse_id)
            .bind(f.product_id)
            .bind(order_id)
            .bind(Uuid::new_v4())
            .bind(f.actor_id)
            .bind(json!([{"layer_id":layer_id,"quantity":"1"}]))
            .execute(&mut *conn)
            .await
            .unwrap_err();
    eprintln!("F_HIGH1_PURCHASE_FAKE_RETURN ERROR: {fake_return}");
    assert!(
        fake_return.to_string().contains("purchase return"),
        "{fake_return}"
    );

    let fake_journal = sqlx::query("select append_journal($1,$2,current_date,'fake','purchase_receipt',$3,'HKD',null,null,$4,$5,$6::jsonb,null)")
        .bind(f.organization_id).bind(f.actor_id).bind(Uuid::new_v4().to_string())
        .bind(format!("fake-journal-{}",Uuid::new_v4())).bind("x".repeat(64))
        .bind(json!([{"account_code":"1201","side":"debit","amount":"5.0000"},{"account_code":"1002","side":"credit","amount":"5.0000"}]))
        .execute(&mut *conn).await.unwrap_err();
    eprintln!("F_HIGH1_FAKE_JOURNAL ERROR: {fake_journal}");
    assert!(
        fake_journal.to_string().contains("reference")
            || fake_journal.to_string().contains("document"),
        "{fake_journal}"
    );
    assert_eq!(residue(&db).await, before, "fake reference 不可改任何帳表");

    // 即使先造一張合法 pending return，未經 M05／complete 亦不准在 COMMIT 留下貨流。
    sqlx::query("begin").execute(&mut *conn).await.unwrap();
    let return_id = Uuid::new_v4();
    sqlx::query("select purchasing_insert_return($1::jsonb,$2::jsonb)")
        .bind(json!({"id":return_id,"organization_id":f.organization_id,"return_no":"PR-COMMIT-BYPASS","original_po_id":order_id,"total_cost":"7.7777","idempotency_key":"commit-bypass","request_hash":"x".repeat(64),"actor_id":f.actor_id}))
        .bind(json!([{"id":Uuid::new_v4(),"original_line_id":order["lines"][0]["id"],"quantity":"1","unit_cost":"7.7777","line_cost":"7.7777","fifo_allocations":[{"layer_id":layer_id,"quantity":"1","unit_cost":"7.7777","cost":"7.7777"}]}]))
        .execute(&mut *conn).await.unwrap();
    sqlx::query("select * from append_purchase_return($1,$2,$3,$4,-1,$5,$6,$7::jsonb)")
        .bind(f.organization_id)
        .bind(f.warehouse_id)
        .bind(f.product_id)
        .bind(order_id)
        .bind(return_id)
        .bind(f.actor_id)
        .bind(json!([{"layer_id":layer_id,"quantity":"1"}]))
        .execute(&mut *conn)
        .await
        .unwrap();
    let commit_error = sqlx::query("commit").execute(&mut *conn).await.unwrap_err();
    eprintln!("F_HIGH1_PENDING_COMMIT ERROR: {commit_error}");
    assert!(
        commit_error.to_string().contains("journal")
            || commit_error.to_string().contains("document"),
        "{commit_error}"
    );
    sqlx::query("rollback").execute(&mut *conn).await.unwrap();
    sqlx::query("reset session authorization")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    assert_eq!(
        residue(&db).await,
        before,
        "pending document COMMIT bypass 必須全回滾"
    );
    db.teardown().await;
}

#[tokio::test]
async fn m09_f_high2_runtime_cannot_self_issue_movement_credentials() {
    // Given 一個空的測試 schema；When runtime 自簽 marker 或帶隨機 reference 入帳；Then 全部拒絕且零殘留。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let marker_id = Uuid::new_v4();
    let marker = json!({"id":marker_id,"organization_id":f.organization_id,"movement_type":"receipt","warehouse_id":f.warehouse_id,"product_id":f.product_id,"quantity":"10","unit_cost":"1","actor_id":f.actor_id});
    let mut conn = db.pool.acquire().await.unwrap();
    sqlx::query("set session authorization lt_app")
        .execute(&mut *conn)
        .await
        .unwrap();
    let register = sqlx::query("select register_inventory_movement($1::jsonb)")
        .bind(&marker)
        .execute(&mut *conn)
        .await
        .unwrap_err();
    eprintln!("F_HIGH2_SELF_REGISTER ERROR: {register}");
    assert!(
        register.to_string().contains("permission denied"),
        "{register}"
    );
    let direct_marker = sqlx::query("insert into inventory_movement_documents(id,organization_id,movement_type,warehouse_id,product_id,quantity,unit_cost,actor_id) values($1,$2,'receipt',$3,$4,10,1,$5)")
        .bind(marker_id).bind(f.organization_id).bind(f.warehouse_id).bind(f.product_id).bind(f.actor_id)
        .execute(&mut *conn).await.unwrap_err();
    eprintln!("F_HIGH2_DIRECT_MARKER ERROR: {direct_marker}");
    let random_ledger = sqlx::query("select * from append_stock_ledger($1,$2,$3,'receipt',10,'inventory_receipt',$4,$5,$6::jsonb)")
        .bind(f.organization_id).bind(f.warehouse_id).bind(f.product_id).bind(marker_id).bind(f.actor_id)
        .bind(json!([{"quantity":"10","unit_cost":"1"}]))
        .execute(&mut *conn).await.unwrap_err();
    eprintln!("F_HIGH2_RANDOM_REFERENCE ERROR: {random_ledger}");
    assert!(
        random_ledger.to_string().contains("reference"),
        "{random_ledger}"
    );
    let privileges: (bool, bool) = sqlx::query_as("select has_function_privilege('lt_app','register_inventory_movement(jsonb)','execute'),has_function_privilege('public','register_inventory_movement(jsonb)','execute')")
        .fetch_one(&mut *conn).await.unwrap();
    assert_eq!(privileges, (false, false));
    sqlx::query("reset session authorization")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    let residue: (i64, i64, i64, i64, i64) = sqlx::query_as("select (select count(*) from inventory_movement_documents),(select count(*) from stock_ledger),(select count(*) from fifo_cost_layers),(select count(*) from journal_entries),(select count(*) from journal_lines)")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(residue, (0, 0, 0, 0, 0));
    let (status, normal) = call(
        db.router(),
        "POST",
        "/api/v1/inventory/receipts",
        Some(&f.admin),
        None,
        Some(json!({"warehouse_id":f.warehouse_id,"product_id":f.product_id,"quantity":"2","unit_cost":"3"})),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "正路入庫不可被新護壁誤擋：{normal}"
    );
    let internally_issued: i64 = sqlx::query_scalar("select count(*) from inventory_movement_documents where issued_by='append_stock_ledger' and ledger_id is not null")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(
        internally_issued, 1,
        "marker 必須由內部簽發並綁定實際 ledger 才可 COMMIT"
    );
    db.teardown().await;
}

#[tokio::test]
async fn m09_f_med1_completed_allocations_and_cross_org_updates_are_rejected() {
    // Given 已完成退貨；When 直改、舊函式或跨組織函式改 allocations；Then 全部 raise 且原值不變。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let supplier_id = supplier(&db, &f).await;
    let order = purchase(&db, &f, supplier_id, "2", "20", "med1-base").await;
    let returned = purchase_return(&db, &f, &order, "1", "med1-return").await;
    let line_id = returned["lines"][0]["id"].as_str().unwrap();
    let before: Value =
        sqlx::query_scalar("select fifo_allocations from purchase_return_lines where id=$1::uuid")
            .bind(line_id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let garbage =
        json!([{"layer_id":Uuid::nil(),"quantity":"999","unit_cost":"8888","cost":"8888"}]);
    let direct = sqlx::query(
        "update purchase_return_lines set fifo_allocations=$2::jsonb where id=$1::uuid",
    )
    .bind(line_id)
    .bind(&garbage)
    .execute(&db.pool)
    .await
    .unwrap_err();
    eprintln!("F_MED1_DIRECT_UPDATE ERROR: {direct}");
    assert!(
        direct.to_string().contains("immutable") || direct.to_string().contains("forbidden"),
        "{direct}"
    );
    let mut conn = db.pool.acquire().await.unwrap();
    sqlx::query("set role lt_purchasing_definer")
        .execute(&mut *conn)
        .await
        .unwrap();
    let controlled_direct = sqlx::query(
        "update purchase_return_lines set fifo_allocations=$2::jsonb where id=$1::uuid",
    )
    .bind(line_id)
    .bind(&garbage)
    .execute(&mut *conn)
    .await
    .unwrap_err();
    eprintln!("F_MED1_CONTROLLED_DIRECT_UPDATE ERROR: {controlled_direct}");
    assert!(
        controlled_direct
            .to_string()
            .contains("completed purchase return FIFO allocations are immutable"),
        "{controlled_direct}"
    );
    sqlx::query("reset role").execute(&mut *conn).await.unwrap();
    sqlx::query("set session authorization lt_app")
        .execute(&mut *conn)
        .await
        .unwrap();
    let old_signature = sqlx::query("select purchasing_set_return_allocations($1::uuid,$2::jsonb)")
        .bind(line_id)
        .bind(&garbage)
        .execute(&mut *conn)
        .await
        .unwrap_err();
    eprintln!("F_MED1_OLD_SIGNATURE ERROR: {old_signature}");
    assert!(
        old_signature.to_string().contains("permission denied"),
        "{old_signature}"
    );
    let wrong_state =
        sqlx::query("select purchasing_set_return_allocations($1,$2::uuid,$3::jsonb)")
            .bind(f.organization_id)
            .bind(line_id)
            .bind(&garbage)
            .execute(&mut *conn)
            .await
            .unwrap_err();
    eprintln!("F04_COMPLETED_ALLOCATIONS ERROR: {wrong_state}");
    assert!(
        wrong_state.to_string().contains("immutable"),
        "{wrong_state}"
    );
    let cross_org = sqlx::query("select purchasing_set_return_allocations($1,$2::uuid,$3::jsonb)")
        .bind(Uuid::new_v4())
        .bind(line_id)
        .bind(&garbage)
        .execute(&mut *conn)
        .await
        .unwrap_err();
    eprintln!("F_MED1_CROSS_ORG ERROR: {cross_org}");
    assert!(
        cross_org.to_string().contains("organization") || cross_org.to_string().contains("pending"),
        "{cross_org}"
    );
    sqlx::query("reset session authorization")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    let after: Value =
        sqlx::query_scalar("select fifo_allocations from purchase_return_lines where id=$1::uuid")
            .bind(line_id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(after, before, "已完成退貨 allocations 不可被篡改");
    db.teardown().await;
}

#[tokio::test]
async fn m09_f02_runtime_return_reference_is_pending_and_org_scoped() {
    // Given 真 PO／FIFO 層；When lt_app 用不存在、跨 org、已完成 reference；Then 函式入口即拒且零殘留。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let supplier_id = supplier(&db, &f).await;
    let order = purchase(&db, &f, supplier_id, "3", "7.7777", "f02-base").await;
    let order_id = Uuid::parse_str(order["id"].as_str().unwrap()).unwrap();
    let layer_id: Uuid = sqlx::query_scalar("select id from fifo_cost_layers where product_id=$1")
        .bind(f.product_id)
        .fetch_one(&db.pool)
        .await
        .unwrap();

    let other_org = Uuid::new_v4();
    sqlx::query(
        "insert into organizations(id,name,base_currency) values($1,'F02 other org','HKD')",
    )
    .bind(other_org)
    .execute(&db.pool)
    .await
    .unwrap();
    let other_org_return = Uuid::new_v4();
    let mut owner = db.pool.acquire().await.unwrap();
    sqlx::query("set role lt_purchasing_definer")
        .execute(&mut *owner)
        .await
        .unwrap();
    sqlx::query("insert into purchase_returns(id,organization_id,return_no,original_po_id,status,idempotency_key,request_hash,total_cost,actor_id) values($1,$2,'PR-F02-OTHER',$3,'pending','f02-other',repeat('x',64),7.7777,$4)")
        .bind(other_org_return)
        .bind(other_org)
        .bind(order_id)
        .bind(f.actor_id)
        .execute(&mut *owner)
        .await
        .unwrap();
    sqlx::query("reset role")
        .execute(&mut *owner)
        .await
        .unwrap();
    drop(owner);

    let before = purchase_return_effects(&db, f.product_id).await;
    let mut conn = db.pool.acquire().await.unwrap();
    sqlx::query("set session authorization lt_app")
        .execute(&mut *conn)
        .await
        .unwrap();
    for (label, reference) in [
        ("F02_MISSING_REFERENCE", Uuid::new_v4()),
        ("F02_CROSS_ORG_REFERENCE", other_org_return),
    ] {
        let error =
            sqlx::query("select * from append_purchase_return($1,$2,$3,$4,-1,$5,$6,$7::jsonb)")
                .bind(f.organization_id)
                .bind(f.warehouse_id)
                .bind(f.product_id)
                .bind(order_id)
                .bind(reference)
                .bind(f.actor_id)
                .bind(json!([{"layer_id":layer_id,"quantity":"1"}]))
                .execute(&mut *conn)
                .await
                .unwrap_err();
        eprintln!("{label} ERROR: {error}");
        assert!(
            error
                .to_string()
                .contains("purchase return reference must be a pending return in organization"),
            "{error}"
        );
        assert_eq!(
            purchase_return_effects(&db, f.product_id).await,
            before,
            "{label}: stock_ledger／FIFO／return allocations／outbox 必須零殘留"
        );
    }

    // When lt_app 依 repository 順序先建 pending return；Then append 與 allocations 正路照綠，rollback 後無殘留。
    let pending_return = Uuid::new_v4();
    let pending_line = Uuid::new_v4();
    sqlx::query("begin").execute(&mut *conn).await.unwrap();
    sqlx::query("select purchasing_insert_return($1::jsonb,$2::jsonb)")
        .bind(json!({"id":pending_return,"organization_id":f.organization_id,"return_no":"PR-F02-RUNTIME","original_po_id":order_id,"total_cost":"7.7777","idempotency_key":"f02-runtime","request_hash":"x".repeat(64),"actor_id":f.actor_id}))
        .bind(json!([{"id":pending_line,"original_line_id":order["lines"][0]["id"],"quantity":"1","unit_cost":"7.7777","line_cost":"7.7777","fifo_allocations":[{"layer_id":layer_id,"quantity":"1","unit_cost":"7.7777","cost":"7.7777"}]}]))
        .execute(&mut *conn)
        .await
        .unwrap();
    let appended: (Uuid, Decimal, Value) =
        sqlx::query_as("select * from append_purchase_return($1,$2,$3,$4,-1,$5,$6,$7::jsonb)")
            .bind(f.organization_id)
            .bind(f.warehouse_id)
            .bind(f.product_id)
            .bind(order_id)
            .bind(pending_return)
            .bind(f.actor_id)
            .bind(json!([{"layer_id":layer_id,"quantity":"1"}]))
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    assert_eq!(appended.1, Decimal::from_str("7.7777").unwrap());
    sqlx::query("select purchasing_set_return_allocations($1,$2,$3::jsonb)")
        .bind(f.organization_id)
        .bind(pending_line)
        .bind(&appended.2)
        .execute(&mut *conn)
        .await
        .unwrap();
    let pending_effects: (i64, i64, Decimal, i64) = sqlx::query_as("select (select count(*) from stock_ledger where reference_id=$1),(select count(*) from purchase_return_lines where return_id=$1),(select remaining_qty from fifo_cost_layers where id=$2),(select count(*) from outbox_events where payload->>'reference_id'=$1::text)")
        .bind(pending_return)
        .bind(layer_id)
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(pending_effects.0, 1);
    assert_eq!(pending_effects.1, 1);
    assert_eq!(pending_effects.2, Decimal::from_str("2").unwrap());
    assert_eq!(pending_effects.3, 1);
    sqlx::query("rollback").execute(&mut *conn).await.unwrap();
    sqlx::query("reset session authorization")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    assert_eq!(purchase_return_effects(&db, f.product_id).await, before);

    // 正路 API 完成退貨，FIFO／分錄成本維持原值；完成後同一 reference 不得重用作新 ledger。
    let returned = purchase_return(&db, &f, &order, "1", "f02-normal-return").await;
    assert_eq!(returned["total_cost"], "7.7777");
    let normal: (Decimal, Decimal, Decimal, i64) = sqlx::query_as("select l.total_cost,f.remaining_qty,f.remaining_value,(select count(*) from journal_lines jl join journal_entries je on je.id=jl.entry_id where je.source_type='purchase_return' and je.source_id=$1::text) from stock_ledger l join fifo_cost_layers f on f.product_id=l.product_id where l.reference_type='purchase_return' and l.reference_id=$1")
        .bind(Uuid::parse_str(returned["id"].as_str().unwrap()).unwrap())
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(normal.0, Decimal::from_str("7.7777").unwrap());
    assert_eq!(normal.1, Decimal::from_str("2").unwrap());
    assert_eq!(normal.2, Decimal::from_str("15.5554").unwrap());
    assert_eq!(normal.3, 2);

    let completed_before = purchase_return_effects(&db, f.product_id).await;
    let completed_id = Uuid::parse_str(returned["id"].as_str().unwrap()).unwrap();
    let mut conn = db.pool.acquire().await.unwrap();
    sqlx::query("set session authorization lt_app")
        .execute(&mut *conn)
        .await
        .unwrap();
    let completed_error =
        sqlx::query("select * from append_purchase_return($1,$2,$3,$4,-1,$5,$6,$7::jsonb)")
            .bind(f.organization_id)
            .bind(f.warehouse_id)
            .bind(f.product_id)
            .bind(order_id)
            .bind(completed_id)
            .bind(f.actor_id)
            .bind(json!([{"layer_id":layer_id,"quantity":"1"}]))
            .execute(&mut *conn)
            .await
            .unwrap_err();
    eprintln!("F02_COMPLETED_REFERENCE ERROR: {completed_error}");
    assert!(
        completed_error
            .to_string()
            .contains("purchase return reference must be a pending return in organization"),
        "{completed_error}"
    );
    sqlx::query("reset session authorization")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    assert_eq!(
        purchase_return_effects(&db, f.product_id).await,
        completed_before
    );
    db.teardown().await;
}

#[tokio::test]
async fn m09_f03_runtime_supplier_organization_is_explicitly_checked() {
    // Given runtime identity；When org 不存在；Then 明確拒絕且無 supplier；正路同 org 建立照綠。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let mut conn = db.pool.acquire().await.unwrap();
    sqlx::query("set session authorization lt_app")
        .execute(&mut *conn)
        .await
        .unwrap();
    let missing_org = Uuid::new_v4();
    let missing_id = Uuid::new_v4();
    let error = sqlx::query("select purchasing_create_supplier($1::jsonb)")
        .bind(json!({"id":missing_id,"organization_id":missing_org,"code":"RV-F03-MISSING","name":"Missing org","contact_name":"R","phone":"1","payment_terms":"NET30"}))
        .execute(&mut *conn)
        .await
        .unwrap_err();
    eprintln!("F03_MISSING_ORG ERROR: {error}");
    assert!(
        error
            .to_string()
            .contains("supplier organization not found"),
        "{error}"
    );
    let residue: i64 = sqlx::query_scalar("select count(*) from suppliers where id=$1")
        .bind(missing_id)
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(residue, 0);

    let valid_id = Uuid::new_v4();
    sqlx::query("select purchasing_create_supplier($1::jsonb)")
        .bind(json!({"id":valid_id,"organization_id":f.organization_id,"code":"RV-F03-VALID","name":"Valid org","contact_name":"R","phone":"1","payment_terms":"NET30"}))
        .execute(&mut *conn)
        .await
        .unwrap();
    let valid_org: Uuid = sqlx::query_scalar("select organization_id from suppliers where id=$1")
        .bind(valid_id)
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(valid_org, f.organization_id);
    sqlx::query("reset session authorization")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    db.teardown().await;
}

#[tokio::test]
async fn m09_dod3_fractional_valuation_and_midpoint_ties_stay_exact() {
    // Given 3@0.1111 退 0.5，及 rounding tie 1.25×0.0002；Then 三方 half-away 與公式對帳一致。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let supplier_id = supplier(&db, &f).await;
    let order = purchase(&db, &f, supplier_id, "3", "0.1111", "fraction-base").await;
    let returned = purchase_return(&db, &f, &order, "0.5", "fraction-return").await;
    assert!(returned["total_cost"].is_string());
    let tie = purchase(&db, &f, supplier_id, "1.25", "0.0002", "midpoint-tie").await;
    assert_eq!(tie["total_cost"], "0.0003");
    let recon: (Decimal, Decimal, Decimal, Decimal, i64, i64) = sqlx::query_as("select coalesce((select sum(round(remaining_qty*unit_cost,4)) from fifo_cost_layers),0)::numeric(30,4),coalesce((select sum(case when l.side='debit' then l.amount else -l.amount end) from journal_lines l join accounts a on a.id=l.account_id where a.code='1201'),0)::numeric(30,4),coalesce((select sum(quantity) from warehouse_stock_balances),0)::numeric(30,4),coalesce((select sum(quantity) from stock_ledger),0)::numeric(30,4),(select count(*) from journal_entries e where (select coalesce(sum(case when side='debit' then amount else -amount end),0) from journal_lines where entry_id=e.id)<>0),(select count(*) from warehouse_stock_balances b full join (select warehouse_id,product_id,sum(quantity) q from stock_ledger group by warehouse_id,product_id) l using(warehouse_id,product_id) where b.quantity is distinct from coalesce(l.q,0))")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(
        recon.0, recon.1,
        "Σround(remaining_qty*unit_cost,4) == 1201"
    );
    assert_eq!(recon.2, recon.3, "全量 ledger == 結餘");
    assert_eq!((recon.4, recon.5), (0, 0), "journal 必平且結餘可重算");
    eprintln!("M09_FRACTIONAL_RECON fifo_formula={} account_1201={} balances={} signed_ledger={} unbalanced={} mismatch={}",recon.0,recon.1,recon.2,recon.3,recon.4,recon.5);
    let returned_decimal = Decimal::from_str(returned["total_cost"].as_str().unwrap()).unwrap();
    assert!(returned_decimal > Decimal::ZERO);
    db.teardown().await;
}
