export interface PurchasingListParams {
  q?: string;
  supplier_id?: string;
  status?: string;
  page?: number;
  page_size?: number;
}

export interface PurchasingCostLine {
  quantity: string;
  unit_cost: string;
}

/** M09 查詢參數單一組裝點；空白篩選不送出，頁碼永遠為有界正整數。 */
export function purchaseListPath(kind: "suppliers" | "purchase-orders", params: PurchasingListParams): string {
  const query = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value === undefined || value === "") continue;
    query.set(key, typeof value === "number" ? String(Math.max(1, Math.min(Math.trunc(value), key === "page" ? 1_000_000 : 100))) : value);
  }
  const suffix = query.toString();
  return `/api/v1/purchasing/${kind}${suffix ? `?${suffix}` : ""}`;
}

function units(raw: string): bigint {
  const value = raw.trim();
  const match = /^(\d+)(?:\.(\d{1,4}))?$/.exec(value);
  if (!match) throw new Error(`必須是最多四位小數的正數：${raw}`);
  const whole = match[1].replace(/^0+(?=\d)/, "");
  const fraction = (match[2] ?? "").padEnd(4, "0");
  return BigInt(whole) * 10_000n + BigInt(fraction || "0");
}

function scaled(value: bigint): string {
  const negative = value < 0n;
  const absolute = negative ? -value : value;
  const text = absolute.toString().padStart(5, "0");
  return `${negative ? "-" : ""}${text.slice(0, -4)}.${text.slice(-4)}`;
}

function lineCost(line: PurchasingCostLine): bigint {
  // quantity 與 unit_cost 皆 4dp，乘積為 8dp；以整數 half-up 到 4dp，絕不經 Number。
  return (units(line.quantity) * units(line.unit_cost) + 5_000n) / 10_000n;
}

export function purchaseTotal(lines: PurchasingCostLine[]): string {
  if (lines.length === 0) return "0.0000";
  return scaled(lines.reduce((sum, line) => sum + lineCost(line), 0n));
}

export function remainingReturnQuantity(quantity: string, returned: string): string {
  const remaining = units(quantity) - units(returned);
  return scaled(remaining < 0n ? 0n : remaining);
}

export function canConfirmReturn(rawQuantity: string, originalQuantity: string, returnedQuantity: string): boolean {
  try {
    const requested = units(rawQuantity);
    return requested > 0n && requested + units(returnedQuantity) <= units(originalQuantity);
  } catch {
    return false;
  }
}

/** 收貨屬雙帳本寫入：必須資料有效、總額大於零且使用者在 Dialog 二次確認。 */
export function canConfirmReceipt(confirmed: boolean, valid: boolean, total: string): boolean {
  try {
    return confirmed && valid && units(total) > 0n;
  } catch {
    return false;
  }
}
