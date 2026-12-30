#!/usr/bin/env bash
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../../.." && pwd)
cd "$ROOT"
export TEST_DATABASE_URL=${TEST_DATABASE_URL:-'postgres://lemon:<redacted>@127.0.0.1:5433/lemon'}
PGPASSWORD_VALUE=${PGPASSWORD:-<redacted>}
SCHEMA="lt_e2e_gia_$(date +%s)_$$"
CORE_PORT=${CORE_PORT:-18107}
PLUGIN_PORT=${PLUGIN_PORT:-19100}
CORE="http://127.0.0.1:$CORE_PORT"
DB_URL="postgres://lemon:${PGPASSWORD_VALUE}@127.0.0.1:5433/lemon?options=-c%20search_path%3D${SCHEMA}"
CORE_LOG="reports/M00-US-007-e2e-core.log"
PLUGIN_LOG="reports/M00-US-007-e2e-plugin.log"
RECORD="reports/M00-US-007-e2e-plugin-records.jsonl"
EVIDENCE="reports/M00-US-007-e2e-evidence.txt"
CORE_PID=""
PLUGIN_PID=""

sql_admin() {
  docker exec -e PGPASSWORD="$PGPASSWORD_VALUE" open-lemontree-postgres-1 \
    psql -U lemon -d lemon -v ON_ERROR_STOP=1 "$@"
}
json_value() {
  node -pe "JSON.parse(require('fs').readFileSync(0,'utf8'))$1"
}
cleanup() {
  set +e
  if [ -n "$PLUGIN_PID" ]; then kill "$PLUGIN_PID" 2>/dev/null; fi
  if [ -n "$CORE_PID" ]; then kill "$CORE_PID" 2>/dev/null; fi
  wait "$PLUGIN_PID" 2>/dev/null
  wait "$CORE_PID" 2>/dev/null
  sql_admin -c "drop schema if exists \"$SCHEMA\" cascade" >/dev/null 2>&1
}
trap cleanup EXIT

: > "$CORE_LOG"
: > "$PLUGIN_LOG"
: > "$RECORD"
: > "$EVIDENCE"
sql_admin -c "create schema \"$SCHEMA\"" | tee -a "$EVIDENCE"
cargo build -p lt-api --bin lt-server | tee -a "$EVIDENCE"
DATABASE_URL="$DB_URL" LT_MIGRATE_DATABASE_URL="$DB_URL" \
  LT_JWT_SECRET='m07-e2e-only-secret-0123456789abcdef' \
  LT_BIND_ADDR="127.0.0.1:$CORE_PORT" LT_DB_CONNECT_ATTEMPTS=3 \
  target/debug/lt-server >"$CORE_LOG" 2>&1 &
CORE_PID=$!
for _ in $(seq 1 60); do
  if curl -fsS "$CORE/health" >/dev/null 2>&1; then break; fi
  sleep 0.25
done
curl -fsS "$CORE/health" | tee -a "$EVIDENCE"

SETUP=$(curl -sS -X POST "$CORE/api/v1/setup" -H 'content-type: application/json' -d '{"company_name":"Open LemonTree Retail Ltd.","base_currency":"HKD","admin_name":"陳大文","admin_email":"admin@lemon.test","admin_password":"Str0ng-Passw0rd!2026","store_name":"中環旗艦店","store_code":"S01","warehouse_name":"中環主倉","warehouse_code":"WH01"}')
printf 'SETUP RESPONSE=%s\n' "$SETUP" | tee -a "$EVIDENCE"
echo "$SETUP" | json_value '.result.organization.id' | tee -a "$EVIDENCE"
ADMIN_TOKEN=$(curl -fsS -X POST "$CORE/api/v1/auth/login" -H 'content-type: application/json' -d '{"email":"admin@lemon.test","password":"Str0ng-Passw0rd!2026"}' | json_value '.token')
auth=(-H "Authorization: Bearer $ADMIN_TOKEN" -H 'content-type: application/json')
for key in gia_certificate gia_status; do
  curl -fsS -X POST "$CORE/api/v1/catalog/custom-fields" "${auth[@]}" \
    -d "{\"entity\":\"product\",\"key\":\"$key\",\"label\":\"$key\",\"field_type\":\"string\",\"enum_options\":[],\"required\":false,\"filterable\":false,\"showInPos\":true,\"enabled\":true,\"sort_order\":0}" >/dev/null
done
PRODUCT=$(curl -fsS -X POST "$CORE/api/v1/catalog/products" "${auth[@]}" \
  -d '{"sku":"GIA-RING-1","barcode":"GIA-RING-1-BAR","name":"GIA Diamond Ring","price":"12800.00","currency":"HKD","unit":"件","custom_fields":{"gia_certificate":"GIA-24891022"}}')
