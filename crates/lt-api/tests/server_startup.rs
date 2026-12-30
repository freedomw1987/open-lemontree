//! 探針：M00-US-001 AC-4 —— 啟動期 fail-fast。
//!
//! 以**真實二進位**驗證：必要環境變數缺失／格式錯誤時，
//! 服務必須清楚輸出**缺少的設定項目名稱**並以**非零退出碼**中止，
//! 絕不進入半啟動狀態（不會開始監聽）。

use std::process::{Command, Output};

/// 以指定環境變數（清空繼承）啟動 `lt-server`。
fn run_server(envs: &[(&str, &str)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_lt-server"));
    command.env_clear().env("LT_LOG_FORMAT", "pretty");
    for (key, value) in envs {
        command.env(key, value);
    }
    command.output().expect("必須可執行 lt-server")
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).to_string()
}

#[test]
fn m01_foundation_server_aborts_naming_every_missing_env_var() {
    // Given 完全空白環境
    let output = run_server(&[]);

    // Then 非零退出碼（EX_CONFIG = 78，與 panic 101 區隔）
    assert_eq!(
        output.status.code(),
        Some(78),
        "必須以 78 中止；stderr：{}",
        stderr(&output)
    );

    // And 清楚點名每一個缺失項目（AC-4）
    let message = stderr(&output);
    assert!(
        message.contains("DATABASE_URL"),
        "必須點名 DATABASE_URL：{message}"
    );
    assert!(
        message.contains("LT_JWT_SECRET"),
        "必須點名 LT_JWT_SECRET：{message}"
    );
    assert!(
        message.contains("啟動中止"),
        "必須有明確中止訊息：{message}"
    );
    assert!(message.contains("退出碼 78"), "必須講清楚退出碼：{message}");
}

#[test]
fn m01_foundation_server_aborts_on_malformed_values() {
    let output = run_server(&[
        ("DATABASE_URL", "mysql://root@db:3306/lt"),
        ("LT_JWT_SECRET", "too-short"),
    ]);

    assert_eq!(output.status.code(), Some(78));

    let message = stderr(&output);
    assert!(message.contains("DATABASE_URL"), "{message}");
    assert!(message.contains("postgres://"), "須給修正建議：{message}");
    assert!(message.contains("LT_JWT_SECRET"), "{message}");
    assert!(message.contains("32"), "須講清楚長度要求：{message}");
}

#[test]
fn m01_foundation_server_aborts_without_leaking_secrets_when_database_unreachable() {
    // Given 合法設定，但資料庫不可達（重試次數降為 1 以縮短測試時間）
    let output = run_server(&[
        (
            "DATABASE_URL",
            "postgres://lemon:sup3r-s3cret@127.0.0.1:1/lemon",
        ),
        ("LT_JWT_SECRET", "0123456789abcdef0123456789abcdef"),
        ("LT_DB_CONNECT_ATTEMPTS", "1"),
    ]);

    // Then 非零退出碼（連線失敗為一般啟動錯誤 1，非設定錯誤 78）
    assert_eq!(
        output.status.code(),
        Some(1),
        "連線失敗必須以 1 中止；stderr：{}",
        stderr(&output)
    );

    let message = stderr(&output);
    assert!(message.contains("啟動中止"), "{message}");
    // 去敏：日誌與 stderr 絕不可洩漏密碼
    assert!(
        !message.contains("sup3r-s3cret"),
        "啟動失敗訊息不可洩漏資料庫密碼：{message}"
    );
}
