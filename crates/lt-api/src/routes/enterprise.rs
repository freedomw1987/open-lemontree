//! M08 CE／EE License、append-only Audit 查詢／匯出、去敏診斷與備份指引。

use std::collections::BTreeMap;

use axum::extract::rejection::JsonRejection;
use axum::extract::{Extension, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{DateTime, Utc};
use lt_core::{ApiError, ErrorCode};
use lt_enterprise::features::EnterpriseFeature;
use lt_enterprise::license::{LicenseState, LicenseStatus, LicenseTier};
use lt_identity::AuthContext;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::state::AppState;

const OPS: &str = "ops:read";
const MANAGE: &str = "identity:manage";
const AUDIT_READ: &str = "audit:read";
const AUDIT_EXPORT: &str = "audit:export";
const MAX_PAGE_SIZE: i64 = 100;
const MAX_PAGE: i64 = 1_000_000;

fn pool(state: &AppState) -> Result<&PgPool, Response> {
    state.db.as_ref().ok_or_else(|| {
        crate::error::render(ApiError::new(
            ErrorCode::ServiceUnavailable,
            "資料庫尚未就緒",
        ))
    })
}

fn require(state: &AppState, feature: EnterpriseFeature) -> Result<(), Response> {
    state
        .license_validator
        .require(feature)
        .map_err(crate::error::render)
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LicenseStatusResponse {
    pub tier: String,
    pub state: String,
    pub license_id: Option<String>,
    pub organization: Option<String>,
    pub expires_at: Option<String>,
    pub grace_period_ends_at: Option<String>,
    pub renewal_required: bool,
    pub features: Vec<String>,
}

impl From<LicenseStatus> for LicenseStatusResponse {
    fn from(status: LicenseStatus) -> Self {
        Self {
            tier: match status.tier {
                LicenseTier::Ce => "CE".into(),
                LicenseTier::Ee => "EE".into(),
            },
            state: match status.state {
                LicenseState::Unlicensed => "unlicensed",
                LicenseState::Invalid => "invalid",
                LicenseState::Active => "active",
                LicenseState::GracePeriod => "grace_period",
                LicenseState::Expired => "expired",
            }
            .into(),
            license_id: status.license_id,
            organization: status.organization,
            expires_at: status.expires_at,
            grace_period_ends_at: status.grace_period_ends_at,
            renewal_required: status.renewal_required,
            features: status.features,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FeatureFlag {
    pub feature: String,
    pub enabled: bool,
    pub available: bool,
    pub note: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EnterpriseFeaturesResponse {
    pub license: LicenseStatusResponse,
    pub features: Vec<FeatureFlag>,
}

#[utoipa::path(get, path = "/api/v1/enterprise/status", tag = "enterprise",
    summary = "目前 CE／EE 授權狀態", description = "需要 ops:read；回傳去敏 License 狀態與續約提醒。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(OPS))),
    responses((status = 200, description = "去敏授權狀態", body = LicenseStatusResponse),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope), (status = 403, description = "缺少 ops:read", body = lt_core::ErrorEnvelope)))]
pub async fn enterprise_status(State(state): State<AppState>) -> Response {
    (
        StatusCode::OK,
        Json(LicenseStatusResponse::from(
            state.license_validator.status(),
        )),
    )
        .into_response()
}

#[utoipa::path(get, path = "/api/v1/enterprise/features", tag = "enterprise",
    summary = "CE／EE 功能旗標", description = "需要 ops:read；Official Plugins 回報已接入的 M07 框架，EE 旗標仍由即時 License 控制。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(OPS))),
    responses((status = 200, description = "功能旗標與可用性", body = EnterpriseFeaturesResponse),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope), (status = 403, description = "缺少 ops:read", body = lt_core::ErrorEnvelope)))]
