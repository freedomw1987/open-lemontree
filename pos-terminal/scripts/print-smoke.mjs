import { createServer } from "node:http";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import assert from "node:assert/strict";
import puppeteer from "puppeteer-core";
// 直接 import library entry，繞過 pdf-parse@1.1.1 在 ESM 下誤觸發的 index.js self-test。
import pdfParse from "pdf-parse/lib/pdf-parse.js";
import PDFJS from "pdf-parse/lib/pdf.js/v2.0.550/build/pdf.js";

const root = resolve(process.cwd());
const dist = join(root, "dist");
const paper = process.env.PAPER ?? "80mm";
assert.ok(["58mm", "80mm", "A4"].includes(paper), `PRINT_SMOKE_FATAL: PAPER must be 58mm, 80mm or A4; got ${paper}`);
const expectedWidthPt = { "58mm": 58 * 72 / 25.4, "80mm": 80 * 72 / 25.4, A4: 595.2756 }[paper];
const output = join("/tmp/pos-print-smoke", paper);
const orderNo = "POS-BROWSER-0001";
mkdirSync(output, { recursive: true });

function chromePath() {
  const candidates = [
    process.env.CHROME_PATH,
    process.env.PUPPETEER_EXECUTABLE_PATH,
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
    "/usr/bin/google-chrome",
    "/usr/bin/chromium",
    "/usr/bin/chromium-browser",
  ].filter(Boolean);
  const executable = candidates.find((candidate) => existsSync(candidate));
  if (!executable) {
    throw new Error("PRINT_SMOKE_FATAL: Chrome/Chromium not found. Set CHROME_PATH or PUPPETEER_EXECUTABLE_PATH. This is a hard failure, never a silent skip.");
  }
  return executable;
}

const product = {
  id: "20000000-0000-4000-8000-000000000001",
  sku: "TEST-SKU-1", barcode: "4890000000017", name: "測試商品", price: "12.3456",
  currency: "HKD", unit: "件", custom_fields: {},
};
const storeId = "10000000-0000-4000-8000-000000000001";
const order = {
  id: "30000000-0000-4000-8000-000000000001", organization_id: "30000000-0000-4000-8000-000000000002",
  order_no: orderNo, store_id: storeId, warehouse_id: "10000000-0000-4000-8000-000000000002",
  status: "completed", currency: "HKD", subtotal: "37.0368", discount_total: "1.6666",
  tax_total: "3.5370", shipping_total: "7.7777", total: "46.6849", paid_total: "46.6849",
  refunded_total: "0.0000", client_id: null, cashier_id: "30000000-0000-4000-8000-000000000003",
  idempotency_key: "print-smoke-key", journal_entry_id: "30000000-0000-4000-8000-000000000004",
  occurred_at: "2026-12-28T10:00:00Z",
  lines: [{
    id: "40000000-0000-4000-8000-000000000001", product_id: product.id, quantity: "3.0000",
    unit_price: "12.3456", discount_amount: "1.1111", order_discount_amount: "0.5555",
    gross_total: "37.0368", line_total: "35.3702", tax_amount: "3.5370", shipping_amount: "7.7777",
    cogs_total: "30.0000", refunded_quantity: "0.0000",
    fifo_allocations: [{ layer_id: "50000000-0000-4000-8000-000000000001", quantity: "3.0000", unit_cost: "10.0000", cost: "30.0000", received_at: "2026-12-01T00:00:00Z" }],
  }],
  payment: { id: "60000000-0000-4000-8000-000000000001", method: "cash", account_id: "10000000-0000-4000-8000-000000001001", amount: "46.6849", client_id: null },
};
const dayClose = {
  date: "2026-12-28", store_id: storeId, gross_sales: "800.0000", discount_total: "12.3456",
  refund_total: "100.0000", net_income: "700.0000", cogs_total: "70.0000", gross_profit: "630.0000",
  sale_count: 4, return_count: 1,
  payments: [
    { method: "cash", account_code: "1001", gross_received: "400.0000", refunded: "100.0000", net_received: "300.0000" },
    { method: "bank", account_code: "1002", gross_received: "200.0000", refunded: "0.0000", net_received: "200.0000" },
    { method: "receivable", account_code: "1101", gross_received: "200.0000", refunded: "0.0000", net_received: "200.0000" },
  ],
};

