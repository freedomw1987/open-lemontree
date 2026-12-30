import assert from "node:assert/strict";
import { test } from "node:test";

import {
  deliveriesPath,
  OneTimeCredentials,
  parseSubscriptions,
  requiresConfirmation,
  selectedDeadLetterIds,
} from "./plugins.ts";

test("M07 UI subscriptions accept only server-defined event schemas", () => {
  const available = ["order.completed", "order.refunded", "product.updated"];
  assert.deepEqual(parseSubscriptions(available, ["order.completed", "product.updated"]), ["order.completed", "product.updated"]);
  assert.throws(() => parseSubscriptions(available, ["not.defined"]), /未定義/);
  assert.deepEqual(parseSubscriptions(available, []), []);
});

test("M07 API key and HMAC secret exist only in one-time credential state", () => {
  const store = new OneTimeCredentials();
  store.capture({ api_key: "ltpk_secret", hmac_secret: "signing_secret" });
  assert.deepEqual(store.current(), { apiKey: "ltpk_secret", hmacSecret: "signing_secret" });
  assert.match(store.warning(), /只顯示一次/);
  store.dismiss();
  assert.equal(store.current(), null);
  assert.equal(store.warning(), "");
});

test("M07 dead-letter URL preserves filters and bounded pagination", () => {
  const path = deliveriesPath({ status: "dead_letter", event_type: "order.completed", page: 3, page_size: 20 });
  const query = new URL(path, "http://localhost").searchParams;
  assert.equal(query.get("status"), "dead_letter");
  assert.equal(query.get("event_type"), "order.completed");
  assert.equal(query.get("page"), "3");
  assert.equal(query.get("page_size"), "20");
});

test("M07 batch resend selects dead letters only and destructive actions confirm", () => {
  const ids = selectedDeadLetterIds([
    { id: "a", status: "dead_letter" },
    { id: "b", status: "delivered" },
    { id: "c", status: "dead_letter" },
  ]);
  assert.deepEqual(ids, ["a", "c"]);
  assert.equal(requiresConfirmation("deactivate-plugin"), true);
  assert.equal(requiresConfirmation("revoke-token"), true);
  assert.equal(requiresConfirmation("resend-dead-letter"), true);
  assert.equal(requiresConfirmation("filter"), false);
});
