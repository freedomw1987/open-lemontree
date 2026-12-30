// OpenAPI-driven least-privilege surface scan. Loaded by runtime-role.mjs so DB/process cleanup stays identical.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const HTTP_METHODS = new Set(["get", "post", "put", "patch", "delete"]);
const PRIVILEGE_ERROR = /insufficient privilege|42501|permission denied/i;
const INPUT_STATES = new Set([400, 409, 422]);
const money = "10.0000";
const day = new Date().toISOString().slice(0, 10);
const SURFACE_FUNCTION_GRANTS = [
  "purchasing_create_supplier(jsonb)", "purchasing_update_supplier(uuid,uuid,jsonb)", "purchasing_delete_supplier(uuid,uuid)",
  "purchasing_insert_receipt(jsonb,jsonb)", "purchasing_complete_receipt(uuid,uuid)", "purchasing_insert_return(jsonb,jsonb)",
  "purchasing_set_return_allocations(uuid,uuid,jsonb)", "purchasing_complete_return(uuid,uuid)",
  "append_purchase_return(uuid,uuid,uuid,uuid,numeric,uuid,uuid,jsonb)",
];
const SURFACE_COLUMN_GRANTS = [
  ["plugins", "updated_at", "UPDATE"], ["plugin_api_tokens", "created_at", "UPDATE"],
  ["webhook_deliveries", "updated_at", "UPDATE"], ["suppliers", "updated_at", "UPDATE"],
];
const DIAGNOSTIC_TABLES = ["identity_schema_migrations", "catalog_schema_migrations", "inventory_schema_migrations", "accounting_schema_migrations", "pos_schema_migrations", "enterprise_schema_migrations"];

function compact(value, limit = 500) {
  return String(value ?? "").replaceAll(/\s+/g, " ").slice(0, limit);
}
function pageHasItems(body, minimum = 1) {
  return Array.isArray(body?.items) && body.items.length >= minimum;
}
function verifySurfaceGrants(h, expected = true) {
  const rows = [];
  for (const signature of SURFACE_FUNCTION_GRANTS) {
    const actual = h.runtimeSql(`select has_function_privilege(current_user,'${signature}','EXECUTE');`) === "t";
    const publicExecute = h.runtimeSql(`select case when p.proacl is null then true else coalesce((select bool_or(a.grantee=0) from aclexplode(p.proacl) a where a.privilege_type='EXECUTE'),false) end from pg_proc p where p.oid='${signature}'::regprocedure;`) === "t";
    assert.equal(actual, expected, `${signature} runtime EXECUTE expected=${expected}`);
    assert.equal(publicExecute, false, `${signature} must not be executable by PUBLIC`);
    rows.push({ signature, runtime_execute: actual, public_execute: publicExecute });
    h.log(`SURFACE_FUNCTION_PRIVILEGE signature=${signature} runtime_execute=${actual} public_execute=${publicExecute}`);
  }
  for (const [table, column, privilege] of SURFACE_COLUMN_GRANTS) {
    const actual = h.runtimeSql(`select has_column_privilege(current_user,'${table}','${column}','${privilege}');`) === "t";
    assert.equal(actual, expected, `${table}.${column} ${privilege} expected=${expected}`);
    rows.push({ table, column, privilege, runtime_allowed: actual });
    h.log(`SURFACE_COLUMN_PRIVILEGE table=${table} column=${column} privilege=${privilege} runtime_allowed=${actual}`);
  }
  for (const table of DIAGNOSTIC_TABLES) {
    const actual = h.runtimeSql(`select has_table_privilege(current_user,'${table}','SELECT');`) === "t";
    assert.equal(actual, expected, `${table} SELECT expected=${expected}`);
    rows.push({ table, privilege: "SELECT", runtime_allowed: actual });
    h.log(`SURFACE_TABLE_PRIVILEGE table=${table} privilege=SELECT runtime_allowed=${actual}`);
  }
  return rows;
}

function operationList(spec) {
  const operations = [];
  for (const [path, pathItem] of Object.entries(spec.paths)) {
    for (const [method, operation] of Object.entries(pathItem)) {
      if (!HTTP_METHODS.has(method)) continue;
      assert.ok(operation.operationId, `${method.toUpperCase()} ${path} has no operationId`);
      operations.push({ path, method: method.toUpperCase(), operationId: operation.operationId, operation });
    }
  }
  assert.ok(operations.length > 0, "OpenAPI yielded zero operations");
  assert.equal(new Set(operations.map((item) => item.operationId)).size, operations.length, "operationIds must be unique");
  return operations;
}

