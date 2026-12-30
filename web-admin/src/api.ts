/**
 * Open LemonTree API client（M01-foundation）。
 *
 * 與 `openapi/openapi.json` 契約一致；前端一律走**相對路徑**
 * （容器內由 nginx 反向代理 `/api`、`/health` 到 Rust API），因此無 CORS 問題。
 */

import { accountingListPath, type AccountingListParams } from "./accounting.ts";
import { exchangePath, type Dataset, type DryRunReport, type ExchangeFormat, type ImportReport } from "./importExport.ts";
import { purchaseListPath, type PurchasingListParams } from "./purchasing.ts";
import type { AuditPage, BackupGuide, DiagnosticReport, EnterpriseFeatures, EnterpriseStatus } from "./enterprise.ts";

/** 統一錯誤信封（`docs/system-design.md` §5）。 */
export interface ErrorEnvelope {
  code: string;
  message: string;
  details: { field: string; message: string }[];
  request_id: string | null;
}

/** 資料庫健康狀態。 */
export interface DatabaseHealth {
  status: "ok" | "not_configured" | "unavailable";
  latency_ms: number;
  applied_migrations?: number | null;
  error?: string;
}

/** `/health` 回應。 */
export interface HealthResponse {
  status: string;
  version: string;
  database: DatabaseHealth;
}

/** 初始化狀態。 */
export interface SetupStatus {
  initialized: boolean;
  organization_name?: string;
  store_name?: string;
  warehouse_name?: string;
}

/** 初始化請求。 */
export interface SetupRequest {
  company_name: string;
  base_currency?: string;
  admin_name: string;
  admin_email: string;
  admin_password: string;
  store_name: string;
  store_code?: string;
  warehouse_name: string;
  warehouse_code?: string;
}

/** 已認證使用者。 */
export interface AuthenticatedUser {
  id: string;
  name: string;
  email: string;
  role: string;
  organization_id: string;
}

/** 初始化結果。 */
export interface SetupResult {
  organization: { id: string; name: string; base_currency: string };
  admin: { id: string; name: string; email: string; role: string };
  store: { id: string; name: string; code: string };
  warehouse: { id: string; name: string; code: string; is_default: boolean };
}

/** 登入回應。 */
export interface LoginResponse {
  token: string;
  token_type: string;
  expires_in: number;
  refresh_token: string;
  refresh_expires_in: number;
  user: AuthenticatedUser;
}

/** API 錯誤（保留錯誤碼與欄位級明細，供表單逐欄顯示）。 */
export class ApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly details: { field: string; message: string }[];
  readonly requestId: string | null;

  constructor(status: number, envelope: Partial<ErrorEnvelope>) {
    super(envelope.message ?? `HTTP ${status}`);
    this.name = "ApiError";
    this.status = status;
    this.code = envelope.code ?? "UNKNOWN";
    this.details = envelope.details ?? [];
    this.requestId = envelope.request_id ?? null;
  }

  /** 取某欄位的驗證訊息（無則 undefined）。 */
  fieldError(field: string): string | undefined {
    return this.details.find((detail) => detail.field === field)?.message;
  }
}

async function request<T>(path: string, init?: RequestInit, allowRefresh = true): Promise<T> {
  const token = loadToken();
  const response = await fetch(path, {
    ...init,
    headers: {
      ...(init?.body ? { "content-type": "application/json" } : {}),
      ...(token ? { authorization: `Bearer ${token}` } : {}),
      ...init?.headers,
    },
  });

  if (
    response.status === 401 &&
    allowRefresh &&
    path !== "/api/v1/auth/login" &&
    path !== "/api/v1/auth/refresh" &&
    loadRefreshToken() &&
    (await refreshSession())
  ) {
    return request<T>(path, {
      ...init,
      headers: { ...init?.headers, authorization: `Bearer ${loadToken() ?? ""}` },
    }, false);
  }

  const text = await response.text();
  const body: unknown = text ? JSON.parse(text) : null;

  if (!response.ok) {
    throw new ApiError(response.status, (body ?? {}) as Partial<ErrorEnvelope>);
  }
  return body as T;
}

