//! 探針：M01-foundation 首位管理員登入（AC-2「管理員可立即登入後台」）。
//!
//! 範圍：**只做 AC-2 所需嘅首位超級管理員登入**；完整 RBAC／角色矩陣屬 M02-identity。
//!
//! 需要真 PostgreSQL（見 `tests/common/mod.rs`）。

mod common;

use lt_foundation::auth::{self, AuthError};

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const TTL: i64 = 3_600;

#[test]
fn m01_foundation_password_hash_is_argon2id_and_salted() {
    let a = auth::hash_password("Str0ng-Passw0rd!2026").expect("雜湊必須成功");
    let b = auth::hash_password("Str0ng-Passw0rd!2026").expect("雜湊必須成功");

    assert!(a.starts_with("$argon2id$"), "必須為 Argon2id：{a}");
    assert_ne!(a, b, "相同密碼每次必須產生不同 salt（防彩虹表）");
    assert!(auth::verify_password("Str0ng-Passw0rd!2026", &a));
    assert!(auth::verify_password("Str0ng-Passw0rd!2026", &b));
    assert!(!auth::verify_password("wrong-password", &a));
    assert!(!auth::verify_password("Str0ng-Passw0rd!2026", "not-a-hash"));
}

#[test]
fn m01_foundation_token_round_trips_and_rejects_tampering() {
    let user = auth::AuthenticatedUser {
        id: uuid::Uuid::new_v4(),
        name: String::from("陳大文"),
        email: String::from("admin@lemon.test"),
        role: String::from(auth::SUPER_ADMIN_ROLE),
        organization_id: uuid::Uuid::new_v4(),
    };

    let token = auth::issue_token(SECRET, TTL, &user).expect("簽發 token 必須成功");
    let claims = auth::verify_token(SECRET, &token).expect("驗證 token 必須成功");

    assert_eq!(claims.sub, user.id.to_string());
    assert_eq!(claims.email, "admin@lemon.test");
    assert_eq!(claims.role, auth::SUPER_ADMIN_ROLE);
    assert_eq!(claims.org, user.organization_id.to_string());
    assert!(claims.exp > claims.iat, "必須帶有效期");

    // 換密鑰即不可驗證（防偽造）
    assert!(matches!(
        auth::verify_token("ffffffffffffffffffffffffffffffff", &token),
        Err(AuthError::Token(_))
    ));
    // 竄改 payload 即不可驗證
    assert!(matches!(
        auth::verify_token(SECRET, "aaa.bbb.ccc"),
        Err(AuthError::Token(_))
    ));
}

#[tokio::test]
async fn m01_foundation_initial_admin_can_login_with_issued_credentials() {
    let db = common::TestDb::new().await;
    lt_foundation::setup::run(&db.pool, common::sample_setup_request())
        .await
        .expect("初始化必須成功");

    // When 用初始化精靈填嘅帳密登入
    let (token, user) = auth::login(
        &db.pool,
        SECRET,
        TTL,
        "admin@lemon.test",
        "Str0ng-Passw0rd!2026",
    )
    .await
    .expect("首位管理員必須可登入");

    // Then 取得有效 token 且身份正確
    assert!(!token.is_empty());
    assert_eq!(user.email, "admin@lemon.test");
    assert_eq!(user.name, "陳大文");
    assert_eq!(user.role, auth::SUPER_ADMIN_ROLE);
    let claims = auth::verify_token(SECRET, &token).expect("token 必須可驗證");
    assert_eq!(claims.sub, user.id.to_string());

    // 大小寫不敏感（email 正規化）
    let (_, upper) = auth::login(
        &db.pool,
        SECRET,
        TTL,
        "ADMIN@Lemon.Test",
        "Str0ng-Passw0rd!2026",
    )
    .await
    .expect("email 必須大小寫不敏感");
    assert_eq!(upper.id, user.id);

    db.teardown().await;
}

#[tokio::test]
async fn m01_foundation_login_rejects_wrong_password_and_unknown_email() {
    let db = common::TestDb::new().await;
    lt_foundation::setup::run(&db.pool, common::sample_setup_request())
        .await
        .expect("初始化必須成功");

    let wrong_password = auth::login(&db.pool, SECRET, TTL, "admin@lemon.test", "wrong-password")
        .await
        .expect_err("錯密碼必須被拒");
    assert!(matches!(wrong_password, AuthError::InvalidCredentials));

    let unknown = auth::login(
        &db.pool,
        SECRET,
        TTL,
        "nobody@lemon.test",
        "Str0ng-Passw0rd!2026",
    )
    .await
    .expect_err("未知帳號必須被拒");
    assert!(
        matches!(unknown, AuthError::InvalidCredentials),
        "錯誤訊息不可洩漏帳號是否存在（user enumeration）"
    );

    db.teardown().await;
}
