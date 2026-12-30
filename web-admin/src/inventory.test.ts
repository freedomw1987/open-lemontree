import assert from "node:assert/strict";
import test from "node:test";

import { inventoryListPath } from "./api.ts";

test("M04 inventory overview query preserves filters and exact pagination", () => {
  assert.equal(
    inventoryListPath("stock", { warehouse_id: "w-1", product_id: "p-1", page: 2, page_size: 25 }),
    "/api/v1/inventory/stock?warehouse_id=w-1&product_id=p-1&page=2&page_size=25",
  );
});

test("M04 product ledger and layers use their distinct paginated routes", () => {
  assert.equal(
    inventoryListPath("products/p-1/ledger", { warehouse_id: "w-1", page: 3, page_size: 10 }),
    "/api/v1/inventory/products/p-1/ledger?warehouse_id=w-1&page=3&page_size=10",
  );
  assert.equal(
    inventoryListPath("products/p-1/layers", { warehouse_id: "w-1", page: 1, page_size: 10 }),
    "/api/v1/inventory/products/p-1/layers?warehouse_id=w-1&page=1&page_size=10",
  );
});
