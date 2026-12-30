//! 統一錯誤回應格式（Error Envelope）。
//!
//! 契約來源：`docs/system-design.md` §5「統一錯誤回應格式（Error Envelope）」——
//! `code`（穩定機器可讀碼）、`message`（人類可讀修正建議）、`details`（欄位級驗證錯誤）、
//! `request_id`（追蹤用）。

use serde::Serialize;
use utoipa::ToSchema;

/// 穩定錯誤碼註冊表（machine-readable code registry）。
///
/// 序列化為 SCREAMING_SNAKE_CASE；`as_str()` 與序列化結果必須一致（有探針守護）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    /// 庫存不足（M04-inventory）
    InvInsufficientStock,
    /// 借貸不平（M05-accounting）
    AccUnbalancedJournal,
    /// Scope 權限不足（M02-identity）
    AuthScopeDenied,
    /// 需要 EE 授權（M08-enterprise）
    EeLicenseRequired,
    /// 系統已完成初始化，初始化端點已鎖定（M01-foundation）
    SetupAlreadyCompleted,
    /// 商品 SKU 重複（M03-catalog）
    CatalogSkuConflict,
    /// 商品條碼重複（M03-catalog）
    CatalogBarcodeConflict,
    /// 分頁參數超出文件化邊界（HTTP 400）
    InvalidPagination,
    /// 匯入 body 超過硬上限（HTTP 413）
    PayloadTooLarge,
    /// 匯入 Content-Type 不是 CSV／JSON（HTTP 400）
    UnsupportedFormat,
    /// 匯入內容不是合法 UTF-8（HTTP 400）
    InvalidEncoding,
    /// 匯入資料列超過硬上限（HTTP 400）
    TooManyRows,
    /// 其他結構化匯入格式錯誤（HTTP 400）
    InvalidImport,
    /// 通用欄位驗證錯誤
    ValidationError,
    /// 資源不存在
    NotFound,
    /// 路徑存在但 HTTP method 未註冊
    MethodNotAllowed,
    /// 未認證
    Unauthorized,
    /// 已存在／衝突
    Conflict,
    /// 伺服器內部錯誤
    InternalError,
    /// 依賴服務不可用
    ServiceUnavailable,
}

impl ErrorCode {
    /// 穩定機器可讀字串（與序列化結果一致，有探針守護）。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::InvInsufficientStock => "INV_INSUFFICIENT_STOCK",
            Self::AccUnbalancedJournal => "ACC_UNBALANCED_JOURNAL",
            Self::AuthScopeDenied => "AUTH_SCOPE_DENIED",
            Self::EeLicenseRequired => "EE_LICENSE_REQUIRED",
            Self::SetupAlreadyCompleted => "SETUP_ALREADY_COMPLETED",
            Self::CatalogSkuConflict => "CATALOG_SKU_CONFLICT",
            Self::CatalogBarcodeConflict => "CATALOG_BARCODE_CONFLICT",
            Self::InvalidPagination => "INVALID_PAGINATION",
            Self::PayloadTooLarge => "PAYLOAD_TOO_LARGE",
            Self::UnsupportedFormat => "UNSUPPORTED_FORMAT",
            Self::InvalidEncoding => "INVALID_ENCODING",
            Self::TooManyRows => "TOO_MANY_ROWS",
            Self::InvalidImport => "INVALID_IMPORT",
            Self::ValidationError => "VALIDATION_ERROR",
            Self::NotFound => "NOT_FOUND",
            Self::MethodNotAllowed => "METHOD_NOT_ALLOWED",
            Self::Unauthorized => "UNAUTHORIZED",
            Self::Conflict => "CONFLICT",
            Self::InternalError => "INTERNAL_ERROR",
            Self::ServiceUnavailable => "SERVICE_UNAVAILABLE",
        }
    }

    /// 對應的預設 HTTP 狀態碼。
    ///
    /// 註：`EE_LICENSE_REQUIRED` 用 `402 Payment Required`，語意上比 `403` 更精準
    /// （能力存在，但需付費授權）；CE 核心在其他情況下不受影響。
    pub fn http_status(&self) -> u16 {
        match self {
            Self::InvInsufficientStock => 409,
            Self::AccUnbalancedJournal => 422,
            Self::AuthScopeDenied => 403,
            Self::EeLicenseRequired => 402,
            Self::SetupAlreadyCompleted => 403,
            Self::CatalogSkuConflict | Self::CatalogBarcodeConflict => 409,
            Self::InvalidPagination => 400,
            Self::PayloadTooLarge => 413,
            Self::UnsupportedFormat
            | Self::InvalidEncoding
            | Self::TooManyRows
            | Self::InvalidImport => 400,
            Self::ValidationError => 422,
            Self::NotFound => 404,
            Self::MethodNotAllowed => 405,
            Self::Unauthorized => 401,
            Self::Conflict => 409,
            Self::InternalError => 500,
            Self::ServiceUnavailable => 503,
        }
    }
}

/// 欄位級驗證錯誤。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ErrorDetail {
    /// 出錯欄位（可為點分路徑，如 `lines[0].amount`）。
    pub field: String,
    /// 該欄位的人類可讀修正建議。
    pub message: String,
}

impl ErrorDetail {
    pub fn new(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            message: message.into(),
        }
    }
}

/// 領域層錯誤（不含傳輸層的 `request_id`）。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{code:?}: {message}")]
pub struct ApiError {
    code: ErrorCode,
    message: String,
    details: Vec<ErrorDetail>,
}

impl ApiError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            details: Vec::new(),
        }
    }

    pub fn with_detail(mut self, detail: ErrorDetail) -> Self {
        self.details.push(detail);
        self
    }

    pub fn code(&self) -> ErrorCode {
        self.code
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn details(&self) -> &[ErrorDetail] {
        &self.details
    }
}

/// 對外統一錯誤信封（wire contract）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ErrorEnvelope {
    pub code: ErrorCode,
    pub message: String,
    pub details: Vec<ErrorDetail>,
    pub request_id: Option<String>,
}

impl ErrorEnvelope {
    pub fn with_request_id(mut self, request_id: impl Into<String>) -> Self {
        self.request_id = Some(request_id.into());
        self
    }
}

impl From<ApiError> for ErrorEnvelope {
    fn from(err: ApiError) -> Self {
        Self {
            code: err.code,
            message: err.message,
            details: err.details,
            request_id: None,
        }
    }
}
