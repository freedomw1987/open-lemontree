import assert from "node:assert/strict";
import test from "node:test";

import {
  canConfirmReceipt,
  canConfirmReturn,
  purchaseListPath,
  purchaseTotal,
  remainingReturnQuantity,
} from "./purchasing.ts";

test("M09 filter and pagination query preserves supplier, keyword, status and bounds", () => {
  assert.equal(
    purchaseListPath("purchase-orders", { q: "PO-1001", supplier_id: "sup-1", status: "received", page: 2, page_size: 20 }),
    "/api/v1/purchasing/purchase-orders?q=PO-1001&supplier_id=sup-1&status=received&page=2&page_size=20",
  );
});

test("M09 multi-line total uses decimal-string arithmetic without floating point", () => {
  assert.equal(purchaseTotal([
    { quantity: "2", unit_cost: "10.0001" },
    { quantity: "3", unit_cost: "12.3456" },
    { quantity: "1", unit_cost: "0.3333" },
  ]), "57.3703");
});

test("M09 return cap is based on cumulative returned quantity", () => {
  assert.equal(remainingReturnQuantity("10", "3.5"), "6.5000");
  assert.equal(canConfirmReturn("6.5", "10", "3.5"), true);
  assert.equal(canConfirmReturn("6.5001", "10", "3.5"), false);
  assert.equal(canConfirmReturn("0", "10", "3.5"), false);
});

test("M09 destructive receipt and return actions require second confirmation", () => {
  assert.equal(canConfirmReceipt(false, true, "57.3703"), false);
  assert.equal(canConfirmReceipt(true, true, "57.3703"), true);
  assert.equal(canConfirmReceipt(true, false, "57.3703"), false);
  assert.equal(canConfirmReceipt(true, true, "0.0000"), false);
});
