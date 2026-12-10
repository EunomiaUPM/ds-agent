#!/usr/bin/env bash
# =============================================================================
# run-full-ssi-e2e.sh — Executes the 6 TRL 6 Full-SSI verification scenarios
# against `deployment/qa/docker-compose.full-ssi.yaml`:
#   1. Keycloak `strict=true` OIDC JWT verification & multi-role isolation (`/admin`, `/admin/orgA`, `/admin/orgB`)
#   2. OID4VCI issuance from Heimdall + bidirectional GNAP/OID4VP onboarding
#   3. Gaia-X self-attestation (`notary/certificate`)
#   4. DSP 2025-1 Catalog -> Negotiation -> Transfer (HTTP Pull, Finite, Push, Kafka) over real GNAP tokens
#   5. GNAP grant lifecycle: token for the catalog -> grant widened to a new dataset -> renewal
#      -> revocation seen by both sides
#   6. Hot X.509 certificate rotation (`PUT /api/v1/keystore/identity/certificate`) + a fresh
#      onboarding signed with the rotated identity
# =============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"

KEYCLOAK_URL="${KEYCLOAK_URL:-http://127.0.0.1:18090}"
PROVIDER_URL="${PROVIDER_URL:-http://127.0.0.1:1200}"
CONSUMER_URL="${CONSUMER_URL:-http://127.0.0.1:1100}"
AUTHORITY_URL="${AUTHORITY_URL:-http://127.0.0.1:1500}"
INTERNAL_PROVIDER_URL="${INTERNAL_PROVIDER_URL:-http://provider:1200}"
CATALOG_CONTEXT="https://w3id.org/eunomia/v1/catalog-context.jsonld"
MOCK_URL="${MOCK_URL:-http://127.0.0.1:18080}"
USER_HEADER="${USER_HEADER:-x-eunomia-user-token}"

log() { echo -e "\n\033[36m▶ $*\033[0m" >&2; }
ok()  { echo -e "\033[32m  ✓ $*\033[0m" >&2; }
die() { echo -e "\033[31m  ✗ $*\033[0m" >&2; exit 1; }

kc_token() {
  local user=$1 pass=$2
  curl -sf -X POST "$KEYCLOAK_URL/realms/eunomia/protocol/openid-connect/token" \
    -d "grant_type=password" \
    -d "client_id=eunomia-cli" \
    -d "client_secret=eunomia-qa-cli-secret" \
    -d "username=$user" \
    -d "password=$pass" | jq -r '.access_token'
}

api_code() {
  local method=$1 url=$2 token=$3 body=${4:-}
  if [[ -n "$body" ]]; then
    curl -s -o /dev/null -w '%{http_code}' -X "$method" \
      -H "$USER_HEADER: $token" -H "Content-Type: application/json" -d "$body" "$url"
  else
    curl -s -o /dev/null -w '%{http_code}' -X "$method" \
      -H "$USER_HEADER: $token" "$url"
  fi
}

api_json() {
  local method=$1 url=$2 token=$3 body=${4:-}
  if [[ -n "$body" ]]; then
    curl -sf -X "$method" -H "$USER_HEADER: $token" -H "Content-Type: application/json" -d "$body" "$url"
  else
    curl -sf -X "$method" -H "$USER_HEADER: $token" "$url"
  fi
}

api_status_json() {
  local method=$1 url=$2 token=$3 body=${4:-}
  if [[ -n "$body" ]]; then
    curl -s -w '\n%{http_code}' -X "$method" -H "$USER_HEADER: $token" \
      -H "Content-Type: application/json" -d "$body" "$url"
  else
    curl -s -w '\n%{http_code}' -X "$method" -H "$USER_HEADER: $token" "$url"
  fi
}

b64url() { printf '%s' "$1" | base64 | tr -d '=\n' | tr '/+' '_-'; }

# The peer's DSP base as the consumer reaches it, from its `/.well-known/dspace-version`.
dsp_base() {
  local path
  path=$(curl -sf "$PROVIDER_URL/.well-known/dspace-version" | jq -r '.protocolVersions[0].path')
  if [[ "$path" == http* ]]; then echo "${path%/}"; else echo "$INTERNAL_PROVIDER_URL${path%/}"; fi
}

