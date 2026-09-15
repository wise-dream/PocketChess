# Pocket Chess server image. Build from the repository root:
#   docker build -f deploy/Dockerfile -t pocket-chess-server .
FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY assets ./assets
RUN cargo build --release -p pocket-chess-server --locked \
 && strip target/release/pocket-chess-server

FROM debian:bookworm-slim
RUN useradd --system --uid 10001 --home /data pocket \
 && mkdir -p /data && chown pocket /data
COPY --from=build /src/target/release/pocket-chess-server /usr/local/bin/pocket-chess-server
USER pocket
ENV POCKET_BIND=0.0.0.0:7878 \
    POCKET_DB=/data/pocket-chess.db \
    RUST_LOG=info
VOLUME ["/data"]
EXPOSE 7878
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
  CMD ["pocket-chess-server", "--healthcheck"]
STOPSIGNAL SIGTERM
ENTRYPOINT ["pocket-chess-server"]
