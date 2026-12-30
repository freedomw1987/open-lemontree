//! Cluster role 測試的 panic-safe 收尾 guard；成功路徑完成後呼叫 `disarm`。

use sqlx::PgPool;

/// 只驗證本測試的 UUID 角色已回收，避免受共享叢集其他角色影響。
pub async fn assert_role_absent(pool: &PgPool, role: &str) {
    let remaining: i64 = sqlx::query_scalar("select count(*) from pg_roles where rolname=$1")
        .bind(role)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(remaining, 0, "temporary role 未回收：{role}");
}

/// Cluster role 必須係測試專用名，禁止 provisioning 測試改到 live `lt_app`。
pub fn assert_test_role_name(role: &str) {
    assert!(
        role.starts_with("lt_") && role != "lt_app",
        "TestRoleGuard only accepts isolated lt_* test roles, never live/shared role {role}"
    );
}

pub struct TestRoleGuard {
    admin_url: String,
    schema: String,
    role: String,
    armed: bool,
}

impl TestRoleGuard {
    pub fn new(admin_url: &str, schema: &str, role: &str) -> Self {
        assert_test_role_name(role);
        Self {
            admin_url: admin_url.to_string(),
            schema: schema.to_string(),
            role: role.to_string(),
            armed: true,
        }
    }

    pub fn disarm(mut self) {
        self.armed = false;
    }
}

impl Drop for TestRoleGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let admin_url = self.admin_url.clone();
        let schema = self.schema.clone();
        let role = self.role.clone();
        // Panic unwind 時不能依賴當前 Tokio runtime；用獨立 OS thread 做真 DB 收尾。
        let cleanup = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("建立 TestRoleGuard runtime 失敗");
            runtime.block_on(async move {
                let pool = PgPool::connect(&admin_url).await?;
                sqlx::raw_sql(lt_core::sql::audited_dynamic(format!(
                    "drop schema if exists \"{schema}\" cascade; drop role if exists \"{role}\";"
                )))
                .execute(&pool)
                .await?;
                pool.close().await;
                Ok::<(), sqlx::Error>(())
            })
        })
        .join();
        match cleanup {
            Ok(Ok(())) => {}
            Ok(Err(error)) => eprintln!("TestRoleGuard 清理失敗：{error}"),
            Err(_) => eprintln!(
                "TestRoleGuard 清理 thread panic：{}/{}",
                self.schema, self.role
            ),
        }
    }
}
