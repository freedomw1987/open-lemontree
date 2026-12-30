import Decimal from "decimal.js";
import { decimal, fixed, nonNegative, rounded, ZERO } from "./money";
import type { PosProduct } from "./types";

export interface CartLine {
  product: PosProduct;
  quantity: string;
  lineDiscount: string;
}

export interface Discount {
  kind: "percent" | "fixed";
  value: string;
}

export interface CalculatedCartLine {
  productId: string;
  quantity: string;
  unitPrice: string;
  discountAmount: string;
  orderDiscountAmount: string;
  grossTotal: string;
  lineTotal: string;
  taxAmount: string;
  shippingAmount: string;
}

export interface CalculatedCart {
  lines: CalculatedCartLine[];
  subtotal: string;
  discountTotal: string;
  taxTotal: string;
  shippingTotal: string;
  total: string;
}

function allocate(total: Decimal, weights: Decimal[]): Decimal[] {
  if (weights.length === 0 || total.isZero()) return weights.map(() => new Decimal(0));
  const sum = weights.reduce((acc, weight) => acc.plus(weight), new Decimal(0));
  if (!sum.isPositive()) throw new Error("折後小計為零時不可再分攤金額");
  let used = new Decimal(0);
  return weights.map((weight, index) => {
    if (index === weights.length - 1) return total.minus(used);
    const part = rounded(total.times(weight).dividedBy(sum));
    used = used.plus(part);
    return part;
  });
}

/** 與 lt-pos calculate_order 同序：行折扣 → 整單折扣分攤 → 稅 → 獨立運費。 */
export function calculateCart(
  input: CartLine[],
  discount: Discount | null,
  taxRate: string,
  shipping: string,
): CalculatedCart {
  if (input.length === 0 || input.length > 100) throw new Error("訂單必須有 1 至 100 行明細");
  let subtotal = new Decimal(0);
  let lineDiscountTotal = new Decimal(0);
  const lines = input.map((line) => {
    const quantity = nonNegative(line.quantity, "商品數量");
    if (!quantity.isPositive()) throw new Error("商品數量必須大於零");
    const unitPrice = nonNegative(line.product.price, "商品單價");
    const gross = rounded(quantity.times(unitPrice));
    const lineDiscount = nonNegative(line.lineDiscount, "行折扣");
    if (lineDiscount.greaterThan(gross)) throw new Error("行折扣不可超過商品小計");
    subtotal = subtotal.plus(gross);
    lineDiscountTotal = lineDiscountTotal.plus(lineDiscount);
    return {
      productId: line.product.id,
      quantity: fixed(quantity),
      unitPrice: fixed(unitPrice),
      discountAmount: fixed(lineDiscount),
      gross: gross,
      net: gross.minus(lineDiscount),
      orderDiscount: new Decimal(0),
      tax: new Decimal(0),
      shipping: new Decimal(0),
    };
  });

  const afterLine = subtotal.minus(lineDiscountTotal);
  let orderDiscount = new Decimal(0);
  if (discount) {
    const value = nonNegative(discount.value, "整單折扣");
    if (discount.kind === "percent") {
      if (value.greaterThan(100)) throw new Error("百分比折扣不可超過 100");
      orderDiscount = rounded(afterLine.times(value).dividedBy(100));
    } else {
      orderDiscount = value;
    }
  }
  if (orderDiscount.greaterThan(afterLine)) throw new Error("整單折扣不可超過折後小計");
  const allocatedDiscount = allocate(orderDiscount, lines.map((line) => line.net));
  lines.forEach((line, index) => {
    line.orderDiscount = allocatedDiscount[index] ?? new Decimal(0);
    line.net = line.net.minus(line.orderDiscount);
  });

  const discountTotal = lineDiscountTotal.plus(orderDiscount);
  const net = subtotal.minus(discountTotal);
  const parsedTaxRate = nonNegative(taxRate, "稅率");
  if (parsedTaxRate.greaterThan(1000)) throw new Error("稅率不可超過 1000%");
  const taxTotal = rounded(net.times(parsedTaxRate).dividedBy(100));
  const shippingTotal = nonNegative(shipping, "運費");
  const taxParts = allocate(taxTotal, lines.map((line) => line.net));
  const shippingParts = allocate(shippingTotal, lines.map((line) => line.net));
  lines.forEach((line, index) => {
    line.tax = taxParts[index] ?? new Decimal(0);
    line.shipping = shippingParts[index] ?? new Decimal(0);
  });

  return {
    lines: lines.map((line) => ({
      productId: line.productId,
      quantity: line.quantity,
      unitPrice: line.unitPrice,
      discountAmount: line.discountAmount,
      orderDiscountAmount: fixed(line.orderDiscount),
      grossTotal: fixed(line.gross),
      lineTotal: fixed(line.net),
      taxAmount: fixed(line.tax),
      shippingAmount: fixed(line.shipping),
    })),
    subtotal: fixed(subtotal),
    discountTotal: fixed(discountTotal),
    taxTotal: fixed(taxTotal),
    shippingTotal: fixed(shippingTotal),
    total: fixed(net.plus(taxTotal).plus(shippingTotal)),
  };
}

export function addToCart(lines: CartLine[], product: PosProduct, quantity = "1"): CartLine[] {
  const existing = lines.find((line) => line.product.id === product.id);
  if (!existing) return [...lines, { product, quantity: fixed(decimal(quantity)), lineDiscount: ZERO }];
  return lines.map((line) => line.product.id === product.id
    ? { ...line, quantity: fixed(decimal(line.quantity).plus(decimal(quantity))) }
    : line);
}

export function totalCartQuantity(lines: CartLine[]): string {
  return fixed(lines.reduce((sum, line) => sum.plus(decimal(line.quantity)), new Decimal(0)));
}

export function updateCartQuantity(lines: CartLine[], productId: string, quantity: string): CartLine[] {
  const parsed = nonNegative(quantity, "商品數量");
  if (parsed.isZero()) return lines.filter((line) => line.product.id !== productId);
  return lines.map((line) => line.product.id === productId ? { ...line, quantity: fixed(parsed) } : line);
}

export function changeCartQuantity(lines: CartLine[], productId: string, delta: string): CartLine[] {
  const current = lines.find((line) => line.product.id === productId);
  if (!current) return lines;
  const next = decimal(current.quantity).plus(decimal(delta));
  return updateCartQuantity(lines, productId, next.isNegative() ? "0" : fixed(next));
}

export function cartFingerprint(
  lines: CartLine[],
  discount: Discount | null,
  taxRate: string,
  shipping: string,
  accountCode: string,
  clientId: string | null,
  storeId = "",
  warehouseId = "",
): string {
  return JSON.stringify({
    storeId,
    warehouseId,
    lines: lines.map((line) => [line.product.id, line.quantity, line.product.price, line.lineDiscount]),
    discount,
    taxRate,
    shipping,
    accountCode,
    clientId,
  });
}
