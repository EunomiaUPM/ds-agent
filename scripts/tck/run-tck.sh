#!/usr/bin/env bash
# =============================================================================
# run-tck.sh — Prepares the environment and launches the DSP TCK
#              (eclipse-dataspacetck/dsp-tck release/1.0.0-RC6)
#
# Two independent choices, each with or without Docker:
#   --agents=standalone|docker|local
#             standalone: self-contained examples stack (Provider + Consumer + Fafnir + Mock Backend,
#                         no external Heimdall repo checkout needed — recommended for CI)
#             docker:     start heimdall + mini provider/consumer with compose
#             local:      use agents already running on this machine (cargo, IDE)
#   --tck=docker|jar
#             docker:     run eclipsedataspacetck/dsp-tck-runtime:1.0.0-RC6
#             jar:        run the TCK runtime jar with java (TCK_JAR=<path>)
#
# The agents must run with DSP_TCK_MAPPING pointing at tck/tck_mapping.json: in standalone/docker
# mode the script injects it via a compose override; in local mode export it before starting them.
#
# Other flags: --seed-only, --tck-only, --no-consumer-tests, --teardown.
# =============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"
DEPLOYMENT_DIR="$ROOT_DIR/deployment"
EXAMPLES_COMPOSE="$ROOT_DIR/examples/docker-compose.yaml"
HEIMDALL_DIR="${HEIMDALL_DIR:-$(cd "$ROOT_DIR/../heimdall" 2>/dev/null && pwd || echo "")}"
TCK_DIR="$ROOT_DIR/tck"
TCK_PROPS="$TCK_DIR/tck.properties"
TCK_MAPPING="$TCK_DIR/tck_mapping.json"
TCK_LOG_FILE="${TCK_LOG_FILE:-$TCK_DIR/tck-run.log}"

PROVIDER_URL="${PROVIDER_URL:-http://127.0.0.1:1200}"
CONSUMER_URL="${CONSUMER_URL:-http://127.0.0.1:1100}"
AUTHORITY_URL="${AUTHORITY_URL:-http://127.0.0.1:1500}"

# URLs visible from inside Docker containers (overridden automatically in --agents=standalone).
DOCKER_PROVIDER_URL="${DOCKER_PROVIDER_URL:-}"
DOCKER_CONSUMER_URL="${DOCKER_CONSUMER_URL:-}"
DOCKER_HOST_NAME="${DOCKER_HOST_NAME:-host.docker.internal}"
TCK_CALLBACK_URL="${TCK_CALLBACK_URL:-}"
TCK_DOCKER_NETWORK="${TCK_DOCKER_NETWORK:-}"
TCK_ACCESS_URL="${TCK_ACCESS_URL:-}"

TCK_IMAGE="${TCK_IMAGE:-eclipsedataspacetck/dsp-tck-runtime:1.0.0-RC6}"
# 8888 is often taken by Jupyter on loopback, which then answers the agents' callbacks.
TCK_PORT="${TCK_PORT:-18888}"
# Runtime jar for --tck=jar, and the arguments it takes.
TCK_JAR="${TCK_JAR:-}"
TCK_JAVA_OPTS="${TCK_JAVA_OPTS:-}"

# Agent image for --agents=docker; the published one predates TCK mode.
AGENT_IMAGE="${AGENT_IMAGE:-}"
# Where the agents read the mapping, on this machine and inside their containers.
TCK_MAPPING_IN_CONTAINER="/app/tck/tck_mapping.json"
TCK_OVERRIDE_DIR="${TCK_OVERRIDE_DIR:-${TMPDIR:-/tmp}/ds-protocol-tck}"

if command -v docker >/dev/null 2>&1; then
  if [[ -n "$HEIMDALL_DIR" && -f "$HEIMDALL_DIR/docker-compose.yml" ]]; then
    AGENTS_MODE="${AGENTS_MODE:-docker}"
  else
    AGENTS_MODE="${AGENTS_MODE:-standalone}"
  fi
  TCK_RUNNER="${TCK_RUNNER:-docker}"
else
  AGENTS_MODE="${AGENTS_MODE:-local}"
  TCK_RUNNER="${TCK_RUNNER:-jar}"
fi

SEED_ONLY=false
TCK_ONLY=false
NO_CONSUMER_TESTS=false
TEARDOWN_AFTER=false

