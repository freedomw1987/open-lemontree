export interface AuthenticatedUser {
  id: string;
  name: string;
  email: string;
  role: string;
  organization_id: string;
}

export interface LoginResponse {
  token: string;
  token_type: string;
  expires_in: number;
  refresh_token: string;
  refresh_expires_in: number;
  user: AuthenticatedUser;
}

export interface ErrorEnvelope {
  code: string;
  message: string;
  details: { field: string; message: string }[];
  request_id: string | null;
}

export interface Page<T> {
  items: T[];
  total: number;
  page: number;
  per_page: number;
  next_page: number | null;
  total_pages: number;
}

export interface CatalogPage<T> {
  items: T[];
  total: number;
  page: number;
  page_size: number;
  total_pages: number;
}

export interface PosProduct {
  id: string;
  sku: string;
  barcode: string;
  name: string;
  price: string;
  currency: string;
  unit: string;
  custom_fields: Record<string, unknown>;
}

export interface CustomFieldDefinition {
  id: string;
  entity: "product" | "client";
  key: string;
  label: string;
  field_type: "string" | "number" | "boolean" | "date" | "enum";
  required: boolean;
  showInPos: boolean;
  enabled: boolean;
}

export interface Client {
  id: string;
  code: string;
  name: string;
  custom_fields: Record<string, unknown>;
  is_active: boolean;
}

export interface FifoAllocation {
  layer_id: string | null;
  quantity: string;
  unit_cost: string;
  cost: string;
  received_at: string;
}

export interface SalesOrderLine {
  id: string;
  product_id: string;
  quantity: string;
  unit_price: string;
  discount_amount: string;
  order_discount_amount: string;
  gross_total: string;
  line_total: string;
  tax_amount: string;
  shipping_amount: string;
  cogs_total: string;
  refunded_quantity: string;
  fifo_allocations: FifoAllocation[];
}

export interface SalesOrder {
  id: string;
  organization_id: string;
  order_no: string;
  store_id: string;
  warehouse_id: string;
  status: string;
  currency: string;
  subtotal: string;
  discount_total: string;
  tax_total: string;
  shipping_total: string;
  total: string;
  paid_total: string;
  refunded_total: string;
  client_id: string | null;
  cashier_id: string;
  idempotency_key: string;
  journal_entry_id: string | null;
  occurred_at: string;
  lines: SalesOrderLine[];
  payment: {
    id: string;
    method: string;
    account_id: string;
    amount: string;
    client_id: string | null;
  };
}

export interface CheckoutLineInput {
  product_id: string;
  quantity: string;
  unit_price: string;
  discount_amount: string;
}

export interface CheckoutRequest {
  store_id: string;
  warehouse_id: string;
  currency: string;
  client_id: string | null;
  lines: CheckoutLineInput[];
  discount: { kind: "percent" | "fixed"; value: string } | null;
  tax_rate: string;
  shipping_total: string;
  payment: { method: string; account_id: string; client_id: string | null };
}

export interface RefundRequest {
  lines: { original_line_id: string; quantity: string }[];
}

export interface SalesReturn {
  id: string;
  return_no: string;
  original_order_id: string;
  status: string;
  idempotency_key: string;
  refund_amount: string;
  cogs_amount: string;
  journal_entry_id: string | null;
  occurred_at: string;
  lines: unknown[];
}

export interface PaymentSummary {
  method: string;
  account_code: string;
  gross_received: string;
  refunded: string;
  net_received: string;
}

export interface DayCloseEntry {
  id: string;
  kind: "sale" | "return";
  direction: "income" | "refund";
  order_id: string;
  order_no: string;
  return_id: string | null;
  return_no: string | null;
  journal_entry_id: string | null;
  occurred_at: string;
  status: string;
  payment_method: string;
  currency: string;
  gross_sales: string;
  discount_total: string;
  refund_total: string;
  net_income: string;
  sale_count: number;
  return_count: number;
}

export interface DayClose {
  date: string | null;
  occurred_from: string | null;
  occurred_to: string | null;
  store_id: string;
  gross_sales: string;
  discount_total: string;
  refund_total: string;
  net_income: string;
  cogs_total: string;
  gross_profit: string;
  sale_count: number;
  return_count: number;
  payments: PaymentSummary[];
}

export type PaperSize = "58mm" | "80mm" | "A4";

export interface TerminalConfig {
  storeId: string;
  storeName: string;
  warehouseId: string;
  warehouseName: string;
  cashAccountId: string;
  bankAccountId: string;
  receivableAccountId: string;
  webAdminUrl: string;
  paperSize: PaperSize;
}
