import type {
  AuthenticatedUser, CatalogPage, CheckoutRequest, Client, CustomFieldDefinition, DayClose, DayCloseEntry,
  ErrorEnvelope, LoginResponse, Page, PosProduct, RefundRequest, SalesOrder, SalesReturn,
} from "./types";
import type { UtcInstantRange } from "./localDayRange";

const API_BASE = (import.meta.env.VITE_API_BASE ?? "/api/v1").replace(/\/$/, "");
const TOKEN_KEY = "open-lemontree.token";
const REFRESH_TOKEN_KEY = "open-lemontree.refresh-token";
export const AUTH_EXPIRED_EVENT = "open-lemontree.auth-expired";
let refreshPromise: Promise<boolean> | null = null;

export class ApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly details: ErrorEnvelope["details"];
  readonly requestId: string | null;

  constructor(status: number, envelope: Partial<ErrorEnvelope>) {
    const original = envelope.message ?? `HTTP ${status}`;
    const prefix = status === 401
      ? "登入已過期，請重新登入"
      : status === 403
        ? "權限不足"
        : status === 413
          ? "單據內容過大，請減少明細行數"
          : "API 請求失敗";
    super(`${prefix}：${original}`);
    this.name = "ApiError";
    this.status = status;
    this.code = envelope.code ?? "UNKNOWN";
    this.details = envelope.details ?? [];
    this.requestId = envelope.request_id ?? null;
  }
}

export function loadToken(): string | null {
  try { return window.localStorage.getItem(TOKEN_KEY); } catch { return null; }
}

export function loadRefreshToken(): string | null {
  try { return window.localStorage.getItem(REFRESH_TOKEN_KEY); } catch { return null; }
}

export function saveSession(session: LoginResponse): void {
  window.localStorage.setItem(TOKEN_KEY, session.token);
  window.localStorage.setItem(REFRESH_TOKEN_KEY, session.refresh_token);
}

export function clearToken(): void {
  try {
    window.localStorage.removeItem(TOKEN_KEY);
    window.localStorage.removeItem(REFRESH_TOKEN_KEY);
  } catch {
    // 私密模式無 storage 時，React auth state 仍會清除。
  }
}

function notifyAuthExpired(): void {
  window.dispatchEvent(new Event(AUTH_EXPIRED_EVENT));
}

function schemaError(path: string, expectation: string): Error {
  return new Error(`API 回應格式錯誤：${path} ${expectation}`);
}

function objectBody(body: unknown, label: string): Record<string, unknown> {
  if (typeof body !== "object" || body === null || Array.isArray(body)) throw schemaError(label, "必須是物件");
  return body as Record<string, unknown>;
}

function pageValidator<T>(label: string): (body: unknown) => Page<T> {
  return (body) => {
    const value = objectBody(body, label);
    if (!Array.isArray(value.items)) throw schemaError(`${label}.items`, "必須是陣列");
    if (typeof value.next_page !== "number" && value.next_page !== null) throw schemaError(`${label}.next_page`, "必須是頁碼或 null");
    return body as Page<T>;
  };
}

function catalogPageValidator<T>(label: string): (body: unknown) => CatalogPage<T> {
  return (body) => {
    const value = objectBody(body, label);
    if (!Array.isArray(value.items)) throw schemaError(`${label}.items`, "必須是陣列");
    return body as CatalogPage<T>;
  };
}

function orderValidator(body: unknown): SalesOrder {
  const value = objectBody(body, "checkout");
  if (typeof value.id !== "string" || typeof value.order_no !== "string") throw schemaError("checkout", "缺訂單 ID／單號");
  if (!Array.isArray(value.lines)) throw schemaError("checkout.lines", "必須是陣列");
  if (typeof value.payment !== "object" || value.payment === null) throw schemaError("checkout.payment", "必須是物件");
  for (const field of ["subtotal", "discount_total", "tax_total", "shipping_total", "total", "paid_total"]) {
    if (typeof value[field] !== "string") throw schemaError(`checkout.${field}`, "必須是十進位字串");
  }
  return body as SalesOrder;
}

