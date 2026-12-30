export type Dataset = "products" | "clients" | "opening_balances";
export type ExchangeFormat = "csv" | "json";
export type ExchangeAction = "dry-run" | "commit" | "template" | "export";

export interface ImportRowError {
  row_number: number;
  field: string;
  code: string;
  message: string;
}

export interface DryRunReport {
  dataset: string;
  transaction_mode: string;
  total_rows: number;
  importable_rows: number;
  errors: ImportRowError[];
}

export interface ImportReport {
  dataset: string;
  transaction_mode: string;
  imported_rows: number;
}

export function exchangePath(
  dataset: Dataset,
  action: ExchangeAction,
  options?: { format?: ExchangeFormat; page?: number; pageSize?: number },
): string {
  const path = `/api/v1/import-export/${dataset}/${action}`;
  const query = new URLSearchParams();
  if (options?.format) query.set("format", options.format);
  if (options?.page !== undefined) query.set("page", String(options.page));
  if (options?.pageSize !== undefined) query.set("page_size", String(options.pageSize));
  const suffix = query.toString();
  return suffix ? `${path}?${suffix}` : path;
}

export function dryRunSummary(report: DryRunReport): string {
  return `共 ${report.total_rows} 筆；可匯入 ${report.importable_rows} 筆；錯誤 ${report.errors.length} 筆；整批原子模式`;
}

export function rowErrorText(error: ImportRowError): string {
  return `第 ${error.row_number} 行 · ${error.field} · ${error.code}：${error.message}`;
}
