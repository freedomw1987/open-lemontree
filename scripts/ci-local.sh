#!/usr/bin/env bash
# 本機 CI 等價指令（TECH-401 DoD-3；M00-US-001 起加入前端與資料庫整合測試）。
# 與 .github/workflows/ci.yml 的 rust job ＋ frontend job 對齊；CDK 為條件式（見 ENGINEERING.md §7）。
set -euo pipefail

cd "$(dirname "$0")/.."

# M00-US-001 整合測試需要真 PostgreSQL（初始化鎖定／登入／/health 資料庫檢查）。
# 未設定即大聲失敗，避免「靜默跳過 → 假報通過」。
if [ -z "${TEST_DATABASE_URL:-}" ]; then
  cat >&2 <<'EOF'
✗ 未設定 TEST_DATABASE_URL：M00-US-001 整合測試需要真 PostgreSQL。

  請先啟動資料庫（可用 compose 的 postgres，僅綁定 127.0.0.1:5433）：
    docker compose up -d postgres

  然後設定連線字串（密碼取自 .env 的 POSTGRES_PASSWORD）：
    export TEST_DATABASE_URL=postgres://lemon:<POSTGRES_PASSWORD>@127.0.0.1:5433/lemon
EOF
  exit 1
fi

echo "==> cargo fmt --all --check"
cargo fmt --all --check

echo "==> cargo clippy --workspace --all-targets -- -D warnings"
cargo clippy --workspace --all-targets -- -D warnings

echo "==> cargo test --workspace"
cargo test --workspace

echo "==> 生成 OpenAPI 3.1 規格"
cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json

echo "==> 驗證 OpenAPI 3.1（Redocly validator）"
npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json

# 前端（web-admin/）為條件式，與 ci.yml 的 frontend job 對齊
if [ -f web-admin/package.json ]; then
  echo "==> web-admin: npm ci / typecheck / lint"
  ( cd web-admin && npm ci && npm run typecheck && npm run lint )
fi

echo "本機 CI 全部通過 ✅"