function returnValidator(body: unknown): SalesReturn {
  const value = objectBody(body, "refund");
  if (typeof value.id !== "string" || typeof value.return_no !== "string") throw schemaError("refund", "缺退貨 ID／單號");
  if (!Array.isArray(value.lines)) throw schemaError("refund.lines", "必須是陣列");
  return body as SalesReturn;
}

function dayCloseValidator(body: unknown): DayClose {
  const value = objectBody(body, "day-close");
  if (!Array.isArray(value.payments)) throw schemaError("day-close.payments", "必須是陣列");
  value.payments.forEach((payment, index) => {
    const row = objectBody(payment, `day-close.payments[${index}]`);
    if (typeof row.account_code !== "string") throw schemaError(`day-close.payments[${index}].account_code`, "必須是科目字串");
    for (const field of ["gross_received", "refunded", "net_received"]) {
      if (typeof row[field] !== "string") throw schemaError(`day-close.payments[${index}].${field}`, "必須是十進位字串");
    }
  });
  for (const field of ["gross_sales", "discount_total", "refund_total", "net_income", "cogs_total", "gross_profit"]) {
    if (typeof value[field] !== "string") throw schemaError(`day-close.${field}`, "必須是十進位字串");
  }
  if (typeof value.sale_count !== "number" || typeof value.return_count !== "number") throw schemaError("day-close.count", "成交／退貨筆數必須是整數");
  return body as DayClose;
}

function userValidator(body: unknown): AuthenticatedUser {
  const value = objectBody(body, "auth.me");
  if (typeof value.name !== "string" || typeof value.role !== "string") throw schemaError("auth.me", "缺使用者名稱／角色");
  return body as AuthenticatedUser;
}

function loginValidator(body: unknown): LoginResponse {
  const value = objectBody(body, "auth.login");
  if (typeof value.token !== "string" || typeof value.refresh_token !== "string") throw schemaError("auth.login", "缺 access／refresh token");
  if (typeof value.user !== "object" || value.user === null) throw schemaError("auth.login.user", "必須是物件");
  userValidator(value.user);
  return body as LoginResponse;
}

async function parseResponse<T>(response: Response, validator?: (body: unknown) => T): Promise<T> {
  const text = await response.text();
  let body: unknown = null;
  if (text) {
    try { body = JSON.parse(text); } catch {
      if (response.ok) throw new Error("API 回應格式錯誤：預期 JSON，請檢查伺服器契約");
      body = { message: text };
    }
  }
  if (!response.ok) {
    const envelope = typeof body === "object" && body !== null ? body as Partial<ErrorEnvelope> : {};
    throw new ApiError(response.status, envelope);
  }
  return validator ? validator(body) : body as T;
}

async function fetchWithAuth(path: string, init: RequestInit): Promise<{ response: Response; requestToken: string | null }> {
  const token = loadToken();
  try {
    const response = await fetch(`${API_BASE}${path}`, {
      ...init,
      headers: {
        ...(init.body ? { "content-type": "application/json" } : {}),
        ...(token ? { authorization: `Bearer ${token}` } : {}),
        ...(init.headers as Record<string, string> | undefined),
      },
    });
    return { response, requestToken: token };
  } catch (error) {
    throw new Error(`網絡連線失敗，請檢查 API 後重試：${error instanceof Error ? error.message : String(error)}`);
  }
}

function refreshSession(): Promise<boolean> {
  if (refreshPromise) return refreshPromise;
  const refreshToken = loadRefreshToken();
  if (!refreshToken) return Promise.resolve(false);
  refreshPromise = (async () => {
    try {
      const response = await fetch(`${API_BASE}/auth/refresh`, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ refresh_token: refreshToken }),
      });
      if (!response.ok) return false;
      const session = await parseResponse(response, loginValidator);
      saveSession(session);
      return true;
    } catch {
      return false;
    } finally {
      refreshPromise = null;
    }
  })();
  return refreshPromise;
}

