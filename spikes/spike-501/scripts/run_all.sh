#!/usr/bin/env bash
# SPIKE-501 一鍵重現：環境 → Schema → 探針測試 → lint → JSONB 壓測 → 併發壓測
#
# 用法：bash spikes/spike-501/scripts/run_all.sh
# 前置：Docker daemon 已啟動（macOS：open -a Docker）
# 產出：spikes/spike-501/results/*.json
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PROTO="$ROOT/proto"
export DATABASE_URL="${DATABASE_URL:-postgres://lemon:lemon@127.0.0.1:55432/spike501}"
export SPIKE_RESULTS_DIR="$ROOT/results"
PG_CONTAINER=spike501-pg

echo "== 1/7 啟動 PostgreSQL 16（Docker）=="
docker compose -f "$ROOT/docker-compose.yml" up -d
for _ in $(seq 1 60); do
  docker exec "$PG_CONTAINER" pg_isready -U lemon -d spike501 >/dev/null 2>&1 && break
  sleep 1
done
docker exec "$PG_CONTAINER" pg_isready -U lemon -d spike501

echo "== 2/7 建立 Schema =="
docker exec -i "$PG_CONTAINER" psql -U lemon -d spike501 -v ON_ERROR_STOP=1 -q < "$ROOT/sql/001_schema.sql"

cd "$PROTO"
echo "== 3/7 品質閘（Gate 2）：fmt + clippy -D warnings =="
cargo fmt --check
cargo clippy --all-targets --release -- -D warnings

echo "== 4/7 探針／回歸測試（Gate 1 & 3）：不變式斷言 =="
cargo test --release -- --test-threads=1

echo "== 5/7 DoD-2：JSONB 效能壓測 @ 10,000 商品 =="
cargo run --release --bin seed -- 10000
cargo run --release --bin bench_jsonb -- 1500 16

echo "== 6/7 DoD-2：JSONB 效能壓測 @ 100,000 商品（擴展性）=="
cargo run --release --bin seed -- 100000
cargo run --release --bin bench_jsonb -- 1500 16

echo "== 7/7 DoD-3：併發行鎖壓測（50 workers）=="
for scenario in a_same_product_ordered b_two_products_unordered c_two_products_ordered; do
  cargo run --release --bin bench_concurrency -- "$scenario" 50 20
done
echo "加碼：200 workers 搶同一商品"
cargo run --release --bin bench_concurrency -- a_same_product_ordered 200 10

echo
echo "完成。結果檔："
ls -1 "$SPIKE_RESULTS_DIR"
echo
echo "注意：scenario b（隨機鎖序反例）會出現大量 deadlock，屬預期結果；"
echo "      全跑一輪約需 5–10 分鐘（scenario b 因 deadlock 重試會較慢）。"
