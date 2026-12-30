import { describe, expect, it } from "vitest";
import { addToCart, calculateCart, cartFingerprint, updateCartQuantity, type CartLine } from "./cart";
import { decimalText } from "./money";
import { fixtureProduct } from "./test/fixtures";

function line(quantity: string, unitPrice: string, discount = "0"): CartLine {
  return { product: { ...fixtureProduct, price: unitPrice }, quantity, lineDiscount: discount };
}

describe("M06 POS exact cart arithmetic", () => {
  it("M06-money-avoids-the-0.1-plus-0.2-floating-point-trap", () => {
    // Given two prices that are inexact in IEEE-754; When calculating; Then exact 4dp strings result.
    const result = calculateCart([line("1", "0.1"), line("1", "0.2")], null, "0", "0");
    expect(result.subtotal).toBe("0.3000");
    expect(result.total).toBe("0.3000");
    expect(decimalText("0.1", "0.2")).toBe("0.3000");
  });

  it("M06-money-matches-backend-percent-discount-tax-and-shipping", () => {
    const result = calculateCart(
      [line("2", "100", "1.25"), line("3", "33.33")],
      { kind: "percent", value: "10" }, "5", "8.88",
    );
    expect(result).toMatchObject({
      subtotal: "299.9900", discountTotal: "31.1240", taxTotal: "13.4433",
      shippingTotal: "8.8800", total: "291.1893",
    });
    expect(result.lines.map((item) => item.orderDiscountAmount)).toEqual(["19.8750", "9.9990"]);
  });

  it("M06-money-matches-fixed-discount-multi-line-4dp-example", () => {
    const result = calculateCart(
      [line("3", "12.3456", "1.1111")],
      { kind: "fixed", value: "0.5555" }, "10", "7.7777",
    );
    expect(result).toMatchObject({
      subtotal: "37.0368", discountTotal: "1.6666", taxTotal: "3.5370",
      shippingTotal: "7.7777", total: "46.6849",
    });
  });

  it("M06-money-rejects-excess-scale-and-over-discount-instead-of-silent-rounding", () => {
    expect(() => calculateCart([line("1", "1.00001")], null, "0", "0")).toThrow(/四位小數/);
    expect(() => calculateCart([line("1", "10", "11")], null, "0", "0")).toThrow(/行折扣/);
    expect(() => calculateCart([line("1", "10")], { kind: "fixed", value: "11" }, "0", "0")).toThrow(/整單折扣/);
  });

  it("M06-money-keeps-every-api-monetary-value-as-a-string", () => {
    const result = calculateCart([line("2", "10.125")], null, "2.5", "1");
    for (const value of [result.subtotal, result.discountTotal, result.taxTotal, result.shippingTotal, result.total]) {
      expect(typeof value).toBe("string");
      expect(value).toMatch(/^\d+\.\d{4}$/);
    }
  });
});

describe("M06 cart state and checkout intent fingerprint", () => {
  it("M06-cart-merges-product-quantities-with-decimal-arithmetic", () => {
    const first = addToCart([], fixtureProduct, "1.1");
    const merged = addToCart(first, fixtureProduct, "0.2");
    expect(merged).toHaveLength(1);
    expect(merged[0]?.quantity).toBe("1.3000");
  });

  it("M06-cart-removes-zero-quantity-and-preserves-other-lines", () => {
    const other = { ...fixtureProduct, id: "20000000-0000-4000-8000-000000000099" };
    const lines = addToCart(addToCart([], fixtureProduct), other);
    const updated = updateCartQuantity(lines, fixtureProduct.id, "0");
    expect(updated.map((item) => item.product.id)).toEqual([other.id]);
  });

  it("M06-cart-fingerprint-is-stable-for-retry-and-changes-for-a-new-cart", () => {
    const lines = [line("2", "10")];
    const fingerprint = cartFingerprint(lines, null, "0", "0", "1001", null);
    expect(cartFingerprint([line("2", "10")], null, "0", "0", "1001", null)).toBe(fingerprint);
    expect(cartFingerprint([line("3", "10")], null, "0", "0", "1001", null)).not.toBe(fingerprint);
  });
});
