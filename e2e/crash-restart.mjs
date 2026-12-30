#!/usr/bin/env node
// R1-R4：真 lt-server SIGKILL、同一 PostgreSQL DB 重啟、真 HTTP 與 mock webhook。
// 獨立 runner 刻意不改 run.mjs，原 8 階段及 S1-S7/W1-W4 保持逐位元組不變。
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { createHmac, generateKeyPairSync, randomUUID, sign, timingSafeEqual } from "node:crypto";
import { appendFileSync, createWriteStream, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createServer, request as httpRequest } from "node:http";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { assertEeServerBinary, findOrphanedChromes, findResidualProcesses, scanPorts } from "./hardening.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "..");
const adminRaw = process.env.TEST_DATABASE_URL;
const container = process.env.E2E_DOCKER_POSTGRES ?? "open-lemontree-postgres-1";
const apiPort = Number(process.env.E2E_API_PORT ?? 18330);
const webhookPort = Number(process.env.E2E_WEBHOOK_PORT ?? 18332);
const apiOrigin = `http://127.0.0.1:${apiPort}`;
const artifactDir = resolve(process.env.E2E_ARTIFACT_DIR ?? "/tmp/open-lemontree-e2e-crash");
const startedAt = Date.now();
const runId = `${process.pid}-${randomUUID().replaceAll("-", "").slice(0, 12)}`;
const logFile = resolve(process.env.E2E_LOG_FILE ?? join(artifactDir, `runner-${runId}.log`));
const chromeProfileRoot = join(artifactDir, "chrome-profiles", runId);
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
function fail(message) { throw new Error(`E2E_FATAL: ${message}`); }
function redact(value) { return String(value).replaceAll(adminRaw ?? "\u0000", "<database-url>"); }
function sleep(ms) { return new Promise((resolveWait) => setTimeout(resolveWait, ms)); }
function assertDecimal(actual, expected, label) {
  assert.ok(Math.abs(Number(actual) - Number(expected)) < 0.0000001,
    `${label}: actual=${actual} expected=${expected}; inspect FIFO layers, stock ledger and journal rows`);
}
function tail(file, count = 30) {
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
function dbEvidence(context, step, sql) {
  const value = dbJson(context, sql);
  context.evidence[step] = { sql, value };
  log(`DB_ASSERT ${context.name} ${step} ${JSON.stringify(value)}`);
  return value;
}
async function waitFor(check, label, timeoutMs = 15000, intervalMs = 100) {
  const deadline = Date.now() + timeoutMs;
  let lastError;
  while (Date.now() < deadline) {
    try {
      const value = await check();
      if (value) return value;
    } catch (error) { lastError = error; }
    await sleep(intervalMs);
  }
  fail(`${label} timed out after ${timeoutMs}ms${lastError ? `: ${lastError.message}` : ""}; inspect crash point and server logs`);
}
async function api(context, method, path, { token, body, idempotencyKey, expected = [200] } = {}) {
  const headers = {};
  const effectiveToken = token ?? context.token;
  if (effectiveToken) headers.authorization = `Bearer ${effectiveToken}`;
  if (body !== undefined) headers["content-type"] = "application/json";
  if (idempotencyKey) headers["idempotency-key"] = idempotencyKey;
  const response = await fetch(`${apiOrigin}${path}`, {
    method, headers, body: body === undefined ? undefined : JSON.stringify(body),
    signal: AbortSignal.timeout(15000),
  });
  const text = await response.text();
  let parsed = null;
  if (text) {
    try { parsed = JSON.parse(text); } catch { parsed = text; }
  }
  assert.ok(expected.includes(response.status),
    `${method} ${path}: HTTP ${response.status}, expected ${expected.join("/")}; body=${text}`);
  log(`HTTP_ASSERT ${context.name} ${method} ${path} status=${response.status}`);
  return { status: response.status, body: parsed, text };
}
function crashingRequest(context, path, { body, idempotencyKey }) {
  const state = { sent: false, responseReceived: false, outcome: null };
  let markSent;
  const sent = new Promise((resolveSent) => { markSent = resolveSent; });
  const payload = JSON.stringify(body);
  const done = new Promise((resolveDone) => {
    const request = httpRequest(`${apiOrigin}${path}`, {
      method: "POST",
      headers: {
        authorization: `Bearer ${context.token}`, "content-type": "application/json",
        "content-length": Buffer.byteLength(payload), "idempotency-key": idempotencyKey,
      },
    });
    request.once("finish", () => { state.sent = true; markSent(); log(`REQUEST_SENT ${context.name} ${path} response_received=false`); });
    request.once("response", (response) => {
      state.responseReceived = true;
      const chunks = [];
      response.on("data", (chunk) => chunks.push(chunk));
      response.once("end", () => {
        state.outcome = { status: response.statusCode, text: Buffer.concat(chunks).toString("utf8") };
        resolveDone(state.outcome);
      });
    });
    request.once("error", (error) => {
      state.outcome = { error: error.message, code: error.code };
      resolveDone(state.outcome);
    });
    request.end(payload);
  });
  return { state, sent, done };
}
function issueLicense(label) {
  const { privateKey, publicKey } = generateKeyPairSync("ed25519");
  const privateDer = privateKey.export({ format: "der", type: "pkcs8" });
  const publicDer = publicKey.export({ format: "der", type: "spki" });
  const now = new Date();
  const payload = {
    version: 1, tier: "EE", features: ["offline_license", "audit_log", "ops_diagnostics", "sso", "official_plugins"],
    organization: "E2E Crash Restart Ltd.", issued_at: now.toISOString(),
    expires_at: new Date(now.getTime() + 86400000).toISOString(), license_id: `E2E-CRASH-${label}-${runId}`,
  };
  const payloadBytes = Buffer.from(JSON.stringify(payload));
  const signature = sign(null, payloadBytes, privateKey);
  const envelope = Buffer.from(JSON.stringify({ payload: payloadBytes.toString("base64"), signature: signature.toString("base64") }));
  return { license: envelope.toString("base64"), publicKey: publicDer.subarray(publicDer.length - 32).toString("base64") };
}
function startChild(context) {
  const generation = context.servers.length + 1;
  const path = join(artifactDir, `lt-server-${context.name}-${generation}-${runId}.log`);
  const stream = createWriteStream(path);
  const databaseUrl = new URL(adminRaw);
  databaseUrl.pathname = `/${context.dbName}`;
  const child = spawn(context.serverBinary, [], {
    cwd: root, detached: true, stdio: ["ignore", "pipe", "pipe"],
    env: {
      ...process.env, DATABASE_URL: databaseUrl.toString(), LT_MIGRATE_DATABASE_URL: databaseUrl.toString(),
      LT_BIND_ADDR: `127.0.0.1:${apiPort}`,
      LT_JWT_SECRET: "e2e-crash-jwt-secret-0123456789abcdef0123456789abcdef",
      LT_AUDIT_HMAC_SECRET: "e2e-crash-audit-attestation-secret",
      LT_EE_LICENSE: context.license.license, LT_EE_LICENSE_PUBLIC_KEY: context.license.publicKey,
      LT_PLUGIN_DISPATCH_POLL_INTERVAL_MS: "50", LT_PLUGIN_DISPATCH_REQUEST_TIMEOUT_MS: "2000",
      LT_PLUGIN_DISPATCH_BASE_DELAY_SECONDS: "1", LT_PLUGIN_DISPATCH_MAX_DELAY_SECONDS: "2",
      LT_PLUGIN_DISPATCH_MAX_ATTEMPTS: "3", RUST_LOG: "info,lt_plugins=debug,lt_api=debug",
    },
  });
  child.stdout.pipe(stream);
  child.stderr.pipe(stream);
  const record = { name: `${context.name}-server-${generation}`, child, path, stream, exited: false };
  record.exitPromise = new Promise((resolveExit) => {
    child.once("exit", (code, signal) => {
      record.exited = true; record.exitCode = code; record.signal = signal; stream.end(); resolveExit({ code, signal });
    });
  });
  child.once("error", (error) => { record.spawnError = error; });
  context.servers.push(record);
  allChildren.push(record);
  log(`PROCESS_START ${context.name} generation=${generation} pid=${child.pid} log=${path}`);
  return record;
}
async function startServer(context) {
  const server = startChild(context);
  await waitFor(async () => {
    if (server.spawnError) fail(`${context.name} spawn failed: ${server.spawnError.message}`);
    if (server.exited) fail(`${context.name} server exited before ready:\n${tail(server.path)}`);
    if (!existsSync(server.path) || !readFileSync(server.path, "utf8").includes("Open LemonTree API 已就緒")) return false;
    try {
      const response = await fetch(`${apiOrigin}/health`, { signal: AbortSignal.timeout(1000) });
      return response.status < 500;
    } catch { return false; }
  }, `${context.name} server readiness`, 60000, 200);
  context.currentServer = server;
  log(`PROCESS_READY ${context.name} generation=${context.servers.length} url=${apiOrigin}/health`);
}
async function crashServer(context, crashPoint) {
  const server = context.currentServer;
  assert.ok(server && !server.exited, `${context.name}: crash target must be this run's live lt-server`);
  const pid = server.child.pid;
  process.kill(pid, "SIGKILL");
  await server.exitPromise;
  assert.equal(server.signal, "SIGKILL", `${context.name}: crash must be SIGKILL, not graceful shutdown`);
  context.evidence.crashes ??= [];
  context.evidence.crashes.push({ point: crashPoint, pid, signal: server.signal, exit_code: server.exitCode });
  log(`CRASH_ASSERT ${context.name} point=${crashPoint} pid=${pid} signal=SIGKILL graceful=false`);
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
async function startMock(context) {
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
      const expected = `sha256=${createHmac("sha256", context.hmacSecret).update(`${timestamp}.${raw}`).digest("hex")}`;
      const signatureVerified = signature.length === expected.length && timingSafeEqual(Buffer.from(signature), Buffer.from(expected));
      const timestampVerified = Number.isFinite(Number(timestamp)) && Math.abs(Date.now() / 1000 - Number(timestamp)) <= 300;
      const record = {
        sequence: context.webhookRecords.length + 1, event_id: payload?.id, event_type: payload?.type,
        product_id: payload?.payload?.id, signature_verified: signatureVerified, timestamp_verified: timestampVerified,
        signature_format: /^sha256=[0-9a-f]{64}$/.test(signature) ? "sha256:64hex" : "invalid",
        response_status: null, interrupted: false,
      };
      context.webhookRecords.push(record);
      log(`WEBHOOK_RECEIVED ${context.name} ${JSON.stringify(record)}`);
      response.once("close", () => {
        if (!response.writableEnded) { record.interrupted = true; log(`WEBHOOK_INTERRUPTED ${context.name} sequence=${record.sequence}`); }
      });
      if (record.sequence === 2) {
        context.heldResponses.push(response);
        return; // 第二個真 HTTP attempt 永久 hold，直到 SIGKILL 令 socket 中斷。
      }
      const status = record.sequence === 1 ? 500 : 200;
      record.response_status = status;
      response.writeHead(status, { "content-type": "application/json" });
      response.end(JSON.stringify({ ok: status === 200 }));
    });
  });
  await new Promise((resolveListen, rejectListen) => {
    context.mockServer.once("error", rejectListen);
    context.mockServer.listen(webhookPort, "127.0.0.1", resolveListen);
  });
  log(`MOCK_WEBHOOK_READY ${context.name} port=${webhookPort} behavior=500,hold,200`);
}
function posInput(context, { key, quantity = "1.0000" }) {
  return {
    store_id: context.setup.store.id, warehouse_id: context.setup.warehouse.id, currency: "HKD", client_id: null,
    lines: [{ product_id: context.product.id, quantity, unit_price: "150.0000", discount_amount: "0.0000" }],
    discount: null, tax_rate: null, shipping_total: null,
    payment: { method: "cash", account_id: context.cashAccount.id, client_id: null },
    idempotency_key_fixture: key,
  };
}
function cleanPosInput(input) { const { idempotency_key_fixture, ...body } = input; return body; }
function productUpdateInput(context, name) {
  const product = context.product;
  return { sku: product.sku, barcode: product.barcode, name, price: product.price,
    currency: product.currency, unit: product.unit, custom_fields: product.custom_fields, is_active: product.is_active };
}
async function returnOrder(context, order, label, quantity = order.lines[0].quantity) {
  const response = await api(context, "POST", `/api/v1/pos/orders/${order.id}/returns`, {
    expected: [201], idempotencyKey: `e2e-${context.name}-${label}-return-${runId}`,
    body: { lines: [{ original_line_id: order.lines[0].id, quantity }] },
  });
  assert.equal(response.body.status, "completed");
  return response.body;
}
const invariantSql = (context) => `with entry_balance as (
  select je.id,coalesce(sum(jl.amount) filter(where jl.side='debit'),0) as debit,
    coalesce(sum(jl.amount) filter(where jl.side='credit'),0) as credit
  from journal_entries je left join journal_lines jl on jl.entry_id=je.id
  where je.organization_id='${context.setup.organization.id}' group by je.id
) select json_build_object(
  'fifo_remaining_value',(select coalesce(sum(remaining_value),0)::text from fifo_cost_layers where organization_id='${context.setup.organization.id}'),
  'stock_ledger_total_cost',(select coalesce(sum(case when quantity<0 then -total_cost else total_cost end),0)::text from stock_ledger where organization_id='${context.setup.organization.id}'),
  'receipt_sources',(select coalesce(json_agg(json_build_object('reference_type',sl.reference_type,'reference_id',sl.reference_id,
    'fifo_layers',(select count(*) from fifo_cost_layers f where f.source_ledger_id=sl.id)) order by sl.sequence),'[]')
    from stock_ledger sl where sl.organization_id='${context.setup.organization.id}' and sl.movement_type='receipt'),
  'stock_quantity',(select quantity::text from warehouse_stock_balances where warehouse_id='${context.setup.warehouse.id}' and product_id='${context.product.id}'),
  'journal_debit',(select coalesce(sum(debit),0)::text from entry_balance),
  'journal_credit',(select coalesce(sum(credit),0)::text from entry_balance),
  'unbalanced_entries',(select count(*) from entry_balance where debit<>credit),
  'journal_entries_without_lines',(select count(*) from journal_entries je where je.organization_id='${context.setup.organization.id}' and not exists(select 1 from journal_lines jl where jl.entry_id=je.id)),
  'journal_lines_without_entry',(select count(*) from journal_lines jl where not exists(select 1 from journal_entries je where je.id=jl.entry_id)),
  'pos_journal_without_source',(select count(*) from journal_entries je where je.organization_id='${context.setup.organization.id}' and ((je.source_type='pos_sale' and not exists(select 1 from sales_orders o where o.id::text=je.source_id)) or (je.source_type='pos_return' and not exists(select 1 from sales_returns r where r.id::text=je.source_id)))),
  'pos_sale_ledger_without_order',(select count(*) from stock_ledger sl where sl.organization_id='${context.setup.organization.id}' and sl.movement_type='pos_sale' and not exists(select 1 from sales_orders o where o.id=sl.reference_id and sl.reference_type='pos_sale')),
  'pos_return_ledger_without_return',(select count(*) from stock_ledger sl where sl.organization_id='${context.setup.organization.id}' and sl.movement_type='pos_return' and not exists(select 1 from sales_returns r where r.id=sl.reference_id and sl.reference_type='pos_return')),
  'receipt_source_mismatch',(select count(*) from stock_ledger sl where sl.organization_id='${context.setup.organization.id}' and sl.movement_type='receipt' and (sl.reference_type<>'inventory_receipt' or sl.reference_id is null or not exists(select 1 from fifo_cost_layers f where f.source_ledger_id=sl.id))),
  'fifo_layer_without_ledger',(select count(*) from fifo_cost_layers f where f.organization_id='${context.setup.organization.id}' and not exists(select 1 from stock_ledger sl where sl.id=f.source_ledger_id)),
  'pos_order_status_mismatch',(select count(*) from sales_orders o where o.organization_id='${context.setup.organization.id}' and ((o.status in('completed','partially_refunded','refunded') and (o.journal_entry_id is null or not exists(select 1 from stock_ledger sl where sl.reference_type='pos_sale' and sl.reference_id=o.id))) or (o.status in('pending','cancelled') and (o.journal_entry_id is not null or exists(select 1 from stock_ledger sl where sl.reference_type='pos_sale' and sl.reference_id=o.id))))),
  'pos_return_without_journal',(select count(*) from sales_returns r where r.organization_id='${context.setup.organization.id}' and r.status='completed' and (r.journal_entry_id is null or not exists(select 1 from journal_entries je where je.id=r.journal_entry_id)))
);`;
async function assertInvariants(context, label) {
  const sql = invariantSql(context);
  const value = dbEvidence(context, `invariants_${label}`, sql);
  assertDecimal(value.fifo_remaining_value, 1201, `${context.name}/${label} FIFO total value`);
  assertDecimal(value.stock_ledger_total_cost, 1201, `${context.name}/${label} stock ledger conserved value`);
  assertDecimal(value.stock_quantity, 20, `${context.name}/${label} stock quantity`);
  assertDecimal(value.journal_debit, value.journal_credit, `${context.name}/${label} global journal debit=credit`);
  for (const [key, expected] of Object.entries({
    unbalanced_entries: 0, journal_entries_without_lines: 0, journal_lines_without_entry: 0,
    pos_journal_without_source: 0, pos_sale_ledger_without_order: 0, pos_return_ledger_without_return: 0,
    receipt_source_mismatch: 0, fifo_layer_without_ledger: 0, pos_order_status_mismatch: 0,
    pos_return_without_journal: 0,
  })) assert.equal(Number(value[key]), expected, `${context.name}/${label}: ${key} must be zero; repair transaction/source atomicity`);
  log(`INVARIANT_PASS ${context.name} label=${label} FIFO=1201 ledger_value=1201 stock=20 balanced=true half_writes=0`);
  return value;
}
async function businessSnapshot(context, label) {
  const org = context.setup.organization.id;
  const value = dbEvidence(context, `snapshot_${label}`, `select json_build_object(
    'orders',(select coalesce(json_agg(row_to_json(o) order by o.id),'[]') from sales_orders o where o.organization_id='${org}'),
    'order_lines',(select coalesce(json_agg(row_to_json(l) order by l.id),'[]') from sales_order_lines l join sales_orders o on o.id=l.order_id where o.organization_id='${org}'),
    'payments',(select coalesce(json_agg(row_to_json(p) order by p.id),'[]') from sales_payments p join sales_orders o on o.id=p.order_id where o.organization_id='${org}'),
    'returns',(select coalesce(json_agg(row_to_json(r) order by r.id),'[]') from sales_returns r where r.organization_id='${org}'),
    'return_lines',(select coalesce(json_agg(row_to_json(l) order by l.id),'[]') from sales_return_lines l join sales_returns r on r.id=l.return_id where r.organization_id='${org}'),
    'stock_ledger',(select coalesce(json_agg(row_to_json(s) order by s.sequence),'[]') from stock_ledger s where s.organization_id='${org}'),
    'fifo_layers',(select coalesce(json_agg(row_to_json(f) order by f.sequence),'[]') from fifo_cost_layers f where f.organization_id='${org}'),
    'journal_entries',(select coalesce(json_agg(row_to_json(j) order by j.sequence),'[]') from journal_entries j where j.organization_id='${org}'),
    'journal_lines',(select coalesce(json_agg(row_to_json(l) order by l.entry_id,l.line_no),'[]') from journal_lines l join journal_entries j on j.id=l.entry_id where j.organization_id='${org}'));`);
  return value;
}
async function baseFixture(context) {
  const setup = await api(context, "POST", "/api/v1/setup", { token: null, expected: [201], body: {
    company_name: `E2E Crash ${context.name}`, base_currency: "HKD", admin_name: "E2E Crash Admin",
    admin_email: `e2e-crash-${context.name.toLowerCase()}-${runId}@lemon.test`, admin_password: context.adminPassword,
    store_name: `E2E ${context.name} 門店`, store_code: `E2E-${context.name}-S01`,
    warehouse_name: `E2E ${context.name} 主倉`, warehouse_code: `E2E-${context.name}-WH01`,
  } });
  context.setup = setup.body.result;
  const login = await api(context, "POST", "/api/v1/auth/login", { token: null, body: {
    email: context.setup.admin.email, password: context.adminPassword,
  } });
  context.token = login.body.token;
  assert.ok(context.token && login.body.refresh_token);
  const product = await api(context, "POST", "/api/v1/catalog/products", { expected: [201], body: {
    sku: `E2E-CRASH-${context.name}-${runId}`, barcode: `489${String(Date.now()).slice(-7)}${context.name.charCodeAt(1)}`,
    name: `E2E ${context.name} 持久性商品`, price: "150.0000", currency: "HKD", unit: "件", custom_fields: {},
  } });
  context.product = product.body;
  context.receipts = [];
  for (const [quantity, unitCost] of [["10.0000", "100.0000"], ["10.0000", "30.0000"], ["1.0000", "1.0000"]]) {
    const response = await api(context, "POST", "/api/v1/inventory/receipts", { expected: [201], body: {
      warehouse_id: context.setup.warehouse.id, product_id: context.product.id, quantity, unit_cost: unitCost,
    } });
    context.receipts.push(response.body);
  }
  const accounts = await api(context, "GET", "/api/v1/accounting/accounts?page=1&per_page=100");
  context.cashAccount = accounts.body.items.find((account) => account.code === "1001");
  assert.ok(context.cashAccount, "missing cash account 1001");
  const baselineKey = `e2e-${context.name}-baseline-${runId}`;
  const sale = await api(context, "POST", "/api/v1/pos/checkout", { expected: [201], idempotencyKey: baselineKey,
    body: cleanPosInput(posInput(context, { key: baselineKey, quantity: "2.0000" })) });
  assertDecimal(sale.body.lines[0].cogs_total, 200, `${context.name} baseline COGS`);
  context.baselineOrder = sale.body;
  context.baselineReturn = await returnOrder(context, sale.body, "baseline", "1.0000");
  assertDecimal(context.baselineReturn.cogs_amount, 100, `${context.name} baseline return COGS`);
  await assertInvariants(context, "before_crash");
  log(`FIXTURE_PASS ${context.name} receipts=10@100,10@30,1@1 sale=2@150 return=1 FIFO=1201`);
}
async function installCrashTrigger(context) {
  psql(context.dbName, `create function e2e_crash_pause_${context.name.toLowerCase()}() returns trigger language plpgsql as $$
    begin if new.source_type='pos_sale' then perform pg_sleep(30); end if; return new; end; $$;
    create trigger e2e_crash_pause before insert on journal_entries for each row execute function e2e_crash_pause_${context.name.toLowerCase()}();`);
}
async function dropCrashTrigger(context) {
  psql(context.dbName, `drop trigger if exists e2e_crash_pause on journal_entries;
    drop function if exists e2e_crash_pause_${context.name.toLowerCase()}();`);
  const remaining = dbJson(context, "select json_build_object('count',count(*)::int) from pg_trigger where tgname='e2e_crash_pause';");
  assert.equal(remaining.count, 0, "temporary crash trigger must be removed before retry");
}
async function waitCrashWindow(context) {
  const rows = await waitFor(async () => {
    const value = dbJson(context, `select coalesce(json_agg(json_build_object(
      'pid',pid,'wait_event_type',wait_event_type,'wait_event',wait_event,'query',left(query,180))
      order by pid),'[]') from pg_stat_activity where datname='${context.dbName}' and state='active'
      and wait_event_type='Timeout' and wait_event='PgSleep';`);
    return value.length ? value : null;
  }, `${context.name} checkout transaction inside pg_sleep`, 15000, 50);
  assert.ok(rows.length >= 1, `${context.name}: at least one real write transaction must be sleeping inside journal INSERT`);
  context.evidence.crash_window = rows;
  log(`CRASH_WINDOW ${context.name} sleeping_journal_transactions=${rows.length} request_sent=true response_received=false`);
}
async function assertRequestCrashed(context, request, label) {
  const outcome = await request.done;
  assert.equal(request.state.sent, true, `${label}: HTTP request body must have been sent before SIGKILL`);
  assert.equal(request.state.responseReceived, false, `${label}: response must not have been received before SIGKILL`);
  assert.ok(outcome.error, `${label}: killed request must end in a transport error, got ${JSON.stringify(outcome)}`);
  context.evidence[`${label}_outcome`] = { sent: request.state.sent, response_received: false, transport_error: true, code: outcome.code };
  log(`REQUEST_CRASH_ASSERT ${context.name} ${label} sent=true response_received=false transport_error=true`);
}
async function assertRolledBack(context, before, keys, label) {
  const after = await businessSnapshot(context, label);
  assert.deepEqual(after, before, `${context.name}: crashed writes must roll back atomically; no order/journal/ledger half-write is allowed`);
  const rows = dbEvidence(context, `idempotency_absence_${label}`, `select coalesce(json_agg(json_build_object(
    'key',key,'order_count',(select count(*) from sales_orders where organization_id='${context.setup.organization.id}' and idempotency_key=key)
    ) order by key),'[]') from unnest(array[${keys.map((key) => `'${key}'`).join(",")}]) as key;`);
  for (const row of rows) assert.equal(Number(row.order_count), 0, `${row.key}: crashed checkout must be entirely absent before retry`);
  await assertInvariants(context, label);
  log(`ROLLBACK_PASS ${context.name} snapshot_byte_equivalent=true orders=0 journals=0 ledger=0 half_writes=0`);
}
async function retryAndReturn(context, input, key, label) {
  const body = cleanPosInput(input);
  const retry = await api(context, "POST", "/api/v1/pos/checkout", { expected: [201], idempotencyKey: key, body });
  const replay = await api(context, "POST", "/api/v1/pos/checkout", { expected: [201], idempotencyKey: key, body });
  assert.equal(replay.body.id, retry.body.id, `${label}: same idempotency key must return the same order`);
  const db = dbEvidence(context, `retry_${label}`, `select json_build_object(
    'order_id',o.id,'order_count',(select count(*) from sales_orders where organization_id=o.organization_id and idempotency_key=o.idempotency_key),
    'journal_count',(select count(*) from journal_entries where source_type='pos_sale' and source_id=o.id::text),
    'ledger_count',(select count(*) from stock_ledger where reference_type='pos_sale' and reference_id=o.id),
    'outbox_count',(select count(*) from outbox_events where event_type='order.completed' and payload->>'order_id'=o.id::text)
  ) from sales_orders o where o.organization_id='${context.setup.organization.id}' and o.idempotency_key='${key}';`);
  assert.equal(db.order_id, retry.body.id);
  for (const field of ["order_count", "journal_count", "ledger_count", "outbox_count"]) assert.equal(Number(db[field]), 1, `${label}: ${field} must be exactly one`);
  const returned = await returnOrder(context, retry.body, label);
  context.evidence[`${label}_retry`] = { http: retry.status, replay_http: replay.status, same_order: true, db, return_id: returned.id };
  log(`IDEMPOTENCY_PASS ${context.name} ${label} retry=201 replay=201 orders=1 journals=1 ledger=1 outbox=1`);
  return retry.body;
}
async function runR1(context) {
  await baseFixture(context);
  const before = await businessSnapshot(context, "r1_before");
  await crashServer(context, "R1 after receipt + checkout + partial return committed");
  await startServer(context);
  const login = await api(context, "POST", "/api/v1/auth/login", { token: null,
    body: { email: context.setup.admin.email, password: context.adminPassword } });
  assert.ok(login.body.token, "R1 login after restart must succeed");
  const order = await api(context, "GET", `/api/v1/pos/orders/${context.baselineOrder.id}`);
  assert.equal(order.body.id, context.baselineOrder.id);
  const after = await businessSnapshot(context, "r1_after");
  assert.deepEqual(after, before, "R1 every completed order/return/payment/ledger/FIFO/journal row must survive restart byte-for-byte");
  await assertInvariants(context, "after_restart");
  context.evidence.result = { orders_compared: before.orders.length, returns_compared: before.returns.length,
    ledger_compared: before.stock_ledger.length, journals_compared: before.journal_entries.length, snapshots_equal: true };
  log(`R1_PASS restart=true completed_documents_persist=true snapshot_byte_equivalent=true FIFO=1201 balanced=true`);
}
async function runR2(context) {
  await baseFixture(context);
  const before = await businessSnapshot(context, "r2_before");
  const key = `e2e-r2-crash-${runId}`;
  const input = posInput(context, { key });
  await installCrashTrigger(context);
  const crashed = crashingRequest(context, "/api/v1/pos/checkout", { body: cleanPosInput(input), idempotencyKey: key });
  await crashed.sent;
  await waitCrashWindow(context);
  await crashServer(context, "R2 checkout sent; transaction sleeping before journal_entries INSERT; no response");
  await assertRequestCrashed(context, crashed, "r2_request");
  await startServer(context);
  await dropCrashTrigger(context);
  await assertRolledBack(context, before, [key], "r2_after_crash");
  await retryAndReturn(context, input, key, "r2");
  await assertInvariants(context, "after_retry_and_return");
  log(`R2_PASS crash_mid_checkout=true atomic_rollback=true idempotent_retry=true duplicate_orders=0 FIFO=1201`);
}
function deliverySql(context, eventId) {
  return `select json_build_object(
    'delivery_id',d.id,'event_id',d.event_id,'status',d.status,'attempt_count',d.attempt_count,
    'next_attempt_at',d.next_attempt_at,'last_status_code',d.last_status_code,
    'delivery_rows',(select count(*) from webhook_deliveries where plugin_id=d.plugin_id and event_id=d.event_id),
    'outbox_rows',(select count(*) from outbox_events where event_id=d.event_id),
    'secret_row_count',(select count(*) from plugin_secrets where plugin_id=d.plugin_id),
    'attempts',(select coalesce(json_agg(json_build_object('attempt_no',a.attempt_no,'status_code',a.status_code,
      'completed',a.completed_at is not null) order by a.attempted_at,a.id),'[]') from webhook_delivery_attempts a where a.delivery_id=d.id)
  ) from webhook_deliveries d where d.plugin_id='${context.plugin.id}' and d.event_id='${eventId}';`;
}
async function runR3(context) {
  await baseFixture(context);
  await startMock(context);
  const registration = await api(context, "POST", "/api/v1/plugins", { expected: [201], body: {
    name: `R3 crash delivery ${runId}`, endpoint_url: `http://127.0.0.1:${webhookPort}/r3`, subscribed_events: ["product.updated"],
  } });
  context.plugin = registration.body.plugin;
  context.hmacSecret = registration.body.hmac_secret;
  assert.ok(context.hmacSecret && registration.body.api_key);
  await api(context, "PUT", `/api/v1/catalog/products/${context.product.id}`, { body: productUpdateInput(context, "R3 crash then retry") });
  await waitFor(() => context.webhookRecords[0], "R3 first HTTP 500", 20000, 50);
  const eventId = context.webhookRecords[0].event_id;
  const first = await waitFor(async () => {
    const row = dbJson(context, deliverySql(context, eventId));
    return row?.status === "pending" && Number(row.attempt_count) === 1 ? row : null;
  }, "R3 persisted first failed attempt", 20000, 50);
  assert.equal(first.attempts.length, 1);
  assert.equal(first.attempts[0].status_code, 500);
  await waitFor(() => context.webhookRecords[1], "R3 second HTTP held in flight", 20000, 50);
  const beforeCrash = await waitFor(async () => {
    const row = dbJson(context, deliverySql(context, eventId));
    return row?.attempts.length === 2 && row.attempts[1].completed === false ? row : null;
  }, "R3 persisted open second claim", 20000, 50);
  assert.equal(Number(beforeCrash.attempt_count), 1);
  context.evidence.before_crash_delivery = beforeCrash;
  await crashServer(context, "R3 second webhook HTTP request held after claim persisted; response not completed");
  await waitFor(() => context.webhookRecords[1].interrupted, "R3 held socket interrupted by server crash", 5000, 50);
  await startServer(context);
  // 產品 claim lease 是 5 分鐘；只將已存在的 pending row 到期時間提前，不改 status/attempt/result。
  psql(context.dbName, `select plugin_schedule_retry('${beforeCrash.delivery_id}',now());`);
  const final = await waitFor(async () => {
    const row = dbJson(context, deliverySql(context, eventId));
    return row?.status === "delivered" && Number(row.attempt_count) === 2 ? row : null;
  }, "R3 redelivery after restart", 20000, 50);
  await waitFor(() => context.webhookRecords.length === 3, "R3 exactly three HTTP attempts", 5000, 50);
  const finalDb = dbEvidence(context, "r3_final_delivery", deliverySql(context, eventId));
  assert.equal(finalDb.event_id, eventId);
  assert.equal(Number(finalDb.delivery_rows), 1, "same plugin+event must have exactly one delivery row");
  assert.equal(Number(finalDb.outbox_rows), 1, "same event must have exactly one outbox row");
  assert.equal(Number(finalDb.secret_row_count), 1, "exactly one plugin_secrets row must survive restart");
  const persistedSecret = psql(context.dbName, `select hmac_secret from plugin_secrets where plugin_id='${context.plugin.id}';`);
  assert.equal(persistedSecret, context.hmacSecret, "plugin_secrets must match the original HMAC secret after restart");
  for (const file of [logFile, ...context.servers.map((server) => server.path)]) {
    assert.ok(!readFileSync(file, "utf8").includes(context.hmacSecret), `HMAC secret leaked into ${file}`);
  }
  assert.ok(!JSON.stringify(evidence).includes(context.hmacSecret), "HMAC secret leaked into crash evidence");
  assert.equal(finalDb.attempts.length, 3);
  assert.deepEqual(finalDb.attempts.map((attempt) => attempt.attempt_no), [1, 2, 2]);
  assert.deepEqual(finalDb.attempts.map((attempt) => attempt.status_code), [500, null, 200]);
  assert.deepEqual(finalDb.attempts.map((attempt) => attempt.completed), [true, false, true]);
  assert.equal(finalDb.attempts.filter((attempt) => attempt.status_code >= 200 && attempt.status_code < 300).length, 1,
    "same event must have exactly one successful DB attempt");
  assert.equal(context.webhookRecords.length, 3, "R3 HTTP sequence must be 500, interrupted, 200");
  assert.deepEqual(context.webhookRecords.map((record) => record.response_status), [500, null, 200]);
  assert.equal(context.webhookRecords[1].interrupted, true);
  assert.equal(context.webhookRecords.filter((record) => record.response_status >= 200 && record.response_status < 300).length, 1,
    "same event must have exactly one successful HTTP delivery");
  for (const record of context.webhookRecords) {
    assert.equal(record.event_id, eventId);
    assert.equal(record.event_type, "product.updated");
    assert.equal(record.signature_verified, true);
    assert.equal(record.timestamp_verified, true);
    assert.equal(record.signature_format, "sha256:64hex");
  }
  assert.ok(Number(final.attempt_count) > Number(beforeCrash.attempt_count), "attempt_count must increase after redelivery");
  await assertInvariants(context, "after_redelivery");
  context.evidence.result = { event_id: eventId, http_attempts: context.webhookRecords,
    attempt_count_before: beforeCrash.attempt_count, attempt_count_after: final.attempt_count,
    successful_http_deliveries: 1, successful_db_attempts: 1, delivery_rows: 1,
    retry_semantics: "W1-compatible: HTTP 500 -> pending + bounded backoff; interrupted claim is retried after its lease; max_attempts=3; no manual resend and no dead-letter for final HTTP 200" };
  log(`R3_PASS event_id=${eventId} HTTP=500,interrupted,200 attempt_count=1->2 delivered=true delivery_rows=1 successful_event_deliveries=1 secrets_match=true`);
}
async function runR4(context) {
  await baseFixture(context);
  const before = await businessSnapshot(context, "r4_before");
  const keys = [`e2e-r4-a-${runId}`, `e2e-r4-b-${runId}`];
  const inputs = keys.map((key) => posInput(context, { key }));
  await installCrashTrigger(context);
  const requests = inputs.map((input, index) => crashingRequest(context, "/api/v1/pos/checkout", {
    body: cleanPosInput(input), idempotencyKey: keys[index],
  }));
  await Promise.all(requests.map((request) => request.sent));
  await waitCrashWindow(context);
  await crashServer(context, "R4 two checkout connections sent concurrently; one in journal pg_sleep and peer writing/waiting");
  await Promise.all(requests.map((request, index) => assertRequestCrashed(context, request, `r4_request_${index + 1}`)));
  await startServer(context);
  await dropCrashTrigger(context);
  const health = await api(context, "GET", "/api/v1/pos/orders?page=1&per_page=100");
  assert.ok(Array.isArray(health.body.items), "R4 post-restart concurrent retry path must respond normally, not 500/stuck");
  await assertRolledBack(context, before, keys, "r4_after_crash");
  const orders = await Promise.all(keys.map((key, index) =>
    retryAndReturn(context, inputs[index], key, `r4_${index + 1}`)));
  assert.equal(new Set(orders.map((order) => order.id)).size, 2, "R4 retries must create two distinct orders, no lost or duplicated request");
  await assertInvariants(context, "after_concurrent_retries");
  log(`R4_PASS concurrent_crashed_requests=2 post_restart_500=0 stuck=0 retries=2 distinct_orders=2 FIFO=1201 balanced=true`);
}
async function createContext(name) {
  const dbName = `lemon_e2e_${runId.replaceAll("-", "_")}_${name.toLowerCase()}`;
  assert.equal(psql("postgres", `select count(*) from pg_database where datname='${dbName}';`), "0");
  psql("postgres", `create database "${dbName}";`);
  createdDatabases.add(dbName);
  const context = {
    name, dbName, servers: [], currentServer: null, evidence: {}, adminPassword: "E2E-Crash-Str0ng-Passw0rd!2026",
    serverBinary: join(root, "target", "debug", "lt-server"), license: issueLicense(name),
  };
  evidence.scenarios[name] = { db_name: dbName, ...context.evidence };
  context.evidence = evidence.scenarios[name];
  log(`DB_CREATE ${name} name=${dbName} live_db_used=false`);
  return context;
}
async function cleanupContext(context) {
  const problems = [];
  for (const response of context.heldResponses ?? []) {
    try { response.destroy(); } catch { /* already closed */ }
  }
  if (context.mockServer) {
    try {
      await new Promise((resolveClose) => context.mockServer.close(() => resolveClose()));
      log(`MOCK_WEBHOOK_STOP ${context.name} ok`);
    } catch (error) { problems.push(`mock: ${error.message}`); }
  }
  for (const server of [...context.servers].reverse()) {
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
    const residual = findResidualProcesses(context.servers.map(({ name, child }) => ({ name, pid: child.pid, pgid: child.pid })));
    context.evidence.cleanup = { residual_processes: residual.length };
    if (residual.length) problems.push(`residual: ${residual.map(({ pid, command }) => `${pid}:${command}`).join(" | ")}`);
  } catch (error) { problems.push(`process inspection: ${error.message}`); }
  if (problems.length) fail(`${context.name} cleanup failed: ${problems.join("; ")}`);
}
async function withScenario(name, body) {
  const context = await createContext(name);
  try {
    await startServer(context);
    await body(context);
  } catch (error) {
    context.evidence.error = redact(error.stack ?? error.message);
    for (const server of context.servers) if (!server.exited) log(`PROCESS_DIAGNOSTIC ${server.name}\n${tail(server.path)}`);
    throw error;
  } finally {
    await cleanupContext(context);
  }
}
async function preflight() {
  if (!adminRaw) fail("TEST_DATABASE_URL is missing; E2E refuses to guess a database");
  const admin = new URL(adminRaw);
  assert.ok(["postgres:", "postgresql:"].includes(admin.protocol));
  if (admin.pathname.replace(/^\//, "") !== "lemon") fail("TEST_DATABASE_URL must name lemon as credential template");
  evidence.ee_binary_guard = assertEeServerBinary(join(root, "target", "debug", "lt-server"));
  const docker = spawnSync("docker", ["inspect", "-f", "{{.State.Running}}", container], { encoding: "utf8" });
  if (docker.status !== 0 || docker.stdout.trim() !== "true") fail(`PostgreSQL container ${container} is not running`);
  const ports = await waitFor(async () => {
    const value = await scanPorts([apiPort, webhookPort]);
    return value.every(({ status }) => status === "free") ? value : null;
  }, "crash E2E ports become free", 10000, 100);
  log(`PREFLIGHT_PASS api_port=${apiPort} webhook_port=${webhookPort} chrome_launched=false port_status=${JSON.stringify(ports)}`);
}
async function globalCleanup() {
  const ports = await waitFor(async () => {
    const value = await scanPorts([apiPort, webhookPort]);
    return value.every(({ status }) => status === "free") ? value : null;
  }, "final crash E2E port cleanup", 10000, 100);
  const databases = psql("postgres", "select count(*) from pg_database where datname like 'lemon_e2e_%';");
  const roles = psql("postgres", "select count(*) from pg_roles where rolname like 'lt_e2e_%';");
  const idle = psql("postgres", "select count(*) from pg_stat_activity where datname like 'lemon_e2e_%' and state='idle in transaction';");
  const residual = findResidualProcesses(allChildren.map(({ name, child }) => ({ name, pid: child.pid, pgid: child.pid })));
  const orphans = findOrphanedChromes({ profileRoot: chromeProfileRoot, startedAt });
  evidence.cleanup = {
    residual_processes: residual.length, occupied_ports: ports.filter(({ status }) => status === "occupied").length,
    unknown_ports: ports.filter(({ status }) => status === "unknown").length,
    lemon_e2e_databases: Number(databases), e2e_roles: Number(roles), idle_in_transaction: Number(idle), orphan_chrome: orphans.length,
  };
  assert.equal(createdDatabases.size, 0, "all scenario databases must be dropped");
  for (const [key, value] of Object.entries(evidence.cleanup)) assert.equal(Number(value), 0, `global cleanup ${key} must be zero`);
  log(`CLEANUP_ASSERT ${JSON.stringify(evidence.cleanup)}`);
}
async function main() {
  await preflight();
  const only = process.argv.find((argument) => argument.startsWith("--only="))?.split("=")[1]?.toUpperCase();
  const scenarios = { R1: runR1, R2: runR2, R3: runR3, R4: runR4 };
  if (only && !scenarios[only]) fail(`unknown --only=${only}; expected R1/R2/R3/R4`);
  for (const [name, body] of Object.entries(scenarios)) {
    if (only && only !== name) continue;
    await withScenario(name, body);
  }
  await globalCleanup();
}

try {
  await main();
} catch (error) {
  process.exitCode = 1;
  log(`E2E_FAIL ${redact(error.stack ?? error.message)}`);
  for (const dbName of createdDatabases) {
    try { psql("postgres", `drop database if exists "${dbName}" with (force);`); createdDatabases.delete(dbName); }
    catch (cleanupError) { log(`E2E_CLEANUP_FAIL ${redact(cleanupError.message)}`); }
  }
}
evidence.duration_ms = Date.now() - startedAt;
const evidenceFile = join(artifactDir, `evidence-${runId}.json`);
writeFileSync(evidenceFile, JSON.stringify(evidence, null, 2));
if (!process.exitCode) log(`E2E_PASS duration_ms=${evidence.duration_ms} evidence=${evidenceFile}`);
else log(`E2E_EXIT code=${process.exitCode} duration_ms=${evidence.duration_ms} evidence=${evidenceFile}`);
