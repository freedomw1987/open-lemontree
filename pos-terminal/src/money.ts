import Decimal from "decimal.js";

// decimal.js：字串任意精度、明確捨入模式，與後端 NUMERIC(19,4) 對齊；不經 IEEE-754 number。
Decimal.set({ precision: 40, rounding: Decimal.ROUND_HALF_EVEN });

export const ZERO = "0.0000";
export const MAX_MONEY = "999999999999999.9999";

export function decimal(value: string, field = "金額"): Decimal {
  if (typeof value !== "string" || value.trim() === "") {
    throw new Error(`${field}必須是十進位字串`);
  }
  let parsed: Decimal;
  try {
    parsed = new Decimal(value);
  } catch {
    throw new Error(`${field}不是有效十進位數字`);
  }
  if (!parsed.isFinite()) throw new Error(`${field}必須是有限數字`);
  if (parsed.abs().greaterThan(MAX_MONEY)) throw new Error(`${field}超出 NUMERIC(19,4) 安全上限 ${MAX_MONEY}`);
  if ((parsed.decimalPlaces() ?? 0) > 4) throw new Error(`${field}最多四位小數，系統不會靜默捨入`);
  return parsed;
}

function assertResultLimit(value: Decimal): void {
  if (value.abs().greaterThan(MAX_MONEY)) throw new Error(`金額運算結果超出 NUMERIC(19,4) 安全上限 ${MAX_MONEY}`);
}

export function fixed(value: Decimal): string {
  assertResultLimit(value);
  return value.toDecimalPlaces(4, Decimal.ROUND_HALF_EVEN).toFixed(4);
}

export function rounded(value: Decimal): Decimal {
  assertResultLimit(value);
  return value.toDecimalPlaces(4, Decimal.ROUND_HALF_EVEN);
}

/** Testable decimal addition probe；輸入與輸出均不經 number。 */
export function decimalText(...values: string[]): string {
  return fixed(values.reduce((sum, value) => sum.plus(decimal(value)), new Decimal(0)));
}

export function nonNegative(value: string, field: string): Decimal {
  const parsed = decimal(value, field);
  if (parsed.isNegative()) throw new Error(`${field}不可為負數`);
  return parsed;
}

export function positive(value: string, field: string): Decimal {
  const parsed = decimal(value, field);
  if (!parsed.greaterThan(0)) throw new Error(`${field}必須大於零`);
  return parsed;
}
