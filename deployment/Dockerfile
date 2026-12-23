# syntax=docker/dockerfile:1
# Build context must be the ds-agent root directory:
#   docker build -f deployment/Dockerfile .                 the agent (monolith)
#   docker build -f deployment/Dockerfile --target auth .   the auth agent on its own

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
# Stage 2: Rust sources
# =========================
FROM rust:${RUST_VERSION}-slim-bookworm AS sources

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

# =========================
# Stage 3: Build the monolith
# =========================
FROM sources AS builder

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
# Stage 4: Build the auth agent on its own
# =========================
FROM sources AS auth-builder

RUN --mount=type=cache,target=/app/target/ \
    --mount=type=cache,target=/usr/local/cargo/registry/ \
    cargo build --locked --release -p auth && \
    cp ./target/release/auth /bin/auth

# =========================
# Stage 5: What both images run on
# =========================
FROM debian:bookworm-slim AS runtime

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

# The configs and the OpenAPI document: the images run as they are.
WORKDIR /app
COPY config/ ./config/
COPY static/specs/openapi/merged_openapi.json ./static/specs/openapi/merged_openapi.json
# The vault: seeds mounted in secrets/, the secrets themselves in a volume on store/, owned by its user.
RUN mkdir -p /app/vault/secrets /app/vault/store && chown -R appuser:appuser /app/vault

# =========================
# Image of the auth agent on its own (--target auth)
# =========================
FROM runtime AS auth

COPY --from=auth-builder /bin/auth /usr/local/bin/auth

USER appuser

# `setup` or `start`, with the config: config/auth.yaml unless another is given.
ENTRYPOINT ["/usr/local/bin/auth"]
CMD ["start", "--env-file", "config/auth.yaml"]

# =========================
# Image of the agent (the default one)
# =========================
FROM runtime AS final

COPY --from=builder /bin/monolith /usr/local/bin/monolith
COPY static/policy_templates/ ./static/policy_templates/

USER appuser

# `setup` or `start`, with the config: config/ds-agent.yaml unless another is given.
ENTRYPOINT ["/usr/local/bin/monolith"]
CMD ["start", "--env-file", "config/ds-agent.yaml"]