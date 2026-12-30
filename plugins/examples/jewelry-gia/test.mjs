import assert from "node:assert/strict";
import { createHmac } from "node:crypto";
import { test } from "node:test";

import { assessGia, verifySignature } from "./lib.mjs";

test("M07 demo verifies raw-body HMAC and rejects replay or tampering", () => {
  const secret = "test-signing-secret";
  const timestamp = "1700000000";
  const body = JSON.stringify({ id: "evt-1", type: "product.updated", version: "v1" });
  const expected = createHmac("sha256", secret).update(`${timestamp}.${body}`).digest("hex");
  assert.equal(verifySignature({ secret, timestamp, signature: `sha256=${expected}`, body, now: 1700000100 }), true);
  assert.equal(verifySignature({ secret, timestamp, signature: `sha256=${"0".repeat(64)}`, body, now: 1700000100 }), false);
  assert.equal(verifySignature({ secret, timestamp: "1699990000", signature: `sha256=${expected}`, body, now: 1700000100 }), false);
  assert.equal(verifySignature({ secret, timestamp, signature: `sha256=${expected}`, body: `${body} `, now: 1700000100 }), false);
});

test("M07 jewelry GIA business rule produces verifiable domain result", () => {
  assert.deepEqual(assessGia({ gia_certificate: "GIA-24891022" }), { status: "valid", reason: "format_ok" });
  assert.deepEqual(assessGia({ gia_certificate: "BAD-1" }), { status: "invalid", reason: "format_mismatch" });
  assert.deepEqual(assessGia({}), { status: "missing", reason: "certificate_required" });
});