pub async fn features(State(state): State<AppState>) -> Response {
    let features = EnterpriseFeature::ALL
        .into_iter()
        .map(|feature| FeatureFlag {
            feature: feature.as_str().into(),
            enabled: state.license_validator.is_feature_enabled(feature),
            available: true,
            note: if feature == EnterpriseFeature::OfficialPlugins {
                "M07 插件框架已接入；官方行業插件能力仍由 EE License 控制".into()
            } else {
                "由即時離線 License 狀態控制".into()
            },
        })
        .collect();
    (
        StatusCode::OK,
        Json(EnterpriseFeaturesResponse {
            license: state.license_validator.status().into(),
            features,
        }),
    )
        .into_response()
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ImportLicenseRequest {
    pub license: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ImportLicenseResponse {
    pub verified: bool,
    pub status: LicenseStatusResponse,
}

#[utoipa::path(post, path = "/api/v1/enterprise/license", tag = "enterprise",
    summary = "匯入 Ed25519 離線 License", description = "需要 identity:manage；即時驗證，無需重啟。簽名錯／篡改一律 fail-closed 回 CE。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(MANAGE))), request_body = ImportLicenseRequest,
    responses((status = 200, description = "License 已驗證並即時生效", body = ImportLicenseResponse),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope), (status = 402, description = "CE build 無 EE 實作", body = lt_core::ErrorEnvelope),
        (status = 403, description = "權限不足", body = lt_core::ErrorEnvelope), (status = 422, description = "License 格式或簽名無效", body = lt_core::ErrorEnvelope)))]
pub async fn import_license(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    payload: Result<Json<ImportLicenseRequest>, JsonRejection>,
) -> Response {
    let request = match payload {
        Ok(Json(request)) if !request.license.trim().is_empty() => request,
        Ok(_) => {
            return crate::error::render(ApiError::new(
                ErrorCode::ValidationError,
                "license 不可為空",
            ))
        }
        Err(rejection) => {
            return crate::error::render(ApiError::new(
                ErrorCode::ValidationError,
                format!("請求內容無法解析：{}", rejection.body_text()),
            ))
        }
    };
    match state.license_validator.install(&request.license) {
        Ok(status) => {
            let response = ImportLicenseResponse {
                verified: true,
                status: status.into(),
            };
            let pool = match pool(&state) {
                Ok(pool) => pool,
                Err(response) => return response,
            };
            let mut tx = match pool.begin().await {
                Ok(tx) => tx,
                Err(error) => return database_error(error),
            };
            let event = crate::audit::event(
                &auth,
                "enterprise.license.imported",
                "organization",
                auth.user.organization_id,
                None,
                Some(crate::audit::snapshot(&response)),
                &headers,
            );
            if let Err(response) =
                crate::audit::record_in_transaction(&state, &mut tx, &event).await
            {
                return response;
            }
            if let Err(error) = tx.commit().await {
                return database_error(error);
            }
            (StatusCode::OK, Json(response)).into_response()
        }
        Err(error) => crate::error::render(error),
    }
}

#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AuditLogQuery {
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
    pub actor_id: Option<Uuid>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AuditExportQuery {
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
    pub actor_id: Option<Uuid>,
    pub format: Option<String>,
}

#[derive(Debug, Clone, Serialize, FromRow, ToSchema)]
pub struct AuditLogEntry {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub actor_id: Option<Uuid>,
    pub actor_email: Option<String>,
    pub source_ip: String,
    pub action: String,
    pub entity_type: String,
    pub entity_id: String,
    pub before_snapshot: serde_json::Value,
    pub after_snapshot: serde_json::Value,
    pub request_id: Option<String>,
    pub occurred_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AuditLogPage {
    pub items: Vec<AuditLogEntry>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
    pub total_pages: i64,
}

fn pagination(page: Option<i64>, size: Option<i64>) -> Result<(i64, i64, i64), Response> {
    let page = page.unwrap_or(1);
    let size = size.unwrap_or(20);
    if !(1..=MAX_PAGE).contains(&page) || !(1..=MAX_PAGE_SIZE).contains(&size) {
        return Err(crate::error::render(ApiError::new(
            ErrorCode::InvalidPagination,
            "page 必須為 1..=1000000，page_size 必須為 1..=100",
        )));
    }
    let offset = (page - 1).checked_mul(size).ok_or_else(|| {
        crate::error::render(ApiError::new(
            ErrorCode::InvalidPagination,
            "分頁 offset 溢出",
        ))
    })?;
    Ok((page, size, offset))
}

type AuditFilterValues = (
    Uuid,
    Option<DateTime<Utc>>,
    Option<DateTime<Utc>>,
    Option<Uuid>,
);

fn filter_values(auth: &AuthContext, query: &AuditLogQuery) -> AuditFilterValues {
    (
        auth.user.organization_id,
        query.from,
        query.to,
        query.actor_id,
    )
}

#[utoipa::path(get, path = "/api/v1/enterprise/audit-logs", tag = "enterprise",
    summary = "篩選 append-only Audit Log", description = "需要 audit:read 與有效 Audit Log EE 授權；按時間／操作人篩選，分頁有硬上限。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(AUDIT_READ))), params(AuditLogQuery),
    responses((status = 200, description = "Audit 分頁結果", body = AuditLogPage), (status = 400, description = "篩選或分頁錯誤", body = lt_core::ErrorEnvelope),
        (status = 401, description = "未認證", body = lt_core::ErrorEnvelope), (status = 402, description = "需有效 EE 授權", body = lt_core::ErrorEnvelope), (status = 403, description = "缺少 audit:read", body = lt_core::ErrorEnvelope)))]