for arg in "$@"; do
  case $arg in
    --seed-only)         SEED_ONLY=true ;;
    --tck-only)          TCK_ONLY=true ;;
    --no-consumer-tests) NO_CONSUMER_TESTS=true ;;
    --teardown)          TEARDOWN_AFTER=true ;;
    --agents=*)          AGENTS_MODE="${arg#*=}" ;;
    --tck=*)             TCK_RUNNER="${arg#*=}" ;;
    -h|--help)           sed -n '2,20p' "$0"; exit 0 ;;
    *)                   echo "Unknown option: $arg (see --help)" >&2; exit 2 ;;
  esac
done

case "$AGENTS_MODE" in standalone|docker|local) ;; *) echo "--agents must be standalone, docker, or local" >&2; exit 2 ;; esac
case "$TCK_RUNNER" in docker|jar) ;; *) echo "--tck must be docker or jar" >&2; exit 2 ;; esac

if [[ "$AGENTS_MODE" == "standalone" ]]; then
  DOCKER_PROVIDER_URL="${DOCKER_PROVIDER_URL:-http://provider:1200}"
  DOCKER_CONSUMER_URL="${DOCKER_CONSUMER_URL:-http://consumer:1100}"
  TCK_DOCKER_NETWORK="${TCK_DOCKER_NETWORK:-ds-protocol-examples_default}"
  TCK_ACCESS_URL="${TCK_ACCESS_URL:-http://mock-backend:8080/health}"
  if [[ "$TCK_RUNNER" == "docker" ]]; then
    TCK_CALLBACK_URL="${TCK_CALLBACK_URL:-http://dsp-tck:${TCK_PORT}}"
  else
    TCK_CALLBACK_URL="${TCK_CALLBACK_URL:-http://${DOCKER_HOST_NAME}:${TCK_PORT}}"
  fi
else
  DOCKER_PROVIDER_URL="${DOCKER_PROVIDER_URL:-http://host.docker.internal:1200}"
  DOCKER_CONSUMER_URL="${DOCKER_CONSUMER_URL:-http://host.docker.internal:1100}"
  TCK_ACCESS_URL="${TCK_ACCESS_URL:-http://127.0.0.1:18080/health}"
fi

# ── helpers ───────────────────────────────────────────────────────────────────
log()  { printf '\n\033[36m▶ %s\033[0m\n' "$*" >&2; }
ok()   { printf '\033[32m  ✓ %s\033[0m\n' "$*" >&2; }
warn() { printf '\033[33m  ! %s\033[0m\n' "$*" >&2; }
die()  { printf '\033[31m  ✗ %s\033[0m\n' "$*" >&2; exit 1; }
new_uuid() { uuidgen 2>/dev/null | tr '[:upper:]' '[:lower:]' || cat /proc/sys/kernel/random/uuid; }

# shellcheck source=../lib/auth.sh
source "$SCRIPT_DIR/../lib/auth.sh"

curl_j() {
  local method=$1 url=$2 body=${3:-}
  eunomia_auth "$url"
  if [[ -n "$body" ]]; then
    curl -sf -X "$method" ${AUTH_ARGS[@]+"${AUTH_ARGS[@]}"} -H "Content-Type: application/json" -d "$body" "$url"
  else
    curl -sf -X "$method" ${AUTH_ARGS[@]+"${AUTH_ARGS[@]}"} -H "Content-Type: application/json" "$url"
  fi
}

wait_for_health() {
  local name=$1 url=$2
  log "Waiting for $name to be healthy at $url"
  local i=0
  until curl -sf "$url/.well-known/dspace-version" >/dev/null 2>&1; do
    ((i++))
    [[ $i -ge 90 ]] && die "$name did not respond after 3 minutes"
    sleep 2
  done
  ok "$name ready"
}

wait_for_authority() {
  local name=$1 url=$2
  log "Waiting for $name to be healthy at $url"
  local i=0
  until curl -sf "$url/.well-known/openid-credential-issuer" >/dev/null 2>&1; do
    ((i++))
    [[ $i -ge 90 ]] && die "$name did not respond after 3 minutes"
    sleep 2
  done
  ok "$name ready"
}

