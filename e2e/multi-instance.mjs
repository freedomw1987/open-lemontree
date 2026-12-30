#!/usr/bin/env node
// M1-M4：兩個真 EE lt-server 對同一個 PostgreSQL DB；業務、派送互斥、crash failover、跨實例並發。
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { createHmac, generateKeyPairSync, randomUUID, sign, timingSafeEqual } from "node:crypto";
import { appendFileSync, createWriteStream, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { assertEeServerBinary, findOrphanedChromes, findResidualProcesses, scanPorts } from "./hardening.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "..");
const adminRaw = process.env.TEST_DATABASE_URL;
const container = process.env.E2E_DOCKER_POSTGRES ?? "open-lemontree-postgres-1";
const apiPorts = {
  A: Number(process.env.E2E_API_PORT ?? 18430),
  B: Number(process.env.E2E_API_B_PORT ?? 18431),
};
const webhookPort = Number(process.env.E2E_WEBHOOK_PORT ?? 18432);
const artifactDir = resolve(process.env.E2E_ARTIFACT_DIR ?? "/tmp/open-lemontree-e2e-multi-instance");
const startedAt = Date.now();
const runId = `${process.pid}-${randomUUID().replaceAll("-", "").slice(0, 12)}`;
const logFile = resolve(process.env.E2E_LOG_FILE ?? join(artifactDir, `runner-${runId}.log`));
const chromeProfileRoot = join(artifactDir, "chrome-profiles", runId); // 本 runner 不開 Chrome，仍實查本 run orphan。
const only = process.argv.find((argument) => argument.startsWith("--only="))?.split("=")[1]?.toUpperCase() ?? null;
const evidence = { run_id: runId, started_at: new Date(startedAt).toISOString(), scenarios: {}, cleanup: {} };
const allChildren = [];
const createdDatabases = new Set();
mkdirSync(dirname(logFile), { recursive: true });
writeFileSync(logFile, "");

function log(message) {
  const line = `${new Date().toISOString()} ${message}`;
  process.stdout.write(`${line}\n`);
  appendFileSync(logFile, `${line}\n`);
}
function fail(message) { throw new Error(`E2E_MULTI_INSTANCE_FATAL: ${message}`); }
function redact(value) { return String(value).replaceAll(adminRaw ?? "\u0000", "<database-url>"); }
function sleep(ms) { return new Promise((resolveWait) => setTimeout(resolveWait, ms)); }
function assertDecimal(actual, expected, label) {
  assert.ok(Math.abs(Number(actual) - Number(expected)) < 0.0000001,
    `${label}: actual=${actual} expected=${expected}; inspect stock, FIFO, ledger and journal rows`);
}
function tail(file, count = 40) {
  if (!existsSync(file)) return "<no log>";
  return readFileSync(file, "utf8").split("\n").slice(-count).join("\n");
}
function psql(database, sql) {
  if (!adminRaw) fail("TEST_DATABASE_URL is required as the owner credential template");
  const admin = new URL(adminRaw);
  const result = spawnSync("docker", [
    "exec", "-i", container, "psql", "-U", decodeURIComponent(admin.username), "-d", database,
    "-At", "-v", "ON_ERROR_STOP=1",
  ], { input: sql, encoding: "utf8", maxBuffer: 16 * 1024 * 1024 });
  if (result.error) fail(`cannot execute docker/psql: ${result.error.message}`);
  if (result.status !== 0) fail(`psql failed (database=${database}, exit=${result.status}): ${redact(result.stderr.trim())}`);
  return result.stdout.trim();
}
function dbJson(context, sql) {
  const raw = psql(context.dbName, sql);
  return raw ? JSON.parse(raw.split("\n").at(-1)) : null;
}
async function waitFor(check, label, timeoutMs = 20000, intervalMs = 75) {
  const deadline = Date.now() + timeoutMs;
  let lastError;
  while (Date.now() < deadline) {
    try {
      const value = await check();
      if (value) return value;
    } catch (error) { lastError = error; }
    await sleep(intervalMs);
  }
  fail(`${label} timed out after ${timeoutMs}ms${lastError ? `: ${lastError.message}` : ""}; inspect both instance logs and DB claims`);
}
function issueLicense(label) {
  const { privateKey, publicKey } = generateKeyPairSync("ed25519");
  const privateDer = privateKey.export({ format: "der", type: "pkcs8" });
  const publicDer = publicKey.export({ format: "der", type: "spki" });
  const now = new Date();
  const payload = {
    version: 1, tier: "EE", features: ["offline_license", "audit_log", "ops_diagnostics", "sso", "official_plugins"],
    organization: `E2E Multi Instance ${label}`, issued_at: now.toISOString(),
    expires_at: new Date(now.getTime() + 86400000).toISOString(), license_id: `E2E-MI-${label}-${runId}`,
  };
  const payloadBytes = Buffer.from(JSON.stringify(payload));
  const signature = sign(null, payloadBytes, privateKey);
  const envelope = Buffer.from(JSON.stringify({ payload: payloadBytes.toString("base64"), signature: signature.toString("base64") }));
  return { license: envelope.toString("base64"), publicKey: publicDer.subarray(publicDer.length - 32).toString("base64") };
}
function startChild(context, instance) {
  const path = join(artifactDir, `lt-server-${context.name}-${instance}-${runId}.log`);
  const stream = createWriteStream(path);
  const databaseUrl = new URL(adminRaw);
  databaseUrl.pathname = `/${context.dbName}`;
  const child = spawn(context.serverBinary, [], {
    cwd: root, detached: true, stdio: ["ignore", "pipe", "pipe"],
    env: {
      ...process.env, DATABASE_URL: databaseUrl.toString(), LT_MIGRATE_DATABASE_URL: databaseUrl.toString(),
      LT_BIND_ADDR: `127.0.0.1:${apiPorts[instance]}`,
      LT_JWT_SECRET: "e2e-multi-instance-jwt-secret-0123456789abcdef0123456789",
      LT_AUDIT_HMAC_SECRET: "e2e-multi-instance-audit-attestation-secret",
      LT_EE_LICENSE: context.license.license, LT_EE_LICENSE_PUBLIC_KEY: context.license.publicKey,
      LT_PLUGIN_DISPATCH_POLL_INTERVAL_MS: "50", LT_PLUGIN_DISPATCH_REQUEST_TIMEOUT_MS: "2000",
      LT_PLUGIN_DISPATCH_BASE_DELAY_SECONDS: "1", LT_PLUGIN_DISPATCH_MAX_DELAY_SECONDS: "2",
      LT_PLUGIN_DISPATCH_MAX_ATTEMPTS: "3", RUST_LOG: "info,lt_plugins=debug,lt_api=debug",
      TZ: "Asia/Hong_Kong",
    },
  });
  child.stdout.pipe(stream);
  child.stderr.pipe(stream);
  const record = { name: `${context.name}-lt-server-${instance}`, instance, child, path, stream, exited: false };
  record.exitPromise = new Promise((resolveExit) => {
    child.once("exit", (code, signal) => {
      record.exited = true; record.exitCode = code; record.signal = signal; stream.end(); resolveExit({ code, signal });
    });
  });
  child.once("error", (error) => { record.spawnError = error; });
  context.servers[instance] = record;
  allChildren.push(record);
  log(`PROCESS_START ${context.name} instance=${instance} pid=${child.pid} port=${apiPorts[instance]} log=${path}`);
  return record;
}
async function waitHttp(context, instance) {
  const server = context.servers[instance];
  const origin = context.origins[instance];
  await waitFor(async () => {
    if (server.spawnError) fail(`${server.name} spawn failed: ${server.spawnError.message}`);
    if (server.exited) fail(`${server.name} exited before ready:\n${tail(server.path)}`);
    if (!existsSync(server.path) || !readFileSync(server.path, "utf8").includes("Open LemonTree API 已就緒")) return false;
    try {
      const response = await fetch(`${origin}/health`, { signal: AbortSignal.timeout(1000) });
      return response.status < 500;
    } catch { return false; }
  }, `${server.name} readiness`, 60000, 150);
  log(`PROCESS_READY ${context.name} instance=${instance} url=${origin}/health`);
}
async function startServers(context) {
  startChild(context, "A");
  await waitHttp(context, "A"); // A 先套 migrations，避免兩個首次啟動同時遷移。
  startChild(context, "B");
  await waitHttp(context, "B");
}
async function stopChild(record) {
  if (!record || record.exited) {
    if (record) await record.exitPromise;
    return;
  }
  const signal = (sig) => {
    try { process.kill(-record.child.pid, sig); }
    catch {
      try { record.child.kill(sig); } catch { /* already exited */ }
    }
  };
  signal("SIGTERM");
  const graceful = await Promise.race([record.exitPromise.then(() => true), sleep(5000).then(() => false)]);
  if (!graceful && !record.exited) { signal("SIGKILL"); await record.exitPromise; }
  log(`PROCESS_STOP ${record.name} exit=${record.exitCode} signal=${record.signal ?? "none"}`);
}
async function api(context, instance, method, path, { token, body, idempotencyKey, expected, phase = "business" } = {}) {
  const headers = {};
  const effectiveToken = token === null ? null : (token ?? context.token);
  if (effectiveToken) headers.authorization = `Bearer ${effectiveToken}`;
  if (body !== undefined) headers["content-type"] = "application/json";
  if (idempotencyKey) headers["idempotency-key"] = idempotencyKey;
  let result;
  try {
    const response = await fetch(`${context.origins[instance]}${path}`, {
      method, headers, body: body === undefined ? undefined : JSON.stringify(body), signal: AbortSignal.timeout(20000),
    });
    const text = await response.text();
    let parsed = null;
    if (text) {
      try { parsed = JSON.parse(text); } catch { parsed = text; }
    }
    result = { status: response.status, body: parsed, text };
  } catch (error) {
    result = { status: 0, body: null, text: "", transport_error: error.message };
  }
  const record = {
    sequence: context.requests.length + 1, phase, instance, method, path, status: result.status,
    business_code: result.body?.code ?? null, order_id: result.body?.id ?? null,
    transport_error: result.transport_error ?? null,
  };
  context.requests.push(record);
  log(`HTTP_ASSERT ${context.name} phase=${phase} instance=${instance} ${method} ${path} status=${result.status}`);
  if (expected) assert.ok(expected.includes(result.status),
    `${context.name}/${phase} instance=${instance} ${method} ${path}: HTTP ${result.status}, expected ${expected.join("/")}; body=${result.text}; transport=${result.transport_error ?? "none"}`);
  return result;
}
function summarizeRequests(context, label) {
  const summary = { A: {}, B: {} };
  for (const request of context.requests) {
    const key = String(request.status);
    summary[request.instance][key] = (summary[request.instance][key] ?? 0) + 1;
    assert.ok(request.status > 0 && request.status < 500,
      `${label}: transport/5xx is forbidden: ${JSON.stringify(request)}`);
  }
  context.evidence.request_distribution = summary;
  log(`REQUEST_DISTRIBUTION ${context.name} ${JSON.stringify(summary)}`);
  return summary;
}
function posInput(context, quantity = "1.0000") {
  return {
    store_id: context.setup.store.id, warehouse_id: context.setup.warehouse.id, currency: "HKD", client_id: null,
    lines: [{ product_id: context.product.id, quantity, unit_price: "150.0000", discount_amount: "0.0000" }],
    discount: null, tax_rate: null, shipping_total: null,
    payment: { method: "cash", account_id: context.cashAccount.id, client_id: null },
  };
}
function productUpdateInput(context, name) {
  const product = context.product;
  return { sku: product.sku, barcode: product.barcode, name, price: product.price,
    currency: product.currency, unit: product.unit, custom_fields: product.custom_fields, is_active: product.is_active };
}
async function purchase(context, instance, quantity, unitCost, suffix) {
  return api(context, instance, "POST", "/api/v1/purchasing/purchase-orders", {
    expected: [201], idempotencyKey: `e2e-${context.name}-purchase-${suffix}-${runId}`,
    body: {
      supplier_id: context.supplier.id, warehouse_id: context.setup.warehouse.id, currency: "HKD", paid_method: "payable",
      lines: [{ product_id: context.product.id, quantity: `${quantity}.0000`, unit_cost: `${unitCost}.0000` }],
    },
  });
}
async function baseFixture(context, { limited = false } = {}) {
  const password = "E2E-Multi-Str0ng-Passw0rd!2026";
  const setup = await api(context, "A", "POST", "/api/v1/setup", { token: null, expected: [201], body: {
    company_name: `E2E Multi ${context.name}`, base_currency: "HKD", admin_name: "E2E Multi Admin",
    admin_email: `e2e-mi-${context.name.toLowerCase()}-${runId}@lemon.test`, admin_password: password,
    store_name: `E2E ${context.name} 門店`, store_code: `E2E-${context.name}-S01`,
    warehouse_name: `E2E ${context.name} 主倉`, warehouse_code: `E2E-${context.name}-WH01`,
  } });
  context.setup = setup.body.result;
  const login = await api(context, "B", "POST", "/api/v1/auth/login", { token: null, expected: [200], body: {
    email: context.setup.admin.email, password,
  } });
  context.token = login.body.token;
  assert.ok(context.token && login.body.refresh_token);
  await api(context, "A", "GET", "/api/v1/auth/me", { expected: [200] });
  context.supplier = (await api(context, "B", "POST", "/api/v1/purchasing/suppliers", { expected: [201], body: {
    code: `E2E-${context.name}-SUP-${runId}`, name: "E2E 多實例供應商", contact_name: "E2E", phone: "12345678", payment_terms: "NET30",
  } })).body;
  context.product = (await api(context, "A", "POST", "/api/v1/catalog/products", { expected: [201], body: {
    sku: `E2E-MI-${context.name}-${runId}`, barcode: `489${String(Date.now()).slice(-8)}${context.name.charCodeAt(1)}`,
    name: `E2E ${context.name} 多實例商品`, price: "150.0000", currency: "HKD", unit: "件", custom_fields: {},
  } })).body;
  const accounts = await api(context, "B", "GET", "/api/v1/accounting/accounts?page=1&per_page=100", { expected: [200] });
  context.cashAccount = accounts.body.items.find((account) => account.code === "1001");
  assert.ok(context.cashAccount, "missing cash account 1001");
  if (limited) {
    await purchase(context, "A", 3, 10, "limited");
    context.initial = { stock: 3, value: 30 };
    return;
  }
  await purchase(context, "A", 10, 100, "1");
  await purchase(context, "B", 10, 30, "2");
  await purchase(context, "A", 1, 1, "3");
  const sale = await api(context, "A", "POST", "/api/v1/pos/checkout", { expected: [201],
    idempotencyKey: `e2e-${context.name}-baseline-${runId}`, body: posInput(context, "2.0000") });
  assertDecimal(sale.body.lines[0].cogs_total, 200, `${context.name} baseline FIFO COGS`);
  context.baselineOrder = sale.body;
  context.baselineReturn = (await api(context, "B", "POST", `/api/v1/pos/orders/${sale.body.id}/returns`, { expected: [201],
    idempotencyKey: `e2e-${context.name}-baseline-return-${runId}`,
    body: { lines: [{ original_line_id: sale.body.lines[0].id, quantity: "1.0000" }] } })).body;
  assertDecimal(context.baselineReturn.cogs_amount, 100, `${context.name} baseline return COGS`);
  await api(context, "B", "GET", `/api/v1/pos/orders/${sale.body.id}`, { expected: [200] });
  context.initial = { stock: 20, value: 1201 };
  log(`FIXTURE_PASS ${context.name} purchases=10@100,10@30,1@1 sale=2 return=1 stock=20 FIFO=1201`);
}
function businessSql(context) {
  const org = context.setup.organization.id;
  return `with entry_balance as (
    select je.id,coalesce(sum(jl.amount) filter(where jl.side='debit'),0) as debit,
      coalesce(sum(jl.amount) filter(where jl.side='credit'),0) as credit
    from journal_entries je left join journal_lines jl on jl.entry_id=je.id
    where je.organization_id='${org}' group by je.id
  ) select json_build_object(
    'stock_quantity',(select quantity::text from warehouse_stock_balances where warehouse_id='${context.setup.warehouse.id}' and product_id='${context.product.id}'),
    'fifo_remaining_value',(select coalesce(sum(remaining_value),0)::text from fifo_cost_layers where organization_id='${org}'),
    'fifo_remaining_qty',(select coalesce(sum(remaining_qty),0)::text from fifo_cost_layers where organization_id='${org}' and layer_type='normal'),
    'fifo_layers',(select coalesce(json_agg(json_build_object('original_qty',original_qty::text,'remaining_qty',remaining_qty::text,'unit_cost',unit_cost::text,'remaining_value',remaining_value::text) order by received_at,sequence,id),'[]') from fifo_cost_layers where organization_id='${org}'),
    'fifo_shape_violations',(select count(*) from fifo_cost_layers where organization_id='${org}' and ((layer_type='normal' and (remaining_qty<0 or remaining_qty>original_qty)) or layer_type not in('normal','deficit'))),
    'deficit_layers',(select count(*) from fifo_cost_layers where organization_id='${org}' and layer_type='deficit'),
    'stock_ledger_total_cost',(select coalesce(sum(case when quantity<0 then -total_cost else total_cost end),0)::text from stock_ledger where organization_id='${org}'),
    'stock_ledger',(select coalesce(json_agg(json_build_object('movement_type',movement_type,'quantity',quantity::text,'total_cost',total_cost::text,'reference_id',reference_id) order by sequence),'[]') from stock_ledger where organization_id='${org}'),
    'purchase_ledger_count',(select count(*) from stock_ledger where organization_id='${org}' and movement_type='purchase_receipt'),
    'sale_ledger_count',(select count(*) from stock_ledger where organization_id='${org}' and movement_type='pos_sale'),
    'return_ledger_count',(select count(*) from stock_ledger where organization_id='${org}' and movement_type='pos_return'),
    'account_1201_balance',(select coalesce(sum(case when jl.side='debit' then jl.amount else -jl.amount end),0)::text from journal_lines jl join accounts a on a.id=jl.account_id where a.organization_id='${org}' and a.code='1201'),
    'orders',(select coalesce(json_agg(json_build_object('id',o.id,'status',o.status,'total',o.total::text,'cogs_total',(select coalesce(sum(l.cogs_total),0)::text from sales_order_lines l where l.order_id=o.id),
      'journal_count',(select count(*) from journal_entries je where je.source_type='pos_sale' and je.source_id=o.id::text),
      'sale_ledger_count',(select count(*) from stock_ledger sl where sl.reference_type='pos_sale' and sl.reference_id=o.id),
      'outbox_count',(select count(*) from outbox_events oe where oe.event_type='order.completed' and oe.payload->>'order_id'=o.id::text)) order by o.id),'[]') from sales_orders o where o.organization_id='${org}'),
    'pos_journals',(select coalesce(json_agg(json_build_object('source_type',je.source_type,'source_id',je.source_id,'debit',eb.debit::text,'credit',eb.credit::text,
      'lines',(select coalesce(json_agg(json_build_object('code',a.code,'side',jl.side,'amount',jl.amount::text) order by a.code,jl.line_no),'[]') from journal_lines jl join accounts a on a.id=jl.account_id where jl.entry_id=je.id)) order by je.id),'[]')
      from journal_entries je join entry_balance eb on eb.id=je.id where je.source_type in('pos_sale','pos_return')),
    'journal_debit',(select coalesce(sum(debit),0)::text from entry_balance),
    'journal_credit',(select coalesce(sum(credit),0)::text from entry_balance),
    'unbalanced_entries',(select count(*) from entry_balance where debit<>credit),
    'journal_entries_without_lines',(select count(*) from journal_entries je where je.organization_id='${org}' and not exists(select 1 from journal_lines jl where jl.entry_id=je.id)),
    'pos_sale_ledger_without_order',(select count(*) from stock_ledger sl where sl.organization_id='${org}' and sl.movement_type='pos_sale' and not exists(select 1 from sales_orders o where o.id=sl.reference_id and sl.reference_type='pos_sale')),
    'fifo_layer_without_ledger',(select count(*) from fifo_cost_layers f where f.organization_id='${org}' and not exists(select 1 from stock_ledger sl where sl.id=f.source_ledger_id))
  );`;
}
function assertPosJournals(context, state, label) {
  const ordersById = new Map(state.orders.map((order) => [order.id, order]));
  for (const journal of state.pos_journals.filter((entry) => entry.source_type === "pos_sale")) {
    const order = ordersById.get(journal.source_id);
    assert.ok(order, `${label}: sale journal source must exist`);
    assertDecimal(journal.debit, journal.credit, `${label}: sale journal balanced`);
    assert.deepEqual(journal.lines.map((line) => `${line.code}:${line.side}`).sort(),
      ["1001:debit", "1201:credit", "4001:credit", "5101:debit"].sort(), `${label}: exact sale accounts`);
    for (const [code, side, amount] of [["1001", "debit", order.total], ["4001", "credit", order.total],
      ["5101", "debit", order.cogs_total], ["1201", "credit", order.cogs_total]]) {
      const line = journal.lines.find((candidate) => candidate.code === code && candidate.side === side);
      assertDecimal(line?.amount, amount, `${label}: sale journal ${code} ${side}`);
    }
  }
}
async function assertBusiness(context, label, expected) {
  const sql = businessSql(context);
  const state = dbJson(context, sql);
  context.evidence.business ??= {};
  context.evidence.business[label] = { sql, value: state };
  log(`DB_ASSERT ${context.name} ${label} ${JSON.stringify(state)}`);
  assertDecimal(state.stock_quantity, expected.stock, `${label} stock`);
  assertDecimal(state.fifo_remaining_qty, expected.stock, `${label} FIFO remaining quantity`);
  for (const field of ["fifo_remaining_value", "stock_ledger_total_cost", "account_1201_balance"]) {
    assertDecimal(state[field], expected.value, `${label} ${field}; FIFO must equal journal-backed account 1201`);
  }
  assertDecimal(state.journal_debit, state.journal_credit, `${label} global debit=credit`);
  assert.equal(state.orders.length, expected.orders, `${label} exact completed order count`);
  for (const order of state.orders) {
    assert.ok(["completed", "partially_refunded", "refunded"].includes(order.status),
      `${label} order ${order.id} must be a completed sale (partial refund retains the same single sale journal/ledger)`);
    for (const field of ["journal_count", "sale_ledger_count", "outbox_count"]) {
      assert.equal(Number(order[field]), 1, `${label} order ${order.id}: exactly one ${field}`);
    }
  }
  assert.equal(Number(state.purchase_ledger_count), expected.purchaseLedgers, `${label} purchase ledger rows`);
  assert.equal(Number(state.sale_ledger_count), expected.saleLedgers, `${label} sale ledger rows`);
  assert.equal(Number(state.return_ledger_count), expected.returnLedgers, `${label} return ledger rows`);
  for (const field of ["fifo_shape_violations", "deficit_layers", "unbalanced_entries", "journal_entries_without_lines",
    "pos_sale_ledger_without_order", "fifo_layer_without_ledger"]) assert.equal(Number(state[field]), 0, `${label} ${field}`);
  assertPosJournals(context, state, label);
  return state;
}
async function startMock(context, { delayMs = 0, holdFirst = false } = {}) {
  context.webhookRecords = [];
  context.heldResponses = [];
  context.mockServer = createServer((request, response) => {
    const chunks = [];
    request.on("data", (chunk) => chunks.push(chunk));
    request.on("end", () => {
      const raw = Buffer.concat(chunks).toString("utf8");
      let payload;
      try { payload = JSON.parse(raw); } catch { payload = null; }
      const timestamp = String(request.headers["x-lt-timestamp"] ?? "");
      const signature = String(request.headers["x-lt-signature"] ?? "");
      const expected = `sha256=${createHmac("sha256", context.hmacSecret ?? "").update(`${timestamp}.${raw}`).digest("hex")}`;
      const signatureVerified = Boolean(context.hmacSecret && signature.length === expected.length &&
        timingSafeEqual(Buffer.from(signature), Buffer.from(expected)));
      const record = {
        sequence: context.webhookRecords.length + 1, event_id: payload?.id, event_type: payload?.type,
        order_id: payload?.payload?.order_id, product_id: payload?.payload?.id,
        signature_verified: signatureVerified,
        timestamp_verified: Number.isFinite(Number(timestamp)) && Math.abs(Date.now() / 1000 - Number(timestamp)) <= 300,
        signature_format: /^sha256=[0-9a-f]{64}$/.test(signature) ? "sha256:64hex" : "invalid",
        response_status: null, interrupted: false,
      };
      context.webhookRecords.push(record);
      response.once("close", () => {
        if (!response.writableEnded) { record.interrupted = true; log(`WEBHOOK_INTERRUPTED ${context.name} sequence=${record.sequence} event_id=${record.event_id}`); }
      });
      log(`WEBHOOK_RECEIVED ${context.name} ${JSON.stringify(record)}`);
      if (holdFirst && record.sequence === 1) { context.heldResponses.push(response); return; }
      const finish = () => {
        if (response.destroyed) return;
        record.response_status = 200;
        response.writeHead(200, { "content-type": "application/json" });
        response.end(JSON.stringify({ ok: true }));
        log(`WEBHOOK_RESPONSE ${context.name} sequence=${record.sequence} event_id=${record.event_id} status=200`);
      };
      if (delayMs) setTimeout(finish, delayMs); else finish();
    });
  });
  await new Promise((resolveListen, rejectListen) => {
    context.mockServer.once("error", rejectListen);
    context.mockServer.listen(webhookPort, "127.0.0.1", resolveListen);
  });
  log(`MOCK_WEBHOOK_READY ${context.name} port=${webhookPort} delay_ms=${delayMs} hold_first=${holdFirst}`);
}
async function registerPlugin(context, events) {
  const registration = await api(context, "A", "POST", "/api/v1/plugins", { expected: [201], body: {
    name: `E2E ${context.name} receiver`, endpoint_url: `http://127.0.0.1:${webhookPort}/events`, subscribed_events: events,
  } });
  context.plugin = registration.body.plugin;
  context.hmacSecret = registration.body.hmac_secret;
  assert.ok(context.hmacSecret && registration.body.api_key, "plugin one-time credentials missing");
}
function deliverySnapshot(context) {
  return dbJson(context, `select coalesce(json_agg(json_build_object(
    'delivery_id',d.id,'event_id',d.event_id,'status',d.status,'attempt_count',d.attempt_count,
    'next_attempt_at',d.next_attempt_at,'last_status_code',d.last_status_code,
    'outbox_rows',(select count(*) from outbox_events oe where oe.event_id=d.event_id),
    'attempts',(select coalesce(json_agg(json_build_object('attempt_no',a.attempt_no,'status_code',a.status_code,'completed',a.completed_at is not null) order by a.attempted_at,a.id),'[]') from webhook_delivery_attempts a where a.delivery_id=d.id)
    ) order by d.event_id),'[]') from webhook_deliveries d where d.plugin_id='${context.plugin.id}';`);
}
function successful(records, eventId) {
  return records.filter((record) => record.event_id === eventId && record.response_status >= 200 && record.response_status < 300);
}
function assertDeliveries(context, eventIds, label, { allowInterrupted = false } = {}) {
  assert.equal(new Set(eventIds).size, eventIds.length, `${label}: expected event IDs must be unique`);
  const rows = deliverySnapshot(context);
  const perEvent = [];
  for (const eventId of eventIds) {
    const deliveryRows = rows.filter((row) => row.event_id === eventId);
    const wires = context.webhookRecords.filter((record) => record.event_id === eventId);
    const httpSuccess = successful(context.webhookRecords, eventId).length;
    assert.equal(deliveryRows.length, 1, `${label}: event ${eventId} must have exactly one delivery row`);
    const row = deliveryRows[0];
    assert.equal(row.status, "delivered", `${label}: event ${eventId} final delivery=1`);
    assert.equal(Number(row.outbox_rows), 1, `${label}: event ${eventId} exactly one outbox row`);
    const dbSuccess = row.attempts.filter((attempt) => attempt.status_code >= 200 && attempt.status_code < 300).length;
    assert.equal(httpSuccess, 1, `${label}: duplicate or missing successful HTTP delivery for event ${eventId}; success=${httpSuccess}`);
    assert.equal(dbSuccess, 1, `${label}: event ${eventId} exactly one successful DB attempt`);
    if (!allowInterrupted) assert.equal(row.attempts.length, 1, `${label}: event ${eventId} exactly one claim/attempt`);
    for (const wire of wires) {
      assert.equal(wire.signature_verified, true, `${label}: receiver HMAC verification`);
      assert.equal(wire.timestamp_verified, true, `${label}: receiver timestamp verification`);
      assert.equal(wire.signature_format, "sha256:64hex");
    }
    perEvent.push({ event_id: eventId, delivery_rows: deliveryRows.length, final_status: row.status,
      http_success: httpSuccess, db_success: dbSuccess, attempts: row.attempts, http_records: wires });
    log(`${label}_EVENT_ASSERT event_id=${eventId} delivery_rows=1 final_delivery=1 http_success=1 db_success=1 attempts=${row.attempts.length}`);
  }
  context.evidence.deliveries = { rows, per_event: perEvent };
  return perEvent;
}
async function runM1(context) {
  // Given 兩實例同一 DB；When 業務請求交替去 A/B；Then FIFO、逐單分錄及 sale ledger 都恰好一份。
  await baseFixture(context);
  const state = await assertBusiness(context, "M1", { stock: 20, value: 1201, orders: 1,
    purchaseLedgers: 3, saleLedgers: 1, returnLedgers: 1 });
  assert.deepEqual(state.fifo_layers.map((layer) => [layer.remaining_qty, layer.unit_cost, layer.remaining_value]),
    [["9.0000", "100.0000", "900.0000"], ["10.0000", "30.0000", "300.0000"], ["1.0000", "1.0000", "1.0000"]],
    "M1 exact remaining FIFO layers");
  assert.deepEqual(state.stock_ledger.map((line) => [line.movement_type, line.quantity, line.total_cost]), [
    ["purchase_receipt", "10.0000", "1000.0000"], ["purchase_receipt", "10.0000", "300.0000"],
    ["purchase_receipt", "1.0000", "1.0000"], ["pos_sale", "-2.0000", "200.0000"], ["pos_return", "1.0000", "100.0000"],
  ], "M1 exact directional stock ledger");
  const returnJournal = state.pos_journals.find((journal) => journal.source_type === "pos_return");
  assert.equal(returnJournal.source_id, context.baselineReturn.id);
  assert.deepEqual(returnJournal.lines.map((line) => [line.code, line.side, line.amount]).sort(), [
    ["1001", "credit", "150.0000"], ["1201", "debit", "100.0000"],
    ["4002", "debit", "150.0000"], ["5101", "credit", "100.0000"],
  ].sort(), "M1 exact return journal");
  const distribution = summarizeRequests(context, "M1");
  assert.deepEqual(distribution, { A: { "200": 1, "201": 5 }, B: { "200": 3, "201": 3 } }, "M1 half A/half B request distribution");
  log("M1_PASS instances=2 same_db=true A_requests=6 B_requests=6 5xx=0 stock=20 FIFO=1201 account_1201=1201 orders=1 journals_per_order=1 sale_ledger_per_order=1");
}
async function runM2(context) {
  // Given 兩個 dispatcher 及延遲 75ms 的 mock；When 經 A/B 各五單並發；Then 每 event 成功 HTTP/DB attempt 都只有一。
  await baseFixture(context);
  await startMock(context, { delayMs: 75 });
  await registerPlugin(context, ["order.completed"]);
  const count = 10;
  const responses = await Promise.all(Array.from({ length: count }, (_, index) =>
    api(context, index % 2 === 0 ? "A" : "B", "POST", "/api/v1/pos/checkout", {
      expected: [201], phase: "M2_events", idempotencyKey: `e2e-M2-${runId}-${index}`, body: posInput(context),
    })));
  const orderIds = responses.map((response) => response.body.id);
  await waitFor(() => orderIds.every((orderId) => context.webhookRecords.some((record) => record.order_id === orderId)),
    "M2 ten order.completed events", 25000);
  const eventIds = orderIds.map((orderId) => context.webhookRecords.find((record) => record.order_id === orderId).event_id);
  await waitFor(() => eventIds.every((eventId) => successful(context.webhookRecords, eventId).length >= 1) &&
    deliverySnapshot(context).filter((row) => row.status === "delivered").length === count,
    "M2 all ten deliveries delivered", 25000);
  await sleep(400); // quiesce 後再數，避免將遲來的重複派送漏掉。
  assertDeliveries(context, eventIds, "M2");
  assert.equal(context.webhookRecords.length, count, "M2 exactly ten HTTP requests, no duplicate claim");
  await assertBusiness(context, "M2", { stock: 10, value: 271, orders: 11,
    purchaseLedgers: 3, saleLedgers: 11, returnLedgers: 1 });
  const distribution = summarizeRequests(context, "M2");
  const eventRequests = context.requests.filter((request) => request.phase === "M2_events");
  assert.equal(eventRequests.filter((request) => request.instance === "A" && request.status === 201).length, 5);
  assert.equal(eventRequests.filter((request) => request.instance === "B" && request.status === 201).length, 5);
  for (const server of Object.values(context.servers)) {
    assert.ok(!/webhook dispatcher database failure|claimed webhook attempt is missing/i.test(readFileSync(server.path, "utf8")),
      `M2 normal server log must not contain claim completion failures: ${server.path}`);
  }
  log(`M2_PASS events=10 A_event_requests=5 B_event_requests=5 unique_events=10 delivery_rows=10 successful_http=10 successful_db_attempts=10 duplicates=0 distribution=${JSON.stringify(distribution)}`);
}
async function runM3(context) {
  // Given B 暫停使 A 必然取得 held claim；When SIGKILL A 再恢復 B；Then open claim 重派一次成功，新事件照派。
  await baseFixture(context);
  await startMock(context, { holdFirst: true });
  await registerPlugin(context, ["product.updated", "order.completed"]);
  const serverA = context.servers.A;
  const serverB = context.servers.B;
  process.kill(serverB.child.pid, "SIGSTOP");
  context.pausedB = true;
  log(`PROCESS_PAUSE ${context.name} instance=B pid=${serverB.child.pid} signal=SIGSTOP purpose=deterministic_A_claim`);
  await api(context, "A", "PUT", `/api/v1/catalog/products/${context.product.id}`, { expected: [200],
    body: productUpdateInput(context, "M3 A claimed then crashed") });
  await waitFor(() => context.webhookRecords[0], "M3 A held webhook request", 20000);
  const crashedEventId = context.webhookRecords[0].event_id;
  const beforeCrash = await waitFor(async () => {
    const row = deliverySnapshot(context).find((candidate) => candidate.event_id === crashedEventId);
    return row?.attempts.length === 1 && row.attempts[0].completed === false ? row : null;
  }, "M3 persisted open claim before crash");
  assert.equal(beforeCrash.status, "pending");
  assert.equal(Number(beforeCrash.attempt_count), 0);
  assert.ok(Date.parse(beforeCrash.next_attempt_at) > Date.now() + 60000, "M3 claim lease must initially be in the future");
  context.evidence.before_crash = beforeCrash;
  process.kill(serverA.child.pid, "SIGKILL");
  await serverA.exitPromise;
  assert.equal(serverA.signal, "SIGKILL");
  context.evidence.crash = { instance: "A", pid: serverA.child.pid, signal: "SIGKILL", event_id: crashedEventId };
  log(`CRASH_ASSERT ${context.name} instance=A pid=${serverA.child.pid} signal=SIGKILL open_claim=true`);
  await waitFor(() => context.webhookRecords[0].interrupted, "M3 held socket interrupted by A crash", 5000);
  process.kill(serverB.child.pid, "SIGCONT");
  context.pausedB = false;
  log(`PROCESS_RESUME ${context.name} instance=B pid=${serverB.child.pid} signal=SIGCONT`);
  psql(context.dbName, `select plugin_schedule_retry('${beforeCrash.delivery_id}',now());`);
  const newOrder = await api(context, "B", "POST", "/api/v1/pos/checkout", { expected: [201], phase: "M3_after_kill",
    idempotencyKey: `e2e-M3-after-kill-${runId}`, body: posInput(context) });
  await api(context, "B", "GET", "/health", { token: null, expected: [200], phase: "M3_after_kill" });
  await waitFor(() => successful(context.webhookRecords, crashedEventId).length === 1,
    "M3 B completes A's interrupted event", 25000);
  await waitFor(() => context.webhookRecords.some((record) => record.order_id === newOrder.body.id && record.response_status === 200),
    "M3 post-crash new order delivered", 25000);
  const newEventId = context.webhookRecords.find((record) => record.order_id === newOrder.body.id).event_id;
  await waitFor(() => deliverySnapshot(context).filter((row) => row.status === "delivered").length === 2,
    "M3 both events terminal delivered", 25000);
  await sleep(400);
  const perEvent = assertDeliveries(context, [crashedEventId, newEventId], "M3", { allowInterrupted: true });
  assert.equal(perEvent[0].attempts.length, 2);
  assert.deepEqual(perEvent[0].attempts.map((attempt) => [attempt.status_code, attempt.completed]), [[null, false], [200, true]]);
  assert.equal(perEvent[0].http_records[0].interrupted, true);
  assert.equal(perEvent[1].attempts.length, 1);
  await assertBusiness(context, "M3", { stock: 19, value: 1101, orders: 2,
    purchaseLedgers: 3, saleLedgers: 2, returnLedgers: 1 });
  summarizeRequests(context, "M3");
  assert.equal(serverB.exited, false, "M3 instance B must remain alive");
  log(`M3_PASS killed=A survivor=B interrupted_event=${crashedEventId} final_delivery=1 successful_http=1 post_kill_event=${newEventId} post_kill_delivery=1 duplicates=0 stuck=0`);
}
async function runM4(context) {
  // Given 同一商品只有三件；When 六個唯一 key 經 A/B 同時結帳；Then 三成功三 409，零超賣且 FIFO=1201。
  await baseFixture(context, { limited: true });
  const responses = await Promise.all(Array.from({ length: 6 }, (_, index) =>
    api(context, index % 2 === 0 ? "A" : "B", "POST", "/api/v1/pos/checkout", {
      phase: "M4_concurrent", idempotencyKey: `e2e-M4-${runId}-${index}`, body: posInput(context),
    })));
  const succeeded = responses.filter((response) => response.status === 201);
  const rejected = responses.filter((response) => response.status === 409);
  assert.equal(succeeded.length, 3, "M4 exactly three checkouts succeed");
  assert.equal(rejected.length, 3, "M4 exactly three insufficient-stock conflicts");
  for (const response of rejected) assert.equal(response.body?.code, "INV_INSUFFICIENT_STOCK");
  const state = await assertBusiness(context, "M4", { stock: 0, value: 0, orders: 3,
    purchaseLedgers: 1, saleLedgers: 3, returnLedgers: 0 });
  assertDecimal(state.stock_ledger.reduce((sum, line) => sum + Number(line.quantity), 0), 0, "M4 ledger net quantity");
  const distribution = summarizeRequests(context, "M4");
  const concurrent = context.requests.filter((request) => request.phase === "M4_concurrent");
  assert.equal(concurrent.filter((request) => request.instance === "A").length, 3);
  assert.equal(concurrent.filter((request) => request.instance === "B").length, 3);
  context.evidence.concurrent_responses = concurrent;
  log(`M4_RESPONSES ${JSON.stringify(concurrent)}`);
  log(`M4_PASS A_requests=3 B_requests=3 success=3 insufficient_409=3 5xx=0 oversell=0 stock=0 FIFO=0 account_1201=0 distribution=${JSON.stringify(distribution)}`);
}
async function createContext(name) {
  const dbName = `lemon_e2e_${runId.replaceAll("-", "_")}_${name.toLowerCase()}`;
  assert.equal(psql("postgres", `select count(*) from pg_database where datname='${dbName}';`), "0");
  psql("postgres", `create database "${dbName}";`);
  createdDatabases.add(dbName);
  const context = {
    name, dbName, servers: {}, origins: Object.fromEntries(Object.entries(apiPorts).map(([key, port]) => [key, `http://127.0.0.1:${port}`])),
    requests: [], serverBinary: join(root, "target", "debug", "lt-server"), license: issueLicense(name), pausedB: false,
  };
  context.evidence = { db_name: dbName, requests: context.requests };
  evidence.scenarios[name] = context.evidence;
  log(`DB_CREATE ${name} name=${dbName} live_db_used=false instances=A,B`);
  return context;
}
async function cleanupContext(context) {
  const problems = [];
  if (context.pausedB && context.servers.B && !context.servers.B.exited) {
    try { process.kill(context.servers.B.child.pid, "SIGCONT"); context.pausedB = false; }
    catch (error) { if (error.code !== "ESRCH") problems.push(`resume B: ${error.message}`); }
  }
  for (const response of context.heldResponses ?? []) {
    try { response.destroy(); } catch { /* already closed */ }
  }
  if (context.mockServer) {
    try {
      context.mockServer.closeAllConnections?.();
      await new Promise((resolveClose) => context.mockServer.close(() => resolveClose()));
      log(`MOCK_WEBHOOK_STOP ${context.name} ok`);
    } catch (error) { problems.push(`mock: ${error.message}`); }
  }
  for (const server of Object.values(context.servers).reverse()) {
    try { await stopChild(server); } catch (error) { problems.push(`${server.name}: ${error.message}`); }
  }
  if (createdDatabases.has(context.dbName)) {
    try {
      psql("postgres", `drop database if exists "${context.dbName}" with (force);`);
      assert.equal(psql("postgres", `select count(*) from pg_database where datname='${context.dbName}';`), "0");
      createdDatabases.delete(context.dbName);
      log(`DB_DROP ${context.name} name=${context.dbName} verified=true`);
    } catch (error) { problems.push(`drop DB: ${error.message}`); }
  }
  try {
    const residual = findResidualProcesses(Object.values(context.servers).map(({ name, child }) => ({ name, pid: child.pid, pgid: child.pid })));
    context.evidence.cleanup = { residual_processes: residual.length };
    if (residual.length) problems.push(`residual: ${residual.map(({ pid, command }) => `${pid}:${command}`).join(" | ")}`);
  } catch (error) { problems.push(`process inspection: ${error.message}`); }
  if (context.hmacSecret) {
    for (const file of [logFile, ...Object.values(context.servers).map((server) => server.path)]) {
      if (existsSync(file)) assert.ok(!readFileSync(file, "utf8").includes(context.hmacSecret), `HMAC secret leaked into ${file}`);
    }
    assert.ok(!JSON.stringify(context.evidence).includes(context.hmacSecret), "HMAC secret leaked into evidence");
  }
  if (problems.length) fail(`${context.name} cleanup failed: ${problems.join("; ")}`);
}
async function withScenario(name, body) {
  const context = await createContext(name);
  try {
    await startServers(context);
    await body(context);
  } catch (error) {
    context.evidence.error = redact(error.stack ?? error.message);
    for (const server of Object.values(context.servers)) if (!server.exited) log(`PROCESS_DIAGNOSTIC ${server.name}\n${tail(server.path)}`);
    throw error;
  } finally {
    await cleanupContext(context);
  }
}
async function preflight() {
  if (!adminRaw) fail("TEST_DATABASE_URL is missing; multi-instance E2E refuses to guess a database");
  const admin = new URL(adminRaw);
  assert.ok(["postgres:", "postgresql:"].includes(admin.protocol), "TEST_DATABASE_URL must be PostgreSQL");
  if (admin.pathname.replace(/^\//, "") !== "lemon") fail("TEST_DATABASE_URL must name lemon only as the credential template");
  if (only && !["M1", "M2", "M3", "M4"].includes(only)) fail(`unknown --only=${only}; expected M1/M2/M3/M4`);
  evidence.ee_binary_guard = assertEeServerBinary(join(root, "target", "debug", "lt-server"));
  const docker = spawnSync("docker", ["inspect", "-f", "{{.State.Running}}", container], { encoding: "utf8" });
  if (docker.status !== 0 || docker.stdout.trim() !== "true") fail(`PostgreSQL container ${container} is not running`);
  const ports = await waitFor(async () => {
    const value = await scanPorts([...Object.values(apiPorts), webhookPort]);
    return value.every(({ status }) => status === "free") ? value : null;
  }, "multi-instance E2E ports become free", 10000, 100);
  evidence.ports = ports;
  log(`PREFLIGHT_PASS ee_binary_guard=true postgres_container=${container} api_A=${apiPorts.A} api_B=${apiPorts.B} webhook=${webhookPort} chrome_launched=false`);
}
async function globalCleanup() {
  const ports = await waitFor(async () => {
    const value = await scanPorts([...Object.values(apiPorts), webhookPort]);
    return value.every(({ status }) => status === "free") ? value : null;
  }, "final multi-instance port cleanup", 10000, 100);
  const databases = psql("postgres", "select count(*) from pg_database where datname like 'lemon_e2e_%';");
  const roles = psql("postgres", "select count(*) from pg_roles where rolname like 'lt_e2e_%' or rolname like 'e2e_%';");
  const idleObserved = psql("postgres", "select count(*) from pg_stat_activity where datname like 'lemon_e2e_%' and state='idle in transaction';");
  const ownPrefix = `lemon_e2e_${runId.replaceAll("-", "_")}_%`;
  const idle = psql("postgres", `select count(*) from pg_stat_activity where datname like '${ownPrefix}' and state='idle in transaction';`);
  const residual = findResidualProcesses(allChildren.map(({ name, child }) => ({ name, pid: child.pid, pgid: child.pid })));
  const orphans = findOrphanedChromes({ profileRoot: chromeProfileRoot, startedAt });
  evidence.cleanup = {
    residual_processes: residual.length, occupied_ports: ports.filter(({ status }) => status === "occupied").length,
    unknown_ports: ports.filter(({ status }) => status === "unknown").length,
    own_databases_remaining: createdDatabases.size, idle_in_transaction: Number(idle), orphan_chrome: orphans.length,
    lemon_e2e_databases_observed: Number(databases), e2e_roles_observed: Number(roles),
    idle_in_transaction_observed: Number(idleObserved),
  };
  assert.equal(createdDatabases.size, 0, "all scenario databases must be dropped");
  // 其他 Orca worktree 可共用同一 container；只強制本 run 資源為零，全球數字留作外部最終對帳，避免跨 run 假紅。
  for (const key of ["residual_processes", "occupied_ports", "unknown_ports", "own_databases_remaining",
    "idle_in_transaction", "orphan_chrome"]) assert.equal(Number(evidence.cleanup[key]), 0, `global cleanup ${key} must be zero`);
  log(`CLEANUP_ASSERT ${JSON.stringify(evidence.cleanup)}`);
}
async function main() {
  await preflight();
  const scenarios = { M1: runM1, M2: runM2, M3: runM3, M4: runM4 };
  for (const [name, body] of Object.entries(scenarios)) {
    if (only && only !== name) continue;
    await withScenario(name, body);
  }
}

let primaryError = null;
try {
  await main();
} catch (error) {
  primaryError = error;
  process.exitCode = 1;
  log(`E2E_MULTI_INSTANCE_FAIL ${redact(error.stack ?? error.message)}`);
} finally {
  for (const dbName of createdDatabases) {
    try { psql("postgres", `drop database if exists "${dbName}" with (force);`); createdDatabases.delete(dbName); }
    catch (cleanupError) { process.exitCode = 1; log(`E2E_MULTI_INSTANCE_CLEANUP_FAIL ${redact(cleanupError.message)}`); }
  }
  try { await globalCleanup(); }
  catch (error) {
    process.exitCode = 1;
    log(`E2E_MULTI_INSTANCE_CLEANUP_FAIL ${redact(error.stack ?? error.message)}`);
    if (!primaryError) primaryError = error;
  }
}
evidence.duration_ms = Date.now() - startedAt;
const evidenceFile = join(artifactDir, `evidence-${runId}.json`);
writeFileSync(evidenceFile, JSON.stringify(evidence, null, 2));
if (!process.exitCode) log(`E2E_MULTI_INSTANCE_PASS duration_ms=${evidence.duration_ms} evidence=${evidenceFile}`);
else log(`E2E_MULTI_INSTANCE_EXIT code=${process.exitCode} duration_ms=${evidence.duration_ms} evidence=${evidenceFile}`);
