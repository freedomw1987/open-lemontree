import assert from "node:assert/strict";
import test from "node:test";

import { optionalStockTakeCost } from "./inventoryCost.ts";

test("M04 M-09 blank stock-take cost uses server FIFO fallback instead of zero", () => {
  assert.equal(optionalStockTakeCost(""), undefined);
  assert.equal(optionalStockTakeCost("   "), undefined);
});

test("M04 M-09 explicit stock-take cost remains independent and precise", () => {
  assert.equal(optionalStockTakeCost("7600.00"), "7600.00");
  assert.equal(optionalStockTakeCost(" 12.3400 "), "12.3400");
});