pub async fn list_audit_logs(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    crate::routes::EnvelopeQuery(query): crate::routes::EnvelopeQuery<AuditLogQuery>,
) -> Response {
    if let Err(response) = require(&state, EnterpriseFeature::AuditLog) {
        return response;
    }
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let (page, size, offset) = match pagination(query.page, query.page_size) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let (org, from, to, actor) = filter_values(&auth, &query);
    let total: i64 = match sqlx::query_scalar("select count(*) from audit_logs where organization_id=$1 and ($2::timestamptz is null or occurred_at>=$2) and ($3::timestamptz is null or occurred_at<=$3) and ($4::uuid is null or actor_id=$4)")
        .bind(org).bind(from).bind(to).bind(actor).fetch_one(pool).await
    {
        Ok(total) => total,
        Err(error) => return database_error(error),
    };
    let items = sqlx::query_as::<_, AuditLogEntry>(
        "select id,organization_id,actor_id,actor_email,source_ip,action,entity_type,entity_id,before_snapshot,after_snapshot,request_id,occurred_at from audit_logs where organization_id=$1 and ($2::timestamptz is null or occurred_at>=$2) and ($3::timestamptz is null or occurred_at<=$3) and ($4::uuid is null or actor_id=$4) order by occurred_at desc,id desc limit $5 offset $6"
    )
        .bind(org).bind(from).bind(to).bind(actor).bind(size).bind(offset)
        .fetch_all(pool).await;
    match items {
        Ok(items) => (
            StatusCode::OK,
            Json(AuditLogPage {
                items,
                total,
                page,
                page_size: size,
                total_pages: if total == 0 {
                    0
                } else {
                    (total + size - 1) / size
                },
            }),
        )
            .into_response(),
        Err(error) => database_error(error),
    }
}

fn csv_cell(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

#[utoipa::path(get, path = "/api/v1/enterprise/audit-logs/export", tag = "enterprise",
    summary = "匯出 Audit Log CSV／JSON", description = "需要 audit:export 與有效 EE；同一篩選條件最多 10000 筆。無 update／delete API。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(AUDIT_EXPORT))), params(AuditExportQuery),
    responses((status = 200, description = "text/csv 或 application/json", content((String = "text/csv"), (Vec<AuditLogEntry> = "application/json"))),
        (status = 400, description = "匯出參數錯誤", body = lt_core::ErrorEnvelope), (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
        (status = 402, description = "需有效 EE 授權", body = lt_core::ErrorEnvelope), (status = 403, description = "缺少 audit:export", body = lt_core::ErrorEnvelope)))]
