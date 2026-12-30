import assert from "node:assert/strict";
import { test } from "node:test";

import { catalogListPath, listPath } from "./api.ts";

test("M03 catalog list URL sends status=all for products, clients and schemas", () => {
  for (const resource of ["products", "clients", "custom-fields"]) {
    const path = catalogListPath(resource, { status: "all", page: 1, page_size: 10 });
    const query = new URL(path, "http://localhost").searchParams;
    assert.equal(query.get("status"), "all", `${resource} 必須送出 status=all`);
  }
});

test("M03 catalog list URL keeps active-by-default when status is omitted", () => {
  const path = catalogListPath("products", { page: 1, page_size: 10 });
  const query = new URL(path, "http://localhost").searchParams;
  assert.equal(query.has("status"), false, "未指定 status 時不可擅自改寫後端預設 active 語意");
});

test("M02 identity list URL sends status=all for every namespace", () => {
  for (const resource of ["employees", "roles", "stores", "warehouses"]) {
    const path = listPath(resource, { status: "all", page: 1, page_size: 10 });
    const query = new URL(path, "http://localhost").searchParams;
    assert.equal(query.get("status"), "all", `${resource} 必須送出 status=all`);
  }
});

test("M02 identity list URL omits status when it is not provided", () => {
  const path = listPath("employees", { page: 1, page_size: 10 });
  const query = new URL(path, "http://localhost").searchParams;
  assert.equal(query.has("status"), false);
});