async function buildFixtures(h) {
  const { api, runId, ownerPsql, ownerJson } = h;
  await h.startRuntime(h.license);
  const session = await h.setupLogin();
  const { setupResult, token } = session;
  const c = {
    ...session,
    runId,
    organizationId: setupResult.organization.id,
    adminId: setupResult.admin.id,
    storeId: setupResult.store.id,
    warehouseId: setupResult.warehouse.id,
  };
  const call = async (method, path, body, expected = [200, 201, 204], key) => (await api(method, path, {
    token, body, expected, idempotencyKey: key,
  })).body;
  const unique = (label) => `${label}-${runId.replaceAll("-", "").slice(-8)}`;
  c.unique = unique;
  c.productCreateBody = {
    sku: unique("SURF-SKU"), barcode: `588${String(Date.now()).slice(-10)}`, name: "Surface 主商品",
    price: "25.0000", currency: "HKD", unit: "件", custom_fields: {},
  };
  c.product = await call("POST", "/api/v1/catalog/products", c.productCreateBody);
  c.productId = c.product.id;
  c.productDelete = await call("POST", "/api/v1/catalog/products", {
    ...c.productCreateBody, sku: unique("SURF-DEL-SKU"), barcode: `589${String(Date.now()).slice(-10)}`, name: "Surface 待刪商品",
  });
  c.productDeleteId = c.productDelete.id;
  await call("POST", "/api/v1/inventory/receipts", {
    warehouse_id: c.warehouseId, product_id: c.productId, quantity: "100.0000", unit_cost: money,
  });
  const accounts = await call("GET", "/api/v1/accounting/accounts?page=1&per_page=100");
  assert.ok(pageHasItems(accounts), "fixture accounts must not be empty");
  c.cashAccount = accounts.items.find((item) => item.code === "1001");
  c.bankAccount = accounts.items.find((item) => item.code === "1002");
  assert.ok(c.cashAccount && c.bankAccount, "fixture built-in cash/bank accounts are required");
  c.account = await call("POST", "/api/v1/accounting/accounts", { code: unique("1999"), name: "Surface 更新科目", account_type: "asset" });
  c.accountId = c.account.id;
  c.accountDelete = await call("POST", "/api/v1/accounting/accounts", { code: unique("1998"), name: "Surface 刪除科目", account_type: "asset" });
  c.accountDeleteId = c.accountDelete.id;
  c.journalBody = {
    entry_date: day, memo: "Surface manual balanced journal", source_type: "manual", base_currency: "HKD",
    lines: [
      { account_code: "1001", side: "debit", amount: "1.0000" },
      { account_code: "1002", side: "credit", amount: "1.0000" },
    ],
  };
  c.journal = await call("POST", "/api/v1/accounting/journals", c.journalBody, [201], unique("surface-journal"));
  c.journalId = c.journal.id;

  const clientBody = { code: unique("SURF-CLI"), name: "Surface 客戶", contact_name: "Surface", custom_fields: {} };
  c.client = await call("POST", "/api/v1/catalog/clients", clientBody);
  c.clientId = c.client.id;
  c.clientBody = { ...clientBody, is_active: true };
  c.clientDelete = await call("POST", "/api/v1/catalog/clients", { ...clientBody, code: unique("SURF-CLI-DEL") });
  c.clientDeleteId = c.clientDelete.id;
  c.customFieldBody = { entity: "product", key: "surface_field", label: "Surface field", field_type: "string", enabled: true, filterable: true, required: false, enum_options: [] };
  c.customField = await call("POST", "/api/v1/catalog/custom-fields", c.customFieldBody);
  c.customFieldId = c.customField.id;
  c.customFieldDelete = await call("POST", "/api/v1/catalog/custom-fields", { ...c.customFieldBody, key: "surface_delete" });
  c.customFieldDeleteId = c.customFieldDelete.id;

  c.roleBody = { name: unique("Surface Role"), description: "Surface scan", permissions: ["product:read"] };
  c.role = await call("POST", "/api/v1/identity/roles", c.roleBody);
  c.roleId = c.role.id;
  c.roleDelete = await call("POST", "/api/v1/identity/roles", { ...c.roleBody, name: unique("Surface Role Delete") });
  c.roleDeleteId = c.roleDelete.id;
  c.employeeBody = {
    name: "Surface Employee", email: `surface-${runId}@lemon.test`, password: "Surface-Str0ng!2026",
    role_id: c.roleId, store_ids: [c.storeId], warehouse_ids: [c.warehouseId],
  };
  c.employee = await call("POST", "/api/v1/identity/employees", c.employeeBody);
  c.employeeId = c.employee.id;
  c.employeeDelete = await call("POST", "/api/v1/identity/employees", { ...c.employeeBody, email: `surface-del-${runId}@lemon.test` });
  c.employeeDeleteId = c.employeeDelete.id;
  c.storeBody = { code: unique("SURF-S02"), name: "Surface 更新店", default_pos_warehouse_id: null };
  c.store = await call("POST", "/api/v1/identity/stores", c.storeBody);
  c.storeUpdateId = c.store.id;
  c.storeDelete = await call("POST", "/api/v1/identity/stores", { code: unique("SURF-S03"), name: "Surface 刪除店" });
  c.storeDeleteId = c.storeDelete.id;
  c.warehouseBody = { store_id: c.storeId, code: unique("SURF-W02"), name: "Surface 次倉", allow_negative_stock: false, is_default: false };
  c.warehouse = await call("POST", "/api/v1/identity/warehouses", c.warehouseBody);
  c.warehouse2Id = c.warehouse.id;
  c.warehouseUpdate = await call("POST", "/api/v1/identity/warehouses", { ...c.warehouseBody, code: unique("SURF-W03"), name: "Surface 更新倉" });
  c.warehouseUpdateId = c.warehouseUpdate.id;
  c.warehouseDelete = await call("POST", "/api/v1/identity/warehouses", { ...c.warehouseBody, code: unique("SURF-W04"), name: "Surface 刪除倉" });
  c.warehouseDeleteId = c.warehouseDelete.id;

  c.supplierBody = { code: unique("SURF-SUP"), name: "Surface 供應商", contact_name: "Surface", phone: "12345678", payment_terms: "NET30" };
  c.supplier = await call("POST", "/api/v1/purchasing/suppliers", c.supplierBody);
  c.supplierId = c.supplier.id;
  c.supplierDelete = await call("POST", "/api/v1/purchasing/suppliers", { ...c.supplierBody, code: unique("SURF-SUP-DEL") });
  c.supplierDeleteId = c.supplierDelete.id;
  c.purchaseBody = {
    supplier_id: c.supplierId, warehouse_id: c.warehouseId, currency: "HKD", paid_method: "payable",
    lines: [{ product_id: c.productId, quantity: "2.0000", unit_cost: money }],
  };
  c.purchase = await call("POST", "/api/v1/purchasing/purchase-orders", c.purchaseBody, [201], unique("surface-purchase"));
  c.purchaseId = c.purchase.id;
  assert.ok(c.purchase.lines?.[0]?.id, "purchase fixture needs an original line");

  c.pluginBody = { name: unique("Surface Plugin"), endpoint_url: "http://127.0.0.1:9/events", subscribed_events: ["order.completed"] };
  c.pluginCreated = await call("POST", "/api/v1/plugins", c.pluginBody);
  c.plugin = c.pluginCreated.plugin;
  c.pluginId = c.plugin.id;
  c.pluginDelete = (await call("POST", "/api/v1/plugins", { ...c.pluginBody, name: unique("Surface Plugin Delete") })).plugin;
  c.pluginDeleteId = c.pluginDelete.id;
  c.tokenBody = { scopes: ["catalog:read"], expires_at: new Date(Date.now() + 3600000).toISOString() };
  c.pluginToken = await call("POST", `/api/v1/plugins/${c.pluginId}/tokens`, c.tokenBody);
  c.tokenId = c.pluginToken.token.id;
  c.tokenRevoke = await call("POST", `/api/v1/plugins/${c.pluginId}/tokens`, c.tokenBody);
  c.tokenRevokeId = c.tokenRevoke.token.id;

  c.checkoutBody = {
    store_id: c.storeId, warehouse_id: c.warehouseId, currency: "HKD", client_id: null,
    lines: [{ product_id: c.productId, quantity: "1.0000", unit_price: "25.0000", discount_amount: "0.0000" }],
    discount: null, tax_rate: null, shipping_total: null,
    payment: { method: "cash", account_id: c.cashAccount.id, client_id: null },
  };
  c.pendingCompleteKey = unique("surface-pending-complete");
  c.pendingComplete = await call("POST", "/api/v1/pos/orders", c.checkoutBody, [201], c.pendingCompleteKey);
  c.pendingCompleteId = c.pendingComplete.id;
  c.pendingCancel = await call("POST", "/api/v1/pos/orders", c.checkoutBody, [201], unique("surface-pending-cancel"));
  c.pendingCancelId = c.pendingCancel.id;
  c.completedOrder = await call("POST", "/api/v1/pos/checkout", c.checkoutBody, [201], unique("surface-complete-one"));
  c.completedOrderId = c.completedOrder.id;
  c.completedLineId = c.completedOrder.lines[0].id;
  c.completedOrder2 = await call("POST", "/api/v1/pos/checkout", c.checkoutBody, [201], unique("surface-complete-two"));

  c.transferBody = {
    source_warehouse_id: c.warehouseId, destination_warehouse_id: c.warehouse2Id,
    idempotency_key: unique("surface-transfer-fixture"), lines: [{ product_id: c.productId, quantity: "1.0000" }],
  };
  c.transferComplete = await call("POST", "/api/v1/inventory/transfers", c.transferBody);
  c.transferCompleteId = c.transferComplete.id;
  c.transferCancel = await call("POST", "/api/v1/inventory/transfers", { ...c.transferBody, idempotency_key: unique("surface-transfer-cancel") });
  c.transferCancelId = c.transferCancel.id;
  c.stockTakeBody = {
    warehouse_id: c.warehouseId, idempotency_key: unique("surface-stock-take"),
    lines: [{ product_id: c.productId, actual_quantity: "100.0000", unit_cost: money }],
  };
  c.stockTakeSubmit = await call("POST", "/api/v1/inventory/stock-takes", c.stockTakeBody);
  c.stockTakeSubmitId = c.stockTakeSubmit.id;
  c.stockTakeApprove = await call("POST", "/api/v1/inventory/stock-takes", { ...c.stockTakeBody, idempotency_key: unique("surface-stock-approve") });
  await call("POST", `/api/v1/inventory/stock-takes/${c.stockTakeApprove.id}/submit`, undefined);
  c.stockTakeApproveId = c.stockTakeApprove.id;
  c.stockTakeCancel = await call("POST", "/api/v1/inventory/stock-takes", { ...c.stockTakeBody, idempotency_key: unique("surface-stock-cancel") });
  c.stockTakeCancelId = c.stockTakeCancel.id;

  const deadline = Date.now() + 25000;
  let deliveries = [];
  while (Date.now() < deadline) {
    deliveries = ownerJson(`select coalesce(json_agg(id order by created_at),'[]') from webhook_deliveries where plugin_id='${c.pluginId}' and status='dead_letter';`) ?? [];
    if (deliveries.length >= 2) break;
    await new Promise((resolveWait) => setTimeout(resolveWait, 100));
  }
  assert.ok(deliveries.length >= 2, "two real outbox events must exhaust retries into dead-letter fixtures");
  c.deliveryId = deliveries[0];
  c.deliveryBatchId = deliveries[1];
  c.importCommitCsv = `sku,barcode,name,price,currency,unit\n${unique("SURF-IMP")},599${String(Date.now()).slice(-10)},Surface Import,12.0000,HKD,件\n`;
  c.importDryRunCsv = `sku,barcode,name,price,currency,unit\n${unique("SURF-DRY")},600${String(Date.now()).slice(-10)},Surface Dry,12.0000,HKD,件\n`;
  h.log(`SURFACE_FIXTURES_PASS product=${c.productId} order=${c.completedOrderId} plugin=${c.pluginId} deliveries=${deliveries.length}`);
  return c;
}