/** M01-foundation 端點。 */
export const api = {
  /** 系統健康（含資料庫連線）。 */
  health: () => request<HealthResponse>("/health"),

  /** 讀取初始化狀態。 */
  setupStatus: () => request<SetupStatus>("/api/v1/setup/status"),

  /** 執行首次初始化（只可成功一次）。 */
  setup: (payload: SetupRequest) =>
    request<{ message: string; result: SetupResult }>("/api/v1/setup", {
      method: "POST",
      body: JSON.stringify(payload),
    }),

  /** 管理員登入。 */
  login: (email: string, password: string) =>
    request<LoginResponse>("/api/v1/auth/login", {
      method: "POST",
      body: JSON.stringify({ email, password }),
    }),

  /** 讀取目前登入者。 */
  me: (token: string) =>
    request<AuthenticatedUser>("/api/v1/auth/me", {
      headers: { authorization: `Bearer ${token}` },
    }),

  /** 刷新 Access Token 並輪換 Refresh Token。 */
  refresh: (refreshToken: string) =>
    request<LoginResponse>("/api/v1/auth/refresh", {
      method: "POST",
      body: JSON.stringify({ refresh_token: refreshToken }),
    }),
};

export interface Page<T> {
  items: T[];
  total: number;
  page: number;
  page_size: number;
  total_pages: number;
}

export interface ListParams {
  q?: string;
  status?: string;
  page?: number;
  page_size?: number;
}

export interface Employee {
  id: string;
  name: string;
  email: string;
  role_id: string;
  role: string;
  is_active: boolean;
  store_ids: string[];
  warehouse_ids: string[];
}

export interface EmployeeInput {
  name: string;
  email: string;
  password?: string;
  role_id: string;
  store_ids: string[];
  warehouse_ids: string[];
  is_active?: boolean;
}

export interface Role {
  id: string;
  name: string;
  description: string;
  permissions: string[];
  is_system: boolean;
  is_active: boolean;
  employee_count: number;
}

export interface RoleInput {
  name: string;
  description: string;
  permissions: string[];
  is_active?: boolean;
}

export interface Store {
  id: string;
  code: string;
  name: string;
  default_pos_warehouse_id: string | null;
  is_active: boolean;
}

export interface StoreInput {
  code: string;
  name: string;
  default_pos_warehouse_id?: string | null;
  is_active?: boolean;
}

export interface Warehouse {
  id: string;
  store_id: string;
  code: string;
  name: string;
  is_default: boolean;
  allow_negative_stock: boolean;
  is_active: boolean;
}

export interface WarehouseInput {
  store_id: string;
  code: string;
  name: string;
  is_default?: boolean;
  allow_negative_stock: boolean;
  is_active?: boolean;
}

export interface PermissionGroup {
  module: string;
  label: string;
  permissions: { code: string; label: string }[];
}

export function listPath(resource: string, params: ListParams): string {
  const query = new URLSearchParams();
  if (params.q) query.set("q", params.q);
  if (params.status) query.set("status", params.status);
  query.set("page", String(params.page ?? 1));
  query.set("page_size", String(params.page_size ?? 10));
  return `/api/v1/identity/${resource}?${query.toString()}`;
}

function send<T>(path: string, method: string, body?: unknown): Promise<T> {
  return request<T>(path, { method, ...(body === undefined ? {} : { body: JSON.stringify(body) }) });
}

