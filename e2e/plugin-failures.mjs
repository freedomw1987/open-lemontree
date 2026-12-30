// W1-W4：插件失敗、組織隔離及重放守門。所有成功結論都要真 HTTP + 真 DB row。
import assert from "node:assert/strict";
import { createHash, randomUUID } from "node:crypto";

function deliverySql(pluginId, eventId) {
  return `select json_build_object(
    'id',d.id,'plugin_id',d.plugin_id,'event_id',d.event_id,'event_type',d.event_type,
    'status',d.status,'attempt_count',d.attempt_count,'next_attempt_at',d.next_attempt_at,
    'updated_at',d.updated_at,'last_status_code',d.last_status_code,'resend_count',d.resend_count,
    'attempt_log_count',(select count(*) from webhook_delivery_attempts a where a.delivery_id=d.id),
    'latest_completed_at',(select max(a.completed_at) from webhook_delivery_attempts a where a.delivery_id=d.id)
  ) from webhook_deliveries d where d.plugin_id='${pluginId}' and d.event_id='${eventId}';`;
}

function publicRecord(record) {
  return {
    method: record.method, path: record.path, headers: record.headers,
    event_id: record.event_id, event_type: record.event_type, schema_version: record.schema_version,
    organization_id: record.organization_id, order_id: record.order_id, order_no: record.order_no,
    product_id: record.product_id, signature_format: record.signature_format,
    signature_verified: record.signature_verified, timestamp_verified: record.timestamp_verified,
    response_status: record.response_status, response_signature_present: record.response_signature_present,
    response_signature_verified: record.response_signature_verified,
  };
}

function recordsFor(context, path, eventId) {
  return context.webhookRecords.filter((record) => record.path === path &&
    (!eventId || record.event_id === eventId));
}

function assertWire(record, path, eventType) {
  assert.equal(record.method, "POST");
  assert.equal(record.path, path);
  assert.equal(record.headers.content_type, "application/json");
  assert.equal(record.headers.event_type, eventType);
  assert.equal(record.event_type, eventType);
  assert.equal(record.schema_version, "v1");
  assert.equal(record.signature_format, "sha256:64hex");
  assert.equal(record.signature_verified, true, `${path}: receiver must independently verify the request HMAC`);
  assert.equal(record.timestamp_verified, true, `${path}: receiver must accept only a current timestamp`);
}

async function assertAttemptWireMatchesDb(context, record) {
  // 原 signature 只存在記憶體及 SQL boolean 輸入；log/evidence 只留比對結果。
  const matches = context.dbJson(`select json_build_object(
    'signature',exists(select 1 from webhook_delivery_attempts a
      join webhook_deliveries d on d.id=a.delivery_id
      where d.event_id='${record.event_id}' and a.signature='${record.signature}'),
    'timestamp',exists(select 1 from webhook_delivery_attempts a
      join webhook_deliveries d on d.id=a.delivery_id
      where d.event_id='${record.event_id}' and a.signature='${record.signature}'
        and floor(extract(epoch from a.signed_at))::bigint::text='${record.timestamp}'));`);
  assert.equal(matches.signature, true, "wire signature must equal the persisted per-attempt signature");
  assert.equal(matches.timestamp, true, "wire timestamp must equal the persisted per-attempt timestamp");
}

async function waitDelivery(context, pluginId, eventId, predicate, label) {
  return context.waitFor(async () => {
    const row = context.dbJson(deliverySql(pluginId, eventId));
    return row && predicate(row) ? row : null;
  }, label, 25000, 50);
}

async function registerPlugin(context, { token, name, path, events, behavior = "validOnly" }) {
  const response = await context.api("POST", "/api/v1/plugins", { token, expected: [201], body: {
    name, endpoint_url: `http://127.0.0.1:${context.webhookPort}${path}`, subscribed_events: events,
  } });
  assert.ok(response.body.hmac_secret && response.body.api_key, `${name}: one-time credentials missing`);
  context.webhookTargets.set(path, { secret: response.body.hmac_secret, behavior });
  context.coverageSecrets.push(
    { source: `${name} API credential`, value: response.body.api_key },
    { source: `${name} HMAC credential`, value: response.body.hmac_secret },
  );
  return response.body.plugin;
}

async function updateProduct(context, name) {
  return context.api("PUT", `/api/v1/catalog/products/${context.product.id}`, {
    token: context.token, body: context.productUpdateInput(context.product, name),
  });
}

