import { createServer } from "node:http";
import { appendFile, mkdir } from "node:fs/promises";
import { dirname, resolve } from "node:path";
import { assessGia, verifySignature } from "./lib.mjs";

const port = Number(process.env.PORT ?? 9100);
const coreUrl = (process.env.LT_CORE_URL ?? "http://127.0.0.1:8090").replace(/\/$/, "");
const token = process.env.LT_PLUGIN_API_TOKEN ?? "";
const secret = process.env.LT_HMAC_SECRET ?? "";
const recordFile = resolve(process.env.RECORD_FILE ?? "./records.jsonl");

async function record(value) {
  const entry = { recorded_at: new Date().toISOString(), ...value };
  await mkdir(dirname(recordFile), { recursive: true });
  await appendFile(recordFile, `${JSON.stringify(entry)}\n`, "utf8");
  console.log(JSON.stringify(entry));
}

async function api(path, options = {}) {
  const response = await fetch(`${coreUrl}${path}`, {
    ...options,
    headers: { authorization: `Bearer ${token}`, "content-type": "application/json", ...options.headers },
    signal: AbortSignal.timeout(5000),
  });
  const body = await response.json();
  if (!response.ok) throw new Error(`Core API ${options.method ?? "GET"} ${path} -> ${response.status}: ${JSON.stringify(body)}`);
  return body;
}

async function webhook(body, headers) {
  const timestamp = String(headers["x-lt-timestamp"] ?? "");
  const signature = String(headers["x-lt-signature"] ?? "");
  if (!secret || !token || !verifySignature({ secret, timestamp, signature, body })) {
    return { status: 401, body: { error: "invalid_signature_or_replay" } };
  }
  const event = JSON.parse(body);
  if (event.version !== "v1" || event.type !== "product.updated" || !event.id || !event.payload?.id) {
    return { status: 422, body: { error: "expected_product_updated_v1" } };
  }
  const product = await api(`/api/v1/catalog/products/${event.payload.id}`);
  const assessment = assessGia(product.custom_fields);
  if (product.custom_fields.gia_status) {
    await record({ event_id: event.id, product_id: product.id, signature_verified: true, action: "already_checked", result: product.custom_fields.gia_status });
    return { status: 200, body: { event_id: event.id, product_id: product.id, action: "already_checked", signature_verified: true } };
  }
  await api(`/api/v1/catalog/products/custom-fields/${product.id}`, {
    method: "PATCH",
    body: JSON.stringify({ custom_fields: { gia_status: assessment.status } }),
  });
  await record({ event_id: event.id, product_id: product.id, certificate: product.custom_fields.gia_certificate, signature_verified: true, action: "verified", result: assessment.status, reason: assessment.reason });
  return { status: 200, body: { event_id: event.id, product_id: product.id, action: "verified", result: assessment.status, reason: assessment.reason, signature_verified: true } };
}

const server = createServer(async (request, response) => {
  try {
    if (request.method === "GET" && request.url === "/health") {
      response.writeHead(200, { "content-type": "application/json" });
      response.end(JSON.stringify({ status: "ok", plugin: "jewelry-gia" }));
      return;
    }
    if (request.method !== "POST" || request.url !== "/webhook") {
      response.writeHead(404, { "content-type": "application/json" });
      response.end(JSON.stringify({ error: "not_found" }));
      return;
    }
    let body = "";
    for await (const chunk of request) {
      body += chunk;
      if (Buffer.byteLength(body) > 1_048_576) {
        response.writeHead(413).end();
        return;
      }
    }
    const result = await webhook(body, request.headers);
    response.writeHead(result.status, { "content-type": "application/json" });
    response.end(JSON.stringify(result.body));
  } catch (error) {
    console.error(JSON.stringify({ error: String(error) }));
    response.writeHead(500, { "content-type": "application/json" });
    response.end(JSON.stringify({ error: "plugin_business_flow_failed", message: String(error) }));
  }
});

server.listen(port, "0.0.0.0", () => {
  console.log(JSON.stringify({ plugin: "jewelry-gia", listening: port, core_url: coreUrl, record_file: recordFile }));
});