function pathParameters(operationId, c) {
  const one = (id) => ({ id });
  const map = {
    update_account: one(c.accountId), delete_account: one(c.accountDeleteId), account_ledger: one(c.cashAccount.id),
    get_journal: one(c.journalId), reverse_journal: one(c.journalId),
    get_client: one(c.clientId), update_client: one(c.clientId), delete_client: one(c.clientDeleteId), patch_client_fields: one(c.clientId),
    get_custom_field: one(c.customFieldId), update_custom_field: one(c.customFieldId), delete_custom_field: one(c.customFieldDeleteId),
    product_by_barcode: { barcode: c.product.barcode }, patch_product_fields: one(c.productId),
    get_product: one(c.productId), update_product: one(c.productId), delete_product: one(c.productDeleteId),
    update_employee: one(c.employeeId), delete_employee: one(c.employeeDeleteId),
    update_role: one(c.roleId), delete_role: one(c.roleDeleteId),
    update_store: one(c.storeUpdateId), delete_store: one(c.storeDeleteId),
    update_warehouse: one(c.warehouseUpdateId), delete_warehouse: one(c.warehouseDeleteId),
    list_layers: { product_id: c.productId }, list_ledger: { product_id: c.productId },
    approve_stock_take: one(c.stockTakeApproveId), cancel_stock_take: one(c.stockTakeCancelId), submit_stock_take: one(c.stockTakeSubmitId),
    cancel_transfer: one(c.transferCancelId), complete_transfer: one(c.transferCompleteId),
    update_plugin: one(c.pluginId), deactivate_plugin: one(c.pluginDeleteId), list_tokens: one(c.pluginId), create_token: one(c.pluginId),
    revoke_token: { id: c.pluginId, token_id: c.tokenRevokeId },
    get_order: one(c.completedOrderId), cancel_order: one(c.pendingCancelId), complete_order: one(c.pendingCompleteId),
    receipt: one(c.completedOrderId), refund: one(c.completedOrderId),
    get_purchase_order: one(c.purchaseId), return_purchase: one(c.purchaseId),
    get_supplier: one(c.supplierId), update_supplier: one(c.supplierId), delete_supplier: one(c.supplierDeleteId),
    resend_delivery: one(c.deliveryId),
  };
  if (["commit", "dry_run", "export", "download_template"].includes(operationId)) return { dataset: "products" };
  return map[operationId] ?? {};
}

