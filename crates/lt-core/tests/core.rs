//! lt-core 探針（Module M01-foundation）。
//!
//! 對應 TECH-401 DoD-1：統一錯誤回應格式、結構化日誌、SQLx 0.9 查詢限制。

use std::io::{self, Write};
use std::sync::{Arc, Mutex};

use lt_core::error::{ApiError, ErrorCode, ErrorDetail, ErrorEnvelope};
use lt_core::logging::LogFormat;
use lt_core::sql;

#[test]
fn m01_core_error_envelope_matches_unified_contract() {
    let err = ApiError::new(ErrorCode::InvInsufficientStock, "庫存不足，請調整數量")
        .with_detail(ErrorDetail::new("qty", "可用庫存為 3"));
    let envelope = ErrorEnvelope::from(err).with_request_id("req-123");
    let v = serde_json::to_value(&envelope).unwrap();

    assert_eq!(v["code"], "INV_INSUFFICIENT_STOCK");
    assert_eq!(v["message"], "庫存不足，請調整數量");
    assert_eq!(v["details"][0]["field"], "qty");
    assert_eq!(v["details"][0]["message"], "可用庫存為 3");
    assert_eq!(v["request_id"], "req-123");

    let keys: std::collections::BTreeSet<String> = v.as_object().unwrap().keys().cloned().collect();
    let expected: std::collections::BTreeSet<String> = ["code", "details", "message", "request_id"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert_eq!(
        keys, expected,
        "錯誤信封欄位必須固定為 code/message/details/request_id"
    );
}

#[test]
fn m01_core_error_code_serializes_to_stable_screaming_snake() {
    let cases = [
        (ErrorCode::InvInsufficientStock, "INV_INSUFFICIENT_STOCK"),
        (ErrorCode::AccUnbalancedJournal, "ACC_UNBALANCED_JOURNAL"),
        (ErrorCode::AuthScopeDenied, "AUTH_SCOPE_DENIED"),
        (ErrorCode::EeLicenseRequired, "EE_LICENSE_REQUIRED"),
        (ErrorCode::CatalogSkuConflict, "CATALOG_SKU_CONFLICT"),
        (
            ErrorCode::CatalogBarcodeConflict,
            "CATALOG_BARCODE_CONFLICT",
        ),
        (ErrorCode::ValidationError, "VALIDATION_ERROR"),
        (ErrorCode::NotFound, "NOT_FOUND"),
        (ErrorCode::MethodNotAllowed, "METHOD_NOT_ALLOWED"),
        (ErrorCode::InternalError, "INTERNAL_ERROR"),
    ];
    for (code, expected) in cases {
        assert_eq!(code.as_str(), expected, "as_str 必須穩定");
        assert_eq!(
            serde_json::to_value(code).unwrap(),
            serde_json::Value::String(expected.to_string()),
            "序列化結果必須同 as_str 一致"
        );
    }
}

#[test]
fn m01_core_error_code_maps_to_default_http_status() {
    assert_eq!(ErrorCode::InvInsufficientStock.http_status(), 409);
    assert_eq!(ErrorCode::AccUnbalancedJournal.http_status(), 422);
    assert_eq!(ErrorCode::ValidationError.http_status(), 422);
    assert_eq!(ErrorCode::AuthScopeDenied.http_status(), 403);
    assert_eq!(ErrorCode::EeLicenseRequired.http_status(), 402);
    assert_eq!(ErrorCode::CatalogSkuConflict.http_status(), 409);
    assert_eq!(ErrorCode::CatalogBarcodeConflict.http_status(), 409);
    assert_eq!(ErrorCode::NotFound.http_status(), 404);
    assert_eq!(ErrorCode::MethodNotAllowed.http_status(), 405);
    assert_eq!(ErrorCode::InternalError.http_status(), 500);
}

#[test]
fn m01_core_sqlx_09_query_requires_static_str_or_audited_dynamic() {
    use sqlx::Execute;

    static STATIC_SQL: &str = "SELECT qty FROM stock_balances WHERE product_id = $1 FOR UPDATE";
    let static_query = sqlx::query::<sqlx::Postgres>(sql::static_sql(STATIC_SQL));
    assert_eq!(static_query.sql(), STATIC_SQL);

    let dynamic = format!("SELECT qty FROM stock_balances WHERE product_id = ${}", 1);
    let dynamic_query = sqlx::query::<sqlx::Postgres>(sql::audited_dynamic(dynamic.clone()));
    assert_eq!(dynamic_query.sql(), dynamic);
}

#[test]
fn m01_core_log_format_parses_env_value() {
    assert_eq!(LogFormat::parse(Some("json")), LogFormat::Json);
    assert_eq!(LogFormat::parse(Some("JSON")), LogFormat::Json);
    assert_eq!(LogFormat::parse(Some("pretty")), LogFormat::Pretty);
    assert_eq!(
        LogFormat::parse(None),
        LogFormat::Pretty,
        "未設定時預設人類可讀"
    );
    assert_eq!(
        LogFormat::parse(Some("weird")),
        LogFormat::Pretty,
        "未知值回退預設"
    );
}

#[derive(Clone, Default)]
struct SharedSink(Arc<Mutex<Vec<u8>>>);

impl SharedSink {
    fn take(self) -> String {
        let bytes = self.0.lock().unwrap().clone();
        String::from_utf8(bytes).unwrap()
    }
}

struct SinkWriter(SharedSink);

impl Write for SinkWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0 .0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn m01_core_structured_log_emits_json_with_fields() {
    let sink = SharedSink::default();
    let writer_sink = sink.clone();
    let subscriber = tracing_subscriber::fmt()
        .json()
        .with_writer(move || SinkWriter(writer_sink.clone()))
        .finish();

    tracing::subscriber::with_default(subscriber, || {
        tracing::info!(request_id = "req-1", route = "/health", "request completed");
    });

    let out = sink.take();
    let line = out.lines().last().expect("至少應輸出一行日誌");
    let v: serde_json::Value = serde_json::from_str(line).expect("結構化日誌必須係合法 JSON");
    assert_eq!(v["level"], "INFO");
    assert_eq!(v["fields"]["request_id"], "req-1");
    assert_eq!(v["fields"]["route"], "/health");
    assert!(v["timestamp"].is_string(), "結構化日誌須帶時間戳");
}