export async function requestApi<T>(
  path: string,
  init: RequestInit = {},
  validator?: (body: unknown) => T,
  allowRefresh = true,
): Promise<T> {
  const { response, requestToken } = await fetchWithAuth(path, init);
  if (response.status === 401 && path !== "/auth/login" && path !== "/auth/refresh") {
    // 同一 token 的 401 先 refresh；已被其他請求輪換的舊 token 401，只用新 token 重試一次，不再 refresh。
    if (allowRefresh && requestToken === loadToken() && await refreshSession()) {
      return requestApi<T>(path, {
        ...init,
        headers: { ...(init.headers as Record<string, string> | undefined), authorization: `Bearer ${loadToken() ?? ""}` },
      }, validator, false);
    }
    if (allowRefresh && requestToken !== loadToken() && loadToken()) {
      return requestApi<T>(path, {
        ...init,
        headers: { ...(init.headers as Record<string, string> | undefined), authorization: `Bearer ${loadToken() ?? ""}` },
      }, validator, false);
    }
    if (requestToken === loadToken()) {
      clearToken();
      notifyAuthExpired();
    }
  }
  return parseResponse(response, validator);
}

function queryPath(path: string, values: Record<string, string>): string {
  return `${path}?${new URLSearchParams(values).toString()}`;
}

export const authApi = {
  login: (email: string, password: string) => requestApi<LoginResponse>("/auth/login", {
    method: "POST",
    body: JSON.stringify({ email, password }),
  }, loginValidator, false),
  me: () => requestApi<AuthenticatedUser>("/auth/me", {}, userValidator),
};

export const posApi = {
  products: (q: string, page: number, perPage: number) => requestApi<Page<PosProduct>>(
    queryPath("/pos/products", { q, page: String(page), per_page: String(perPage) }), {}, pageValidator<PosProduct>("products"),
  ),
  orders: (storeId: string, status: string, page: number, perPage: number, range: UtcInstantRange = {}) => requestApi<Page<SalesOrder>>(
    queryPath("/pos/orders", {
      store_id: storeId,
      ...(status ? { status } : {}),
      page: String(page),
      per_page: String(perPage),
      ...(range.from ? { occurred_from: range.from } : {}),
      ...(range.to ? { occurred_to: range.to } : {}),
    }),
    {}, pageValidator<SalesOrder>("orders"),
  ),
  checkout: (payload: CheckoutRequest, key: string) => requestApi<SalesOrder>("/pos/checkout", {
    method: "POST", headers: { "Idempotency-Key": key }, body: JSON.stringify(payload),
  }, orderValidator),
  refund: (orderId: string, payload: RefundRequest, key: string) => requestApi<SalesReturn>(`/pos/orders/${orderId}/returns`, {
    method: "POST", headers: { "Idempotency-Key": key }, body: JSON.stringify(payload),
  }, returnValidator),
  dayCloseEntries: (range: UtcInstantRange, storeId: string, page: number, perPage: number) => requestApi<Page<DayCloseEntry>>(
    queryPath("/pos/day-close/entries", {
      ...(range.from ? { occurred_from: range.from } : {}),
      ...(range.to ? { occurred_to: range.to } : {}),
      store_id: storeId,
      page: String(page),
      per_page: String(perPage),
    }), {}, pageValidator<DayCloseEntry>("day-close entries"),
  ),
  dayClose: (range: UtcInstantRange | string, storeId: string) => requestApi<DayClose>(
    queryPath("/pos/day-close", typeof range === "string"
      // 舊呼叫只作 UTC 會計日兼容；新頁面必須傳共用 UTC instants。
      ? { date: range, store_id: storeId }
      : {
        ...(range.from ? { occurred_from: range.from } : {}),
        ...(range.to ? { occurred_to: range.to } : {}),
        store_id: storeId,
      }), {}, dayCloseValidator,
  ),
};

export const catalogApi = {
  clients: () => requestApi<CatalogPage<Client>>("/catalog/clients?status=active&page=1&page_size=100", {}, catalogPageValidator<Client>("clients")),
  customFields: () => requestApi<CatalogPage<CustomFieldDefinition>>("/catalog/custom-fields?status=all&page=1&page_size=100", {}, catalogPageValidator<CustomFieldDefinition>("custom-fields")),
};
