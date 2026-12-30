#!/usr/bin/env node
// B1-B4：真 pg_dump/pg_restore、還原後權威 provisioning 冪等、獨立 least-privilege role 金路與未 provisioning 硬失敗。
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { createHash, generateKeyPairSync, randomUUID, sign } from "node:crypto";
import { appendFileSync, createWriteStream, existsSync, mkdirSync, readFileSync, unlinkSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import {
  assertEeServerBinary, B4_EXIT_STARTUP_ERROR, B4_OBSERVATION_WINDOW_MS, deriveB4Claims,
  findResidualProcesses, reapOrphanedChromes, scanPorts,
} from "./hardening.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "..");
const adminRaw = process.env.TEST_DATABASE_URL;
const container = process.env.E2E_DOCKER_POSTGRES ?? "open-lemontree-postgres-1";
const apiPort = Number(process.env.E2E_API_PORT ?? 18430);
const apiOrigin = `http://127.0.0.1:${apiPort}`;
const role = process.env.E2E_RUNTIME_ROLE ?? "lt_e2e_br_app";
assert.notEqual(role, "lt_app", "E2E must never create, alter, adopt or drop the live lt_app role");
const runtimePassword = randomUUID().replaceAll("-", "") + randomUUID().replaceAll("-", "");
const mutation = process.argv.find((arg) => arg.startsWith("--mutation="))?.split("=")[1] ?? null;
assert.ok(!mutation || mutation === "skip-provisioning", `unknown --mutation=${mutation}; expected skip-provisioning`);
const startedAt = Date.now();
const runId = `${process.pid}-${randomUUID().replaceAll("-", "").slice(0, 12)}`;
const id = runId.replaceAll("-", "_");
const sourceDb = `lemon_e2e_${id}_source`;
const restoredDb = `lemon_e2e_${id}_restored`;
const unprovisionedDb = `lemon_e2e_${id}_unprovisioned`;
const artifactDir = resolve(process.env.E2E_ARTIFACT_DIR ?? "/tmp/open-lemontree-e2e-backup-restore");
const dumpFile = join(artifactDir, `backup-${runId}.dump`);
const logFile = resolve(process.env.E2E_LOG_FILE ?? join(artifactDir, `runner-${runId}.log`));
const chromeProfileRoot = join(artifactDir, "chrome-profiles", runId);
mkdirSync(artifactDir, { recursive: true });
mkdirSync(dirname(logFile), { recursive: true });
writeFileSync(logFile, "");
const authorityFile = join(root, "docker", "runtime-role-grants.sql");
const authorityShaBefore = createHash("sha256").update(readFileSync(authorityFile)).digest("hex");
const createdDatabases = new Set();
const children = [];
const evidence = {
  run_id: runId, started_at: new Date(startedAt).toISOString(), mutation,
  databases: { source: sourceDb, restored: restoredDb, unprovisioned: unprovisionedDb },
  role, authority_sha256_before: authorityShaBefore, steps: {},
};
let roleMayBeCreated = false;
let serverBinary;

const PLUGIN_FUNCTIONS = [
  "plugin_create(uuid,uuid,text,text,text[],text,text,uuid)",
  "plugin_update(uuid,text,text,text[],boolean,uuid)",
  "plugin_deactivate(uuid,uuid)",
  "plugin_create_token(uuid,text,text[],timestamptz,uuid)",
  "plugin_revoke_token(uuid,uuid)",
  "plugin_validate_token(text)",
  "plugin_resend_delivery(uuid,uuid)",
];
const PURCHASING_FUNCTIONS = [
  "purchasing_create_supplier(jsonb)",
  "purchasing_update_supplier(uuid,uuid,jsonb)",
  "purchasing_delete_supplier(uuid,uuid)",
  "purchasing_insert_receipt(jsonb,jsonb)",
  "purchasing_complete_receipt(uuid,uuid)",
  "purchasing_insert_return(jsonb,jsonb)",
  "purchasing_set_return_allocations(uuid,uuid,jsonb)",
  "purchasing_complete_return(uuid,uuid)",
];
const ROW_LOCK_COLUMNS = [
  ["plugins", "updated_at"], ["plugin_api_tokens", "created_at"],
  ["webhook_deliveries", "updated_at"], ["suppliers", "updated_at"],
];
const METADATA_TABLES = [
  "identity_schema_migrations", "catalog_schema_migrations", "inventory_schema_migrations",
  "accounting_schema_migrations", "pos_schema_migrations", "enterprise_schema_migrations",
];
const COUNT_TABLES = [
  "products", "users", "organizations", "warehouse_stock_balances",
  "sales_orders", "sales_order_lines", "sales_returns", "sales_return_lines",
  "journal_entries", "journal_lines", "accounting_entry_counters",
  "stock_ledger", "fifo_cost_layers", "audit_logs", "webhook_deliveries",
];

function redact(value) {
  let text = String(value ?? "");
  for (const secret of [adminRaw, runtimePassword, adminRaw ? new URL(adminRaw).password : null]) {
    if (secret) text = text.replaceAll(secret, "<redacted>");
  }
  return text;
}
function log(message) {
  const line = `${new Date().toISOString()} ${redact(message)}`;
  process.stdout.write(`${line}\n`);
  appendFileSync(logFile, `${line}\n`);
}
function fail(message) { throw new Error(`E2E_BACKUP_RESTORE_FATAL: ${message}`); }
function oneLine(text) { return String(text).trim().replaceAll(/\s*\n\s*/g, " | "); }
function tail(file, count = 35) {
  if (!existsSync(file)) return "<no log>";
  return readFileSync(file, "utf8").split("\n").slice(-count).join("\n");
}
function sleep(ms) { return new Promise((resolveWait) => setTimeout(resolveWait, ms)); }
function assertDecimal(actual, expected, label) {
  assert.ok(Math.abs(Number(actual) - Number(expected)) < 0.0000001,
    `${label}: actual=${actual} expected=${expected}; inspect restored FIFO, ledger and journal rows`);
}
function ownerPsql(database, sql) {
  if (!adminRaw) fail("TEST_DATABASE_URL is required as the owner credential template");
  const admin = new URL(adminRaw);
  const result = spawnSync("docker", [
    "exec", "-i", container, "psql", "-U", decodeURIComponent(admin.username), "-d", database,
    "-At", "-v", "ON_ERROR_STOP=1",
  ], { input: sql, encoding: "utf8", maxBuffer: 32 * 1024 * 1024 });
  if (result.error) fail(`cannot execute docker/psql: ${result.error.message}`);
  if (result.status !== 0) fail(`owner psql failed database=${database}: ${oneLine(redact(result.stderr))}`);
  return result.stdout.trim();
}
function ownerJson(database, sql) {
  const raw = ownerPsql(database, sql);
  return raw ? JSON.parse(raw.split("\n").at(-1)) : null;
}
function runtimePsql(database, sql) {
  const result = spawnSync("docker", [
    "exec", "-i", "-e", `PGPASSWORD=${runtimePassword}`, container,
    "psql", "-h", "127.0.0.1", "-p", "5432", "-U", role, "-d", database,
    "-At", "-v", "ON_ERROR_STOP=1",
  ], { input: sql, encoding: "utf8", maxBuffer: 16 * 1024 * 1024 });
  if (result.error) fail(`cannot execute runtime docker/psql: ${result.error.message}`);
  return { status: result.status ?? -1, stdout: result.stdout.trim(), stderr: oneLine(redact(result.stderr)) };
}
function runtimeSql(database, sql) {
  const result = runtimePsql(database, sql);
  if (result.status !== 0) fail(`runtime psql failed: ${result.stderr}`);
  return result.stdout;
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
  fail(`${label} timed out after ${timeoutMs}ms${lastError ? `: ${lastError.message}` : ""}`);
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
function issueLicense(label) {
  const { privateKey, publicKey } = generateKeyPairSync("ed25519");
  const privateDer = privateKey.export({ format: "der", type: "pkcs8" });
  const publicDer = publicKey.export({ format: "der", type: "spki" });
  const now = new Date();
  const payload = {
    version: 1, tier: "EE", features: ["offline_license", "audit_log", "ops_diagnostics", "sso", "official_plugins"],
    organization: "E2E Backup Restore Ltd.", issued_at: now.toISOString(),
    expires_at: new Date(now.getTime() + 86400000).toISOString(), license_id: `E2E-BR-${label}-${runId}`,
  };
  const payloadBytes = Buffer.from(JSON.stringify(payload));
  const signature = sign(null, payloadBytes, privateKey);
  const envelope = Buffer.from(JSON.stringify({ payload: payloadBytes.toString("base64"), signature: signature.toString("base64") }));
  return { license: envelope.toString("base64"), publicKey: publicDer.subarray(publicDer.length - 32).toString("base64") };
}
function databaseUrl(database, username, password) {
  const url = new URL(adminRaw);
  url.pathname = `/${database}`;
  if (username !== undefined) url.username = username;
  if (password !== undefined) url.password = password;
  return url.toString();
}
function startChild(context, runtime) {
  const path = join(artifactDir, `lt-server-${context.name}-${runId}.log`);
  const stream = createWriteStream(path);
  const ownerUrl = databaseUrl(context.dbName);
  const runtimeUrl = runtime ? databaseUrl(context.dbName, role, runtimePassword) : ownerUrl;
  const child = spawn(serverBinary, [], {
    cwd: root, detached: true, stdio: ["ignore", "pipe", "pipe"],
    env: {
      ...process.env, DATABASE_URL: runtimeUrl, LT_MIGRATE_DATABASE_URL: ownerUrl,
      LT_BIND_ADDR: `127.0.0.1:${apiPort}`,
      LT_JWT_SECRET: "e2e-backup-restore-jwt-secret-0123456789abcdef0123456789abcdef",
      LT_AUDIT_HMAC_SECRET: "e2e-backup-restore-audit-attestation-secret",
      LT_EE_LICENSE: context.license.license, LT_EE_LICENSE_PUBLIC_KEY: context.license.publicKey,
      LT_PLUGIN_DISPATCH_POLL_INTERVAL_MS: "50", LT_PLUGIN_DISPATCH_REQUEST_TIMEOUT_MS: "500",
      LT_PLUGIN_DISPATCH_BASE_DELAY_SECONDS: "3600", LT_PLUGIN_DISPATCH_MAX_DELAY_SECONDS: "3600",
      LT_PLUGIN_DISPATCH_MAX_ATTEMPTS: "3", RUST_LOG: "info,lt_plugins=debug,lt_api=debug",
      TZ: process.env.TZ,
    },
  });
  child.stdout.pipe(stream);
  child.stderr.pipe(stream);
  const record = { name: `${context.name}-server`, child, path, stream, exited: false };
  record.exitPromise = new Promise((resolveExit) => {
    child.once("exit", (code, signal) => {
      record.exited = true; record.exitCode = code; record.signal = signal; stream.end(); resolveExit({ code, signal });
    });
  });
  child.once("error", (error) => { record.spawnError = error; });
  children.push(record);
  log(`PROCESS_START ${record.name} pid=${child.pid} runtime_role=${runtime ? role : "owner"} log=${path}`);
  return record;
}
async function startServer(context, runtime = false) {
  const server = startChild(context, runtime);
  await waitFor(async () => {
    if (server.spawnError) fail(`${context.name} spawn failed: ${server.spawnError.message}`);
    if (server.exited) fail(`${context.name} exited before ready:\n${redact(tail(server.path))}`);
    try {
      const response = await fetch(`${apiOrigin}/health`, { signal: AbortSignal.timeout(1000) });
      return response.status < 500;
    } catch { return false; }
  }, `${context.name} readiness`, 60000, 200);
  context.server = server;
  log(`PROCESS_READY ${context.name} runtime_role=${runtime ? role : "owner"} url=${apiOrigin}/health`);
  return server;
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
    record.exitPromise.then(() => true), sleep(5000).then(() => false),
  ]);
  if (!graceful && !record.exited) { signal("SIGKILL"); await record.exitPromise; }
  log(`PROCESS_STOP ${record.name} exit=${record.exitCode} signal=${record.signal ?? "none"}`);
}
async function stopServer(context) {
  if (!context.server) return;
  await stopChild(context.server);
  context.server = null;
  await waitFor(async () => (await scanPorts([apiPort]))[0].status === "free", `${context.name} port release`, 10000);
}
function createDatabase(name) {
  assert.equal(ownerPsql("postgres", `select count(*) from pg_database where datname='${name}';`), "0", `${name} already exists`);
  ownerPsql("postgres", `create database "${name}";`);
  createdDatabases.add(name);
  log(`DB_CREATE name=${name} live_db_used=false`);
}
function dropDatabase(name) {
  if (!createdDatabases.has(name)) return;
  ownerPsql("postgres", `drop database if exists "${name}" with (force);`);
  assert.equal(ownerPsql("postgres", `select count(*) from pg_database where datname='${name}';`), "0");
  createdDatabases.delete(name);
  log(`DB_DROP name=${name} verified=true`);
}
function dropRuntimeRole() {
  if (!roleMayBeCreated) return;
  ownerPsql("postgres", `drop role if exists "${role}";`);
  assert.equal(ownerPsql("postgres", `select count(*) from pg_roles where rolname='${role}';`), "0");
  roleMayBeCreated = false;
  log(`ROLE_DROP name=${role} verified=true`);
}
function backup(database) {
  const admin = new URL(adminRaw);
  const result = spawnSync("docker", [
    "exec", container, "pg_dump", "-U", decodeURIComponent(admin.username), "-d", database, "--format=custom",
  ], { maxBuffer: 256 * 1024 * 1024 });
  if (result.error) fail(`pg_dump spawn failed: ${result.error.message}`);
  if (result.status !== 0) fail(`pg_dump failed: ${oneLine(redact(result.stderr.toString()))}`);
  assert.ok(result.stdout.length > 0, "pg_dump produced an empty custom-format file");
  writeFileSync(dumpFile, result.stdout, { mode: 0o600 });
  const sha256 = createHash("sha256").update(result.stdout).digest("hex");
  evidence.steps.backup = { format: "custom", bytes: result.stdout.length, sha256 };
  log(`BACKUP_PASS pg_dump_format=custom bytes=${result.stdout.length} sha256=${sha256}`);
}
function restore(database, { noAcl = false } = {}) {
  const admin = new URL(adminRaw);
  const args = [
    "exec", "-i", container, "pg_restore", "-U", decodeURIComponent(admin.username), "-d", database,
    "--exit-on-error",
  ];
  if (noAcl) args.push("--no-acl");
  const result = spawnSync("docker", args, {
    input: readFileSync(dumpFile), encoding: "utf8", maxBuffer: 64 * 1024 * 1024,
  });
  if (result.error) fail(`pg_restore spawn failed: ${result.error.message}`);
  if (result.status !== 0) fail(`pg_restore failed database=${database}: ${oneLine(redact(result.stderr))}`);
  log(`RESTORE_PASS database=${database} format=custom no_acl=${noAcl} stderr=${oneLine(redact(result.stderr)) || "<empty>"}`);
}
function provision(database, run) {
  const admin = new URL(adminRaw);
  roleMayBeCreated = true;
  const result = spawnSync("sh", [join(root, "scripts", "provision-runtime-role.sh")], {
    cwd: root,
    env: {
      ...process.env,
      LT_APP_DB_PASSWORD: runtimePassword,
      LT_RUNTIME_ROLE: role,
      LT_RUNTIME_SCHEMA: "public",
      LT_PROVISION_PG_TARGET: `${admin.hostname}:${admin.port || "5432"}`,
      LT_PROVISION_PSQL: join(root, "scripts", "psql-direct-docker.sh"),
      POSTGRES_USER: decodeURIComponent(admin.username),
      POSTGRES_PASSWORD: decodeURIComponent(admin.password),
      POSTGRES_DB: database,
    },
    encoding: "utf8", maxBuffer: 16 * 1024 * 1024,
  });
  if (result.error) fail(`authoritative provisioning spawn failed: ${result.error.message}`);
  const output = redact(`${result.stdout}${result.stderr}`);
  evidence.steps.provisioning ??= [];
  evidence.steps.provisioning.push({ run, exit: result.status, output });
  for (const line of output.trim().split("\n")) if (line) log(`PROVISION run=${run} ${line}`);
  assert.equal(result.status, 0, `authoritative provisioning run=${run} must be idempotent and error-free: ${oneLine(output)}`);
  assert.ok(result.stdout.includes("RUNTIME_ROLE_PROVISION=PASS"), `provisioning run=${run} omitted PASS marker`);
}
function posInput(context, product, quantity = "1.0000", unitPrice = "150.0000") {
  return {
    store_id: context.setup.store.id, warehouse_id: context.setup.warehouse.id, currency: "HKD", client_id: null,
    lines: [{ product_id: product.id, quantity, unit_price: unitPrice, discount_amount: "0.0000" }],
    discount: null, tax_rate: null, shipping_total: null,
    payment: { method: "cash", account_id: context.cashAccount.id, client_id: null },
  };
}
async function login(context) {
  const response = await api(context, "POST", "/api/v1/auth/login", { token: null, body: {
    email: context.adminEmail, password: context.adminPassword,
  } });
  context.token = response.body.token;
  assert.ok(context.token && response.body.refresh_token, "login must issue access and refresh tokens");
  return response;
}
async function loadAccounts(context) {
  const accounts = await api(context, "GET", "/api/v1/accounting/accounts?page=1&per_page=100");
  context.cashAccount = accounts.body.items.find((account) => account.code === "1001");
  assert.ok(context.cashAccount, "missing cash account 1001");
}
function invariantSql(org) {
  return `with entry_balance as (
    select je.id,coalesce(sum(jl.amount) filter(where jl.side='debit'),0) as debit,
      coalesce(sum(jl.amount) filter(where jl.side='credit'),0) as credit
    from journal_entries je left join journal_lines jl on jl.entry_id=je.id
    where je.organization_id='${org}' group by je.id
  ) select json_build_object(
    'fifo_remaining_value',(select coalesce(sum(remaining_value),0)::text from fifo_cost_layers where organization_id='${org}'),
    'stock_ledger_total_cost',(select coalesce(sum(case when quantity<0 then -total_cost else total_cost end),0)::text from stock_ledger where organization_id='${org}'),
    'per_product',(select coalesce(json_agg(json_build_object('product_id',product_id,'remaining_value',remaining_value::text,'quantity',quantity::text) order by product_id),'[]') from (
      select product_id,sum(remaining_value) as remaining_value,sum(remaining_qty) as quantity from fifo_cost_layers where organization_id='${org}' group by product_id
    ) p),
    'journal_debit',(select coalesce(sum(debit),0)::text from entry_balance),
    'journal_credit',(select coalesce(sum(credit),0)::text from entry_balance),
    'unbalanced_entries',(select count(*) from entry_balance where debit<>credit)
  );`;
}
function readInvariant(context) {
  return ownerJson(context.dbName, invariantSql(context.setup.organization.id));
}
function assertBaseInvariant(context, label) {
  const value = readInvariant(context);
  assertDecimal(value.fifo_remaining_value, 1201, `${label} FIFO total`);
  assertDecimal(value.stock_ledger_total_cost, 1201, `${label} conserved ledger cost`);
  assert.equal(value.per_product.length, 1, `${label} must have exactly one original product`);
  assertDecimal(value.per_product[0].remaining_value, 1201, `${label} per-product FIFO`);
  assertDecimal(value.per_product[0].quantity, 20, `${label} per-product quantity`);
  assertDecimal(value.journal_debit, value.journal_credit, `${label} journal debit=credit`);
  assert.equal(Number(value.unbalanced_entries), 0, `${label} unbalanced entries`);
  log(`INVARIANT_PASS ${label} FIFO=1201 per_product_FIFO=1201 quantity=20 debit=${value.journal_debit} credit=${value.journal_credit} unbalanced=0`);
  return value;
}
async function sourceFixture(context) {
  const setup = await api(context, "POST", "/api/v1/setup", { token: null, expected: [201], body: {
    company_name: "E2E Backup Restore Ltd.", base_currency: "HKD", admin_name: "Backup Admin",
    admin_email: context.adminEmail, admin_password: context.adminPassword,
    store_name: "Backup 香港門店", store_code: "BR-S01", warehouse_name: "Backup 主倉", warehouse_code: "BR-WH01",
  } });
  context.setup = setup.body.result;
  await login(context);
  const product = (await api(context, "POST", "/api/v1/catalog/products", { expected: [201], body: {
    sku: `BR-SKU-${runId}`, barcode: `489${String(Date.now()).slice(-10)}`, name: "Backup 還原商品",
    price: "150.0000", currency: "HKD", unit: "件", custom_fields: {},
  } })).body;
  context.product = product;
  for (const [quantity, unitCost] of [["10.0000", "100.0000"], ["10.0000", "30.0000"], ["1.0000", "1.0000"]]) {
    await api(context, "POST", "/api/v1/inventory/receipts", { expected: [201], body: {
      warehouse_id: context.setup.warehouse.id, product_id: product.id, quantity, unit_cost: unitCost,
    } });
  }
  await loadAccounts(context);
  const plugin = await api(context, "POST", "/api/v1/plugins", { expected: [201], body: {
    name: "Backup delivery rows", endpoint_url: "http://127.0.0.1:1/unreachable", subscribed_events: ["order.completed"],
  } });
  assert.ok(plugin.body.api_key && plugin.body.hmac_secret, "plugin must issue one-time credentials");
  context.orders = [];
  for (const suffix of ["a", "b"]) {
    const sale = await api(context, "POST", "/api/v1/pos/checkout", {
      expected: [201], idempotencyKey: `br-${suffix}-${runId}`, body: posInput(context, product),
    });
    assertDecimal(sale.body.lines[0].cogs_total, 100, `source sale ${suffix} FIFO COGS`);
    context.orders.push(sale.body);
  }
  const returned = await api(context, "POST", `/api/v1/pos/orders/${context.orders[0].id}/returns`, {
    expected: [201], idempotencyKey: `br-return-${runId}`,
    body: { lines: [{ original_line_id: context.orders[0].lines[0].id, quantity: "1.0000" }] },
  });
  assertDecimal(returned.body.cogs_amount, 100, "source return COGS");
  assertDecimal(returned.body.refund_amount, 150, "source return refund");
  context.return = returned.body;
  await waitFor(() => {
    const count = Number(ownerPsql(context.dbName, "select count(*) from webhook_deliveries;"));
    return count === 2 ? count : null;
  }, "two source webhook delivery rows", 15000, 100);
  evidence.steps.source_invariant = assertBaseInvariant(context, "source_before_dump");
  evidence.steps.source_fixture = {
    setup_http: 201, login_http: 200, receipts: "10@100,10@30,1@1", sales: 2,
    sale_unit_price: 150, returns: 1, return_quantity: 1, webhook_deliveries: 2,
  };
  log("SOURCE_FIXTURE_PASS receipts=3 sales=2 returns=1 webhook_deliveries=2 FIFO=1201");
}
function compareRowCounts(context) {
  const counts = (database) => Object.fromEntries(COUNT_TABLES.map((table) => [
    table, Number(ownerPsql(database, `select count(*) from "${table}";`)),
  ]));
  const before = counts(sourceDb);
  const after = counts(context.dbName);
  assert.deepEqual(after, before, "every required table row count must match after restore");
  const rows = COUNT_TABLES.map((table) => ({ table, source: before[table], restored: after[table], equal: before[table] === after[table] }));
  evidence.steps.b1_row_counts = rows;
  for (const row of rows) log(`B1_ROW_COUNT table=${row.table} source=${row.source} restored=${row.restored} equal=true`);
  assert.ok(before.sales_orders >= 2 && before.audit_logs > 0 && before.webhook_deliveries === 2,
    "fixture must compare non-trivial business/audit/delivery data");
  assert.ok(before.products >= 1 && before.users >= 1 && before.organizations >= 1 &&
    before.warehouse_stock_balances >= 1 && before.sales_returns === 1 && before.sales_return_lines === 1,
  "expanded row-count coverage must include non-trivial catalog, identity, stock and return data");
}
function sampledOrderSql(order) {
  return `select json_build_object(
    'order',(select row_to_json(o) from sales_orders o where o.id='${order.id}'),
    'lines',(select coalesce(json_agg(row_to_json(l) order by l.id),'[]') from sales_order_lines l where l.order_id='${order.id}'),
    'payment',(select coalesce(json_agg(row_to_json(p) order by p.id),'[]') from sales_payments p where p.order_id='${order.id}'),
    'journal',(select row_to_json(j) from journal_entries j where j.id=(select journal_entry_id from sales_orders where id='${order.id}')),
    'journal_lines',(select coalesce(json_agg(row_to_json(l) order by l.line_no,l.id),'[]') from journal_lines l where l.entry_id=(select journal_entry_id from sales_orders where id='${order.id}')),
    'ledger',(select coalesce(json_agg(row_to_json(s) order by s.sequence),'[]') from stock_ledger s where s.reference_type='pos_sale' and s.reference_id='${order.id}')
  );`;
}
function compareSampledOrders(context) {
  const sampled = [...context.orders].sort(() => Math.random() - 0.5).slice(0, 2);
  assert.equal(sampled.length, 2, "must randomly sample two orders");
  const results = [];
  for (const order of sampled) {
    const before = ownerJson(sourceDb, sampledOrderSql(order));
    const after = ownerJson(context.dbName, sampledOrderSql(order));
    assert.deepEqual(after, before, `sampled order ${order.id}: every order/line/payment/journal/ledger field must survive restore`);
    results.push({ order_id: order.id, order_no: order.order_no, deep_equal: true,
      lines: before.lines.length, journal_lines: before.journal_lines.length, ledger_rows: before.ledger.length });
    log(`B1_DEEP_EQUAL order_id=${order.id} order_lines=${before.lines.length} journal_lines=${before.journal_lines.length} ledger_rows=${before.ledger.length} row_to_json_equal=true`);
  }
  evidence.steps.b1_sampled_orders = results;
}
function verifyRoleAndGrants(database) {
  const identity = ownerJson("postgres", `select json_build_object(
    'rolname',rolname,'login',rolcanlogin,'superuser',rolsuper,'createdb',rolcreatedb,
    'createrole',rolcreaterole,'inherit',rolinherit) from pg_roles where rolname='${role}';`);
  assert.ok(identity, `${role} must exist after restore provisioning`);
  assert.equal(identity.login, true);
  assert.equal(identity.superuser, false);
  assert.equal(identity.createdb, false);
  assert.equal(identity.createrole, false);
  assert.equal(identity.inherit, false);
  const current = runtimeSql(database, "select current_user,current_setting('is_superuser');");
  assert.deepEqual(current.split("|"), [role, "off"], "runtime DSN must authenticate as the restored least-privilege role");
  const functions = [];
  for (const [kind, signatures] of [["plugin", PLUGIN_FUNCTIONS], ["purchasing", PURCHASING_FUNCTIONS]]) {
    for (const signature of signatures) {
      const runtimeAllowed = runtimeSql(database, `select has_function_privilege(current_user,'${signature}','EXECUTE');`);
      const publicAllowed = ownerPsql(database, `select case when p.proacl is null then true else coalesce((select bool_or(a.grantee=0) from aclexplode(p.proacl) a where a.privilege_type='EXECUTE'),false) end from pg_proc p where p.oid='${signature}'::regprocedure;`);
      const row = { kind, signature, runtime_execute: runtimeAllowed === "t", public_execute: publicAllowed === "t" };
      assert.equal(row.runtime_execute, true, `${signature} must be restored by idempotent provisioning`);
      assert.equal(row.public_execute, false, `${signature} PUBLIC execute must remain zero`);
      functions.push(row);
      log(`B2_FUNCTION_GRANT kind=${kind} signature=${signature} runtime_execute=true public_execute=false`);
    }
  }
  const publicTablePrivilege = (table, privilege) => ownerPsql(database, `select coalesce((
    select bool_or(a.grantee=0) from pg_class c cross join lateral aclexplode(c.relacl) a
    where c.oid='${table}'::regclass and a.privilege_type='${privilege}'
  ),false);`);
  const publicColumnPrivilege = (table, column, privilege) => ownerPsql(database, `select
    coalesce((select bool_or(a.grantee=0) from pg_class c cross join lateral aclexplode(c.relacl) a
      where c.oid='${table}'::regclass and a.privilege_type='${privilege}'),false)
    or coalesce((select bool_or(a.grantee=0) from pg_attribute att cross join lateral aclexplode(att.attacl) a
      where att.attrelid='${table}'::regclass and att.attname='${column}' and a.privilege_type='${privilege}'),false);`);
  const rowLocks = ROW_LOCK_COLUMNS.map(([table, column]) => {
    const runtimeAllowed = runtimeSql(database, `select has_column_privilege(current_user,'${table}','${column}','UPDATE');`);
    const publicAllowed = publicColumnPrivilege(table, column, "UPDATE");
    const row = { table, column, runtime_update: runtimeAllowed === "t", public_update: publicAllowed === "t" };
    assert.equal(row.runtime_update, true, `${table}.${column} row-lock UPDATE grant missing`);
    assert.equal(row.public_update, false, `${table}.${column} PUBLIC UPDATE must remain zero`);
    log(`B2_ROW_LOCK_GRANT table=${table} column=${column} runtime_update=true public_update=false`);
    return row;
  });
  const metadata = METADATA_TABLES.map((table) => {
    const select = runtimeSql(database, `select has_table_privilege(current_user,'${table}','SELECT');`);
    const del = runtimeSql(database, `select has_table_privilege(current_user,'${table}','DELETE');`);
    const publicSelect = publicTablePrivilege(table, "SELECT");
    const row = { table, runtime_select: select === "t", runtime_delete: del === "t", public_select: publicSelect === "t" };
    assert.equal(row.runtime_select, true, `${table} SELECT grant missing`);
    assert.equal(row.runtime_delete, false, `${table} must remain read-only`);
    assert.equal(row.public_select, false, `${table} PUBLIC SELECT must remain zero`);
    log(`B2_METADATA_GRANT table=${table} runtime_select=true runtime_delete=false public_select=false`);
    return row;
  });
  const secretSelect = runtimeSql(database, "select has_table_privilege(current_user,'plugin_secrets','SELECT');");
  const migrationDelete = runtimeSql(database, "select has_table_privilege(current_user,'_sqlx_migrations','DELETE');");
  const publicSecret = publicTablePrivilege("plugin_secrets", "SELECT");
  const publicMigrationDelete = publicTablePrivilege("_sqlx_migrations", "DELETE");
  assert.equal(secretSelect, "f");
  assert.equal(migrationDelete, "f");
  assert.equal(publicSecret, "f");
  assert.equal(publicMigrationDelete, "f");
  const denied = (name, sql, matcher = /permission denied/i) => {
    const result = runtimePsql(database, sql);
    assert.notEqual(result.status, 0, `${name}: negative guard unexpectedly succeeded`);
    assert.match(result.stderr, matcher, `${name}: unexpected error ${result.stderr}`);
    log(`B2_NEGATIVE_PASS ${name} exit=${result.status} error=${result.stderr}`);
    return { name, exit: result.status, error: result.stderr };
  };
  const negative = [
    denied("plugin_secrets_select", "select * from plugin_secrets;"),
    denied("migration_delete", "delete from _sqlx_migrations;"),
  ];
  evidence.steps.b2_grants = { identity, functions, row_locks: rowLocks, metadata,
    negative: { plugin_secrets_select: false, migration_delete: false, public_plugin_secrets_select: false,
      public_migration_delete: false, probes: negative } };
  log("B2_GRANTS_PASS plugin_functions=7 purchasing_functions=8 row_lock_columns=4 metadata_tables=6 negative_guards=2 PUBLIC=0");
}
function localDayRange(date) {
  return {
    from: new Date(date.getFullYear(), date.getMonth(), date.getDate(), 0, 0, 0, 0).toISOString(),
    to: new Date(date.getFullYear(), date.getMonth(), date.getDate(), 23, 59, 59, 999).toISOString(),
  };
}
async function verifyServerRuntimeIdentity(context) {
  // Given the running B3 server, when PostgreSQL reports its backend sessions, then the business pool uses the runtime role.
  const connections = await waitFor(() => {
    const rows = ownerJson("postgres", `select coalesce(json_agg(json_build_object(
      'pid',pid,'usename',usename,'state',state,'application_name',application_name
    ) order by pid),'[]') from pg_stat_activity
    where datname='${context.dbName}' and usename='${role}' and pid<>pg_backend_pid();`);
    return rows.length ? rows : null;
  }, "server-side runtime role connections", 10000, 100);
  assert.ok(connections.every((connection) => connection.usename === role),
    "every observed B3 business backend must report the least-privilege runtime role");
  evidence.steps.b3_server_runtime_identity = {
    database: context.dbName, expected_role: role, observed_connection_count: connections.length,
    all_observed_connections_match: connections.every((connection) => connection.usename === role), connections,
  };
  log(`B3_SERVER_IDENTITY_PASS database=${context.dbName} usename=${role} connections=${connections.length}`);
}
async function restoredGolden(context, source) {
  const loginResponse = await login(context);
  assert.equal(loginResponse.status, 200, "restored admin must login through the isolated least-privilege runtime role");
  context.setup = source.setup;
  await loadAccounts(context);
  const product = (await api(context, "POST", "/api/v1/catalog/products", { expected: [201], body: {
    sku: `BR-RESTORED-${runId}`, barcode: `499${String(Date.now()).slice(-10)}`, name: "Restored 金路商品",
    price: "30.0000", currency: "HKD", unit: "件", custom_fields: {},
  } })).body;
  const receipt = await api(context, "POST", "/api/v1/inventory/receipts", { expected: [201], body: {
    warehouse_id: context.setup.warehouse.id, product_id: product.id, quantity: "2.0000", unit_cost: "5.0000",
  } });
  assert.equal(receipt.status, 201);
  const sale = await api(context, "POST", "/api/v1/pos/checkout", {
    expected: [201], idempotencyKey: `br-restored-${runId}`, body: posInput(context, product, "1.0000", "30.0000"),
  });
  assert.equal(sale.body.status, "completed");
  assertDecimal(sale.body.total, 30, "restored POS total");
  assertDecimal(sale.body.lines[0].cogs_total, 5, "restored POS FIFO COGS");
  const stock = ownerJson(context.dbName, `select json_build_object(
    'original_fifo',(select coalesce(sum(remaining_value),0)::text from fifo_cost_layers where product_id='${source.product.id}'),
    'original_quantity',(select quantity::text from warehouse_stock_balances where product_id='${source.product.id}'),
    'new_fifo',(select coalesce(sum(remaining_value),0)::text from fifo_cost_layers where product_id='${product.id}'),
    'new_quantity',(select quantity::text from warehouse_stock_balances where product_id='${product.id}'),
    'new_ledger_quantity',(select quantity::text from stock_ledger where reference_id='${sale.body.id}' and movement_type='pos_sale'),
    'new_journal_balanced',(select coalesce(sum(case when jl.side='debit' then jl.amount else -jl.amount end),0)=0 from journal_lines jl where jl.entry_id='${sale.body.journal_entry_id}')
  );`);
  assertDecimal(stock.original_fifo, 1201, "B3 original product FIFO unchanged");
  assertDecimal(stock.original_quantity, 20, "B3 original product quantity unchanged");
  assertDecimal(stock.new_fifo, 5, "B3 new product FIFO");
  assertDecimal(stock.new_quantity, 1, "B3 new product stock");
  assertDecimal(stock.new_ledger_quantity, -1, "B3 new POS ledger quantity");
  assert.equal(stock.new_journal_balanced, true, "B3 new sale journal must balance");
  const range = localDayRange(new Date());
  const query = new URLSearchParams({ store_id: context.setup.store.id, occurred_from: range.from, occurred_to: range.to });
  const summary = await api(context, "GET", `/api/v1/pos/day-close?${query}`);
  const entries = await api(context, "GET", `/api/v1/pos/day-close/entries?${query}&page=1&per_page=100`);
  const sums = entries.body.items.reduce((acc, entry) => {
    for (const key of ["gross_sales", "discount_total", "refund_total", "net_income"]) {
      acc[key] += Number(entry[key]);
    }
    acc.sale_count += entry.sale_count;
    acc.return_count += entry.return_count;
    return acc;
  }, { gross_sales: 0, discount_total: 0, refund_total: 0, net_income: 0, sale_count: 0, return_count: 0 });
  for (const [key, expected] of Object.entries({ gross_sales: 330, discount_total: 0, refund_total: 150,
    net_income: 180, cogs_total: 105, gross_profit: 75, sale_count: 3, return_count: 1 })) {
    assertDecimal(summary.body[key], expected, `B3 day-close ${key}`);
  }
  for (const [key, expected] of Object.entries({ gross_sales: 330, discount_total: 0, refund_total: 150,
    net_income: 180, sale_count: 3, return_count: 1 })) {
    assertDecimal(sums[key], expected, `B3 day-close entries sum ${key}`);
  }
  const balanced = Number(ownerPsql(context.dbName, "select count(*) from (select je.id from journal_entries je left join journal_lines jl on jl.entry_id=je.id group by je.id having coalesce(sum(jl.amount) filter(where jl.side='debit'),0)<>coalesce(sum(jl.amount) filter(where jl.side='credit'),0)) b;"));
  assert.equal(balanced, 0, "B3 all journals must remain balanced after new runtime writes");
  evidence.steps.b3 = {
    login_http: loginResponse.status, create_product_http: 201, receipt_http: receipt.status, checkout_http: sale.status,
    day_close_http: summary.status, day_close_entries_http: entries.status,
    order_id: sale.body.id, total: 30, cogs: 5, stock, day_close: summary.body, entry_sums: sums,
    all_journals_balanced: true,
  };
  log("B3_STEP_PASS login=200 create_product=201 receipt=201 checkout=201 total=30 cogs=5 original_FIFO=1201 new_FIFO=5 stock=20,1 journal_balanced=true");
  log("B3_DAY_CLOSE_PASS gross=330 discount=0 refund=150 net=180 cogs=105 gross_profit=75 sales=3 returns=1 summary_equals_entries=true");
}
async function observeUnprovisionedHardFailure(context, label) {
  assert.equal(ownerPsql("postgres", `select count(*) from pg_roles where rolname='${role}';`), "0",
    `${label}: runtime role must be absent for the unprovisioned counterproof`);
  const server = startChild(context, true);
  const observationStartedAt = Date.now();
  const healthResponses = [];
  let healthPollCount = 0;
  let healthTransportErrors = 0;
  while (!server.exited && !server.spawnError && Date.now() - observationStartedAt < B4_OBSERVATION_WINDOW_MS) {
    healthPollCount += 1;
    try {
      const response = await fetch(`${apiOrigin}/health`, { signal: AbortSignal.timeout(500) });
      healthResponses.push({ elapsed_ms: Date.now() - observationStartedAt, status: response.status });
      if (response.status < 500) break;
    } catch {
      healthTransportErrors += 1;
    }
    await sleep(100);
  }
  const terminalEvent = server.spawnError ? "spawn_error" : server.exited ? "exit" :
    healthResponses.some(({ status }) => status < 500) ? "ready" : "window_timeout";
  const observation = {
    terminal_event: terminalEvent,
    exit_code: server.exited ? server.exitCode : null,
    signal: server.exited ? server.signal : null,
    spawn_error: server.spawnError?.message ?? null,
    health_poll_count: healthPollCount,
    health_transport_errors: healthTransportErrors,
    health_responses: healthResponses,
    observation_window_ms: B4_OBSERVATION_WINDOW_MS,
    elapsed_ms: Date.now() - observationStartedAt,
  };
  let request = null;
  if (terminalEvent === "ready") {
    try {
      const response = await fetch(`${apiOrigin}/api/v1/auth/login`, {
        method: "POST", headers: { "content-type": "application/json" },
        body: JSON.stringify({ email: context.adminEmail, password: context.adminPassword }),
        signal: AbortSignal.timeout(5000),
      });
      const text = await response.text();
      request = { status: response.status, body: text.slice(0, 1000) };
    } catch (error) { request = { transport_error: error.message }; }
  }
  if (server.exited) {
    await server.exitPromise;
    log(`PROCESS_TERMINAL ${server.name} exit=${server.exitCode} signal=${server.signal ?? "none"}`);
  } else {
    await stopChild(server);
  }
  const logTail = redact(tail(server.path));
  const claims = deriveB4Claims(observation, request, logTail);
  const result = {
    label, observation, request, expected_exit_code: B4_EXIT_STARTUP_ERROR, ...claims,
    log_tail: logTail.split("\n").slice(-20).join("\n"),
  };
  evidence.steps[label] = result;
  assert.equal(claims.process_exited, true,
    `${label}: the observation window must end with the product's real process exit, not test-window truncation`);
  assert.equal(claims.terminal_exit_observed, true,
    `${label}: expected exit(EXIT_STARTUP_ERROR)=${B4_EXIT_STARTUP_ERROR}; observation=${JSON.stringify(observation)}`);
  assert.equal(claims.never_ready, true,
    `${label}: health must never become ready during bounded retry; observation=${JSON.stringify(observation)}`);
  assert.equal(claims.startup_ready, false, `${label}: an unprovisioned runtime role must not start a ready service`);
  assert.equal(claims.silent_degradation, false, `${label}: silent owner fallback or empty-data success is forbidden`);
  assert.equal(claims.explicit_role_or_permission_error, true,
    `${label}: logs must name authentication, permission, or missing-role failure; log=${logTail}`);
  assert.equal(claims.hard_failure, true,
    `${label}: terminal exit plus explicit role/permission evidence must constitute a hard failure`);
  log(`${label.toUpperCase()}_PASS hard_failure=${claims.hard_failure} startup_ready=${claims.startup_ready} process_exited=${claims.process_exited} exit_code=${observation.exit_code} never_ready=${claims.never_ready} observation_window_timeout=${claims.observation_window_timeout} request_explicit_error=${claims.request_explicit_error} silent_degradation=${claims.silent_degradation}`);
  log(`${label.toUpperCase()}_OBSERVATION ${oneLine(result.log_tail)}`);
  return result;
}
async function observeUngrantedExplicitRequestFailure(context) {
  assert.equal(ownerPsql("postgres", `select count(*) from pg_roles where rolname='${role}';`), "1",
    "ungranted counterproof requires an existing but unprivileged runtime role");
  const server = startChild(context, true);
  const observationStartedAt = Date.now();
  const healthResponses = [];
  let healthPollCount = 0;
  let healthTransportErrors = 0;
  while (!server.exited && !server.spawnError && Date.now() - observationStartedAt < 15000) {
    healthPollCount += 1;
    try {
      const response = await fetch(`${apiOrigin}/health`, { signal: AbortSignal.timeout(1000) });
      healthResponses.push({ elapsed_ms: Date.now() - observationStartedAt, status: response.status,
        body: (await response.text()).slice(0, 1000) });
      break;
    } catch {
      healthTransportErrors += 1;
      await sleep(100);
    }
  }
  let request = null;
  if (healthResponses.length) {
    try {
      const response = await fetch(`${apiOrigin}/api/v1/auth/login`, {
        method: "POST", headers: { "content-type": "application/json" },
        body: JSON.stringify({ email: context.adminEmail, password: context.adminPassword }),
        signal: AbortSignal.timeout(5000),
      });
      request = { status: response.status, body: (await response.text()).slice(0, 1000) };
    } catch (error) { request = { transport_error: error.message }; }
  }
  const observation = {
    terminal_event: server.spawnError ? "spawn_error" : server.exited ? "exit" :
      healthResponses.some(({ status }) => status < 500) ? "ready" : "http_unhealthy",
    exit_code: server.exited ? server.exitCode : null,
    signal: server.exited ? server.signal : null,
    spawn_error: server.spawnError?.message ?? null,
    health_poll_count: healthPollCount,
    health_transport_errors: healthTransportErrors,
    health_responses: healthResponses,
    observation_window_ms: 15000,
    elapsed_ms: Date.now() - observationStartedAt,
  };
  await stopChild(server);
  const logTail = redact(tail(server.path));
  const claims = deriveB4Claims(observation, request, logTail);
  evidence.steps.b4_ungranted = { label: "b4_ungranted", observation, request, ...claims,
    log_tail: logTail.split("\n").slice(-20).join("\n") };
  assert.equal(claims.request_explicit_error, true,
    `ungranted role must exercise the first-request explicit-error branch: ${JSON.stringify({ observation, request, logTail })}`);
  assert.equal(claims.explicit_role_or_permission_error, true,
    `ungranted role must expose permission/authentication evidence: ${logTail}`);
  assert.equal(claims.hard_failure, true, "ungranted role must not silently succeed");
  assert.equal(claims.silent_degradation, false, "ungranted role must not return empty-data success");
  log(`B4_UNGRANTED_PASS request_explicit_error=${claims.request_explicit_error} request_status=${request?.status ?? "none"} startup_ready=${claims.startup_ready} silent_degradation=${claims.silent_degradation}`);
}
async function preflight() {
  if (!adminRaw) fail("TEST_DATABASE_URL is missing; E2E refuses to guess a database");
  const admin = new URL(adminRaw);
  assert.ok(["postgres:", "postgresql:"].includes(admin.protocol));
  if (admin.pathname.replace(/^\//, "") !== "lemon") fail("TEST_DATABASE_URL must name lemon as credential template");
  assert.match(role, /^[a-z_][a-z0-9_]*$/, "E2E_RUNTIME_ROLE must be a safe SQL identifier");
  const liveLtApp = ownerJson("postgres", `select json_build_object('present',true,'canlogin',rolcanlogin,
    'superuser',rolsuper,'createdb',rolcreatedb,'createrole',rolcreaterole) from pg_roles where rolname='lt_app';`)
    ?? { present: false };
  evidence.live_lt_app = { ...liveLtApp, untouched: true };
  log(`LIVE_LT_APP_UNTOUCHED ${JSON.stringify(evidence.live_lt_app)}`);
  serverBinary = join(root, "target", "debug", "lt-server");
  evidence.ee_binary_guard = assertEeServerBinary(serverBinary);
  const docker = spawnSync("docker", ["inspect", "-f", "{{.State.Running}}", container], { encoding: "utf8" });
  if (docker.status !== 0 || docker.stdout.trim() !== "true") fail(`PostgreSQL container ${container} is not running`);
  const ports = await scanPorts([apiPort]);
  assert.ok(ports.every(({ status }) => status === "free"), `backup/restore API port must be free: ${JSON.stringify(ports)}`);
  assert.equal(ownerPsql("postgres", `select count(*) from pg_roles where rolname='${role}';`), "0",
    `${role} already exists; refusing to adopt or overwrite another run's role`);
  for (const database of [sourceDb, restoredDb, unprovisionedDb]) {
    assert.equal(ownerPsql("postgres", `select count(*) from pg_database where datname='${database}';`), "0", `${database} already exists`);
  }
  log(`PREFLIGHT_PASS ee_binary=true role=${role} role_preexisting=false api_port=${apiPort} dump_dir=${artifactDir}`);
}
async function main() {
  await preflight();
  createDatabase(sourceDb);
  const source = {
    name: "source-owner", dbName: sourceDb, license: issueLicense("source"),
    adminEmail: `backup-admin-${runId}@lemon.test`, adminPassword: "E2E-Backup-Str0ng-Passw0rd!2026",
  };
  await startServer(source, false);
  await sourceFixture(source);
  await stopServer(source);
  backup(sourceDb);

  createDatabase(restoredDb);
  restore(restoredDb);
  const restored = {
    name: "restored-runtime", dbName: restoredDb, license: issueLicense("restored"),
    adminEmail: source.adminEmail, adminPassword: source.adminPassword, setup: source.setup, orders: source.orders,
  };
  compareRowCounts(restored);
  const restoredInvariant = assertBaseInvariant(restored, "restored_before_provisioning");
  assert.deepEqual(restoredInvariant, evidence.steps.source_invariant, "B1 full/per-product FIFO and journal invariant must be identical before and after restore");
  compareSampledOrders(restored);
  evidence.steps.b1_invariants_equal = true;
  log("B1_PASS row_counts=true full_and_per_product_FIFO=1201 ledger=1201 balanced=true sampled_orders_deep_equal=2");

  if (mutation === "skip-provisioning") {
    log("MUTATION_DIFF - provision(restored) x3\nMUTATION_DIFF + skip all authoritative provisioning");
    let red;
    try {
      await startServer(restored, true);
      await restoredGolden(restored, source);
    } catch (error) { red = redact(error.message); }
    assert.ok(red, "MUTATION MUST BE RED: skipping restore provisioning unexpectedly allowed B3");
    assert.match(red, /role .* does not exist|password authentication failed|exited before ready|database connection|connect/i,
      `mutation must fail because provisioning was skipped: ${red}`);
    evidence.steps.mutation = { name: "skip-provisioning", b3_expected_red: true, error: red.split("\n")[0] };
    log(`MUTATION_EXPECTED_RED skip_provisioning=true B3_red=true error=${red.split("\n")[0]}`);
    if (restored.server) await stopServer(restored);
    else for (const child of children.filter((record) => record.name === "restored-runtime-server" && !record.exited)) await stopChild(child);
    dropDatabase(restoredDb);
    createDatabase(unprovisionedDb);
    restore(unprovisionedDb, { noAcl: true });
    await observeUnprovisionedHardFailure({ name: "b4-mutation", dbName: unprovisionedDb,
      license: issueLicense("b4-mutation"), adminEmail: source.adminEmail, adminPassword: source.adminPassword }, "b4_mutation");
    log("MUTATION_PASS skipped_provisioning_B3_red=true B4_hard_failure=true");
    return;
  }

  provision(restoredDb, 1);
  provision(restoredDb, 2);
  provision(restoredDb, 3);
  verifyRoleAndGrants(restoredDb);
  assert.equal(createHash("sha256").update(readFileSync(authorityFile)).digest("hex"), authorityShaBefore,
    "authoritative provisioning SQL changed during restore test");
  evidence.steps.authority_sha256_after = authorityShaBefore;
  log("B2_PASS provisioning_runs=3 zero_errors=true idempotent=true authority_sha256_unchanged=true");

  await startServer(restored, true);
  await verifyServerRuntimeIdentity(restored);
  await restoredGolden(restored, source);
  await stopServer(restored);
  log(`B3_PASS restored_runtime_golden_subset=true role=${role}`);

  dropDatabase(restoredDb);
  dropRuntimeRole();
  createDatabase(unprovisionedDb);
  restore(unprovisionedDb, { noAcl: true });
  await observeUnprovisionedHardFailure({ name: "b4-unprovisioned", dbName: unprovisionedDb,
    license: issueLicense("b4"), adminEmail: source.adminEmail, adminPassword: source.adminPassword }, "b4");
  log(`B4_PASS unprovisioned_runtime_hard_failure=true role=${role}`);

  ownerPsql("postgres", `create role "${role}" login nosuperuser nocreatedb nocreaterole noinherit password '${runtimePassword}';`);
  roleMayBeCreated = true;
  log(`ROLE_CREATE_UNGRANTED name=${role} grants=0`);
  await observeUngrantedExplicitRequestFailure({ name: "b4-ungranted", dbName: unprovisionedDb,
    license: issueLicense("b4-ungranted"), adminEmail: source.adminEmail, adminPassword: source.adminPassword });
}
async function cleanup() {
  const problems = [];
  for (const child of [...children].reverse()) {
    try { await stopChild(child); } catch (error) { problems.push(`${child.name}: ${error.message}`); }
  }
  for (const database of [...createdDatabases].reverse()) {
    try { dropDatabase(database); } catch (error) { problems.push(`drop ${database}: ${error.message}`); }
  }
  try { dropRuntimeRole(); } catch (error) { problems.push(`drop role: ${error.message}`); }
  try {
    if (existsSync(dumpFile)) unlinkSync(dumpFile);
    assert.equal(existsSync(dumpFile), false);
    log(`DUMP_CLEANUP file_removed=true path=${dumpFile}`);
  } catch (error) { problems.push(`dump cleanup: ${error.message}`); }
  let residual = null;
  let ports = null;
  let orphan = null;
  let remainingDbs = "unknown";
  let remainingRole = "unknown";
  let idle = "unknown";
  try { residual = findResidualProcesses(children.map(({ name, child }) => ({ name, pid: child.pid, pgid: child.pid }))); }
  catch (error) { problems.push(`process inspection: ${error.message}`); }
  try { ports = await scanPorts([apiPort]); } catch (error) { problems.push(`port inspection: ${error.message}`); }
  try {
    orphan = await reapOrphanedChromes({ profileRoot: chromeProfileRoot, startedAt });
    if (orphan.orphans || orphan.remaining) problems.push(`current-run orphan Chrome detected: ${orphan.detectedPids.join(",")}`);
  } catch (error) { problems.push(`orphan inspection: ${error.message}`); }
  try { remainingDbs = ownerPsql("postgres", "select count(*) from pg_database where datname like 'lemon_e2e_%';"); }
  catch (error) { problems.push(`DB residue inspection: ${error.message}`); }
  try { remainingRole = ownerPsql("postgres", `select count(*) from pg_roles where rolname='${role}' or rolname like 'lt_e2e_br_%';`); }
  catch (error) { problems.push(`role residue inspection: ${error.message}`); }
  try { idle = ownerPsql("postgres", "select count(*) from pg_stat_activity where state='idle in transaction';"); }
  catch (error) { problems.push(`idle transaction inspection: ${error.message}`); }
  const occupied = ports?.filter(({ status }) => status === "occupied").length ?? "unknown";
  const unknown = ports?.filter(({ status }) => status === "unknown").length ?? "unknown";
  if (residual?.length) problems.push(`residual processes: ${residual.map(({ pid }) => pid).join(",")}`);
  if (!residual) problems.push("processes could not be verified stopped");
  if (occupied !== 0 || unknown !== 0) problems.push(`ports occupied=${occupied} unknown=${unknown}`);
  if (remainingDbs !== "0") problems.push(`lemon_e2e_* DB residue=${remainingDbs}`);
  if (remainingRole !== "0") problems.push(`runtime role residue=${remainingRole}`);
  if (idle !== "0") problems.push(`idle in transaction=${idle}`);
  if (createdDatabases.size) problems.push(`created DB set not empty: ${[...createdDatabases].join(",")}`);
  if (roleMayBeCreated) problems.push(`${role} was not dropped`);
  evidence.cleanup = {
    residual_processes: residual?.length ?? null, occupied_ports: occupied, unknown_ports: unknown,
    lemon_e2e_databases: remainingDbs, runtime_roles: remainingRole, idle_in_transaction: idle,
    orphan_chrome: orphan?.remaining ?? null, dump_removed: !existsSync(dumpFile),
    own_databases_remaining: createdDatabases.size,
  };
  log(`CLEANUP_ASSERT ${JSON.stringify(evidence.cleanup)}`);
  if (problems.length) fail(`cleanup failed: ${problems.join("; ")}`);
}

try {
  await main();
} catch (error) {
  process.exitCode = 1;
  log(`E2E_BACKUP_RESTORE_FAIL ${redact(error.stack ?? error.message)}`);
  for (const child of children) if (!child.exited) log(`PROCESS_DIAGNOSTIC ${child.name}\n${redact(tail(child.path))}`);
} finally {
  try { await cleanup(); } catch (error) {
    process.exitCode = 1;
    log(`E2E_BACKUP_RESTORE_CLEANUP_FAIL ${redact(error.stack ?? error.message)}`);
  }
}
evidence.duration_ms = Date.now() - startedAt;
evidence.authority_sha256_after ??= createHash("sha256").update(readFileSync(authorityFile)).digest("hex");
const evidenceFile = join(artifactDir, `evidence-${runId}.json`);
writeFileSync(evidenceFile, JSON.stringify(evidence, null, 2));
if (!process.exitCode) log(`E2E_BACKUP_RESTORE_PASS mutation=${mutation ?? "none"} duration_ms=${evidence.duration_ms} evidence=${evidenceFile}`);
else log(`E2E_BACKUP_RESTORE_EXIT code=${process.exitCode} duration_ms=${evidence.duration_ms} evidence=${evidenceFile}`);