function apiBody(path) {
  if (path === "/api/v1/auth/me") return { id: "user-1", name: "陳大文", email: "cashier@example.test", role: "POS Cashier", organization_id: "org-1" };
  if (path === "/api/v1/pos/day-close") return dayClose;
  if (path === "/api/v1/pos/products") return { items: [product], total: 1, page: 1, per_page: 20, next_page: null, total_pages: 1 };
  if (path === "/api/v1/pos/orders") return { items: [], total: 0, page: 1, per_page: 20, next_page: null, total_pages: 0 };
  if (path === "/api/v1/pos/checkout") return order;
  if (path === "/api/v1/catalog/clients" || path === "/api/v1/catalog/custom-fields") return { items: [], total: 0, page: 1, page_size: 100, total_pages: 0 };
  return null;
}

const mime = { ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".css": "text/css; charset=utf-8", ".svg": "image/svg+xml" };
const server = createServer((request, response) => {
  const pathname = new URL(request.url ?? "/", "http://localhost").pathname;
  const candidate = pathname === "/" ? join(dist, "index.html") : join(dist, pathname.replace(/^\//, ""));
  const file = existsSync(candidate) && !candidate.endsWith("/") ? candidate : join(dist, "index.html");
  response.setHeader("content-type", mime[join(file).slice(file.lastIndexOf("."))] ?? "application/octet-stream");
  response.end(readFileSync(file));
});
await new Promise((resolveListen) => server.listen(0, "127.0.0.1", resolveListen));
const address = server.address();
const origin = `http://127.0.0.1:${address.port}`;

const wait = (ms) => new Promise((resolveWait) => setTimeout(resolveWait, ms));

async function clickHandle(page, handle, holdMs, block) {
  if (block !== "nearest") await handle.evaluate((element, blockPosition) => element.scrollIntoView({ block: blockPosition, behavior: "instant" }), block);
  await wait(60);
  const point = await handle.evaluate((element) => {
    const rect = element.getBoundingClientRect();
    return { x: rect.left + rect.width / 2, y: rect.top + rect.height / 2 };
  });
  await page.mouse.move(point.x, point.y);
  await page.mouse.down();
  await wait(holdMs);
  await page.mouse.up();
  if (process.env.DEBUG_CLICK) {
    const state = await page.evaluate(() => ({ active: document.activeElement?.outerHTML?.slice(0, 180), text: document.body.innerText.slice(-500) }));
    process.stdout.write(`DEBUG_CLICK point=${JSON.stringify(point)} state=${JSON.stringify(state)}\n`);
  }
}

async function clickSelector(page, selector, holdMs = 0, block = "nearest") {
  const handle = await page.$(selector);
  if (!handle) throw new Error(`FOCUS_SMOKE_FATAL: selector not found ${selector}`);
  await clickHandle(page, handle, holdMs, block);
}

async function clickText(page, selector, text, holdMs = 0, block = "nearest") {
  const handles = await page.$$(selector);
  for (const handle of handles) {
    const matches = await handle.evaluate((element, wanted) => {
      const rect = element.getBoundingClientRect();
      return rect.width > 0 && rect.height > 0 && (element.textContent?.includes(wanted) || element.getAttribute("aria-label")?.includes(wanted));
    }, text);
    if (matches) {
      await clickHandle(page, handle, holdMs, block);
      return;
    }
  }
  throw new Error(`FOCUS_SMOKE_FATAL: cannot physically click ${selector} containing ${text}`);
}

async function clickTextPhysical(page, selector, text, holdMs = 0, block = "nearest") {
  return clickText(page, selector, text, holdMs, block);
}

async function newPosPage(browser, viewport) {
  const page = await browser.newPage();
  await page.setViewport(viewport);
  await page.evaluateOnNewDocument((config) => {
    localStorage.setItem("open-lemontree.token", "print-access");
    localStorage.setItem("open-lemontree.refresh-token", "print-refresh");
    localStorage.setItem("open-lemontree.pos.terminal", JSON.stringify(config));
  }, {
    storeId, storeName: "測試門店", warehouseId: "10000000-0000-4000-8000-000000000002", warehouseName: "測試倉庫",
    cashAccountId: "10000000-0000-4000-8000-000000001001", bankAccountId: "10000000-0000-4000-8000-000000001002",
    receivableAccountId: "10000000-0000-4000-8000-000000001101", webAdminUrl: "/", paperSize: paper,
  });
  await page.setRequestInterception(true);
  page.on("request", (request) => {
    const url = new URL(request.url());
    if (url.pathname.startsWith("/api/v1/")) {
      const body = apiBody(url.pathname);
      if (body) {
        void request.respond({ status: url.pathname === "/api/v1/pos/checkout" ? 201 : 200, contentType: "application/json", body: JSON.stringify(body) });
        return;
      }
    }
    void request.continue();
  });
  return page;
}

async function checkout(page) {
  const originalViewport = page.viewport();
  if (originalViewport.width < 1024) await page.setViewport({ ...originalViewport, width: 1280 });
  await page.goto(`${origin}/#/p/register`, { waitUntil: "networkidle0" });
  await page.waitForSelector('[aria-label="加入 測試商品"]');
  await clickSelector(page, '[aria-label="加入 測試商品"]');
  await clickText(page, "button", "收款結帳", 0, "center");
  await page.waitForSelector('[aria-label="結帳成功收據"]');
  if (originalViewport.width < 1024) await page.setViewport(originalViewport);
}

async function printPdf(page, name) {
  await page.emulateMediaType("print");
  const pdf = await page.pdf({ printBackground: true, preferCSSPageSize: true });
  const file = join(output, `${name}.pdf`);
  writeFileSync(file, pdf);
  const parsed = await pdfParse(pdf);
  // 以 PDF.js 讀取 Chrome 真正頁面 MediaBox；不依賴 poppler 或 jsdom。
  const pdfDocument = await PDFJS.getDocument(pdf);
  const mediaBoxes = [];
  for (let pageNumber = 1; pageNumber <= parsed.numpages; pageNumber += 1) {
    const pdfPage = await pdfDocument.getPage(pageNumber);
    mediaBoxes.push({ width: pdfPage.view[2] - pdfPage.view[0], height: pdfPage.view[3] - pdfPage.view[1] });
  }
  await pdfDocument.destroy();
  return { name, file, pages: parsed.numpages, bytes: pdf.length, text: parsed.text, mediaBoxes };
}

async function scanAndAssert(page, label) {
  await page.waitForFunction(() => document.activeElement?.getAttribute("aria-label") === "條碼掃描", { timeout: 5000 });
  await page.keyboard.type(product.barcode);
  await page.keyboard.press("Enter");
  await page.waitForFunction(() => document.body.innerText.includes("已選 1.0000"), { timeout: 5000 });
  process.stdout.write(`FOCUS_MATRIX ${label} scanner=focused nextScan=added\n`);
}

const browser = await puppeteer.launch({
  executablePath: chromePath(), headless: true,
  args: ["--no-sandbox", "--disable-setuid-sandbox", "--disable-dev-shm-usage"],
});
const results = [];
try {
  {
    const page = await newPosPage(browser, { width: 1280, height: 900 });
    await checkout(page);
    results.push(await printPdf(page, "receipt"));
    await page.close();
  }
  {
    const page = await newPosPage(browser, { width: 1280, height: 900 });
    await page.goto(`${origin}/#/p/summary`, { waitUntil: "networkidle0" });
    await page.waitForFunction(() => document.body.innerText.includes("700.0000"));
    results.push(await printPdf(page, "summary"));
    await page.close();
  }
  {
    const page = await newPosPage(browser, { width: 390, height: 1400 });
    await checkout(page);
    await clickText(page, "button", "關閉");
    await clickSelector(page, '[aria-label="開啟結帳購物車"]');
    await page.waitForSelector('[aria-label="行動購物車"]');
    results.push(await printPdf(page, "drawer-open"));
    await page.close();
  }
  {
    const page = await newPosPage(browser, { width: 1280, height: 900 });
    await page.goto(`${origin}/#/p/register`, { waitUntil: "networkidle0" });
    await page.waitForSelector('[aria-label="條碼掃描"]');
    await page.evaluate(() => {
      const button = [...document.querySelectorAll("button")].find((item) => item.textContent?.includes("銀行／刷卡"));
      button?.setAttribute("data-focus-test", "payment");
    });
    await clickSelector(page, '[data-focus-test="payment"]');
    await page.waitForFunction(() => document.activeElement?.getAttribute("aria-label") === "條碼掃描");
    await page.keyboard.type(product.barcode);
    await page.keyboard.press("Enter");
    await page.waitForFunction(() => document.body.innerText.includes("已選 1.0000"));
    process.stdout.write("FOCUS_SMOKE payment-method scanner=focused nextScan=added\n");
    await page.close();
  }
  for (const holdMs of [0, 16, 32, 64, 128, 200]) {
    const page = await newPosPage(browser, { width: 1280, height: 900 });
    await checkout(page);
    await clickTextPhysical(page, "button", "關閉", holdMs);
    await scanAndAssert(page, `receipt-close hold=${holdMs}ms`);
    await page.close();
  }
  for (const holdMs of [0, 16, 32, 64, 128, 200]) {
    const page = await newPosPage(browser, { width: 390, height: 1400 });
    await page.goto(`${origin}/#/p/register`, { waitUntil: "networkidle0" });
    await clickSelector(page, '[aria-label="開啟結帳購物車"]');
    await page.waitForSelector('[aria-label="行動購物車"]');
    await wait(300); // 等 bottom-sheet 220ms 動畫定位後才按，測試目標係 close 後守衛而非動畫中點擊漂移。
    await clickTextPhysical(page, "button", "收起購物車", holdMs);
    await scanAndAssert(page, `drawer-close hold=${holdMs}ms`);
    await page.close();
  }
  for (const key of ["Enter", "Space"]) {
    const page = await newPosPage(browser, { width: 1280, height: 900 });
    await checkout(page);
    await page.evaluate(() => {
      const button = [...document.querySelectorAll("button")].find((item) => item.textContent?.includes("關閉"));
      button?.setAttribute("data-keyboard-close", "true");
      button?.focus();
    });
    await page.keyboard.press(key);
    await scanAndAssert(page, `receipt-close key=${key}`);
    await page.close();
  }
  {
    const page = await newPosPage(browser, { width: 1280, height: 900 });
    await page.goto(`${origin}/#/p/register`, { waitUntil: "networkidle0" });
    await page.waitForSelector('[aria-label="條碼掃描"]');
    await page.keyboard.press("Tab");
    await page.keyboard.press("Tab");
    await new Promise((resolveWait) => setTimeout(resolveWait, 60));
    const activeText = await page.evaluate(() => document.activeElement?.textContent ?? "");
    assert.match(activeText, /搜尋/, "keyboard Tab must remain on the next control, not be recaptured");
    process.stdout.write("FOCUS_SMOKE keyboard-tab allowed=搜尋\n");
    await page.close();
  }
  {
    const page = await newPosPage(browser, { width: 1280, height: 900 });
    await page.goto(`${origin}/#/p/register`, { waitUntil: "networkidle0" });
    await clickTextPhysical(page, "button", "Open LemonTree POS");
    await page.waitForSelector('[aria-label="終端機綁定"]');
    await page.evaluate(() => {
      const label = [...document.querySelectorAll("label")].find((item) => item.textContent?.includes("門店顯示名稱"));
      label?.querySelector("input")?.setAttribute("data-dialog-input", "store-name");
    });
    await clickSelector(page, '[data-dialog-input="store-name"]');
    await page.keyboard.type("（已編輯）");
    await new Promise((resolveWait) => setTimeout(resolveWait, 60));
    const activeInput = await page.evaluate(() => document.activeElement?.getAttribute("data-dialog-input"));
    assert.equal(activeInput, "store-name", "dialog text input must keep focus");
    process.stdout.write("FOCUS_SMOKE dialog-input focused=門店顯示名稱 edited=true\n");
    await page.close();
  }
} finally {
  await browser.close();
  await new Promise((resolveClose) => server.close(resolveClose));
}

const failures = [];
for (const result of results) {
  const expectedText = result.name === "summary" ? "700.0000" : orderNo;
  const hasText = result.text.includes(expectedText);
  const sizes = result.mediaBoxes.map((box) => `${box.width.toFixed(2)}x${box.height.toFixed(2)}pt`).join(",");
  const firstPage = result.mediaBoxes[0];
  const widthMatches = Math.abs(firstPage.width - expectedWidthPt) <= 1;
  const textPreview = result.text.trim().replace(/\s+/g, " ").slice(0, 180);
  process.stdout.write(`PRINT_SMOKE ${result.name} paper=${paper} pages=${result.pages} sizes=${sizes} expectedWidth=${expectedWidthPt.toFixed(2)}pt widthMatches=${widthMatches} bytes=${result.bytes} contains=${expectedText}:${hasText} file=${result.file}\n`);
  process.stdout.write(`PRINT_SMOKE_TEXT ${result.name} ${JSON.stringify(textPreview)}\n`);
  if (result.pages !== 1 || !hasText || !widthMatches) failures.push(`${result.name}: pages=${result.pages}, width=${firstPage.width.toFixed(2)}pt (expected ${expectedWidthPt.toFixed(2)}pt), contains ${expectedText}=${hasText}`);
}
assert.deepEqual(failures, [], `PRINT_SMOKE_FAILED\n${failures.join("\n")}`);
process.stdout.write(`PRINT_SMOKE_PASS paper=${paper} receipt=1 page, summary=1 page, drawer-open=1 page; widths and required page-1 text verified\n`);
