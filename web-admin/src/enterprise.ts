export interface EnterpriseStatus {
  tier: "CE" | "EE";
  state: "unlicensed" | "invalid" | "active" | "grace_period" | "expired";
  license_id?: string | null;
  organization?: string | null;
  expires_at?: string | null;
  grace_period_ends_at?: string | null;
  renewal_required: boolean;
  features?: string[];
}

export interface EnterpriseFeatures {
  license: EnterpriseStatus;
  features: { feature: string; enabled: boolean; available: boolean; note: string }[];
}

export interface AuditEntry {
  id: string;
  organization_id: string;
  actor_id: string | null;
  actor_email: string | null;
  source_ip: string;
  action: string;
  entity_type: string;
  entity_id: string;
  before_snapshot: unknown;
  after_snapshot: unknown;
  request_id: string | null;
  occurred_at: string;
}

export interface AuditPage {
  items: AuditEntry[];
  total: number;
  page: number;
  page_size: number;
  total_pages: number;
}

export interface DiagnosticReport {
  system_version: string;
  license: EnterpriseStatus;
  database: { status: string; migration_versions: Record<string, number>; connections: number };
  outbox: { pending: number; failed: number | null; failed_tracking: string };
  webhook: { failure_rate: string | null; status: string };
  sensitive_fields: string;
}

export interface BackupGuide {
  destructive_command_executed: boolean;
  steps: { step: string; command: string; verification: string }[];
}

export function renewalMessage(status: Pick<EnterpriseStatus, "tier" | "state" | "renewal_required" | "grace_period_ends_at">): string | null {
  if (status.state === "expired") {
    return "企業授權已超過寬限期，請續約；POS、倉存與歷史查詢照常，只有 EE 進階功能停用。";
  }
  if (status.state === "grace_period") {
    return `企業授權已進入寬限期，請盡快續約${status.grace_period_ends_at ? `（寬限至 ${status.grace_period_ends_at}）` : ""}。`;
  }
  if (status.state === "invalid") {
    return "License 無效或遭篡改，系統已安全維持 CE；請重新匯入有效離線 License。";
  }
  if (status.state === "active" && status.renewal_required) {
    return "企業授權即將到期，請提前安排續約。";
  }
  return null;
}

export interface AuditFilters {
  actorId?: string;
  from?: string;
  to?: string;
  page?: number;
  pageSize?: number;
  format?: "csv" | "json";
}

export function auditLogPath(filters: AuditFilters): string {
  const page = Math.min(1_000_000, Math.max(1, Math.trunc(filters.page ?? 1)));
  const pageSize = Math.min(100, Math.max(1, Math.trunc(filters.pageSize ?? 20)));
  const query = new URLSearchParams();
  if (!filters.format) {
    query.set("page", String(page));
    query.set("page_size", String(pageSize));
  }
  if (filters.actorId?.trim()) query.set("actor_id", filters.actorId.trim());
  if (filters.from) query.set("from", new Date(filters.from).toISOString());
  if (filters.to) query.set("to", new Date(filters.to).toISOString());
  if (filters.format) query.set("format", filters.format);
  const base = filters.format ? "/api/v1/enterprise/audit-logs/export" : "/api/v1/enterprise/audit-logs";
  return `${base}?${query.toString()}`;
}