# The consumer's token towards the provider for `need` (JSON), with `/refresh` when asked.
peer_token() {
  local need=$1 suffix=${2:-} resp code
  resp=$(api_status_json POST "$CONSUMER_URL/api/v1/peer-connection/token/$(b64url "$PROVIDER_DID")$suffix" \
    "$ROOT_TOK" "$(jq -n --argjson need "$need" '{need: $need, requested: true}')")
  code=$(tail -n1 <<<"$resp")
  [[ "$code" =~ ^(200|202)$ ]] || die "peer token$suffix returned HTTP $code: $(sed '$d' <<<"$resp")"
  # 202: the grant needs a new presentation first; there is no token yet.
  if [[ "$code" == "200" ]]; then sed '$d' <<<"$resp" | jq -r '.'; fi
}

# ── Scenario 1: Keycloak strict=true & Multi-Role Isolation ───────────────────
log "Scenario 1: Keycloak strict=true OIDC validation & /admin/orgA vs /admin/orgB isolation"
ROOT_TOK=$(kc_token "root-admin" "root-qa-pass")
ORGA_TOK=$(kc_token "alice" "alice-qa-pass")
ORGB_TOK=$(kc_token "bob" "bob-qa-pass")
[[ -n "$ROOT_TOK" && "$ROOT_TOK" != "null" ]] || die "Could not obtain root Keycloak JWT"

[[ "$(api_code GET "$PROVIDER_URL/admin/api/me" "forged.jwt.token")" == "401" ]] || die "Forged JWT was not rejected with 401"
ME_A=$(api_json GET "$PROVIDER_URL/admin/api/me" "$ORGA_TOK")
[[ "$(echo "$ME_A" | jq -r '.role')" == "/admin/orgA" ]] || die "Unexpected role for alice: $ME_A"

api_json POST "$PROVIDER_URL/api/v1/keystore/secrets" "$ORGA_TOK" \
  '{"key":"/isolated/secret","value":"orga-confidential"}' >/dev/null
[[ "$(api_code GET "$PROVIDER_URL/api/v1/keystore/secrets/isolated/secret" "$ORGB_TOK")" == "404" ]] \
  || die "orgB must not read orgA private secret"
[[ "$(api_code GET "$PROVIDER_URL/api/v1/keystore/live" "$ORGA_TOK")" == "403" ]] \
  || die "Non-root tenant user must receive 403 on /keystore/live"
ok "Keycloak strict=true JWT verification and multi-role isolation passed"

# ── Scenario 2: OID4VCI + Bidirectional GNAP/OID4VP Onboarding ────────────────
log "Scenario 2: OID4VCI credential issuance & bidirectional GNAP/OID4VP onboarding"
EUNOMIA_TOKEN="$ROOT_TOK" \
AUTHORITY_URL="$AUTHORITY_URL" \
PROVIDER_URL="$PROVIDER_URL" \
CONSUMER_URL="$CONSUMER_URL" \
INTERNAL_AUTHORITY_URL="http://heimdall-authority:1500" \
INTERNAL_PROVIDER_URL="$INTERNAL_PROVIDER_URL" \
INTERNAL_CONSUMER_URL="http://consumer:1100" \
  bash "$ROOT_DIR/scripts/onboarding/auto-onboarding-dev.sh"
ok "OID4VCI + GNAP/OID4VP bidirectional onboarding passed"

# ── Scenario 3: Gaia-X Self-Attestation ───────────────────────────────────────
log "Scenario 3: Gaia-X self-attestation endpoints"
GAIA_CERT_CODE=$(api_code GET "$PROVIDER_URL/api/v1/gaia/notary/certificate" "$ROOT_TOK")
[[ "$GAIA_CERT_CODE" =~ ^(200|201)$ ]] || die "Gaia-X notary/certificate returned HTTP $GAIA_CERT_CODE"
ok "Gaia-X notary certificate inspection passed"

# ── Scenario 4: DSP Catalog -> Negotiation -> Transfer (Pull, Finite, Push, Kafka)
log "Scenario 4: Full DSP 2025-1 flows over real GNAP tokens"
EUNOMIA_TOKEN="$ROOT_TOK" \
PROVIDER_URL="$PROVIDER_URL" \
CONSUMER_URL="$CONSUMER_URL" \
MOCK_URL="$MOCK_URL" \
REDPANDA_CONTAINER="qa-redpanda" \
  bash "$ROOT_DIR/examples/scripts/pull-demo.sh"