pub async fn export_audit_logs(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    crate::routes::EnvelopeQuery(query): crate::routes::EnvelopeQuery<AuditExportQuery>,
) -> Response {
    if let Err(response) = require(&state, EnterpriseFeature::AuditLog) {
        return response;
    }
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let format = query.format.as_deref().unwrap_or("csv");
    if !matches!(format, "csv" | "json") {
        return crate::error::render(ApiError::new(
            ErrorCode::ValidationError,
            "format 只允許 csv 或 json",
        ));
    }
    let rows = sqlx::query_as::<_, AuditLogEntry>(
        "select id,organization_id,actor_id,actor_email,source_ip,action,entity_type,entity_id,before_snapshot,after_snapshot,request_id,occurred_at from audit_logs where organization_id=$1 and ($2::timestamptz is null or occurred_at>=$2) and ($3::timestamptz is null or occurred_at<=$3) and ($4::uuid is null or actor_id=$4) order by occurred_at,id limit 10000"
    )
        .bind(auth.user.organization_id).bind(query.from).bind(query.to).bind(query.actor_id)
        .fetch_all(pool).await;
    let rows = match rows {
        Ok(rows) => rows,
        Err(error) => return database_error(error),
    };
    if format == "json" {
        return (StatusCode::OK, Json(rows)).into_response();
    }
    let mut csv = String::from("id,organization_id,actor_id,actor_email,source_ip,action,entity_type,entity_id,before_snapshot,after_snapshot,request_id,occurred_at\r\n");
    for row in rows {
        let values = [
            row.id.to_string(),
            row.organization_id.to_string(),
            row.actor_id.map(|id| id.to_string()).unwrap_or_default(),
            row.actor_email.unwrap_or_default(),
            row.source_ip,
            row.action,
            row.entity_type,
            row.entity_id,
            row.before_snapshot.to_string(),
            row.after_snapshot.to_string(),
            row.request_id.unwrap_or_default(),
            row.occurred_at.to_rfc3339(),
        ];
        csv.push_str(
            &values
                .iter()
                .map(|value| csv_cell(value))
                .collect::<Vec<_>>()
                .join(","),
        );
        csv.push_str("\r\n");
    }
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=audit-logs.csv",
            ),
        ],
        csv,
    )
        .into_response()
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DatabaseDiagnostic {
    pub status: String,
    pub migration_versions: BTreeMap<String, i64>,
    pub connections: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct QueueDiagnostic {
    pub pending: i64,
    pub failed: Option<i64>,
    pub failed_tracking: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WebhookDiagnostic {
    pub failure_rate: Option<String>,
    pub status: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DiagnosticReport {
    pub system_version: String,
    pub license: LicenseStatusResponse,
    pub database: DatabaseDiagnostic,
    pub outbox: QueueDiagnostic,
    pub webhook: WebhookDiagnostic,
    pub sensitive_fields: String,
}

async fn migration_version(pool: &PgPool, table: &str) -> Result<i64, sqlx::Error> {
    // table 名只由下方固定清單傳入；以 audited_dynamic 遵守動態 SQL 防線。
    sqlx::query_scalar(lt_core::sql::audited_dynamic(format!(
        "select coalesce(max(version),0)::bigint from \"{table}\""
    )))
    .fetch_one(pool)
    .await
}

#[utoipa::path(get, path = "/api/v1/enterprise/diagnostics", tag = "enterprise",
    summary = "去敏化企業運維診斷", description = "需要 ops:read 與 EE；回版本、授權、DB migration／連線數、真實 outbox pending，以及已完成 Webhook 嘗試的失敗率。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(OPS))),
    responses((status = 200, description = "去敏診斷報告", body = DiagnosticReport), (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
        (status = 402, description = "需有效 EE 授權", body = lt_core::ErrorEnvelope), (status = 403, description = "缺少 ops:read", body = lt_core::ErrorEnvelope), (status = 500, description = "診斷資料收集失敗", body = lt_core::ErrorEnvelope)))]
pub async fn diagnostics(State(state): State<AppState>) -> Response {
    if let Err(response) = require(&state, EnterpriseFeature::OpsDiagnostics) {
        return response;
    }
    let pool = match pool(&state) {
        Ok(pool) => pool,
        Err(response) => return response,
    };
    let health: Result<(i64, i64), sqlx::Error> = sqlx::query_as(
        "select 1::bigint, (select count(*)::bigint from pg_stat_activity where datname=current_database())",
    ).fetch_one(pool).await;
    let (connected, connections) = match health {
        Ok(value) => value,
        Err(error) => return database_error(error),
    };
    if connected != 1 {
        return crate::error::render(ApiError::new(
            ErrorCode::ServiceUnavailable,
            "DB 健康檢查失敗",
        ));
    }
    let mut versions = BTreeMap::new();
    for (module, table) in [
        ("foundation", "_sqlx_migrations"),
        ("identity", "identity_schema_migrations"),
        ("catalog", "catalog_schema_migrations"),
        ("inventory", "inventory_schema_migrations"),
        ("accounting", "accounting_schema_migrations"),
        ("pos", "pos_schema_migrations"),
        ("enterprise", "enterprise_schema_migrations"),
    ] {
        match migration_version(pool, table).await {
            Ok(version) => {
                versions.insert(module.into(), version);
            }
            Err(error) => return database_error(error),
        }
    }
    let pending: i64 =
        match sqlx::query_scalar("select count(*) from outbox_events where published_at is null")
            .fetch_one(pool)
            .await
        {
            Ok(value) => value,
            Err(error) => return database_error(error),
        };
    let webhook: (i64, i64) = match sqlx::query_as(
        "select count(*) filter(where a.completed_at is not null)::bigint, count(*) filter(where a.completed_at is not null and (a.status_code is null or a.status_code not between 200 and 299))::bigint from webhook_delivery_attempts a",
    )
    .fetch_one(pool)
    .await
    {
        Ok(value) => value,
        Err(error) => return database_error(error),
    };
    let (completed_attempts, failed_attempts) = webhook;
    let failure_rate = (completed_attempts > 0)
        .then(|| format!("{:.6}", failed_attempts as f64 / completed_attempts as f64));
    let webhook_status = if completed_attempts == 0 {
        "已接入；暫無已完成 Webhook 嘗試".into()
    } else {
        format!("已接入；{completed_attempts} 次已完成嘗試，{failed_attempts} 次失敗")
    };
    (
        StatusCode::OK,
        Json(DiagnosticReport {
            system_version: env!("CARGO_PKG_VERSION").into(),
            license: state.license_validator.status().into(),
            database: DatabaseDiagnostic {
                status: "ok".into(),
                migration_versions: versions,
                connections,
            },
            outbox: QueueDiagnostic {
                pending,
                failed: None,
                failed_tracking:
                    "outbox 本身沒有 failed 狀態；Webhook 失敗另行按已完成嘗試計算，絕不以假 0 表示"
                        .into(),
            },
            webhook: WebhookDiagnostic {
                failure_rate,
                status: webhook_status,
            },
            sensitive_fields: "DB 密碼、JWT Secret、API Key、HMAC Secret 與完整連線字串永不回傳"
                .into(),
        }),
    )
        .into_response()
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BackupStep {
    pub step: String,
    pub command: String,
    pub verification: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BackupGuide {
    pub destructive_command_executed: bool,
    pub steps: Vec<BackupStep>,
}

#[utoipa::path(get, path = "/api/v1/enterprise/backup-guide", tag = "enterprise",
    summary = "結構化安全備份與完整性驗證指引", description = "需要 ops:read 與 EE；只回指引，絕不執行 pg_dump 或破壞性指令。",
    security(("bearerAuth" = [])), extensions(("permission" = json!(OPS))),
    responses((status = 200, description = "結構化備份指引", body = BackupGuide), (status = 401, description = "未認證", body = lt_core::ErrorEnvelope),
        (status = 402, description = "需有效 EE 授權", body = lt_core::ErrorEnvelope), (status = 403, description = "缺少 ops:read", body = lt_core::ErrorEnvelope)))]
pub async fn backup_guide(State(state): State<AppState>) -> Response {
    if let Err(response) = require(&state, EnterpriseFeature::OpsDiagnostics) {
        return response;
    }
    (
        StatusCode::OK,
        Json(BackupGuide {
            destructive_command_executed: false,
            steps: vec![
                BackupStep { step: "1. 一致性自託管備份".into(), command: "pg_dump --dbname=\"$DATABASE_URL\" --format=custom --file=lemon-tree.dump".into(), verification: "指令僅供 operator 執行；API 不會執行，亦不會回顯 DATABASE_URL".into() },
                BackupStep { step: "2. 結構與校驗".into(), command: "pg_restore --list lemon-tree.dump > lemon-tree.manifest && sha256sum lemon-tree.dump > lemon-tree.dump.sha256".into(), verification: "保留 manifest 與 SHA-256；恢復演練後核對 organization、audit_logs 與雙帳本筆數".into() },
            ],
        }),
    ).into_response()
}

fn database_error(error: sqlx::Error) -> Response {
    tracing::error!(%error, "enterprise 資料庫操作失敗");
    crate::error::render(ApiError::new(
        ErrorCode::InternalError,
        "enterprise 資料庫操作失敗",
    ))
}
