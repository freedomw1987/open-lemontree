//! 探針：M01-foundation 環境設定 fail-fast 驗證（AC-4）。
//!
//! 覆蓋：缺項具名、格式錯誤具名、預設值、一次回報全部問題。

use std::collections::BTreeMap;

use lt_foundation::config::{
    validate, ConfigError, DEFAULT_BIND_ADDR, DEFAULT_DB_CONNECT_ATTEMPTS, DEFAULT_JWT_TTL_SECONDS,
    EXIT_CONFIG_ERROR, MIN_JWT_SECRET_LEN,
};

fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (String::from(*k), String::from(*v)))
        .collect()
}

fn valid_env() -> BTreeMap<String, String> {
    env(&[
        ("DATABASE_URL", "postgres://lemon:lemon@postgres:5432/lemon"),
        ("LT_JWT_SECRET", "0123456789abcdef0123456789abcdef"),
    ])
}

fn error_keys(errors: &[ConfigError]) -> Vec<&str> {
    errors.iter().map(ConfigError::key).collect()
}

#[test]
fn m01_foundation_config_accepts_valid_env_and_applies_defaults() {
    let cfg = validate(&valid_env()).expect("合法設定必須通過");

    assert_eq!(
        cfg.database_url,
        "postgres://lemon:lemon@postgres:5432/lemon"
    );
    assert_eq!(cfg.bind_addr, DEFAULT_BIND_ADDR);
    assert_eq!(cfg.jwt_ttl_seconds, DEFAULT_JWT_TTL_SECONDS);
    assert_eq!(cfg.socket_addr().port(), 8080);
}

#[test]
fn m01_foundation_config_missing_required_keys_are_named() {
    // Given 完全空白的環境
    let errors = validate(&BTreeMap::new()).expect_err("空環境必須被拒絕");

    // Then 每個缺項都以「環境變數名稱」具名回報（AC-4）
    let keys = error_keys(&errors);
    assert!(
        keys.contains(&"DATABASE_URL"),
        "必須點名 DATABASE_URL，實際：{keys:?}"
    );
    assert!(
        keys.contains(&"LT_JWT_SECRET"),
        "必須點名 LT_JWT_SECRET，實際：{keys:?}"
    );
    assert!(
        errors
            .iter()
            .all(|e| matches!(e, ConfigError::Missing { .. })),
        "空白環境必須全部歸類為 Missing"
    );
    // 一次回報全部問題（不只報第一個）
    assert_eq!(errors.len(), 2, "必須一次列出全部缺項");
    for error in &errors {
        let msg = error.reason();
        assert!(msg.contains(error.key()), "訊息必須包含變數名稱：{msg}");
        assert!(!msg.is_empty());
    }
}

#[test]
fn m01_foundation_config_blank_value_counts_as_missing() {
    let errors = validate(&env(&[("DATABASE_URL", "   "), ("LT_JWT_SECRET", "")]))
        .expect_err("空白值必須視同缺項");

    assert_eq!(error_keys(&errors), vec!["DATABASE_URL", "LT_JWT_SECRET"]);
}

#[test]
fn m01_foundation_config_rejects_wrong_database_url_scheme() {
    let mut e = valid_env();
    e.insert(
        String::from("DATABASE_URL"),
        String::from("mysql://root@db:3306/lt"),
    );

    let errors = validate(&e).expect_err("非 postgres 連線字串必須被拒絕");
    assert_eq!(error_keys(&errors), vec!["DATABASE_URL"]);
    match &errors[0] {
        ConfigError::Invalid { key, reason } => {
            assert_eq!(key, "DATABASE_URL");
            assert!(reason.contains("postgres://"), "須給修正建議：{reason}");
        }
        other => panic!("必須為 Invalid，實際 {other:?}"),
    }
}

#[test]
fn m01_foundation_config_rejects_short_or_placeholder_jwt_secret() {
    let mut short = valid_env();
    short.insert(
        String::from("LT_JWT_SECRET"),
        "x".repeat(MIN_JWT_SECRET_LEN - 1),
    );
    let errors = validate(&short).expect_err("過短密鑰必須被拒絕");
    assert_eq!(error_keys(&errors), vec!["LT_JWT_SECRET"]);

    let mut placeholder = valid_env();
    placeholder.insert(
        String::from("LT_JWT_SECRET"),
        String::from("replace-with-a-random-32-byte-secret"),
    );
    let errors = validate(&placeholder).expect_err("佔位密鑰必須被拒絕");
    assert_eq!(error_keys(&errors), vec!["LT_JWT_SECRET"]);

    // 邊界：剛好等於下限即通過
    let mut exactly_min = valid_env();
    exactly_min.insert(
        String::from("LT_JWT_SECRET"),
        "y".repeat(MIN_JWT_SECRET_LEN),
    );
    assert!(validate(&exactly_min).is_ok());
}

#[test]
fn m01_foundation_config_rejects_malformed_optional_values() {
    let mut e = valid_env();
    e.insert(String::from("LT_BIND_ADDR"), String::from("8080"));
    e.insert(String::from("LT_JWT_TTL_SECONDS"), String::from("-5"));
    e.insert(String::from("LT_DB_CONNECT_ATTEMPTS"), String::from("0"));

    let errors = validate(&e).expect_err("格式錯誤的選填值必須被拒絕");
    let keys = error_keys(&errors);
    assert!(keys.contains(&"LT_BIND_ADDR"), "實際：{keys:?}");
    assert!(keys.contains(&"LT_JWT_TTL_SECONDS"), "實際：{keys:?}");
    assert!(keys.contains(&"LT_DB_CONNECT_ATTEMPTS"), "實際：{keys:?}");
}

#[test]
fn m01_foundation_config_applies_database_retry_default() {
    assert_eq!(
        validate(&valid_env()).unwrap().db_connect_attempts,
        DEFAULT_DB_CONNECT_ATTEMPTS
    );

    let mut e = valid_env();
    e.insert(String::from("LT_DB_CONNECT_ATTEMPTS"), String::from("1"));
    assert_eq!(validate(&e).unwrap().db_connect_attempts, 1);
}

#[test]
fn m01_foundation_config_exit_code_is_distinct_from_panic() {
    assert_eq!(EXIT_CONFIG_ERROR, 78, "設定錯誤退出碼必須為 EX_CONFIG(78)");
    assert_ne!(EXIT_CONFIG_ERROR, 101, "不可與 Rust panic 退出碼混淆");
}
