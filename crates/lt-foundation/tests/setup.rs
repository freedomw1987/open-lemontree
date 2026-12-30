//! 探針：M01-foundation 首次初始化、防重入鎖定與資料持久化（AC-2／AC-3）。
//!
//! 需要真 PostgreSQL（見 `tests/common/mod.rs`）。

mod common;

use lt_foundation::setup::{self, SetupError};

#[tokio::test]
async fn m01_foundation_fresh_database_reports_not_initialized() {
    let db = common::TestDb::new().await;

    let status = setup::status(&db.pool).await.expect("讀取初始化狀態失敗");
    assert!(!status.initialized, "全新資料庫必須為未初始化");
    assert!(status.organization_name.is_none());

    db.teardown().await;
}

#[tokio::test]
async fn m01_foundation_setup_creates_org_admin_store_and_default_warehouse() {
    let db = common::TestDb::new().await;

    let result = setup::run(&db.pool, common::sample_setup_request())
        .await
        .expect("首次初始化必須成功");

    // Then 四項主檔齊備（AC-2）
    assert_eq!(result.organization.name, "Open LemonTree Retail Ltd.");
    assert_eq!(result.organization.base_currency, "HKD");
    assert_eq!(result.admin.email, "admin@lemon.test");
    assert_eq!(result.admin.role, setup::SUPER_ADMIN_ROLE);
    assert_eq!(result.store.code, "S01");
    assert_eq!(result.warehouse.code, "WH01");
    assert!(result.warehouse.is_default, "首間倉庫必須為預設倉庫");

    let status = setup::status(&db.pool).await.unwrap();
    assert!(status.initialized, "初始化後狀態必須為已初始化");
    assert_eq!(
        status.organization_name.as_deref(),
        Some("Open LemonTree Retail Ltd.")
    );

    // 密碼必須以 Argon2id 雜湊落庫，且明文永不落庫
    let hash: String = sqlx::query_scalar("select password_hash from users where email = $1")
        .bind("admin@lemon.test")
        .fetch_one(&db.pool)
        .await
        .expect("必須寫入 admin 帳號");
    assert!(
        hash.starts_with("$argon2id$"),
        "密碼必須為 Argon2id 雜湊，實際：{hash}"
    );
    assert!(!hash.contains("Str0ng-Passw0rd!2026"), "明文絕不可落庫");

    let super_admin: bool = sqlx::query_scalar("select is_super_admin from users")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert!(super_admin, "首位管理員必須標記為超級管理員");

    let stores: i64 = sqlx::query_scalar("select count(*) from stores")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let warehouses: i64 = sqlx::query_scalar("select count(*) from warehouses")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!((stores, warehouses), (1, 1));

    db.teardown().await;
}

#[tokio::test]
async fn m01_foundation_second_setup_call_is_locked_and_writes_nothing() {
    let db = common::TestDb::new().await;
    setup::run(&db.pool, common::sample_setup_request())
        .await
        .expect("首次初始化必須成功");

    // When 再次呼叫初始化（AC-2：端點必須鎖定）
    let err = setup::run(&db.pool, common::sample_setup_request())
        .await
        .expect_err("第二次初始化必須被拒絕");

    assert!(
        matches!(err, SetupError::AlreadyInitialized),
        "必須回 AlreadyInitialized（HTTP 403），實際：{err:?}"
    );

    // Then 資料完全冇被重複寫入
    let organizations: i64 = sqlx::query_scalar("select count(*) from organizations")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let users: i64 = sqlx::query_scalar("select count(*) from users")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let stores: i64 = sqlx::query_scalar("select count(*) from stores")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let warehouses: i64 = sqlx::query_scalar("select count(*) from warehouses")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(
        (organizations, users, stores, warehouses),
        (1, 1, 1, 1),
        "重複初始化不可寫入任何資料"
    );

    db.teardown().await;
}

#[tokio::test]
async fn m01_foundation_concurrent_setup_only_one_wins() {
    let db = common::TestDb::new().await;

    // When 4 個併發初始化請求同時抵達
    let mut handles = Vec::new();
    for _ in 0..4 {
        let pool = db.pool.clone();
        handles.push(tokio::spawn(async move {
            setup::run(&pool, common::sample_setup_request()).await
        }));
    }

    let mut ok = 0;
    let mut locked = 0;
    for handle in handles {
        match handle.await.expect("task 不可 panic") {
            Ok(_) => ok += 1,
            Err(SetupError::AlreadyInitialized) => locked += 1,
            Err(other) => panic!("併發初始化出現非預期錯誤：{other:?}"),
        }
    }

    // Then 恰好 1 個成功、其餘被鎖（無 race）
    assert_eq!((ok, locked), (1, 3), "併發下必須恰好一個成功");

    let users: i64 = sqlx::query_scalar("select count(*) from users")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(users, 1, "併發下不可建立多個管理員");

    db.teardown().await;
}

