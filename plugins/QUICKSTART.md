# Plugin Quickstart for Node.js / Python Developers

You do not need Rust, Cargo, or any changes under `crates/`. The included reference implementation is **Jewelry GIA certificate checking**, because its complete loop is easy to verify: `product.updated` → HMAC verification → scoped product read → industry rule → custom-field write → JSONL evidence.

## 1. Prerequisites

- Open LemonTree API and PostgreSQL running; an administrator access token.
- Node.js 22+ (the example has no external npm packages), or Docker.
- Two product custom-field schemas: `gia_certificate` and `gia_status` (both optional strings).

Create the schemas through `POST /api/v1/catalog/custom-fields` with `custom_field:write`:

```sh
curl -X POST "$LT_CORE/api/v1/catalog/custom-fields" \
  -H "Authorization: Bearer $ADMIN_TOKEN" -H 'Content-Type: application/json' \
  -d '{"entity":"product","key":"gia_certificate","label":"GIA 證書編號","field_type":"string","enum_options":[],"required":false,"filterable":false,"showInPos":true,"enabled":true,"sort_order":0}'
# Repeat with key=gia_status and label=GIA 檢核結果.
```

## 2. Register and save one-time credentials

Create a product containing `custom_fields.gia_certificate = "GIA-24891022"`, then:

```sh
curl -X POST "$LT_CORE/api/v1/plugins" \
  -H "Authorization: Bearer $ADMIN_TOKEN" -H 'Content-Type: application/json' \
  -d '{"name":"Jewelry GIA","endpoint_url":"http://127.0.0.1:9100/webhook","subscribed_events":["product.updated"]}'
```

Save `api_key` and `hmac_secret` immediately. They are intentionally absent from every later GET. Create a token at `POST /api/v1/plugins/{plugin_id}/tokens`:

```json
{"scopes":["catalog:read","catalog:custom_fields:write"],"expires_at":"2099-01-01T00:00:00Z"}
```

Save `api_token`; the database stores only its SHA-256 hash. `catalog:custom_fields:write` works only on the merge-patch custom-field endpoints and cannot create products or alter prices.

## 3. Run without Docker

```sh
cd plugins/examples/jewelry-gia
npm test
LT_CORE_URL=http://127.0.0.1:8090 \
LT_HMAC_SECRET='<one-time hmac_secret>' \
LT_PLUGIN_API_TOKEN='<one-time api_token>' \
RECORD_FILE=./records.jsonl \
npm start
```

Or run only this example's own Compose file (the repository root Compose file is not needed or changed):

```sh
cd plugins/examples/jewelry-gia
LT_CORE_URL=http://host.docker.internal:8090 \
LT_HMAC_SECRET='<one-time hmac_secret>' \
LT_PLUGIN_API_TOKEN='<one-time api_token>' \
docker compose up --build
```

## 4. Trigger and verify

Update the product through its normal `PUT /api/v1/catalog/products/{id}` endpoint. The core transaction only appends `product.updated` to the outbox; its background worker performs the HTTP call. The plugin then:

1. validates the raw-body HMAC and ±300-second timestamp;
2. reads the product with the scoped token;
3. requires `GIA-` plus exactly eight digits;
4. patches `custom_fields.gia_status` to `valid`, `invalid`, or `missing`;
5. appends a JSON line to `records.jsonl` with `signature_verified: true`, event ID, product ID and result.

```sh
cat plugins/examples/jewelry-gia/records.jsonl
curl "$LT_CORE/api/v1/catalog/products/$PRODUCT_ID" -H "Authorization: Bearer $ADMIN_TOKEN"
```

A second `product.updated` caused by the result write is acknowledged as `already_checked`, preventing a write loop. To revoke access, use `DELETE /api/v1/plugins/{plugin_id}/tokens/{token_id}`; subsequent calls fail immediately with HTTP 403.

## 5. Dispatcher operations and audit

Production defaults are **4 total attempts**, base backoff **60s**, then **120s**, **240s**, capped at **3600s**, with a **5s HTTP timeout** and 500ms worker poll interval. Tests may inject a shorter 1s base delay; those test timings are not production claims. Each attempt stores its actual wire timestamp and HMAC signature in `webhook_delivery_attempts`. Secrets are isolated in `plugin_secrets`, which the HTTP runtime role cannot select; the dispatcher receives only a one-time claim nonce and precomputed wire headers. Unsupported event types and events without an organization or subscriber are explicitly recorded in `webhook_dispatch_skips` rather than silently discarded.

**Deployment limitation (not yet fixed):** `docker/runtime-role-grants.sql` currently performs a blanket grant on all tables in the schema. After that provisioning script runs, `lt_app` can also read `plugin_secrets` (and other sensitive tables), despite the migration-level restrictions described above. This is a known limitation of the documented deployment path and is **not fixed here**; a separate least-privilege provisioning hardening task is required. The migration's table ACLs are effective only when that blanket grant is not re-applied.

## 6. Repeatable real E2E

From the repository root, with PostgreSQL reachable and Node.js installed:

```sh
TEST_DATABASE_URL='postgres://lemon:<password>@127.0.0.1:5433/lemon' \
  bash plugins/examples/jewelry-gia/e2e.sh
```

The script creates an isolated schema, starts a real `lt-server` and the real Node service, triggers `product.updated`, verifies HMAC independently in Node, checks the API and raw DB result, and retains logs/JSONL under `reports/`. It never starts the root Docker Compose stack.
