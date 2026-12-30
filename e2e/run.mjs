#!/usr/bin/env node
// E2E 金路：真 Chrome + 真 lt-server(EE) + 真 PostgreSQL；任何缺件或斷言失敗均非零退出。
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { createHmac, generateKeyPairSync, randomUUID, sign, timingSafeEqual } from "node:crypto";
import { appendFileSync, createWriteStream, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { createRequire } from "node:module";
import {
  assertEeServerBinary, chromePath, findOrphanedChromes, findResidualProcesses, paperExpectation, reapOrphanedChromes,
  scanPorts, scanSensitiveText, sensitiveKeywordRegex,
} from "./hardening.mjs";
import { runPluginFailureScenarios } from "./plugin-failures.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "..");
const posRoot = join(root, "pos-terminal");
const requirePos = createRequire(join(posRoot, "package.json"));
const puppeteer = requirePos("puppeteer-core");
const pdfParse = requirePos("pdf-parse/lib/pdf-parse.js");
const PDFJS = requirePos("pdf-parse/lib/pdf.js/v2.0.550/build/pdf.js");
process.env.TZ = process.env.E2E_TZ ?? "Asia/Hong_Kong";

const artifactDir = resolve(process.env.E2E_ARTIFACT_DIR ?? "/tmp/open-lemontree-e2e-golden");
mkdirSync(artifactDir, { recursive: true });
const startedAt = Date.now();
const runId = `${process.pid}-${randomUUID().replaceAll("-", "").slice(0, 12)}`;
const chromeProfileRoot = join(artifactDir, "chrome-profiles", runId);
const logFile = resolve(process.env.E2E_LOG_FILE ?? join(artifactDir, `runner-${runId}.log`));
mkdirSync(dirname(logFile), { recursive: true });
writeFileSync(logFile, "");
const dbName = `lemon_e2e_${runId.replaceAll("-", "_")}`;
const container = process.env.E2E_DOCKER_POSTGRES ?? "open-lemontree-postgres-1";
const apiPort = Number(process.env.E2E_API_PORT ?? 18130);
const webPort = Number(process.env.E2E_WEB_PORT ?? 18131);
const webhookPort = Number(process.env.E2E_WEBHOOK_PORT ?? 18132);
const apiOrigin = `http://127.0.0.1:${apiPort}`;
const webOrigin = `http://127.0.0.1:${webPort}`;
const adminRaw = process.env.TEST_DATABASE_URL;
const children = [];
let browser;
let mockServer;
let databaseCreated = false;
let hmacSecret;
let secretCandidates = [];
const coverageSecrets = [];
let secretScanCompleted = false;
const webhookRecords = [];
const webhookTargets = new Map();
const webhookBehavior = { w1Fail: true, w2GoodFail: true };
const evidence = { run_id: runId, db_name: dbName, timezone: process.env.TZ, steps: {} };

function log(message) {
  const line = `${new Date().toISOString()} ${message}`;
  process.stdout.write(`${line}\n`);
  if (logFile) appendFileSync(logFile, `${line}\n`);
}
function fail(message) { throw new Error(`E2E_FATAL: ${message}`); }
function redact(value) {
  return String(value).replaceAll(process.env.TEST_DATABASE_URL ?? "\u0000", "<database-url>");
}
function tail(file, count = 35) {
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
  const username = decodeURIComponent(admin.username);
  const result = spawnSync("docker", [
    "exec", "-i", container, "psql", "-U", username, "-d", database,
    "-At", "-v", "ON_ERROR_STOP=1",
  ], { input: sql, encoding: "utf8", maxBuffer: 16 * 1024 * 1024 });
  if (result.error) fail(`cannot execute docker/psql: ${result.error.message}`);
  if (result.status !== 0) {
    fail(`psql failed (database=${database}, exit=${result.status}): ${redact(result.stderr.trim())}`);
  }
  return result.stdout.trim();
}
function dbJson(sql) {
  const raw = psql(dbName, sql);
  return raw ? JSON.parse(raw.split("\n").at(-1)) : null;
}
function dbEvidence(step, sql) {
  const value = dbJson(sql);
  evidence.steps[step] = value;
  log(`DB_ASSERT ${step} ${JSON.stringify(value)}`);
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
function startOrphanChromeFixture(executablePath) {
  const result = spawnSync(process.execPath, [
    join(here, "orphan-fixture.mjs"), executablePath, join(chromeProfileRoot, "injected-orphan"),
  ], { encoding: "utf8", timeout: 10000 });
  if (result.error) fail(`cannot start orphan fixture: ${result.error.message}`);
  if (result.status !== 0) fail(`orphan fixture launcher failed: ${result.stderr.trim()}`);
  const pid = Number(result.stdout.trim());
  if (!Number.isInteger(pid) || pid <= 0) fail(`orphan fixture returned an invalid PID: ${result.stdout}`);
  return pid;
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
  // 一次性 Ed25519 key；payload/signature 格式與 lt-enterprise 離線 License 相同。
  const { privateKey, publicKey } = generateKeyPairSync("ed25519");
  const privateDer = privateKey.export({ format: "der", type: "pkcs8" });
  const publicDer = publicKey.export({ format: "der", type: "spki" });
  const now = new Date();
  const payload = {
    version: 1, tier: "EE",
    features: ["offline_license", "audit_log", "ops_diagnostics", "sso", "official_plugins"],
    organization: "E2E Golden Retail Ltd.", issued_at: now.toISOString(),
    expires_at: new Date(now.getTime() + 86400000).toISOString(), license_id: `E2E-${runId}`,
  };
  const payloadBytes = Buffer.from(JSON.stringify(payload));
  const signature = sign(null, payloadBytes, privateKey);
  const envelope = Buffer.from(JSON.stringify({ payload: payloadBytes.toString("base64"), signature: signature.toString("base64") }));
  return { license: envelope.toString("base64"), publicKey: publicDer.subarray(publicDer.length - 32).toString("base64"),
    privateKey: privateDer.subarray(privateDer.length - 32).toString("base64") };
}
function localParts(date) {
  return { year: date.getFullYear(), month: date.getMonth(), day: date.getDate() };
}
function isoDay({ year, month, day }) {
  return `${year}-${String(month + 1).padStart(2, "0")}-${String(day).padStart(2, "0")}`;
}
function localDayRange(date) {
  const { year, month, day } = localParts(date);
  return {
    date: isoDay({ year, month, day }),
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
async function printReceiptPdf(page, orderNo, paper) {
  await page.emulateMediaType("print");
  const pdf = await page.pdf({ printBackground: true, preferCSSPageSize: true });
  await page.emulateMediaType("screen");
  const file = join(artifactDir, `receipt-${paper.toLowerCase()}-${runId}.pdf`);
  writeFileSync(file, pdf);
  const parsed = await pdfParse(pdf);
  const document = await PDFJS.getDocument(pdf);
  const mediaBoxes = [];
  for (let pageNumber = 1; pageNumber <= parsed.numpages; pageNumber += 1) {
    const pdfPage = await document.getPage(pageNumber);
    mediaBoxes.push({ width: pdfPage.view[2] - pdfPage.view[0], height: pdfPage.view[3] - pdfPage.view[1] });
  }
  await document.destroy();
  const { widthPt: expectedWidth, heightPt: expectedHeight } = paperExpectation(paper);
  const width = mediaBoxes[0]?.width ?? 0;
  const height = mediaBoxes[0]?.height ?? 0;
  const result = { file, paper, pages: parsed.numpages, bytes: pdf.length, width_pt: width, height_pt: height,
    expected_width_pt: expectedWidth, expected_height_pt: expectedHeight,
    contains_order: parsed.text.includes(orderNo), media_boxes: mediaBoxes };
  evidence.steps.receipt_pdfs ??= [];
  evidence.steps.receipt_pdfs.push(result);
  if (paper === "80mm") evidence.steps.receipt_pdf = result;
  log(`PDF_ASSERT ${JSON.stringify(result)}`);
  assert.equal(parsed.numpages, 1, `${paper} receipt PDF must be exactly one page`);
  assert.ok(Math.abs(width - expectedWidth) <= 1, `${paper} width must be ${expectedWidth}pt; got ${width}`);
  assert.ok(Math.abs(height - expectedHeight) <= 1, `${paper} height must be ${expectedHeight}pt; got ${height}`);
  assert.ok(parsed.text.includes(orderNo), `${paper} receipt PDF must contain ${orderNo}`);
}

async function preflight() {
  if (!adminRaw) fail("TEST_DATABASE_URL is missing; E2E refuses to guess a database");
  const admin = new URL(adminRaw);
  assert.ok(["postgres:", "postgresql:"].includes(admin.protocol), "TEST_DATABASE_URL must be PostgreSQL");
  // 輸入只提供 owner 連線模板；商業流量永遠去下面生成的獨立 DB。
  if (admin.pathname.replace(/^\//, "") !== "lemon") {
    fail(`TEST_DATABASE_URL must name lemon as the credential template, got ${admin.pathname}; wrong DB is a hard failure`);
  }
  const serverBin = join(root, "target", "debug", "lt-server");
  evidence.ee_binary_guard = assertEeServerBinary(serverBin);
  if (!existsSync(join(posRoot, "node_modules", "vite", "bin", "vite.js"))) {
    fail("pos-terminal dependencies missing; run npm ci --prefix pos-terminal");
  }
  const docker = spawnSync("docker", ["inspect", "-f", "{{.State.Running}}", container], { encoding: "utf8" });
  if (docker.status !== 0 || docker.stdout.trim() !== "true") {
    fail(`PostgreSQL container ${container} is not running; E2E never silently skips DB checks`);
  }
  evidence.chrome_path = chromePath();
  evidence.server_binary = serverBin;
  log(`PREFLIGHT_PASS chrome=${evidence.chrome_path} postgres_container=${container} api_port=${apiPort} web_port=${webPort}`);
}

async function checkoutThroughUi(page, barcode) {
  for (let quantity = 1; quantity <= 3; quantity += 1) {
    await page.focus('[aria-label="條碼掃描"]');
    await page.keyboard.type(barcode);
    await page.keyboard.press("Enter");
    await page.waitForFunction((wanted) => document.body.innerText.includes(wanted), { timeout: 15000 }, `已選 ${quantity}.0000`);
  }
  const checkoutResponsePromise = page.waitForResponse((response) =>
    new URL(response.url()).pathname === "/api/v1/pos/checkout" && response.request().method() === "POST", { timeout: 20000 });
  await clickText(page, "button", "收款結帳");
  const checkoutResponse = await checkoutResponsePromise;
  assert.equal(checkoutResponse.status(), 201, "real UI checkout must return HTTP 201");
  const order = await checkoutResponse.json();
  await page.waitForSelector('[aria-label="結帳成功收據"]', { timeout: 20000 });
  return order;
}

function posInput({ storeId, warehouseId, productId, cashAccountId, quantity = "1.0000", unitPrice = "25.0000" }) {
  return {
    store_id: storeId, warehouse_id: warehouseId, currency: "HKD", client_id: null,
    lines: [{ product_id: productId, quantity, unit_price: unitPrice, discount_amount: "0.0000" }],
    discount: null, tax_rate: null, shipping_total: null,
    payment: { method: "cash", account_id: cashAccountId, client_id: null },
  };
}
function productUpdateInput(product, name) {
  return {
    sku: product.sku, barcode: product.barcode, name, price: product.price,
    currency: product.currency, unit: product.unit, custom_fields: product.custom_fields,
    is_active: product.is_active,
  };
}
function dayCloseSums(entries) {
  return entries.items.reduce((acc, entry) => {
    for (const key of ["gross_sales", "discount_total", "refund_total", "net_income"]) {
      acc[key] += Number(entry[key]);
    }
    acc.sale_count += entry.sale_count;
    acc.return_count += entry.return_count;
    return acc;
  }, { gross_sales: 0, discount_total: 0, refund_total: 0, net_income: 0, sale_count: 0, return_count: 0 });
}
async function dayCloseWindow(token, storeId, range) {
  const query = new URLSearchParams({
    store_id: storeId, occurred_from: range.from, occurred_to: range.to,
  });
  const summaryResponse = await api("GET", `/api/v1/pos/day-close?${query}`, { token });
  const entriesResponse = await api("GET", `/api/v1/pos/day-close/entries?${query}&page=1&per_page=100`, { token });
  return { summary: summaryResponse.body, entries: entriesResponse.body,
    summary_http: summaryResponse.status, entries_http: entriesResponse.status };
}

function sanitizedWebhookRecords() {
  return webhookRecords.map(({ raw_body, signature, ...record }) => record);
}
function scanSecretArtifacts() {
  const texts = [{ source: "evidence", text: JSON.stringify({ ...evidence, webhook_records: sanitizedWebhookRecords() }) }];
  if (existsSync(logFile)) texts.push({ source: "runner_log", text: readFileSync(logFile, "utf8") });
  for (const child of children) {
    if (existsSync(child.path)) texts.push({ source: child.name, text: readFileSync(child.path, "utf8") });
  }
  return texts.flatMap(({ source, text }) => {
    const { keywordHits, exactHits } = scanSensitiveText(text, secretCandidates);
    return keywordHits.length || exactHits.length ? [{ source, keywordHits, exactHits }] : [];
  });
}

async function main() {
  await preflight();
  const admin = new URL(adminRaw);
  const databaseUrl = new URL(adminRaw);
  databaseUrl.pathname = `/${dbName}`;
  evidence.database_url = `postgres://<redacted>@${databaseUrl.host}/${dbName}`;
  const existing = psql("postgres", `select count(*) from pg_database where datname='${dbName}';`);
  assert.equal(existing, "0", `one-time DB ${dbName} already exists`);
  psql("postgres", `create database "${dbName}";`);
  databaseCreated = true;
  log(`DB_CREATE name=${dbName} live_db_used=false`);

  const eeLicense = issueE2ELicense();
  const server = startChild("lt-server", evidence.server_binary, [], {
    cwd: root,
    env: {
      ...process.env,
      DATABASE_URL: databaseUrl.toString(),
      LT_MIGRATE_DATABASE_URL: databaseUrl.toString(),
      LT_BIND_ADDR: `127.0.0.1:${apiPort}`,
      LT_JWT_SECRET: "e2e-only-jwt-secret-0123456789abcdef0123456789abcdef",
      LT_AUDIT_HMAC_SECRET: "e2e-only-audit-attestation-secret",
      LT_EE_LICENSE: eeLicense.license,
      LT_EE_LICENSE_PUBLIC_KEY: eeLicense.publicKey,
      LT_PLUGIN_DISPATCH_POLL_INTERVAL_MS: "50",
      LT_PLUGIN_DISPATCH_REQUEST_TIMEOUT_MS: "2000",
      LT_PLUGIN_DISPATCH_BASE_DELAY_SECONDS: "1",
      LT_PLUGIN_DISPATCH_MAX_DELAY_SECONDS: "2",
      LT_PLUGIN_DISPATCH_MAX_ATTEMPTS: "3",
      RUST_LOG: "info,lt_plugins=debug,lt_api=debug",
      TZ: process.env.TZ,
    },
  }, `lt-server-${runId}.log`);
  await waitHttp(`${apiOrigin}/health`, "lt-server", server);
  const migrations = dbEvidence("migrations", `select json_build_object(
    'foundation',(select count(*) from _sqlx_migrations),
    'identity',(select count(*) from identity_schema_migrations),
    'catalog',(select count(*) from catalog_schema_migrations),
    'inventory',(select count(*) from inventory_schema_migrations),
    'accounting',(select count(*) from accounting_schema_migrations),
    'pos',(select count(*) from pos_schema_migrations),
    'purchasing',(select count(*) from purchasing_schema_migrations),
    'plugins',(select count(*) from plugins_schema_migrations),
    'enterprise',(select count(*) from enterprise_schema_migrations));`);
  assert.ok(Object.values(migrations).every((count) => Number(count) > 0), "every crate migration set must be applied by the real server");

  const frontend = startChild("pos-vite", process.execPath, [
    join(posRoot, "node_modules", "vite", "bin", "vite.js"),
    "--host", "127.0.0.1", "--port", String(webPort), "--strictPort",
  ], { cwd: posRoot, env: { ...process.env, API_PROXY_TARGET: apiOrigin, TZ: process.env.TZ } }, `pos-vite-${runId}.log`);
  await waitHttp(webOrigin, "pos-vite", frontend);

  mockServer = createServer((request, response) => {
    const chunks = [];
    request.on("data", (chunk) => chunks.push(chunk));
    request.on("end", () => {
      const raw = Buffer.concat(chunks).toString("utf8");
      const path = new URL(request.url ?? "/", "http://127.0.0.1").pathname;
      const target = webhookTargets.get(path);
      const secret = target?.secret;
      const timestamp = String(request.headers["x-lt-timestamp"] ?? "");
      const signature = String(request.headers["x-lt-signature"] ?? "");
      const expected = secret ? `sha256=${createHmac("sha256", secret).update(`${timestamp}.${raw}`).digest("hex")}` : "";
      const signatureVerified = Boolean(secret && signature.length === expected.length &&
        timingSafeEqual(Buffer.from(signature), Buffer.from(expected)));
      const timestampVerified = Number.isFinite(Number(timestamp)) && Math.abs(Date.now() / 1000 - Number(timestamp)) <= 300;
      let payload;
      try { payload = JSON.parse(raw); } catch { payload = null; }
      const validRequest = signatureVerified && timestampVerified;
      let responseStatus = validRequest ? 200 : 401;
      if (validRequest && target?.behavior === "always500") responseStatus = 500;
      if (validRequest && target?.behavior === "retry500") responseStatus = webhookBehavior.w1Fail ? 500 : 200;
      if (validRequest && target?.behavior === "retryThenOk") responseStatus = webhookBehavior.w2GoodFail ? 500 : 200;
      const badResponseSignature = validRequest && target?.behavior === "badResponseSignature";
      const responseHeaders = { "content-type": "application/json" };
      if (badResponseSignature) responseHeaders["x-lt-signature"] = `sha256=${"0".repeat(64)}`;
      const responseBody = JSON.stringify({ ok: responseStatus === 200, challenge: "w3-response-body" });
      const returnedResponseSignature = String(responseHeaders["x-lt-signature"] ?? "");
      const expectedResponseSignature = badResponseSignature
        ? `sha256=${createHmac("sha256", secret).update(`${timestamp}.${responseBody}`).digest("hex")}` : "";
      const responseSignatureVerified = badResponseSignature
        ? returnedResponseSignature.length === expectedResponseSignature.length &&
          timingSafeEqual(Buffer.from(returnedResponseSignature), Buffer.from(expectedResponseSignature)) : null;
      const record = { method: request.method, path,
        headers: { content_type: request.headers["content-type"], event_type: request.headers["x-lt-event-type"], timestamp },
        event_id: payload?.id, event_type: payload?.type, schema_version: payload?.version,
        organization_id: payload?.organization_id, order_id: payload?.payload?.order_id,
        order_no: payload?.payload?.order_no, product_id: payload?.payload?.id,
        timestamp, signature, signature_format: /^sha256=[0-9a-f]{64}$/.test(signature) ? "sha256:64hex" : "invalid",
        signature_verified: signatureVerified, timestamp_verified: timestampVerified,
        response_status: responseStatus, response_signature_present: Boolean(returnedResponseSignature),
        response_signature_verified: responseSignatureVerified, raw_body: raw };
      webhookRecords.push(record);
      log(`WEBHOOK_RECEIVED ${JSON.stringify({ ...record, raw_body: undefined, signature: undefined })}`);
      response.writeHead(responseStatus, responseHeaders);
      response.end(responseBody);
    });
  });
  await new Promise((resolveListen, rejectListen) => {
    mockServer.once("error", rejectListen);
    mockServer.listen(webhookPort, "127.0.0.1", resolveListen);
  });
  log(`MOCK_WEBHOOK_READY http://127.0.0.1:${webhookPort}/events`);

  // Step 1：真初始化 + 真登入 API；token 注入真 POS UI，/auth/me 雙重對帳。
  const setup = await api("POST", "/api/v1/setup", { expected: [201], body: {
    company_name: "E2E Golden Retail Ltd.", base_currency: "HKD", admin_name: "E2E Admin",
    admin_email: "e2e-admin@lemon.test", admin_password: "E2E-Str0ng-Passw0rd!2026",
    store_name: "E2E 香港門店", store_code: "E2E-S01", warehouse_name: "E2E 主倉", warehouse_code: "E2E-WH01",
  } });
  const setupResult = setup.body.result;
  const login = await api("POST", "/api/v1/auth/login", { body: {
    email: "e2e-admin@lemon.test", password: "E2E-Str0ng-Passw0rd!2026",
  } });
  const token = login.body.token;
  assert.ok(token && login.body.refresh_token, "login must issue access and refresh tokens");
  const me = await api("GET", "/api/v1/auth/me", { token });
  assert.equal(me.body.email, "e2e-admin@lemon.test");
  assert.equal(me.body.id, setupResult.admin.id);
  evidence.steps.login = { http: login.status, me_http: me.status, user_id: me.body.id, role: me.body.role };
  log(`STEP1_PASS login user=${me.body.email} role=${me.body.role}`);

  // Step 2：建商品，立即驗 DB row 與 catalog audit。
  const barcode = `489${String(Date.now()).slice(-10)}`;
  const productResponse = await api("POST", "/api/v1/catalog/products", { token, expected: [201], body: {
    sku: `E2E-SKU-${runId}`, barcode, name: "E2E 金路商品", price: "25.0000", currency: "HKD", unit: "件", custom_fields: {},
  } });
  const product = productResponse.body;
  const productDb = dbEvidence("catalog_product", `select json_build_object('id',id,'sku',sku,'barcode',barcode,'name',name,'price',price::text) from products where id='${product.id}';`);
  assert.equal(productDb.id, product.id);
  assert.equal(productDb.barcode, barcode);
  assertDecimal(productDb.price, 25, "catalog price");
  const catalogAudit = dbEvidence("catalog_audit", `select json_build_object('action',action,'entity_id',entity_id) from audit_logs where action='catalog.product.created' and entity_id='${product.id}';`);
  assert.ok(catalogAudit, "catalog audit missing; use an EE lt-server binary and keep the one-time audit_log license enabled");
  assert.equal(catalogAudit.action, "catalog.product.created");
  log(`STEP2_PASS product_id=${product.id} audit=${catalogAudit.action}`);

  // Step 3：兩批收貨（2@10、4@20），稍後 POS 賣 3 件以證明跨層 FIFO。
  for (const [quantity, unitCost] of [["2.0000", "10.0000"], ["4.0000", "20.0000"]]) {
    await api("POST", "/api/v1/inventory/receipts", { token, expected: [201], body: {
      warehouse_id: setupResult.warehouse.id, product_id: product.id, quantity, unit_cost: unitCost,
    } });
  }
  const inventoryDb = dbEvidence("inventory_receipts", `select json_build_object(
    'balance',(select quantity::text from warehouse_stock_balances where warehouse_id='${setupResult.warehouse.id}' and product_id='${product.id}'),
    'ledger',(select coalesce(json_agg(json_build_object('quantity',quantity::text,'unit_cost',unit_cost::text) order by occurred_at,id),'[]') from stock_ledger where product_id='${product.id}' and movement_type='receipt'),
    'layers',(select coalesce(json_agg(json_build_object('original_qty',original_qty::text,'remaining_qty',remaining_qty::text,'unit_cost',unit_cost::text) order by received_at,id),'[]') from fifo_cost_layers where product_id='${product.id}'),
    'audit_count',(select count(*) from audit_logs where action='inventory.receipt.created'));`);
  assertDecimal(inventoryDb.balance, 6, "received balance");
  assert.equal(inventoryDb.ledger.length, 2);
  assert.equal(inventoryDb.layers.length, 2);
  assert.equal(Number(inventoryDb.audit_count), 2);
  log(`STEP3_PASS balance=${inventoryDb.balance} fifo_layers=2 audit_count=${inventoryDb.audit_count}`);

  // 真插件註冊；secret 只留記憶體，不寫證據或 log。
  const pluginResponse = await api("POST", "/api/v1/plugins", { token, expected: [201], body: {
    name: "E2E signed webhook receiver", endpoint_url: `http://127.0.0.1:${webhookPort}/events`, subscribed_events: ["order.completed"],
  } });
  hmacSecret = pluginResponse.body.hmac_secret;
  assert.ok(hmacSecret && pluginResponse.body.api_key, "plugin registration must return one-time credentials");
  webhookTargets.set("/events", { secret: hmacSecret, behavior: "validOnly" });
  const plugin = pluginResponse.body.plugin;

  const accounts = await api("GET", "/api/v1/accounting/accounts?page=1&per_page=100", { token });
  const accountByCode = Object.fromEntries(accounts.body.items.map((account) => [account.code, account]));
  for (const code of ["1001", "1002", "1101", "1201", "4001", "5101"]) assert.ok(accountByCode[code], `missing account ${code}`);

  browser = await puppeteer.launch({ executablePath: evidence.chrome_path, headless: true,
    userDataDir: join(chromeProfileRoot, "browser"),
    args: ["--no-sandbox", "--disable-setuid-sandbox", "--disable-dev-shm-usage"], env: { ...process.env, TZ: process.env.TZ } });
  if (process.env.E2E_ORPHAN_FIXTURE === "1") {
    const fixturePid = startOrphanChromeFixture(evidence.chrome_path);
    await waitFor(() => findOrphanedChromes({ profileRoot: chromeProfileRoot, startedAt })
      .some(({ pid }) => pid === fixturePid), "detached orphan fixture", 10000);
    evidence.steps.orphan_fixture = { pid: fixturePid, ppid: 1, profile: "injected-orphan" };
    log(`ORPHAN_FIXTURE_READY pid=${fixturePid} ppid=1 scope=current_run`);
  }
  const page = await browser.newPage();
  await page.setViewport({ width: 1280, height: 900 });
  await page.emulateTimezone(process.env.TZ);
  const browserSession = {
    token, refreshToken: login.body.refresh_token,
    config: {
      storeId: setupResult.store.id, storeName: setupResult.store.name,
      warehouseId: setupResult.warehouse.id, warehouseName: setupResult.warehouse.name,
      cashAccountId: accountByCode["1001"].id, bankAccountId: accountByCode["1002"].id,
      receivableAccountId: accountByCode["1101"].id, webAdminUrl: "/", paperSize: "80mm",
    },
  };
  const installBrowserSession = (targetPage) => targetPage.evaluateOnNewDocument((session) => {
    localStorage.setItem("open-lemontree.token", session.token);
    localStorage.setItem("open-lemontree.refresh-token", session.refreshToken);
    localStorage.setItem("open-lemontree.pos.terminal", JSON.stringify(session.config));
  }, browserSession);
  await installBrowserSession(page);

  // Step 4：真 UI 掃同一條碼三次、真 checkout HTTP 201；不 intercept、不 mock API。
  await page.goto(`${webOrigin}/#/p/register`, { waitUntil: "networkidle0" });
  await page.waitForSelector('[aria-label="條碼掃描"]', { timeout: 20000 });
  await page.waitForSelector(`[aria-label="加入 E2E 金路商品"]`, { timeout: 20000 });
  const order = await checkoutThroughUi(page, barcode);
  assert.equal(order.status, "completed");
  assert.equal(order.lines.length, 1);
  assertDecimal(order.lines[0].quantity, 3, "POS quantity");
  assertDecimal(order.total, 75, "POS total");
  assertDecimal(order.lines[0].cogs_total, 40, "FIFO COGS");
  assert.equal(order.lines[0].fifo_allocations.length, 2, "sale must consume two FIFO layers");
  log(`HTTP_ASSERT browser POST /api/v1/pos/checkout status=201 order_id=${order.id} order_no=${order.order_no}`);

  const saleDb = dbEvidence("pos_sale", `select json_build_object(
    'status',(select status from sales_orders where id='${order.id}'),
    'balance',(select quantity::text from warehouse_stock_balances where warehouse_id='${setupResult.warehouse.id}' and product_id='${product.id}'),
    'sale_ledger',(select json_build_object('quantity',quantity::text,'unit_cost',unit_cost::text,'reference_id',reference_id) from stock_ledger where product_id='${product.id}' and movement_type='pos_sale'),
    'remaining_layers',(select coalesce(json_agg(json_build_object('remaining_qty',remaining_qty::text,'unit_cost',unit_cost::text) order by received_at,id),'[]') from fifo_cost_layers where product_id='${product.id}'),
    'journal',(select coalesce(json_agg(json_build_object('code',a.code,'debit',(case when jl.side='debit' then jl.amount else 0 end)::text,'credit',(case when jl.side='credit' then jl.amount else 0 end)::text) order by a.code,jl.id),'[]') from journal_lines jl join accounts a on a.id=jl.account_id where jl.entry_id='${order.journal_entry_id}'),
    'audit',(select json_build_object('action',action,'entity_id',entity_id) from audit_logs where action='pos.checkout.completed' and entity_id='${order.id}'));`);
  assert.equal(saleDb.status, "completed");
  assertDecimal(saleDb.balance, 3, "post-sale balance");
  assertDecimal(saleDb.sale_ledger.quantity, -3, "sale ledger quantity");
  assert.equal(saleDb.sale_ledger.reference_id, order.id);
  assertDecimal(saleDb.remaining_layers[0].remaining_qty, 0, "FIFO layer A remaining");
  assertDecimal(saleDb.remaining_layers[1].remaining_qty, 3, "FIFO layer B remaining");
  const journal = Object.fromEntries(saleDb.journal.map((line) => [line.code, line]));
  for (const [code, debit, credit] of [["1001", 75, 0], ["4001", 0, 75], ["5101", 40, 0], ["1201", 0, 40]]) {
    assert.ok(journal[code], `missing journal account ${code}`);
    assertDecimal(journal[code].debit, debit, `${code} debit`);
    assertDecimal(journal[code].credit, credit, `${code} credit`);
  }
  assertDecimal(saleDb.journal.reduce((sum, line) => sum + Number(line.debit), 0),
    saleDb.journal.reduce((sum, line) => sum + Number(line.credit), 0), "journal debit=credit");
  assert.equal(saleDb.audit.action, "pos.checkout.completed");
  log(`STEP4_PASS order=${order.order_no} total=75 COGS=40 stock=3 journal=balanced audit=${saleDb.audit.action}`);

  // Step 5：另一個真 UI tab 做日結，原 tab 保留成功收據供下一步列印。
  const summaryPage = await browser.newPage();
  await summaryPage.setViewport({ width: 1280, height: 900 });
  await summaryPage.emulateTimezone(process.env.TZ);
  await installBrowserSession(summaryPage);
  const expectedRange = localDayRange(new Date());
  const dayCloseResponsePromise = summaryPage.waitForResponse((response) =>
    new URL(response.url()).pathname === "/api/v1/pos/day-close", { timeout: 20000 });
  const entriesResponsePromise = summaryPage.waitForResponse((response) =>
    new URL(response.url()).pathname === "/api/v1/pos/day-close/entries", { timeout: 20000 });
  await summaryPage.goto(`${webOrigin}/#/p/summary`, { waitUntil: "networkidle0" });
  const dayCloseResponse = await dayCloseResponsePromise;
  const entriesResponse = await entriesResponsePromise;
  assert.equal(dayCloseResponse.status(), 200);
  assert.equal(entriesResponse.status(), 200);
  const requestUrl = new URL(dayCloseResponse.request().url());
  assert.equal(requestUrl.searchParams.get("occurred_from"), expectedRange.from, "browser must send local midnight converted to UTC");
  assert.equal(requestUrl.searchParams.get("occurred_to"), expectedRange.to, "browser must send local 23:59:59.999 converted to UTC");
  const summary = await dayCloseResponse.json();
  const entries = await entriesResponse.json();
  assertDecimal(summary.gross_sales, 75, "day gross");
  assertDecimal(summary.net_income, 75, "day net income");
  assertDecimal(summary.cogs_total, 40, "day COGS");
  assertDecimal(summary.gross_profit, 35, "day gross profit");
  assert.equal(summary.sale_count, 1);
  assert.equal(summary.return_count, 0);
  const sums = entries.items.reduce((acc, entry) => {
    for (const key of ["gross_sales", "discount_total", "refund_total", "net_income"]) acc[key] += Number(entry[key]);
    acc.sale_count += entry.sale_count;
    acc.return_count += entry.return_count;
    return acc;
  }, { gross_sales: 0, discount_total: 0, refund_total: 0, net_income: 0, sale_count: 0, return_count: 0 });
  for (const key of Object.keys(sums)) assertDecimal(summary[key], sums[key], `day-close ${key}=sum(entries)`);
  assertDecimal(summary.payments.find((payment) => payment.method === "cash").net_received, 75, "cash detail");
  evidence.steps.day_close = { timezone: process.env.TZ, local_date: expectedRange.date,
    expected_from: expectedRange.from, expected_to: expectedRange.to,
    actual_from: requestUrl.searchParams.get("occurred_from"), actual_to: requestUrl.searchParams.get("occurred_to"),
    http: dayCloseResponse.status(), entries_http: entriesResponse.status(), summary, detail_sums: sums };
  log(`STEP5_PASS timezone=${process.env.TZ} from=${expectedRange.from} to=${expectedRange.to} totals_equal_details=true`);

  // Step 6：同一條真 UI 流程逐個紙張結帳及列印；寬高都對物理 mm 常數，唔係自己比自己。
  await printReceiptPdf(page, order.order_no, "80mm");
  for (const paper of ["58mm", "A4"]) {
    await api("POST", "/api/v1/inventory/receipts", { token, expected: [201], body: {
      warehouse_id: setupResult.warehouse.id, product_id: product.id, quantity: "3.0000", unit_cost: "20.0000",
    } });
    browserSession.config.paperSize = paper;
    const paperPage = await browser.newPage();
    await paperPage.setViewport({ width: 1280, height: 900 });
    await paperPage.emulateTimezone(process.env.TZ);
    await installBrowserSession(paperPage);
    await paperPage.goto(`${webOrigin}/#/p/register`, { waitUntil: "networkidle0" });
    await paperPage.waitForSelector('[aria-label="條碼掃描"]', { timeout: 20000 });
    await paperPage.waitForSelector(`[aria-label="加入 E2E 金路商品"]`, { timeout: 20000 });
    const additionalOrder = await checkoutThroughUi(paperPage, barcode);
    await printReceiptPdf(paperPage, additionalOrder.order_no, paper);
  }
  log("STEP6_PASS papers=80mm,58mm,A4 pages_each=1 width_height_text_verified=true");

  // S1：部分退貨必須退回原銷售 FIFO 第一層（2@10、1@20 中退 1 件＝@10），收入及 COGS 反分錄同時平衡。
  const returnedResponse = await api("POST", `/api/v1/pos/orders/${order.id}/returns`, {
    token, expected: [201], idempotencyKey: `e2e-s1-return-${runId}`,
    body: { lines: [{ original_line_id: order.lines[0].id, quantity: "1.0000" }] },
  });
  const returned = returnedResponse.body;
  assertDecimal(returned.refund_amount, 25, "S1 refund amount");
  assertDecimal(returned.cogs_amount, 10, "S1 original-layer FIFO COGS");
  assert.equal(returned.lines.length, 1);
  assert.equal(returned.lines[0].fifo_allocations.length, 1);
  assert.equal(returned.lines[0].fifo_allocations[0].layer_id, order.lines[0].fifo_allocations[0].layer_id,
    "S1 must restore the original first FIFO layer, not a current/replacement layer");
  assertDecimal(returned.lines[0].fifo_allocations[0].unit_cost, 10, "S1 original layer unit cost");
  assertDecimal(returned.lines[0].fifo_allocations[0].cost, 10, "S1 original layer cost");
  const returnDb = dbEvidence("s1_partial_return", `select json_build_object(
    'status',(select status from sales_orders where id='${order.id}'),
    'refunded_total',(select refunded_total::text from sales_orders where id='${order.id}'),
    'balance',(select quantity::text from warehouse_stock_balances where warehouse_id='${setupResult.warehouse.id}' and product_id='${product.id}'),
    'ledger',(select json_build_object('quantity',quantity::text,'unit_cost',unit_cost::text,'total_cost',total_cost::text,'reference_id',reference_id) from stock_ledger where movement_type='pos_return' and reference_id='${returned.id}'),
    'restored_layer',(select json_build_object('remaining_qty',remaining_qty::text,'unit_cost',unit_cost::text) from fifo_cost_layers where id='${order.lines[0].fifo_allocations[0].layer_id}'),
    'journal',(select coalesce(json_agg(json_build_object('code',a.code,'debit',(case when jl.side='debit' then jl.amount else 0 end)::text,'credit',(case when jl.side='credit' then jl.amount else 0 end)::text) order by a.code,jl.id),'[]') from journal_lines jl join accounts a on a.id=jl.account_id join journal_entries je on je.id=jl.entry_id where je.source_type='pos_return' and je.source_id='${returned.id}'),
    'audit',(select json_build_object('action',action,'entity_id',entity_id) from audit_logs where action='pos.return.completed' and entity_id='${returned.id}'));`);
  assert.equal(returnDb.status, "partially_refunded");
  assertDecimal(returnDb.refunded_total, 25, "S1 sales_orders.refunded_total");
  assertDecimal(returnDb.balance, 4, "S1 returned stock balance");
  assertDecimal(returnDb.ledger.quantity, 1, "S1 return ledger quantity");
  assertDecimal(returnDb.ledger.unit_cost, 10, "S1 return ledger unit cost");
  assertDecimal(returnDb.ledger.total_cost, 10, "S1 return ledger total cost");
  assert.equal(returnDb.ledger.reference_id, returned.id);
  assertDecimal(returnDb.restored_layer.remaining_qty, 1, "S1 restored original layer remaining quantity");
  assertDecimal(returnDb.restored_layer.unit_cost, 10, "S1 restored original layer cost");
  const returnJournal = Object.fromEntries(returnDb.journal.map((line) => [line.code, line]));
  assert.deepEqual(Object.keys(returnJournal).sort(), ["1001", "1201", "4002", "5101"], "S1 pos_return accounts");
  for (const [code, debit, credit] of [["1001", 0, 25], ["4002", 25, 0], ["1201", 10, 0], ["5101", 0, 10]]) {
    assertDecimal(returnJournal[code].debit, debit, `S1 ${code} debit`);
    assertDecimal(returnJournal[code].credit, credit, `S1 ${code} credit`);
  }
  assertDecimal(returnDb.journal.reduce((sum, line) => sum + Number(line.debit), 0),
    returnDb.journal.reduce((sum, line) => sum + Number(line.credit), 0), "S1 return journal debit=credit");
  assert.equal(returnDb.audit.action, "pos.return.completed");
  assert.equal(returnDb.audit.entity_id, returned.id);
  evidence.steps.s1_partial_return.http = returnedResponse.status;
  evidence.steps.s1_partial_return.response = { refund_amount: returned.refund_amount, cogs_amount: returned.cogs_amount,
    fifo_allocations: returned.lines[0].fifo_allocations };
  log(`S1_PASS http=201 return_id=${returned.id} refund=25 fifo_layer=${returned.lines[0].fifo_allocations[0].layer_id} unit_cost=10 stock=4 journal=balanced audit=pos.return.completed`);

  // S2：pending 開單不動庫存／分錄；取消後同 key checkout 必須仍被狀態機拒絕。
  const pendingKey = `e2e-s2-pending-${runId}`;
  const pendingInput = posInput({ storeId: setupResult.store.id, warehouseId: setupResult.warehouse.id,
    productId: product.id, cashAccountId: accountByCode["1001"].id });
  const pendingResponse = await api("POST", "/api/v1/pos/orders", {
    token, expected: [201], idempotencyKey: pendingKey, body: pendingInput,
  });
  const pendingOrder = pendingResponse.body;
  assert.equal(pendingOrder.status, "pending");
  assert.equal(pendingOrder.journal_entry_id, null);
  const cancelResponse = await api("POST", `/api/v1/pos/orders/${pendingOrder.id}/cancel`, { token, idempotencyKey: pendingKey });
  assert.equal(cancelResponse.body.status, "cancelled");
  const cancelledCheckout = await api("POST", `/api/v1/pos/orders/${pendingOrder.id}/checkout`, {
    token, expected: [409, 422], idempotencyKey: pendingKey,
  });
  const cancelDb = dbEvidence("s2_cancel_pending", `select json_build_object(
    'status',(select status from sales_orders where id='${pendingOrder.id}'),
    'journal_entry_id',(select journal_entry_id from sales_orders where id='${pendingOrder.id}'),
    'journal_count',(select count(*) from journal_entries where source_type='pos_sale' and source_id='${pendingOrder.id}'),
    'ledger_count',(select count(*) from stock_ledger where reference_type='pos_sale' and reference_id='${pendingOrder.id}'),
    'balance',(select quantity::text from warehouse_stock_balances where warehouse_id='${setupResult.warehouse.id}' and product_id='${product.id}'),
    'audit_actions',(select coalesce(json_agg(action order by occurred_at,id),'[]') from audit_logs where entity_type='sales_order' and entity_id='${pendingOrder.id}'),
    'success_checkout_audit_count',(select count(*) from audit_logs where action in('pos.checkout.completed','pos.order.completed') and entity_id='${pendingOrder.id}'));`);
  assert.equal(cancelDb.status, "cancelled");
  assert.equal(cancelDb.journal_entry_id, null);
  assert.equal(Number(cancelDb.journal_count), 0, "cancelled pending order must have zero journal entries");
  assert.equal(Number(cancelDb.ledger_count), 0, "cancelled pending order must have zero stock movements");
  assertDecimal(cancelDb.balance, 4, "S2 cancel leaves stock unchanged after S1");
  assert.deepEqual(cancelDb.audit_actions, ["pos.order.created", "pos.order.cancelled"]);
  assert.equal(Number(cancelDb.success_checkout_audit_count), 0);
  evidence.steps.s2_cancel_pending.pending_http = pendingResponse.status;
  evidence.steps.s2_cancel_pending.cancel_http = cancelResponse.status;
  evidence.steps.s2_cancel_pending.rejected_checkout_http = cancelledCheckout.status;
  log(`S2_PASS pending_http=201 cancel_http=200 checkout_after_cancel_http=${cancelledCheckout.status} journal=0 ledger=0 stock=4 audit=created,cancelled`);

  // S3：第二門店真有一張單；只綁店 A 的收銀員寫店 B 403、列表及錯誤信封零洩漏。
  const storeB = (await api("POST", "/api/v1/identity/stores", { token, expected: [201], body: {
    code: `E2E-S02-${runId}`, name: "E2E 店 B 機密門店", default_pos_warehouse_id: null,
  } })).body;
  const warehouseB = (await api("POST", "/api/v1/identity/warehouses", { token, expected: [201], body: {
    store_id: storeB.id, code: `E2E-WH02-${runId}`, name: "E2E 店 B 機密倉", is_default: true, allow_negative_stock: false,
  } })).body;
  const cashierRole = (await api("POST", "/api/v1/identity/roles", { token, expected: [201], body: {
    name: `E2E 店 A 收銀 ${runId}`, description: "only store A POS", permissions: ["pos:create", "pos:read"],
  } })).body;
  const cashierPassword = "E2E-Cashier-Str0ng!2026";
  const cashier = (await api("POST", "/api/v1/identity/employees", { token, expected: [201], body: {
    name: "E2E 店 A 收銀員", email: `e2e-cashier-${runId}@lemon.test`, password: cashierPassword,
    role_id: cashierRole.id, store_ids: [setupResult.store.id], warehouse_ids: [setupResult.warehouse.id],
  } })).body;
  const cashierLogin = await api("POST", "/api/v1/auth/login", { body: { email: cashier.email, password: cashierPassword } });
  const cashierToken = cashierLogin.body.token;
  coverageSecrets.push({ source: "scoped cashier password", value: cashierPassword },
    { source: "scoped cashier access credential", value: cashierToken },
    { source: "scoped cashier refresh credential", value: cashierLogin.body.refresh_token });
  const orderB = (await api("POST", "/api/v1/pos/orders", { token, expected: [201], idempotencyKey: `e2e-s3-store-b-${runId}`,
    body: posInput({ storeId: storeB.id, warehouseId: warehouseB.id, productId: product.id, cashAccountId: accountByCode["1001"].id }),
  })).body;
  const deniedBWrite = await api("POST", "/api/v1/pos/orders", { token: cashierToken, expected: [403], idempotencyKey: `e2e-s3-denied-${runId}`,
    body: posInput({ storeId: storeB.id, warehouseId: warehouseB.id, productId: product.id, cashAccountId: accountByCode["1001"].id }),
  });
  const deniedBList = await api("GET", `/api/v1/pos/orders?store_id=${storeB.id}&page=1&per_page=100`, { token: cashierToken, expected: [403] });
  const nonexistentStore = randomUUID();
  const deniedUnknownList = await api("GET", `/api/v1/pos/orders?store_id=${nonexistentStore}&page=1&per_page=100`, { token: cashierToken, expected: [403] });
  for (const response of [deniedBWrite, deniedBList, deniedUnknownList]) {
    assert.equal(response.body.code, "AUTH_SCOPE_DENIED");
    for (const forbidden of [storeB.id, storeB.name, warehouseB.id, orderB.id, orderB.order_no]) {
      assert.ok(!response.text.includes(forbidden), `scope error leaked store B data: ${forbidden}`);
    }
  }
  assert.equal(deniedBList.body.message, deniedUnknownList.body.message,
    "existing and nonexistent out-of-scope stores must have indistinguishable error messages");
  assert.deepEqual(deniedBList.body.details ?? null, deniedUnknownList.body.details ?? null,
    "existing and nonexistent out-of-scope stores must have indistinguishable error details");
  const cashierList = await api("GET", "/api/v1/pos/orders?page=1&per_page=100", { token: cashierToken });
  assert.ok(cashierList.body.items.length > 0, "scoped cashier fixture must include store A orders");
  for (const item of cashierList.body.items) {
    assert.equal(item.store_id, setupResult.store.id, "cashier list leaked another store");
    assert.ok(![orderB.id, orderB.order_no].includes(item.id) && item.order_no !== orderB.order_no);
  }
  for (const forbidden of [storeB.id, storeB.name, warehouseB.id, orderB.id, orderB.order_no]) {
    assert.ok(!cashierList.text.includes(forbidden), `cashier list leaked store B data: ${forbidden}`);
  }
  const scopeDb = dbEvidence("s3_scope_isolation", `select json_build_object(
    'store_b_order_count',(select count(*) from sales_orders where store_id='${storeB.id}'),
    'store_a_order_count',(select count(*) from sales_orders where store_id='${setupResult.store.id}'),
    'cashier_audit_actions',(select coalesce(json_agg(distinct action),'[]') from audit_logs where actor_id='${cashier.id}'),
    'cashier_success_business_audits',(select count(*) from audit_logs where actor_id='${cashier.id}' and action<>'auth.login'));`);
  assert.equal(Number(scopeDb.store_b_order_count), 1, "denied cashier write must not add a store B order");
  assert.equal(Number(cashierList.body.total), Number(scopeDb.store_a_order_count), "list total must contain only store A");
  assert.deepEqual(scopeDb.cashier_audit_actions, ["auth.login"]);
  assert.equal(Number(scopeDb.cashier_success_business_audits), 0);
  evidence.steps.s3_scope_isolation.denied_write = { http: deniedBWrite.status, code: deniedBWrite.body.code };
  evidence.steps.s3_scope_isolation.denied_existing_vs_unknown = {
    existing_http: deniedBList.status, unknown_http: deniedUnknownList.status,
    same_message: deniedBList.body.message === deniedUnknownList.body.message,
  };
  evidence.steps.s3_scope_isolation.list = { http: cashierList.status, total: cashierList.body.total, store_a_only: true };
  log(`S3_PASS cross_store_write=403 cross_store_list=403 list_total=${cashierList.body.total} store_b_leaks=0 error_existence_oracle=false business_audit=0`);

  // S4：401／403 都在 handler 前被擋；關鍵業務表及 audit 行數必須完全不變。
  const readerRole = (await api("POST", "/api/v1/identity/roles", { token, expected: [201], body: {
    name: `E2E 唯讀收銀 ${runId}`, description: "POS read only", permissions: ["pos:read"],
  } })).body;
  const readerPassword = "E2E-Reader-Str0ng!2026";
  const reader = (await api("POST", "/api/v1/identity/employees", { token, expected: [201], body: {
    name: "E2E 唯讀收銀員", email: `e2e-reader-${runId}@lemon.test`, password: readerPassword,
    role_id: readerRole.id, store_ids: [setupResult.store.id], warehouse_ids: [setupResult.warehouse.id],
  } })).body;
  const readerLogin = await api("POST", "/api/v1/auth/login", { body: { email: reader.email, password: readerPassword } });
  const readerToken = readerLogin.body.token;
  coverageSecrets.push({ source: "read-only cashier password", value: readerPassword },
    { source: "read-only cashier access credential", value: readerToken },
    { source: "read-only cashier refresh credential", value: readerLogin.body.refresh_token });
  const zeroChangeSql = `select json_build_object(
    'products',(select count(*) from products),'sales_orders',(select count(*) from sales_orders),
    'sales_order_lines',(select count(*) from sales_order_lines),'sales_payments',(select count(*) from sales_payments),
    'stock_ledger',(select count(*) from stock_ledger),'journal_entries',(select count(*) from journal_entries),
    'journal_lines',(select count(*) from journal_lines),'audit_logs',(select count(*) from audit_logs));`;
  const beforeDenied = dbJson(zeroChangeSql);
  const unauthenticated = await api("POST", "/api/v1/pos/orders", { expected: [401], idempotencyKey: `e2e-s4-no-token-${runId}`, body: pendingInput });
  const forbidden = await api("POST", "/api/v1/pos/orders", { token: readerToken, expected: [403], idempotencyKey: `e2e-s4-read-only-${runId}`, body: pendingInput });
  const afterDenied = dbJson(zeroChangeSql);
  assert.deepEqual(afterDenied, beforeDenied, "401/403 must leave every key business table and audit count unchanged");
  const deniedAudits = dbJson(`select json_build_object(
    'unauthenticated_success',(select count(*) from audit_logs where action in('pos.order.created','pos.checkout.completed') and actor_id is null),
    'reader_business_success',(select count(*) from audit_logs where actor_id='${reader.id}' and action<>'auth.login'));`);
  assert.equal(Number(deniedAudits.unauthenticated_success), 0);
  assert.equal(Number(deniedAudits.reader_business_success), 0);
  evidence.steps.s4_auth_zero_change = { unauthenticated_http: unauthenticated.status, forbidden_http: forbidden.status,
    before: beforeDenied, after: afterDenied, successful_denied_audits: deniedAudits };
  log(`S4_PASS no_token=401 read_only_token=403 db_before_equals_after=true successful_denied_audits=0`);

  // S7：只聚焦一次，之後不中斷地輸入 barcode+Enter；每次 API scan 完成後焦點必須仍在條碼框。
  const scanPage = await browser.newPage();
  await scanPage.setViewport({ width: 1280, height: 900 });
  await scanPage.emulateTimezone(process.env.TZ);
  await installBrowserSession(scanPage);
  await scanPage.goto(`${webOrigin}/#/p/register`, { waitUntil: "networkidle0" });
  await scanPage.waitForSelector('[aria-label="條碼掃描"]', { timeout: 20000 });
  await scanPage.waitForSelector(`[aria-label="加入 E2E 金路商品"]`, { timeout: 20000 });
  await scanPage.focus('[aria-label="條碼掃描"]');
  const scanStates = [];
  for (let quantity = 1; quantity <= 3; quantity += 1) {
    await scanPage.keyboard.type(barcode, { delay: 0 });
    await scanPage.keyboard.press("Enter");
    await scanPage.waitForFunction((wanted) => document.body.innerText.includes(wanted), { timeout: 15000 }, `已選 ${quantity}.0000`);
    const state = await scanPage.evaluate(() => ({
      active_aria: document.activeElement?.getAttribute("aria-label"),
      active_value: document.activeElement?.value,
      cart_line_inputs: document.querySelectorAll('input[aria-label="E2E 金路商品 行折扣"]').length,
    }));
    assert.equal(state.active_aria, "條碼掃描", `S7 scan ${quantity}: barcode focus was lost`);
    assert.equal(state.active_value, "", `S7 scan ${quantity}: scanner input was not cleared`);
    assert.equal(state.cart_line_inputs, 1, `S7 scan ${quantity}: identical scans must remain one cart line`);
    scanStates.push({ quantity, ...state });
  }
  await scanPage.close();
  evidence.steps.s7_fast_keyboard_wedge = { scans: scanStates, refocused_manually_between_scans: false, final_quantity: 3, cart_lines: 1 };
  log("S7_PASS rapid_barcode_enter_scans=3 focus_after_each=條碼掃描 input_cleared=true cart_lines=1 final_quantity=3");

  // S6：前一日開單、今日全退；兩日均以 summary／entries／獨立 SQL 三方逐欄對帳。
  const crossDayProduct = (await api("POST", "/api/v1/catalog/products", { token, expected: [201], body: {
    sku: `E2E-CROSS-DAY-${runId}`, barcode: `4897${String(Date.now()).slice(-9)}`, name: "E2E 跨日退貨商品",
    price: "40.0000", currency: "HKD", unit: "件", custom_fields: {},
  } })).body;
  await api("POST", "/api/v1/inventory/receipts", { token, expected: [201], body: {
    warehouse_id: setupResult.warehouse.id, product_id: crossDayProduct.id, quantity: "1.0000", unit_cost: "12.0000",
  } });
  const crossDayOrderResponse = await api("POST", "/api/v1/pos/checkout", { token, expected: [201], idempotencyKey: `e2e-s6-sale-${runId}`,
    body: posInput({ storeId: setupResult.store.id, warehouseId: setupResult.warehouse.id,
      productId: crossDayProduct.id, cashAccountId: accountByCode["1001"].id, unitPrice: "40.0000" }),
  });
  const crossDayOrder = crossDayOrderResponse.body;
  const crossDayReturnResponse = await api("POST", `/api/v1/pos/orders/${crossDayOrder.id}/returns`, {
    token, expected: [201], idempotencyKey: `e2e-s6-return-${runId}`,
    body: { lines: [{ original_line_id: crossDayOrder.lines[0].id, quantity: "1.0000" }] },
  });
  const crossDayReturn = crossDayReturnResponse.body;
  const returnNow = new Date();
  const todayRange = localDayRange(returnNow);
  const todayMidnight = new Date(todayRange.from);
  const previousRange = localDayRange(new Date(todayMidnight.getTime() - 86400000));
  const previousOccurredAt = new Date(todayMidnight.getTime() - 12 * 3600000).toISOString();
  const returnOccurredAt = returnNow.toISOString();
  psql(dbName, `alter table sales_orders disable trigger sales_orders_update_guard;
    alter table sales_returns disable trigger sales_returns_update_guard;
    update sales_orders set occurred_at='${previousOccurredAt}'::timestamptz where id='${crossDayOrder.id}';
    update sales_returns set occurred_at='${returnOccurredAt}'::timestamptz where id='${crossDayReturn.id}';
    alter table sales_orders enable trigger sales_orders_update_guard;
    alter table sales_returns enable trigger sales_returns_update_guard;`);
  const guardStates = dbJson(`select json_build_object(
    'orders',(select tgenabled from pg_trigger where tgname='sales_orders_update_guard' and tgrelid='sales_orders'::regclass),
    'returns',(select tgenabled from pg_trigger where tgname='sales_returns_update_guard' and tgrelid='sales_returns'::regclass),
    'sale_at',(select occurred_at from sales_orders where id='${crossDayOrder.id}'),
    'return_at',(select occurred_at from sales_returns where id='${crossDayReturn.id}'));`);
  assert.equal(guardStates.orders, "O", "S6 sales order immutable guard must be restored");
  assert.equal(guardStates.returns, "O", "S6 sales return immutable guard must be restored");
  const crossDayEvidence = { order_id: crossDayOrder.id, return_id: crossDayReturn.id,
    sale_http: crossDayOrderResponse.status, return_http: crossDayReturnResponse.status, previous_day: previousRange.date, return_day: todayRange.date,
    sale_occurred_at: previousOccurredAt, return_occurred_at: returnOccurredAt, guards_restored: guardStates, days: {} };
  for (const [label, range] of [["previous", previousRange], ["return", todayRange]]) {
    const window = await dayCloseWindow(token, setupResult.store.id, range);
    const sums = dayCloseSums(window.entries);
    for (const key of ["gross_sales", "discount_total", "refund_total", "net_income", "sale_count", "return_count"]) {
      assertDecimal(window.summary[key], sums[key], `S6 ${label} ${key}: summary=sum(entries)`);
    }
    const expected = dbJson(`with sale as (
      select o.id,o.subtotal,o.discount_total from sales_orders o where o.organization_id='${setupResult.organization.id}' and o.store_id='${setupResult.store.id}' and o.journal_entry_id is not null and o.occurred_at>='${range.from}'::timestamptz and o.occurred_at<='${range.to}'::timestamptz
    ), returned as (
      select r.id,r.refund_amount from sales_returns r join sales_orders ro on ro.id=r.original_order_id where r.organization_id='${setupResult.organization.id}' and ro.store_id='${setupResult.store.id}' and r.journal_entry_id is not null and r.occurred_at>='${range.from}'::timestamptz and r.occurred_at<='${range.to}'::timestamptz
    ), amounts as (
      select (select coalesce(sum(subtotal),0) from sale) as gross,
        (select coalesce(sum(discount_total),0) from sale) as discount,
        (select coalesce(sum(refund_amount),0) from returned) as refund,
        (select coalesce(sum(subtotal-discount_total),0) from sale) as sale_net,
        (select coalesce(sum(rl.gross_refund_amount-rl.discount_reversal_amount),0) from sales_return_lines rl join returned r on r.id=rl.return_id) as return_net,
        (select count(*) from sale) as sales,(select count(*) from returned) as returns,
        (select coalesce(sum(l.total_cost),0) from stock_ledger l join sale s on l.reference_type='pos_sale' and l.reference_id=s.id and l.movement_type='pos_sale') as sale_cogs,
        (select coalesce(sum(l.total_cost),0) from stock_ledger l join returned r on l.reference_type='pos_return' and l.reference_id=r.id and l.movement_type='pos_return') as return_cogs,
        (select coalesce(sum(p.amount),0) from sales_payments p join sale s on s.id=p.order_id where p.method='cash') as cash_gross
      ) select json_build_object('gross_sales',gross::text,'discount_total',discount::text,'refund_total',refund::text,
        'net_income',(sale_net-return_net)::text,'sale_count',sales,'return_count',returns,
        'cogs_total',(sale_cogs-return_cogs)::text,'gross_profit',(sale_net-return_net-sale_cogs+return_cogs)::text,
        'cash_gross',cash_gross::text,'cash_refund',refund::text,'cash_net',(cash_gross-refund)::text) from amounts;`);
    for (const key of ["gross_sales", "discount_total", "refund_total", "net_income", "sale_count", "return_count", "cogs_total", "gross_profit"]) {
      assertDecimal(window.summary[key], expected[key], `S6 ${label} ${key}: summary=independent SQL`);
    }
    const cash = window.summary.payments.find((payment) => payment.method === "cash");
    assert.ok(cash, `S6 ${label} cash payment summary missing`);
    assertDecimal(cash.gross_received, expected.cash_gross, `S6 ${label} cash gross`);
    assertDecimal(cash.refunded, expected.cash_refund, `S6 ${label} cash refund`);
    assertDecimal(cash.net_received, expected.cash_net, `S6 ${label} cash net`);
    const ids = window.entries.items.map((entry) => entry.id);
    if (label === "previous") {
      assert.ok(ids.includes(crossDayOrder.id), "previous day must contain the original sale");
      assert.ok(!ids.includes(crossDayReturn.id), "previous day must not contain today's return");
      assertDecimal(window.summary.gross_sales, 40, "S6 previous-day gross");
      assertDecimal(window.summary.refund_total, 0, "S6 previous-day refund");
      assertDecimal(window.summary.net_income, 40, "S6 previous-day net");
      assertDecimal(window.summary.cogs_total, 12, "S6 previous-day COGS");
      assert.equal(window.summary.sale_count, 1);
      assert.equal(window.summary.return_count, 0);
    } else {
      assert.ok(ids.includes(crossDayReturn.id), "return day must contain the full return");
      assert.ok(!ids.includes(crossDayOrder.id), "return day must not duplicate the previous-day sale");
    }
    crossDayEvidence.days[label] = { date: range.date, from: range.from, to: range.to,
      summary_http: window.summary_http, entries_http: window.entries_http,
      summary: window.summary, detail_sums: sums, independent_sql: expected };
    log(`S6_${label.toUpperCase()}_PASS date=${range.date} gross=${window.summary.gross_sales} discount=${window.summary.discount_total} refund=${window.summary.refund_total} net=${window.summary.net_income} cogs=${window.summary.cogs_total} sale=${window.summary.sale_count} return=${window.summary.return_count} summary_equals_details_equals_sql=true`);
  }
  evidence.steps.s6_cross_day_return = crossDayEvidence;

  // S5：真實 DB trigger 令 audit INSERT 失敗；商品 update 必須 HTTP 500 且業務 row 原封不動。
  const auditBeforeFailure = Number(dbJson("select json_build_object('count',count(*)::int) from audit_logs;").count);
  const productBeforeFailure = dbJson(`select row_to_json(p) from products p where id='${product.id}';`);
  psql(dbName, `create function e2e_reject_audit_log() returns trigger language plpgsql as $$
    begin raise exception 'e2e forced audit insert failure'; end; $$;
    create trigger e2e_force_audit_failure before insert on audit_logs for each row execute function e2e_reject_audit_log();`);
  let failedAuditResponse;
  try {
    failedAuditResponse = await api("PUT", `/api/v1/catalog/products/${product.id}`, {
      token, expected: [200, 500], body: productUpdateInput(product, "E2E 審計失敗不得改名"),
    });
  } finally {
    psql(dbName, `drop trigger if exists e2e_force_audit_failure on audit_logs;
      drop function if exists e2e_reject_audit_log();`);
  }
  assert.equal(failedAuditResponse.status, 500, "audit insert failure must surface HTTP 500");
  const productAfterFailure = dbJson(`select row_to_json(p) from products p where id='${product.id}';`);
  const auditAfterFailure = Number(dbJson("select json_build_object('count',count(*)::int) from audit_logs;").count);
  assert.deepEqual(productAfterFailure, productBeforeFailure, "audit failure must roll back the product update byte-for-byte at row JSON level");
  assert.ok(Number.isInteger(auditBeforeFailure) && Number.isInteger(auditAfterFailure), "S5 audit counts must be real DB integers");
  assert.equal(auditAfterFailure, auditBeforeFailure, "failed audit attempt must leave zero audit rows");
  const recoveredUpdate = await api("PUT", `/api/v1/catalog/products/${product.id}`, {
    token, body: productUpdateInput(product, "E2E 審計恢復後改名成功"),
  });
  assert.equal(recoveredUpdate.body.name, "E2E 審計恢復後改名成功");
  const recoveryDb = dbEvidence("s5_audit_rollback", `select json_build_object(
    'name',(select name from products where id='${product.id}'),
    'recovery_audit_count',(select count(*) from audit_logs where action='catalog.product.updated' and entity_id='${product.id}' and after_snapshot->>'name'='E2E 審計恢復後改名成功'),
    'failure_trigger_count',(select count(*) from pg_trigger where tgname='e2e_force_audit_failure'));`);
  assert.equal(recoveryDb.name, "E2E 審計恢復後改名成功");
  assert.equal(Number(recoveryDb.recovery_audit_count), 1);
  assert.equal(Number(recoveryDb.failure_trigger_count), 0);
  evidence.steps.s5_audit_rollback.failure = { http: failedAuditResponse.status,
    product_before: productBeforeFailure, product_after: productAfterFailure,
    audit_before: auditBeforeFailure, audit_after: auditAfterFailure, business_row_unchanged: true };
  evidence.steps.s5_audit_rollback.recovery_http = recoveredUpdate.status;
  log(`S5_PASS forced_audit_insert_failure_http=500 product_before_equals_after=true audit_rows_added=0 recovery_http=${recoveredUpdate.status} recovery_audit=1 trigger_removed=true`);

  // Step 7：不能省略的 shipping-path 斷言——由 lt-server 自己啟動的 dispatcher 真送 HMAC 請求。
  const received = await waitFor(() => webhookRecords.find((record) =>
    record.event_type === "order.completed" && record.order_id === order.id), "signed order.completed webhook", 20000, 100);
  assert.equal(received.schema_version, "v1");
  assert.equal(received.signature_verified, true, "receiver must independently verify HMAC-SHA256 signature");
  assert.equal(received.timestamp_verified, true, "receiver must verify replay timestamp window");
  assert.match(received.signature, /^sha256=[0-9a-f]{64}$/);
  const delivery = dbEvidence("webhook_delivery", `select json_build_object(
    'event_id',event_id,'event_type',event_type,'status',status,'attempt_count',attempt_count,'last_status_code',last_status_code,
    'plugin_audit',(select action from audit_logs where action='plugins.plugin.registered' and entity_id='${plugin.id}'))
    from webhook_deliveries where plugin_id='${plugin.id}' and event_id='${received.event_id}';`);
  assert.equal(delivery.status, "delivered");
  assert.equal(Number(delivery.attempt_count), 1);
  assert.equal(Number(delivery.last_status_code), 200);
  assert.equal(delivery.plugin_audit, "plugins.plugin.registered");
  evidence.steps.webhook = { ...received, raw_body: undefined, signature: undefined, delivery };
  log(`STEP7_PASS dispatcher_delivered=true signature_verified=true attempt_count=1 http=200`);

  // W1-W4：原 8 階段／S1-S7 全部完成後，追加插件失敗、重放及跨組織永久守門。
  await runPluginFailureScenarios({
    api, accountByCode, adminPassword: "E2E-Str0ng-Passw0rd!2026", coverageSecrets,
    dbEvidence, dbJson, dbName, evidence, log, posInput, product, productUpdateInput,
    psql, runId, setupResult, token, waitFor, webhookBehavior, webhookPort, webhookRecords, webhookTargets,
  });

  // Step 8：audit 關鍵字 + credential 原值雙層掃描；只報來源及數目，唔將秘密複製入 evidence。
  const audit = dbEvidence("audit_final", `select json_build_object(
    'actions',(select coalesce(json_agg(distinct action),'[]') from audit_logs),
    'row_count',(select count(*) from audit_logs),
    'sensitive_hits',(select count(*) from audit_logs where audit_logs::text ~* '${sensitiveKeywordRegex}'));`);
  for (const action of ["setup.initialized", "auth.login", "catalog.product.created", "inventory.receipt.created",
    "pos.checkout.completed", "plugins.plugin.registered"]) {
    assert.ok(audit.actions.includes(action), `missing audit action ${action}`);
  }
  assert.equal(Number(audit.sensitive_hits), 0, "audit logs contain a sensitive keyword; inspect the audit payload without printing secrets");
  const storedSecrets = dbJson(`select coalesce(json_agg(json_build_object('source',source,'value',value)),'[]') from (
    select 'identity credential' as source,password_hash as value from users
    union all select 'refresh credential',token_hash from refresh_tokens
    union all select 'plugin API credential',api_key_hash from plugins
    union all select 'plugin HMAC credential',hmac_secret from plugin_secrets
    union all select 'plugin token credential',token_hash from plugin_api_tokens
    union all select 'webhook wire credential',signature from webhook_deliveries
    union all select 'webhook attempt credential',signature from webhook_delivery_attempts
    union all select 'webhook claim credential',claim_token::text from webhook_delivery_attempts
  ) credentials where value is not null and length(value)>=8;`);
  const adminCredentialUrl = new URL(adminRaw);
  secretCandidates = [...storedSecrets, ...coverageSecrets,
    { source: "database owner password", value: decodeURIComponent(adminCredentialUrl.password) },
    { source: "database credential template", value: adminRaw },
    { source: "access credential", value: token },
    { source: "browser refresh credential", value: login.body.refresh_token },
    { source: "plugin registration credential", value: pluginResponse.body.api_key },
    { source: "plugin registration HMAC", value: hmacSecret },
    { source: "runtime JWT key", value: "e2e-only-jwt-secret-0123456789abcdef0123456789abcdef" },
    { source: "runtime audit key", value: "e2e-only-audit-attestation-secret" },
    { source: "license private material", value: eeLicense.privateKey },
    { source: "license envelope", value: eeLicense.license },
    { source: "setup password", value: "E2E-Str0ng-Passw0rd!2026" },
  ];
  const auditSerialized = psql(dbName, "select coalesce(string_agg(audit_logs::text,E'\\n'),'') from audit_logs;");
  const auditExactFindings = scanSensitiveText(auditSerialized, secretCandidates).exactHits;
  assert.deepEqual(auditExactFindings, [], "a stored credential value leaked into audit rows");
  const artifactFindings = scanSecretArtifacts();
  assert.deepEqual(artifactFindings, [], `sensitive material leaked into evidence or text logs: ${JSON.stringify(artifactFindings)}`);
  secretScanCompleted = true;
  evidence.steps.secret_scan = {
    scope: ["audit rows", "identity and plugin credentials", "webhook authentication artifacts", "evidence", "runner and child text logs"],
    stored_values_checked: storedSecrets.length, keyword_hits: 0, exact_value_hits: 0,
  };
  log(`STEP8_PASS audit_actions=${JSON.stringify(audit.actions)} sensitive_hits=0 stored_values_checked=${storedSecrets.length} artifact_secret_hits=0`);
}

async function cleanup() {
  const problems = [];
  let browserPid = null;
  if (browser) {
    try {
      browserPid = browser.process()?.pid ?? null;
      await browser.close();
      log("BROWSER_STOP ok");
    } catch (error) { problems.push(`browser: ${error.message}`); }
  }
  for (const child of [...children].reverse()) {
    try { await stopChild(child); }
    catch (error) { problems.push(`${child.name}: ${error.message}`); }
  }
  if (mockServer) {
    try {
      await new Promise((resolveClose, rejectClose) => mockServer.close((error) => error ? rejectClose(error) : resolveClose()));
      log("MOCK_WEBHOOK_STOP ok");
    } catch (error) { problems.push(`mock webhook: ${error.message}`); }
  }
  if (databaseCreated) {
    try {
      psql("postgres", `drop database if exists "${dbName}" with (force);`);
      const remaining = psql("postgres", `select count(*) from pg_database where datname='${dbName}';`);
      assert.equal(remaining, "0", `drop DB verification for ${dbName}`);
      databaseCreated = false;
      log(`DB_DROP name=${dbName} verified=true`);
    } catch (error) { problems.push(`drop DB: ${error.message}`); }
  }
  let residualProcesses = null;
  let orphanResult = null;
  let portStates = null;
  let idle = "unknown";
  try {
    orphanResult = await reapOrphanedChromes({ profileRoot: chromeProfileRoot, startedAt });
    for (const failure of orphanResult.killFailures) problems.push(`orphan Chrome kill pid=${failure.pid}: ${failure.message}`);
    if (orphanResult.remaining) problems.push(`orphan Chrome still running: ${orphanResult.remainingPids.join(",")}`);
    if (orphanResult.orphans) problems.push(`current-run orphan Chrome detected (killed before reporting): ${orphanResult.detectedPids.join(",")}`);
  } catch (error) { problems.push(`orphan Chrome inspection: ${error.message}`); }
  log(`ORPHAN_ASSERT orphans=${orphanResult?.orphans ?? "unknown"} killed=${orphanResult?.killed ?? "unknown"} remaining=${orphanResult?.remaining ?? "unknown"} scope=current_run`);
  try {
    residualProcesses = findResidualProcesses([
      ...children.map(({ name, child }) => ({ name, pid: child.pid, pgid: child.pid })),
      { name: "chrome", pid: browserPid, pgid: null },
    ]);
  } catch (error) { problems.push(`process inspection: ${error.message}`); }
  try { portStates = await scanPorts([apiPort, webPort, webhookPort]); }
  catch (error) { problems.push(`port inspection: ${error.message}`); }
  try { idle = psql("postgres", `select count(*) from pg_stat_activity where datname='${dbName}' and state='idle in transaction';`); }
  catch (error) { problems.push(`idle transaction inspection: ${error.message}`); }
  const occupiedPorts = portStates?.filter(({ status }) => status === "occupied") ?? [];
  const unknownPorts = portStates?.filter(({ status }) => status === "unknown") ?? [];
  if (residualProcesses?.length) problems.push(`residual processes: ${residualProcesses.map(({ pid, command }) => `${pid}:${command}`).join(" | ")}`);
  if (occupiedPorts.length) problems.push(`occupied ports: ${occupiedPorts.map(({ port }) => port).join(",")}`);
  if (unknownPorts.length || !portStates) problems.push("one or more ports could not be verified free");
  if (!residualProcesses) problems.push("one or more processes could not be verified stopped");
  if (idle !== "0") problems.push(`idle in transaction for ${dbName}: ${idle}`);
  if (databaseCreated) problems.push(`database ${dbName} was not dropped`);
  log(`CLEANUP_ASSERT residual_processes=${residualProcesses?.length ?? "unknown"} occupied_ports=${occupiedPorts.length}${portStates ? "" : "+unknown"} unknown_ports=${unknownPorts.length}${portStates ? "" : "+unknown"} idle_in_transaction=${idle} database_dropped=${!databaseCreated}`);
  evidence.cleanup = { orphan_chrome: orphanResult, residual_processes: residualProcesses?.length ?? null,
    occupied_ports: occupiedPorts.length, unknown_ports: unknownPorts.length, idle_in_transaction: idle,
    database_dropped: !databaseCreated };
  if (problems.length) fail(`cleanup failed: ${problems.join("; ")}`);
}

try {
  await main();
} catch (error) {
  process.exitCode = 1;
  log(`E2E_FAIL ${redact(error.stack ?? error.message)}`);
  for (const child of children) {
    if (!child.exited) log(`PROCESS_DIAGNOSTIC ${child.name}\n${tail(child.path)}`);
  }
} finally {
  try { await cleanup(); }
  catch (error) {
    process.exitCode = 1;
    log(`E2E_CLEANUP_FAIL ${redact(error.stack ?? error.message)}`);
  }
}
evidence.duration_ms = Date.now() - startedAt;
evidence.webhook_records = sanitizedWebhookRecords();
if (secretScanCompleted) {
  const finalFindings = scanSecretArtifacts();
  evidence.secret_scan = { keyword_hits: finalFindings.reduce((sum, item) => sum + item.keywordHits.length, 0),
    exact_value_hits: finalFindings.reduce((sum, item) => sum + item.exactHits.length, 0) };
  if (finalFindings.length) {
    process.exitCode = 1;
    log(`E2E_SECRET_SCAN_FAIL ${JSON.stringify(finalFindings)}`);
  } else {
    log(`SECRET_SCAN_ASSERT keyword_hits=0 exact_value_hits=0 stored_values_checked=${secretCandidates.length} evidence_and_text_logs=true`);
  }
}
writeFileSync(join(artifactDir, `evidence-${runId}.json`), JSON.stringify(evidence, null, 2));
if (!process.exitCode) log(`E2E_PASS duration_ms=${evidence.duration_ms} evidence=${join(artifactDir, `evidence-${runId}.json`)}`);
else log(`E2E_EXIT code=${process.exitCode} duration_ms=${evidence.duration_ms}`);
