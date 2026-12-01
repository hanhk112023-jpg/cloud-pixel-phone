# ==============================================================================
# UGPixel Cloud Phone — Multi-stage Debian 12 (Bookworm) Production Image
# ==============================================================================
FROM rust:1-bookworm AS builder

WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY web ./web

RUN cargo build --release

FROM debian:bookworm-slim

ENV DEBIAN_FRONTEND=noninteractive
ENV HOST=0.0.0.0
ENV PORT=8080
ENV BACKUP_DIR=/data/backups
ENV SCRCPY_SERVER_PATH=/usr/local/share/scrcpy/scrcpy-server-v3.1
ENV SCRCPY_VERSION=3.1
ENV SERVER_NODE="Debian 12 · VN-Edge QUIC"

RUN apt-get update && apt-get install -y --no-install-recommends \
        adb \
        ca-certificates \
        curl \
        gzip \
        tar \
        zstd \
    && mkdir -p /usr/local/share/scrcpy /data/backups \
    && curl -fsSL -o /usr/local/share/scrcpy/scrcpy-server-v3.1 \
        https://github.com/Genymobile/scrcpy/releases/download/v3.1/scrcpy-server-v3.1 \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /opt/ugpixel
COPY --from=builder /app/target/release/cloud-pixel-phone /usr/local/bin/cloud-pixel-phone
COPY web ./web

EXPOSE 8080
VOLUME ["/data/backups"]

ENTRYPOINT ["/usr/local/bin/cloud-pixel-phone"]
