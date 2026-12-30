#!/usr/bin/env node
// E2E 並發錢路：真 lt-server(EE) + 真 PostgreSQL + 真 HTTP；每次自建自刪 DB，無 mock／retry。
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { generateKeyPairSync, randomUUID, sign } from "node:crypto";
import { appendFileSync, createWriteStream, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { assertEeServerBinary, findResidualProcesses, reapOrphanedChromes, scanPorts } from "./hardening.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "..");
const artifactDir = resolve(process.env.E2E_ARTIFACT_DIR ?? "/tmp/open-lemontree-e2e-concurrency");
mkdirSync(artifactDir, { recursive: true });
const startedAt = Date.now();
const runId = `${process.pid}-${randomUUID().replaceAll("-", "").slice(0, 12)}`;
const chromeProfileRoot = join(artifactDir, "chrome-profiles", runId); // 本 runner 不開 Chrome；只用專屬 root 證明本次零孤兒。
const logFile = resolve(process.env.E2E_LOG_FILE ?? join(artifactDir, `runner-${runId}.log`));
mkdirSync(dirname(logFile), { recursive: true });
writeFileSync(logFile, "");
const dbName = `lemon_e2e_${runId.replaceAll("-", "_")}`;
const container = process.env.E2E_DOCKER_POSTGRES ?? "open-lemontree-postgres-1";
const apiPort = Number(process.env.E2E_API_PORT ?? 18330);
const apiOrigin = `http://127.0.0.1:${apiPort}`;
const adminRaw = process.env.TEST_DATABASE_URL;
const children = [];
let databaseCreated = false;
let productSequence = 0;
const onlyScenario = process.argv.find((argument) => argument.startsWith("--only="))?.split("=")[1]?.toUpperCase() ?? null;
const evidence = {
  run_id: runId,
  db_name: dbName,
  transport: "concurrent real HTTP API requests; no browser, mock, retry, or live lemon business traffic",
  steps: {},
};

function log(message) {
  const line = `${new Date().toISOString()} ${message}`;
  process.stdout.write(`${line}\n`);
  appendFileSync(logFile, `${line}\n`);
}
function fail(message) { throw new Error(`E2E_CONCURRENCY_FATAL: ${message}`); }
function redact(value) {
  return String(value).replaceAll(process.env.TEST_DATABASE_URL ?? "\u0000", "<database-url>");
}
function tail(file, count = 60) {
  if (!existsSync(file)) return "<no log>";
  return readFileSync(file, "utf8").split("\n").slice(-count).join("\n");
}
function assertDecimal(actual, expected, label) {
  assert.ok(Math.abs(Number(actual) - Number(expected)) < 0.0000001,
    `${label}: actual=${actual} expected=${expected}`);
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
function dbJson(sql) {
  const raw = psql(dbName, sql);
  return raw ? JSON.parse(raw.split("\n").at(-1)) : null;
}
function apiUrl(path) { return new URL(path, `${apiOrigin}/`).toString(); }
async function api(method, path, { token, body, idempotencyKey } = {}) {
  const headers = {};
  if (token) headers.authorization = `Bearer ${token}`;
  if (body !== undefined) headers["content-type"] = "application/json";
  if (idempotencyKey) headers["idempotency-key"] = idempotencyKey;
  try {
    const response = await fetch(apiUrl(path), {
      method, headers, body: body === undefined ? undefined : JSON.stringify(body),
      signal: AbortSignal.timeout(20000),
    });
    const text = await response.text();
    let parsed = null;
    if (text) {
      try { parsed = JSON.parse(text); } catch { parsed = text; }
    }
    return { status: response.status, body: parsed, text };
  } catch (error) {
    return { status: 0, body: null, text: "", transport_error: error.message };
  }
}
async function apiExpected(method, path, options, expected) {
  const result = await api(method, path, options);
  assert.ok(expected.includes(result.status),
    `${method} ${path}: HTTP ${result.status}, expected ${expected.join("/")}; body=${result.text}; transport=${result.transport_error ?? "none"}`);
  log(`HTTP_ASSERT ${method} ${path} status=${result.status}`);
  return result;
}
async function waitFor(check, label, timeoutMs = 15000, intervalMs = 100) {
  const deadline = Date.now() + timeoutMs;
  let lastError;
  while (Date.now() < deadline) {
    try {
      const value = await check();
      if (value) return value;
    } catch (error) { lastError = error; }
    await new Promise((resolveWait) => setTimeout(resolveWait, intervalMs));
  }
  fail(`${label} timed out after ${timeoutMs}ms${lastError ? `: ${lastError.message}` : ""}`);
}
function startChild(name, command, args, options, logName) {
  const path = join(artifactDir, logName);
  const stream = createWriteStream(path);
  const child = spawn(command, args, { ...options, detached: true, stdio: ["ignore", "pipe", "pipe"] });
  child.stdout.pipe(stream);
  child.stderr.pipe(stream);
  const record = { name, child, path, stream, exited: false };
  record.exitPromise = new Promise((resolveExit) => {
    child.once("exit", (code, signal) => {
      record.exited = true;
      record.exitCode = code;
      record.signal = signal;
      stream.end();
      resolveExit({ code, signal });
    });
  });
  child.once("error", (error) => { record.spawnError = error; });
  children.push(record);
  log(`PROCESS_START ${name} pid=${child.pid} log=${path}`);
  return record;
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
  const graceful = await Promise.race([
    record.exitPromise.then(() => true),
    new Promise((resolveWait) => setTimeout(() => resolveWait(false), 5000)),
  ]);
  if (!graceful && !record.exited) {
    signal("SIGKILL");
    await record.exitPromise;
  }
  log(`PROCESS_STOP ${record.name} exit=${record.exitCode} signal=${record.signal ?? "none"}`);
}
async function waitHttp(url, label, child) {
  await waitFor(async () => {
    if (child.spawnError) fail(`${label} spawn failed: ${child.spawnError.message}`);
    if (child.exited) fail(`${label} exited before ready:\n${tail(child.path)}`);
    try {
      const response = await fetch(url, { signal: AbortSignal.timeout(1000) });
      return response.status < 500;
    } catch { return false; }
  }, `${label} readiness`, 60000, 200);
  log(`PROCESS_READY ${label} url=${url}`);
}
function issueE2ELicense() {
  const { privateKey, publicKey } = generateKeyPairSync("ed25519");
  const privateDer = privateKey.export({ format: "der", type: "pkcs8" });
  const publicDer = publicKey.export({ format: "der", type: "spki" });
  const now = new Date();
  const payload = {
    version: 1, tier: "EE",
    features: ["offline_license", "audit_log", "ops_diagnostics", "sso", "official_plugins"],
    organization: "E2E Concurrency Retail Ltd.", issued_at: now.toISOString(),
    expires_at: new Date(now.getTime() + 86400000).toISOString(), license_id: `E2E-C-${runId}`,
  };
  const payloadBytes = Buffer.from(JSON.stringify(payload));
  const signature = sign(null, payloadBytes, privateKey);
  const envelope = Buffer.from(JSON.stringify({ payload: payloadBytes.toString("base64"), signature: signature.toString("base64") }));
  return { license: envelope.toString("base64"), publicKey: publicDer.subarray(publicDer.length - 32).toString("base64") };
}
function preflight() {
  if (!adminRaw) fail("TEST_DATABASE_URL is missing; concurrency E2E refuses to guess a database");
  if (onlyScenario && !["C5", "C6"].includes(onlyScenario)) fail("--only supports C5 or C6 for focused lock-order mutation evidence");
  const admin = new URL(adminRaw);
  assert.ok(["postgres:", "postgresql:"].includes(admin.protocol), "TEST_DATABASE_URL must be PostgreSQL");
  if (admin.pathname.replace(/^\//, "") !== "lemon") fail("TEST_DATABASE_URL must name lemon only as the credential template");
  evidence.server_binary = join(root, "target", "debug", "lt-server");
  evidence.ee_binary_guard = assertEeServerBinary(evidence.server_binary);
  const docker = spawnSync("docker", ["inspect", "-f", "{{.State.Running}}", container], { encoding: "utf8" });
  if (docker.status !== 0 || docker.stdout.trim() !== "true") fail(`PostgreSQL container ${container} is not running`);
  evidence.database_url = `postgres://<redacted>@${admin.host}/${dbName}`;
  log(`PREFLIGHT_PASS postgres_container=${container} api_port=${apiPort} browser_used=false`);
}
function posLinesInput({ storeId, warehouseId, cashAccountId, lines }) {
  return {
    store_id: storeId, warehouse_id: warehouseId, currency: "HKD", client_id: null,
    lines: lines.map(({ productId, quantity = "1.0000" }) => ({
      product_id: productId, quantity, unit_price: "25.0000", discount_amount: "0.0000",
    })),
    discount: null, tax_rate: null, shipping_total: null,
    payment: { method: "cash", account_id: cashAccountId, client_id: null },
  };
}
function posInput({ storeId, warehouseId, productId, cashAccountId }) {
  return posLinesInput({ storeId, warehouseId, cashAccountId, lines: [{ productId }] });
}
function compactResponse(response, index) {
  return {
    request: index + 1,
    status: response.status,
    business_code: response.body?.code ?? null,
    request_id: response.body?.request_id ?? null,
    order_id: response.body?.id ?? null,
    order_status: response.body?.status ?? null,
    journal_entry_id: response.body?.journal_entry_id ?? null,
    transport_error: response.transport_error ?? null,
  };
}
function scenarioStateSql(productIds) {
  const products = `array[${productIds.map((id) => `'${id}'::uuid`).join(",")}]`;
  return `with scoped_orders as (
  select o.* from sales_orders o where exists(select 1 from sales_order_lines l where l.order_id=o.id and l.product_id=any(${products}))
), scoped_journals as (
  select e.* from journal_entries e join scoped_orders o on e.source_type='pos_sale' and e.source_id=o.id::text
) select json_build_object(
  'balance',(select coalesce(sum(quantity),0)::text from warehouse_stock_balances where product_id=any(${products})),
  'stock',(select coalesce(json_agg(json_build_object('warehouse_id',warehouse_id,'product_id',product_id,'balance',quantity::text) order by warehouse_id,product_id),'[]') from warehouse_stock_balances where product_id=any(${products})),
  'orders',(select coalesce(json_agg(json_build_object('id',id,'warehouse_id',warehouse_id,'status',status,'journal_entry_id',journal_entry_id,'subtotal',subtotal::text,'discount_total',discount_total::text,'tax_total',tax_total::text,'shipping_total',shipping_total::text,'total',total::text,'lines',(select coalesce(json_agg(json_build_object('product_id',l.product_id,'quantity',l.quantity::text,'line_total',l.line_total::text,'cogs_total',l.cogs_total::text) order by l.product_id,l.id),'[]') from sales_order_lines l where l.order_id=scoped_orders.id)) order by id),'[]') from scoped_orders),
  'fifo_layers',(select coalesce(json_agg(json_build_object('id',id,'warehouse_id',warehouse_id,'product_id',product_id,'layer_type',layer_type,'original_qty',original_qty::text,'remaining_qty',remaining_qty::text,'remaining_value',remaining_value::text,'unit_cost',unit_cost::text) order by received_at,sequence,id),'[]') from fifo_cost_layers where product_id=any(${products})),
  'fifo_shape_violations',(select count(*) from fifo_cost_layers where product_id=any(${products}) and ((layer_type='normal' and (remaining_qty<0 or remaining_qty>original_qty)) or layer_type not in('normal','deficit'))),
  'deficit_layers',(select count(*) from fifo_cost_layers where product_id=any(${products}) and layer_type='deficit'),
  'fifo_remaining_qty',(select coalesce(sum(remaining_qty),0)::text from fifo_cost_layers where product_id=any(${products}) and layer_type='normal'),
  'stock_ledger',(select coalesce(json_agg(json_build_object('warehouse_id',warehouse_id,'product_id',product_id,'movement_type',movement_type,'quantity',quantity::text,'total_cost',total_cost::text,'reference_id',reference_id) order by sequence),'[]') from stock_ledger where product_id=any(${products})),
  'journals',(select coalesce(json_agg(json_build_object('entry_id',id,'source_id',source_id,'debit',(select coalesce(sum(case when side='debit' then amount else 0 end),0)::text from journal_lines where entry_id=scoped_journals.id),'credit',(select coalesce(sum(case when side='credit' then amount else 0 end),0)::text from journal_lines where entry_id=scoped_journals.id),'lines',(select coalesce(json_agg(json_build_object('code',a.code,'side',l.side,'amount',l.amount::text) order by a.code,l.line_no),'[]') from journal_lines l join accounts a on a.id=l.account_id where l.entry_id=scoped_journals.id)) order by id),'[]') from scoped_journals),
  'fifo_1201_per_product',(select coalesce(json_agg(json_build_object(
    'product_id',p.id,
    'fifo_total_value',(select coalesce(sum(remaining_value),0)::text from fifo_cost_layers f where f.product_id=p.id),
    'account_1201_balance',(
      (select coalesce(sum(pl.line_cost*j.inventory_amount/nullif(po.total_cost,0)),0) from purchase_order_lines pl
        join purchase_orders po on po.id=pl.purchase_order_id
        join lateral (select sum(case when l.side='debit' then l.amount else -l.amount end) inventory_amount from journal_lines l join accounts a on a.id=l.account_id where l.entry_id=po.journal_entry_id and a.code='1201') j on true
        where pl.product_id=p.id)
      +(select coalesce(sum(sol.cogs_total*j.inventory_amount/nullif(cogs.total,0)),0) from sales_order_lines sol
        join sales_orders so on so.id=sol.order_id
        join lateral (select sum(sl2.cogs_total) total from sales_order_lines sl2 where sl2.order_id=so.id) cogs on true
        join lateral (select sum(case when l.side='debit' then l.amount else -l.amount end) inventory_amount from journal_lines l join accounts a on a.id=l.account_id where l.entry_id=so.journal_entry_id and a.code='1201') j on true
        where sol.product_id=p.id)
    )::text,
    'difference',((select coalesce(sum(remaining_value),0) from fifo_cost_layers f where f.product_id=p.id)-(
      (select coalesce(sum(pl.line_cost*j.inventory_amount/nullif(po.total_cost,0)),0) from purchase_order_lines pl
        join purchase_orders po on po.id=pl.purchase_order_id
        join lateral (select sum(case when l.side='debit' then l.amount else -l.amount end) inventory_amount from journal_lines l join accounts a on a.id=l.account_id where l.entry_id=po.journal_entry_id and a.code='1201') j on true
        where pl.product_id=p.id)
      +(select coalesce(sum(sol.cogs_total*j.inventory_amount/nullif(cogs.total,0)),0) from sales_order_lines sol
        join sales_orders so on so.id=sol.order_id
        join lateral (select sum(sl2.cogs_total) total from sales_order_lines sl2 where sl2.order_id=so.id) cogs on true
        join lateral (select sum(case when l.side='debit' then l.amount else -l.amount end) inventory_amount from journal_lines l join accounts a on a.id=l.account_id where l.entry_id=so.journal_entry_id and a.code='1201') j on true
        where sol.product_id=p.id)
    ))::text) order by p.id),'[]') from products p where p.id=any(${products})),
  'fifo_1201',(select json_build_object(
    'fifo_total_value',(select coalesce(sum(remaining_value),0)::text from fifo_cost_layers),
    'account_1201_balance',(select coalesce(sum(case when l.side='debit' then l.amount else -l.amount end),0)::text from journal_lines l join accounts a on a.id=l.account_id where a.code='1201'),
    'difference',(select (select coalesce(sum(remaining_value),0) from fifo_cost_layers)-(select coalesce(sum(case when l.side='debit' then l.amount else -l.amount end),0) from journal_lines l join accounts a on a.id=l.account_id where a.code='1201'))::text)
  )
);`;
}
function stateSql(productId) {
  return scenarioStateSql([productId]);
}
function assertNoServerFailure(responses, label) {
  for (const response of responses) {
    assert.ok(response.status > 0, `${label}: transport failure: ${response.transport_error}`);
    assert.ok(response.status < 500, `${label}: HTTP ${response.status} is forbidden; body=${response.text}`);
    assert.ok(!/deadlock detected|40P01|lock[_ ]timeout|55P03/i.test(response.text), `${label}: deadlock/lock timeout in response: ${response.text}`);
  }
  for (const child of children) {
    if (child.name !== "lt-server" || !existsSync(child.path)) continue;
    const serverText = readFileSync(child.path, "utf8");
    assert.ok(!/deadlock detected|SQLSTATE\s+40P01|lock[_ ]timeout|SQLSTATE\s+55P03/i.test(serverText), `${label}: server log contains deadlock/lock timeout; see ${child.path}`);
  }
}
function assertScenarioState(label, productId, state, { initial, successes, requests, idempotent = false }) {
  const expectedBalance = initial - successes;
  assertDecimal(state.balance, expectedBalance, `${label} final stock`);
  assert.ok(Number(state.balance) >= 0, `${label} stock must never be negative`);
  assert.equal(state.orders.length, successes, `${label} only successful orders may persist`);
  assert.ok(state.orders.every((order) => order.status === "completed" && order.journal_entry_id), `${label} every persisted order completed with one journal`);
  assert.equal(new Set(state.orders.map((order) => order.id)).size, successes, `${label} unique completed orders`);
  assert.equal(new Set(state.orders.map((order) => order.journal_entry_id)).size, successes, `${label} unique order journals`);
  assertDecimal(state.fifo_remaining_qty, expectedBalance, `${label} sum FIFO remaining_qty`);
  assert.equal(Number(state.fifo_shape_violations), 0, `${label} FIFO layer shape violations`);
  assert.equal(Number(state.deficit_layers), 0, `${label} no deficit FIFO layer / over-consumption`);
  const purchaseLayers = state.fifo_layers.filter((layer) => layer.layer_type === "normal");
  assertDecimal(purchaseLayers.reduce((sum, layer) => sum + Number(layer.remaining_value), 0), expectedBalance * 10,
    `${label} FIFO remaining value`);
  const saleLedger = state.stock_ledger.filter((line) => line.movement_type === "pos_sale");
  const purchaseLedger = state.stock_ledger.filter((line) => line.movement_type === "purchase_receipt");
  assert.equal(saleLedger.length, successes, `${label} exactly one stock ledger per success`);
  assert.equal(purchaseLedger.length, 1, `${label} exactly one purchase receipt ledger`);
  assertDecimal(purchaseLedger[0].quantity, initial, `${label} purchase receipt quantity`);
  assertDecimal(state.stock_ledger.reduce((sum, line) => sum + Number(line.quantity), 0), expectedBalance,
    `${label} stock ledger net quantity`);
  assertDecimal(saleLedger.reduce((sum, line) => sum + Number(line.total_cost), 0), successes * 10,
    `${label} stock ledger COGS`);
  assert.deepEqual([...saleLedger.map((line) => line.reference_id)].sort(), [...state.orders.map((order) => order.id)].sort(),
    `${label} sale ledger references exactly successful orders`);
  assert.equal(state.journals.length, successes, `${label} exactly one journal per success`);
  assert.deepEqual([...state.journals.map((journal) => journal.source_id)].sort(), [...state.orders.map((order) => order.id)].sort(),
    `${label} journals only reference successful orders`);
  for (const journal of state.journals) {
    assertDecimal(journal.debit, journal.credit, `${label} journal ${journal.entry_id} debit=credit`);
    assert.deepEqual(journal.lines.map((line) => line.code).sort(), ["1001", "1201", "4001", "5101"],
      `${label} journal ${journal.entry_id} exact accounts`);
    assertDecimal(journal.lines.filter((line) => line.code === "5101" && line.side === "debit")
      .reduce((sum, line) => sum + Number(line.amount), 0), 10, `${label} journal COGS`);
  }
  assertDecimal(state.fifo_1201.fifo_total_value, state.fifo_1201.account_1201_balance, `${label} FIFO total value == account 1201`);
  assertDecimal(state.fifo_1201.difference, 0, `${label} FIFO/1201 difference`);
  assert.equal(state.fifo_1201_per_product.length, 1, `${label} one per-product FIFO/1201 invariant`);
  assert.equal(state.fifo_1201_per_product[0].product_id, productId, `${label} per-product invariant scope`);
  assertDecimal(state.fifo_1201_per_product[0].fifo_total_value, state.fifo_1201_per_product[0].account_1201_balance,
    `${label} per-product FIFO value == journal-backed 1201`);
  assertDecimal(state.fifo_1201_per_product[0].difference, 0, `${label} per-product FIFO/1201 difference`);
  if (idempotent) {
    assert.equal(requests.length, 6, `${label} request count`);
    assert.ok(requests.every((response) => response.status === 201), `${label} same-key calls all replay HTTP 201`);
    assert.equal(new Set(requests.map((response) => response.body.id)).size, 1, `${label} one order id across replays`);
    assert.equal(new Set(requests.map((response) => response.body.journal_entry_id)).size, 1, `${label} one journal id across replays`);
  }
}
function assertMultiScenarioState(label, state, fixtures, { expectedOrders }) {
  assert.equal(state.stock.length, fixtures.length, `${label} one stock row per warehouse/product fixture`);
  assert.equal(state.orders.length, expectedOrders, `${label} exact persisted order count / no partial order`);
  assert.equal(state.journals.length, expectedOrders, `${label} exact persisted journal count / no partial journal`);
  assert.equal(new Set(state.orders.map((order) => order.id)).size, expectedOrders, `${label} unique orders`);
  assert.equal(Number(state.fifo_shape_violations), 0, `${label} FIFO shape violations`);
  assert.equal(Number(state.deficit_layers), 0, `${label} no deficit layers`);
  for (const fixture of fixtures) {
    const scope = `${label} ${fixture.warehouseId}/${fixture.productId}`;
    const expectedBalance = fixture.initial - fixture.successfulOrders;
    const stock = state.stock.find((row) => row.warehouse_id === fixture.warehouseId && row.product_id === fixture.productId);
    assert.ok(stock, `${scope} stock row exists`);
    assertDecimal(stock.balance, expectedBalance, `${scope} final stock`);
    assert.ok(Number(stock.balance) >= 0, `${scope} stock nonnegative`);
    const layers = state.fifo_layers.filter((layer) => layer.warehouse_id === fixture.warehouseId && layer.product_id === fixture.productId);
    assertDecimal(layers.reduce((sum, layer) => sum + Number(layer.remaining_qty), 0), expectedBalance, `${scope} FIFO quantity`);
    assertDecimal(layers.reduce((sum, layer) => sum + Number(layer.remaining_value), 0), expectedBalance * 10, `${scope} FIFO value`);
    const ledger = state.stock_ledger.filter((line) => line.warehouse_id === fixture.warehouseId && line.product_id === fixture.productId);
    const purchases = ledger.filter((line) => line.movement_type === "purchase_receipt");
    const sales = ledger.filter((line) => line.movement_type === "pos_sale");
    assert.equal(purchases.length, 1, `${scope} exactly one purchase ledger`);
    assertDecimal(purchases[0].quantity, fixture.initial, `${scope} purchase quantity`);
    assert.equal(sales.length, fixture.successfulOrders, `${scope} exact sale ledger count`);
    assertDecimal(ledger.reduce((sum, line) => sum + Number(line.quantity), 0), expectedBalance, `${scope} ledger net quantity`);
    assertDecimal(sales.reduce((sum, line) => sum + Number(line.total_cost), 0), fixture.successfulOrders * 10, `${scope} ledger COGS`);
    const orderIds = state.orders.filter((order) => order.warehouse_id === fixture.warehouseId &&
      order.lines.some((line) => line.product_id === fixture.productId)).map((order) => order.id);
    assert.deepEqual([...sales.map((line) => line.reference_id)].sort(), [...orderIds].sort(), `${scope} sale references exact orders`);
  }
  for (const order of state.orders) {
    assert.equal(order.status, "completed", `${label} order ${order.id} completed`);
    assert.ok(order.journal_entry_id, `${label} order ${order.id} has journal`);
    const expectedProducts = fixtures.filter((fixture) => fixture.warehouseId === order.warehouse_id).map((fixture) => fixture.productId);
    assert.deepEqual([...order.lines.map((line) => line.product_id)].sort(), [...expectedProducts].sort(), `${label} order ${order.id} complete multi-line write`);
    assertDecimal(order.total, order.lines.reduce((sum, line) => sum + Number(line.line_total), 0), `${label} order total=sum(lines)`);
    const journal = state.journals.find((entry) => entry.entry_id === order.journal_entry_id);
    assert.ok(journal, `${label} order ${order.id} journal persisted`);
    assertDecimal(journal.debit, journal.credit, `${label} journal ${journal.entry_id} balanced`);
    assert.deepEqual(journal.lines.map((line) => line.code).sort(), ["1001", "1201", "4001", "5101"], `${label} exact journal accounts`);
    const cogs = order.lines.reduce((sum, line) => sum + Number(line.cogs_total), 0);
    for (const [code, side] of [["5101", "debit"], ["1201", "credit"]]) {
      assertDecimal(journal.lines.filter((line) => line.code === code && line.side === side)
        .reduce((sum, line) => sum + Number(line.amount), 0), cogs, `${label} journal ${code} == order COGS`);
    }
  }
  for (const productId of [...new Set(fixtures.map((fixture) => fixture.productId))]) {
    const invariant = state.fifo_1201_per_product.find((row) => row.product_id === productId);
    assert.ok(invariant, `${label} per-product FIFO/1201 row ${productId}`);
    const expectedValue = fixtures.filter((fixture) => fixture.productId === productId)
      .reduce((sum, fixture) => sum + (fixture.initial - fixture.successfulOrders) * 10, 0);
    assertDecimal(invariant.fifo_total_value, expectedValue, `${label} per-product FIFO value ${productId}`);
    assertDecimal(invariant.account_1201_balance, expectedValue, `${label} per-product journal-backed 1201 ${productId}`);
    assertDecimal(invariant.difference, 0, `${label} per-product FIFO/1201 difference ${productId}`);
  }
  assertDecimal(state.fifo_1201.difference, 0, `${label} global FIFO/1201 difference`);
}

async function purchaseProduct({ token, supplierId, warehouseId, productId, label, quantity }) {
  await apiExpected("POST", "/api/v1/purchasing/purchase-orders", {
    token, idempotencyKey: `e2e-${label}-purchase-${runId}`,
    body: {
      supplier_id: supplierId, warehouse_id: warehouseId, currency: "HKD", paid_method: "payable",
      lines: [{ product_id: productId, quantity: `${quantity}.0000`, unit_cost: "10.0000" }],
    },
  }, [201]);
}
async function createProductWithPurchase({ token, supplierId, setupResult, cashAccountId, label, quantity,
  warehouseId = setupResult.warehouse.id }) {
  productSequence += 1;
  const product = (await apiExpected("POST", "/api/v1/catalog/products", {
    token, body: {
      sku: `E2E-${label}-${runId}`, barcode: `488${String(Date.now()).slice(-8)}${String(productSequence).padStart(3, "0")}`,
      name: `E2E ${label} 並發商品`, price: "25.0000", currency: "HKD", unit: "件", custom_fields: {},
    },
  }, [201])).body;
  await purchaseProduct({ token, supplierId, warehouseId, productId: product.id, label, quantity });
  return { product, input: posInput({ storeId: setupResult.store.id, warehouseId, productId: product.id, cashAccountId }) };
}
function dayCloseSums(entries) {
  return entries.items.reduce((acc, entry) => {
    for (const key of ["gross_sales", "discount_total", "refund_total", "net_income"]) acc[key] += Number(entry[key]);
    acc.sale_count += entry.sale_count;
    acc.return_count += entry.return_count;
    return acc;
  }, { gross_sales: 0, discount_total: 0, refund_total: 0, net_income: 0, sale_count: 0, return_count: 0 });
}

function assertDayCloseInternalConsistency(kind, body, label) {
  const rows = kind === "day_close_entries" ? body.items : [body];
  if (kind === "day_close_entries") assert.equal(body.total, body.items.length, `${label} page total equals returned item count`);
  for (const [index, row] of rows.entries()) {
    assertDecimal(row.net_income, Number(row.gross_sales) - Number(row.discount_total) - Number(row.refund_total),
      `${label} row ${index + 1} net=gross-discount-refund`);
    assert.ok(row.sale_count >= 0 && row.return_count >= 0, `${label} row ${index + 1} nonnegative counts`);
    if (kind === "day_close") {
      assertDecimal(row.gross_profit, Number(row.net_income) - Number(row.cogs_total), `${label} gross profit=net-COGS`);
      for (const payment of row.payments) assertDecimal(payment.net_received, Number(payment.gross_received) - Number(payment.refunded),
        `${label} payment ${payment.account_code} net=received-refunded`);
    }
  }
}

async function main() {
  preflight();
  const admin = new URL(adminRaw);
  const databaseUrl = new URL(adminRaw);
  databaseUrl.pathname = `/${dbName}`;
  assert.equal(psql("postgres", `select count(*) from pg_database where datname='${dbName}';`), "0", "one-time DB already exists");
  psql("postgres", `create database "${dbName}";`);
  databaseCreated = true;
  log(`DB_CREATE name=${dbName} live_db_used=false`);

  const eeLicense = issueE2ELicense();
  startChild("lt-server", evidence.server_binary, [], {
    cwd: root,
    env: {
      ...process.env,
      DATABASE_URL: databaseUrl.toString(), LT_MIGRATE_DATABASE_URL: databaseUrl.toString(),
      LT_BIND_ADDR: `127.0.0.1:${apiPort}`,
      LT_JWT_SECRET: "e2e-concurrency-jwt-secret-0123456789abcdef0123456789",
      LT_AUDIT_HMAC_SECRET: "e2e-concurrency-audit-attestation-secret",
      LT_EE_LICENSE: eeLicense.license, LT_EE_LICENSE_PUBLIC_KEY: eeLicense.publicKey,
      RUST_LOG: "info,lt_api=debug,lt_inventory=debug,lt_pos=debug", TZ: "Asia/Hong_Kong",
    },
  }, `lt-server-${runId}.log`);
  await waitHttp(`${apiOrigin}/health`, "lt-server", children[0]);

  const setup = (await apiExpected("POST", "/api/v1/setup", { body: {
    company_name: "E2E Concurrency Retail Ltd.", base_currency: "HKD", admin_name: "E2E Concurrency Admin",
    admin_email: "e2e-concurrency@lemon.test", admin_password: "E2E-C-Str0ng-Passw0rd!2026",
    store_name: "E2E 並發門店", store_code: "E2E-C-S01", warehouse_name: "E2E 並發倉", warehouse_code: "E2E-C-WH01",
  } }, [201])).body.result;
  const login = await apiExpected("POST", "/api/v1/auth/login", { body: {
    email: "e2e-concurrency@lemon.test", password: "E2E-C-Str0ng-Passw0rd!2026",
  } }, [200]);
  const token = login.body.token;
  const accounts = await apiExpected("GET", "/api/v1/accounting/accounts?page=1&per_page=100", { token }, [200]);
  const cashAccountId = accounts.body.items.find((account) => account.code === "1001").id;
  const supplier = (await apiExpected("POST", "/api/v1/purchasing/suppliers", { token, body: {
    code: `E2E-C-SUP-${runId}`, name: "E2E 並發供應商", contact_name: "E2E", phone: "12345678", payment_terms: "NET30",
  } }, [201])).body;
  const range = {
    from: new Date(startedAt - 60000).toISOString(),
    to: new Date(Date.now() + 3600000).toISOString(),
  };
  const dayQuery = new URLSearchParams({ store_id: setup.store.id, occurred_from: range.from, occurred_to: range.to }).toString();

  for (const scenario of [
    { label: "C1", initial: 1, successes: 1 },
    { label: "C2", initial: 3, successes: 3 },
  ].filter((scenario) => !onlyScenario || scenario.label === onlyScenario)) {
    // Given 真採購收貨建立 FIFO 與 1201；When 六個唯一 key 同時 direct checkout；Then 只有庫存數成功。
    const { product, input } = await createProductWithPurchase({ token, supplierId: supplier.id, setupResult: setup, cashAccountId,
      label: scenario.label, quantity: scenario.initial });
    const responses = await Promise.all(Array.from({ length: 6 }, (_, index) =>
      api("POST", "/api/v1/pos/checkout", { token, body: input, idempotencyKey: `e2e-${scenario.label}-${runId}-${index}` })));
    assertNoServerFailure(responses, scenario.label);
    const successful = responses.filter((response) => response.status === 201);
    const rejected = responses.filter((response) => response.status !== 201);
    assert.equal(successful.length, scenario.successes, `${scenario.label} exact successful checkout count`);
    assert.equal(rejected.length, 6 - scenario.successes, `${scenario.label} exact graceful rejection count`);
    for (const response of rejected) {
      assert.equal(response.status, 409, `${scenario.label} rejection HTTP status`);
      assert.equal(response.body?.code, "INV_INSUFFICIENT_STOCK", `${scenario.label} rejection business code`);
    }
    const sql = stateSql(product.id);
    const state = dbJson(sql);
    assertScenarioState(scenario.label, product.id, state, { ...scenario, requests: responses });
    const responseEvidence = responses.map(compactResponse);
    evidence.steps[scenario.label] = { product_id: product.id, initial: scenario.initial,
      expected_successes: scenario.successes, responses: responseEvidence, sql, db: state };
    log(`${scenario.label}_RESPONSES ${JSON.stringify(responseEvidence)}`);
    log(`${scenario.label}_DB_ASSERT ${JSON.stringify(state)}`);
    log(`${scenario.label}_PASS success=${successful.length} rejected=${rejected.length} stock=${state.balance} fifo_remaining=${state.fifo_remaining_qty} journals=${state.journals.length} sale_ledger=${state.stock_ledger.filter((line) => line.movement_type === "pos_sale").length} fifo_1201_difference=${state.fifo_1201.difference}`);
  }

  // C3：Given 一張 pending；When 同 order+key 六次同時結帳；Then 六個 201 全 replay 同一單，帳本只有一份。
  if (!onlyScenario || onlyScenario === "C3") {
  const c3Fixture = await createProductWithPurchase({ token, supplierId: supplier.id, setupResult: setup, cashAccountId, label: "C3", quantity: 1 });
  const c3Key = `e2e-C3-pending-${runId}`;
  const pending = (await apiExpected("POST", "/api/v1/pos/orders", {
    token, body: c3Fixture.input, idempotencyKey: c3Key,
  }, [201])).body;
  assert.equal(pending.status, "pending");
  const c3Responses = await Promise.all(Array.from({ length: 6 }, () =>
    api("POST", `/api/v1/pos/orders/${pending.id}/checkout`, { token, idempotencyKey: c3Key })));
  assertNoServerFailure(c3Responses, "C3");
  const c3Sql = stateSql(c3Fixture.product.id);
  const c3State = dbJson(c3Sql);
  assertScenarioState("C3", c3Fixture.product.id, c3State, { initial: 1, successes: 1, requests: c3Responses, idempotent: true });
  evidence.steps.C3 = { product_id: c3Fixture.product.id, order_id: pending.id, initial: 1, expected_successes: 1,
    responses: c3Responses.map(compactResponse), sql: c3Sql, db: c3State };
  log(`C3_RESPONSES ${JSON.stringify(c3Responses.map(compactResponse))}`);
  log(`C3_DB_ASSERT ${JSON.stringify(c3State)}`);
  log(`C3_PASS http_201=6 unique_order=1 unique_journal=1 sale_ledger=1 stock=${c3State.balance} fifo_1201_difference=${c3State.fifo_1201.difference}`);

  }

  // C4：Given 兩件庫存；When 12 個唯讀查詢與一次 checkout 同時；Then 全 200/201、TB 借貸平，靜止後日結總數=明細。
  if (!onlyScenario || onlyScenario === "C4") {
  const c4Fixture = await createProductWithPurchase({ token, supplierId: supplier.id, setupResult: setup, cashAccountId, label: "C4", quantity: 2 });
  const c4Calls = [
    ...Array.from({ length: 4 }, () => ({ kind: "day_close", promise: api("GET", `/api/v1/pos/day-close?${dayQuery}`, { token }) })),
    ...Array.from({ length: 4 }, () => ({ kind: "day_close_entries", promise: api("GET", `/api/v1/pos/day-close/entries?${dayQuery}&page=1&per_page=100`, { token }) })),
    ...Array.from({ length: 4 }, () => ({ kind: "trial_balance", promise: api("GET", "/api/v1/accounting/trial-balance", { token }) })),
    { kind: "concurrent_write", promise: api("POST", "/api/v1/pos/checkout", { token, body: c4Fixture.input, idempotencyKey: `e2e-C4-write-${runId}` }) },
  ];
  const c4Responses = await Promise.all(c4Calls.map(async ({ kind, promise }, index) => ({ kind, response: await promise, index: index + 1 })));
  const rawC4Responses = c4Responses.map(({ response }) => response);
  assertNoServerFailure(rawC4Responses, "C4");
  for (const { kind, response } of c4Responses) {
    assert.equal(response.status, kind === "concurrent_write" ? 201 : 200, `C4 ${kind} status`);
    if (kind === "trial_balance") assertDecimal(response.body.total_debit, response.body.total_credit, "C4 concurrent trial balance debit=credit");
    if (kind === "day_close" || kind === "day_close_entries") assertDayCloseInternalConsistency(kind, response.body, `C4 concurrent ${kind} #${response.request ?? "response"}`);
    if (kind === "concurrent_write") {
      assertDecimal(response.body.total, response.body.lines.reduce((sum, line) => sum + Number(line.line_total), 0), "C4 write total=sum(lines)");
      assertDecimal(response.body.total, Number(response.body.subtotal) - Number(response.body.discount_total) + Number(response.body.tax_total) + Number(response.body.shipping_total),
        "C4 write total=subtotal-discount+tax+shipping");
    }
  }
  const stableSummary = await apiExpected("GET", `/api/v1/pos/day-close?${dayQuery}`, { token }, [200]);
  const stableEntries = await apiExpected("GET", `/api/v1/pos/day-close/entries?${dayQuery}&page=1&per_page=100`, { token }, [200]);
  const stableTrial = await apiExpected("GET", "/api/v1/accounting/trial-balance", { token }, [200]);
  const detailSums = dayCloseSums(stableEntries.body);
  for (const key of ["gross_sales", "discount_total", "refund_total", "net_income", "sale_count", "return_count"]) {
    assertDecimal(stableSummary.body[key], detailSums[key], `C4 stable day-close ${key}=sum(entries)`);
  }
  assert.equal(stableSummary.body.sale_count, 6, "C4 all six successful scenario sales appear once");
  assertDecimal(stableSummary.body.gross_sales, 150, "C4 stable gross sales");
  assertDecimal(stableSummary.body.cogs_total, 60, "C4 stable COGS");
  assertDecimal(stableTrial.body.total_debit, stableTrial.body.total_credit, "C4 stable trial balance debit=credit");
  const c4Sql = stateSql(c4Fixture.product.id);
  const c4State = dbJson(c4Sql);
  assertScenarioState("C4", c4Fixture.product.id, c4State, { initial: 2, successes: 1, requests: [c4Responses.at(-1).response] });
  assertDecimal(stableTrial.body.items.find((item) => item.code === "1201").closing_balance,
    c4State.fifo_1201.fifo_total_value, "C4 trial-balance 1201 closing == FIFO total value");
  evidence.steps.C4 = { product_id: c4Fixture.product.id, initial: 2, expected_successes: 1,
    responses: c4Responses.map(({ kind, response, index }) => ({ kind, request: index, ...compactResponse(response, index - 1) })),
    sql: c4Sql, db: c4State, stable_day_close: { summary_http: stableSummary.status, entries_http: stableEntries.status,
      summary: stableSummary.body, detail_sums: detailSums },
    stable_trial_balance: { http: stableTrial.status, total_debit: stableTrial.body.total_debit,
      total_credit: stableTrial.body.total_credit, account_1201: stableTrial.body.items.find((item) => item.code === "1201") } };
  log(`C4_RESPONSES ${JSON.stringify(evidence.steps.C4.responses)}`);
  log(`C4_DB_ASSERT ${JSON.stringify(c4State)}`);
  log(`C4_STABLE_ASSERT sale_count=${stableSummary.body.sale_count} gross=${stableSummary.body.gross_sales} cogs=${stableSummary.body.cogs_total} summary_equals_details=true trial_debit=${stableTrial.body.total_debit} trial_credit=${stableTrial.body.total_credit}`);
  log("C4_PASS concurrent_reads=12 concurrent_writes=1 unexpected_5xx=0 deadlock=0 response_internal_consistency=true summary_equals_details=true fifo_1201_difference=0.0000");
  }

  if (!onlyScenario || onlyScenario === "C5") {
    await runLockOrderScenario({ label: "C5", token, supplierId: supplier.id, setupResult: setup, cashAccountId, crossWarehouse: false });
  }
  if (!onlyScenario || onlyScenario === "C6") {
    await runLockOrderScenario({ label: "C6", token, supplierId: supplier.id, setupResult: setup, cashAccountId, crossWarehouse: true });
  }
  if (!onlyScenario) {
    await runInsufficientAtomicityScenario({ token, supplierId: supplier.id, setupResult: setup, cashAccountId });
    await runFreshIdempotencyScenario({ token, supplierId: supplier.id, setupResult: setup, cashAccountId });
    await runHighContentionScenario({ token, supplierId: supplier.id, setupResult: setup, cashAccountId });
  }
}

async function runLockOrderScenario({ label, token, supplierId, setupResult, cashAccountId, crossWarehouse }) {
  // Given 兩張多行購物車以相反商品順序送出（C6 再跨兩倉）；When 同時結帳；Then M04 升序鎖避免 deadlock 且雙單完整。
  const warehouseIds = [setupResult.warehouse.id];
  if (crossWarehouse) {
    const warehouse2 = (await apiExpected("POST", "/api/v1/identity/warehouses", { token, body: {
      store_id: setupResult.store.id, code: `E2E-C6-WH02-${runId}`, name: "E2E C6 跨倉二倉",
      is_default: false, allow_negative_stock: false,
    } }, [201])).body;
    warehouseIds.push(warehouse2.id);
  }
  const products = [];
  for (const suffix of ["P1", "P2"]) {
    const fixture = await createProductWithPurchase({ token, supplierId, setupResult, cashAccountId,
      label: `${label}-${suffix}-W1`, quantity: 2, warehouseId: warehouseIds[0] });
    if (crossWarehouse) await purchaseProduct({ token, supplierId, warehouseId: warehouseIds[1], productId: fixture.product.id,
      label: `${label}-${suffix}-W2`, quantity: 2 });
    products.push(fixture.product);
  }
  const fixtures = warehouseIds.flatMap((warehouseId) => products.map((product) => ({
    warehouseId, productId: product.id, initial: 2, successfulOrders: 2,
  })));
  const checkoutWarehouses = crossWarehouse
    ? warehouseIds.flatMap((warehouseId) => [warehouseId, warehouseId])
    : [warehouseIds[0], warehouseIds[0]];
  const inputs = checkoutWarehouses.map((warehouseId, index) => posLinesInput({
    storeId: setupResult.store.id, warehouseId, cashAccountId,
    lines: (index % 2 === 0 ? products : [...products].reverse()).map((product) => ({ productId: product.id })),
  }));
  assert.deepEqual(inputs[0].lines.map((line) => line.product_id), [...inputs[1].lines.map((line) => line.product_id)].reverse(),
    `${label} cart line order must be exact opposites`);
  const responses = await Promise.all(inputs.map((input, index) =>
    api("POST", "/api/v1/pos/checkout", { token, body: input, idempotencyKey: `e2e-${label}-${runId}-${index}` })));
  assertNoServerFailure(responses, label);
  assert.ok(responses.every((response) => response.status === 201), `${label} all multi-line cross-checkout contenders must succeed: ${responses.map((response) => response.text).join(" | ")}`);
  const sql = scenarioStateSql(products.map((product) => product.id));
  const state = dbJson(sql);
  assertMultiScenarioState(label, state, fixtures, { expectedOrders: inputs.length });
  evidence.steps[label] = {
    warehouse_ids: warehouseIds, product_ids: products.map((product) => product.id),
    request_line_order: inputs.map((input) => input.lines.map((line) => line.product_id)),
    fixtures, responses: responses.map(compactResponse), sql, db: state,
  };
  log(`${label}_RESPONSES ${JSON.stringify(responses.map(compactResponse))}`);
  log(`${label}_DB_ASSERT ${JSON.stringify(state)}`);
  log(`${label}_PASS no_deadlock=true successful_orders=${inputs.length} reversed_multi_line=true cross_warehouse=${crossWarehouse} fifo_1201_per_product_difference=0.0000`);
}

async function runInsufficientAtomicityScenario({ token, supplierId, setupResult, cashAccountId }) {
  // Given 一行有貨、另一行唔夠；When 兩張多行單並發；Then 兩個都係業務 409，且前後 DB 完全相同。
  const fixtures = [];
  for (const [suffix, quantity] of [["P1", 2], ["P2", 1]]) {
    const { product } = await createProductWithPurchase({ token, supplierId, setupResult, cashAccountId,
      label: `C7-${suffix}`, quantity });
    fixtures.push({ product, warehouseId: setupResult.warehouse.id, initial: quantity });
  }
  const linesFor = (reverse) => (reverse ? [...fixtures].reverse() : fixtures).map((fixture) => ({
    productId: fixture.product.id, quantity: fixture.initial === 1 ? "2.0000" : "1.0000",
  }));
  const inputs = [false, true].map((reverse) => posLinesInput({
    storeId: setupResult.store.id, warehouseId: setupResult.warehouse.id, cashAccountId, lines: linesFor(reverse),
  }));
  const sql = scenarioStateSql(fixtures.map((fixture) => fixture.product.id));
  const before = dbJson(sql);
  const responses = await Promise.all(inputs.map((input, index) =>
    api("POST", "/api/v1/pos/checkout", { token, body: input, idempotencyKey: `e2e-C7-${runId}-${index}` })));
  assertNoServerFailure(responses, "C7");
  for (const response of responses) {
    assert.equal(response.status, 409, `C7 insufficient line must be business conflict, not 500: ${response.text}`);
    assert.equal(response.body?.code, "INV_INSUFFICIENT_STOCK", "C7 insufficient business code");
  }
  const after = dbJson(sql);
  assert.deepEqual(after, before, "C7 failed multi-line checkout must be atomic: stock/FIFO/orders/journals/ledger/1201 all unchanged");
  assertMultiScenarioState("C7", after, fixtures.map((fixture) => ({
    warehouseId: fixture.warehouseId, productId: fixture.product.id, initial: fixture.initial, successfulOrders: 0,
  })), { expectedOrders: 0 });
  evidence.steps.C7 = { fixtures: fixtures.map(({ product, warehouseId, initial }) => ({ product_id: product.id, warehouse_id: warehouseId, initial })),
    responses: responses.map(compactResponse), sql, before, after, atomic_before_equals_after: true };
  log(`C7_RESPONSES ${JSON.stringify(responses.map(compactResponse))}`);
  log(`C7_DB_ASSERT ${JSON.stringify(after)}`);
  log("C7_PASS business_http_409=2 http_500=0 atomic_before_equals_after=true partial_orders=0 partial_journals=0");
}

async function runFreshIdempotencyScenario({ token, supplierId, setupResult, cashAccountId }) {
  // C8/F-04：由零開始，同一 key 六個 direct checkout 同時建立＋結帳；Then replay 只有一單一分錄一 ledger。
  const fixture = await createProductWithPurchase({ token, supplierId, setupResult, cashAccountId, label: "C8", quantity: 1 });
  const key = `e2e-C8-fresh-${runId}`;
  const responses = await Promise.all(Array.from({ length: 6 }, () =>
    api("POST", "/api/v1/pos/checkout", { token, body: fixture.input, idempotencyKey: key })));
  assertNoServerFailure(responses, "C8");
  const sql = stateSql(fixture.product.id);
  const state = dbJson(sql);
  assertScenarioState("C8", fixture.product.id, state, { initial: 1, successes: 1, requests: responses, idempotent: true });
  evidence.steps.C8 = { product_id: fixture.product.id, fresh_checkout_without_pending: true, idempotency_key_reused: 6,
    responses: responses.map(compactResponse), sql, db: state };
  log(`C8_RESPONSES ${JSON.stringify(responses.map(compactResponse))}`);
  log(`C8_DB_ASSERT ${JSON.stringify(state)}`);
  log(`C8_PASS fresh_same_key_http_201=6 orders=${state.orders.length} journals=${state.journals.length} sale_ledger=${state.stock_ledger.filter((line) => line.movement_type === "pos_sale").length} stock=${state.balance}`);
}

async function runHighContentionScenario({ token, supplierId, setupResult, cashAccountId }) {
  // C9/F-07：30 條唯一 key 同時結帳，並以本 run 的 psql 持鎖 1 秒，真實製造 lock queue。
  const fixture = await createProductWithPurchase({ token, supplierId, setupResult, cashAccountId, label: "C9", quantity: 30 });
  const admin = new URL(adminRaw);
  const holder = startChild("c9-lock-holder", "docker", ["exec", container, "psql", "-U", decodeURIComponent(admin.username),
    "-d", dbName, "-v", "ON_ERROR_STOP=1", "-c",
    `/* c9-lock-hold-${runId} */ begin; select quantity from warehouse_stock_balances where warehouse_id='${setupResult.warehouse.id}' and product_id='${fixture.product.id}' for update; select pg_sleep(1); commit;`],
    { cwd: root, env: process.env }, `c9-lock-holder-${runId}.log`);
  await waitFor(() => Number(psql("postgres", `select count(*) from pg_stat_activity where datname='${dbName}' and query like '%c9-lock-hold-${runId}%'`)) === 1,
    "C9 lock-holder transaction", 5000, 50);
  const calls = Array.from({ length: 30 }, (_, index) =>
    api("POST", "/api/v1/pos/checkout", { token, body: fixture.input, idempotencyKey: `e2e-C9-${runId}-${index}` }));
  await new Promise((resolveWait) => setTimeout(resolveWait, 150));
  const observedLockWaiters = Number(psql("postgres", `select count(*) from pg_stat_activity where datname='${dbName}' and wait_event_type='Lock'`));
  assert.ok(observedLockWaiters > 0, "C9 must observe real lock waiting while the fixture holds the stock row");
  const responses = await Promise.all(calls);
  const holderExit = await holder.exitPromise;
  assert.equal(holderExit.code, 0, "C9 lock-holder must commit and release normally");
  assertNoServerFailure(responses, "C9");
  assert.ok(responses.every((response) => response.status === 201), "C9 all 30 sufficiently stocked checkouts succeed without lock_timeout/deadlock");
  const sql = stateSql(fixture.product.id);
  const state = dbJson(sql);
  assertScenarioState("C9", fixture.product.id, state, { initial: 30, successes: 30, requests: responses });
  evidence.steps.C9 = { product_id: fixture.product.id, concurrency: 30, observed_lock_waiters: observedLockWaiters,
    responses: responses.map(compactResponse), sql, db: state };
  log(`C9_RESPONSES ${JSON.stringify(responses.map(compactResponse))}`);
  log(`C9_DB_ASSERT ${JSON.stringify(state)}`);
  log(`C9_PASS concurrency=30 http_201=30 observed_lock_waiters=${observedLockWaiters} lock_timeout=0 deadlock=0 orders=30 journals=30 sale_ledger=30 stock=${state.balance}`);
}

async function cleanup() {
  const problems = [];
  for (const child of [...children].reverse()) {
    try { await stopChild(child); } catch (error) { problems.push(`${child.name}: ${error.message}`); }
  }
  if (databaseCreated) {
    try {
      psql("postgres", `drop database if exists "${dbName}" with (force);`);
      assert.equal(psql("postgres", `select count(*) from pg_database where datname='${dbName}';`), "0", "drop DB verification");
      databaseCreated = false;
      log(`DB_DROP name=${dbName} verified=true`);
    } catch (error) { problems.push(`drop DB: ${error.message}`); }
  }
  let residualProcesses = null;
  let orphanResult = null;
  let portStates = null;
  let idle = "unknown";
  let e2eDatabases = "unknown";
  let residualRoles = "unknown";
  try {
    orphanResult = await reapOrphanedChromes({ profileRoot: chromeProfileRoot, startedAt });
    if (orphanResult.orphans) problems.push(`current-run orphan Chrome detected: ${orphanResult.detectedPids.join(",")}`);
  } catch (error) { problems.push(`orphan Chrome inspection: ${error.message}`); }
  try {
    residualProcesses = findResidualProcesses(children.map(({ name, child }) => ({ name, pid: child.pid, pgid: child.pid })));
  } catch (error) { problems.push(`process inspection: ${error.message}`); }
  try { portStates = await scanPorts([apiPort]); } catch (error) { problems.push(`port inspection: ${error.message}`); }
  try { idle = psql("postgres", "select count(*) from pg_stat_activity where state='idle in transaction';"); }
  catch (error) { problems.push(`idle transaction inspection: ${error.message}`); }
  try { e2eDatabases = psql("postgres", "select count(*) from pg_database where datname like 'lemon_e2e_%';"); }
  catch (error) { problems.push(`E2E database inspection: ${error.message}`); }
  try { residualRoles = psql("postgres", "select count(*) from pg_roles where rolname like 'lt_e2e_%' or rolname like 'e2e_%';"); }
  catch (error) { problems.push(`E2E role inspection: ${error.message}`); }
  const occupiedPorts = portStates?.filter(({ status }) => status === "occupied") ?? [];
  const unknownPorts = portStates?.filter(({ status }) => status === "unknown") ?? [];
  if (residualProcesses?.length) problems.push(`residual processes: ${residualProcesses.map(({ pid }) => pid).join(",")}`);
  if (occupiedPorts.length || unknownPorts.length || !portStates) problems.push("API port not verified free");
  if (!residualProcesses) problems.push("residual processes unknown");
  if (idle !== "0") problems.push(`idle in transaction=${idle}`);
  if (residualRoles !== "0") problems.push(`E2E roles=${residualRoles}`);
  // 其他 Orca run 可能共用同一個 PostgreSQL container；只強制自己 DB 已 drop，global count 作外部觀察，避免跨 run flaky。
  if (databaseCreated) problems.push(`database ${dbName} not dropped`);
  log(`ORPHAN_ASSERT orphans=${orphanResult?.orphans ?? "unknown"} killed=${orphanResult?.killed ?? "unknown"} remaining=${orphanResult?.remaining ?? "unknown"} browser_launched=false scope=current_run`);
  log(`CLEANUP_ASSERT residual_processes=${residualProcesses?.length ?? "unknown"} occupied_ports=${occupiedPorts.length} unknown_ports=${unknownPorts.length} idle_in_transaction=${idle} residual_roles=${residualRoles} database_dropped=${!databaseCreated} external_lemon_e2e_databases_observed=${e2eDatabases}`);
  evidence.cleanup = { orphan_chrome: orphanResult, residual_processes: residualProcesses?.length ?? null,
    occupied_ports: occupiedPorts.length, unknown_ports: unknownPorts.length, idle_in_transaction: idle,
    lemon_e2e_databases_observed: e2eDatabases, residual_roles: residualRoles, database_dropped: !databaseCreated };
  if (problems.length) fail(`cleanup failed: ${problems.join("; ")}`);
}

try {
  await main();
} catch (error) {
  process.exitCode = 1;
  log(`E2E_CONCURRENCY_FAIL ${redact(error.stack ?? error.message)}`);
  for (const child of children) if (!child.exited) log(`PROCESS_DIAGNOSTIC ${child.name}\n${tail(child.path)}`);
} finally {
  try { await cleanup(); } catch (error) {
    process.exitCode = 1;
    log(`E2E_CONCURRENCY_CLEANUP_FAIL ${redact(error.stack ?? error.message)}`);
  }
}
evidence.duration_ms = Date.now() - startedAt;
const evidenceFile = join(artifactDir, `evidence-${runId}.json`);
writeFileSync(evidenceFile, JSON.stringify(evidence, null, 2));
if (!process.exitCode) log(`E2E_CONCURRENCY_PASS duration_ms=${evidence.duration_ms} evidence=${evidenceFile}`);
else log(`E2E_CONCURRENCY_EXIT code=${process.exitCode} duration_ms=${evidence.duration_ms} evidence=${evidenceFile}`);