async function runW1(context) {
  // Given 一個首三次 HTTP 500、由受控開關轉 200 的 endpoint。
  const plugin = await registerPlugin(context, {
    token: context.token, name: `W1 retry ${context.runId}`, path: "/w1-retry",
    events: ["product.updated"], behavior: "retry500",
  });
  context.webhookBehavior.w1Fail = true;
  await updateProduct(context, "E2E W1 retry then manual recovery");
  const first = await context.waitFor(() => recordsFor(context, "/w1-retry")[0], "W1 first HTTP 500", 20000);
  const eventId = first.event_id;
  const attempts = [];
  const wires = [];
  for (let attempt = 1; attempt <= 3; attempt += 1) {
    // When dispatcher 重試；Then 每次都有獨立真 HTTP，DB attempt_count 遞增且有退避排程。
    await context.waitFor(() => recordsFor(context, "/w1-retry", eventId).length >= attempt,
      `W1 HTTP attempt ${attempt}`, 20000);
    const record = recordsFor(context, "/w1-retry", eventId)[attempt - 1];
    record.attempt_no = attempt;
    assertWire(record, "/w1-retry", "product.updated");
    assert.equal(record.response_status, 500);
    await assertAttemptWireMatchesDb(context, record);
    wires.push(publicRecord(record));
    const expectedStatus = attempt < 3 ? "pending" : "dead_letter";
    await waitDelivery(context, plugin.id, eventId,
      (row) => Number(row.attempt_count) === attempt && row.status === expectedStatus,
      `W1 DB ${expectedStatus} at attempt ${attempt}`);
    const row = context.dbEvidence(`w1_attempt_${attempt}`, deliverySql(plugin.id, eventId));
    assert.equal(row.last_status_code, 500);
    assert.equal(Number(row.attempt_log_count), attempt);
    assert.ok(row.next_attempt_at, `W1 attempt ${attempt}: next_attempt_at must be persisted`);
    if (attempt < 3) {
      assert.ok(Date.parse(row.next_attempt_at) > Date.parse(row.latest_completed_at),
        `W1 attempt ${attempt}: retry must be scheduled after the completed attempt`);
    } else {
      assert.equal(row.status, "dead_letter", "W1 actual terminal state must be dead_letter");
    }
    attempts.push(row);
  }
  assert.equal(recordsFor(context, "/w1-retry", eventId).length, 3, "automatic retries must stop at the configured cap");

  // When 管理員手動重送且 endpoint 切回 200；Then 保留 event_id，最終 delivered。
  context.webhookBehavior.w1Fail = false;
  const resent = await context.api("POST", `/api/v1/webhooks/deliveries/${attempts[2].id}/resend`, {
    token: context.token,
  });
  assert.equal(resent.body.event_id, eventId);
  assert.equal(Number(resent.body.resend_count), 1);
  await context.waitFor(() => recordsFor(context, "/w1-retry", eventId).length === 4,
    "W1 manual-resend HTTP 200", 20000);
  const recoveredWire = recordsFor(context, "/w1-retry", eventId)[3];
  recoveredWire.attempt_no = 4;
  assertWire(recoveredWire, "/w1-retry", "product.updated");
  assert.equal(recoveredWire.response_status, 200);
  await assertAttemptWireMatchesDb(context, recoveredWire);
  wires.push(publicRecord(recoveredWire));
  await waitDelivery(context, plugin.id, eventId,
    (row) => row.status === "delivered" && Number(row.attempt_count) === 1,
    "W1 delivered after manual resend");
  const delivered = context.dbEvidence("w1_manual_resend_delivered", deliverySql(plugin.id, eventId));
  assert.equal(delivered.last_status_code, 200);
  assert.equal(Number(delivered.resend_count), 1);
  assert.equal(Number(delivered.attempt_log_count), 4);
  assert.equal(delivered.event_id, eventId);
  context.evidence.steps.w1_retry_dead_letter = {
    automatic_attempts: attempts, delivered_after_manual_resend: delivered,
    http_requests: wires, recovery_semantics: "3 automatic HTTP 500 attempts -> dead_letter; explicit manual resend after switching endpoint to 200 -> delivered; event_id preserved",
  };
  context.log(`W1_PASS statuses=pending(1),pending(2),dead_letter(3),delivered(manual-resend attempt=1) http_attempts=4 terminal_status=dead_letter final_status=delivered event_preserved=true`);
}

