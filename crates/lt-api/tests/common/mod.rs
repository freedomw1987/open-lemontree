//! 測試用 PostgreSQL harness（lt-api 整合測試）。
//!
//! 與 `crates/lt-foundation/tests/common/mod.rs` 同構：每個測試使用獨立 schema
//! （`lt_test_<uuid>`），需要 `TEST_DATABASE_URL`。

use std::str::FromStr;

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{Executor, PgPool};

/// 一個隔離的測試資料庫（獨立 schema）。
pub struct TestDb {
    /// 已套用 migration、`search_path` 指向測試 schema 的連線池。
    pub pool: PgPool,
    /// 測試專屬 schema 名稱。
    pub schema: String,
    admin_url: String,
}

impl TestDb {
    /// 建立獨立 schema 並套用 migration。
    pub async fn new() -> Self {
        let admin_url = std::env::var("TEST_DATABASE_URL").unwrap_or_else(|_| {
            panic!(
                "必須設定 TEST_DATABASE_URL 才可執行 M00-US-001 整合測試。\n\
                 本機：docker compose up -d postgres\n\
                 然後 export TEST_DATABASE_URL=postgres://lemon:lemon@127.0.0.1:5433/lemon\n\
                 CI：由 .github/workflows/ci.yml 的 postgres service 提供"
            )
        });

        let schema = format!("lt_test_{}", uuid::Uuid::new_v4().simple());

        let admin = PgPoolOptions::new()
            .max_connections(2)
            .connect(&admin_url)
            .await
            .expect("連線 TEST_DATABASE_URL 失敗");

        admin
            .execute(sqlx::query::<sqlx::Postgres>(
                lt_core::sql::audited_dynamic(format!("create schema \"{schema}\"")),
            ))
            .await
            .expect("建立測試 schema 失敗");

        let pool = PgPoolOptions::new()
            .max_connections(8)
            .connect_with(
                PgConnectOptions::from_str(&admin_url)
                    .expect("TEST_DATABASE_URL 格式錯誤")
                    .options([("search_path", schema.clone())]),
            )
            .await
            .expect("連線測試 schema 失敗");

        drop(admin);

        let db = Self {
            pool,
            schema,
            admin_url,
        };
        lt_foundation::db::migrate(&db.pool)
            .await
            .expect("foundation migration 必須成功");
        lt_identity::migrate(&db.pool)
            .await
            .expect("identity migration 必須成功");
        lt_catalog::migrate(&db.pool)
            .await
            .expect("catalog migration 必須成功");
        lt_inventory::migrate(&db.pool)
            .await
            .expect("inventory migration 必須成功");
        lt_accounting::migrate(&db.pool)
            .await
            .expect("accounting migration 必須成功");
        lt_pos::migrate(&db.pool)
            .await
            .expect("pos migration 必須成功");
        lt_purchasing::migrate(&db.pool)
            .await
            .expect("purchasing migration 必須成功");
        lt_plugins::migrate(&db.pool)
            .await
            .expect("plugins migration 必須成功");
        lt_enterprise::migrate(&db.pool)
            .await
            .expect("enterprise migration 必須成功");
        const AUDIT_SECRET: &str = "m08-integration-audit-secret-0123456789abcdef";
        std::env::set_var("LT_AUDIT_HMAC_SECRET", AUDIT_SECRET);
        lt_enterprise::configure_audit_secret(&db.pool, AUDIT_SECRET)
            .await
            .expect("audit attestation secret 必須由 owner 設定");
        db
    }

    /// 建立本測試資料庫的 API 狀態。
    pub fn app_state(&self) -> lt_api::AppState {
        lt_api::AppState::new(
            self.pool.clone(),
            String::from("0123456789abcdef0123456789abcdef"),
            3_600,
        )
    }

    /// 建立指向本測試資料庫的 API Router。
    pub fn router(&self) -> axum::Router {
        lt_api::build_router_with(self.app_state())
    }

    /// 關閉連線池並刪除測試 schema（測試尾呼叫）。
    pub async fn teardown(self) {
        self.pool.close().await;
        let admin = PgPool::connect(&self.admin_url)
            .await
            .expect("重連 admin 失敗");
        admin
            .execute(sqlx::query::<sqlx::Postgres>(
                lt_core::sql::audited_dynamic(format!("drop schema \"{}\" cascade", self.schema)),
            ))
            .await
            .expect("刪除測試 schema 失敗");
    }
}

/// 合法初始化請求 JSON。
pub fn setup_payload() -> serde_json::Value {
    serde_json::json!({
        "company_name": "Open LemonTree Retail Ltd.",
        "base_currency": "HKD",
        "admin_name": "陳大文",
        "admin_email": "admin@lemon.test",
        "admin_password": "Str0ng-Passw0rd!2026",
        "store_name": "中環旗艦店",
        "store_code": "S01",
        "warehouse_name": "中環主倉",
        "warehouse_code": "WH01"
    })
}

/// 送出請求並取回（狀態碼, JSON body）。
pub async fn send_json(
    app: axum::Router,
    request: axum::http::Request<axum::body::Body>,
) -> (axum::http::StatusCode, serde_json::Value) {
    use tower::ServiceExt;

    let response = app.oneshot(request).await.expect("router 必須可處理請求");
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 8 * 1024 * 1024)
        .await
        .expect("讀取 body 失敗");
    let value = if bytes.is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or_else(|error| {
            panic!(
                "回應必須係合法 JSON: {error}; body={}",
                String::from_utf8_lossy(&bytes)
            )
        })
    };
    (status, value)
}

/// 建立 POST JSON 請求。
pub fn post_json(path: &str, body: &serde_json::Value) -> axum::http::Request<axum::body::Body> {
    axum::http::Request::builder()
        .method("POST")
        .uri(path)
        .header("content-type", "application/json")
        .body(axum::body::Body::from(body.to_string()))
        .unwrap()
}

/// 建立 GET 請求（可選 Bearer token）。
#[allow(dead_code)]
pub fn get(path: &str, bearer: Option<&str>) -> axum::http::Request<axum::body::Body> {
    let mut builder = axum::http::Request::builder().method("GET").uri(path);
    if let Some(token) = bearer {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    builder.body(axum::body::Body::empty()).unwrap()
}
