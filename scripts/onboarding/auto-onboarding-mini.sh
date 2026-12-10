#!/bin/bash
# Bidirectional SSI onboarding for containerized mini stacks:
#   1. Preflight reachability check (Authority, Consumer, Provider)
#   2. Wallet linking + DID discovery
#   3. Credential issuance (OID4VCI) for BOTH Consumer and Provider from Authority
#   4. Mutual GNAP + OID4VP authentication (Consumer <-> Provider) with HTTP 2xx checks
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

export AUTHORITY_URL="${AUTHORITY_URL:-http://127.0.0.1:1500}"
export CONSUMER_URL="${CONSUMER_URL:-http://127.0.0.1:1100}"
export PROVIDER_URL="${PROVIDER_URL:-http://127.0.0.1:1200}"

export INTERNAL_AUTHORITY_URL="${DOCKER_AUTHORITY_URL:-${INTERNAL_AUTHORITY_URL:-http://host.docker.internal:1500}}"
export INTERNAL_CONSUMER_URL="${DOCKER_CONSUMER_URL:-${INTERNAL_CONSUMER_URL:-http://host.docker.internal:1100}}"
export INTERNAL_PROVIDER_URL="${DOCKER_PROVIDER_URL:-${INTERNAL_PROVIDER_URL:-http://host.docker.internal:1200}}"

exec bash "$SCRIPT_DIR/auto-onboarding-dev.sh" "$@"