/** M02 四大主檔 CRUD 與權限 metadata。 */
export const identityApi = {
  employees: (params: ListParams) => request<Page<Employee>>(listPath("employees", params)),
  createEmployee: (input: EmployeeInput) => send<Employee>("/api/v1/identity/employees", "POST", input),
  updateEmployee: (id: string, input: EmployeeInput) => send<Employee>(`/api/v1/identity/employees/${id}`, "PUT", input),
  deleteEmployee: (id: string) => send<void>(`/api/v1/identity/employees/${id}`, "DELETE"),
  roles: (params: ListParams) => request<Page<Role>>(listPath("roles", params)),
  createRole: (input: RoleInput) => send<Role>("/api/v1/identity/roles", "POST", input),
  updateRole: (id: string, input: RoleInput) => send<Role>(`/api/v1/identity/roles/${id}`, "PUT", input),
  deleteRole: (id: string) => send<void>(`/api/v1/identity/roles/${id}`, "DELETE"),
  stores: (params: ListParams) => request<Page<Store>>(listPath("stores", params)),
  createStore: (input: StoreInput) => send<Store>("/api/v1/identity/stores", "POST", input),
  updateStore: (id: string, input: StoreInput) => send<Store>(`/api/v1/identity/stores/${id}`, "PUT", input),
  deleteStore: (id: string) => send<void>(`/api/v1/identity/stores/${id}`, "DELETE"),
  warehouses: (params: ListParams) => request<Page<Warehouse>>(listPath("warehouses", params)),
  createWarehouse: (input: WarehouseInput) => send<Warehouse>("/api/v1/identity/warehouses", "POST", input),
  updateWarehouse: (id: string, input: WarehouseInput) => send<Warehouse>(`/api/v1/identity/warehouses/${id}`, "PUT", input),
  deleteWarehouse: (id: string) => send<void>(`/api/v1/identity/warehouses/${id}`, "DELETE"),
  permissions: () => request<PermissionGroup[]>("/api/v1/identity/permissions"),
};

export interface CatalogListParams extends ListParams {
  barcode?: string;
  filter_key?: string;
  filter_value?: string;
  entity?: string;
}

export interface CustomFieldDisplay {
  key: string;
  label: string;
  value: unknown;
  text: string;
}

export interface Product {
  id: string;
  organization_id: string;
  sku: string;
  barcode: string;
  name: string;
  price: string;
  currency: string;
  unit: string;
  custom_fields: Record<string, unknown>;
  custom_field_displays: CustomFieldDisplay[];
  pos_custom_field_displays: CustomFieldDisplay[];
  is_active: boolean;
}

export interface ProductInput {
  sku: string;
  barcode: string;
  name: string;
  price: string;
  currency: string;
  unit: string;
  custom_fields: Record<string, unknown>;
  is_active?: boolean;
}

export interface Client {
  id: string;
  organization_id: string;
  code: string;
  name: string;
  contact_name: string;
  phone: string;
  email: string;
  address: string;
  custom_fields: Record<string, unknown>;
  custom_field_displays: CustomFieldDisplay[];
  pos_custom_field_displays: CustomFieldDisplay[];
  is_active: boolean;
}

export interface ClientInput {
  code: string;
  name: string;
  contact_name: string;
  phone: string;
  email: string;
  address: string;
  custom_fields: Record<string, unknown>;
  is_active?: boolean;
}

export type CustomFieldType = "string" | "number" | "boolean" | "date" | "enum";

export interface CustomFieldDefinition {
  id: string;
  organization_id: string;
  entity: "product" | "client";
  key: string;
  label: string;
  field_type: CustomFieldType;
  enum_options: string[];
  required: boolean;
  default_value: unknown;
  filterable: boolean;
  showInPos: boolean;
  enabled: boolean;
  sort_order: number;
}

export interface CustomFieldInput {
  entity: "product" | "client";
  key: string;
  label: string;
  field_type: CustomFieldType;
  enum_options: string[];
  required: boolean;
  default_value?: unknown;
  filterable: boolean;
  showInPos: boolean;
  enabled: boolean;
  sort_order: number;
}

export function catalogListPath(resource: string, params: CatalogListParams): string {
  const query = new URLSearchParams();
  if (params.q) query.set("q", params.q);
  if (params.barcode) query.set("barcode", params.barcode);
  if (params.status) query.set("status", params.status);
  if (params.filter_key) query.set("filter_key", params.filter_key);
  if (params.filter_value) query.set("filter_value", params.filter_value);
  if (params.entity) query.set("entity", params.entity);
  query.set("page", String(params.page ?? 1));
  query.set("page_size", String(params.page_size ?? 10));
  return `/api/v1/catalog/${resource}?${query.toString()}`;
}

