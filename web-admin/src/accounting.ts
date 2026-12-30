/** M05 金額輸入與查詢純函式：不用浮點數，也不把空白／零靜默當成合法金額。 */

export function parseMoneyInput(raw: string): string | null {
  const value = raw.trim();
  const match = /^(\d+)(?:\.(\d{1,4}))?$/.exec(value);
  if (!match) return null;
  const integer = BigInt(match[1]);
  const fraction = (match[2] ?? "").padEnd(4, "0");
  if (integer === 0n && BigInt(fraction) === 0n) return null;
  return `${integer.toString()}.${fraction}`;
}

export function moneyEqual(left: string, right: string): boolean {
  const a = parseMoneyInput(left);
  const b = parseMoneyInput(right);
  return a !== null && b !== null && a === b;
}

export interface AccountingListParams {
  account_type?: string;
  status?: string;
  start_date?: string;
  end_date?: string;
  party_type?: string;
  party_id?: string;
  page?: number;
  per_page?: number;
}

export function accountingListPath(resource: string, params: AccountingListParams): string {
  const query = new URLSearchParams();
  if (params.account_type) query.set("account_type", params.account_type);
  if (params.status) query.set("status", params.status);
  if (params.start_date) query.set("start_date", params.start_date);
  if (params.end_date) query.set("end_date", params.end_date);
  if (params.party_type) query.set("party_type", params.party_type);
  if (params.party_id) query.set("party_id", params.party_id);
  if (params.page !== undefined) query.set("page", String(params.page));
  if (params.per_page !== undefined) query.set("per_page", String(params.per_page));
  const suffix = query.toString();
  return `/api/v1/accounting/${resource}${suffix ? `?${suffix}` : ""}`;
}