function requestBody(operationId, c, h) {
  const bodies = {
    create_account: { code: "1903", name: "Surface 新科目", account_type: "asset" },
    update_account: { is_active: true },
    post_journal: { ...c.journalBody, memo: "Surface scan journal" },
    login: { email: "runtime-admin@lemon.test", password: "E2E-Runtime-Str0ng!2026" },
    refresh: { refresh_token: c.refreshToken },
    create_client: { ...c.clientBody, code: c.unique("SURF-CLI-NEW"), is_active: undefined },
    update_client: c.clientBody,
    patch_client_fields: { custom_fields: {} },
    create_custom_field: { ...c.customFieldBody, key: "surface_new" },
    update_custom_field: c.customFieldBody,
    create_product: { ...c.productCreateBody, sku: c.unique("SURF-SKU-NEW"), barcode: `601${String(Date.now()).slice(-10)}` },
    update_product: { ...c.productCreateBody, is_active: true },
    patch_product_fields: { custom_fields: { surface_field: "plugin-patched" } },
    import_license: { license: h.license.license },
    create_employee: { ...c.employeeBody, email: `surface-new-${c.runId}@lemon.test` },
    update_employee: { ...c.employeeBody, is_active: true, password: null },
    create_role: { ...c.roleBody, name: c.unique("Surface Role New") },
    update_role: { ...c.roleBody, is_active: true },
    create_store: { code: c.unique("SURF-S04"), name: "Surface 新店", default_pos_warehouse_id: null },
    update_store: { ...c.storeBody, is_active: true },
    create_warehouse: { ...c.warehouseBody, code: c.unique("SURF-W05"), name: "Surface 新倉" },
    update_warehouse: { ...c.warehouseBody, code: c.warehouseUpdate.code, store_id: c.storeId, is_active: true },
    create_issue: { warehouse_id: c.warehouseId, product_id: c.productId, quantity: "1.0000" },
    create_receipt: { warehouse_id: c.warehouseId, product_id: c.productId, quantity: "1.0000", unit_cost: money },
    create_stock_take: { ...c.stockTakeBody, idempotency_key: c.unique("surface-stock-new") },
    create_transfer: { ...c.transferBody, idempotency_key: c.unique("surface-transfer-new") },
    create_plugin: { ...c.pluginBody, name: c.unique("Surface Plugin New") },
    update_plugin: { ...c.pluginBody, is_active: true },
    create_token: c.tokenBody,
    checkout: c.checkoutBody,
    create_order: c.checkoutBody,
    refund: { lines: [{ original_line_id: c.completedLineId, quantity: "1.0000" }] },
    receive_purchase: c.purchaseBody,
    return_purchase: { lines: [{ original_line_id: c.purchase.lines[0].id, quantity: "1.0000" }] },
    create_supplier: { ...c.supplierBody, code: c.unique("SURF-SUP-NEW") },
    update_supplier: { ...c.supplierBody, is_active: true },
    resend_batch: { ids: [c.deliveryBatchId] },
    create: {
      company_name: "Surface second setup", base_currency: "HKD", admin_name: "Should Not Replace", admin_email: "surface-second@lemon.test",
      admin_password: "Surface-Second-Str0ng!", store_name: "Surface second store", warehouse_name: "Surface second warehouse",
    },
  };
  if (operationId === "commit") return c.importCommitCsv;
  if (operationId === "dry_run") return c.importDryRunCsv;
  return bodies[operationId];
}