#[tokio::test]
async fn m01_foundation_data_survives_restart_and_migration_is_idempotent() {
    let db = common::TestDb::new().await;
    let result = setup::run(&db.pool, common::sample_setup_request())
        .await
        .expect("首次初始化必須成功");
    let admin_id = result.admin.id;

    // When 模擬容器重啟：關閉連線池 → 重新連線 → 再次自動執行 migration
    let pool = db.reconnect().await;
    lt_foundation::db::migrate(&pool)
        .await
        .expect("重啟後 migration 必須可重複執行（冪等）");

    // Then 資料完整保留且唔會重新初始化（AC-3）
    let status = setup::status(&pool).await.unwrap();
    assert!(status.initialized, "重啟後仍必須為已初始化");
    assert_eq!(
        status.organization_name.as_deref(),
        Some("Open LemonTree Retail Ltd.")
    );

    let same_admin: uuid::Uuid = sqlx::query_scalar("select id from users where email = $1")
        .bind("admin@lemon.test")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(same_admin, admin_id, "重啟後帳號必須係同一筆");

    let err = setup::run(&pool, common::sample_setup_request())
        .await
        .expect_err("重啟後初始化端點必須仍為鎖定");
    assert!(matches!(err, SetupError::AlreadyInitialized));

    let stores: i64 = sqlx::query_scalar("select count(*) from stores")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stores, 1, "重啟不可重複建立門店");

    pool.close().await;
    db.teardown().await;
}

#[tokio::test]
async fn m01_foundation_setup_rejects_invalid_payload_without_writing() {
    let db = common::TestDb::new().await;

    let mut req = common::sample_setup_request();
    req.company_name = String::from("   ");
    req.admin_email = String::from("not-an-email");
    req.admin_password = String::from("short");
    req.store_name = String::new();
    req.warehouse_name = String::new();
    req.base_currency = Some(String::from("HKDX"));

    let err = setup::run(&db.pool, req)
        .await
        .expect_err("非法 payload 必須被拒絕");

    match err {
        SetupError::Validation(details) => {
            let fields: Vec<&str> = details.iter().map(|d| d.field.as_str()).collect();
            for expected in [
                "company_name",
                "admin_email",
                "admin_password",
                "store_name",
                "warehouse_name",
                "base_currency",
            ] {
                assert!(
                    fields.contains(&expected),
                    "必須逐欄回報 {expected}，實際：{fields:?}"
                );
            }
            assert!(details.iter().all(|d| !d.message.is_empty()));
        }
        other => panic!("必須為 Validation，實際：{other:?}"),
    }

    // Then 驗證失敗不可寫入任何資料，亦不可鎖定初始化
    let status = setup::status(&db.pool).await.unwrap();
    assert!(!status.initialized, "驗證失敗不可鎖定初始化");
    let orgs: i64 = sqlx::query_scalar("select count(*) from organizations")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(orgs, 0, "驗證失敗不可寫入組織");

    db.teardown().await;
}

#[test]
fn m01_foundation_setup_validation_is_pure_and_field_level() {
    let mut req = common::sample_setup_request();
    req.admin_password = String::from("12345678901"); // 11 字元，低於下限
    let details = setup::validate_request(&req).expect_err("過短密碼必須被拒絕");
    assert_eq!(details.len(), 1);
    assert_eq!(details[0].field, "admin_password");
    assert!(
        details[0].message.contains("12"),
        "訊息須講清楚要求：{}",
        details[0].message
    );

    assert!(setup::validate_request(&common::sample_setup_request()).is_ok());
}

#[test]
fn m01_foundation_setup_defaults_store_and_warehouse_codes() {
    let mut req = common::sample_setup_request();
    req.store_code = None;
    req.warehouse_code = None;
    req.base_currency = None;

    let normalized = setup::normalize(req).expect("預設值必須可套用");
    assert_eq!(normalized.store_code, "S01");
    assert_eq!(normalized.warehouse_code, "WH01");
    assert_eq!(normalized.base_currency, "HKD");
}
