# Multi-stage build using latest stable Rust on Debian Trixie.
FROM rust:1-trixie AS builder
WORKDIR /app

COPY Cargo.toml ./
COPY src ./src
COPY static ./static

RUN cargo build --release

# Minimal runtime image (~80 MB) with only CA certificates and the compiled binary.
FROM debian:trixie-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*

COPY --from=builder /app/target/release/fig-importer /usr/local/bin/fig-importer
EXPOSE 3030
CMD ["fig-importer"]
