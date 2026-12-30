import assert from "node:assert/strict";
import { test } from "node:test";

import { accountingListPath, moneyEqual, parseMoneyInput } from "./accounting.ts";

test("M05 amount fields never silently coerce blank, zero, negative or excess scale", () => {
  for (const invalid of ["", " ", "0", "0.0000", "-1", "1.23456", "abc", "1e3"]) {
    assert.equal(parseMoneyInput(invalid), null, `${JSON.stringify(invalid)} 不可靜默變成合法金額`);
  }
  assert.equal(parseMoneyInput("100"), "100.0000");
  assert.equal(parseMoneyInput("100.25"), "100.2500");
  assert.equal(moneyEqual("100", "100.0000"), true);
  assert.equal(moneyEqual("100", "100.0001"), false);
});

test("M05 accounting query keeps exact date and party filters with bounded pagination inputs", () => {
  const path = accountingListPath("trial-balance", { start_date: "2026-01-01", end_date: "2026-01-31", party_type: "client", party_id: "client-1" });
  const query = new URL(path, "http://localhost").searchParams;
  assert.equal(query.get("start_date"), "2026-01-01");
  assert.equal(query.get("end_date"), "2026-01-31");
  assert.equal(query.get("party_type"), "client");
  assert.equal(query.get("party_id"), "client-1");
  const journal = new URL(accountingListPath("journals", { page: 2, per_page: 20 }), "http://localhost");
  assert.equal(journal.searchParams.get("page"), "2");
  assert.equal(journal.searchParams.get("per_page"), "20");
});
