import { describe, expect, it } from "vitest";
import { fixtureConfig, fixtureOrder } from "./test/fixtures";
import { validatePayment, validateRefundQuantities } from "./validation";

describe("M06 payment and refund guards", () => {
  it("M06-payment-receivable-1101-requires-a-client", () => {
    expect(() => validatePayment("1101", null, fixtureConfig)).toThrow(/應收.*客戶/);
    expect(() => validatePayment("1101", "", fixtureConfig)).toThrow(/應收.*客戶/);
  });

  it("M06-payment-cash-1001-and-bank-1002-allow-walk-in-customers", () => {
    expect(validatePayment("1001", null, fixtureConfig).accountId).toBe(fixtureConfig.cashAccountId);
    expect(validatePayment("1002", null, fixtureConfig).accountId).toBe(fixtureConfig.bankAccountId);
    expect(validatePayment("1101", "client-1", fixtureConfig).clientId).toBe("client-1");
  });

  it("M06-refund-allows-exact-remaining-cumulative-quantity", () => {
    const result = validateRefundQuantities(fixtureOrder.lines, [{ originalLineId: fixtureOrder.lines[0]!.id, quantity: "3" }]);
    expect(result).toEqual([{ original_line_id: fixtureOrder.lines[0]!.id, quantity: "3.0000" }]);
  });

  it("M06-refund-blocks-cumulative-over-return-before-api-call", () => {
    const original = fixtureOrder.lines[0]!;
    const alreadyRefunded = { ...original, refunded_quantity: "2.0000" };
    expect(() => validateRefundQuantities([alreadyRefunded], [{ originalLineId: original.id, quantity: "1.0001" }]))
      .toThrow(/累計退貨.*超過/);
  });

  it("M06-refund-rejects-zero-negative-and-unknown-lines", () => {
    const original = fixtureOrder.lines[0]!;
    expect(() => validateRefundQuantities(fixtureOrder.lines, [{ originalLineId: original.id, quantity: "0" }])).toThrow(/大於零/);
    expect(() => validateRefundQuantities(fixtureOrder.lines, [{ originalLineId: original.id, quantity: "-1" }])).toThrow(/大於零/);
    expect(() => validateRefundQuantities(fixtureOrder.lines, [{ originalLineId: "missing", quantity: "1" }])).toThrow(/找不到/);
  });
});