# ── Where each side reaches the other ────────────────────────────────────────
tck_to_provider() { [[ "$TCK_RUNNER" == "docker" ]] && echo "$DOCKER_PROVIDER_URL" || echo "$PROVIDER_URL"; }
tck_to_consumer() { [[ "$TCK_RUNNER" == "docker" ]] && echo "$DOCKER_CONSUMER_URL" || echo "$CONSUMER_URL"; }
tck_callback() {
  if [[ -n "$TCK_CALLBACK_URL" ]]; then
    echo "$TCK_CALLBACK_URL"
  elif [[ "$AGENTS_MODE" == "docker" || "$AGENTS_MODE" == "standalone" ]]; then
    echo "http://${DOCKER_HOST_NAME}:${TCK_PORT}"
  else
    echo "http://127.0.0.1:${TCK_PORT}"
  fi
}

require() {
  command -v "$1" >/dev/null 2>&1 || die "$1 is required for $2"
}

# ── PHASE 1: agents ──────────────────────────────────────────────────────────
# Compose override giving <service> the TCK mapping (and AGENT_IMAGE when set).
write_override() {
  local service=$1 file="$TCK_OVERRIDE_DIR/docker-compose.tck.$1.yaml"
  mkdir -p "$TCK_OVERRIDE_DIR" "$TCK_DIR"
  {
    echo "services:"
    if [[ -n "$AGENT_IMAGE" ]]; then
      echo "  ${service}-setup:"
      echo "    image: \"${AGENT_IMAGE}\""
    fi
    echo "  ${service}:"
    [[ -n "$AGENT_IMAGE" ]] && echo "    image: \"${AGENT_IMAGE}\""
    echo "    environment:"
    echo "      DSP_TCK_MAPPING: \"${TCK_MAPPING_IN_CONTAINER}\""
    echo "    volumes:"
    echo "      - \"${TCK_DIR}:$(dirname "$TCK_MAPPING_IN_CONTAINER")\""
  } > "$file"
  echo "$file"
}

write_standalone_override() {
  local file="$TCK_OVERRIDE_DIR/docker-compose.tck.standalone.yaml"
  mkdir -p "$TCK_OVERRIDE_DIR" "$TCK_DIR"
  cat > "$file" <<EOF
services:
  provider:
    environment:
      DSP_TCK_MAPPING: "${TCK_MAPPING_IN_CONTAINER}"
    volumes:
      - "${TCK_DIR}:$(dirname "$TCK_MAPPING_IN_CONTAINER")"
    extra_hosts:
      - "host.docker.internal:host-gateway"
  consumer:
    environment:
      DSP_TCK_MAPPING: "${TCK_MAPPING_IN_CONTAINER}"
    volumes:
      - "${TCK_DIR}:$(dirname "$TCK_MAPPING_IN_CONTAINER")"
    extra_hosts:
      - "host.docker.internal:host-gateway"
EOF
  echo "$file"
}

start_stacks() {
  require docker "--agents=$AGENTS_MODE"
  if [[ "$AGENTS_MODE" == "standalone" ]]; then
    log "Starting standalone Docker stack (Provider + Consumer + Fafnir + Mock Backend) in TCK mode"
    local override
    override="$(write_standalone_override)"
    # A prebuilt AGENT_IMAGE (as in CI) is used as is; otherwise the image is built here.
    local build_flag="--build"
    if [[ -n "$AGENT_IMAGE" ]] && docker image inspect "$AGENT_IMAGE" >/dev/null 2>&1; then
      build_flag="--no-build"
    fi
    EUNOMIA_IMAGE="${AGENT_IMAGE:-eunomia-local:tck}" \
      docker compose -f "$EXAMPLES_COMPOSE" -f "$override" up -d "$build_flag" --wait
    ok "Standalone TCK stack started"
    return
  fi

  log "Starting Docker stacks (heimdall + provider + consumer) in TCK mode"
  if [[ -z "$HEIMDALL_DIR" || ! -f "$HEIMDALL_DIR/docker-compose.yml" ]]; then
    die "Heimdall directory not found. Set HEIMDALL_DIR, place heimdall next to ds-protocol, or pass --agents=standalone."
  fi
  [[ -n "$AGENT_IMAGE" ]] || warn "AGENT_IMAGE not set: the compose image must already include TCK mode"

  docker compose -f "$HEIMDALL_DIR/docker-compose.yml" up -d
  docker compose -f "$DEPLOYMENT_DIR/docker-compose.mini.provider.yaml" \
    -f "$(write_override provider)" up -d
  docker compose -f "$DEPLOYMENT_DIR/docker-compose.mini.consumer.yaml" \
    -f "$(write_override consumer)" up -d
  ok "Containers started"
}

