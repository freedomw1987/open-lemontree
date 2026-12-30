import assert from "node:assert/strict";
import { test } from "node:test";

import { dryRunSummary, exchangePath, rowErrorText } from "./importExport.ts";

test("M06 import/export page builds real endpoint paths and bounded export pagination", () => {
  assert.equal(exchangePath("products", "dry-run"), "/api/v1/import-export/products/dry-run");
  assert.equal(exchangePath("opening_balances", "commit"), "/api/v1/import-export/opening_balances/commit");
  const url = new URL(exchangePath("clients", "export", { format: "json", page: 2, pageSize: 500 }), "http://localhost");
  assert.equal(url.searchParams.get("format"), "json");
  assert.equal(url.searchParams.get("page"), "2");
  assert.equal(url.searchParams.get("page_size"), "500");
});

test("M06 dry-run table keeps exact row, field, code and 98/100 summary", () => {
  const report = {
    dataset: "products",
    transaction_mode: "atomic",
    total_rows: 100,
    importable_rows: 98,
    errors: [
      { row_number: 12, field: "sku", code: "required", message: "SKU 不可為空" },
      { row_number: 45, field: "price", code: "negative_decimal", message: "售價不可為負數" },
    ],
  };
  assert.equal(dryRunSummary(report), "共 100 筆；可匯入 98 筆；錯誤 2 筆；整批原子模式");
  assert.equal(rowErrorText(report.errors[0]), "第 12 行 · sku · required：SKU 不可為空");
  assert.equal(rowErrorText(report.errors[1]), "第 45 行 · price · negative_decimal：售價不可為負數");
});
