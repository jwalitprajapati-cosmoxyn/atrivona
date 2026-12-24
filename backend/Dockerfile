FROM rust:1-bookworm AS builder

WORKDIR /app

COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY migrations ./migrations

RUN cargo build --release --bin api --bin worker

FROM debian:bookworm-slim AS runtime-base

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --create-home --shell /usr/sbin/nologin appuser

FROM runtime-base AS api

COPY --from=builder /app/target/release/api /usr/local/bin/api

USER appuser
EXPOSE 8080

CMD ["/usr/local/bin/api"]

FROM runtime-base AS worker

COPY --from=builder /app/target/release/worker /usr/local/bin/worker

USER appuser

CMD ["/usr/local/bin/worker"]