teardown_stacks() {
  [[ "$TEARDOWN_AFTER" == "true" ]] || return 0
  if [[ "$AGENTS_MODE" == "standalone" ]]; then
    log "Tearing down standalone TCK stack"
    docker compose -f "$EXAMPLES_COMPOSE" down -v || true
  fi
}

local_agents_hint() {
  log "Using agents already running locally (--agents=local)"
  warn "Start provider and consumer in TCK mode:"
  warn "  task deployment:dev:provider:tck   and   task deployment:dev:consumer:tck"
  warn "  (or export DSP_TCK_MAPPING=$TCK_MAPPING before starting them yourself)"
}

# Both agents mount the TCK trigger only in TCK mode, so a 404 there means the mapping is unset.
check_tck_mode() {
  local name url code
  for name in Provider Consumer; do
    [[ "$name" == "Provider" ]] && url=$PROVIDER_URL || url=$CONSUMER_URL
    code=$(curl -s -o /dev/null -w '%{http_code}' -X POST -H "Content-Type: application/json" \
      -d '{}' "$url/dsp/current/transfers/tck/transfers/requests" || true)
    if [[ "$code" == "404" || "$code" == "000" ]]; then
      die "$name at $url is not in TCK mode (got $code): start it with DSP_TCK_MAPPING set"
    fi
  done
  ok "Provider and consumer are in TCK mode"
}

# ── PHASE 2: onboarding ───────────────────────────────────────────────────────
run_onboarding() {
  log "Executing peer onboarding ($AGENTS_MODE agents)"
  if [[ "$AGENTS_MODE" == "standalone" ]]; then
    PROVIDER_URL="$PROVIDER_URL" \
    CONSUMER_URL="$CONSUMER_URL" \
      bash "$ROOT_DIR/examples/scripts/onboard.sh"
  elif [[ "$AGENTS_MODE" == "docker" ]]; then
    AUTHORITY_URL="$AUTHORITY_URL" \
    CONSUMER_URL="$CONSUMER_URL"   \
    PROVIDER_URL="$PROVIDER_URL"   \
    DOCKER_AUTHORITY_URL="${DOCKER_AUTHORITY_URL:-http://host.docker.internal:1500}" \
    DOCKER_CONSUMER_URL="$DOCKER_CONSUMER_URL" \
    DOCKER_PROVIDER_URL="$DOCKER_PROVIDER_URL" \
      bash "$SCRIPT_DIR/../onboarding/auto-onboarding-mini.sh"
  else
    AUTHORITY_URL="$AUTHORITY_URL" \
    CONSUMER_URL="$CONSUMER_URL"   \
    PROVIDER_URL="$PROVIDER_URL"   \
      bash "$SCRIPT_DIR/../onboarding/auto-onboarding-dev.sh"
  fi
  ok "Onboarding completed"
}

# ── PHASE 3: the token the TCK presents ──────────────────────────────────────
# The TCK always calls itself TCK_PARTICIPANT and holds no GNAP grant: in TCK mode
# (DSP_TCK_MAPPING) both agents take that id as its token, on their DSP routes and towards it.
TCK_TOKEN="TCK_PARTICIPANT"

# ── PHASE 4 & 5: Seeding ──────────────────────────────────────────────────────
run_seeding() {
  log "Seeding TCK data using populate_tck.sh"
  PROVIDER_URL="$PROVIDER_URL" \
  CONSUMER_URL="$CONSUMER_URL" \
  OUTPUT_MAPPING="$TCK_MAPPING" \
  TCK_ACCESS_URL="$TCK_ACCESS_URL" \
    bash "$SCRIPT_DIR/populate_tck.sh"
}