/** M03 商品、客戶與動態 Custom Fields Schema CRUD。 */
export const catalogApi = {
  products: (params: CatalogListParams) => request<Page<Product>>(catalogListPath("products", params)),
  product: (id: string) => request<Product>(`/api/v1/catalog/products/${id}`),
  productByBarcode: (barcode: string) => request<Product>(`/api/v1/catalog/products/barcode/${encodeURIComponent(barcode)}`),
  createProduct: (input: ProductInput) => send<Product>("/api/v1/catalog/products", "POST", input),
  updateProduct: (id: string, input: ProductInput) => send<Product>(`/api/v1/catalog/products/${id}`, "PUT", input),
  deleteProduct: (id: string) => send<void>(`/api/v1/catalog/products/${id}`, "DELETE"),
  clients: (params: CatalogListParams) => request<Page<Client>>(catalogListPath("clients", params)),
  client: (id: string) => request<Client>(`/api/v1/catalog/clients/${id}`),
  createClient: (input: ClientInput) => send<Client>("/api/v1/catalog/clients", "POST", input),
  updateClient: (id: string, input: ClientInput) => send<Client>(`/api/v1/catalog/clients/${id}`, "PUT", input),
  deleteClient: (id: string) => send<void>(`/api/v1/catalog/clients/${id}`, "DELETE"),
  customFields: (params: CatalogListParams) => request<Page<CustomFieldDefinition>>(catalogListPath("custom-fields", params)),
  customField: (id: string) => request<CustomFieldDefinition>(`/api/v1/catalog/custom-fields/${id}`),
  createCustomField: (input: CustomFieldInput) => send<CustomFieldDefinition>("/api/v1/catalog/custom-fields", "POST", input),
  updateCustomField: (id: string, input: CustomFieldInput) => send<CustomFieldDefinition>(`/api/v1/catalog/custom-fields/${id}`, "PUT", input),
  deleteCustomField: (id: string) => send<void>(`/api/v1/catalog/custom-fields/${id}`, "DELETE"),
};

export interface InventoryListParams {
  warehouse_id?: string;
  product_id?: string;
  page?: number;
  page_size?: number;
}

export interface StockBalance {
  organization_id: string;
  warehouse_id: string;
  warehouse_code: string;
  warehouse_name: string;
  product_id: string;
  sku: string;
  product_name: string;
  quantity: string;
  valuation: string;
}

export interface StockLedger {
  sequence: number;
  id: string;
  organization_id: string;
  warehouse_id: string;
  product_id: string;
  movement_type: string;
  quantity: string;
  unit_cost: string;
  total_cost: string;
  reference_type: string;
  reference_id: string;
  actor_id: string;
  occurred_at: string;
}

export interface FifoCostLayer {
  sequence: number;
  id: string;
  organization_id: string;
  warehouse_id: string;
  product_id: string;
  source_ledger_id: string;
  original_qty: string;
  remaining_qty: string;
  remaining_value: string;
  unit_cost: string;
  received_at: string;
}

export interface StockMovementInput {
  warehouse_id: string;
  product_id: string;
  quantity: string;
}

export interface StockReceiptInput extends StockMovementInput {
  unit_cost: string;
}

export interface StockIssueInput extends StockMovementInput {
  /** 舊 client 可保留；server 一律按 FIFO 成本出庫。 */
  unit_cost?: string;
}

export interface StockTransfer {
  id: string;
  organization_id: string;
  source_warehouse_id: string;
  destination_warehouse_id: string;
  status: "draft" | "completed" | "cancelled";
  idempotency_key: string;
  actor_id: string;
  created_at: string;
  completed_at: string | null;
  cancelled_at: string | null;
  lines: { id: string; product_id: string; quantity: string }[];
}

export interface CreateTransferInput {
  source_warehouse_id: string;
  destination_warehouse_id: string;
  idempotency_key: string;
  lines: { product_id: string; quantity: string }[];
}

