# syntax=docker/dockerfile:1
# Build context must be the ds-agent root directory:
#   docker build -f deployment/Dockerfile .

ARG RUST_VERSION=1.88.0

# =========================
# Stage 1: Build Frontend
# =========================
FROM node:22-slim AS frontend-builder

WORKDIR /app

# Install dependencies (package files only for cache efficiency)
COPY gui/package*.json ./gui/
COPY gui/admin/package*.json ./gui/admin/
COPY gui/shared/package*.json ./gui/shared/
COPY gui/vendor/ ./gui/vendor/

WORKDIR /app/gui
RUN npm install

# Copy source and build
COPY gui/admin ./admin
COPY gui/shared ./shared

RUN npm run build -w admin

# =========================
# Stage 2: Build Backend
# =========================
FROM rust:${RUST_VERSION}-slim-bookworm AS builder

WORKDIR /app

# System dependencies
RUN apt-get update && \
    apt-get install -y pkg-config libssl-dev libcurl4-openssl-dev curl protobuf-compiler cmake g++ && \
    rm -rf /var/lib/apt/lists/*

# Copy Rust workspace manifests
COPY Cargo.toml Cargo.lock ./

# Copy core crates and pluggable extensions
COPY crates/ ./crates/
COPY extensions/ ./extensions/

# Inject frontend build into the bff crate's static dir (rust-embed picks it up at compile time)
COPY --from=frontend-builder /app/gui/admin/dist ./crates/bff/src/static/admin/dist/

# Extensions linked into monolith:
#   "default"               -> default [features] in crates/monolith/Cargo.toml
#   "none"                  -> core only (--no-default-features)
#   "ext_odrl_ovc"          -> only the listed ext_* features
#   "default,ext_my_custom" -> default extensions plus extra optional ones
ARG EXTENSIONS=default

# Build the monolith binary (with layer caches for registry and target)
RUN --mount=type=cache,target=/app/target/ \
    --mount=type=cache,target=/usr/local/cargo/registry/ \
    set -e; \
    case "${EXTENSIONS}" in \
        default) feature_args="" ;; \
        none|"") feature_args="--no-default-features" ;; \
        *)       feature_args="--no-default-features --features ${EXTENSIONS}" ;; \
    esac; \
    cargo build --locked --release -p monolith ${feature_args}; \
    cp ./target/release/monolith /bin/monolith

# =========================
# Stage 3: Runtime image
# =========================
FROM debian:bookworm-slim AS final

RUN apt-get update && \
    apt-get install -y libssl3 ca-certificates wget && \
    rm -rf /var/lib/apt/lists/*

# Non-privileged user
ARG UID=10001
RUN adduser \
    --disabled-password \
    --gecos "" \
    --home "/nonexistent" \
    --shell "/sbin/nologin" \
    --no-create-home \
    --uid "${UID}" \
    appuser

# Copy binary
COPY --from=builder /bin/monolith /usr/local/bin/monolith
RUN chmod +x /usr/local/bin/monolith

# Its config, its OpenAPI document and the policy templates: the image runs as it is.
WORKDIR /app
COPY config/ ./config/
COPY static/specs/openapi/merged_openapi.json ./static/specs/openapi/merged_openapi.json
COPY static/policy_templates/ ./static/policy_templates/
# The vault: seeds mounted in secrets/, the secrets themselves in a volume on store/, owned by its user.
RUN mkdir -p /app/vault/secrets /app/vault/store && chown -R appuser:appuser /app/vault

USER appuser

# `setup` or `start`, with the config: config/ds-agent.yaml unless another is given.
ENTRYPOINT ["/usr/local/bin/monolith"]
CMD ["start", "--env-file", "config/ds-agent.yaml"]