# ── PHASE 6: generate tck.properties ──────────────────────────────────────────
generate_properties() {
  local token=$1
  log "Generating $TCK_PROPS"

  if [[ ! -f "$TCK_MAPPING" ]]; then
    die "Mapping file $TCK_MAPPING not found. Seeding must have failed."
  fi

  local mapping
  mapping=$(cat "$TCK_MAPPING")

  lookup_ds()    { echo "$mapping" | jq -r --arg k "$1" '.datasets[$k] // "MISSING"'; }
  lookup_offer() { echo "$mapping" | jq -r --arg k "$1" '.offers[$k] // "MISSING"'; }
  lookup_agr_p() { echo "$mapping" | jq -r --arg k "$1" '.provider_agreements[$k] // "MISSING"'; }
  lookup_agr_c() { echo "$mapping" | jq -r --arg k "$1" '.consumer_agreements[$k] // "MISSING"'; }

  local agent_id provider_url consumer_url consumer_init_block
  agent_id=$(curl_j GET "$PROVIDER_URL/api/v1/mates/myself" | jq -r '.participant_id // "urn:provider"')
  provider_url=$(tck_to_provider)
  consumer_url=$(tck_to_consumer)

  if [[ "$NO_CONSUMER_TESTS" == "true" ]]; then
    consumer_init_block="# Consumer-side suites (CN_C, TP_C) disabled via --no-consumer-tests"
  else
    consumer_init_block="dataspacetck.dsp.connector.negotiation.initiate.url=${consumer_url}/dsp/current/negotiations/tck/negotiations/requests
dataspacetck.dsp.connector.transfer.initiate.url=${consumer_url}/dsp/current/transfers/tck/transfers/requests"
  fi

  cat > "$TCK_PROPS" <<EOF
# ============================================================
# DSP TCK — eclipse-dataspacetck/dsp-tck release/1.0.0-RC6
# Automatically generated by scripts/tck/run-tck.sh
# agents: ${AGENTS_MODE}, tck: ${TCK_RUNNER}
# ============================================================

dataspacetck.debug=true
dataspacetck.dsp.local.connector=false

dataspacetck.host=0.0.0.0
dataspacetck.port=${TCK_PORT}
dataspacetck.callback.address=$(tck_callback)

dataspacetck.dsp.connector.agent.id=${agent_id}
dataspacetck.dsp.connector.http.url=${provider_url}/dsp/current
dataspacetck.dsp.connector.http.base.url=${provider_url}
dataspacetck.dsp.connector.http.headers.authorization=Bearer ${token}

dataspacetck.dsp.default.wait=15000

${consumer_init_block}

# ── Catalog ───────────────────────────────────────────────────────────────────
CAT_01_01_DATASETID=$(lookup_ds CAT0101)
CAT_01_02_DATASETID=$(lookup_ds CAT0102)
# CAT:01-03 asks for a dataset that must not exist, so it gets a fresh id, never a seeded one.
CAT_01_03_DATASETID=urn:dataset:$(new_uuid)

# ── Negotiation Provider (CN) ─────────────────────────────────────────────────
CN_01_01_DATASETID=$(lookup_ds CN0101)
CN_01_01_OFFERID=$(lookup_offer CN0101)
CN_01_02_DATASETID=$(lookup_ds CN0102)
CN_01_02_OFFERID=$(lookup_offer CN0102)
CN_01_03_DATASETID=$(lookup_ds CN0103)
CN_01_03_OFFERID=$(lookup_offer CN0103)
CN_01_04_DATASETID=$(lookup_ds CN0104)
CN_01_04_OFFERID=$(lookup_offer CN0104)
CN_02_01_DATASETID=$(lookup_ds CN0201)
CN_02_01_OFFERID=$(lookup_offer CN0201)
CN_02_02_DATASETID=$(lookup_ds CN0202)
CN_02_02_OFFERID=$(lookup_offer CN0202)
CN_02_03_DATASETID=$(lookup_ds CN0203)
CN_02_03_OFFERID=$(lookup_offer CN0203)
CN_02_04_DATASETID=$(lookup_ds CN0204)
CN_02_04_OFFERID=$(lookup_offer CN0204)
CN_02_05_DATASETID=$(lookup_ds CN0205)
CN_02_05_OFFERID=$(lookup_offer CN0205)
CN_02_06_DATASETID=$(lookup_ds CN0206)
CN_02_06_OFFERID=$(lookup_offer CN0206)
CN_02_07_DATASETID=$(lookup_ds CN0207)
CN_02_07_OFFERID=$(lookup_offer CN0207)
CN_03_01_DATASETID=$(lookup_ds CN0301)
CN_03_01_OFFERID=$(lookup_offer CN0301)
CN_03_02_DATASETID=$(lookup_ds CN0302)
CN_03_02_OFFERID=$(lookup_offer CN0302)
CN_03_03_DATASETID=$(lookup_ds CN0303)
CN_03_03_OFFERID=$(lookup_offer CN0303)
CN_03_04_DATASETID=$(lookup_ds CN0304)
CN_03_04_OFFERID=$(lookup_offer CN0304)

# ── Negotiation Consumer (CN_C) ───────────────────────────────────────────────
CN_C_01_01_DATASETID=$(lookup_ds CNC0101)
CN_C_01_01_OFFERID=$(lookup_offer CNC0101)
CN_C_01_02_DATASETID=$(lookup_ds CNC0102)
CN_C_01_02_OFFERID=$(lookup_offer CNC0102)
CN_C_01_03_DATASETID=$(lookup_ds CNC0103)
CN_C_01_03_OFFERID=$(lookup_offer CNC0103)
CN_C_01_04_DATASETID=$(lookup_ds CNC0104)
CN_C_01_04_OFFERID=$(lookup_offer CNC0104)
CN_C_02_01_DATASETID=$(lookup_ds CNC0201)
CN_C_02_01_OFFERID=$(lookup_offer CNC0201)
CN_C_02_02_DATASETID=$(lookup_ds CNC0202)
CN_C_02_02_OFFERID=$(lookup_offer CNC0202)
CN_C_02_03_DATASETID=$(lookup_ds CNC0203)
CN_C_02_03_OFFERID=$(lookup_offer CNC0203)
CN_C_02_04_DATASETID=$(lookup_ds CNC0204)
CN_C_02_04_OFFERID=$(lookup_offer CNC0204)
CN_C_02_05_DATASETID=$(lookup_ds CNC0205)
CN_C_02_05_OFFERID=$(lookup_offer CNC0205)
CN_C_02_06_DATASETID=$(lookup_ds CNC0206)
CN_C_02_06_OFFERID=$(lookup_offer CNC0206)
CN_C_03_01_DATASETID=$(lookup_ds CNC0301)
CN_C_03_01_OFFERID=$(lookup_offer CNC0301)
CN_C_03_02_DATASETID=$(lookup_ds CNC0302)
CN_C_03_02_OFFERID=$(lookup_offer CNC0302)
CN_C_03_03_DATASETID=$(lookup_ds CNC0303)
CN_C_03_03_OFFERID=$(lookup_offer CNC0303)
CN_C_03_04_DATASETID=$(lookup_ds CNC0304)
CN_C_03_04_OFFERID=$(lookup_offer CNC0304)
CN_C_03_05_DATASETID=$(lookup_ds CNC0305)
CN_C_03_05_OFFERID=$(lookup_offer CNC0305)
CN_C_03_06_DATASETID=$(lookup_ds CNC0306)
CN_C_03_06_OFFERID=$(lookup_offer CNC0306)

# ── Transfer Provider (TP) ────────────────────────────────────────────────────
TP_01_01_AGREEMENTID=$(lookup_agr_p TP0101)
TP_01_01_FORMAT=HttpData-PULL
TP_01_02_AGREEMENTID=$(lookup_agr_p TP0102)
TP_01_02_FORMAT=HttpData-PULL
TP_01_03_AGREEMENTID=$(lookup_agr_p TP0103)
TP_01_03_FORMAT=HttpData-PULL
TP_01_04_AGREEMENTID=$(lookup_agr_p TP0104)
TP_01_04_FORMAT=HttpData-PULL
TP_01_05_AGREEMENTID=$(lookup_agr_p TP0105)
TP_01_05_FORMAT=HttpData-PULL
TP_02_01_AGREEMENTID=$(lookup_agr_p TP0201)
TP_02_01_FORMAT=HttpData-PULL
TP_02_02_AGREEMENTID=$(lookup_agr_p TP0202)
TP_02_02_FORMAT=HttpData-PULL
TP_02_03_AGREEMENTID=$(lookup_agr_p TP0203)
TP_02_03_FORMAT=HttpData-PULL
# Note: upstream dsp-tck 1.0.0-RC6 skips 02-04 numbering; seeded for forward compatibility.
TP_02_04_AGREEMENTID=$(lookup_agr_p TP0204)
TP_02_04_FORMAT=HttpData-PULL
TP_02_05_AGREEMENTID=$(lookup_agr_p TP0205)
TP_02_05_FORMAT=HttpData-PULL
TP_03_01_AGREEMENTID=$(lookup_agr_p TP0301)
TP_03_01_FORMAT=HttpData-PULL
TP_03_02_AGREEMENTID=$(lookup_agr_p TP0302)
TP_03_02_FORMAT=HttpData-PULL
TP_03_03_AGREEMENTID=$(lookup_agr_p TP0303)
TP_03_03_FORMAT=HttpData-PULL
TP_03_04_AGREEMENTID=$(lookup_agr_p TP0304)
TP_03_04_FORMAT=HttpData-PULL
TP_03_05_AGREEMENTID=$(lookup_agr_p TP0305)
TP_03_05_FORMAT=HttpData-PULL
TP_03_06_AGREEMENTID=$(lookup_agr_p TP0306)
TP_03_06_FORMAT=HttpData-PULL

# ── Transfer Consumer (TP_C) ──────────────────────────────────────────────────
TP_C_01_01_AGREEMENTID=$(lookup_agr_c TPC0101)
TP_C_01_01_FORMAT=HttpData-PULL
TP_C_01_02_AGREEMENTID=$(lookup_agr_c TPC0102)
TP_C_01_02_FORMAT=HttpData-PULL
TP_C_01_03_AGREEMENTID=$(lookup_agr_c TPC0103)
TP_C_01_03_FORMAT=HttpData-PULL
TP_C_01_04_AGREEMENTID=$(lookup_agr_c TPC0104)
TP_C_01_04_FORMAT=HttpData-PULL
TP_C_01_05_AGREEMENTID=$(lookup_agr_c TPC0105)
TP_C_01_05_FORMAT=HttpData-PULL
TP_C_02_01_AGREEMENTID=$(lookup_agr_c TPC0201)
TP_C_02_01_FORMAT=HttpData-PULL
TP_C_02_02_AGREEMENTID=$(lookup_agr_c TPC0202)
TP_C_02_02_FORMAT=HttpData-PULL
TP_C_02_03_AGREEMENTID=$(lookup_agr_c TPC0203)
TP_C_02_03_FORMAT=HttpData-PULL
# Note: upstream dsp-tck 1.0.0-RC6 skips 02-04 numbering; seeded for forward compatibility.
TP_C_02_04_AGREEMENTID=$(lookup_agr_c TPC0204)
TP_C_02_04_FORMAT=HttpData-PULL
TP_C_02_05_AGREEMENTID=$(lookup_agr_c TPC0205)
TP_C_02_05_FORMAT=HttpData-PULL
TP_C_03_01_AGREEMENTID=$(lookup_agr_c TPC0301)
TP_C_03_01_FORMAT=HttpData-PULL
TP_C_03_02_AGREEMENTID=$(lookup_agr_c TPC0302)
TP_C_03_02_FORMAT=HttpData-PULL
TP_C_03_03_AGREEMENTID=$(lookup_agr_c TPC0303)
TP_C_03_03_FORMAT=HttpData-PULL
TP_C_03_04_AGREEMENTID=$(lookup_agr_c TPC0304)
TP_C_03_04_FORMAT=HttpData-PULL
TP_C_03_05_AGREEMENTID=$(lookup_agr_c TPC0305)
TP_C_03_05_FORMAT=HttpData-PULL
TP_C_03_06_AGREEMENTID=$(lookup_agr_c TPC0306)
TP_C_03_06_FORMAT=HttpData-PULL
EOF

  ok "tck.properties generated at $TCK_PROPS"
}