export interface StockTake {
  id: string;
  organization_id: string;
  warehouse_id: string;
  status: "draft" | "submitted" | "approved" | "cancelled";
  idempotency_key: string;
  actor_id: string;
  created_at: string;
  submitted_at: string | null;
  approved_at: string | null;
  cancelled_at: string | null;
  lines: { id: string; product_id: string; book_quantity: string; actual_quantity: string; unit_cost: string | null }[];
}

export interface CreateStockTakeInput {
  warehouse_id: string;
  idempotency_key: string;
  lines: { product_id: string; actual_quantity: string; unit_cost?: string }[];
}

export function inventoryListPath(resource: string, params: InventoryListParams): string {
  const query = new URLSearchParams();
  if (params.warehouse_id) query.set("warehouse_id", params.warehouse_id);
  if (params.product_id) query.set("product_id", params.product_id);
  query.set("page", String(params.page ?? 1));
  query.set("page_size", String(params.page_size ?? 10));
  return `/api/v1/inventory/${resource}?${query.toString()}`;
}

/** M04 不可變帳本、FIFO、調貨與盤點 API。 */
export const inventoryApi = {
  stock: (params: InventoryListParams) => request<Page<StockBalance>>(inventoryListPath("stock", params)),
  ledger: (productId: string, params: InventoryListParams) => request<Page<StockLedger>>(inventoryListPath(`products/${productId}/ledger`, params)),
  layers: (productId: string, params: InventoryListParams) => request<Page<FifoCostLayer>>(inventoryListPath(`products/${productId}/layers`, params)),
  receipt: (input: StockReceiptInput) => send<StockLedger>("/api/v1/inventory/receipts", "POST", input),
  issue: (input: StockIssueInput) => send<StockLedger>("/api/v1/inventory/issues", "POST", input),
  createTransfer: (input: CreateTransferInput) => send<StockTransfer>("/api/v1/inventory/transfers", "POST", input),
  completeTransfer: (id: string) => send<StockTransfer>(`/api/v1/inventory/transfers/${id}/complete`, "POST"),
  cancelTransfer: (id: string) => send<StockTransfer>(`/api/v1/inventory/transfers/${id}/cancel`, "POST"),
  createStockTake: (input: CreateStockTakeInput) => send<StockTake>("/api/v1/inventory/stock-takes", "POST", input),
  submitStockTake: (id: string) => send<StockTake>(`/api/v1/inventory/stock-takes/${id}/submit`, "POST"),
  approveStockTake: (id: string) => send<StockTake>(`/api/v1/inventory/stock-takes/${id}/approve`, "POST"),
  cancelStockTake: (id: string) => send<StockTake>(`/api/v1/inventory/stock-takes/${id}/cancel`, "POST"),
};

export interface Account {
  id: string;
  organization_id: string;
  code: string;
  name: string;
  account_type: "asset" | "liability" | "equity" | "income" | "expense";
  is_system: boolean;
  is_active: boolean;
  parent_id: string | null;
  requires_party_type: "client" | "supplier" | null;
  created_at: string;
}

export interface JournalLine {
  id: string;
  entry_id: string;
  line_no: number;
  account_id: string;
  account_code: string;
  side: "debit" | "credit";
  amount: string;
  party_type: "client" | "supplier" | null;
  party_id: string | null;
  party_name: string | null;
}

export interface JournalEntry {
  id: string;
  organization_id: string;
  entry_no: string;
  entry_date: string;
  memo: string;
  source_type: string;
  source_id: string | null;
  base_currency: string;
  orig_currency: string | null;
  exchange_rate: string | null;
  idempotency_key: string;
  status: "posted";
  reversal_of_entry_id: string | null;
  posted_at: string;
  actor_id: string;
  lines: JournalLine[];
}

export interface PostJournalLineInput {
  account_code: string;
  side: "debit" | "credit";
  amount: string;
  party_type: "client" | "supplier" | null;
  party_id: string | null;
  party_name: string | null;
}

