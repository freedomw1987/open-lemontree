import assert from "node:assert/strict";
import test from "node:test";

import { auditLogPath, renewalMessage } from "./enterprise.ts";

test("M08 AC-4 expired license renders renewal reminder without hiding CE", () => {
  const message = renewalMessage({ tier: "CE", state: "expired", renewal_required: true, grace_period_ends_at: "2026-01-01T00:00:00Z" });
  assert.match(message ?? "", /續約/);
  assert.match(message ?? "", /POS.*倉存.*照常/);
});

test("M08 grace and invalid states have distinct honest reminders", () => {
  assert.match(renewalMessage({ tier: "EE", state: "grace_period", renewal_required: true }) ?? "", /寬限期/);
  assert.match(renewalMessage({ tier: "CE", state: "invalid", renewal_required: false }) ?? "", /無效/);
  assert.equal(renewalMessage({ tier: "CE", state: "unlicensed", renewal_required: false }), null);
});

test("M08 audit query preserves actor/time filters and bounds pagination", () => {
  const path = auditLogPath({ actorId: "actor-1", from: "2026-01-01T00:00:00Z", to: "2026-01-02T00:00:00Z", page: -5, pageSize: 999, format: "csv" });
  assert.match(path, /^\/api\/v1\/enterprise\/audit-logs\/export\?/);
  assert.match(path, /actor_id=actor-1/);
  assert.doesNotMatch(path, /page=/);
  assert.match(path, /format=csv/);
  const list = auditLogPath({ page: 2, pageSize: 20 });
  assert.match(list, /page_size=20/);
  assert.doesNotMatch(list, /format=/);
});