async function runW2(context) {
  // Given 同 org 的坏插件 A 與健康插件 B 訂閱同一 event，兩者首次都真回 HTTP 500。
  const bad = await registerPlugin(context, {
    token: context.token, name: `W2 bad ${context.runId}`, path: "/w2-bad",
    events: ["product.updated"], behavior: "always500",
  });
  const good = await registerPlugin(context, {
    token: context.token, name: `W2 good ${context.runId}`, path: "/w2-good",
    events: ["product.updated"], behavior: "retryThenOk",
  });
  context.webhookBehavior.w2GoodFail = true;
  await updateProduct(context, "E2E W2 both plugins fail before same-batch retry");
  const badFirst = await context.waitFor(() => recordsFor(context, "/w2-bad")[0], "W2 bad first HTTP 500", 20000);
  const goodFirst = await context.waitFor(() => recordsFor(context, "/w2-good")[0], "W2 good first HTTP 500", 20000);
  assert.equal(goodFirst.event_id, badFirst.event_id);
  assertWire(badFirst, "/w2-bad", "product.updated");
  assertWire(goodFirst, "/w2-good", "product.updated");
  assert.equal(badFirst.response_status, 500);
  assert.equal(goodFirst.response_status, 500);
  const event1 = badFirst.event_id;
  const badInitial = await waitDelivery(context, bad.id, event1,
    (row) => row.status === "pending" && Number(row.attempt_count) === 1, "W2 bad pending retry");
  const goodInitial = await waitDelivery(context, good.id, event1,
    (row) => row.status === "pending" && Number(row.attempt_count) === 1, "W2 good pending retry");
  assert.equal(badInitial.last_status_code, 500);
  assert.equal(goodInitial.last_status_code, 500);
  const initialBatch = context.dbEvidence("w2_initial_shared_claim", `select json_build_object(
    'bad_first_signed_at',(select a.signed_at from webhook_delivery_attempts a where a.delivery_id='${badInitial.id}' and a.attempt_no=1),
    'good_first_signed_at',(select a.signed_at from webhook_delivery_attempts a where a.delivery_id='${goodInitial.id}' and a.attempt_no=1),
    'same_claim_transaction',(select ba.signed_at=ga.signed_at
      from webhook_delivery_attempts ba,webhook_delivery_attempts ga
      where ba.delivery_id='${badInitial.id}' and ba.attempt_no=1
        and ga.delivery_id='${goodInitial.id}' and ga.attempt_no=1));`);
  assert.equal(initialBatch.same_claim_transaction, true, "W2 fixture must start with both plugins in one real claim batch");

  await context.api("DELETE", `/api/v1/plugins/${bad.id}`, { token: context.token, expected: [204] });
  context.webhookBehavior.w2GoodFail = false;
  // When 一次性 DB fixture 用現有 SECURITY DEFINER 排程原語，原子對齊兩條真 pending retry。
  // bad 早 1µs 確保同批內先處理壞行；只對齊時鐘，唔改 status／attempt／結果。
  const scheduleUpdate = context.psql(context.dbName, `do $$
    declare v_due timestamptz=now()+interval '250 milliseconds';
    begin
      perform plugin_schedule_retry('${badInitial.id}',v_due);
      perform plugin_schedule_retry('${goodInitial.id}',v_due+interval '1 microsecond');
    end $$;`);
  assert.equal(scheduleUpdate, "DO", "W2 must atomically align both real pending retries");
  const schedule = context.dbEvidence("w2_same_batch_retry_schedule", `select json_build_object(
    'bad_next_attempt_at',(select next_attempt_at from webhook_deliveries where id='${badInitial.id}'),
    'good_next_attempt_at',(select next_attempt_at from webhook_deliveries where id='${goodInitial.id}'),
    'bad_precedes_good',(select b.next_attempt_at<g.next_attempt_at from webhook_deliveries b,webhook_deliveries g
      where b.id='${badInitial.id}' and g.id='${goodInitial.id}'),
    'one_microsecond_apart',(select g.next_attempt_at-b.next_attempt_at=interval '1 microsecond'
      from webhook_deliveries b,webhook_deliveries g where b.id='${badInitial.id}' and g.id='${goodInitial.id}'),
    'both_pending',(select count(*)=2 from webhook_deliveries where id in('${badInitial.id}','${goodInitial.id}') and status='pending'));`);
  assert.equal(schedule.bad_precedes_good, true);
  assert.equal(schedule.one_microsecond_apart, true);
  assert.equal(schedule.both_pending, true);

  // Then 同一次 claim transaction 先將 bad 結算 dead_letter，仍建立並完成 good attempt 2 的真 HTTP 200。
  const goodRetry = await context.waitFor(() => recordsFor(context, "/w2-good", event1)[1],
    "W2 healthy retry in same claim batch as disabled bad plugin", 20000);
  assertWire(goodRetry, "/w2-good", "product.updated");
  assert.equal(goodRetry.response_status, 200);
  const goodFinal = await waitDelivery(context, good.id, event1,
    (row) => row.status === "delivered" && Number(row.attempt_count) === 2, "W2 good retry delivered row");
  const badFinal = await waitDelivery(context, bad.id, event1,
    (row) => row.status === "dead_letter", "W2 disabled delivery terminal state");
  const sameBatch = context.dbEvidence("w2_same_claim_batch", `select json_build_object(
    'bad_status',(select status from webhook_deliveries where id='${badInitial.id}'),
    'bad_dead_letter_updated_at',(select updated_at from webhook_deliveries where id='${badInitial.id}'),
    'bad_attempts',(select coalesce(json_agg(json_build_object('attempt_no',attempt_no,'signed_at',signed_at,'completed_at',completed_at,'status_code',status_code) order by attempt_no),'[]') from webhook_delivery_attempts where delivery_id='${badInitial.id}'),
    'good_attempts',(select coalesce(json_agg(json_build_object('attempt_no',attempt_no,'signed_at',signed_at,'completed_at',completed_at,'status_code',status_code) order by attempt_no),'[]') from webhook_delivery_attempts where delivery_id='${goodInitial.id}'),
    'good_retry_signed_at',(select signed_at from webhook_delivery_attempts where delivery_id='${goodInitial.id}' and attempt_no=2),
    'same_claim_transaction',(select d.updated_at=a.signed_at from webhook_deliveries d
      join webhook_delivery_attempts a on a.delivery_id='${goodInitial.id}' and a.attempt_no=2
      where d.id='${badInitial.id}'),
    'good_completed_after_bad_dead_letter',(select d.updated_at<=a.completed_at from webhook_deliveries d
      join webhook_delivery_attempts a on a.delivery_id='${goodInitial.id}' and a.attempt_no=2
      where d.id='${badInitial.id}'));`);
  assert.equal(sameBatch.bad_status, "dead_letter");
  assert.equal(sameBatch.bad_attempts.length, 1, "disabled plugin must have no retry HTTP attempt row");
  assert.equal(sameBatch.good_attempts.length, 2);
  assert.equal(sameBatch.good_attempts[1].attempt_no, 2);
  assert.equal(sameBatch.good_attempts[1].status_code, 200);
  assert.equal(sameBatch.same_claim_transaction, true,
    "W2 same-batch guard: healthy attempt 2 signed_at must exactly equal bad dead_letter updated_at; restore per-row continue in plugin_claim_deliveries");
  assert.equal(sameBatch.good_retry_signed_at, sameBatch.bad_dead_letter_updated_at,
    "W2 same claim transaction timestamps must match byte-for-byte");
  assert.equal(sameBatch.good_completed_after_bad_dead_letter, true,
    "healthy HTTP completion must happen after the bad row was settled in their shared claim transaction");

  const rows = context.dbEvidence("w2_bad_plugin_org_isolation", `select json_build_object(
    'bad_rows',(select coalesce(json_agg(json_build_object('event_id',event_id,'status',status,'attempt_count',attempt_count,'next_attempt_at',next_attempt_at,'updated_at',updated_at,'last_status_code',last_status_code) order by created_at),'[]') from webhook_deliveries where plugin_id='${bad.id}'),
    'good_rows',(select coalesce(json_agg(json_build_object('event_id',event_id,'status',status,'attempt_count',attempt_count,'next_attempt_at',next_attempt_at,'updated_at',updated_at,'last_status_code',last_status_code) order by created_at),'[]') from webhook_deliveries where plugin_id='${good.id}'),
    'bad_pending',(select count(*) from webhook_deliveries where plugin_id='${bad.id}' and status in('pending','failed')),
    'good_pending',(select count(*) from webhook_deliveries where plugin_id='${good.id}' and status in('pending','failed')));`);
  assert.equal(rows.bad_rows.length, 1, "disabled plugin must not receive another event delivery");
  assert.equal(rows.good_rows.length, 1, "healthy retry must reuse the original event delivery");
  assert.ok(rows.good_rows.every((row) => row.status === "delivered" && Number(row.attempt_count) === 2));
  assert.equal(Number(rows.bad_pending), 0);
  assert.equal(Number(rows.good_pending), 0, "bad plugin must not leave healthy deliveries permanently pending");
  assert.equal(recordsFor(context, "/w2-bad").length, 1, "disabled plugin must receive no further HTTP");
  assert.equal(recordsFor(context, "/w2-good").length, 2, "healthy plugin must receive its initial and retry real HTTP requests");
  assert.equal(badFinal.last_status_code, null);
  assert.equal(goodFinal.last_status_code, 200);
  context.evidence.steps.w2_bad_plugin_isolation = {
    event1: { bad: badInitial, good: goodInitial }, initial_batch: initialBatch,
    retry_schedule: schedule, same_claim_batch: sameBatch, bad_final: badFinal, good_final: goodFinal,
    rows, http_requests: [badFirst, goodFirst, goodRetry].map(publicRecord),
    regression_class: "PLG-S6: in one plugin_claim_deliveries transaction, a disabled bad row must not prevent the following healthy row from dispatching",
  };
  context.log("W2: bad plugin did not stall org in the same claim batch");
  context.log(`W2_BATCH_ASSERT same_claim_transaction=${sameBatch.same_claim_transaction} bad_dead_letter_updated_at=${sameBatch.bad_dead_letter_updated_at} good_retry_signed_at=${sameBatch.good_retry_signed_at} good_attempt_no=2`);
  context.log(`W2_PASS bad_status=${badFinal.status} bad_http=${recordsFor(context, "/w2-bad").length} good_status=pending(1),delivered(2) good_http=${recordsFor(context, "/w2-good").length} same_claim_batch=${sameBatch.same_claim_transaction} good_pending=${rows.good_pending} new_bad_deliveries=${rows.bad_rows.length - 1}`);
}