export interface PostJournalInput {
  entry_date: string;
  memo: string;
  source_type: string;
  source_id: string | null;
  base_currency: string;
  orig_currency: string | null;
  exchange_rate: string | null;
  lines: PostJournalLineInput[];
}

export interface TrialBalanceRow {
  account_id: string;
  code: string;
  name: string;
  account_type: string;
  period_debit: string;
  period_credit: string;
  period_net: string;
  closing_balance: string;
}

export interface PartyBalanceRow {
  account_id: string;
  account_code: string;
  party_type: "client" | "supplier";
  party_id: string;
  party_name: string;
  period_debit: string;
  period_credit: string;
  period_net: string;
  closing_balance: string;
}

export interface TrialBalance {
  items: TrialBalanceRow[];
  sub_ledgers: PartyBalanceRow[];
  total_debit: string;
  total_credit: string;
}

/** M05 CoA、不可變複式帳、紅沖與試算表 API。 */
export const accountingApi = {
  accounts: (params: AccountingListParams = {}) => request<Page<Account>>(accountingListPath("accounts", params)),
  createAccount: (input: { code: string; name: string; account_type: string; parent_id: string | null; requires_party_type: "client" | "supplier" | null }) => send<Account>("/api/v1/accounting/accounts", "POST", input),
  updateAccount: (id: string, is_active: boolean) => send<Account>(`/api/v1/accounting/accounts/${id}`, "PUT", { is_active }),
  deleteAccount: (id: string) => send<void>(`/api/v1/accounting/accounts/${id}`, "DELETE"),
  journals: (params: AccountingListParams) => request<Page<JournalEntry>>(accountingListPath("journals", params)),
  postJournal: (input: PostJournalInput, key: string) => request<JournalEntry>("/api/v1/accounting/journals", { method: "POST", headers: { "idempotency-key": key }, body: JSON.stringify(input) }),
  reverseJournal: (id: string, key: string) => request<JournalEntry>(`/api/v1/accounting/journals/${id}/reverse`, { method: "POST", headers: { "idempotency-key": key } }),
  trialBalance: (params: AccountingListParams) => request<TrialBalance>(accountingListPath("trial-balance", params)),
};

/** M03 標準主數據匯入匯出；CSV body 不經 JSON 轉換。 */
export const dataExchangeApi = {
  dryRun: (dataset: Dataset, format: ExchangeFormat, body: string) =>
    request<DryRunReport>(exchangePath(dataset, "dry-run"), {
      method: "POST",
      headers: { "content-type": format === "csv" ? "text/csv; charset=utf-8" : "application/json" },
      body,
    }),
  commit: (dataset: Dataset, format: ExchangeFormat, body: string) =>
    request<ImportReport>(exchangePath(dataset, "commit"), {
      method: "POST",
      headers: { "content-type": format === "csv" ? "text/csv; charset=utf-8" : "application/json" },
      body,
    }),
};

/** 下載範本或一页標準匯出；失敗時沿用統一 ErrorEnvelope，不靜默產生空檔。 */
export async function downloadDataExchange(path: string): Promise<Blob> {
  const token = loadToken();
  const response = await fetch(path, { headers: token ? { authorization: `Bearer ${token}` } : {} });
  if (!response.ok) {
    const envelope = await response.json() as Partial<ErrorEnvelope>;
    throw new ApiError(response.status, envelope);
  }
  return response.blob();
}

const TOKEN_KEY = "open-lemontree.token";
const REFRESH_TOKEN_KEY = "open-lemontree.refresh-token";
let refreshPromise: Promise<boolean> | null = null;

/** 401 時以 single-flight Refresh Token 輪換更新工作階段。 */
function refreshSession(): Promise<boolean> {
  if (refreshPromise) return refreshPromise;
  const refreshToken = loadRefreshToken();
  if (!refreshToken) return Promise.resolve(false);
  refreshPromise = (async () => {
    try {
      const response = await fetch("/api/v1/auth/refresh", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ refresh_token: refreshToken }),
      });
      if (!response.ok) {
        clearToken();
        return false;
      }
      const session = await response.json() as LoginResponse;
      saveToken(session.token);
      saveRefreshToken(session.refresh_token);
      return true;
    } catch {
      return false;
    } finally {
      refreshPromise = null;
    }
  })();
  return refreshPromise;
}

