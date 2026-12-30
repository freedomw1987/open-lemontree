# Open LemonTree — Rust API 容器映像（M01-foundation／M00-US-001）
#
# 多階段建置：builder 編譯 release 二進位；runtime 只帶二進位 ＋ curl（healthcheck 用）。
# 建置（於 repo 根目錄）：docker build -f docker/api.Dockerfile -t open-lemontree/api:local .

FROM rust:1-bookworm AS builder

WORKDIR /src

# 先只複製 workspace 清單與各 crate，令依賴層可被 Docker 快取
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates

RUN cargo build --release --locked -p lt-api --bin lt-server

FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*

# 不以 root 執行
RUN useradd --system --uid 10001 --create-home lemontree

COPY --from=builder /src/target/release/lt-server /usr/local/bin/lt-server

USER lemontree

ENV LT_BIND_ADDR=0.0.0.0:8080 \
    LT_LOG_FORMAT=json \
    RUST_LOG=info

EXPOSE 8080

# 健康檢查由 docker-compose.yml 宣告（curl http://127.0.0.1:8080/health）
ENTRYPOINT ["/usr/local/bin/lt-server"]