async function runW3(context) {
  // Given receiver 回 HTTP 200 但附錯誤 response signature。產品只以 HTTP status 結算，唔驗 response signature。
  const signaturePlugin = await registerPlugin(context, {
    token: context.token, name: `W3 response signature ${context.runId}`, path: "/w3-signature",
    events: ["product.updated"], behavior: "badResponseSignature",
  });
  await updateProduct(context, "E2E W3 deliberately bad response signature");
  const badResponse = await context.waitFor(() => recordsFor(context, "/w3-signature")[0],
    "W3 bad response signature", 20000);
  assertWire(badResponse, "/w3-signature", "product.updated");
  assert.equal(badResponse.response_status, 200);
  assert.equal(badResponse.response_signature_present, true);
  assert.equal(badResponse.response_signature_verified, false,
    "E2E itself must reject the mock response signature and must never label it verified");
  const signatureRow = await waitDelivery(context, signaturePlugin.id, badResponse.event_id,
    (row) => row.status === "delivered", "W3 actual product response-signature semantics");
  const signatureDb = context.dbEvidence("w3_bad_response_signature", deliverySql(signaturePlugin.id, badResponse.event_id));
  assert.equal(signatureDb.last_status_code, 200);
  assert.equal(Number(signatureDb.attempt_count), 1);

  // Given 另一個 order.completed 插件；When 同一 idempotency key 重放 checkout；Then event/delivery/HTTP 都不得加倍。
  const replayPlugin = await registerPlugin(context, {
    token: context.token, name: `W3 replay ${context.runId}`, path: "/w3-replay", events: ["order.completed"],
  });
  const replayKey = `e2e-w3-replay-${context.runId}`;
  const input = context.posInput({
    storeId: context.setupResult.store.id, warehouseId: context.setupResult.warehouse.id,
    productId: context.product.id, cashAccountId: context.accountByCode["1001"].id,
  });
  const original = await context.api("POST", "/api/v1/pos/checkout", {
    token: context.token, expected: [201], idempotencyKey: replayKey, body: input,
  });
  const replayWire = await context.waitFor(() => recordsFor(context, "/w3-replay")
    .find((record) => record.order_id === original.body.id), "W3 original order webhook", 20000);
  assertWire(replayWire, "/w3-replay", "order.completed");
  const replayRow = await waitDelivery(context, replayPlugin.id, replayWire.event_id,
    (row) => row.status === "delivered", "W3 original replay-fixture delivery");
  const replayed = await context.api("POST", "/api/v1/pos/checkout", {
    token: context.token, expected: [201], idempotencyKey: replayKey, body: input,
  });
  assert.equal(replayed.body.id, original.body.id, "idempotent replay must return the original POS order");
  await new Promise((resolveWait) => setTimeout(resolveWait, 500));
  const replayDb = context.dbEvidence("w3_event_replay", `select json_build_object(
    'event_id','${replayWire.event_id}',
    'outbox_rows',(select count(*) from outbox_events where event_type='order.completed' and payload->>'order_id'='${original.body.id}'),
    'delivery_rows',(select count(*) from webhook_deliveries where plugin_id='${replayPlugin.id}' and event_id='${replayWire.event_id}'),
    'all_plugin_delivery_rows',(select count(*) from webhook_deliveries where plugin_id='${replayPlugin.id}'),
    'attempt_rows',(select count(*) from webhook_delivery_attempts a join webhook_deliveries d on d.id=a.delivery_id where d.plugin_id='${replayPlugin.id}'));`);
  assert.equal(Number(replayDb.outbox_rows), 1);
  assert.equal(Number(replayDb.delivery_rows), 1);
  assert.equal(Number(replayDb.all_plugin_delivery_rows), 1);
  assert.equal(Number(replayDb.attempt_rows), 1);
  assert.equal(recordsFor(context, "/w3-replay").length, 1, "same event_id replay must not cause a second real HTTP delivery");
  context.evidence.steps.w3_signature_replay = {
    bad_response_signature: { http: publicRecord(badResponse), delivery: signatureDb,
      product_semantics: "dispatcher accepts any 2xx HTTP status; it does not validate response signatures",
      e2e_response_signature_verified: false },
    replay: { original_http: original.status, replay_http: replayed.status, same_order_id: true,
      delivery: replayRow, db: replayDb, http_attempts: recordsFor(context, "/w3-replay").length },
  };
  context.log(`W3_PASS request_signature_verified=true response_signature_verified=false product_status=delivered replay_http=${replayed.status} same_event_delivery_rows=1 replay_http_attempts=1`);
}