/** 讀取本機保存的 token。 */
export function loadToken(): string | null {
  try {
    return window.localStorage.getItem(TOKEN_KEY);
  } catch {
    return null;
  }
}

/** 保存 token。 */
export function saveToken(token: string): void {
  try {
    window.localStorage.setItem(TOKEN_KEY, token);
  } catch {
    /* 私密瀏覽模式下忽略 */
  }
}

/** 保存 Refresh Token（本機儲存；只傳往相同 Origin 的 refresh 端點）。 */
export function saveRefreshToken(token: string): void {
  try {
    window.localStorage.setItem(REFRESH_TOKEN_KEY, token);
  } catch {
    /* 私密瀏覽模式下忽略 */
  }
}

/** 讀取 Refresh Token。 */
export function loadRefreshToken(): string | null {
  try {
    return window.localStorage.getItem(REFRESH_TOKEN_KEY);
  } catch {
    return null;
  }
}

/** 清除 Access／Refresh Token。 */
export function clearToken(): void {
  try {
    window.localStorage.removeItem(TOKEN_KEY);
    window.localStorage.removeItem(REFRESH_TOKEN_KEY);
  } catch {
    /* 忽略 */
  }
}

/** M07 插件、Scoped Token 與 Webhook 死信。 */
export interface Plugin {
  id: string;
  organization_id: string;
  name: string;
  endpoint_url: string;
  subscribed_events: string[];
  is_active: boolean;
  created_at: string;
  updated_at: string;
}

export interface PluginInput {
  name: string;
  endpoint_url: string;
  subscribed_events: string[];
}

export interface PluginToken {
  id: string;
  plugin_id: string;
  scopes: string[];
  expires_at: string;
  revoked_at: string | null;
  created_by: string;
  created_at: string;
}

export interface WebhookDelivery {
  id: string;
  plugin_id: string;
  event_id: string;
  event_type: string;
  payload: unknown;
  attempt_count: number;
  next_attempt_at: string;
  status: string;
  last_status_code: number | null;
  last_error: string | null;
  signature: string;
  resend_count: number;
  last_resent_at: string | null;
  created_at: string;
  updated_at: string;
}

export const pluginApi = {
  list: () => request<Page<Plugin>>("/api/v1/plugins?page=1&page_size=50"),
  events: () => request<{ event_type: string; version: string; schema: unknown }[]>("/api/v1/plugins/events"),
  scopes: () => request<string[]>("/api/v1/plugins/scopes"),
  create: (input: PluginInput) =>
    send<{ plugin: Plugin; api_key: string; hmac_secret: string }>("/api/v1/plugins", "POST", input),
  update: (id: string, input: PluginInput & { is_active: boolean }) =>
    send<Plugin>(`/api/v1/plugins/${id}`, "PUT", input),
  deactivate: (id: string) => send<void>(`/api/v1/plugins/${id}`, "DELETE"),
  tokens: (id: string) => request<PluginToken[]>(`/api/v1/plugins/${id}/tokens`),
  createToken: (id: string, scopes: string[]) =>
    send<{ token: PluginToken; api_token: string }>(`/api/v1/plugins/${id}/tokens`, "POST", {
      scopes,
      expires_at: "2099-01-01T00:00:00Z",
    }),
  revokeToken: (pluginId: string, tokenId: string) =>
    send<void>(`/api/v1/plugins/${pluginId}/tokens/${tokenId}`, "DELETE"),
  deliveries: (path: string) => request<Page<WebhookDelivery>>(path),
  resend: (id: string) => send<WebhookDelivery>(`/api/v1/webhooks/deliveries/${id}/resend`, "POST"),
  resendBatch: (ids: string[]) =>
    send<{ items: WebhookDelivery[] }>("/api/v1/webhooks/deliveries/resend-batch", "POST", { ids }),
};

