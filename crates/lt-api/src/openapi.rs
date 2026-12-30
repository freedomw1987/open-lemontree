//! OpenAPI 3.1 規格自動生成（TECH-401 DoD-2）。
//!
//! 單一真相：Axum 路由（`utoipa_axum::routes!`）＋ Rust 型別（`#[derive(ToSchema)]`）。
//! `ApiDoc` 只補充靜態契約（info／servers／security scheme／共用 schema），
//! 路由本身由 [`router_and_doc`] 合併。

use utoipa::openapi::security::{Http, HttpAuthScheme, SecurityScheme};
use utoipa::{Modify, OpenApi};

use crate::routes::auth::{LoginRequest, LoginResponse};
use crate::routes::enterprise::{
    AuditLogEntry, AuditLogPage, BackupGuide, BackupStep, DatabaseDiagnostic, DiagnosticReport,
    EnterpriseFeaturesResponse, FeatureFlag, ImportLicenseRequest, ImportLicenseResponse,
    LicenseStatusResponse, QueueDiagnostic, WebhookDiagnostic,
};
use crate::routes::health::HealthResponse;
use crate::routes::import_export::{DryRunReport, ImportReport, ImportRowError};
use crate::routes::meta::SystemInfo;
use crate::routes::setup::SetupResponse;
use crate::state::AppState;
use lt_accounting::models::{
    Account, AccountLedgerLine, CreateAccount, JournalEntry, JournalLine, Page as AccountingPage,
    PartyBalanceRow, PostJournalInput, PostJournalLine, TrialBalance, TrialBalanceRow,
    UpdateAccount,
};
use lt_catalog::models::{
    Client, CreateClient, CreateProduct, CustomFieldDefinition, CustomFieldDisplay,
    CustomFieldInput, Product, UpdateClient, UpdateProduct,
};
use lt_foundation::auth::AuthenticatedUser;
use lt_foundation::db::{DatabaseHealth, DatabaseStatus};
use lt_foundation::setup::{
    AdminUser, Organization, SetupRequest, SetupResult, SetupStatus, Store, Warehouse,
};
use lt_identity::auth::RefreshRequest;
use lt_identity::models::{
    CreateEmployee, CreateRole, CreateStore, CreateWarehouse, Employee, Role,
    Store as IdentityStore, UpdateEmployee, UpdateRole, UpdateStore, UpdateWarehouse,
    Warehouse as IdentityWarehouse,
};
use lt_identity::permissions::{PermissionDefinition, PermissionGroup};
use lt_inventory::models::{
    CreateStockTake, CreateTransfer, FifoCostLayer, StockBalance, StockIssueInput, StockLedger,
    StockReceiptInput, StockTake, StockTakeLine, StockTakeLineInput, StockTransfer, TransferLine,
    TransferLineInput,
};
use lt_plugins::models::{
    BatchResend, BatchResendResult, CreatePlugin, CreatePluginToken, CustomFieldsPatch,
    EventSchemaView, Page as PluginPage, Plugin, PluginCreated, PluginToken, PluginTokenCreated,
    UpdatePlugin, WebhookDelivery,
};
use lt_pos::models::{
    CheckoutLineInput, CheckoutRequest, DayClose, DayCloseEntry, DayCloseEntryPage, DiscountInput,
    FifoAllocation as PosFifoAllocation, Page as PosPage, PaymentInput, PaymentSummary, PosProduct,
    RefundLineInput, RefundRequest, SalesOrder, SalesOrderLine, SalesPayment, SalesReturn,
    SalesReturnLine,
};
use lt_purchasing::models::{
    CreateSupplier, Page as PurchasingPage, PurchaseLineInput, PurchaseOrder, PurchaseOrderLine,
    PurchaseReturn, PurchaseReturnLine, ReceivePurchaseInput, ReturnLineInput, ReturnPurchaseInput,
    Supplier, UpdateSupplier,
};

/// 掛入 Bearer 認證 scheme。
struct SecurityAddon;

impl Modify for SecurityAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        if let Some(components) = openapi.components.as_mut() {
            components.add_security_scheme(
                "bearerAuth",
                SecurityScheme::Http(Http::new(HttpAuthScheme::Bearer)),
            );
        }
    }
}