EUNOMIA_TOKEN="$ROOT_TOK" \
PROVIDER_URL="$PROVIDER_URL" \
CONSUMER_URL="$CONSUMER_URL" \
MOCK_URL="$MOCK_URL" \
  bash "$ROOT_DIR/examples/scripts/pull-finite-demo.sh"

EUNOMIA_TOKEN="$ROOT_TOK" \
PROVIDER_URL="$PROVIDER_URL" \
CONSUMER_URL="$CONSUMER_URL" \
MOCK_URL="$MOCK_URL" \
  bash "$ROOT_DIR/examples/scripts/push-demo.sh"

EUNOMIA_TOKEN="$ROOT_TOK" \
PROVIDER_URL="$PROVIDER_URL" \
CONSUMER_URL="$CONSUMER_URL" \
MOCK_URL="$MOCK_URL" \
REDPANDA_CONTAINER="qa-redpanda" \
  bash "$ROOT_DIR/examples/scripts/kafka-push-demo.sh"
ok "DSP Catalog -> Negotiation -> Transfer (Pull, Finite, Push, Kafka) passed"

# ── Scenario 5: GNAP Grant Lifecycle (widening, renewal, revocation) ──────────
log "Scenario 5: GNAP grant lifecycle (token, widening to a new dataset, renewal, revocation)"
PROVIDER_DID=$(curl -sf "$PROVIDER_URL/.well-known/did.json" | jq -r '.id')
CONSUMER_DID=$(curl -sf "$CONSUMER_URL/.well-known/did.json" | jq -r '.id')
GRANT_ID=$(api_json GET "$CONSUMER_URL/api/v1/peer-connection/request/all" "$ROOT_TOK" \
  | jq -r --arg pid "$PROVIDER_DID" '[.items[] | select(.participant_id == $pid and .status == "Approved")] | last | .id')
[[ -n "$GRANT_ID" && "$GRANT_ID" != "null" ]] || die "Approved GNAP grant not found"
BASE=$(dsp_base)
CATALOG_NEED=$(jq -n --arg base "$BASE" '{kind: "catalog", base: $base}')

FIRST_TOKEN=$(peer_token "$CATALOG_NEED")
[[ -n "$FIRST_TOKEN" && "$FIRST_TOKEN" != "null" ]] || die "No catalog token from the approved grant"
ok "Catalog token issued from grant $GRANT_ID"

# A dataset published after the grant: the grant has to be widened (GNAP PATCH) to reach it.
MAIN_CATALOG_ID=$(api_json GET "$PROVIDER_URL/api/v1/catalog-agent/catalogs/main" "$ROOT_TOK" | jq -r '.["@id"]')
NEW_DATASET=$(api_json POST "$PROVIDER_URL/api/v1/catalog-agent/datasets" "$ROOT_TOK" "$(jq -n \
  --arg ctx "$CATALOG_CONTEXT" --arg cat "$MAIN_CATALOG_ID" \
  '{"@context": $ctx, "@type": "Dataset", "title": {"en": "Grant widening probe"}, "inCatalog": $cat}')" \
  | jq -r '.["@id"]')
[[ -n "$NEW_DATASET" && "$NEW_DATASET" != "null" ]] || die "Could not publish the widening probe dataset"
WIDEN=$(api_status_json POST "$CONSUMER_URL/api/v1/peer-connection/request/$GRANT_ID/access" "$ROOT_TOK" \
  "$(jq -n --arg ds "$NEW_DATASET" '{dataset: $ds}')")
[[ "$(tail -n1 <<<"$WIDEN")" == "200" ]] || die "Grant widening failed: $WIDEN"
[[ "$(sed '$d' <<<"$WIDEN" | jq -r '.pending | type')" == "boolean" ]] || die "Unexpected widening answer: $WIDEN"
ok "Grant $GRANT_ID widened to $NEW_DATASET (pending: $(sed '$d' <<<"$WIDEN" | jq -r '.pending'))"

RENEWED=$(peer_token "$CATALOG_NEED" "/refresh")
if [[ -n "$RENEWED" ]]; then
  [[ "$RENEWED" != "$FIRST_TOKEN" ]] || die "Renewal handed back the same token"
  ok "Token renewed"