function queryFor(operationId, c) {
  if (["day_close", "day_close_entries", "day_close_receipt"].includes(operationId)) return {
    store_id: c.storeId,
    occurred_from: new Date(Date.now() - 86400000).toISOString(),
    occurred_to: new Date(Date.now() + 60000).toISOString(),
  };
  if (["list_accounts", "account_ledger", "list_journals", "day_close_entries", "list_orders", "list_pos_products"].includes(operationId)) return { page: 1, per_page: 100 };
  if (["list_clients", "list_custom_fields", "list_products", "list_employees", "list_roles", "list_stores", "list_warehouses", "list_plugins", "list_purchase_orders", "list_suppliers", "list_layers", "list_ledger", "list_stock", "list_audit_logs"].includes(operationId)) return { page: 1, page_size: 100, status: "all" };
  if (operationId === "list_deliveries") return { page: 1, page_size: 100 };
  return {};
}

function verifyContent(item, body, text, c) {
  const id = item.operationId;
  const nonemptyPages = ["list_accounts", "list_journals", "list_clients", "list_custom_fields", "list_products", "list_employees", "list_roles", "list_stores", "list_warehouses", "list_layers", "list_ledger", "list_stock", "list_plugins", "list_orders", "list_pos_products", "list_purchase_orders", "list_suppliers", "list_deliveries", "list_audit_logs", "account_ledger"];
  if (nonemptyPages.includes(id)) assert.ok(pageHasItems(body), `${id} silent empty page despite fixtures`);
  const expectedIds = {
    get_journal: c.journalId, get_client: c.clientId, get_custom_field: c.customFieldId, get_product: c.productId,
    get_order: c.completedOrderId, get_purchase_order: c.purchaseId, get_supplier: c.supplierId,
  };
  if (expectedIds[id]) assert.equal(body?.id, expectedIds[id], `${id} returned wrong/missing entity`);
  if (id === "me") assert.equal(body?.id, c.adminId);
  if (id === "product_by_barcode") assert.equal(body?.id, c.productId);
  if (["event_schemas", "token_scopes", "permission_catalog"].includes(id)) assert.ok(Array.isArray(body) && body.length > 0, `${id} silent empty registry`);
  if (id === "list_tokens") assert.ok(Array.isArray(body) && body.some((token) => token.id === c.tokenId), "list_tokens omitted fixture token");
  if (id === "status") assert.equal(body?.initialized, true, "setup/status must report initialized");
  if (id === "health") assert.ok(Number(body?.database?.applied_migrations) > 0, "health migration count silently zero");
  if (id === "meta") {
    assert.equal(body?.name, "open-lemontree", "meta product name silently changed or vanished");
    assert.ok(typeof body?.version === "string" && body.version.length > 0, "meta version silently empty");
  }
  if (id === "enterprise_status") {
    assert.equal(body?.tier, "EE", "enterprise status lost the active EE tier");
    assert.equal(body?.state, "active", "enterprise status is not active");
    assert.ok(body?.license_id && body.features?.includes("ops_diagnostics"), "enterprise status omitted license identity or ops feature");
  }
  if (id === "features") {
    assert.ok(Array.isArray(body?.features) && body.features.length > 0, "features silently empty");
    assert.ok(body.features.some((feature) => feature.feature === "offline_license" && feature.enabled === true && feature.available === true), "features omitted enabled offline_license");
  }
  if (id === "diagnostics") {
    const versions = body?.database?.migration_versions;
    assert.equal(body?.database?.status, "ok", "diagnostics database status silently degraded");
    assert.ok(versions && Object.keys(versions).length >= 7, "diagnostics omitted migration versions");
    assert.ok(["foundation", "identity", "catalog", "inventory", "accounting", "pos", "enterprise"].every((module) => Number(versions[module]) > 0), "diagnostics contains a missing/zero module migration version");
    assert.ok(Number(body?.database?.connections) >= 1, "diagnostics connection count silently zero");
  }
  if (id === "backup_guide") {
    assert.equal(body?.destructive_command_executed, false, "backup guide claims a destructive command ran");
    assert.ok(Array.isArray(body?.steps) && body.steps.length >= 2, "backup guide steps silently empty");
    assert.ok(body.steps.some((step) => step.command?.includes("pg_dump")) && body.steps.some((step) => step.command?.includes("pg_restore")), "backup guide omitted dump/restore commands");
  }
  if (id === "day_close") assert.ok(Number(body?.sale_count) >= 1, "day_close silently omitted completed sales");
  if (id === "day_close_entries") assert.ok(pageHasItems(body), "day_close_entries silently empty");
  if (["day_close_receipt", "receipt", "export_audit_logs", "export", "download_template"].includes(id)) assert.ok(text.length > 20, `${id} silent empty export/receipt`);
  if (id === "trial_balance") assert.ok(Array.isArray(body?.items) && body.items.length > 0, "trial_balance silently empty");
}

