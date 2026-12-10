#!/bin/bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"
cd "$ROOT_DIR/deployment/dev"

# 1. Environment variables
export VAULT_PATH="./../../static/vault/provider/secrets"
export VAULT_APP_DB="db.json.example"
export VAULT_APP_WALLET="wallet.json.example"
export VAULT_APP_PRIV_KEY="private_key.json.example"
export VAULT_APP_PUB_PKEY="public_key.json.example"
export VAULT_APP_CERT="cert.json.example"
export RUST_BACKTRACE="1"
# Tracing/metrics (opt-in): start docker-compose.observability.yaml and export OTEL_EXPORTER_OTLP_ENDPOINT.
if [ -n "${OTEL_EXPORTER_OTLP_ENDPOINT:-}" ]; then
    export OTEL_RESOURCE_ATTRIBUTES="${OTEL_RESOURCE_ATTRIBUTES:-participant=provider}"
fi
export VITE_GATEWAY_PORT=1200

FRONTEND_PID=""
cleanup() {
    if [ -n "$FRONTEND_PID" ]; then
        echo -e "\n\033[0;33mStopping Vite front-end dev server (PID: $FRONTEND_PID)...\033[0m"
        kill "$FRONTEND_PID" 2>/dev/null || true
    fi
}
trap cleanup EXIT INT TERM

# 2. Start dependencies
echo -e "\033[0;36mStarting dependencies (provider)...\033[0m"
docker compose -f docker-compose.mini.dev.provider.yaml up -d

# 3. Wait for DB
echo -e "\033[0;36mWaiting for DB to be ready...\033[0m"
until docker exec provider-db pg_isready -U mini_provider -d mini_provider > /dev/null 2>&1; do
    sleep 2
done
echo -e "\033[0;32mDB ready\033[0m"

# 4. Prepare embedded BFF dist directory and spawn Vite dev server
mkdir -p "$ROOT_DIR/crates/bff/src/static/admin/dist"
cd "$ROOT_DIR/gui"
if [ ! -d node_modules ]; then
    npm install
fi
if [ "${BUILD_EMBEDDED_GUI:-0}" = "1" ]; then
    bash "$ROOT_DIR/scripts/tools/build-admin-gui.sh"
fi

echo -e "\033[0;36mStarting React frontend in DEV mode...\033[0m"
VITE_GATEWAY_PORT=1200 npm run dev -w admin &
FRONTEND_PID=$!
echo -e "\033[0;32mFrontend dev server spawned\033[0m"

# 5. Wait for fafnir-wallet
echo -e "\033[0;36mWaiting for fafnir-wallet to be ready...\033[0m"
WALLET_URL="http://localhost:7002/readiness"
until curl -fs "$WALLET_URL" > /dev/null 2>&1; do
    sleep 2
done
echo -e "\033[0;32mfafnir-wallet ready\033[0m"

# 6. Backend setup & live start
echo -e "\033[0;36mRunning setup...\033[0m"
cd "$ROOT_DIR/crates/monolith"
cargo run setup -e ../../static/environment/config/dev/dev.provider.yaml

echo -e "\033[0;36mStarting provider...\033[0m"
cargo watch -i "vault/*" -x "run start -e ../../static/environment/config/dev/dev.provider.yaml"
