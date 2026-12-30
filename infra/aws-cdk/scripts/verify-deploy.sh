#!/usr/bin/env bash
set -euo pipefail

# Verify a real deployment. This script intentionally requires AWS credentials;
# local CDK synth/tests never invoke AWS and cannot prove a live deployment.
stage="${1:-}"
if [[ ! "$stage" =~ ^(dev|staging|prod)$ ]]; then
  printf 'Usage: %s <dev|staging|prod> [https-url]\n' "$0" >&2
  printf 'Uses the OpenLemontree-<stage> HttpsUrl stack output when URL is omitted.\n' >&2
  exit 2
fi

base_url="${2:-}"
if [[ -z "$base_url" ]]; then
  # JMESPath backticks are literal query syntax, not shell command substitution.
  # shellcheck disable=SC2016
  base_url="$(aws cloudformation describe-stacks \
    --stack-name "OpenLemontree-${stage}" \
    --query 'Stacks[0].Outputs[?OutputKey==`HttpsUrl`].OutputValue' \
    --output text)"
fi
if [[ -z "$base_url" || "$base_url" == "None" ]]; then
  printf 'FAIL: no HttpsUrl output; deploy the stack or pass its URL explicitly.\n' >&2
  exit 1
fi

health_url="${base_url%/}/health"
body_file="$(mktemp)"
trap 'rm -f "$body_file"' EXIT
printf 'VERIFY_DEPLOY=START stage=%s url=%s\n' "$stage" "$health_url"
for attempt in $(seq 1 30); do
  status="$(curl --silent --show-error --connect-timeout 5 --max-time 10 \
    --output "$body_file" --write-out '%{http_code}' "$health_url" || true)"
  if [[ "$status" == "200" ]]; then
    printf 'VERIFY_DEPLOY=PASS stage=%s attempt=%s status=200\n' "$stage" "$attempt"
    exit 0
  fi
  printf 'VERIFY_DEPLOY=WAIT attempt=%s status=%s\n' "$attempt" "${status:-curl-error}"
  sleep 10
done
printf 'VERIFY_DEPLOY=FAIL stage=%s expected=200 last_status=%s\n' "$stage" "${status:-curl-error}" >&2
exit 1
