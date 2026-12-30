//! M00-US-010 round-2：review MEDIUM-1…7／L-01…06 的修復探針。

mod common;
mod role_guard;

use std::str::FromStr;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use uuid::Uuid;

async fn login(app: Router, email: &str, password: &str) -> String {
    let (status, body) = common::send_json(
        app,
        common::post_json(
            "/api/v1/auth/login",
            &json!({"email":email,"password":password}),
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
    token: &str,
    body: Option<Value>,
    key: Option<&str>,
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

struct Fixture {
    token: String,
    organization_id: Uuid,
    actor_id: Uuid,
}

async fn fixture(db: &common::TestDb) -> Fixture {
    let (status, body) = common::send_json(
        db.router(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "setup: {body}");
    let token = login(db.router(), "admin@lemon.test", "Str0ng-Passw0rd!2026").await;
    let (organization_id, actor_id) = sqlx::query_as(
        "select o.id, u.id from organizations o join users u on u.organization_id = o.id where u.is_super_admin",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    Fixture {
        token,
        organization_id,
        actor_id,
    }
}

fn posting(key: &str, date: &str, debit: &str, credit: &str, amount: &str) -> Value {
    json!({
        "entry_date":date,"memo":key,"source_type":"manual","source_id":null,
        "base_currency":"HKD","orig_currency":null,"exchange_rate":null,
        "lines":[
            {"account_code":debit,"side":"debit","amount":amount,"party_type":null,"party_id":null,"party_name":null},
            {"account_code":credit,"side":"credit","amount":amount,"party_type":null,"party_id":null,"party_name":null}
        ]
    })
}

async fn post(db: &common::TestDb, token: &str, key: &str, input: Value) -> (StatusCode, Value) {
    call(
        db.router(),
        "POST",
        "/api/v1/accounting/journals",
        token,
        Some(input),
        Some(key),
    )
    .await
}

#[tokio::test]
async fn m05_review_m02_m03_closing_is_cumulative_and_party_filters_whole_balanced_entries() {
    // Given 1001 期初 100，區間內再 +20；client A 全期 5＋30，client B 區間 40。
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    for (key, date, amount) in [
        ("opening", "2026-01-01", "100"),
        ("period", "2026-01-15", "20"),
    ] {
        let (status, body) = post(
            &db,
            &f.token,
            key,
            posting(key, date, "1001", "4001", amount),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }
    let client_a = Uuid::new_v4();
    let client_b = Uuid::new_v4();
    for (key, date, client, name, amount) in [
        ("ar-opening", "2026-01-01", client_a, "客戶 A", "5"),
        ("ar-period-a", "2026-01-15", client_a, "客戶 A", "30"),
        ("ar-period-b", "2026-01-15", client_b, "客戶 B", "40"),
    ] {
        let mut input = posting(key, date, "1101", "4001", amount);
        input["lines"][0]["party_type"] = json!("client");
        input["lines"][0]["party_id"] = json!(client);
        input["lines"][0]["party_name"] = json!(name);
        let (status, body) = post(&db, &f.token, key, input).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }

    // When 指定 1/15；Then 發生額與截至期末累計是兩個獨立語意。
    let (status, period) = call(
        db.router(),
        "GET",
        "/api/v1/accounting/trial-balance?start_date=2026-01-15&end_date=2026-01-15",
        &f.token,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{period}");
    let cash = period["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["code"] == "1001")
        .unwrap();
    assert_eq!(cash["period_debit"], "20.0000");
    assert_eq!(cash["period_credit"], "0.0000");
    assert_eq!(cash["period_net"], "20.0000");
    assert_eq!(
        cash["closing_balance"], "120.0000",
        "期末必須含 start_date 前累計"
    );
    let ar = period["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["code"] == "1101")
        .unwrap();
    assert_eq!(ar["period_debit"], "70.0000");
    assert_eq!(ar["closing_balance"], "75.0000");

    // When party=A；Then 整張表只含該 party 涉及的完整分錄，借貸仍平衡且不含 client B。
    let (status, filtered) = call(db.router(), "GET", &format!("/api/v1/accounting/trial-balance?start_date=2026-01-15&end_date=2026-01-15&party_type=client&party_id={client_a}"), &f.token, None, None).await;
    assert_eq!(status, StatusCode::OK, "{filtered}");
    let codes = filtered["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["code"].as_str().unwrap())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(codes, std::collections::BTreeSet::from(["1101", "4001"]));
    assert_eq!(filtered["total_debit"], "30.0000");
    assert_eq!(filtered["total_credit"], "30.0000");
    assert_eq!(filtered["sub_ledgers"].as_array().unwrap().len(), 1);
    assert_eq!(filtered["sub_ledgers"][0]["party_id"], client_a.to_string());
    assert_eq!(filtered["sub_ledgers"][0]["period_debit"], "30.0000");
    assert_eq!(filtered["sub_ledgers"][0]["closing_balance"], "35.0000");
    println!("M05_REVIEW_M02_M03 cash_period=20.0000 cash_closing=120.0000 party_items=1101,4001 party_totals=30.0000/30.0000 party_closing=35.0000");
    db.teardown().await;
}

#[tokio::test]
async fn m05_review_m06_l01_l02_l03_pagination_and_decimal_wire_contracts_are_strict() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let mut numeric = posting("json-number", "2026-01-01", "1001", "4001", "10.25");
    numeric["lines"][0]["amount"] = json!(10.25);
    let (status, denied) = post(&db, &f.token, "json-number", numeric).await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "JSON number 不得穿過 string Decimal 契約：{denied}"
    );
    let entries: i64 = sqlx::query_scalar("select count(*) from journal_entries")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(entries, 0);

    for path in [
        "/api/v1/accounting/journals?page=0",
        "/api/v1/accounting/journals?page=-1",
        "/api/v1/accounting/journals?per_page=0",
        "/api/v1/accounting/journals?per_page=-5",
        "/api/v1/accounting/journals?per_page=101",
        "/api/v1/accounting/journals?per_page=999999999999",
        "/api/v1/accounting/journals?page=1000001",
    ] {
        let (status, body) = call(db.router(), "GET", path, &f.token, None, None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path}: {body}");
        assert_eq!(body["code"], "INVALID_PAGINATION", "{path}: {body}");
    }
    let (status, accounts) = call(
        db.router(),
        "GET",
        "/api/v1/accounting/accounts?page=2&per_page=1",
        &f.token,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{accounts}");
    assert!(
        accounts["items"].is_array(),
        "accounts 必須係分頁物件：{accounts}"
    );
    assert_eq!(accounts["total"], 10);
    assert_eq!(accounts["per_page"], 1);
    assert_eq!(accounts["items"].as_array().unwrap().len(), 1);
    assert_eq!(accounts["items"][0]["code"], "1002");
    let (status, too_many) = call(
        db.router(),
        "GET",
        "/api/v1/accounting/accounts?per_page=101",
        &f.token,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{too_many}");
    println!("M05_REVIEW_M06_L01_L02_L03 json_number=422 invalid_pagination=400x8 accounts_page=2/per_page=1/code=1002");
    db.teardown().await;
}

#[test]
fn m05_review_openapi_declares_pagination_party_period_and_string_amount_semantics() {
    let spec = serde_json::to_value(lt_api::openapi::build_openapi()).unwrap();
    for path in [
        "/api/v1/accounting/accounts",
        "/api/v1/accounting/journals",
        "/api/v1/accounting/accounts/{id}/ledger",
    ] {
        let parameters = spec["paths"][path]["get"]["parameters"].as_array().unwrap();
        let page = parameters.iter().find(|p| p["name"] == "page").unwrap();
        let per_page = parameters.iter().find(|p| p["name"] == "per_page").unwrap();
        assert_eq!(page["schema"]["minimum"], 1);
        assert_eq!(page["schema"]["maximum"], 1_000_000);
        assert_eq!(per_page["schema"]["minimum"], 1);
        assert_eq!(per_page["schema"]["maximum"], 100);
    }
    let trial = &spec["paths"]["/api/v1/accounting/trial-balance"]["get"];
    for name in ["party_type", "party_id"] {
        let parameter = trial["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == name)
            .unwrap();
        assert!(parameter["description"]
            .as_str()
            .unwrap()
            .contains("完整分錄"));
    }
    assert!(
        spec["components"]["schemas"]["TrialBalanceRow"]["properties"]["period_net"].is_object()
    );
    assert!(
        spec["components"]["schemas"]["TrialBalanceRow"]["properties"]["closing_balance"]
            .is_object()
    );
    assert_eq!(
        spec["components"]["schemas"]["PostJournalLine"]["properties"]["amount"]["type"],
        "string"
    );
    assert_eq!(
        spec["paths"]["/api/v1/accounting/accounts"]["get"]["responses"]["200"]["content"]
            ["application/json"]["schema"]["$ref"],
        "#/components/schemas/Page_Account"
    );
    println!("M05_REVIEW_OPENAPI page_bounds=1..1000000 per_page_bounds=1..100 party_descriptions=完整分錄 amount=string accounts=Page_Account");
}

#[tokio::test]
async fn m05_review_m07_custom_ar_account_uses_data_driven_party_rule_everywhere() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let (status, account) = call(db.router(), "POST", "/api/v1/accounting/accounts", &f.token, Some(json!({"code":"1102","name":"寄售應收","account_type":"asset","parent_id":null,"requires_party_type":"client"})), None).await;
    assert_eq!(status, StatusCode::CREATED, "{account}");
    assert_eq!(account["requires_party_type"], "client");
    let missing = posting("custom-ar-missing", "2026-01-01", "1102", "4001", "8");
    let (status, denied) = post(&db, &f.token, "custom-ar-missing", missing).await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "自訂 AR 都要強制 client：{denied}"
    );
    let client = Uuid::new_v4();
    let mut valid = posting("custom-ar-valid", "2026-01-01", "1102", "4001", "8");
    valid["lines"][0]["party_type"] = json!("client");
    valid["lines"][0]["party_id"] = json!(client);
    valid["lines"][0]["party_name"] = json!("寄售客戶");
    let (status, accepted) = post(&db, &f.token, "custom-ar-valid", valid).await;
    assert_eq!(status, StatusCode::CREATED, "{accepted}");
    let flag_tamper =
        sqlx::query("update accounts set requires_party_type = null where code = '1102'")
            .execute(&db.pool)
            .await
            .unwrap_err();
    assert!(
        flag_tamper
            .to_string()
            .contains("only allows activation state changes"),
        "已過帳自訂 AR 不可拔除 party 要求：{flag_tamper}"
    );
    let (status, trial) = call(
        db.router(),
        "GET",
        "/api/v1/accounting/trial-balance",
        &f.token,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(trial["sub_ledgers"].as_array().unwrap().len(), 1);
    assert_eq!(trial["sub_ledgers"][0]["account_code"], "1102");
    assert_eq!(trial["sub_ledgers"][0]["party_type"], "client");
    println!("M05_REVIEW_M07 custom_ar_missing=422 custom_ar_valid=201 subledger_1102=client");
    db.teardown().await;
}

#[test]
fn m05_review_m05_foundation_has_no_runtime_or_test_dependency_on_m05() {
    let manifest = include_str!("../../lt-foundation/Cargo.toml");
    assert!(
        !manifest.contains("lt-accounting"),
        "foundation 不可依賴業務層 M05"
    );
    assert!(
        !manifest.contains("lt-catalog"),
        "M01 測試不可再靠 catalog migration"
    );
    let harness = include_str!("../../lt-foundation/tests/common/mod.rs");
    assert!(!harness.contains("lt_accounting::migrate"));
    assert!(!harness.contains("lt_catalog::migrate"));
    println!("M05_REVIEW_M05 foundation_dependencies=CORE_ONLY foundation_harness=M01_ONLY");
}

struct FailingCoaSeeder;

#[async_trait::async_trait]
impl lt_core::setup::CoaSeeder for FailingCoaSeeder {
    async fn seed_default_coa(
        &self,
        _tx: &mut sqlx::PgConnection,
        _organization_id: Uuid,
    ) -> Result<(), lt_core::ApiError> {
        Err(lt_core::ApiError::new(
            lt_core::ErrorCode::InternalError,
            "intentional seeder rollback probe",
        ))
    }
}

#[tokio::test]
async fn m05_review_m05_seeder_failure_rolls_back_organization_and_setup_lock() {
    let db = common::TestDb::new().await;
    let request: lt_foundation::setup::SetupRequest =
        serde_json::from_value(common::setup_payload()).unwrap();
    let error = lt_foundation::setup::run_with_seeder(&db.pool, request, &FailingCoaSeeder)
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        lt_foundation::setup::SetupError::Seeding(_)
    ));
    let organizations: i64 = sqlx::query_scalar("select count(*) from organizations")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(organizations, 0);
    let initialized: Option<chrono::DateTime<chrono::Utc>> =
        sqlx::query_scalar("select initialized_at from instance_state where id=1")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(initialized, None);
    println!("M05_REVIEW_M05_ATOMIC seeder_error=500 organizations=0 initialized_at=NULL");
    db.teardown().await;
}

#[test]
fn m05_review_c_migrate_url_is_optional_and_falls_back_to_runtime_url() {
    let mut env = std::collections::BTreeMap::from([
        (
            "DATABASE_URL".to_string(),
            "postgres://runtime:secret@localhost/db".to_string(),
        ),
        (
            "LT_JWT_SECRET".to_string(),
            "0123456789abcdef0123456789abcdef".to_string(),
        ),
    ]);
    let fallback = lt_foundation::config::validate(&env).unwrap();
    assert_eq!(fallback.migrate_database_url, fallback.database_url);
    env.insert(
        "LT_MIGRATE_DATABASE_URL".to_string(),
        "postgres://owner:secret@localhost/db".to_string(),
    );
    let separated = lt_foundation::config::validate(&env).unwrap();
    assert_eq!(
        separated.database_url,
        "postgres://runtime:secret@localhost/db"
    );
    assert_eq!(
        separated.migrate_database_url,
        "postgres://owner:secret@localhost/db"
    );
    println!("M05_REVIEW_C_CONFIG fallback=true separated_runtime_and_migrate=true");
}

async fn provision_unique_role(pool: &sqlx::PgPool, role: &str, password: &str) {
    let sql = include_str!("../../../docker/runtime-role-grants.sql").replace("lt_app", role);
    let mut connection = pool.acquire().await.unwrap();
    sqlx::query("select set_config('lt.runtime_password', $1, false)")
        .bind(password)
        .execute(&mut *connection)
        .await
        .unwrap();
    sqlx::query("select set_config('lt.runtime_role', $1, false)")
        .bind(role)
        .execute(&mut *connection)
        .await
        .unwrap();
    sqlx::raw_sql(lt_core::sql::audited_dynamic(sql))
        .execute(&mut *connection)
        .await
        .unwrap();
}

async fn lock_role_tests(pool: &sqlx::PgPool) -> sqlx::pool::PoolConnection<sqlx::Postgres> {
    let mut connection = pool.acquire().await.unwrap();
    sqlx::query("select pg_advisory_lock(hashtext('m05-runtime-role-tests'))")
        .execute(&mut *connection)
        .await
        .unwrap();
    connection
}

async fn unlock_role_tests(connection: &mut sqlx::pool::PoolConnection<sqlx::Postgres>) {
    sqlx::query("select pg_advisory_unlock(hashtext('m05-runtime-role-tests'))")
        .execute(&mut **connection)
        .await
        .unwrap();
}

async fn direct_append(
    pool: &sqlx::PgPool,
    organization_id: Uuid,
    actor_id: Uuid,
    key: &str,
    lines: Value,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar("select append_journal($1,$2,'2026-01-01','runtime-probe','manual',null,'HKD',null,null,$3,$4,$5::jsonb,null)")
        .bind(organization_id)
        .bind(actor_id)
        .bind(key)
        .bind("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        .bind(lines)
        .fetch_one(pool)
        .await
}

#[tokio::test]
async fn m05_review_c_least_privilege_role_posts_but_cannot_bypass_ledger_guards() {
    // Given 每測試唯一 LOGIN role，由同一權威 provisioning SQL 建立及授權；不接觸固定 lt_app。
    let admin_url = std::env::var("TEST_DATABASE_URL").unwrap();
    let admin = sqlx::PgPool::connect(&admin_url).await.unwrap();
    let mut role_lock = lock_role_tests(&admin).await;
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let suffix = Uuid::new_v4().simple().to_string();
    let role = format!("lt_runtime_probe_{suffix}");
    let password = format!("test-{}", Uuid::new_v4().simple());
    let role_guard = role_guard::TestRoleGuard::new(&admin_url, &db.schema, &role);
    provision_unique_role(&db.pool, &role, &password).await;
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
    let runtime_state = lt_api::AppState::new(
        runtime.clone(),
        "0123456789abcdef0123456789abcdef".into(),
        3600,
    );

    // When 以 runtime role 過帳及紅沖；Then 正常業務路徑成功。
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/accounting/journals")
        .header("authorization", format!("Bearer {}", f.token))
        .header("idempotency-key", "runtime-valid")
        .header("content-type", "application/json")
        .body(Body::from(
            posting("runtime-valid", "2026-01-01", "1001", "4001", "12.5").to_string(),
        ))
        .unwrap();
    let (status, created) = tokio::time::timeout(
        Duration::from_secs(20),
        common::send_json(lt_api::build_router_with(runtime_state.clone()), request),
    )
    .await
    .unwrap();
    assert_eq!(
        status,
        StatusCode::CREATED,
        "runtime role 必須可正常過帳：{created}"
    );
    let entry_id = created["id"].as_str().unwrap();
    let (status, reversed) = call(
        lt_api::build_router_with(runtime_state),
        "POST",
        &format!("/api/v1/accounting/journals/{entry_id}/reverse"),
        &f.token,
        None,
        Some("runtime-reversal"),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "runtime role 必須可紅沖：{reversed}"
    );

    // Then 所有已授權 definer 函式仍強制業務規則，runtime 無特權繞過。
    let unbalanced = json!([{"account_code":"1001","side":"debit","amount":"1"},{"account_code":"4001","side":"credit","amount":"2"}]);
    let error = direct_append(
        &runtime,
        f.organization_id,
        f.actor_id,
        "runtime-unbalanced",
        unbalanced,
    )
    .await
    .unwrap_err();
    assert!(error.to_string().contains("unbalanced journal"), "{error}");
    let missing_client = json!([{"account_code":"1101","side":"debit","amount":"1"},{"account_code":"4001","side":"credit","amount":"1"}]);
    let error = direct_append(
        &runtime,
        f.organization_id,
        f.actor_id,
        "runtime-missing-client",
        missing_client,
    )
    .await
    .unwrap_err();
    assert!(
        error.to_string().contains("1101 requires a client party"),
        "{error}"
    );
    for sql in [
        "update journal_entries set memo='runtime-tamper'",
        "delete from journal_entries",
        "update account_balances set balance=999",
        "truncate journal_entries cascade",
        "set session_replication_role='replica'",
        "alter table journal_entries disable trigger journal_entries_immutable",
    ] {
        let error = sqlx::query(sql).execute(&runtime).await.unwrap_err();
        println!("M05_RUNTIME_PROBE sql={sql} result=DENIED error={error}");
    }
    let memo: String = sqlx::query_scalar("select memo from journal_entries where id=$1")
        .bind(Uuid::parse_str(entry_id).unwrap())
        .fetch_one(&runtime)
        .await
        .unwrap();
    assert_eq!(memo, "runtime-valid", "原分錄不可被篡改");
    println!("M05_REVIEW_C runtime_post=201 runtime_reverse=201 direct_unbalanced=DENIED direct_missing_client=DENIED privilege_bypasses=6/6_DENIED");

    runtime.close().await;
    db.teardown().await;
    sqlx::query(lt_core::sql::audited_dynamic(format!("drop role {role}")))
        .execute(&admin)
        .await
        .unwrap();
    role_guard::assert_role_absent(&admin, &role).await;
    println!("M05_ROLE_CLEANUP role={role} temporary_role_dropped=true");
    unlock_role_tests(&mut role_lock).await;
    role_guard.disarm();
}

#[tokio::test]
async fn m05_runtime_role_provisioning_sql_is_idempotent_on_existing_schema() {
    let admin_url = std::env::var("TEST_DATABASE_URL").unwrap();
    let admin = sqlx::PgPool::connect(&admin_url).await.unwrap();
    let mut role_lock = lock_role_tests(&admin).await;
    let db = common::TestDb::new().await;
    let role = format!("lt_provision_probe_{}", Uuid::new_v4().simple());
    let password = format!("probe-{}", Uuid::new_v4().simple());
    let role_guard = role_guard::TestRoleGuard::new(&admin_url, &db.schema, &role);
    sqlx::query(lt_core::sql::audited_dynamic(format!(
        "create role {role} nologin nosuperuser nocreatedb nocreaterole noinherit password '{password}'"
    )))
    .execute(&admin)
    .await
    .unwrap();
    // 模擬舊 volume 已存在表與函式、但 runtime grants 被移除；兩次執行 provisioning SQL。
    for statement in [
        "revoke all on all tables in schema public from lt_app",
        "revoke all on all sequences in schema public from lt_app",
        "revoke all on all functions in schema public from lt_app",
    ] {
        let sql = statement
            .replace("schema public", &format!("schema \"{}\"", db.schema))
            .replace("lt_app", &role);
        sqlx::query(lt_core::sql::audited_dynamic(sql))
            .execute(&db.pool)
            .await
            .unwrap();
    }
    for round in 1..=2 {
        provision_unique_role(&db.pool, &role, &password).await;
        let grants: i64 = sqlx::query_scalar("select count(*) from pg_proc p cross join lateral aclexplode(coalesce(p.proacl,'{}'::aclitem[])) acl join pg_roles r on r.oid=acl.grantee where r.rolname=$1 and p.pronamespace=current_schema()::regnamespace and p.proname in ('append_journal','reverse_journal','append_stock_ledger','set_stock_transfer_status','set_stock_take_status')")
            .bind(&role)
            .fetch_one(&db.pool).await.unwrap();
        assert_eq!(grants, 5);
        let can_login: bool =
            sqlx::query_scalar("select rolcanlogin from pg_roles where rolname=$1")
                .bind(&role)
                .fetch_one(&db.pool)
                .await
                .unwrap();
        assert!(can_login);
        println!("M05_EXISTING_VOLUME_PROVISION round={round} result=PASS rolcanlogin=true runtime_execute=5/5");
    }
    db.teardown().await;
    sqlx::query(lt_core::sql::audited_dynamic(format!("drop role {role}")))
        .execute(&admin)
        .await
        .unwrap();
    role_guard::assert_role_absent(&admin, &role).await;
    unlock_role_tests(&mut role_lock).await;
    role_guard.disarm();
}

#[tokio::test]
async fn m05_review_l06_m04_and_m05_definer_functions_have_no_public_execute_and_runtime_grant() {
    let admin_url = std::env::var("TEST_DATABASE_URL").unwrap();
    let admin = sqlx::PgPool::connect(&admin_url).await.unwrap();
    let mut role_lock = lock_role_tests(&admin).await;
    let db = common::TestDb::new().await;
    let role = format!("lt_acl_probe_{}", Uuid::new_v4().simple());
    let password = format!("probe-{}", Uuid::new_v4().simple());
    let role_guard = role_guard::TestRoleGuard::new(&admin_url, &db.schema, &role);
    provision_unique_role(&db.pool, &role, &password).await;
    let public_grants: i64 = sqlx::query_scalar("select coalesce(sum(case when acl.grantee=0 then 1 else 0 end),0) from pg_proc p cross join lateral aclexplode(coalesce(p.proacl,'{}'::aclitem[])) acl where p.pronamespace = current_schema()::regnamespace and p.proname in ('append_journal','reverse_journal','append_stock_ledger','set_stock_transfer_status','set_stock_take_status')")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(
        public_grants, 0,
        "M04/M05 definer 函式全部不可 PUBLIC EXECUTE"
    );
    let runtime_grants: i64 = sqlx::query_scalar("select count(*) from pg_proc p cross join lateral aclexplode(coalesce(p.proacl,'{}'::aclitem[])) acl join pg_roles r on r.oid=acl.grantee where r.rolname=$1 and p.pronamespace = current_schema()::regnamespace and p.proname in ('append_journal','reverse_journal','append_stock_ledger','set_stock_transfer_status','set_stock_take_status')")
        .bind(&role)
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!(runtime_grants, 5, "五個函式都要只授目前 runtime login role");
    println!("M05_REVIEW_L06 public_execute=0 runtime_execute=5/5");
    db.teardown().await;
    sqlx::query(lt_core::sql::audited_dynamic(format!("drop role {role}")))
        .execute(&admin)
        .await
        .unwrap();
    role_guard::assert_role_absent(&admin, &role).await;
    unlock_role_tests(&mut role_lock).await;
    role_guard.disarm();
}