PRODUCT_ID=$(echo "$PRODUCT" | json_value '.id')
CREATED=$(curl -fsS -X POST "$CORE/api/v1/plugins" "${auth[@]}" \
  -d "{\"name\":\"Jewelry GIA E2E\",\"endpoint_url\":\"http://127.0.0.1:$PLUGIN_PORT/webhook\",\"subscribed_events\":[\"product.updated\"]}")
PLUGIN_ID=$(echo "$CREATED" | json_value '.plugin.id')
SECRET=$(echo "$CREATED" | json_value '.hmac_secret')
TOKEN_CREATED=$(curl -fsS -X POST "$CORE/api/v1/plugins/$PLUGIN_ID/tokens" "${auth[@]}" \
  -d '{"scopes":["catalog:read","catalog:custom_fields:write"],"expires_at":"2099-01-01T00:00:00Z"}')
PLUGIN_TOKEN=$(echo "$TOKEN_CREATED" | json_value '.api_token')

LT_CORE_URL="$CORE" LT_HMAC_SECRET="$SECRET" LT_PLUGIN_API_TOKEN="$PLUGIN_TOKEN" \
  PORT="$PLUGIN_PORT" RECORD_FILE="$ROOT/$RECORD" \
  node plugins/examples/jewelry-gia/server.mjs >"$PLUGIN_LOG" 2>&1 &
PLUGIN_PID=$!
for _ in $(seq 1 40); do
  if curl -fsS "http://127.0.0.1:$PLUGIN_PORT/health" >/dev/null 2>&1; then break; fi
  sleep 0.25
done
curl -fsS "http://127.0.0.1:$PLUGIN_PORT/health" | tee -a "$EVIDENCE"

printf '\nTRIGGER product.updated %s\n' "$PRODUCT_ID" | tee -a "$EVIDENCE"
curl -fsS -X PUT "$CORE/api/v1/catalog/products/$PRODUCT_ID" "${auth[@]}" \
  -d '{"sku":"GIA-RING-1","barcode":"GIA-RING-1-BAR","name":"GIA Diamond Ring Updated","price":"12800.00","currency":"HKD","unit":"件","custom_fields":{"gia_certificate":"GIA-24891022"},"is_active":true}' >/dev/null
FOUND=0
for _ in $(seq 1 80); do
  if grep -q '"action":"verified"' "$RECORD" 2>/dev/null; then FOUND=1; break; fi
  sleep 0.25
done
if [ "$FOUND" -ne 1 ]; then
  echo 'Plugin did not produce verified execution record' | tee -a "$EVIDENCE"
  cat "$PLUGIN_LOG" | tee -a "$EVIDENCE"
  exit 1
fi

RESULT=$(curl -fsS "$CORE/api/v1/catalog/products/$PRODUCT_ID" -H "Authorization: Bearer $ADMIN_TOKEN")
echo "$RESULT" | json_value '.custom_fields.gia_status' | tee -a "$EVIDENCE"
[ "$(echo "$RESULT" | json_value '.custom_fields.gia_status')" = 'valid' ]
grep '"action":"verified"' "$RECORD" | tee -a "$EVIDENCE"
grep -q '"signature_verified":true' "$RECORD"

printf '\nRAW DB RESULT\n' | tee -a "$EVIDENCE"
sql_admin -c "select id,custom_fields from \"$SCHEMA\".products where id='$PRODUCT_ID'" | tee -a "$EVIDENCE"
printf '\nDELIVERY LOG\n' | tee -a "$EVIDENCE"
sql_admin -c "select event_type,status,attempt_count from \"$SCHEMA\".webhook_deliveries order by created_at" | tee -a "$EVIDENCE"

BAD_STATUS=$(curl -sS -o /tmp/m07-gia-bad-signature.json -w '%{http_code}' \
  -X POST "http://127.0.0.1:$PLUGIN_PORT/webhook" \
  -H 'content-type: application/json' -H 'x-lt-timestamp: 1699990000' \
  -H 'x-lt-signature: sha256=0000000000000000000000000000000000000000000000000000000000000000' \
  --data '{"id":"replay","type":"product.updated","version":"v1","payload":{"id":"x"}}')
printf '\nREPLAY/BAD SIGNATURE HTTP=%s BODY=' "$BAD_STATUS" | tee -a "$EVIDENCE"
cat /tmp/m07-gia-bad-signature.json | tee -a "$EVIDENCE"
[ "$BAD_STATUS" = '401' ]
printf '\nE2E PASS: signature verified; scoped read/write; DB gia_status=valid; record=%s\n' "$RECORD" | tee -a "$EVIDENCE"
