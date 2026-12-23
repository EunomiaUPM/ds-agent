#!/bin/bash
set -euo pipefail

CLEAN_DB="${CLEAN_DB:-0}"
for arg in "$@"; do
    case "$arg" in
        --clean-db)
            CLEAN_DB="1"
            ;;
        -h|--help)
            echo "Usage: $(basename "$0") [--clean-db]"
            exit 0
            ;;
        *)
            echo "Unknown option: $arg (supported: --clean-db)" >&2
            exit 1
            ;;
    esac
done

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"
cd "$ROOT_DIR/deployment/dev"

# 1. Environment variables
export RUST_BACKTRACE="1"
# The role over config/ds-agent.dev.yaml (see config/README.md).
export EUNOMIA_DS_AGENT__ADDRESS__HTTP__PORT="1200"
export EUNOMIA_DS_AGENT__ADDRESS__GRPC__PORT="1201"
export EUNOMIA_DS_AGENT__DB__PORT="1400"
export EUNOMIA_DS_AGENT__DB__NAME="mini_provider"
export EUNOMIA_DS_AGENT__CACHE__PORT="6379"
export EUNOMIA_DS_AGENT__AUTH__WALLET__API__HTTP__PORT="7002"
export EUNOMIA_DS_AGENT__AUTH__DISPLAY__NAME="EunomiaProvider"
export EUNOMIA_DS_AGENT__AUTH__LEGAL_PERSON__NAME="EunomiaProvider"
export EUNOMIA_DS_AGENT__VAULT__DIR="./../../static/vault/provider/store"
export EUNOMIA_DS_AGENT__VAULT__SEED_DIR="./../../static/vault/provider"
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

# 2. Start dependencies (optionally wiping volumes first)
if [ "$CLEAN_DB" = "1" ] || [ "$CLEAN_DB" = "true" ]; then
    echo -e "\033[0;33mResetting provider database, Redis, and wallet volumes (--clean-db)...\033[0m"
    docker compose -f docker-compose.provider.yaml down -v --remove-orphans
fi
echo -e "\033[0;36mStarting dependencies (provider)...\033[0m"
docker compose -f docker-compose.provider.yaml up -d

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
cargo run setup -e ../../config/ds-agent.dev.yaml

echo -e "\033[0;36mStarting provider...\033[0m"
cargo watch -i "vault/*" -x "run start -e ../../config/ds-agent.dev.yaml"