async function runW4(context) {
  // Given 真 org2 identity／商品／受控 FIFO stock fixture；org2 POS checkout 仍然走真 HTTP API。
  // 既有 catalog/inventory/plugin 註冊是 first-org 實作，所以 org2 fixture 只在一次性 DB 用 SQL 建立。
  const org2 = randomUUID();
  const org2Admin = randomUUID();
  const store2 = { id: randomUUID() };
  const warehouse2 = { id: randomUUID() };
  const org2Email = `e2e-org2-${context.runId}@lemon.test`;
  context.psql(context.dbName, `insert into organizations(id,name,base_currency) values('${org2}','E2E Org2 Isolation','HKD');
    insert into stores(id,organization_id,name,code) values('${store2.id}','${org2}','E2E Org2 POS Store','E2E-ORG2-S-${context.runId}');
    insert into warehouses(id,store_id,name,code,is_default,allow_negative_stock) values('${warehouse2.id}','${store2.id}','E2E Org2 POS Warehouse','E2E-ORG2-W-${context.runId}',true,false);
    insert into users(id,organization_id,name,email,role,password_hash,is_super_admin)
    select '${org2Admin}','${org2}','E2E Org2 Admin','${org2Email}','Super Admin',password_hash,true
    from users where id='${context.setupResult.admin.id}';
    insert into employee_store_scopes(user_id,store_id) values('${org2Admin}','${store2.id}');
    insert into employee_warehouse_scopes(user_id,warehouse_id) values('${org2Admin}','${warehouse2.id}');`);
  const login = await context.api("POST", "/api/v1/auth/login", { body: {
    email: org2Email, password: context.adminPassword,
  } });
  const token2 = login.body.token;
  assert.ok(token2 && login.body.refresh_token);
  context.coverageSecrets.push(
    { source: "org2 access credential", value: token2 },
    { source: "org2 refresh credential", value: login.body.refresh_token },
  );
  const me2 = await context.api("GET", "/api/v1/auth/me", { token: token2 });
  assert.equal(me2.body.organization_id, org2);
  const product2 = { id: randomUUID() };
  context.psql(context.dbName, `insert into products(id,organization_id,sku,barcode,name,price,currency,unit,custom_fields)
    values('${product2.id}','${org2}','E2E-ORG2-SKU-${context.runId}','488${String(Date.now()).slice(-10)}',
      'E2E Org2 confidential product',18,'HKD','件','{}');
    select append_stock_ledger('${org2}','${warehouse2.id}','${product2.id}','receipt',2,
      'inventory_receipt','00000000-0000-0000-0000-000000000000','${org2Admin}',
      '[{"quantity":"2.0000","unit_cost":"5.0000"}]'::jsonb);`);
  const accounts2 = await context.api("GET", "/api/v1/accounting/accounts?page=1&per_page=100", { token: token2 });
  const cash2 = accounts2.body.items.find((account) => account.code === "1001");
  assert.ok(cash2, "org2 chart of accounts must be provisioned through the real API");
  const org1Plugin = await registerPlugin(context, {
    token: context.token, name: `W4 org1 ${context.runId}`, path: "/w4-org1", events: ["order.completed"],
  });
  const org2Plugin = { id: randomUUID() };
  const org2ApiKey = `ltpk_${randomUUID().replaceAll("-", "")}${randomUUID().replaceAll("-", "")}`;
  const org2Hmac = `${randomUUID().replaceAll("-", "")}${randomUUID().replaceAll("-", "")}`;
  const org2ApiHash = createHash("sha256").update(org2ApiKey).digest("hex");
  context.psql(context.dbName, `select plugin_create('${org2Plugin.id}','${org2}','W4 org2 ${context.runId}',
    'http://127.0.0.1:${context.webhookPort}/w4-org2',array['order.completed'],
    '${org2ApiHash}','${org2Hmac}','${org2Admin}');`);
  context.webhookTargets.set("/w4-org2", { secret: org2Hmac, behavior: "validOnly" });
  context.coverageSecrets.push(
    { source: "W4 org2 API credential", value: org2ApiKey },
    { source: "W4 org2 HMAC credential", value: org2Hmac },
  );

  // When org2 完成真 POS 單；Then org1 mock/DB 零洩漏，org2 自己 delivered。
  const order2 = (await context.api("POST", "/api/v1/pos/checkout", { token: token2, expected: [201],
    idempotencyKey: `e2e-w4-org2-${context.runId}`,
    body: context.posInput({ storeId: store2.id, warehouseId: warehouse2.id, productId: product2.id,
      cashAccountId: cash2.id, unitPrice: "18.0000" }),
  })).body;
  assert.equal(order2.status, "completed");
  assert.equal(order2.organization_id, org2);
  const wire2 = await context.waitFor(() => recordsFor(context, "/w4-org2")
    .find((record) => record.order_id === order2.id), "W4 org2 own webhook", 20000);
  assertWire(wire2, "/w4-org2", "order.completed");
  assert.equal(wire2.organization_id, org2);
  assert.equal(wire2.order_no, order2.order_no);
  assert.notEqual(wire2.organization_id, context.setupResult.organization.id);
  assert.equal(recordsFor(context, "/w4-org1").length, 0, "org2 POS order must cause zero org1 HTTP requests");
  await waitDelivery(context, org2Plugin.id, wire2.event_id, (row) => row.status === "delivered", "W4 org2 delivery");
  const org2Db = context.dbEvidence("w4_org2_pos_isolation", `select json_build_object(
    'org1_plugin_delivery_rows',(select count(*) from webhook_deliveries where plugin_id='${org1Plugin.id}'),
    'event_delivery_rows',(select count(*) from webhook_deliveries where event_id='${wire2.event_id}'),
    'wrong_org_rows',(select count(*) from webhook_deliveries d join plugins p on p.id=d.plugin_id where d.event_id='${wire2.event_id}' and p.organization_id<>'${org2}'),
    'org2_delivery',(select json_build_object('status',status,'attempt_count',attempt_count,'next_attempt_at',next_attempt_at,'last_status_code',last_status_code) from webhook_deliveries where plugin_id='${org2Plugin.id}' and event_id='${wire2.event_id}'));`);
  assert.equal(Number(org2Db.org1_plugin_delivery_rows), 0);
  assert.equal(Number(org2Db.event_delivery_rows), 1);
  assert.equal(Number(org2Db.wrong_org_rows), 0);
  assert.equal(org2Db.org2_delivery.status, "delivered");

  // When org1 完成另一張真 POS 單；Then 只去 org1，org2 既冇新 HTTP 亦冇新 DB row。
  const order1 = (await context.api("POST", "/api/v1/pos/checkout", { token: context.token, expected: [201],
    idempotencyKey: `e2e-w4-org1-${context.runId}`,
    body: context.posInput({ storeId: context.setupResult.store.id, warehouseId: context.setupResult.warehouse.id,
      productId: context.product.id, cashAccountId: context.accountByCode["1001"].id }),
  })).body;
  assert.equal(order1.status, "completed");
  const wire1 = await context.waitFor(() => recordsFor(context, "/w4-org1")
    .find((record) => record.order_id === order1.id), "W4 org1 own webhook", 20000);
  assertWire(wire1, "/w4-org1", "order.completed");
  assert.equal(wire1.organization_id, context.setupResult.organization.id);
  assert.equal(wire1.order_no, order1.order_no);
  assert.notEqual(wire1.organization_id, org2);
  await waitDelivery(context, org1Plugin.id, wire1.event_id, (row) => row.status === "delivered", "W4 org1 delivery");
  const org1Db = context.dbEvidence("w4_org1_pos_isolation", `select json_build_object(
    'org2_plugin_delivery_rows',(select count(*) from webhook_deliveries where plugin_id='${org2Plugin.id}'),
    'event_delivery_rows',(select count(*) from webhook_deliveries where event_id='${wire1.event_id}'),
    'w4_org1_delivery_rows',(select count(*) from webhook_deliveries where event_id='${wire1.event_id}' and plugin_id='${org1Plugin.id}'),
    'org2_event_delivery_rows',(select count(*) from webhook_deliveries where event_id='${wire1.event_id}' and plugin_id='${org2Plugin.id}'),
    'wrong_org_rows',(select count(*) from webhook_deliveries d join plugins p on p.id=d.plugin_id where d.event_id='${wire1.event_id}' and p.organization_id<>'${context.setupResult.organization.id}'),
    'org1_delivery',(select json_build_object('status',status,'attempt_count',attempt_count,'next_attempt_at',next_attempt_at,'last_status_code',last_status_code) from webhook_deliveries where plugin_id='${org1Plugin.id}' and event_id='${wire1.event_id}'));`);
  assert.equal(Number(org1Db.org2_plugin_delivery_rows), 1, "org2 plugin must retain only its own earlier delivery");
  assert.equal(Number(org1Db.w4_org1_delivery_rows), 1);
  assert.equal(Number(org1Db.org2_event_delivery_rows), 0, "org1 event must not create an org2 delivery even when other org1 subscribers exist");
  assert.equal(Number(org1Db.wrong_org_rows), 0);
  assert.equal(org1Db.org1_delivery.status, "delivered");
  assert.equal(recordsFor(context, "/w4-org1").length, 1);
  assert.equal(recordsFor(context, "/w4-org2").length, 1, "org1 POS order must cause zero additional org2 HTTP requests");
  assert.ok(!recordsFor(context, "/w4-org2").some((record) => record.order_id === order1.id));
  context.evidence.steps.w4_cross_org_isolation = {
    org2: { organization_id: org2, order_id: order2.id, order_no: order2.order_no,
      http: publicRecord(wire2), db: org2Db },
    org1: { organization_id: context.setupResult.organization.id, order_id: order1.id, order_no: order1.order_no,
      http: publicRecord(wire1), db: org1Db },
    cross_org_http_leaks: 0, cross_org_delivery_rows: 0,
    regression_class: "PLG-S2: org2 POS payload must never reach org1 plugin, and vice versa",
  };
  context.log(`W4_PASS org2_pos_http=201 org1_pos_http=201 org1_requests=1 org2_requests=1 cross_org_http_leaks=0 cross_org_delivery_rows=0`);
}

export async function runPluginFailureScenarios(context) {
  await runW1(context);
  await runW2(context);
  await runW3(context);
  await runW4(context);
}
