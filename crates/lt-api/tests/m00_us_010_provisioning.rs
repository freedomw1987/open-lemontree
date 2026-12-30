//! OP-1：既有 NOLOGIN runtime role 必須由權威 provisioning 修復，且測試零 cluster role 污染。

mod common;
mod role_guard;

use std::str::FromStr;
use std::time::Duration;

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use uuid::Uuid;

#[tokio::test]
async fn m05_op1_existing_nologin_role_is_repaired_idempotently_and_can_connect() {
    let admin_url = std::env::var("TEST_DATABASE_URL").unwrap();
    let admin = sqlx::PgPool::connect(&admin_url).await.unwrap();
    let mut role_lock = admin.acquire().await.unwrap();
    sqlx::query("select pg_advisory_lock(hashtext('m05-runtime-role-tests'))")
        .execute(&mut *role_lock)
        .await
        .unwrap();
    let db = common::TestDb::new().await;
    let (setup_status, _) = common::send_json(
        db.router(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(setup_status, axum::http::StatusCode::CREATED);
    let role = format!("lt_runtime_op1_{}", Uuid::new_v4().simple());
    let password = format!("probe-{}", Uuid::new_v4().simple());
    let role_guard = role_guard::TestRoleGuard::new(&admin_url, &db.schema, &role);

    // Given 既有角色 NOLOGIN（正是舊 volume 觸發 crash-loop 的形狀）。
    sqlx::query(lt_core::sql::audited_dynamic(format!(
        "create role {role} nologin nosuperuser nocreatedb nocreaterole noinherit password '{password}'"
    )))
    .execute(&admin)
    .await
    .unwrap();
    let options = PgConnectOptions::from_str(&admin_url)
        .unwrap()
        .username(&role)
        .password(&password)
        .options([("search_path", db.schema.clone())]);
    let before = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_secs(2))
        .connect_with(options.clone())
        .await;
    assert!(before.is_err(), "修前 NOLOGIN 必須連線失敗：{before:?}");
    let can_login_before: bool =
        sqlx::query_scalar("select rolcanlogin from pg_roles where rolname = $1")
            .bind(&role)
            .fetch_one(&admin)
            .await
            .unwrap();
    assert!(!can_login_before);

    // When 以唯一 role 名代入同一權威 provisioning SQL，重跑兩次。
    let sql = include_str!("../../../docker/runtime-role-grants.sql").replace("lt_app", &role);
    let mut connection = db.pool.acquire().await.unwrap();
    sqlx::query("select set_config('lt.runtime_password', $1, false)")
        .bind(&password)
        .execute(&mut *connection)
        .await
        .unwrap();
    sqlx::query("select set_config('lt.runtime_role', $1, false)")
        .bind(&role)
        .execute(&mut *connection)
        .await
        .unwrap();
    for round in 1..=2 {
        sqlx::raw_sql(lt_core::sql::audited_dynamic(sql.clone()))
            .execute(&mut *connection)
            .await
            .unwrap();
        let (can_login, superuser, createdb, createrole, inherit): (bool, bool, bool, bool, bool) =
            sqlx::query_as("select rolcanlogin, rolsuper, rolcreatedb, rolcreaterole, rolinherit from pg_roles where rolname = $1")
                .bind(&role)
                .fetch_one(&mut *connection)
                .await
                .unwrap();
        assert_eq!(
            (can_login, superuser, createdb, createrole, inherit),
            (true, false, false, false, false)
        );
        println!("M05_OP1_PROVISION round={round} rolcanlogin=true nosuperuser=true nocreatedb=true nocreaterole=true noinherit=true");
    }

    // Then 真 TCP 連線成功，五個 definer EXECUTE 齊全。
    let runtime = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_secs(2))
        .connect_with(options)
        .await
        .unwrap();
    let current_user: String = sqlx::query_scalar("select current_user")
        .fetch_one(&runtime)
        .await
        .unwrap();
    assert_eq!(current_user, role);
    let grants: i64 = sqlx::query_scalar("select count(*) from pg_proc p cross join lateral aclexplode(coalesce(p.proacl,'{}'::aclitem[])) acl join pg_roles r on r.oid=acl.grantee where r.rolname=$1 and p.pronamespace=current_schema()::regnamespace and p.proname in ('append_journal','reverse_journal','append_stock_ledger','set_stock_transfer_status','set_stock_take_status')")
        .bind(&role)
        .fetch_one(&runtime)
        .await
        .unwrap();
    assert_eq!(grants, 5);
    println!("M05_OP1_CONNECT before=FATAL_NOLOGIN after=current_user_{role} definer_execute=5/5");

    runtime.close().await;
    drop(connection);
    db.teardown().await;
    sqlx::query(lt_core::sql::audited_dynamic(format!("drop role {role}")))
        .execute(&admin)
        .await
        .unwrap();
    role_guard::assert_role_absent(&admin, &role).await;
    println!("M05_ROLE_CLEANUP role={role} temporary_role_dropped=true");
    sqlx::query("select pg_advisory_unlock(hashtext('m05-runtime-role-tests'))")
        .execute(&mut *role_lock)
        .await
        .unwrap();
    role_guard.disarm();
}

#[test]
fn role_guard_rejects_live_or_unprefixed_role_names() {
    for role in ["lt_app", "postgres", "lemon"] {
        assert!(
            std::panic::catch_unwind(|| role_guard::assert_test_role_name(role)).is_err(),
            "guard must reject non-test role {role}"
        );
    }
    role_guard::assert_test_role_name("lt_test_app_0123456789abcdef0123456789abcdef");
}

#[tokio::test]
async fn m05_role_guard_drops_temporary_role_and_schema_even_when_test_panics() {
    let admin_url = std::env::var("TEST_DATABASE_URL").unwrap();
    let admin = sqlx::PgPool::connect(&admin_url).await.unwrap();
    let role = format!("lt_panic_guard_{}", Uuid::new_v4().simple());
    let task_role = role.clone();
    let task_url = admin_url.clone();
    let task = tokio::spawn(async move {
        let db = common::TestDb::new().await;
        let _guard = role_guard::TestRoleGuard::new(&task_url, &db.schema, &task_role);
        sqlx::query(lt_core::sql::audited_dynamic(format!(
            "create role {task_role} nologin"
        )))
        .execute(&db.pool)
        .await
        .unwrap();
        panic!("intentional panic to prove TestRoleGuard cleanup");
    });
    let panic = task.await.unwrap_err();
    assert!(panic.is_panic());
    role_guard::assert_role_absent(&admin, &role).await;
    println!("M05_PANIC_GUARD intentional_panic=true role={role} role_dropped=true");
}
