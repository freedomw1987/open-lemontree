//! 測試用 PostgreSQL harness（M01-foundation）。
//!
//! 每個測試取得**獨立 schema**（`lt_test_<uuid>`），避免測試互相污染；
//! 需要真資料庫：以 `TEST_DATABASE_URL` 指定（CI 由 `services.postgres` 提供，
//! 本機可用 `docker compose up -d postgres` 後指向 127.0.0.1:5433）。
//!
//! 未設定 `TEST_DATABASE_URL` 時**大聲失敗**（不靜默跳過），
//! 因為靜默跳過等同假報通過（dav-developer 探針紀律）。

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
                "必須設定 TEST_DATABASE_URL 才可執行 M01-foundation 整合測試。\n\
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
            .connect_with(schema_options(&admin_url, &schema))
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
            .expect("migration 必須成功（AC-1／DoD）");
        db
    }

    /// 模擬「容器重啟」：關閉現有連線池後，以相同 schema 重新建立連線池。
    ///
    /// 只由 `tests/setup.rs` 使用；其他測試二進位檔共用本 harness，故允許未使用。
    #[allow(dead_code)]
    pub async fn reconnect(&self) -> PgPool {
        self.pool.close().await;
        PgPoolOptions::new()
            .max_connections(4)
            .connect_with(schema_options(&self.admin_url, &self.schema))
            .await
            .expect("重啟後必須可重新連線")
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

/// 以 `search_path` 指向測試 schema 的連線選項。
fn schema_options(admin_url: &str, schema: &str) -> PgConnectOptions {
    PgConnectOptions::from_str(admin_url)
        .expect("TEST_DATABASE_URL 格式錯誤")
        .options([("search_path", schema)])
}

/// 建立合法的初始化請求（個別測試再按需改欄位）。
pub fn sample_setup_request() -> lt_foundation::setup::SetupRequest {
    lt_foundation::setup::SetupRequest {
        company_name: String::from("Open LemonTree Retail Ltd."),
        base_currency: Some(String::from("HKD")),
        admin_name: String::from("陳大文"),
        admin_email: String::from("admin@lemon.test"),
        admin_password: String::from("Str0ng-Passw0rd!2026"),
        store_name: String::from("中環旗艦店"),
        store_code: Some(String::from("S01")),
        warehouse_name: String::from("中環主倉"),
        warehouse_code: Some(String::from("WH01")),
    }
}