# ── PHASE 7: launch TCK & assert zero failures ────────────────────────────────
check_tck_port() {
  command -v lsof >/dev/null 2>&1 || return 0
  local holders
  holders=$(lsof -nP -iTCP:"$TCK_PORT" -sTCP:LISTEN 2>/dev/null \
    | awk 'NR>1 {print $1" (pid "$2")"}' | sort -u || true)
  [[ -z "$holders" ]] || die "Port $TCK_PORT is taken by: $(echo "$holders") — free it or set TCK_PORT"
}

assert_tck_passed() {
  local log_file=$1
  [[ -f "$log_file" ]] || die "TCK log file $log_file was not produced"

  local clean_log passed failed
  clean_log=$(sed -E $'s/\x1b\\[[0-9;]*[A-Za-z]//g' "$log_file")
  passed=$(printf '%s\n' "$clean_log" | sed -nE 's/.*Passed tests: ([0-9]+).*/\1/p' | tail -n 1)
  failed=$(printf '%s\n' "$clean_log" | sed -nE 's/.*Failed tests: ([0-9]+).*/\1/p' | tail -n 1)

  if [[ -z "$passed" || -z "$failed" ]]; then
    die "TCK run did not complete with a summary line (see $log_file)"
  fi
  if (( failed > 0 )); then
    die "TCK reported $failed failed test(s) (passed: $passed) — see $log_file"
  fi
  if (( passed == 0 )); then
    die "TCK executed 0 passing tests — check $TCK_PROPS and $log_file"
  fi
  ok "DSP TCK passed: $passed passed, $failed failed (log: $log_file)"
}