async function executeOperation(h, c, item) {
  const parameters = pathParameters(item.operationId, c);
  let path = item.path.replaceAll(/\{([^}]+)\}/g, (_, name) => {
    assert.ok(parameters[name] !== undefined, `${item.operationId} missing path parameter ${name}`);
    return encodeURIComponent(parameters[name]);
  });
  const query = queryFor(item.operationId, c);
  const search = new URLSearchParams();
  for (const [key, value] of Object.entries(query)) if (value !== undefined) search.set(key, String(value));
  if (search.size) path += `?${search}`;
  const body = requestBody(item.operationId, c, h);
  const headers = {};
  if (!["login", "create", "status", "health"].includes(item.operationId)) headers.authorization = `Bearer ${c.token}`;
  let wireBody;
  if (body !== undefined) {
    if (["commit", "dry_run"].includes(item.operationId)) {
      headers["content-type"] = "text/csv";
      wireBody = body;
    } else {
      headers["content-type"] = "application/json";
      wireBody = JSON.stringify(body);
    }
  }
  const requiredHeader = item.operation.parameters?.find((parameter) => parameter.in === "header" && parameter.required);
  if (requiredHeader || ["post_journal", "reverse_journal", "checkout", "create_order", "complete_order", "refund", "receive_purchase", "return_purchase"].includes(item.operationId)) {
    headers["idempotency-key"] = item.operationId === "complete_order" ? c.pendingCompleteKey : c.unique(`surface-${item.operationId}`);
  }
  const response = await fetch(new URL(path, `${h.apiOrigin}/`), {
    method: item.method, headers, body: wireBody, signal: AbortSignal.timeout(20000),
  });
  const text = await response.text();
  let parsed = null;
  if (text && response.headers.get("content-type")?.includes("json")) {
    try { parsed = JSON.parse(text); } catch { parsed = null; }
  }
  const result = {
    operation_id: item.operationId, method: item.method, path: item.path, resolved_path: path,
    status: response.status, verdict: "work", evidence: "",
  };
  if (PRIVILEGE_ERROR.test(text)) {
    result.verdict = "BUG";
    result.evidence = `database privilege error: ${compact(text)}`;
  } else if (response.status >= 500) {
    result.verdict = "BUG";
    result.evidence = `5xx: ${compact(text)}`;
  } else if ([401, 403].includes(response.status)) {
    result.verdict = "authz_normal";
  } else if (INPUT_STATES.has(response.status)) {
    result.verdict = "input_state";
    result.evidence = compact(text, 240);
  } else if (response.status >= 200 && response.status < 300) {
    try {
      verifyContent(item, parsed, text, c);
      result.evidence = "2xx; content assertions passed";
    } catch (error) {
      result.verdict = "BUG";
      result.evidence = `silent degradation: ${error.message}`;
    }
  } else {
    result.verdict = "unexpected";
    result.evidence = compact(text);
  }
  if (result.verdict === "BUG") {
    const server = h.children.find((child) => child.name === "lt-server-runtime-role" && !child.exited);
    const lines = server && readFileSync(server.path, "utf8").split("\n").filter(Boolean);
    result.server_log = compact(lines?.filter((line) => PRIVILEGE_ERROR.test(line)).at(-1)
      ?? lines?.filter((line) => /ERROR|error/i.test(line)).at(-1) ?? lines?.at(-1) ?? "no server log", 700);
    h.log(`SURFACE_BUG ${item.method} ${item.path} status=${result.status} evidence=${result.evidence} server_log=${result.server_log}`);
  } else {
    h.log(`SURFACE_RESULT ${item.method} ${item.path} status=${result.status} verdict=${result.verdict}`);
  }
  return result;
}

