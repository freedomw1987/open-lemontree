//! M08-1／M08-2 與 Audit DB owner 護欄實測。

mod common;
mod role_guard;

use std::collections::BTreeMap;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use uuid::Uuid;

const PASSWORD: &str = "Str0ng-Passw0rd!2026";

struct Fixture {
    app: Router,
    admin: String,
    organization_id: Uuid,
    store_id: Uuid,
    warehouse_id: Uuid,
    actor_id: Uuid,
    product_id: Uuid,
    client_id: Uuid,
    accounts: BTreeMap<String, Uuid>,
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
    let request = match body {
        Some(body) => builder
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };
    common::send_json(app, request).await
}

async fn fixture(db: &common::TestDb) -> Fixture {
    let app = db.router();
    let (status, setup) = common::send_json(
        app.clone(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{setup}");
    let (status, login) = call(
        app.clone(),
        "POST",
        "/api/v1/auth/login",
        None,
        None,
        Some(json!({"email":"admin@lemon.test","password":PASSWORD})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let admin = login["token"].as_str().unwrap().to_string();
    let (status, product) = call(app.clone(), "POST", "/api/v1/catalog/products", Some(&admin), None, Some(json!({
        "sku":"M08-HARD","barcode":"M08-HARD-BAR","name":"Hardening","price":"100","currency":"HKD","unit":"件","custom_fields":{}
    }))).await;
    assert_eq!(status, StatusCode::CREATED, "{product}");
    let (status, client) = call(
        app.clone(),
        "POST",
        "/api/v1/catalog/clients",
        Some(&admin),
        None,
        Some(json!({
            "code":"M08-C","name":"AR Client","custom_fields":{}
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{client}");
    let ids: (Uuid, Uuid, Uuid, Uuid) = sqlx::query_as("select o.id,s.id,w.id,u.id from organizations o join stores s on s.organization_id=o.id join warehouses w on w.store_id=s.id join users u on u.organization_id=o.id where u.is_super_admin limit 1").fetch_one(&db.pool).await.unwrap();
    let accounts: Vec<(String, Uuid)> = sqlx::query_as("select code,id from accounts")
        .fetch_all(&db.pool)
        .await
        .unwrap();
    let f = Fixture {
        app,
        admin,
        organization_id: ids.0,
        store_id: ids.1,
        warehouse_id: ids.2,
        actor_id: ids.3,
        product_id: Uuid::parse_str(product["id"].as_str().unwrap()).unwrap(),
        client_id: Uuid::parse_str(client["id"].as_str().unwrap()).unwrap(),
        accounts: accounts.into_iter().collect(),
    };
    let (status, receipt) = call(
        f.app.clone(),
        "POST",
        "/api/v1/inventory/receipts",
        Some(&f.admin),
        None,
        Some(json!({
            "warehouse_id":f.warehouse_id,"product_id":f.product_id,"quantity":"30","unit_cost":"10"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{receipt}");
    f
}

fn sale_input(f: &Fixture, method: &str) -> Value {
    let code = match method {
        "cash" => "1001",
        "bank" => "1002",
        _ => "1101",
    };
    json!({
        "store_id":f.store_id,"warehouse_id":f.warehouse_id,"currency":"HKD",
        "client_id":if method == "credit" { json!(f.client_id) } else { Value::Null },
        "lines":[{"product_id":f.product_id,"quantity":"2","unit_price":"100.00","discount_amount":"0"}],
        "payment":{"method":method,"account_id":f.accounts[code],"client_id":if method == "credit" { json!(f.client_id) } else { Value::Null }}
    })
}

#[tokio::test]
async fn m08_1_runtime_cannot_record_cash_sale_as_ar_and_three_methods_still_pass() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    for method in ["cash", "bank", "credit"] {
        let (status, order) = call(
            f.app.clone(),
            "POST",
            "/api/v1/pos/checkout",
            Some(&f.admin),
            Some(&format!("m08-normal-{method}")),
            Some(sale_input(&f, method)),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "normal {method}: {order}");
        let expected = match method {
            "cash" => "1001",
            "bank" => "1002",
            _ => "1101",
        };
        let debit: rust_decimal::Decimal = sqlx::query_scalar("select sum(l.amount) from journal_lines l join journal_entries e on e.id=l.entry_id join accounts a on a.id=l.account_id where e.id=$1 and a.code=$2 and l.side='debit'")
            .bind(Uuid::parse_str(order["journal_entry_id"].as_str().unwrap()).unwrap()).bind(expected).fetch_one(&db.pool).await.unwrap();
        assert_eq!(debit, rust_decimal::Decimal::new(200, 0));
    }

    // Given a genuine pending cash order, runtime forges its journal to 1101.
    let (status, pending) = call(
        f.app.clone(),
        "POST",
        "/api/v1/pos/orders",
        Some(&f.admin),
        Some("m08-forged-cash"),
        Some(sale_input(&f, "cash")),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{pending}");
    let order_id = Uuid::parse_str(pending["id"].as_str().unwrap()).unwrap();
    let mut conn = db.pool.acquire().await.unwrap();
    sqlx::query("set session authorization lt_app")
        .execute(&mut *conn)
        .await
        .unwrap();
    // M09 commit-time dual-write guard requires this intentionally incomplete fixture
    // to stay inside one transaction; the forged journal is rolled back below.
    sqlx::query("begin").execute(&mut *conn).await.unwrap();
    // 補齊合法 FIFO 與 COGS，確保之後唯一不合法點就係「現金單 → 1101」。
    let layer: (Uuid, rust_decimal::Decimal, chrono::DateTime<chrono::Utc>) = sqlx::query_as("select id,unit_cost,received_at from fifo_cost_layers where warehouse_id=$1 and product_id=$2 and remaining_qty>0 order by received_at,id limit 1")
        .bind(f.warehouse_id).bind(f.product_id).fetch_one(&mut *conn).await.unwrap();
    let layer_id = layer.0;
    let allocations = json!([{"layer_id":layer_id,"quantity":"2","unit_cost":layer.1,"cost":"20","received_at":layer.2}]);
    sqlx::query("select append_stock_ledger($1,$2,$3,'pos_sale',-2,'pos_sale',$4,$5,$6)")
        .bind(f.organization_id)
        .bind(f.warehouse_id)
        .bind(f.product_id)
        .bind(order_id)
        .bind(f.actor_id)
        .bind(&allocations)
        .execute(&mut *conn)
        .await
        .unwrap();
    let line_id = Uuid::parse_str(pending["lines"][0]["id"].as_str().unwrap()).unwrap();
    sqlx::query("select pos_set_sale_line_cogs($1,20,$2)")
        .bind(line_id)
        .bind(&allocations)
        .execute(&mut *conn)
        .await
        .unwrap();
    let journal_lines = json!([
        {"account_code":"1101","side":"debit","amount":"200","party_type":"client","party_id":f.client_id,"party_name":"AR Client"},
        {"account_code":"4001","side":"credit","amount":"200"},
        {"account_code":"5101","side":"debit","amount":"20"},
        {"account_code":"1201","side":"credit","amount":"20"}
    ]);
    let error = sqlx::query("select append_journal($1,$2,current_date,'forged cash as AR','pos_sale',$3,'HKD',null,null,$4,$5,$6,$7)")
        .bind(f.organization_id).bind(f.actor_id).bind(order_id.to_string()).bind("m08-forged-journal")
        .bind("a".repeat(64)).bind(journal_lines).bind(Option::<Uuid>::None)
        .execute(&mut *conn).await.unwrap_err();
    sqlx::query("rollback").execute(&mut *conn).await.unwrap();
    assert!(
        error
            .to_string()
            .contains("POS funding debit must use only payment account 1001"),
        "real DB error: {error}"
    );
    sqlx::query("reset session authorization")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    let status: String = sqlx::query_scalar("select status from sales_orders where id=$1")
        .bind(order_id)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(
        status, "pending",
        "forged completion must leave no completed sale"
    );
    let forged_journals: i64 =
        sqlx::query_scalar("select count(*) from journal_entries where source_id=$1")
            .bind(order_id.to_string())
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(
        forged_journals, 0,
        "forged journal must leave zero committed entries"
    );
    eprintln!("M08_1_RUNTIME_FORGED_CASH_AS_AR=ERROR:{error}; normal cash/bank/credit=201; forged_journals=0");
    db.teardown().await;
}

const EXPECTED_FUNCTIONS: &[&str] = &[
    "append_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid)",
    "reverse_journal(uuid,uuid,uuid,text,text)",
    "append_stock_ledger(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb)",
    "set_stock_transfer_status(uuid,text)",
    "set_stock_take_status(uuid,text)",
    "pos_insert_order(jsonb,jsonb,jsonb)",
    "pos_set_sale_line_cogs(uuid,numeric,jsonb)",
    "pos_complete_sales_order(uuid,uuid)",
    "post_pos_sale_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid)",
    "post_pos_return_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid)",
    "pos_cancel_sales_order(uuid)",
    "pos_insert_sales_return(jsonb)",
    "pos_insert_sales_return_line(jsonb)",
    "pos_restore_sale_line_quantity(uuid,numeric)",
    "pos_set_return_journal(uuid,uuid)",
    "pos_update_order_refunded(uuid,text,numeric)",
    "append_audit_log(jsonb)",
];

#[tokio::test]
async fn m08_2_provisioning_matches_every_migration_grant_and_runtime_stays_restricted() {
    let admin_url = std::env::var("TEST_DATABASE_URL").unwrap();
    let admin = sqlx::PgPool::connect(&admin_url).await.unwrap();
    let db = common::TestDb::new().await;
    let role = format!("lt_m08_{}", &Uuid::new_v4().simple().to_string()[..16]);
    let role_guard = role_guard::TestRoleGuard::new(&admin_url, &db.schema, &role);
    let f = fixture(&db).await;
    let provisioning = include_str!("../../../docker/runtime-role-grants.sql");
    for signature in EXPECTED_FUNCTIONS {
        assert!(
            provisioning.contains(&format!("grant execute on function {signature}")),
            "missing provisioning grant: {signature}"
        );
    }
    let mut conn = db.pool.acquire().await.unwrap();
    sqlx::query("select set_config('lt.runtime_role',$1,false)")
        .bind(&role)
        .execute(&mut *conn)
        .await
        .unwrap();
    sqlx::query("select set_config('lt.runtime_password',$1,false)")
        .bind("m08-probe-password")
        .execute(&mut *conn)
        .await
        .unwrap();
    sqlx::raw_sql(provisioning)
        .execute(&mut *conn)
        .await
        .unwrap();
    for signature in EXPECTED_FUNCTIONS {
        let allowed: bool = sqlx::query_scalar(lt_core::sql::audited_dynamic(format!(
            "select has_function_privilege($1,format('%I.{signature}',current_schema()),'EXECUTE')"
        )))
        .bind(&role)
        .fetch_one(&mut *conn)
        .await
        .unwrap();
        assert!(allowed, "runtime lacks {signature}");
        eprintln!("M08_2_GRANT {signature} => {role}: EXECUTE");
    }
    sqlx::query(lt_core::sql::audited_dynamic(format!(
        "set session authorization \"{role}\""
    )))
    .execute(&mut *conn)
    .await
    .unwrap();
    // Normal controlled inventory write works as runtime.
    let result = sqlx::query(
        "select append_stock_ledger($1,$2,$3,'receipt',2,'inventory_receipt',$4,$5,$6)",
    )
    .bind(f.organization_id)
    .bind(f.warehouse_id)
    .bind(f.product_id)
    .bind(Option::<Uuid>::None)
    .bind(f.actor_id)
    .bind(json!([{"quantity":"2","unit_cost":"10"}]))
    .execute(&mut *conn)
    .await
    .unwrap();
    assert_eq!(result.rows_affected(), 1);
    // Direct table write remains denied after least-privilege provisioning table ACLs.
    let error = sqlx::query("insert into sales_orders(id,organization_id,order_no,store_id,warehouse_id,status,currency,subtotal,total,paid_total,cashier_id,idempotency_key,request_hash) values(gen_random_uuid(),$1,'RUNTIME-DIRECT',$2,$3,'pending','HKD',0,0,0,$4,'direct',repeat('x',64))")
        .bind(f.organization_id).bind(f.store_id).bind(f.warehouse_id).bind(f.actor_id).execute(&mut *conn).await.unwrap_err();
    assert!(
        error
            .to_string()
            .contains("direct POS order writes are forbidden")
            || error.to_string().contains("permission denied"),
        "{error}"
    );
    sqlx::query("reset session authorization")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    eprintln!("M08_2 runtime_controlled_write=OK direct_table_insert=ERROR:{error}");
    db.teardown().await;
    // Schema 已刪除，所有本測試自建 role 的 ACL 也已消失；現在才可安全清理。
    sqlx::query(lt_core::sql::audited_dynamic(format!(
        "drop role \"{role}\""
    )))
    .execute(&admin)
    .await
    .unwrap();
    role_guard::assert_role_absent(&admin, &role).await;
    admin.close().await;
    role_guard.disarm();
}

#[tokio::test]
async fn m08_review_high2_documented_journal_forgery_is_rejected_with_zero_residue() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let (status, pending) = call(
        f.app.clone(),
        "POST",
        "/api/v1/pos/orders",
        Some(&f.admin),
        Some("review-high2"),
        Some(sale_input(&f, "cash")),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{pending}");
    let order_id = Uuid::parse_str(pending["id"].as_str().unwrap()).unwrap();
    let mut conn = db.pool.acquire().await.unwrap();
    sqlx::query("set session authorization lt_app")
        .execute(&mut *conn)
        .await
        .unwrap();
    let layer: (Uuid, rust_decimal::Decimal, chrono::DateTime<chrono::Utc>) = sqlx::query_as("select id,unit_cost,received_at from fifo_cost_layers where warehouse_id=$1 and product_id=$2 and remaining_qty>0 order by received_at,id limit 1")
        .bind(f.warehouse_id).bind(f.product_id).fetch_one(&mut *conn).await.unwrap();
    let layer_id = layer.0;
    let allocations = json!([{"layer_id":layer_id,"quantity":"2","unit_cost":layer.1,"cost":"20","received_at":layer.2}]);
    // Keep the deliberately incomplete POS document uncommitted so M09's
    // commit-time guard does not mask the journal-forgery assertion.
    sqlx::query("begin").execute(&mut *conn).await.unwrap();
    sqlx::query("select append_stock_ledger($1,$2,$3,'pos_sale',-2,'pos_sale',$4,$5,$6)")
        .bind(f.organization_id)
        .bind(f.warehouse_id)
        .bind(f.product_id)
        .bind(order_id)
        .bind(f.actor_id)
        .bind(&allocations)
        .execute(&mut *conn)
        .await
        .unwrap();
    let line_id = Uuid::parse_str(pending["lines"][0]["id"].as_str().unwrap()).unwrap();
    sqlx::query("select pos_set_sale_line_cogs($1,20,$2)")
        .bind(line_id)
        .bind(&allocations)
        .execute(&mut *conn)
        .await
        .unwrap();
    let lines = json!([
        {"account_code":"1101","side":"debit","amount":"200","party_type":"client","party_id":f.client_id,"party_name":"AR Client"},
        {"account_code":"4001","side":"credit","amount":"200"},
        {"account_code":"5101","side":"debit","amount":"20"},
        {"account_code":"1201","side":"credit","amount":"20"}
    ]);
    let error = sqlx::query("select post_pos_sale_journal($1,$2,current_date,'forged cash as AR','pos_sale',$3,'HKD',null,null,$4,$5,$6,$7)")
        .bind(f.organization_id).bind(f.actor_id).bind(order_id.to_string()).bind("review-high2-journal")
        .bind("b".repeat(64)).bind(lines).bind(Option::<Uuid>::None).execute(&mut *conn).await.unwrap_err();
    sqlx::query("rollback").execute(&mut *conn).await.unwrap();
    assert!(
        error
            .to_string()
            .contains("POS funding debit must use only payment account 1001"),
        "{error}"
    );
    let low_level = sqlx::query("select append_journal_low_level($1,$2,current_date,'low level','manual',null,'HKD',null,null,$3,$4,$5,$6)")
        .bind(f.organization_id).bind(f.actor_id).bind("review-low-level").bind("c".repeat(64))
        .bind(json!([{"account_code":"1101","side":"debit","amount":"200","party_type":"client","party_id":f.client_id,"party_name":"AR Client"},{"account_code":"4001","side":"credit","amount":"200"}]))
        .bind(Option::<Uuid>::None).execute(&mut *conn).await.unwrap_err();
    assert!(
        low_level.to_string().contains("permission denied")
            || low_level.to_string().contains("low-level journal writes"),
        "{low_level}"
    );
    sqlx::query("reset session authorization")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    let residue: (i64, i64, i64) = sqlx::query_as("select (select count(*) from journal_entries where source_id=$1),(select count(*) from journal_lines l join journal_entries e on e.id=l.entry_id where e.source_id=$1),(select count(*) from account_balances)").bind(order_id.to_string()).fetch_one(&db.pool).await.unwrap();
    assert_eq!(residue.0, 0, "forged journal entry must not commit");
    assert_eq!(residue.1, 0, "forged journal lines must not commit");
    assert_eq!(residue.2, 0, "forged balances must remain zero");
    eprintln!("M08_HIGH2 post_pos_sale_journal=ERROR:{error}; append_journal_low_level=ERROR:{low_level}; residue=0/0/0");
    db.teardown().await;
}

#[tokio::test]
async fn m08_review_medium1_unattested_audit_event_is_rejected() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let mut conn = db.pool.acquire().await.unwrap();
    sqlx::query("set session authorization lt_app")
        .execute(&mut *conn)
        .await
        .unwrap();
    let error = sqlx::query("select append_audit_log($1::jsonb)").bind(json!({
        "organization_id":f.organization_id,"actor_id":f.actor_id,"actor_email":"admin@lemon.test","action":"auth.login","entity_type":"user","entity_id":f.actor_id,"source_ip":"6.6.6.6"
    })).execute(&mut *conn).await.unwrap_err();
    assert!(
        error.to_string().contains("attestation")
            || error.to_string().contains("permission denied"),
        "{error}"
    );
    sqlx::query("reset session authorization")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    let count: i64 = sqlx::query_scalar("select count(*) from audit_logs")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
    eprintln!("M08_MEDIUM1 unattested_runtime_audit=ERROR:{error}; residue=0");
    db.teardown().await;
}

#[tokio::test]
async fn m08_review_medium3_bad_fifo_shape_is_rejected_and_list_stays_available() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let (status, order) = call(
        f.app.clone(),
        "POST",
        "/api/v1/pos/orders",
        Some(&f.admin),
        Some("review-bad-allocation"),
        Some(sale_input(&f, "cash")),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    let line_id = Uuid::parse_str(order["lines"][0]["id"].as_str().unwrap()).unwrap();
    let layer_id: Uuid = sqlx::query_scalar("select id from fifo_cost_layers limit 1")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let bad = json!([{"layer_id":layer_id,"quantity":"2","unit_cost":"10"}]);
    let mut conn = db.pool.acquire().await.unwrap();
    sqlx::query("set session authorization lt_app")
        .execute(&mut *conn)
        .await
        .unwrap();
    let error = sqlx::query("select pos_set_sale_line_cogs($1,20,$2)")
        .bind(line_id)
        .bind(&bad)
        .execute(&mut *conn)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("fifo_allocations"), "{error}");
    sqlx::query("reset session authorization")
        .execute(&mut *conn)
        .await
        .unwrap();
    // Inject legacy corruption as superuser to prove the read path is still fault tolerant.
    sqlx::query("set session_replication_role=replica")
        .execute(&mut *conn)
        .await
        .unwrap();
    sqlx::query("update sales_order_lines set fifo_allocations=$1 where id=$2")
        .bind(&bad)
        .bind(line_id)
        .execute(&mut *conn)
        .await
        .unwrap();
    sqlx::query("set session_replication_role=origin")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    let (status, list) = call(
        f.app.clone(),
        "GET",
        "/api/v1/pos/orders",
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "one bad row must not 500 the whole list: {list}"
    );
    assert!(list["items"][0]["lines"][0]["fifo_allocations"]
        .as_array()
        .unwrap()
        .is_empty());
    eprintln!("M08_MEDIUM3 invalid_allocation=ERROR:{error}; legacy_bad_row_list=200");
    db.teardown().await;
}

#[tokio::test]
async fn m08_audit_owner_insert_update_delete_and_truncate_are_all_rejected() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let attestation: String =
        sqlx::query_scalar("select encode(public.hmac($1,$2,'sha256'),'hex')")
            .bind(format!(
                "{}|{}|auth.login|user|{}|127.0.0.1",
                f.organization_id, f.actor_id, f.actor_id
            ))
            .bind("m08-integration-audit-secret-0123456789abcdef")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    sqlx::query("select append_audit_log($1::jsonb)").bind(json!({
        "organization_id":f.organization_id,"actor_id":f.actor_id,"actor_email":"admin@lemon.test","action":"auth.login","entity_type":"user","entity_id":f.actor_id,"source_ip":"127.0.0.1","attestation":attestation
    })).execute(&db.pool).await.unwrap();
    let forged_action = sqlx::query("select append_audit_log($1::jsonb)").bind(json!({
        "organization_id":f.organization_id,"actor_id":f.actor_id,"action":"forged.action","entity_type":"user","entity_id":f.actor_id,"source_ip":"127.0.0.1"
    })).execute(&db.pool).await.unwrap_err();
    assert!(
        forged_action
            .to_string()
            .contains("unsupported audit action"),
        "{forged_action}"
    );
    let forged_email = sqlx::query("select append_audit_log($1::jsonb)").bind(json!({
        "organization_id":f.organization_id,"actor_id":f.actor_id,"actor_email":"forged@lemon.test","action":"auth.login","entity_type":"user","entity_id":f.actor_id,"source_ip":"127.0.0.1"
    })).execute(&db.pool).await.unwrap_err();
    assert!(
        forged_email
            .to_string()
            .contains("actor_email does not match"),
        "{forged_email}"
    );
    eprintln!("M08_AUDIT_CONTROLLED_CHANNEL forged_action=ERROR:{forged_action} forged_email=ERROR:{forged_email}");
    let insert = sqlx::query("insert into audit_logs(organization_id,actor_id,source_ip,action,entity_type,entity_id) values($1,$2,'127.0.0.1','forged','probe','2')")
        .bind(f.organization_id).bind(f.actor_id).execute(&db.pool).await.unwrap_err();
    let update = sqlx::query("update audit_logs set action='forged'")
        .execute(&db.pool)
        .await
        .unwrap_err();
    let delete = sqlx::query("delete from audit_logs")
        .execute(&db.pool)
        .await
        .unwrap_err();
    let truncate = sqlx::query("truncate audit_logs")
        .execute(&db.pool)
        .await
        .unwrap_err();
    assert!(
        insert
            .to_string()
            .contains("direct audit log writes are forbidden"),
        "{insert}"
    );
    for error in [&update, &delete, &truncate] {
        assert!(error.to_string().contains("append-only"), "{error}");
    }
    let count: i64 = sqlx::query_scalar("select count(*) from audit_logs")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
    eprintln!("M08_AUDIT_OWNER INSERT=ERROR:{insert} UPDATE=ERROR:{update} DELETE=ERROR:{delete} TRUNCATE=ERROR:{truncate}");
    db.teardown().await;
}