run_tck() {
  [[ -f "$TCK_PROPS" ]] || die "$TCK_PROPS not found: run without --tck-only first"
  mkdir -p "$(dirname "$TCK_LOG_FILE")"
  if command -v docker >/dev/null 2>&1; then
    docker rm -f dsp-tck >/dev/null 2>&1 || true
  fi
  check_tck_port

  local status=0
  if [[ "$TCK_RUNNER" == "docker" ]]; then
    require docker "--tck=docker"
    log "Launching TCK Docker: $TCK_IMAGE (logging to $TCK_LOG_FILE)"
    docker pull "$TCK_IMAGE" >&2
    local net_args=()
    [[ -n "$TCK_DOCKER_NETWORK" ]] && net_args=(--network "$TCK_DOCKER_NETWORK")
    docker run --rm --name dsp-tck \
      ${net_args[@]+"${net_args[@]}"} \
      --add-host "host.docker.internal:host-gateway" \
      -p "${TCK_PORT}:${TCK_PORT}" \
      --mount "type=bind,source=${TCK_PROPS},target=/etc/tck/config.properties" \
      "$TCK_IMAGE" 2>&1 | tee "$TCK_LOG_FILE" || status=$?
  else
    require java "--tck=jar"
    [[ -n "$TCK_JAR" && -f "$TCK_JAR" ]] \
      || die "--tck=jar needs TCK_JAR pointing at the dsp-tck runtime jar (release 1.0.0-RC6)"
    log "Launching TCK jar: $TCK_JAR (logging to $TCK_LOG_FILE)"
    # shellcheck disable=SC2086
    java $TCK_JAVA_OPTS -jar "$TCK_JAR" -config "$TCK_PROPS" 2>&1 | tee "$TCK_LOG_FILE" || status=$?
  fi

  if (( status != 0 )); then
    die "TCK runner exited with non-zero status $status (see $TCK_LOG_FILE)"
  fi
  assert_tck_passed "$TCK_LOG_FILE"
}

