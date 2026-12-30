//! M00-US-010（M05-accounting）：CoA、不可變複式帳、紅沖、Sub-ledger、DB 護欄與併發。

mod common;
mod role_guard;

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use chrono::NaiveDate;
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
    key: Option<&str>,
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

struct Fixture {
    admin: String,
    actor_id: Uuid,
    organization_id: Uuid,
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
    let ids: (Uuid, Uuid, Uuid) = sqlx::query_as(
        "select o.id, s.id, u.id from organizations o join stores s on s.organization_id = o.id join users u on u.organization_id = o.id where u.is_super_admin limit 1",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    Fixture {
        admin,
        organization_id: ids.0,
        store_id: ids.1,
        actor_id: ids.2,
    }
}

fn posting(key: &str, debit: &str, credit: &str) -> Value {
    json!({
        "entry_date":"2026-01-15", "memo":key, "source_type":"manual", "source_id":null,
        "base_currency":"HKD", "orig_currency":null, "exchange_rate":null,
        "lines":[
            {"account_code":debit,"side":"debit","amount":"100.25","party_type":null,"party_id":null,"party_name":null},
            {"account_code":credit,"side":"credit","amount":"100.25","party_type":null,"party_id":null,"party_name":null}
        ]
    })
}

async fn post(db: &common::TestDb, token: &str, key: &str, body: Value) -> (StatusCode, Value) {
    call(
        db.router(),
        "POST",
        "/api/v1/accounting/journals",
        Some(token),
        Some(body),
        Some(key),
    )
    .await
}

async fn counts(db: &common::TestDb) -> (i64, i64, i64, i64, i64) {
    sqlx::query_as("select (select count(*) from journal_entries), (select count(*) from journal_lines), (select count(*) from account_balances), (select count(*) from party_balances), (select count(*) from outbox_events where event_type in ('journal.posted','journal.reversed'))")
        .fetch_one(&db.pool).await.unwrap()
}

#[tokio::test]
async fn m05_ac1_default_coa_custom_types_duplicate_deactivate_and_delete_guards() {
    // Given 新裝初始化；Then 十個內建科目精確齊全
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let (status, accounts) = call(
        db.router(),
        "GET",
        "/api/v1/accounting/accounts",
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{accounts}");
    let expected = BTreeSet::from([
        "1001", "1002", "1101", "1201", "2001", "3001", "4001", "4002", "5001", "5101",
    ]);
    let account_items = accounts["items"].as_array().unwrap();
    let actual = account_items
        .iter()
        .map(|a| a["code"].as_str().unwrap())
        .collect::<BTreeSet<_>>();
    assert_eq!(actual, expected);
    assert!(account_items.iter().all(|a| a["is_system"] == true));

    // When 五大類各自訂子科目及重複 code；Then 自訂成功、重複 409
    for (index, kind) in ["asset", "liability", "equity", "income", "expense"]
        .iter()
        .enumerate()
    {
        let (status, created) = call(db.router(), "POST", "/api/v1/accounting/accounts", Some(&f.admin), Some(json!({"code":format!("9{}01", index+1),"name":format!("自訂 {kind}"),"account_type":kind,"parent_id":null})), None).await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        assert_eq!(created["is_system"], false);
    }
    let (status, duplicate) = call(
        db.router(),
        "POST",
        "/api/v1/accounting/accounts",
        Some(&f.admin),
        Some(json!({"code":"1001","name":"重複現金","account_type":"asset","parent_id":null})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{duplicate}");

    // Given 已過帳 1001；When 停用及刪除；Then 停用 OK，API／DB 物理刪除皆被拒
    let (status, posted) = post(
        &db,
        &f.admin,
        "ac1-post",
        posting("ac1-post", "1001", "4001"),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{posted}");
    let cash_id = Uuid::parse_str(
        account_items.iter().find(|a| a["code"] == "1001").unwrap()["id"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    let (status, disabled) = call(
        db.router(),
        "PUT",
        &format!("/api/v1/accounting/accounts/{cash_id}"),
        Some(&f.admin),
        Some(json!({"is_active":false})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{disabled}");
    assert_eq!(disabled["is_active"], false);
    let (status, denied) = call(
        db.router(),
        "DELETE",
        &format!("/api/v1/accounting/accounts/{cash_id}"),
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{denied}");
    let raw = sqlx::query("delete from accounts where id = $1")
        .bind(cash_id)
        .execute(&db.pool)
        .await
        .unwrap_err();
    assert!(
        raw.to_string().contains("posted account") || raw.to_string().contains("system account"),
        "{raw}"
    );
    let custom_id = Uuid::parse_str(disabled["id"].as_str().unwrap()).unwrap();
    assert_eq!(custom_id, cash_id);
    db.teardown().await;
}

#[tokio::test]
async fn m05_ac1_legacy_organization_is_seeded_idempotently_on_first_use() {
    let db = common::TestDb::new().await;
    let legacy = Uuid::new_v4();
    sqlx::query("insert into organizations (id, name, base_currency) values ($1, 'Legacy', 'HKD')")
        .bind(legacy)
        .execute(&db.pool)
        .await
        .unwrap();
    let first = lt_accounting::repository::list_accounts(&db.pool, legacy)
        .await
        .unwrap();
    let second = lt_accounting::repository::list_accounts(&db.pool, legacy)
        .await
        .unwrap();
    assert_eq!(first.len(), 10);
    assert_eq!(second.len(), 10);
    assert_eq!(
        first.iter().map(|a| a.id).collect::<BTreeSet<_>>(),
        second.iter().map(|a| a.id).collect::<BTreeSet<_>>()
    );
    db.teardown().await;
}

#[tokio::test]
async fn m05_ac2_post_is_exact_atomic_idempotent_and_emits_versioned_event() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let client = Uuid::new_v4();
    let mut input = posting("AR sale", "1101", "4001");
    input["lines"][0]["party_type"] = json!("client");
    input["lines"][0]["party_id"] = json!(client);
    input["lines"][0]["party_name"] = json!("客戶甲");
    let (status, created) = post(&db, &f.admin, "post-exact", input.clone()).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["status"], "posted");
    assert_eq!(created["lines"][0]["amount"], "100.2500");
    assert!(created["entry_no"].as_str().unwrap().starts_with("JE-"));
    assert_eq!(created["base_currency"], "HKD");
    assert!(created["reversal_of_entry_id"].is_null());

    let (status, replay) = post(&db, &f.admin, "post-exact", input).await;
    assert_eq!(status, StatusCode::CREATED, "{replay}");
    assert_eq!(replay["id"], created["id"]);
    assert_eq!(counts(&db).await.0, 1);
    let mut mismatch = posting("different", "1001", "4001");
    mismatch["lines"][0]["amount"] = json!("100.26");
    mismatch["lines"][1]["amount"] = json!("100.26");
    let (status, conflict) = post(&db, &f.admin, "post-exact", mismatch).await;
    assert_eq!(status, StatusCode::CONFLICT, "{conflict}");
    assert_eq!(counts(&db).await.0, 1);

    let cash: (Decimal, Decimal, Decimal) = sqlx::query_as("select b.debit_total, b.credit_total, b.balance from account_balances b join accounts a on a.id = b.account_id where a.code = '1101'")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(
        cash,
        (
            Decimal::new(10025, 2),
            Decimal::ZERO,
            Decimal::new(10025, 2)
        )
    );
    let event: (String, String, String) = sqlx::query_as("select event_type, schema_version, payload->>'entry_id' from outbox_events where event_type = 'journal.posted'")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(
        event,
        (
            "journal.posted".into(),
            "1.0".into(),
            created["id"].as_str().unwrap().into()
        )
    );
    db.teardown().await;
}

#[tokio::test]
async fn m05_ac2_unbalanced_is_422_with_zero_writes() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let before = counts(&db).await;
    let mut input = posting("unbalanced", "1001", "4001");
    input["lines"][1]["amount"] = json!("100.24");
    let (status, denied) = post(&db, &f.admin, "unbalanced", input).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{denied}");
    assert_eq!(denied["code"], "ACC_UNBALANCED_JOURNAL");
    assert_eq!(
        counts(&db).await,
        before,
        "借貸不平必須零分錄、零明細、零餘額、零事件"
    );
    db.teardown().await;
}

#[tokio::test]
async fn m05_ac2_line_count_positive_amount_scale_and_overflow_guards() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let before = counts(&db).await;
    let one_line = json!({"entry_date":"2026-01-15","memo":"one","source_type":"manual","base_currency":"HKD","lines":[{"account_code":"1001","side":"debit","amount":"1"}]});
    let mut zero = posting("zero", "1001", "4001");
    zero["lines"][0]["amount"] = json!("0");
    let mut negative = posting("negative", "1001", "4001");
    negative["lines"][1]["amount"] = json!("-100.25");
    let mut excess_scale = posting("scale", "1001", "4001");
    excess_scale["lines"][0]["amount"] = json!("100.25000");
    let mut overflow = posting("overflow", "1001", "4001");
    overflow["lines"][0]["amount"] = json!("1000000000000000.0000");
    overflow["lines"][1]["amount"] = json!("1000000000000000.0000");
    for (key, input) in [
        ("one", one_line),
        ("zero", zero),
        ("negative", negative),
        ("scale", excess_scale),
        ("overflow", overflow),
    ] {
        let (status, denied) = post(&db, &f.admin, key, input).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{key}: {denied}");
    }
    let (status, missing_key) = call(
        db.router(),
        "POST",
        "/api/v1/accounting/journals",
        Some(&f.admin),
        Some(posting("missing", "1001", "4001")),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{missing_key}");
    assert_eq!(counts(&db).await, before);
    db.teardown().await;
}

#[tokio::test]
async fn m05_ac2_ar_ap_require_exact_party_type_and_zero_writes() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let before = counts(&db).await;
    let ar = posting("missing client", "1101", "4001");
    let mut wrong_ar = posting("wrong client", "1101", "4001");
    wrong_ar["lines"][0]["party_type"] = json!("supplier");
    wrong_ar["lines"][0]["party_id"] = json!(Uuid::new_v4());
    wrong_ar["lines"][0]["party_name"] = json!("不是客戶");
    let ap = posting("missing supplier", "2001", "1001");
    for (key, input) in [
        ("ar-missing", ar),
        ("ar-wrong", wrong_ar),
        ("ap-missing", ap),
    ] {
        let (status, denied) = post(&db, &f.admin, key, input).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{key}: {denied}");
        assert!(
            denied["details"]
                .as_array()
                .unwrap()
                .iter()
                .any(|d| d["field"].as_str().unwrap().contains("party")),
            "{denied}"
        );
    }
    assert_eq!(counts(&db).await, before);
    db.teardown().await;
}

#[tokio::test]
async fn m05_ac3_posted_is_http_immutable_reversal_is_auditable_single_and_balanced() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let (status, original) = post(
        &db,
        &f.admin,
        "reverse-original",
        posting("reverse-original", "1001", "4001"),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let id = original["id"].as_str().unwrap();
    for method in ["PUT", "DELETE"] {
        let (status, denied) = call(
            db.router(),
            method,
            &format!("/api/v1/accounting/journals/{id}"),
            Some(&f.admin),
            Some(json!({"memo":"篡改"})),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED, "{method}: {denied}");
    }
    let (status, reversed) = call(
        db.router(),
        "POST",
        &format!("/api/v1/accounting/journals/{id}/reverse"),
        Some(&f.admin),
        None,
        Some("reverse-1"),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{reversed}");
    assert_eq!(reversed["source_type"], "reversal");
    assert_eq!(reversed["reversal_of_entry_id"], id);
    assert_eq!(reversed["lines"][0]["side"], "credit");
    assert_eq!(reversed["lines"][1]["side"], "debit");
    assert_eq!(
        reversed["lines"][0]["amount"],
        original["lines"][0]["amount"]
    );
    assert_eq!(
        reversed["lines"][1]["amount"],
        original["lines"][1]["amount"]
    );
    let (status, duplicate) = call(
        db.router(),
        "POST",
        &format!("/api/v1/accounting/journals/{id}/reverse"),
        Some(&f.admin),
        None,
        Some("reverse-2"),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{duplicate}");
    let net: Decimal = sqlx::query_scalar("select sum(case when l.side = 'debit' then l.amount else -l.amount end) from journal_lines l join accounts a on a.id = l.account_id where a.code = '1001'")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(net, Decimal::ZERO);
    let totals: (Decimal, Decimal) = sqlx::query_as("select sum(case when side='debit' then amount else 0 end), sum(case when side='credit' then amount else 0 end) from journal_lines")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(totals.0, totals.1);
    let reversed_events: i64 = sqlx::query_scalar("select count(*) from outbox_events where event_type = 'journal.reversed' and schema_version = '1.0'")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(reversed_events, 1);
    db.teardown().await;
}

#[tokio::test]
async fn m05_dod_database_append_only_acl_guc_truncate_and_non_owner_bypass_probes() {
    let admin_url = std::env::var("TEST_DATABASE_URL").unwrap();
    let admin = sqlx::PgPool::connect(&admin_url).await.unwrap();
    let db = common::TestDb::new().await;
    let probe_role = format!("lt_accounting_probe_{}", Uuid::new_v4().simple());
    let role_guard = role_guard::TestRoleGuard::new(&admin_url, &db.schema, &probe_role);
    let f = fixture(&db).await;
    let (status, original) = post(
        &db,
        &f.admin,
        "hardening",
        posting("hardening", "1001", "4001"),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let id = Uuid::parse_str(original["id"].as_str().unwrap()).unwrap();
    let raw_entry = sqlx::query("insert into journal_entries (id, organization_id, entry_no, entry_date, memo, source_type, base_currency, idempotency_key, request_hash, actor_id) values (gen_random_uuid(), $1, 'JE-RAW', '2026-01-01', 'raw', 'manual', 'HKD', 'raw-key', 'raw-hash', $2)")
        .bind(f.organization_id).bind(f.actor_id).execute(&db.pool).await.unwrap_err();
    assert!(
        raw_entry.to_string().contains("posting function"),
        "raw INSERT entry 必須被拒：{raw_entry}"
    );
    let raw_line = sqlx::query("insert into journal_lines (id, entry_id, line_no, account_id, side, amount) select gen_random_uuid(), $1, 99, id, 'debit', 1 from accounts where code = '1001'")
        .bind(id).execute(&db.pool).await.unwrap_err();
    assert!(
        raw_line.to_string().contains("posting function"),
        "raw INSERT line 必須被拒：{raw_line}"
    );
    let raw_balance = sqlx::query("insert into party_balances (organization_id, account_id, party_type, party_id, party_name) select $1, id, 'client', gen_random_uuid(), 'raw' from accounts where code = '1101'")
        .bind(f.organization_id).execute(&db.pool).await.unwrap_err();
    assert!(
        raw_balance.to_string().contains("posting function"),
        "raw INSERT balance 必須被拒：{raw_balance}"
    );
    for sql in [
        "update journal_entries set memo = 'tampered'",
        "delete from journal_entries",
        "update journal_lines set amount = 1",
        "delete from journal_lines",
        "update account_balances set balance = 999",
        "delete from account_balances",
        "update party_balances set balance = 999",
        "delete from party_balances",
    ] {
        let error = sqlx::query(sql).execute(&db.pool).await.unwrap_err();
        assert!(
            error.to_string().contains("append-only")
                || error.to_string().contains("posting function"),
            "{sql}: {error}"
        );
    }
    let mut tx = db.pool.begin().await.unwrap();
    sqlx::query("select set_config('accounting.journal_write', 'on', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    let guc = sqlx::query("update account_balances set balance = 999")
        .execute(&mut *tx)
        .await
        .unwrap_err();
    assert!(
        guc.to_string().contains("posting function"),
        "GUC 不得開後門：{guc}"
    );
    tx.rollback().await.unwrap();
    for table in [
        "accounts",
        "journal_entries",
        "journal_lines",
        "account_balances",
        "party_balances",
    ] {
        let error = sqlx::query(lt_core::sql::audited_dynamic(format!(
            "truncate {table} cascade"
        )))
        .execute(&db.pool)
        .await
        .unwrap_err();
        assert!(error.to_string().contains("TRUNCATE"), "{table}: {error}");
    }
    let public_acl: i64 = sqlx::query_scalar("select coalesce(sum(case when acl.grantee = 0 then 1 else 0 end), 0) from pg_proc p cross join lateral aclexplode(coalesce(p.proacl, '{}'::aclitem[])) acl where p.proname in ('append_journal','reverse_journal')")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(
        public_acl, 0,
        "SECURITY DEFINER 函式不可授予 PUBLIC EXECUTE"
    );

    sqlx::query(lt_core::sql::audited_dynamic(format!(
        "create role {probe_role} nologin"
    )))
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query(lt_core::sql::audited_dynamic(format!(
        "grant {probe_role} to lemon"
    )))
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query(lt_core::sql::audited_dynamic(format!(
        "grant usage on schema \"{}\" to {probe_role}",
        db.schema
    )))
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query(lt_core::sql::audited_dynamic(format!(
        "grant update on journal_entries to {probe_role}"
    )))
    .execute(&db.pool)
    .await
    .unwrap();
    let mut connection = db.pool.acquire().await.unwrap();
    sqlx::query(lt_core::sql::audited_dynamic(format!(
        "set role {probe_role}"
    )))
    .execute(&mut *connection)
    .await
    .unwrap();
    let disabled =
        sqlx::query("alter table journal_entries disable trigger journal_entries_immutable")
            .execute(&mut *connection)
            .await
            .unwrap_err();
    assert!(
        disabled.to_string().contains("owner"),
        "非 owner 不可 DISABLE TRIGGER：{disabled}"
    );
    sqlx::query("reset role")
        .execute(&mut *connection)
        .await
        .unwrap();
    drop(connection);
    let unchanged: String = sqlx::query_scalar("select memo from journal_entries where id = $1")
        .bind(id)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(unchanged, "hardening");
    println!("M05_DB_HARDENING update_delete=DENIED balances=DENIED guc=DENIED truncate=DENIED public_execute=0 non_owner_disable_trigger=DENIED");
    db.teardown().await;
    sqlx::query(lt_core::sql::audited_dynamic(format!(
        "revoke {probe_role} from lemon"
    )))
    .execute(&admin)
    .await
    .unwrap();
    sqlx::query(lt_core::sql::audited_dynamic(format!(
        "drop role {probe_role}"
    )))
    .execute(&admin)
    .await
    .unwrap();
    role_guard::assert_role_absent(&admin, &probe_role).await;
    admin.close().await;
    role_guard.disarm();
    println!("M05_TEST_ROLE_CLEANUP role={probe_role} dropped=true");
}

#[tokio::test]
async fn m05_ac4_trial_balance_party_subledgers_and_exact_date_party_filters() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let client_a = Uuid::new_v4();
    let client_b = Uuid::new_v4();
    let supplier_a = Uuid::new_v4();
    for (key, date, code, party_type, party, name, amount) in [
        (
            "client-a-1",
            "2026-01-01",
            "1101",
            "client",
            client_a,
            "客戶 A",
            "10.0000",
        ),
        (
            "client-a-2",
            "2026-01-15",
            "1101",
            "client",
            client_a,
            "客戶 A",
            "20.0000",
        ),
        (
            "client-b-1",
            "2026-01-15",
            "1101",
            "client",
            client_b,
            "客戶 B",
            "30.0000",
        ),
        (
            "supplier-a-1",
            "2026-01-15",
            "2001",
            "supplier",
            supplier_a,
            "供應商 A",
            "40.0000",
        ),
    ] {
        let mut input = posting(key, code, "4001");
        input["entry_date"] = json!(date);
        input["lines"][0]["party_type"] = json!(party_type);
        input["lines"][0]["party_id"] = json!(party);
        input["lines"][0]["party_name"] = json!(name);
        input["lines"][0]["amount"] = json!(amount);
        input["lines"][1]["amount"] = json!(amount);
        let (status, created) = post(&db, &f.admin, key, input).await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
    }
    let (status, trial) = call(
        db.router(),
        "GET",
        "/api/v1/accounting/trial-balance?start_date=2026-01-15&end_date=2026-01-15",
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{trial}");
    assert_eq!(trial["total_debit"], "90.0000");
    assert_eq!(trial["total_credit"], "90.0000");
    assert_eq!(trial["total_debit"], trial["total_credit"]);
    let subs = trial["sub_ledgers"].as_array().unwrap();
    let clients = subs
        .iter()
        .filter(|row| row["account_code"] == "1101")
        .map(|row| {
            (
                row["party_id"].as_str().unwrap(),
                row["period_debit"].as_str().unwrap(),
            )
        })
        .collect::<BTreeSet<_>>();
    assert_eq!(
        clients,
        BTreeSet::from([
            (client_a.to_string().as_str(), "20.0000"),
            (client_b.to_string().as_str(), "30.0000")
        ])
    );
    let suppliers = subs
        .iter()
        .filter(|row| row["account_code"] == "2001")
        .map(|row| row["party_id"].as_str().unwrap())
        .collect::<BTreeSet<_>>();
    assert_eq!(suppliers, BTreeSet::from([supplier_a.to_string().as_str()]));
    let (status, outside_range) = call(
        db.router(),
        "GET",
        "/api/v1/accounting/trial-balance?start_date=2025-01-01&end_date=2025-01-31",
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        outside_range["sub_ledgers"].as_array().unwrap().len(),
        0,
        "日期區間外 party 不可以零金額混入精確集合"
    );
    assert_eq!(outside_range["total_debit"], "0.0000");
    assert_eq!(outside_range["total_credit"], "0.0000");

    let (status, filtered) = call(
        db.router(),
        "GET",
        &format!("/api/v1/accounting/trial-balance?party_type=client&party_id={client_a}"),
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(filtered["sub_ledgers"].as_array().unwrap().len(), 1);
    assert_eq!(filtered["sub_ledgers"][0]["party_id"], client_a.to_string());
    assert_eq!(filtered["sub_ledgers"][0]["period_debit"], "30.0000");
    assert_eq!(filtered["total_debit"], filtered["total_credit"]);

    let account_id: Uuid = sqlx::query_scalar("select id from accounts where code = '1101'")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let path = format!("/api/v1/accounting/accounts/{account_id}/ledger?start_date=2026-01-15&end_date=2026-01-15&party_id={client_a}&page=1&per_page=10");
    let (status, ledger) = call(db.router(), "GET", &path, Some(&f.admin), None, None).await;
    assert_eq!(status, StatusCode::OK, "{ledger}");
    assert_eq!(ledger["total"], 1);
    assert_eq!(ledger["items"].as_array().unwrap().len(), 1);
    assert_eq!(ledger["items"][0]["amount"], "20.0000");
    assert_eq!(ledger["items"][0]["entry_date"], "2026-01-15");
    db.teardown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn m05_dod_50_concurrent_posts_zero_deadlock_and_full_reconciliation() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let started = Instant::now();
    let mut tasks = Vec::new();
    for index in 0..50 {
        let pool = db.pool.clone();
        let token = f.admin.clone();
        tasks.push(tokio::spawn(async move {
            let state =
                lt_api::AppState::new(pool, "0123456789abcdef0123456789abcdef".into(), 3600);
            let body = posting(&format!("concurrent-{index}"), "1001", "4001");
            let request = Request::builder()
                .method("POST")
                .uri("/api/v1/accounting/journals")
                .header("authorization", format!("Bearer {token}"))
                .header("idempotency-key", format!("concurrent-{index}"))
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap();
            tokio::time::timeout(
                Duration::from_secs(60),
                common::send_json(lt_api::build_router_with(state), request),
            )
            .await
        }));
    }
    let mut succeeded = 0;
    for task in tasks {
        let (status, body) = task
            .await
            .expect("task 不可 panic")
            .expect("60 秒 timeout：不得死鎖");
        assert_eq!(
            status,
            StatusCode::CREATED,
            "併發過帳不可 5xx／拒絕：{body}"
        );
        succeeded += 1;
    }
    assert_eq!(succeeded, 50);
    let mismatch: Vec<Uuid> = sqlx::query_scalar("select coalesce(b.account_id, j.account_id) from account_balances b full join (select account_id, sum(case when side='debit' then amount else 0 end) debit_total, sum(case when side='credit' then amount else 0 end) credit_total, sum(case when side='debit' then amount else -amount end) balance from journal_lines group by account_id) j on j.account_id = b.account_id where b.debit_total is distinct from j.debit_total or b.credit_total is distinct from j.credit_total or b.balance is distinct from j.balance")
        .fetch_all(&db.pool).await.unwrap();
    assert!(mismatch.is_empty(), "全量餘額必須由明細重算：{mismatch:?}");
    let totals: (Decimal, Decimal, i64) = sqlx::query_as("select sum(case when side='debit' then amount else 0 end), sum(case when side='credit' then amount else 0 end), count(*) from journal_lines")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(totals.0, totals.1);
    assert_eq!(totals.2, 100);
    println!("M05_CONCURRENCY concurrent=50 requests=50 succeeded={succeeded} rejected=0 lines={} debit={} credit={} elapsed_ms={} deadlocks=0 server_5xx=0", totals.2, totals.0, totals.1, started.elapsed().as_millis());
    db.teardown().await;
}

async fn create_employee(
    db: &common::TestDb,
    f: &Fixture,
    permissions: Vec<&str>,
    suffix: &str,
) -> String {
    let (status, role) = call(db.router(), "POST", "/api/v1/identity/roles", Some(&f.admin), Some(json!({"name":format!("會計角色 {suffix}"),"description":"M05 測試","permissions":permissions})), None).await;
    assert_eq!(status, StatusCode::CREATED, "{role}");
    let email = format!("accounting-{suffix}@lemon.test");
    let (status, employee) = call(db.router(), "POST", "/api/v1/identity/employees", Some(&f.admin), Some(json!({"name":format!("會計員工 {suffix}"),"email":email,"password":"Accounting-Passw0rd!2026","role_id":role["id"],"store_ids":[f.store_id],"warehouse_ids":[]})), None).await;
    assert_eq!(status, StatusCode::CREATED, "{employee}");
    login(db.router(), &email, "Accounting-Passw0rd!2026").await
}

#[tokio::test]
async fn m05_dod_permission_negatives_are_403_and_real_post_scope_allows_plugin_style_credential() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let reader = create_employee(&db, &f, vec!["accounting:read"], "reader").await;
    let poster = create_employee(&db, &f, vec!["accounting:post"], "poster").await;
    let before = counts(&db).await;
    let (status, denied) = post(
        &db,
        &reader,
        "reader-denied",
        posting("reader", "1001", "4001"),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{denied}");
    assert_eq!(counts(&db).await, before);
    let (status, denied) = call(
        db.router(),
        "POST",
        "/api/v1/accounting/accounts",
        Some(&reader),
        Some(json!({"code":"9001","name":"越權","account_type":"asset","parent_id":null})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{denied}");
    let (status, accepted) = post(
        &db,
        &poster,
        "poster-accepted",
        posting("poster", "1001", "4001"),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "真 accounting:post credential 必須可過帳：{accepted}"
    );
    assert_eq!(counts(&db).await.0, 1);
    db.teardown().await;
}

#[tokio::test]
async fn m05_dod_pagination_rejections_and_path_errors_are_bounded_json() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let (status, page) = call(
        db.router(),
        "GET",
        "/api/v1/accounting/journals?page=9223372036854775807&per_page=9223372036854775807",
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{page}");
    assert_eq!(page["code"], "INVALID_PAGINATION");
    let (status, negative) = call(
        db.router(),
        "GET",
        "/api/v1/accounting/journals?page=-9&per_page=-1",
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{negative}");
    assert_eq!(negative["code"], "INVALID_PAGINATION");
    for path in [
        "/api/v1/accounting/journals?page=abc",
        "/api/v1/accounting/journals/not-a-uuid",
    ] {
        let response = db
            .router()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(path)
                    .header("authorization", format!("Bearer {}", f.admin))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{path}");
        assert!(response.headers()["content-type"]
            .to_str()
            .unwrap()
            .starts_with("application/json"));
        let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
            .await
            .unwrap();
        let envelope: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(envelope["code"], "VALIDATION_ERROR");
    }
    db.teardown().await;
}

#[tokio::test]
async fn m05_dod_post_journal_in_tx_shares_caller_commit_and_rollback() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let request = lt_accounting::models::PostJournalRequest {
        organization_id: f.organization_id,
        actor_id: f.actor_id,
        entry_date: NaiveDate::from_ymd_opt(2026, 2, 1).unwrap(),
        memo: "M06/M09 shared tx".into(),
        source_type: "manual".into(),
        source_id: None,
        base_currency: "HKD".into(),
        orig_currency: None,
        exchange_rate: None,
        idempotency_key: "shared-tx-rollback".into(),
        lines: vec![
            lt_accounting::models::PostJournalLine {
                account_code: "1001".into(),
                side: lt_accounting::models::EntrySide::Debit,
                amount: Decimal::new(5, 0),
                party_type: None,
                party_id: None,
                party_name: None,
            },
            lt_accounting::models::PostJournalLine {
                account_code: "4001".into(),
                side: lt_accounting::models::EntrySide::Credit,
                amount: Decimal::new(5, 0),
                party_type: None,
                party_id: None,
                party_name: None,
            },
        ],
    };
    let mut tx = db.pool.begin().await.unwrap();
    let posted = lt_accounting::repository::post_journal_in_tx(&mut tx, request.clone())
        .await
        .unwrap();
    assert_eq!(posted.lines.len(), 2);
    tx.rollback().await.unwrap();
    assert_eq!(counts(&db).await.0, 0);
    let mut tx = db.pool.begin().await.unwrap();
    let posted = lt_accounting::repository::post_journal_in_tx(&mut tx, request)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(counts(&db).await.0, 1);
    assert_eq!(posted.organization_id, f.organization_id);
    db.teardown().await;
}

#[test]
fn m05_openapi_registry_permissions_statuses_and_optional_fields_are_exact() {
    let spec = serde_json::to_value(lt_api::openapi::build_openapi()).unwrap();
    let paths = spec["paths"].as_object().unwrap();
    let mut operations = 0;
    for (path, item) in paths {
        if !path.starts_with("/api/v1/accounting/") {
            continue;
        }
        for method in ["get", "post", "put", "delete"] {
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
            assert!(lt_api::middleware::PROTECTED_ROUTES
                .iter()
                .any(|r| r.path == path
                    && r.method.eq_ignore_ascii_case(method)
                    && r.permission == Some(permission)));
            for status in ["401", "403"] {
                assert!(
                    operation["responses"][status]["content"]["application/json"].is_object(),
                    "{method} {path} 缺 {status}"
                );
            }
        }
    }
    assert_eq!(
        operations, 10,
        "會計 operation 數必須完整；不可達 2xx 的 method 不入契約"
    );
    let required = spec["components"]["schemas"]["PostJournalInput"]["required"]
        .as_array()
        .unwrap();
    for optional in ["source_id", "orig_currency", "exchange_rate"] {
        assert!(
            !required.contains(&json!(optional)),
            "{optional} 不可列 required"
        );
    }
    for method in ["put", "delete"] {
        assert!(
            !paths["/api/v1/accounting/journals/{id}"][method].is_object(),
            "{method} 由統一 405 fallback 處理，不可宣告不可達 2xx"
        );
    }
}
