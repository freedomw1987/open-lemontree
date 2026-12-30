#![cfg(feature = "ee")]

//! M08 第三輪：無單據分錄治理、原子過帳審計、M07 審計與 Webhook 診斷。

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use chrono::{Duration, Utc};
use lt_enterprise::ee::{issue_license, LicenseKeypair, LicensePayload};
use serde_json::{json, Value};
use uuid::Uuid;

const PASSWORD: &str = "Str0ng-Passw0rd!2026";
const TEST_SECRET: &str = "JWT_SECRET_NEVER_LEAK_0123456789abcdef";

struct Fixture {
    app: Router,
    admin: String,
    organization_id: Uuid,
    actor_id: Uuid,
}

async fn call(
    app: Router,
    method: &str,
    path: &str,
    token: Option<&str>,
    key: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder =
        Request::builder()
            .method(method)
            .uri(path)
            .extension(axum::extract::ConnectInfo(std::net::SocketAddr::from((
                [198, 51, 100, 77],
                4242,
            ))));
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
    let _ce_router = db.router();
    let keys = LicenseKeypair::generate();
    let now = Utc::now();
    let license = issue_license(
        &keys,
        &LicensePayload {
            version: 1,
            tier: "EE".into(),
            features: [
                "offline_license",
                "audit_log",
                "ops_diagnostics",
                "official_plugins",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
            organization: "M08 Third Review".into(),
            issued_at: now - Duration::days(1),
            expires_at: now + Duration::days(30),
            license_id: format!("LIC-M08-FIX3-{}", Uuid::new_v4()),
        },
    )
    .unwrap();
    let runtime = lt_enterprise::ee::EnterpriseRuntime::new(
        db.pool.clone(),
        keys.public_key_base64(),
        Some(&license),
        14,
    );
    let state = lt_api::AppState::new(db.pool.clone(), TEST_SECRET.into(), 3600)
        .with_enterprise_services(runtime.license_validator(), runtime.audit_hook());
    let app = lt_api::build_router_with(state);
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
    assert_eq!(status, StatusCode::OK, "{login}");
    let ids: (Uuid, Uuid) = sqlx::query_as(
        "select o.id,u.id from organizations o join users u on u.organization_id=o.id where u.is_super_admin limit 1",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    Fixture {
        app,
        admin: login["token"].as_str().unwrap().to_string(),
        organization_id: ids.0,
        actor_id: ids.1,
    }
}

fn journal(memo: &str, source_type: &str, source_id: Option<Uuid>, debit: &str) -> Value {
    json!({
        "entry_date":"2026-01-15","memo":memo,"source_type":source_type,
        "source_id":source_id,"base_currency":"HKD","orig_currency":null,"exchange_rate":null,
        "lines":[
            {"account_code":debit,"side":"debit","amount":"25.00"},
            {"account_code":"4001","side":"credit","amount":"25.00"}
        ]
    })
}

async fn create_plugin(f: &Fixture, name: &str) -> Value {
    let (status, created) = call(
        f.app.clone(),
        "POST",
        "/api/v1/plugins",
        Some(&f.admin),
        None,
        Some(json!({"name":name,"endpoint_url":"https://plugins.example.test/hook","subscribed_events":["journal.posted"]})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    created
}

async fn create_token(f: &Fixture, plugin_id: Uuid) -> Value {
    let (status, created) = call(
        f.app.clone(),
        "POST",
        &format!("/api/v1/plugins/{plugin_id}/tokens"),
        Some(&f.admin),
        None,
        Some(json!({"scopes":["accounting:post"],"expires_at":Utc::now()+Duration::hours(1)})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    created
}

#[tokio::test]
async fn m08_fix3_journal_governance_scoped_plugin_and_atomic_audit() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;

    // Given manual/opening/plugin without a non-blank operator reason.
    for source in ["manual", "opening", "plugin"] {
        let (status, body) = call(
            f.app.clone(),
            "POST",
            "/api/v1/accounting/journals",
            Some(&f.admin),
            Some(&format!("fix3-blank-{source}")),
            Some(journal("  ", source, Some(Uuid::new_v4()), "1001")),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{source}: {body}");
        eprintln!("M08_FIX3_BLANK_MEMO source={source} HTTP=422 body={body}");
    }

    // M05 合法 manual AR/AP 係既有核心路徑，唔可以一刀切拒絕。
    // 無外部單據嘅 1101/4001 保留，但必須 memo＋actor＋idempotency＋party＋audit。
    let mut conn = db.pool.acquire().await.unwrap();
    sqlx::query("set session authorization lt_app")
        .execute(&mut *conn)
        .await
        .unwrap();
    let mut ar_lines = journal("undocumented AR", "manual", None, "1101")["lines"]
        .as_array()
        .unwrap()
        .clone();
    ar_lines[0]["party_type"] = json!("client");
    ar_lines[0]["party_id"] = json!(Uuid::new_v4());
    ar_lines[0]["party_name"] = json!("Undocumented client");
    let ar_id: Uuid = sqlx::query_scalar("select append_journal($1,$2,current_date,'undocumented AR with mandatory audit','manual',null,'HKD',null,null,$3,$4,$5,null)")
        .bind(f.organization_id)
        .bind(f.actor_id)
        .bind("fix3-runtime-ar")
        .bind("d".repeat(64))
        .bind(Value::Array(ar_lines))
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    sqlx::query("reset session authorization")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    let ar_audit: (String, String) = sqlx::query_as(
        "select actor_id::text,after_snapshot->>'memo' from audit_logs where action='accounting.journal.posted' and entity_type='journal_entry' and entity_id=$1",
    )
    .bind(ar_id.to_string())
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(ar_audit.0, f.actor_id.to_string());
    assert_eq!(ar_audit.1, "undocumented AR with mandatory audit");
    eprintln!("M08_FIX3_NO_DOCUMENT_1101_4001=POSTED_WITH_GOVERNANCE entry_id={ar_id} audit_actor={} audit_memo={}", ar_audit.0, ar_audit.1);

    // Then normal manual/opening and scoped plugin postings still succeed.
    let plugin = create_plugin(&f, "M08 Fix3 Accounting").await;
    let plugin_id = Uuid::parse_str(plugin["plugin"]["id"].as_str().unwrap()).unwrap();
    let token = create_token(&f, plugin_id).await;
    let (plugin_status, plugin_posted) = call(
        f.app.clone(),
        "POST",
        "/api/v1/accounting/journals",
        Some(token["api_token"].as_str().unwrap()),
        Some("fix3-plugin-post"),
        Some(journal(
            "plugin invoice INV-FIX3",
            "plugin",
            Some(plugin_id),
            "1001",
        )),
    )
    .await;
    assert_eq!(plugin_status, StatusCode::CREATED, "{plugin_posted}");
    for source in ["manual", "opening"] {
        let (status, posted) = call(
            f.app.clone(),
            "POST",
            "/api/v1/accounting/journals",
            Some(&f.admin),
            Some(&format!("fix3-valid-{source}")),
            Some(journal(
                &format!("approved {source} reason"),
                source,
                None,
                "1001",
            )),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{source}: {posted}");
    }
    let (replay_status, _) = call(
        f.app.clone(),
        "POST",
        "/api/v1/accounting/journals",
        Some(token["api_token"].as_str().unwrap()),
        Some("fix3-plugin-post"),
        Some(journal(
            "plugin invoice INV-FIX3",
            "plugin",
            Some(plugin_id),
            "1001",
        )),
    )
    .await;
    assert_eq!(replay_status, StatusCode::CREATED);

    // Every committed entry has exactly one same-entity audit row; replay adds none.
    let counts: (i64, i64, i64) = sqlx::query_as(
        "select (select count(*) from journal_entries),\
         (select count(*) from audit_logs where action='accounting.journal.posted'),\
         (select count(*) from journal_entries e left join audit_logs a on a.action='accounting.journal.posted' and a.entity_type='journal_entry' and a.entity_id=e.id::text where a.id is null)",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(counts, (4, 4, 0), "entry/audit/unaudited counts");
    let audit: (String, String, String, Value) = sqlx::query_as(
        "select a.entity_type,a.entity_id,e.source_type,a.after_snapshot from audit_logs a join journal_entries e on e.id::text=a.entity_id where a.action='accounting.journal.posted' and e.source_type='plugin'",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(audit.0, "journal_entry");
    assert_eq!(audit.1, plugin_posted["id"].as_str().unwrap());
    assert_eq!(audit.2, "plugin");
    assert_eq!(audit.3["memo"], "plugin invoice INV-FIX3");
    eprintln!("M08_FIX3_SCOPED_PLUGIN_HTTP={plugin_status}; SQL entries/audit/unaudited={}/{}/{}; plugin_audit={audit:?}", counts.0, counts.1, counts.2);
    db.teardown().await;
}

#[tokio::test]
async fn m08_fix3_plugin_lifecycle_audit_and_real_webhook_failure_rate() {
    let db = common::TestDb::new().await;
    let f = fixture(&db).await;
    let plugin = create_plugin(&f, "M08 Fix3 Diagnostics").await;
    let plugin_id = Uuid::parse_str(plugin["plugin"]["id"].as_str().unwrap()).unwrap();
    let token = create_token(&f, plugin_id).await;
    let token_id = Uuid::parse_str(token["token"]["id"].as_str().unwrap()).unwrap();
    let (status, revoked) = call(
        f.app.clone(),
        "DELETE",
        &format!("/api/v1/plugins/{plugin_id}/tokens/{token_id}"),
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{revoked}");
    let lifecycle: Vec<(String, String, String)> = sqlx::query_as(
        "select action,entity_type,entity_id from audit_logs where action like 'plugins.%' order by occurred_at,id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    for (action, entity_type, entity_id) in [
        ("plugins.plugin.registered", "plugin", plugin_id.to_string()),
        (
            "plugins.token.created",
            "plugin_token",
            token_id.to_string(),
        ),
        (
            "plugins.token.revoked",
            "plugin_token",
            token_id.to_string(),
        ),
    ] {
        assert!(
            lifecycle
                .iter()
                .any(|row| row.0 == action && row.1 == entity_type && row.2 == entity_id),
            "missing {action}: {lifecycle:?}"
        );
    }

    let (status, posted) = call(
        f.app.clone(),
        "POST",
        "/api/v1/accounting/journals",
        Some(&f.admin),
        Some("fix3-webhook-event"),
        Some(journal("webhook diagnostic source", "manual", None, "1001")),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{posted}");
    let outbox: (Uuid, String, Value) = sqlx::query_as(
        "select event_id,to_char(occurred_at at time zone 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS.MS\"Z\"'),payload from outbox_events where event_type='journal.posted' order by occurred_at desc limit 1",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let envelope = lt_plugins::events::webhook_envelope(
        outbox.0,
        "journal.posted",
        f.organization_id,
        &outbox.1,
        None,
        Some(f.actor_id),
        outbox.2,
    )
    .unwrap();
    let raw = envelope.to_string();
    sqlx::query("select plugin_insert_delivery($1,$2,$3,'',now())")
        .bind(outbox.0)
        .bind(plugin_id)
        .bind(raw)
        .execute(&db.pool)
        .await
        .unwrap();
    let claim: Uuid = sqlx::query_scalar("select claim_token from plugin_claim_deliveries(1)")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    sqlx::query("select plugin_complete_attempt($1,500,'probe failure',1,60,4)")
        .bind(claim)
        .execute(&db.pool)
        .await
        .unwrap();
    let delivery_id: Uuid =
        sqlx::query_scalar("select id from webhook_deliveries where plugin_id=$1")
            .bind(plugin_id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    sqlx::query("select plugin_schedule_retry($1,now())")
        .bind(delivery_id)
        .execute(&db.pool)
        .await
        .unwrap();
    let claim: Uuid = sqlx::query_scalar("select claim_token from plugin_claim_deliveries(1)")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    sqlx::query("select plugin_complete_attempt($1,200,null,1,60,4)")
        .bind(claim)
        .execute(&db.pool)
        .await
        .unwrap();

    let attempt_counts: (i64, i64) = sqlx::query_as(
        "select count(*) filter(where a.completed_at is not null)::bigint, count(*) filter(where a.completed_at is not null and (a.status_code is null or a.status_code not between 200 and 299))::bigint from webhook_delivery_attempts a",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(attempt_counts, (2, 1));
    let (status, report) = call(
        f.app.clone(),
        "GET",
        "/api/v1/enterprise/diagnostics",
        Some(&f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["webhook"]["failure_rate"], "0.500000");
    assert!(report["webhook"]["status"].as_str().unwrap().contains("2"));
    assert!(!report["outbox"]["failed_tracking"]
        .as_str()
        .unwrap()
        .contains("M07"));
    assert_eq!(report["database"]["migration_versions"]["enterprise"], 5);
    eprintln!("M08_FIX3_PLUGIN_LIFECYCLE={lifecycle:?}; M08_FIX3_DIAGNOSTIC={report}");
    db.teardown().await;
}