else
  ok "Token renewal accepted (pending a new presentation)"
fi

# Revocation: the consumer disconnects; its grant leaves Approved and the provider stops honouring it.
ACTIVE_ID=$(api_json GET "$CONSUMER_URL/api/v1/peer-connection/request/all" "$ROOT_TOK" \
  | jq -r --arg pid "$PROVIDER_DID" '[.items[] | select(.participant_id == $pid and .status == "Approved")] | last | .id')
[[ -n "$ACTIVE_ID" && "$ACTIVE_ID" != "null" ]] || die "No approved grant left to revoke"
[[ "$(api_code DELETE "$CONSUMER_URL/api/v1/peer-connection/request/$ACTIVE_ID" "$ROOT_TOK")" == "204" ]] \
  || die "Revocation of grant $ACTIVE_ID failed"
[[ "$(api_json GET "$CONSUMER_URL/api/v1/peer-connection/request/$ACTIVE_ID" "$ROOT_TOK" | jq -r '.status')" != "Approved" ]] \
  || die "Consumer grant $ACTIVE_ID is still Approved after revocation"
STILL_APPROVED=$(api_json GET "$PROVIDER_URL/api/v1/gate/request/all" "$ROOT_TOK" \
  | jq -r --arg cid "$CONSUMER_DID" '[.items[] | select(.participant_id == $cid and .status == "Approved")] | length')
[[ "$STILL_APPROVED" == "0" ]] || die "Provider still holds $STILL_APPROVED approved grant(s) for the consumer"
ok "Grant revoked on both sides"

# ── Scenario 6: Hot X.509 Certificate Rotation + Onboarding With the New Identity ─
log "Scenario 6: Hot X.509 certificate rotation & onboarding signed with the rotated identity"
NEW_CERT=$(cat "$ROOT_DIR/static/vault/consumer/secrets/cert.pem.example")
NEW_KEY=$(cat "$ROOT_DIR/static/vault/consumer/secrets/private_key.pem.example")
ROT_BODY=$(jq -n --arg c "$NEW_CERT" --arg k "$NEW_KEY" '{certificate: $c, privateKey: $k}')
ROTATED=$(api_json PUT "$PROVIDER_URL/api/v1/keystore/identity/certificate" "$ROOT_TOK" "$ROT_BODY")
[[ "$(echo "$ROTATED" | jq -r '.organizationIdentifier')" == "VATES-123456789" ]] \
  || die "Certificate rotation did not update active identity: $ROTATED"
ACTIVE_CERT=$(api_json GET "$PROVIDER_URL/api/v1/keystore/identity/certificate" "$ROOT_TOK")
[[ "$(echo "$ACTIVE_CERT" | jq -r '.fingerprint')" == "$(echo "$ROTATED" | jq -r '.fingerprint')" ]] \
  || die "The agent does not serve the rotated certificate: $ACTIVE_CERT"
ok "Certificate rotated without a restart"

# The grant was revoked in scenario 5, so this onboarding is new and runs on the rotated identity.
EUNOMIA_TOKEN="$ROOT_TOK" \
AUTHORITY_URL="$AUTHORITY_URL" \
PROVIDER_URL="$PROVIDER_URL" \
CONSUMER_URL="$CONSUMER_URL" \
INTERNAL_AUTHORITY_URL="http://heimdall-authority:1500" \
INTERNAL_PROVIDER_URL="$INTERNAL_PROVIDER_URL" \
INTERNAL_CONSUMER_URL="http://consumer:1100" \
  bash "$ROOT_DIR/scripts/onboarding/auto-onboarding-dev.sh"
REAPPROVED=$(api_json GET "$CONSUMER_URL/api/v1/peer-connection/request/all" "$ROOT_TOK" \
  | jq -r --arg pid "$PROVIDER_DID" '[.items[] | select(.participant_id == $pid and .status == "Approved")] | length')
[[ "$REAPPROVED" -ge 1 ]] || die "No approved grant after onboarding with the rotated identity"
[[ -n "$(peer_token "$CATALOG_NEED")" ]] || die "No catalog token after onboarding with the rotated identity"
ok "Onboarding and tokens work with the rotated identity"

echo -e "\n\033[1;32mALL 6 FULL-SSI TRL 6 SCENARIOS PASSED!\033[0m"