function authoritySha256() {
  return createHash("sha256").update(readFileSync(new URL("../docker/runtime-role-grants.sql", import.meta.url))).digest("hex");
}
function expectRuntimeDenied(h, name, sql, matcher = /permission denied|forbidden|controlled|direct/i) {
  const result = h.runtimePsql(sql);
  assert.notEqual(result.status, 0, `${name}: query unexpectedly succeeded`);
  assert.match(result.stderr, matcher, `${name}: unexpected error ${result.stderr}`);
  h.log(`SURFACE_NEGATIVE_PASS ${name} error=${result.stderr}`);
}
function verifySurfaceNegativeGuards(h) {
  expectRuntimeDenied(h, "plugin_secrets_select", "select * from plugin_secrets;");
  expectRuntimeDenied(h, "plugin_api_key_hash_select", "select api_key_hash from plugins;");
  expectRuntimeDenied(h, "plugins_row_lock_is_not_direct_write", "update plugins set name='attacker';");
  expectRuntimeDenied(h, "plugin_tokens_row_lock_is_not_direct_write", "update plugin_api_tokens set revoked_at=now();");
  expectRuntimeDenied(h, "deliveries_row_lock_is_not_direct_write", "update webhook_deliveries set status='pending';");
  expectRuntimeDenied(h, "suppliers_row_lock_is_not_direct_write", "update suppliers set name='attacker';");
  expectRuntimeDenied(h, "plugins_granted_column_direct_write", "update plugins set updated_at=now();", /direct plugin writes are forbidden/i);
  expectRuntimeDenied(h, "plugin_tokens_granted_column_direct_write", "update plugin_api_tokens set created_at=now();", /direct plugin token writes are forbidden/i);
  expectRuntimeDenied(h, "deliveries_granted_column_direct_write", "update webhook_deliveries set updated_at=now();", /direct webhook delivery writes are forbidden/i);
  expectRuntimeDenied(h, "suppliers_granted_column_direct_write", "update suppliers set updated_at=now();", /direct purchasing writes are forbidden/i);
  for (const [table, column] of SURFACE_COLUMN_GRANTS) {
    const rows = h.runtimeSql(`select count(*) from (select id from ${table} limit 1 for update) locked;`);
    assert.equal(rows, "1", `${table}.${column} grant must permit SELECT FOR UPDATE`);
    h.log(`SURFACE_ROW_LOCK_PASS table=${table} granted_column=${column}`);
  }
}
async function surfaceMutationA(h, operations, fixtures) {
  h.log("SURFACE_MUTATION_A_DIFF revoke all nine new function grants, four column grants and six diagnostic SELECT grants to reproduce the pre-fix ACL");
  for (const signature of SURFACE_FUNCTION_GRANTS) h.ownerPsql(h.dbName, `revoke all on function public.${signature} from ${h.role};`);
  for (const [table, column, privilege] of SURFACE_COLUMN_GRANTS) h.ownerPsql(h.dbName, `revoke ${privilege}(${column}) on table public.${table} from ${h.role};`);
  for (const table of DIAGNOSTIC_TABLES) h.ownerPsql(h.dbName, `revoke select on table public.${table} from ${h.role};`);
  h.evidence.steps.surface_grants_before = verifySurfaceGrants(h, false);
  const target = operations.find((item) => item.operationId === "create_supplier");
  const red = await executeOperation(h, fixtures, target);
  assert.equal(red.verdict, "BUG", "removing purchasing_create_supplier must turn create_supplier red");
  assert.equal(red.status, 500);
  assert.match(red.server_log ?? "", /purchasing_create_supplier|permission denied/i);
  h.log(`SURFACE_MUTATION_A_EXPECTED_RED POST /api/v1/purchasing/suppliers status=${red.status} server_log=${red.server_log}`);
  h.provision();
  h.evidence.steps.surface_grants_restored = verifySurfaceGrants(h, true);
  const restored = await executeOperation(h, fixtures, target);
  assert.equal(restored.status, 201);
  assert.equal(restored.verdict, "work");
  verifySurfaceNegativeGuards(h);
  assert.equal(authoritySha256(), h.authorityShaBefore, "authority SQL bytes changed during surface mutation A");
  h.evidence.steps.surface_mutation_a = { red, restored, authority_sha256: h.authorityShaBefore };
  h.log(`SURFACE_MUTATION_A_PASS red_status=500 restored_status=201 authority_sha256=${h.authorityShaBefore}`);
}
function surfaceMutationB(h) {
  expectRuntimeDenied(h, "mutation_b_baseline_secret", "select * from plugin_secrets;");
  h.log("SURFACE_MUTATION_B_DIFF + GRANT SELECT,INSERT,UPDATE,DELETE ON ALL TABLES IN SCHEMA public TO lt_e2e_app");
  h.ownerPsql(h.dbName, `grant select,insert,update,delete on all tables in schema public to ${h.role};`);
  let red;
  try {
    expectRuntimeDenied(h, "mutation_b_blanket_secret", "select * from plugin_secrets;");
  } catch (error) {
    red = error.message;
  }
  assert.ok(red?.includes("unexpectedly succeeded"), "blanket grant must make secret negative assertion red");
  h.log(`SURFACE_MUTATION_B_EXPECTED_RED ${red}`);
  h.provision();
  verifySurfaceNegativeGuards(h);
  verifySurfaceGrants(h, true);
  assert.equal(authoritySha256(), h.authorityShaBefore, "authority SQL bytes changed during surface mutation B");
  h.evidence.steps.surface_mutation_b = { expected_red: red, restored_secret_denied: true, authority_sha256: h.authorityShaBefore };
  h.log(`SURFACE_MUTATION_B_PASS blanket_exposed_secret=true restored_secret_denied=true authority_sha256=${h.authorityShaBefore}`);
}

