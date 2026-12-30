#!/usr/bin/env node
// Runtime-role E2E：owner migration + authoritative provisioning + lt_e2e_app 金路／負面保證／mutation。
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { createHash, createHmac, generateKeyPairSync, randomUUID, sign, timingSafeEqual } from "node:crypto";
import { appendFileSync, createWriteStream, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { createRequire } from "node:module";
import {
  assertEeServerBinary, chromePath, findResidualProcesses, paperExpectation, reapOrphanedChromes, scanPorts,
} from "./hardening.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "..");
const posRoot = join(root, "pos-terminal");
const requirePos = createRequire(join(posRoot, "package.json"));
const puppeteer = requirePos("puppeteer-core");
const pdfParse = requirePos("pdf-parse/lib/pdf-parse.js");
const PDFJS = requirePos("pdf-parse/lib/pdf.js/v2.0.550/build/pdf.js");
process.env.TZ = process.env.E2E_TZ ?? "Asia/Hong_Kong";

const surfaceMutation = process.argv.find((arg) => arg.startsWith("--surface-mutation="))?.split("=")[1] ?? null;
const mode = process.argv.includes("--surface") || surfaceMutation ? "surface"
  : process.argv.find((arg) => arg.startsWith("--mutation="))?.split("=")[1]
    ?? (process.argv.includes("--startup-failure") ? "startup-failure"
      : process.argv.includes("--negative-only") ? "negative-only" : "full");
assert.ok(["full", "A", "B", "startup-failure", "negative-only", "surface"].includes(mode), `unknown mode ${mode}`);
assert.ok(!surfaceMutation || ["A", "B"].includes(surfaceMutation), `unknown surface mutation ${surfaceMutation}`);
const startedAt = Date.now();
const runId = `${process.pid}-${randomUUID().replaceAll("-", "").slice(0, 12)}`;
const artifactDir = resolve(process.env.E2E_ARTIFACT_DIR ?? `/tmp/open-lemontree-e2e-runtime-role-${mode}`);
mkdirSync(artifactDir, { recursive: true });
const chromeProfileRoot = join(artifactDir, "chrome-profiles", runId);
const logFile = resolve(process.env.E2E_LOG_FILE ?? join(artifactDir, `runner-${runId}.log`));
mkdirSync(dirname(logFile), { recursive: true });
writeFileSync(logFile, "");
const adminRaw = process.env.TEST_DATABASE_URL;
const dbName = `lemon_e2e_${runId.replaceAll("-", "_")}`;
const role = "lt_e2e_app";
const PLUGIN_API_FUNCTIONS = [
  "plugin_create(uuid,uuid,text,text,text[],text,text,uuid)",
  "plugin_update(uuid,text,text,text[],boolean,uuid)",
  "plugin_deactivate(uuid,uuid)",
  "plugin_create_token(uuid,text,text[],timestamptz,uuid)",
  "plugin_revoke_token(uuid,uuid)",
  "plugin_validate_token(text)",
  "plugin_resend_delivery(uuid,uuid)",
];
const PLUGIN_DISPATCH_ONLY_FUNCTIONS = [
  "plugin_insert_delivery(uuid,uuid,text,text,timestamptz)",
  "plugin_claim_deliveries(integer)",
  "plugin_complete_attempt(uuid,integer,text,integer,integer,integer)",
  "plugin_mark_delivered(uuid,integer)",
  "plugin_schedule_retry(uuid,timestamptz)",
];
const runtimePassword = randomUUID().replaceAll("-", "") + randomUUID().replaceAll("-", "");
const container = process.env.E2E_DOCKER_POSTGRES ?? "open-lemontree-postgres-1";
const apiPort = Number(process.env.E2E_API_PORT ?? 18230);
const webPort = Number(process.env.E2E_WEB_PORT ?? 18231);
const webhookPort = Number(process.env.E2E_WEBHOOK_PORT ?? 18232);
const apiOrigin = `http://127.0.0.1:${apiPort}`;
const webOrigin = `http://127.0.0.1:${webPort}`;
const authorityFile = join(root, "docker", "runtime-role-grants.sql");
const authorityShaBefore = createHash("sha256").update(readFileSync(authorityFile)).digest("hex");
const children = [];
const webhookRecords = [];
const evidence = { run_id: runId, mode, db_name: dbName, role, authority_sha256_before: authorityShaBefore, steps: {} };
let browser;
let browserPid = null;
let mockServer;
let databaseCreated = false;
let roleMayBeCreated = false;
let hmacSecret;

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
function fail(message) { throw new Error(`E2E_RUNTIME_ROLE_FATAL: ${message}`); }
function tail(file, count = 35) {
  if (!existsSync(file)) return "<no log>";
  return readFileSync(file, "utf8").split("\n").slice(-count).join("\n");
}
function assertDecimal(actual, expected, label) {
  assert.ok(Math.abs(Number(actual) - Number(expected)) < 0.0000001,
    `${label}: actual=${actual} expected=${expected}`);
}
function oneLine(text) { return String(text).trim().replaceAll(/\s*\n\s*/g, " | "); }
function redactedDsn(url, username = url.username) {
  return `postgres://${username}:<redacted>@${url.host}${url.pathname}`;
}

function ownerPsql(database, sql) {
  if (!adminRaw) fail("TEST_DATABASE_URL is required as the owner credential template");
  const admin = new URL(adminRaw);
  const result = spawnSync("docker", [
    "exec", "-i", container, "psql", "-U", decodeURIComponent(admin.username), "-d", database,
    "-At", "-v", "ON_ERROR_STOP=1",
  ], { input: sql, encoding: "utf8", maxBuffer: 16 * 1024 * 1024 });
  if (result.error) fail(`cannot execute docker/psql: ${result.error.message}`);
  if (result.status !== 0) fail(`owner psql failed database=${database}: ${oneLine(result.stderr)}`);
  return result.stdout.trim();
}
function runtimePsql(sql, { user = role, password = runtimePassword, database = dbName } = {}) {
  const result = spawnSync("docker", [
    "exec", "-i", "-e", `PGPASSWORD=${password}`, container,
    "psql", "-h", "127.0.0.1", "-p", "5432", "-U", user, "-d", database,
    "-At", "-v", "ON_ERROR_STOP=1",
  ], { input: sql, encoding: "utf8", maxBuffer: 16 * 1024 * 1024 });
  if (result.error) fail(`cannot execute runtime docker/psql: ${result.error.message}`);
  return { status: result.status ?? -1, stdout: result.stdout.trim(), stderr: oneLine(result.stderr) };
}
function runtimeSql(sql) {
  const result = runtimePsql(sql);
  if (result.status !== 0) fail(`runtime psql failed: ${result.stderr}`);
  return result.stdout;
}
function ownerJson(sql) {
  const raw = ownerPsql(dbName, sql);
  return raw ? JSON.parse(raw.split("\n").at(-1)) : null;
}
function runtimeJson(sql) {
  const raw = runtimeSql(sql);
  return raw ? JSON.parse(raw.split("\n").at(-1)) : null;
}
function dbEvidence(step, sql, source = "runtime") {
  const value = source === "owner" ? ownerJson(sql) : runtimeJson(sql);
  evidence.steps[step] = value;
  log(`DB_ASSERT source=${source} ${step} ${JSON.stringify(value)}`);
  return value;
}
function apiUrl(path) { return new URL(path, `${apiOrigin}/`).toString(); }
async function api(method, path, { token, body, idempotencyKey, expected = [200] } = {}) {
  const headers = {};
  if (token) headers.authorization = `Bearer ${token}`;
  if (body !== undefined) headers["content-type"] = "application/json";
  if (idempotencyKey) headers["idempotency-key"] = idempotencyKey;
  const response = await fetch(apiUrl(path), {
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
  log(`HTTP_ASSERT ${method} ${path} status=${response.status}`);
  return { status: response.status, body: parsed, text };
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
    if (child.exited) fail(`${label} exited before ready (no owner-DSN fallback):\n${tail(child.path)}`);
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
    version: 1, tier: "EE", features: ["offline_license", "audit_log", "ops_diagnostics", "sso", "official_plugins"],
    organization: "E2E Runtime Role Ltd.", issued_at: now.toISOString(),
    expires_at: new Date(now.getTime() + 86400000).toISOString(), license_id: `E2E-RR-${runId}`,
  };
  const payloadBytes = Buffer.from(JSON.stringify(payload));
  const signature = sign(null, payloadBytes, privateKey);
  const envelope = Buffer.from(JSON.stringify({ payload: payloadBytes.toString("base64"), signature: signature.toString("base64") }));
  return { license: envelope.toString("base64"), publicKey: publicDer.subarray(publicDer.length - 32).toString("base64") };
}
function serverEnv(databaseUrl, license, runtime) {
  return {
    ...process.env,
    DATABASE_URL: databaseUrl,
    LT_MIGRATE_DATABASE_URL: new URL(adminRaw).toString().replace(/\/lemon$/, `/${dbName}`),
    LT_BIND_ADDR: `127.0.0.1:${apiPort}`,
    LT_JWT_SECRET: "e2e-runtime-role-jwt-secret-0123456789abcdef0123456789abcdef",
    LT_AUDIT_HMAC_SECRET: "e2e-runtime-role-audit-attestation-secret",
    LT_EE_LICENSE: license.license,
    LT_EE_LICENSE_PUBLIC_KEY: license.publicKey,
    LT_PLUGIN_DISPATCH_POLL_INTERVAL_MS: "50",
    LT_PLUGIN_DISPATCH_REQUEST_TIMEOUT_MS: "2000",
    LT_PLUGIN_DISPATCH_BASE_DELAY_SECONDS: "1",
    LT_PLUGIN_DISPATCH_MAX_DELAY_SECONDS: "2",
    LT_PLUGIN_DISPATCH_MAX_ATTEMPTS: "3",
    RUST_LOG: "info,lt_plugins=debug,lt_api=debug",
    TZ: process.env.TZ,
    RUNTIME_PROOF: runtime ? role : "owner-migration",
  };
}
async function preflight() {
  if (!adminRaw) fail("TEST_DATABASE_URL is missing; no owner fallback is allowed");
  const admin = new URL(adminRaw);
  assert.ok(["postgres:", "postgresql:"].includes(admin.protocol), "TEST_DATABASE_URL must be PostgreSQL");
  if (admin.pathname.replace(/^\//, "") !== "lemon") fail("TEST_DATABASE_URL must name lemon as credential template");
  const serverBin = join(root, "target", "debug", "lt-server");
  evidence.ee_binary_guard = assertEeServerBinary(serverBin);
  if (!existsSync(join(posRoot, "node_modules", "vite", "bin", "vite.js"))) fail("pos-terminal dependencies missing");
  const docker = spawnSync("docker", ["inspect", "-f", "{{.State.Running}}", container], { encoding: "utf8" });
  if (docker.status !== 0 || docker.stdout.trim() !== "true") fail(`PostgreSQL container ${container} is not running`);
  evidence.chrome_path = chromePath();
  evidence.server_binary = serverBin;
  const ports = await scanPorts([apiPort, webPort, webhookPort]);
  assert.ok(ports.every(({ status }) => status === "free"), `E2E ports must be free: ${JSON.stringify(ports)}`);
  const existingRole = ownerPsql("postgres", `select count(*) from pg_roles where rolname='${role}';`);
  assert.equal(existingRole, "0", `${role} already exists; refusing to adopt or overwrite another run's role`);
  const existingDb = ownerPsql("postgres", `select count(*) from pg_database where datname='${dbName}';`);
  assert.equal(existingDb, "0", `one-time DB ${dbName} already exists`);
  log(`PREFLIGHT_PASS mode=${mode} chrome=${evidence.chrome_path} postgres_container=${container} ports=${apiPort},${webPort},${webhookPort}`);
}
async function migrateAsOwner() {
  ownerPsql("postgres", `create database "${dbName}";`);
  databaseCreated = true;
  log(`DB_CREATE name=${dbName} live_db_used=false`);
  const ownerUrl = new URL(adminRaw);
  ownerUrl.pathname = `/${dbName}`;
  const license = issueE2ELicense();
  const migration = startChild("lt-server-owner-migration", evidence.server_binary, [], {
    cwd: root, env: serverEnv(ownerUrl.toString(), license, false),
  }, `lt-server-owner-migration-${runId}.log`);
  await waitHttp(`${apiOrigin}/health`, "owner migration server", migration);
  const migrations = dbEvidence("migrations", `select json_build_object(
    'foundation',(select count(*) from _sqlx_migrations),'identity',(select count(*) from identity_schema_migrations),
    'catalog',(select count(*) from catalog_schema_migrations),'inventory',(select count(*) from inventory_schema_migrations),
    'accounting',(select count(*) from accounting_schema_migrations),'pos',(select count(*) from pos_schema_migrations),
    'purchasing',(select count(*) from purchasing_schema_migrations),'plugins',(select count(*) from plugins_schema_migrations),
    'enterprise',(select count(*) from enterprise_schema_migrations));`, "owner");
  assert.ok(Object.values(migrations).every((count) => Number(count) > 0), "owner must apply every migration set");
  await stopChild(migration);
  await waitFor(async () => (await scanPorts([apiPort]))[0].status === "free", "migration port release", 10000);
  log("MIGRATION_OWNER_PASS runtime_dsn_used_for_ddl=false");
  return license;
}
function provision() {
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
      POSTGRES_DB: dbName,
    },
    encoding: "utf8", maxBuffer: 16 * 1024 * 1024,
  });
  if (result.error) fail(`authoritative provisioning spawn failed: ${result.error.message}`);
  if (result.status !== 0) fail(`authoritative provisioning failed exit=${result.status}: ${oneLine(result.stderr)}`);
  for (const line of result.stdout.trim().split("\n")) log(`PROVISION ${line}`);
  if (!result.stdout.includes("RUNTIME_ROLE_PROVISION=PASS")) fail("authoritative provisioning omitted PASS marker");
}
function verifyRuntimeIdentity() {
  const identity = runtimeSql("select current_user, usesuper, (select rolsuper from pg_roles where rolname=current_user) from pg_user where usename=current_user;");
  log(`ROLE_ASSERT ${identity}`);
  const [currentUser, useSuper, rolSuper] = identity.split("|");
  assert.equal(currentUser, role);
  assert.equal(useSuper, "f");
  assert.equal(rolSuper, "f");
  const attributes = runtimeSql("select rolcanlogin,rolcreatedb,rolcreaterole,rolinherit from pg_roles where rolname=current_user;");
  log(`ROLE_ATTRIBUTES ${attributes}`);
  assert.deepEqual(attributes.split("|"), ["t", "f", "f", "f"]);
  evidence.steps.role = { current_user: currentUser, usesuper: false, rolsuper: false,
    rolcanlogin: true, rolcreatedb: false, rolcreaterole: false, rolinherit: false };
}
function verifyPluginPrivileges() {
  const rows = [];
  for (const [kind, signatures] of [["runtime_api", PLUGIN_API_FUNCTIONS], ["dispatch_only", PLUGIN_DISPATCH_ONLY_FUNCTIONS]]) {
    for (const signature of signatures) {
      const runtimeAllowed = runtimeSql(`select has_function_privilege(current_user,'${signature}','EXECUTE');`);
      const publicAllowed = runtimeSql(`select case when p.proacl is null then true else coalesce((select bool_or(a.grantee=0) from aclexplode(p.proacl) a where a.privilege_type='EXECUTE'),false) end from pg_proc p where p.oid='${signature}'::regprocedure;`);
      const row = { kind, signature, runtime_execute: runtimeAllowed === "t", public_execute: publicAllowed === "t" };
      rows.push(row);
      log(`FUNCTION_PRIVILEGE kind=${kind} signature=${signature} runtime_execute=${runtimeAllowed} public_execute=${publicAllowed}`);
    }
  }
  evidence.steps.plugin_function_privileges = rows;
  for (const row of rows) {
    assert.equal(row.runtime_execute, row.kind === "runtime_api", `${row.signature} runtime EXECUTE mismatch; fix authoritative provisioning, never API fallback`);
    assert.equal(row.public_execute, false, `${row.signature} must not be executable by PUBLIC`);
  }
  const secretSelect = runtimeSql("select has_table_privilege(current_user,'plugin_secrets','SELECT');");
  const hashSelect = runtimeSql("select has_column_privilege(current_user,'plugins','api_key_hash','SELECT');");
  assert.equal(secretSelect, "f", "plugin_secrets SELECT must remain denied");
  assert.equal(hashSelect, "f", "plugins.api_key_hash SELECT must remain denied");
  log(`PLUGIN_COLUMN_PRIVILEGE plugin_secrets_select=${secretSelect} api_key_hash_select=${hashSelect}`);
  evidence.steps.plugin_column_privileges = { plugin_secrets_select: false, api_key_hash_select: false };
}
async function startRuntime(license, passwordOverride) {
  const runtimeUrl = new URL(adminRaw);
  runtimeUrl.username = role;
  runtimeUrl.password = passwordOverride ?? runtimePassword;
  runtimeUrl.pathname = `/${dbName}`;
  log(`RUNTIME_SERVER_ENV DATABASE_URL=${redactedDsn(runtimeUrl, role)} LT_MIGRATE_DATABASE_URL=postgres://owner:<redacted>@${runtimeUrl.host}/${dbName} owner_fallback=false`);
  evidence.steps.runtime_dsn = { username: role, host: runtimeUrl.host, database: dbName, password: "<redacted>", owner_fallback: false };
  const server = startChild("lt-server-runtime-role", evidence.server_binary, [], {
    cwd: root, env: serverEnv(runtimeUrl.toString(), license, true),
  }, `lt-server-runtime-role-${runId}.log`);
  await waitHttp(`${apiOrigin}/health`, "runtime-role lt-server (no owner fallback)", server);
  const health = await api("GET", "/health");
  assert.ok(Number(health.body.database.applied_migrations) > 0, "runtime /health must read migration metadata");
  evidence.steps.health = health.body;
  return server;
}
async function prepare() {
  await preflight();
  const license = await migrateAsOwner();
  provision();
  verifyRuntimeIdentity();
  verifyPluginPrivileges();
  log(`AUTHORITATIVE_PROVISION_PASS role=${role} sha256=${authorityShaBefore}`);
  return license;
}
function localDayRange(date) {
  const year = date.getFullYear();
  const month = date.getMonth();
  const day = date.getDate();
  return {
    from: new Date(year, month, day, 0, 0, 0, 0).toISOString(),
    to: new Date(year, month, day, 23, 59, 59, 999).toISOString(),
  };
}
async function clickText(page, selector, text) {
  const handles = await page.$$(selector);
  for (const handle of handles) {
    const matches = await handle.evaluate((element, wanted) => {
      const rect = element.getBoundingClientRect();
      return rect.width > 0 && rect.height > 0 && element.textContent?.includes(wanted);
    }, text);
    if (matches) { await handle.click(); return; }
  }
  fail(`cannot physically click ${selector} containing ${text}`);
}
async function printReceiptPdf(page, orderNo) {
  await page.emulateMediaType("print");
  const pdf = await page.pdf({ printBackground: true, preferCSSPageSize: true });
  await page.emulateMediaType("screen");
  const file = join(artifactDir, `receipt-80mm-${runId}.pdf`);
  writeFileSync(file, pdf);
  const parsed = await pdfParse(pdf);
  const document = await PDFJS.getDocument(pdf);
  const first = await document.getPage(1);
  const mediaBoxes = [];
  for (let pageNumber = 1; pageNumber <= parsed.numpages; pageNumber += 1) {
    const pdfPage = pageNumber === 1 ? first : await document.getPage(pageNumber);
    mediaBoxes.push({ width: pdfPage.view[2] - pdfPage.view[0], height: pdfPage.view[3] - pdfPage.view[1] });
  }
  await document.destroy();
  const expected = paperExpectation("80mm");
  const result = { file, paper: "80mm", pages: parsed.numpages, bytes: pdf.length,
    width_pt: mediaBoxes[0]?.width ?? 0, height_pt: mediaBoxes[0]?.height ?? 0,
    expected_width_pt: expected.widthPt, expected_height_pt: expected.heightPt,
    contains_order: parsed.text.includes(orderNo), media_boxes: mediaBoxes };
  evidence.steps.receipt_pdf = result;
  log(`PDF_ASSERT ${JSON.stringify(result)}`);
  assert.equal(parsed.numpages, 1, "80mm receipt must be exactly one page");
  assert.ok(Math.abs(result.width_pt - expected.widthPt) <= 1, "80mm PDF width mismatch");
  assert.ok(Math.abs(result.height_pt - expected.heightPt) <= 1, "80mm PDF height mismatch");
  assert.ok(result.contains_order, `80mm PDF must contain ${orderNo}`);
}
async function setupLogin() {
  const setup = await api("POST", "/api/v1/setup", { expected: [201], body: {
    company_name: "E2E Runtime Role Ltd.", base_currency: "HKD", admin_name: "Runtime Admin",
    admin_email: "runtime-admin@lemon.test", admin_password: "E2E-Runtime-Str0ng!2026",
    store_name: "Runtime 香港門店", store_code: "RR-S01", warehouse_name: "Runtime 主倉", warehouse_code: "RR-WH01",
  } });
  const login = await api("POST", "/api/v1/auth/login", { body: {
    email: "runtime-admin@lemon.test", password: "E2E-Runtime-Str0ng!2026",
  } });
  const token = login.body.token;
  assert.ok(token && login.body.refresh_token, "login must issue access and refresh tokens");
  const me = await api("GET", "/api/v1/auth/me", { token });
  assert.equal(me.body.id, setup.body.result.admin.id);
  const user = dbEvidence("login_user", `select json_build_object('id',id,'email',email,'active',is_active) from users where id='${me.body.id}';`);
  assert.equal(user.email, "runtime-admin@lemon.test");
  evidence.steps.login = { setup_http: setup.status, login_http: login.status, me_http: me.status, user_id: me.body.id };
  log(`RUNTIME_STEP1_PASS setup=201 login=200 me=200 db_user=${user.id}`);
  return { setupResult: setup.body.result, token, refreshToken: login.body.refresh_token };
}
async function mutationA(license) {
  await startRuntime(license);
  const { token } = await setupLogin();
  const createPlugin = (name) => api("POST", "/api/v1/plugins", { token, expected: [201], body: {
    name, endpoint_url: `http://127.0.0.1:${webhookPort}/events`, subscribed_events: ["order.completed"],
  } });
  await createPlugin(`Runtime mutation baseline ${runId}`);
  const signature = "plugin_create(uuid,uuid,text,text,text[],text,text,uuid)";
  log("MUTATION_A_DIFF - GRANT EXECUTE ON plugin_create(uuid,uuid,text,text,text[],text,text,uuid)\nMUTATION_A_DIFF + REVOKE EXECUTE ON plugin_create(uuid,uuid,text,text,text[],text,text,uuid) FROM lt_e2e_app");
  ownerPsql(dbName, `revoke all on function public.${signature} from ${role};`);
  let red;
  try {
    await createPlugin(`Runtime mutation must fail ${runId}`);
  } catch (error) {
    red = error;
  }
  assert.ok(red, "removing the new minimal plugin_create grant must make plugin registration red");
  assert.match(red.message, /HTTP 500/, `mutation A must surface HTTP 500: ${red.message}`);
  evidence.steps.mutation_a_red = red.message;
  log(`MUTATION_A_EXPECTED_RED POST /api/v1/plugins HTTP=500 plugin_create_execute_revoked=true`);
  provision();
  await createPlugin(`Runtime mutation restored ${runId}`);
  expectDenied("mutation_a_secret_still_denied", "select * from plugin_secrets;");
  expectDenied("mutation_a_direct_plugin_dml_still_denied", "insert into plugins(id,organization_id,name,endpoint_url,subscribed_events,api_key_hash) values(gen_random_uuid(),gen_random_uuid(),'attacker','http://attacker.invalid',array[]::text[],repeat('a',64));");
  verifyPluginPrivileges();
  assert.equal(createHash("sha256").update(readFileSync(authorityFile)).digest("hex"), authorityShaBefore,
    "authoritative provisioning SHA-256 changed during mutation A");
  evidence.steps.mutation_a_restore = { plugin_create_http: 201, authority_sha256: authorityShaBefore };
  log(`MUTATION_A_RESTORE_GREEN POST /api/v1/plugins HTTP=201 authority_sha256=${authorityShaBefore}`);
  log("MUTATION_A_PASS plugin_create_grant_red_then_green=true");
}
async function startMock() {
  mockServer = createServer((request, response) => {
    const chunks = [];
    request.on("data", (chunk) => chunks.push(chunk));
    request.on("end", () => {
      const raw = Buffer.concat(chunks).toString("utf8");
      const timestamp = String(request.headers["x-lt-timestamp"] ?? "");
      const signature = String(request.headers["x-lt-signature"] ?? "");
      const expected = `sha256=${createHmac("sha256", hmacSecret).update(`${timestamp}.${raw}`).digest("hex")}`;
      const signatureVerified = signature.length === expected.length && timingSafeEqual(Buffer.from(signature), Buffer.from(expected));
      const timestampVerified = Number.isFinite(Number(timestamp)) && Math.abs(Date.now() / 1000 - Number(timestamp)) <= 300;
      let payload;
      try { payload = JSON.parse(raw); } catch { payload = null; }
      const record = { method: request.method, event_id: payload?.id, event_type: payload?.type,
        organization_id: payload?.organization_id, order_id: payload?.payload?.order_id,
        order_no: payload?.payload?.order_no, schema_version: payload?.version,
        timestamp_verified: timestampVerified, signature_verified: signatureVerified,
        signature_format: /^sha256=[0-9a-f]{64}$/.test(signature) ? "sha256:64hex" : "invalid", signature };
      webhookRecords.push(record);
      log(`WEBHOOK_RECEIVED ${JSON.stringify({ ...record, signature: undefined })}`);
      response.writeHead(signatureVerified && timestampVerified ? 200 : 401, { "content-type": "application/json" });
      response.end(JSON.stringify({ ok: signatureVerified && timestampVerified }));
    });
  });
  await new Promise((resolveListen, rejectListen) => {
    mockServer.once("error", rejectListen);
    mockServer.listen(webhookPort, "127.0.0.1", resolveListen);
  });
  log(`MOCK_WEBHOOK_READY http://127.0.0.1:${webhookPort}/events`);
}
async function fullGolden(license) {
  await startRuntime(license);
  const frontend = startChild("pos-vite", process.execPath, [
    join(posRoot, "node_modules", "vite", "bin", "vite.js"), "--host", "127.0.0.1", "--port", String(webPort), "--strictPort",
  ], { cwd: posRoot, env: { ...process.env, API_PROXY_TARGET: apiOrigin, TZ: process.env.TZ } }, `pos-vite-${runId}.log`);
  await waitHttp(webOrigin, "pos-vite", frontend);
  await startMock();
  const { setupResult, token, refreshToken } = await setupLogin();

  const barcode = `489${String(Date.now()).slice(-10)}`;
  const productResponse = await api("POST", "/api/v1/catalog/products", { token, expected: [201], body: {
    sku: `RR-SKU-${runId}`, barcode, name: "Runtime 金路商品", price: "25.0000", currency: "HKD", unit: "件", custom_fields: {},
  } });
  const product = productResponse.body;
  const productDb = dbEvidence("catalog_product", `select json_build_object('id',id,'barcode',barcode,'price',price::text) from products where id='${product.id}';`);
  assert.equal(productDb.id, product.id);
  assert.equal(productDb.barcode, barcode);
  assertDecimal(productDb.price, 25, "catalog price");
  log(`RUNTIME_STEP2_PASS create_product=201 db_row=true product_id=${product.id}`);

  for (const [quantity, unitCost] of [["2.0000", "10.0000"], ["4.0000", "20.0000"]]) {
    await api("POST", "/api/v1/inventory/receipts", { token, expected: [201], body: {
      warehouse_id: setupResult.warehouse.id, product_id: product.id, quantity, unit_cost: unitCost,
    } });
  }
  const inventory = dbEvidence("inventory_receipts", `select json_build_object(
    'balance',(select quantity::text from warehouse_stock_balances where warehouse_id='${setupResult.warehouse.id}' and product_id='${product.id}'),
    'ledger_count',(select count(*) from stock_ledger where product_id='${product.id}' and movement_type='receipt'),
    'layers',(select count(*) from fifo_cost_layers where product_id='${product.id}'));`);
  assertDecimal(inventory.balance, 6, "received stock");
  assert.equal(Number(inventory.ledger_count), 2);
  assert.equal(Number(inventory.layers), 2);
  log("RUNTIME_STEP3_PASS receipts_http=201,201 balance=6 ledger=2 fifo_layers=2");

  const accounts = await api("GET", "/api/v1/accounting/accounts?page=1&per_page=100", { token });
  const accountByCode = Object.fromEntries(accounts.body.items.map((account) => [account.code, account]));
  for (const code of ["1001", "1002", "1101", "1201", "4001", "5101"]) assert.ok(accountByCode[code], `missing account ${code}`);

  browser = await puppeteer.launch({ executablePath: evidence.chrome_path, headless: true,
    userDataDir: join(chromeProfileRoot, "browser"),
    args: ["--no-sandbox", "--disable-setuid-sandbox", "--disable-dev-shm-usage"], env: { ...process.env, TZ: process.env.TZ } });
  browserPid = browser.process()?.pid ?? null;
  const page = await browser.newPage();
  await page.setViewport({ width: 1280, height: 900 });
  await page.emulateTimezone(process.env.TZ);
  const browserSession = { token, refreshToken, config: {
    storeId: setupResult.store.id, storeName: setupResult.store.name,
    warehouseId: setupResult.warehouse.id, warehouseName: setupResult.warehouse.name,
    cashAccountId: accountByCode["1001"].id, bankAccountId: accountByCode["1002"].id,
    receivableAccountId: accountByCode["1101"].id, webAdminUrl: "/", paperSize: "80mm",
  } };
  const installBrowserSession = (targetPage) => targetPage.evaluateOnNewDocument((session) => {
    localStorage.setItem("open-lemontree.token", session.token);
    localStorage.setItem("open-lemontree.refresh-token", session.refreshToken);
    localStorage.setItem("open-lemontree.pos.terminal", JSON.stringify(session.config));
  }, browserSession);
  await installBrowserSession(page);
  await page.goto(`${webOrigin}/#/p/register`, { waitUntil: "networkidle0" });
  await page.waitForSelector('[aria-label="條碼掃描"]', { timeout: 20000 });
  await page.waitForSelector('[aria-label="加入 Runtime 金路商品"]', { timeout: 20000 });
  for (let quantity = 1; quantity <= 3; quantity += 1) {
    await page.focus('[aria-label="條碼掃描"]');
    await page.keyboard.type(barcode);
    await page.keyboard.press("Enter");
    await page.waitForFunction((wanted) => document.body.innerText.includes(wanted), { timeout: 15000 }, `已選 ${quantity}.0000`);
  }
  const checkoutPromise = page.waitForResponse((response) =>
    new URL(response.url()).pathname === "/api/v1/pos/checkout" && response.request().method() === "POST", { timeout: 20000 });
  await clickText(page, "button", "收款結帳");
  const checkout = await checkoutPromise;
  assert.equal(checkout.status(), 201, "real browser checkout must return 201");
  const order = await checkout.json();
  await page.waitForSelector('[aria-label="結帳成功收據"]', { timeout: 20000 });
  assert.equal(order.status, "completed");
  assertDecimal(order.total, 75, "POS total");
  assertDecimal(order.lines[0].cogs_total, 40, "FIFO COGS");
  const sale = dbEvidence("pos_sale", `select json_build_object(
    'status',(select status from sales_orders where id='${order.id}'),
    'balance',(select quantity::text from warehouse_stock_balances where warehouse_id='${setupResult.warehouse.id}' and product_id='${product.id}'),
    'ledger_qty',(select quantity::text from stock_ledger where reference_id='${order.id}' and movement_type='pos_sale'),
    'journal',(select coalesce(json_agg(json_build_object('code',a.code,'debit',(case when jl.side='debit' then jl.amount else 0 end)::text,'credit',(case when jl.side='credit' then jl.amount else 0 end)::text) order by a.code),'[]') from journal_lines jl join accounts a on a.id=jl.account_id where jl.entry_id='${order.journal_entry_id}'));`);
  assert.equal(sale.status, "completed");
  assertDecimal(sale.balance, 3, "post-sale balance");
  assertDecimal(sale.ledger_qty, -3, "POS stock ledger");
  const journal = Object.fromEntries(sale.journal.map((line) => [line.code, line]));
  for (const [code, debit, credit] of [["1001", 75, 0], ["4001", 0, 75], ["5101", 40, 0], ["1201", 0, 40]]) {
    assertDecimal(journal[code].debit, debit, `${code} debit`);
    assertDecimal(journal[code].credit, credit, `${code} credit`);
  }
  log(`RUNTIME_STEP4_PASS browser_checkout=201 order=${order.order_no} total=75 cogs=40 stock=3 journal=balanced`);

  const summaryPage = await browser.newPage();
  await summaryPage.setViewport({ width: 1280, height: 900 });
  await summaryPage.emulateTimezone(process.env.TZ);
  await installBrowserSession(summaryPage);
  const expectedRange = localDayRange(new Date());
  const summaryPromise = summaryPage.waitForResponse((response) => new URL(response.url()).pathname === "/api/v1/pos/day-close", { timeout: 20000 });
  const entriesPromise = summaryPage.waitForResponse((response) => new URL(response.url()).pathname === "/api/v1/pos/day-close/entries", { timeout: 20000 });
  await summaryPage.goto(`${webOrigin}/#/p/summary`, { waitUntil: "networkidle0" });
  const [summaryResponse, entriesResponse] = await Promise.all([summaryPromise, entriesPromise]);
  assert.equal(summaryResponse.status(), 200);
  assert.equal(entriesResponse.status(), 200);
  const summary = await summaryResponse.json();
  const entries = await entriesResponse.json();
  const sums = entries.items.reduce((acc, entry) => {
    for (const key of ["gross_sales", "discount_total", "refund_total", "net_income"]) acc[key] += Number(entry[key]);
    acc.sale_count += entry.sale_count;
    acc.return_count += entry.return_count;
    return acc;
  }, { gross_sales: 0, discount_total: 0, refund_total: 0, net_income: 0, sale_count: 0, return_count: 0 });
  for (const key of Object.keys(sums)) assertDecimal(summary[key], sums[key], `day-close ${key}=sum(entries)`);
  assertDecimal(summary.gross_sales, 75, "day gross");
  assertDecimal(summary.net_income, 75, "day net");
  const dayDb = dbEvidence("day_close_db", `select json_build_object('gross',subtotal::text,'net',(subtotal-discount_total)::text,'sale_count',1) from sales_orders where id='${order.id}';`);
  assertDecimal(dayDb.gross, sums.gross_sales, "DB gross equals detail sum");
  assertDecimal(dayDb.net, sums.net_income, "DB net equals detail sum");
  evidence.steps.day_close = { summary_http: summaryResponse.status(), entries_http: entriesResponse.status(), summary, detail_sums: sums,
    expected_from: expectedRange.from, expected_to: expectedRange.to };
  log("RUNTIME_STEP5_PASS day_close_http=200 entries_http=200 totals_equal_details=true db_reconciled=true");

  await printReceiptPdf(page, order.order_no);
  log("RUNTIME_STEP6_PASS print_80mm_pages=1 physical_size_and_order_verified=true");

  // 插件註冊放喺核心金路之後；再開一張真單，確保 event 係註冊後新產生。
  const pluginResponse = await api("POST", "/api/v1/plugins", { token, expected: [201], body: {
    name: "Runtime signed webhook receiver", endpoint_url: `http://127.0.0.1:${webhookPort}/events`, subscribed_events: ["order.completed"],
  } });
  hmacSecret = pluginResponse.body.hmac_secret;
  assert.ok(hmacSecret && pluginResponse.body.api_key, "plugin must return one-time credentials");
  const plugin = pluginResponse.body.plugin;
  const dispatchOrder = (await api("POST", "/api/v1/pos/checkout", { token, expected: [201], idempotencyKey: `rr-dispatch-${runId}`, body: {
    store_id: setupResult.store.id, warehouse_id: setupResult.warehouse.id, currency: "HKD", client_id: null,
    lines: [{ product_id: product.id, quantity: "1.0000", unit_price: "25.0000", discount_amount: "0.0000" }],
    discount: null, tax_rate: null, shipping_total: null,
    payment: { method: "cash", account_id: accountByCode["1001"].id, client_id: null },
  } })).body;
  const received = await waitFor(() => webhookRecords.find((record) => record.event_type === "order.completed" && record.order_id === dispatchOrder.id),
    "signed order.completed webhook", 20000, 100);
  assert.equal(received.signature_verified, true);
  assert.equal(received.timestamp_verified, true);
  assert.equal(received.signature_format, "sha256:64hex");
  const delivery = dbEvidence("webhook_delivery", `select json_build_object('status',status,'attempt_count',attempt_count,'last_status_code',last_status_code)
    from webhook_deliveries where plugin_id='${plugin.id}' and event_id='${received.event_id}';`);
  assert.equal(delivery.status, "delivered");
  assert.equal(Number(delivery.attempt_count), 1);
  assert.equal(Number(delivery.last_status_code), 200);
  evidence.steps.webhook = { ...received, signature: undefined, delivery };
  log("RUNTIME_STEP7_PASS mock_hmac_verified=true timestamp_verified=true delivery=delivered attempts=1 http=200");
  return { setupResult, product };
}
function expectDenied(name, sql, matcher = /permission denied/i) {
  const result = runtimePsql(sql);
  assert.notEqual(result.status, 0, `negative guard failed; query unexpectedly succeeded: ${sql}`);
  assert.match(result.stderr, matcher, `${name}: unexpected denial: ${result.stderr}`);
  log(`NEGATIVE_PASS ${name} exit=${result.status} error=${result.stderr}`);
  return result.stderr;
}
function authException(table, column) {
  // D-2 explicitly documents these two readable columns. Never print their values.
  const result = runtimePsql(`select ${column} from ${table} limit 0;`);
  assert.equal(result.status, 0, `D-2 authentication exception ${table}.${column} must remain readable: ${result.stderr}`);
  log(`D2_DOCUMENTED_AUTH_EXCEPTION ${table}.${column} allowed=true technical_debt=true no_value_printed=true`);
  evidence.steps.auth_exceptions ??= [];
  evidence.steps.auth_exceptions.push({ table, column, allowed: true, documented_exception: true, technical_debt: true });
}
function negativeGuards({ setupResult, product }) {
  expectDenied("plugin_secrets_select", "select * from plugin_secrets;");
  expectDenied("migration_delete", "delete from _sqlx_migrations;");
  expectDenied("plugins_direct_insert", "insert into plugins(id,organization_id,name,endpoint_url,subscribed_events,api_key_hash) values(gen_random_uuid(),gen_random_uuid(),'attacker','http://attacker.invalid',array[]::text[],repeat('a',64));");
  expectDenied("plugins_direct_update", "update plugins set name='attacker';");
  expectDenied("plugins_direct_delete", "delete from plugins;");
  expectDenied("plugin_api_key_hash_select", "select api_key_hash from plugins;");
  expectDenied("plugin_token_hash_select", "select token_hash from plugin_api_tokens;");
  expectDenied("webhook_claim_token_select", "select claim_token from webhook_delivery_attempts;");
  expectDenied("append_journal_low_level", `select append_journal_low_level('${setupResult.organization.id}','${setupResult.admin.id}',current_date,'forged','manual',null,'HKD',null,null,'forged-low-level','x','[]'::jsonb,null);`);
  expectDenied("plugin_mark_delivered", `select plugin_mark_delivered('${randomUUID()}',200);`);
  const fakeJournal = randomUUID();
  expectDenied("append_journal_forged_document", `select append_journal('${setupResult.organization.id}','${setupResult.admin.id}',current_date,'forged','purchase_receipt','${fakeJournal}','HKD',null,null,'forged-${runId}','x','[{"account_code":"1201","side":"debit","amount":"5.0000"},{"account_code":"1002","side":"credit","amount":"5.0000"}]'::jsonb,null);`, /reference|document|pending|not found|forbidden/i);
  const fakeStock = randomUUID();
  expectDenied("append_stock_ledger_forged_document", `select * from append_stock_ledger('${setupResult.organization.id}','${setupResult.warehouse.id}','${product.id}','receipt',1,'inventory_receipt','${fakeStock}','${setupResult.admin.id}','[{"quantity":"1","unit_cost":"5"}]'::jsonb);`, /reference|document|not found|forbidden/i);
  const residue = dbEvidence("negative_residue", `select json_build_object(
    'fake_journal_rows',(select count(*) from journal_entries where source_id='${fakeJournal}'),
    'fake_stock_rows',(select count(*) from stock_ledger where reference_id='${fakeStock}'));`, "owner");
  assert.equal(Number(residue.fake_stock_rows), 0, "forged stock call left a ledger row");
  assert.equal(Number(residue.fake_journal_rows), 0, "forged journal call added a journal row");
  expectDenied("create_role", "create role lt_e2e_forbidden login;");
  expectDenied("alter_role_superuser", `alter role ${role} superuser;`, /permission denied|must be superuser/i);
  expectDenied("create_database", "create database lemon_e2e_forbidden;", /permission denied/i);
  authException("users", "password_hash");
  authException("refresh_tokens", "token_hash");
  log("NEGATIVE_GUARDS_PASS acl_and_document_controls=true auth_hash_exceptions_reported=true");
}
function mutationB() {
  expectDenied("mutation_b_baseline_secret", "select * from plugin_secrets;");
  const blanket = `grant select, insert, update, delete on all tables in schema public to ${role};`;
  log("MUTATION_B_DIFF - # per-table/per-column D-2 whitelist\nMUTATION_B_DIFF + GRANT SELECT,INSERT,UPDATE,DELETE ON ALL TABLES IN SCHEMA public TO lt_e2e_app");
  ownerPsql(dbName, blanket);
  let red;
  try {
    expectDenied("mutation_b_blanket_secret", "select * from plugin_secrets;");
  } catch (error) {
    red = error.message;
  }
  assert.ok(red?.includes("negative guard failed"), "blanket mutation must make the negative guard red");
  evidence.steps.mutation_b_red = red;
  log(`MUTATION_B_EXPECTED_RED ${red}`);
  const exposed = runtimePsql("select * from plugin_secrets;");
  assert.equal(exposed.status, 0, "old blanket must expose plugin_secrets for this self-test");
  log("MUTATION_B_CONFIRMED plugin_secrets_select_succeeded_under_blanket=true");
  provision();
  expectDenied("mutation_b_restored_secret", "select * from plugin_secrets;");
  assert.equal(createHash("sha256").update(readFileSync(authorityFile)).digest("hex"), authorityShaBefore,
    "authoritative provisioning SHA-256 changed during mutation B");
  evidence.steps.mutation_b_restore = { denied: true, authority_sha256: authorityShaBefore };
  log(`MUTATION_B_RESTORE_GREEN secret_denied=true authority_sha256=${authorityShaBefore}`);
  log("MUTATION_B_PASS prov_s1_blanket_detected_and_reverted=true");
}
async function negativeOnly(license) {
  await startRuntime(license);
  const { setupResult, token } = await setupLogin();
  const product = (await api("POST", "/api/v1/catalog/products", { token, expected: [201], body: {
    sku: `RR-NEG-${runId}`, barcode: `499${String(Date.now()).slice(-10)}`, name: "Runtime 負面保證商品",
    price: "5.0000", currency: "HKD", unit: "件", custom_fields: {},
  } })).body;
  negativeGuards({ setupResult, product });
}
async function startupFailure(license) {
  let failure;
  try {
    await startRuntime(license, `${runtimePassword}-wrong`);
  } catch (error) {
    failure = error;
  }
  assert.ok(failure, "wrong runtime password must not start or fall back to owner DSN");
  log(`RUNTIME_STARTUP_NEGATIVE_PASS wrong_password_failed_loudly=true error=${failure.message.split("\n")[0]}`);
  evidence.steps.startup_failure = { failed_loudly: true, owner_fallback: false };
}
async function main() {
  const license = await prepare();
  if (mode === "surface") {
    const { runSurface } = await import("./runtime-role-surface.mjs");
    await runSurface({
      license, mutation: surfaceMutation, runId, role, runtimePassword, dbName, apiOrigin, authorityShaBefore,
      api, ownerPsql, ownerJson, runtimePsql, runtimeSql, startRuntime, setupLogin, issueE2ELicense, provision,
      log, evidence, children, artifactDir,
    });
  } else if (mode === "A") {
    await mutationA(license);
  } else if (mode === "B") {
    mutationB();
  } else if (mode === "startup-failure") {
    await startupFailure(license);
  } else if (mode === "negative-only") {
    await negativeOnly(license);
  } else {
    const fixture = await fullGolden(license);
    negativeGuards(fixture);
  }
}
async function cleanup() {
  const problems = [];
  if (browser) {
    try { await browser.close(); log("BROWSER_STOP ok"); }
    catch (error) { problems.push(`browser: ${error.message}`); }
  }
  for (const child of [...children].reverse()) {
    try { await stopChild(child); } catch (error) { problems.push(`${child.name}: ${error.message}`); }
  }
  if (mockServer) {
    try { await new Promise((resolveClose, rejectClose) => mockServer.close((error) => error ? rejectClose(error) : resolveClose())); log("MOCK_WEBHOOK_STOP ok"); }
    catch (error) { problems.push(`mock webhook: ${error.message}`); }
  }
  if (databaseCreated) {
    try {
      ownerPsql("postgres", `drop database if exists "${dbName}" with (force);`);
      databaseCreated = false;
      log(`DB_DROP name=${dbName} verified=true`);
    } catch (error) { problems.push(`drop DB: ${error.message}`); }
  }
  if (roleMayBeCreated) {
    try {
      ownerPsql("postgres", `drop role if exists "${role}";`);
      roleMayBeCreated = false;
      log(`ROLE_DROP name=${role} verified=true`);
    } catch (error) { problems.push(`drop role: ${error.message}`); }
  }
  let orphanResult = null;
  let residualProcesses = null;
  let portStates = null;
  let remainingDbs = "unknown";
  let remainingRoles = "unknown";
  let idle = "unknown";
  try {
    orphanResult = await reapOrphanedChromes({ profileRoot: chromeProfileRoot, startedAt });
    for (const failure of orphanResult.killFailures) problems.push(`orphan Chrome kill pid=${failure.pid}: ${failure.message}`);
    if (orphanResult.remaining || orphanResult.orphans) problems.push(`current-run orphan Chrome detected: ${orphanResult.detectedPids.join(",")}`);
  } catch (error) { problems.push(`orphan Chrome inspection: ${error.message}`); }
  try {
    residualProcesses = findResidualProcesses([
      ...children.map(({ name, child }) => ({ name, pid: child.pid, pgid: child.pid })),
      { name: "chrome", pid: browserPid, pgid: null },
    ]);
  } catch (error) { problems.push(`process inspection: ${error.message}`); }
  try { portStates = await scanPorts([apiPort, webPort, webhookPort]); }
  catch (error) { problems.push(`port inspection: ${error.message}`); }
  try { remainingDbs = ownerPsql("postgres", "select count(*) from pg_database where datname like 'lemon_e2e_%';"); }
  catch (error) { problems.push(`DB residue inspection: ${error.message}`); }
  try { remainingRoles = ownerPsql("postgres", `select count(*) from pg_roles where rolname='${role}';`); }
  catch (error) { problems.push(`role residue inspection: ${error.message}`); }
  try { idle = ownerPsql("postgres", "select count(*) from pg_stat_activity where state='idle in transaction';"); }
  catch (error) { problems.push(`idle transaction inspection: ${error.message}`); }
  const occupiedPorts = portStates?.filter(({ status }) => status === "occupied") ?? [];
  const unknownPorts = portStates?.filter(({ status }) => status === "unknown") ?? [];
  if (residualProcesses?.length) problems.push(`residual processes: ${residualProcesses.map(({ pid }) => pid).join(",")}`);
  if (!residualProcesses) problems.push("processes could not be verified stopped");
  if (occupiedPorts.length || unknownPorts.length || !portStates) problems.push("ports could not be verified free");
  if (remainingDbs !== "0") problems.push(`lemon_e2e_* DB residue=${remainingDbs}`);
  if (remainingRoles !== "0") problems.push(`${role} residue=${remainingRoles}`);
  if (idle !== "0") problems.push(`idle in transaction=${idle}`);
  if (databaseCreated) problems.push(`database ${dbName} was not dropped`);
  if (roleMayBeCreated) problems.push(`role ${role} was not dropped`);
  log(`ORPHAN_ASSERT orphans=${orphanResult?.orphans ?? "unknown"} killed=${orphanResult?.killed ?? "unknown"} remaining=${orphanResult?.remaining ?? "unknown"} scope=current_run`);
  log(`CLEANUP_ASSERT residual_processes=${residualProcesses?.length ?? "unknown"} occupied_ports=${occupiedPorts.length} unknown_ports=${unknownPorts.length} lemon_e2e_dbs=${remainingDbs} runtime_roles=${remainingRoles} idle_in_transaction=${idle} database_dropped=${!databaseCreated} role_dropped=${!roleMayBeCreated}`);
  evidence.cleanup = { orphan_chrome: orphanResult, residual_processes: residualProcesses?.length ?? null,
    occupied_ports: occupiedPorts.length, unknown_ports: unknownPorts.length, lemon_e2e_dbs: remainingDbs,
    runtime_roles: remainingRoles, idle_in_transaction: idle, database_dropped: !databaseCreated, role_dropped: !roleMayBeCreated };
  if (problems.length) fail(`cleanup failed: ${problems.join("; ")}`);
}
try {
  await main();
} catch (error) {
  process.exitCode = 1;
  log(`E2E_RUNTIME_ROLE_FAIL ${error.stack ?? error.message}`);
  for (const child of children) {
    if (!child.exited) log(`PROCESS_DIAGNOSTIC ${child.name}\n${tail(child.path)}`);
  }
} finally {
  try { await cleanup(); } catch (error) {
    process.exitCode = 1;
    log(`E2E_RUNTIME_ROLE_CLEANUP_FAIL ${error.stack ?? error.message}`);
  }
}
evidence.duration_ms = Date.now() - startedAt;
evidence.authority_sha256_after = createHash("sha256").update(readFileSync(authorityFile)).digest("hex");
const evidencePath = join(artifactDir, `evidence-${runId}.json`);
writeFileSync(evidencePath, JSON.stringify(evidence, null, 2));
if (!process.exitCode) log(`E2E_RUNTIME_ROLE_PASS mode=${mode} duration_ms=${evidence.duration_ms} evidence=${evidencePath}`);
else log(`E2E_RUNTIME_ROLE_EXIT code=${process.exitCode} duration_ms=${evidence.duration_ms}`);
