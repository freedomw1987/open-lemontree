//! R3-1：真正執行 shell wrapper，覆蓋 PGOPTIONS，而非只測 SQL set_config。
//!
//! 預設（只有 `TEST_DATABASE_URL`）會印出 `SKIPPED` 並通過，永不自動使用 compose／live stack。
//! 真跑時，將 `TEST_DATABASE_URL` 與 `LT_PROVISION_PG_TARGET` 指向同一個專用 PostgreSQL；
//! 本機無 `psql` 可另設 `LT_PROVISION_PSQL=scripts/psql-direct-docker.sh`，然後執行：
//! `cargo test -p lt-api --test m00_us_010_shell_provisioning -- --nocapture`。

mod common;
mod role_guard;

use std::io::Write as _;
use uuid::Uuid;

#[tokio::test]
async fn m05_shell_wrapper_provisions_new_and_existing_nologin_roles() {
    let Some(direct_target) = std::env::var("LT_PROVISION_PG_TARGET")
        .ok()
        .filter(|value| !value.trim().is_empty())
    else {
        // 直接寫 stderr，避免 libtest 喺通過時 capture 咗 skip 原因。
        writeln!(
            std::io::stderr(),
            "SKIPPED: no provisioning target (set LT_PROVISION_PG_TARGET or run with docker)"
        )
        .expect("寫入 provisioning skip 原因失敗");
        return;
    };
    let admin_url = std::env::var("TEST_DATABASE_URL").unwrap_or_else(|_| {
        panic!(
            "設定 LT_PROVISION_PG_TARGET 真跑時，必須同時設定 TEST_DATABASE_URL；\
             兩者要指向同一個專用 PostgreSQL，唔准使用 live stack"
        )
    });
    let admin = sqlx::PgPool::connect(&admin_url).await.unwrap();
    let (credentials, location) = admin_url
        .split_once("://")
        .and_then(|(_, rest)| rest.split_once('@'))
        .unwrap();
    let (db_user, db_password) = credentials.split_once(':').unwrap();
    let (_, database) = location.split_once('/').unwrap();
    let direct_psql = std::env::var("LT_PROVISION_PSQL").ok();
    for existing_nologin in [false, true] {
        let db = common::TestDb::new().await;
        let (setup_status, _) = common::send_json(
            db.router(),
            common::post_json("/api/v1/setup", &common::setup_payload()),
        )
        .await;
        assert_eq!(setup_status, axum::http::StatusCode::CREATED);
        let role = format!("lt_shell_probe_{}", Uuid::new_v4().simple());
        let password = format!("probe-{}", Uuid::new_v4().simple());
        let role_guard = role_guard::TestRoleGuard::new(&admin_url, &db.schema, &role);
        if existing_nologin {
            sqlx::query(lt_core::sql::audited_dynamic(format!(
                "create role {role} nologin nosuperuser nocreatedb nocreaterole noinherit password '{password}'"
            )))
            .execute(&admin)
            .await
            .unwrap();
        }
        let script = std::env::var("LT_PROVISION_SCRIPT").unwrap_or_else(|_| {
            format!(
                "{}/../../scripts/provision-runtime-role.sh",
                env!("CARGO_MANIFEST_DIR")
            )
        });
        let mut command = std::process::Command::new("sh");
        command
            .arg(script)
            .env("LT_APP_DB_PASSWORD", &password)
            .env("LT_RUNTIME_ROLE", &role)
            .env("LT_RUNTIME_SCHEMA", &db.schema)
            .env("POSTGRES_USER", db_user)
            .env("POSTGRES_PASSWORD", db_password)
            .env("POSTGRES_DB", database)
            .env("LT_JWT_SECRET", "0123456789abcdef0123456789abcdef");
        command.env("LT_PROVISION_PG_TARGET", &direct_target);
        if let Some(psql) = &direct_psql {
            command.env("LT_PROVISION_PSQL", psql);
        }
        let output = command.output().unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        println!("M05_SHELL_WRAPPER existing_nologin={existing_nologin} status={:?}\nstdout={stdout}\nstderr={stderr}", output.status.code());
        assert!(
            output.status.success(),
            "shell wrapper 失敗：{stdout}{stderr}"
        );
        assert!(stdout.contains("RUNTIME_ROLE_PROVISION=PASS"), "{stdout}");
        let (can_login, superuser, createdb, createrole, inherit): (bool, bool, bool, bool, bool) =
            sqlx::query_as("select rolcanlogin, rolsuper, rolcreatedb, rolcreaterole, rolinherit from pg_roles where rolname=$1")
                .bind(&role)
                .fetch_one(&db.pool)
                .await
                .unwrap();
        assert_eq!(
            (can_login, superuser, createdb, createrole, inherit),
            (true, false, false, false, false)
        );
        let function_grants: i64 = sqlx::query_scalar("select count(*) from pg_proc p cross join lateral aclexplode(coalesce(p.proacl,'{}'::aclitem[])) acl join pg_roles r on r.oid=acl.grantee where r.rolname=$1 and p.pronamespace=current_schema()::regnamespace and p.proname in ('append_journal','reverse_journal','append_stock_ledger','set_stock_transfer_status','set_stock_take_status')")
            .bind(&role)
            .fetch_one(&db.pool)
            .await
            .unwrap();
        assert_eq!(function_grants, 5);
        let table_count: i64 = sqlx::query_scalar("select count(*) from information_schema.tables where table_schema=$1 and table_type='BASE TABLE'")
            .bind(&db.schema)
            .fetch_one(&db.pool)
            .await
            .unwrap();
        let table_dml_grants: i64 = sqlx::query_scalar("select count(*) from information_schema.role_table_grants where grantee=$1 and table_schema=$2 and privilege_type in ('SELECT','INSERT','UPDATE','DELETE')")
            .bind(&role)
            .bind(&db.schema)
            .fetch_one(&db.pool)
            .await
            .unwrap();
        assert!(
            table_dml_grants < table_count * 4,
            "provisioning 唔准再對每表授予完整 DML"
        );
        let secret_table_grants: i64 = sqlx::query_scalar("select count(*) from information_schema.role_table_grants where grantee=$1 and table_schema=$2 and table_name in('plugin_secrets','audit_context_secrets','plugins','plugin_api_tokens','webhook_delivery_attempts')")
            .bind(&role)
            .bind(&db.schema)
            .fetch_one(&db.pool)
            .await
            .unwrap();
        assert_eq!(secret_table_grants, 0);
        let business_select: bool = sqlx::query_scalar(
            "select has_table_privilege($1,format('%I.stock_ledger',$2),'SELECT')",
        )
        .bind(&role)
        .bind(&db.schema)
        .fetch_one(&db.pool)
        .await
        .unwrap();
        assert!(business_select);
        let credential_hash_select: bool = sqlx::query_scalar(
            "select has_column_privilege($1,format('%I.plugins',$2),'api_key_hash','SELECT')",
        )
        .bind(&role)
        .bind(&db.schema)
        .fetch_one(&db.pool)
        .await
        .unwrap();
        assert!(!credential_hash_select);
        println!("M05_SHELL_GRANTS existing_nologin={existing_nologin} rolcanlogin=true definer_execute=5/5 table_dml_grants={table_dml_grants} below_blanket={} secret_table_grants=0 stock_ledger_select=true api_key_hash_select=false", table_count * 4);
        db.teardown().await;
        sqlx::query(lt_core::sql::audited_dynamic(format!("drop role {role}")))
            .execute(&admin)
            .await
            .unwrap();
        role_guard::assert_role_absent(&admin, &role).await;
        println!(
            "M05_SHELL_ROLE_CLEANUP existing_nologin={existing_nologin} role={role} temporary_role_dropped=true"
        );
        role_guard.disarm();
    }
}