function writeSurfaceReport(h, operations, results) {
  const counts = Object.fromEntries(["work", "authz_normal", "input_state", "BUG", "unexpected"].map((key) => [key, results.filter((row) => row.verdict === key).length]));
  const report = {
    openapi_operations: operations.length,
    executed_operations: results.length,
    counts,
    reviewer_expected_operations: 108,
    results,
  };
  const jsonPath = join(h.artifactDir, `surface-results-${h.runId}.json`);
  const mdPath = join(h.artifactDir, `surface-results-${h.runId}.md`);
  writeFileSync(jsonPath, JSON.stringify(report, null, 2));
  const lines = [
    `# Runtime role surface — ${h.runId}`, "", `OpenAPI operations: ${operations.length}; executed: ${results.length}`, "",
    `Statistics: ${JSON.stringify(counts)}`, "", "| Operation | Method | Path | HTTP | Verdict | Evidence |", "|---|---|---|---:|---|---|",
    ...results.map((row) => `| ${row.operation_id} | ${row.method} | ${row.path} | ${row.status} | ${row.verdict} | ${compact(row.evidence, 240).replaceAll("|", "\\|")} |`),
  ];
  writeFileSync(mdPath, `${lines.join("\n")}\n`);
  h.evidence.steps.surface = { ...report, json_path: jsonPath, markdown_path: mdPath };
  h.log(`SURFACE_SCAN_COMPLETE total=${operations.length} executed=${results.length} counts=${JSON.stringify(counts)} report=${mdPath}`);
  return { report, jsonPath, mdPath };
}

export async function runSurface(h) {
  const specPath = new URL("../openapi/openapi.json", import.meta.url);
  const operations = operationList(JSON.parse(readFileSync(specPath, "utf8")));
  h.log(`SURFACE_OPENAPI total=${operations.length} reviewer_baseline=108 source=${specPath.pathname}`);
  assert.equal(operations.length, 108, "OpenAPI operation count drifted from reviewer baseline");
  h.evidence.steps.surface_grants_after = verifySurfaceGrants(h, true);
  const fixtures = await buildFixtures(h);
  if (h.mutation === "A") {
    await surfaceMutationA(h, operations, fixtures);
    return;
  }
  if (h.mutation === "B") {
    surfaceMutationB(h);
    return;
  }
  const results = [];
  for (const item of operations) results.push(await executeOperation(h, fixtures, item));
  const { report } = writeSurfaceReport(h, operations, results);
  assert.equal(report.executed_operations, report.openapi_operations, "every OpenAPI operation must be executed");
  assert.equal(report.counts.unexpected, 0, "valid surface fixtures produced unexpected statuses; inspect report before grants");
  assert.equal(report.counts.BUG, 0, `least-privilege surface has ${report.counts.BUG} BUG(s); inspect raw evidence`);
  verifySurfaceNegativeGuards(h);
  h.log(`E2E_RUNTIME_SURFACE_PASS total=${report.openapi_operations} bug=0`);
}