# ── Main Orchestration ────────────────────────────────────────────────────────
main() {
  trap teardown_stacks EXIT

  echo ""
  echo "╔══════════════════════════════════════════════════════╗"
  echo "║        DSP TCK runner — eclipse-dataspacetck         ║"
  echo "╚══════════════════════════════════════════════════════╝"
  echo "  agents: $AGENTS_MODE · tck: $TCK_RUNNER"

  if [[ "$TCK_ONLY" == "true" ]]; then
    log "--tck-only mode: skipping setup"
    run_tck
    exit 0
  fi

  if [[ "$SEED_ONLY" != "true" ]]; then
    if [[ "$AGENTS_MODE" == "docker" || "$AGENTS_MODE" == "standalone" ]]; then
      start_stacks
    else
      local_agents_hint
    fi
    if [[ "$AGENTS_MODE" == "docker" ]]; then
      wait_for_authority "Authority" "$AUTHORITY_URL"
    elif [[ "$AGENTS_MODE" == "local" ]] && curl -sf "$AUTHORITY_URL/.well-known/openid-credential-issuer" >/dev/null 2>&1; then
      ok "Authority ready"
    fi
    wait_for_health "Provider" "$PROVIDER_URL"
    wait_for_health "Consumer" "$CONSUMER_URL"
    check_tck_mode
    run_onboarding
  fi

  run_seeding

  generate_properties "$TCK_TOKEN"

  if [[ "$SEED_ONLY" == "true" ]]; then
    ok "Seeding completed. tck.properties ready."
    exit 0
  fi

  run_tck
}

main