/// 靜態 OpenAPI 契約（info／servers／共用 schema／security）。
#[derive(OpenApi)]
#[openapi(
    info(
        title = "Open LemonTree Core API",
        version = "0.1.0",
        description = "Open LemonTree 開源 ERP 核心 API。由 Rust 路由與型別自動生成（OpenAPI 3.1），\
供 web-admin／pos-terminal 前端與外部 Plugin SDK 生成型別。",
        license(name = "Apache-2.0", identifier = "Apache-2.0")
    ),
    servers(
        (url = "http://localhost:8080", description = "本機 Docker Compose 預設"),
    ),
    components(schemas(
        HealthResponse,
        LicenseStatusResponse,
        FeatureFlag,
        EnterpriseFeaturesResponse,
        ImportLicenseRequest,
        ImportLicenseResponse,
        AuditLogEntry,
        AuditLogPage,
        DatabaseDiagnostic,
        QueueDiagnostic,
        WebhookDiagnostic,
        DiagnosticReport,
        BackupGuide,
        BackupStep,
        SystemInfo,
        DryRunReport,
        ImportReport,
        ImportRowError,
        LoginRequest,
        LoginResponse,
        RefreshRequest,
        Product,
        CreateProduct,
        UpdateProduct,
        Client,
        CreateClient,
        UpdateClient,
        CustomFieldDefinition,
        CustomFieldInput,
        CustomFieldDisplay,
        Employee,
        CreateEmployee,
        UpdateEmployee,
        Role,
        CreateRole,
        UpdateRole,
        IdentityStore,
        CreateStore,
        UpdateStore,
        IdentityWarehouse,
        CreateWarehouse,
        UpdateWarehouse,
        PermissionDefinition,
        PermissionGroup,
        StockBalance,
        StockLedger,
        FifoCostLayer,
        StockReceiptInput,
        StockIssueInput,
        StockTransfer,
        CreateTransfer,
        TransferLine,
        TransferLineInput,
        StockTake,
        CreateStockTake,
        StockTakeLine,
        StockTakeLineInput,
        CheckoutRequest,
        CheckoutLineInput,
        DiscountInput,
        PaymentInput,
        SalesOrder,
        SalesOrderLine,
        SalesPayment,
        PosFifoAllocation,
        RefundRequest,
        RefundLineInput,
        SalesReturn,
        SalesReturnLine,
        DayClose,
        DayCloseEntry,
        DayCloseEntryPage,
        PaymentSummary,
        PosProduct,
        PosPage<SalesOrder>,
        PosPage<PosProduct>,
        Supplier,
        CreateSupplier,
        UpdateSupplier,
        PurchaseLineInput,
        ReceivePurchaseInput,
        PurchaseOrderLine,
        PurchaseOrder,
        ReturnLineInput,
        ReturnPurchaseInput,
        PurchaseReturnLine,
        PurchaseReturn,
        PurchasingPage<Supplier>,
        PurchasingPage<PurchaseOrder>,
        Account,
        CreateAccount,
        UpdateAccount,
        JournalEntry,
        JournalLine,
        PostJournalInput,
        PostJournalLine,
        AccountLedgerLine,
        TrialBalance,
        TrialBalanceRow,
        PartyBalanceRow,
        AccountingPage<JournalEntry>,
        AccountingPage<AccountLedgerLine>,
        AccountingPage<Account>,
        SetupRequest,
        SetupResponse,
        SetupResult,
        SetupStatus,
        Organization,
        Store,
        Warehouse,
        AdminUser,
        AuthenticatedUser,
        DatabaseHealth,
        DatabaseStatus,
        lt_core::ErrorEnvelope,
        lt_core::ErrorDetail,
        lt_events::EventEnvelope,
        Plugin,
        CreatePlugin,
        UpdatePlugin,
        PluginCreated,
        PluginToken,
        CreatePluginToken,
        PluginTokenCreated,
        WebhookDelivery,
        BatchResend,
        BatchResendResult,
        CustomFieldsPatch,
        EventSchemaView,
        PluginPage<Plugin>,
        PluginPage<WebhookDelivery>,
    )),
    modifiers(&SecurityAddon),
    security(("bearerAuth" = []))
)]
pub struct ApiDoc;

/// 由路由與型別生成完整 OpenAPI 3.1 文件。
pub fn build_openapi() -> utoipa::openapi::OpenApi {
    router_and_doc().1
}

/// 回傳（Axum Router, OpenAPI 文件）—— 兩者由同一份路由定義衍生，永不分歧。
pub fn router_and_doc() -> (axum::Router<AppState>, utoipa::openapi::OpenApi) {
    let router = utoipa_axum::router::OpenApiRouter::<AppState>::with_openapi(ApiDoc::openapi());
    let (router, mut doc) = crate::routes::register(router).split_for_parts();
    normalize_response_descriptions(&mut doc);
    (router, doc)
}

/// utoipa compact responses 在省略 description 時會違反 OpenAPI struct rule；於單一生成層補齊，
/// 永不手改輸出 JSON，亦保留手寫 description 的精確語意。
fn normalize_response_descriptions(doc: &mut utoipa::openapi::OpenApi) {
    for item in doc.paths.paths.values_mut() {
        let operations = [
            &mut item.get,
            &mut item.put,
            &mut item.post,
            &mut item.delete,
            &mut item.options,
            &mut item.head,
            &mut item.patch,
            &mut item.trace,
            &mut item.query,
        ];
        for operation in operations.into_iter().flatten() {
            for (status, response) in &mut operation.responses.responses {
                if let utoipa::openapi::RefOr::T(response) = response {
                    if response.description.is_empty() {
                        response.description = match status.as_str() {
                            "200" => "請求成功",
                            "201" => "建立成功",
                            "204" => "操作成功，無回應內容",
                            "400" => "請求格式錯誤",
                            "401" => "未認證",
                            "403" => "權限不足",
                            "404" => "資料不存在",
                            "405" => "HTTP method 不支援",
                            "409" => "業務衝突",
                            "413" => "請求內容過大",
                            "422" => "欄位驗證失敗",
                            "500" => "伺服器內部錯誤",
                            "503" => "服務暫時不可用",
                            _ => "API 回應",
                        }
                        .to_string();
                    }
                }
            }
        }
    }
}