/** M09 供應商、雙帳本入貨與原 FIFO 層退貨。 */
export interface Supplier {
  id: string;
  organization_id: string;
  code: string;
  name: string;
  contact_name: string;
  phone: string;
  payment_terms: string;
  is_active: boolean;
  created_at: string;
  updated_at: string;
}

export interface SupplierInput {
  code: string;
  name: string;
  contact_name: string;
  phone: string;
  payment_terms: string;
}

export interface SupplierUpdate {
  name: string;
  contact_name: string;
  phone: string;
  payment_terms: string;
  is_active: boolean;
}

export interface PurchaseOrderLine {
  id: string;
  product_id: string;
  quantity: string;
  unit_cost: string;
  line_cost: string;
  returned_quantity: string;
}

export interface PurchaseOrder {
  id: string;
  organization_id: string;
  po_no: string;
  supplier_id: string;
  supplier_code: string;
  supplier_name: string;
  warehouse_id: string;
  status: string;
  currency: string;
  total_cost: string;
  paid_method: string;
  idempotency_key: string;
  journal_entry_id: string | null;
  ledger_ids: string[];
  received_at: string | null;
  created_at: string;
  lines: PurchaseOrderLine[];
}

export interface ReceivePurchaseInput {
  supplier_id: string;
  warehouse_id: string;
  currency: string;
  paid_method: "payable" | "bank";
  lines: { product_id: string; quantity: string; unit_cost: string }[];
}

export interface PurchaseReturn {
  id: string;
  organization_id: string;
  return_no: string;
  original_po_id: string;
  status: string;
  idempotency_key: string;
  total_cost: string;
  journal_entry_id: string | null;
  ledger_ids: string[];
  actor_id: string;
  occurred_at: string;
  lines: {
    id: string;
    original_line_id: string;
    product_id: string;
    quantity: string;
    unit_cost: string;
    line_cost: string;
  }[];
}

export const purchasingApi = {
  suppliers: (params: PurchasingListParams) =>
    request<Page<Supplier>>(purchaseListPath("suppliers", params)),
  orders: (params: PurchasingListParams) =>
    request<Page<PurchaseOrder>>(purchaseListPath("purchase-orders", params)),
  createSupplier: (input: SupplierInput) =>
    send<Supplier>("/api/v1/purchasing/suppliers", "POST", input),
  updateSupplier: (id: string, input: SupplierUpdate) =>
    send<Supplier>(`/api/v1/purchasing/suppliers/${id}`, "PUT", input),
  deleteSupplier: (id: string) =>
    send<void>(`/api/v1/purchasing/suppliers/${id}`, "DELETE"),
  receive: (input: ReceivePurchaseInput, idempotencyKey: string) =>
    request<PurchaseOrder>("/api/v1/purchasing/purchase-orders", {
      method: "POST",
      headers: { "idempotency-key": idempotencyKey },
      body: JSON.stringify(input),
    }),
  return: (id: string, lines: { original_line_id: string; quantity: string }[], idempotencyKey: string) =>
    request<PurchaseReturn>(`/api/v1/purchasing/purchase-orders/${id}/returns`, {
      method: "POST",
      headers: { "idempotency-key": idempotencyKey },
      body: JSON.stringify({ lines }),
    }),
};

/** M08 Open Core 授權、不可管改 Audit 與去敏診斷。 */
export const enterpriseApi = {
  status: () => request<EnterpriseStatus>("/api/v1/enterprise/status"),
  features: () => request<EnterpriseFeatures>("/api/v1/enterprise/features"),
  importLicense: (license: string) =>
    request<{ verified: boolean; status: EnterpriseStatus }>("/api/v1/enterprise/license", {
      method: "POST",
      body: JSON.stringify({ license }),
    }),
  auditLogs: (path: string) => request<AuditPage>(path),
  diagnostics: () => request<DiagnosticReport>("/api/v1/enterprise/diagnostics"),
  backupGuide: () => request<BackupGuide>("/api/v1/enterprise/backup-guide"),
};
