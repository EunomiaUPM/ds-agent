#!/usr/bin/env bash
# =============================================================================
# populate_tck.sh — Seeds the provider catalog and agreements for DSP TCK
# Datasets of the previous run are reused; TCK_PRUNE=1 deletes the other tck-* ones.
# Compatible with Bash 3.2+ (macOS) and Bash 5.x (Linux CI).
# =============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"

PROVIDER_URL="${PROVIDER_URL:-http://127.0.0.1:1200}"
CONSUMER_URL="${CONSUMER_URL:-http://127.0.0.1:1100}"
OUTPUT_MAPPING="${OUTPUT_MAPPING:-$ROOT_DIR/tck/tck_mapping.json}"
TCK_ACCESS_URL="${TCK_ACCESS_URL:-http://127.0.0.1:18080/health}"

# JSON-LD contexts of the bodies this script sends.
CATALOG_CTX="https://w3id.org/eunomia/v1/catalog-context.jsonld"
CONNECTOR_CTX="https://w3id.org/eunomia/v1/connector-context.jsonld"
ODRL_CTX="http://www.w3.org/ns/odrl.jsonld"

# ── helpers ───────────────────────────────────────────────────────────────────
log()  { printf '\033[36m▶ %s\033[0m\n' "$*" >&2; }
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

# Like curl_j, writing the response headers to the file $4 (lists page through X-Next-Cursor).
curl_jh() {
  local method=$1 url=$2 body=${3:-} headers=$4
  eunomia_auth "$url"
  curl -sf -D "$headers" -X "$method" ${AUTH_ARGS[@]+"${AUTH_ARGS[@]}"} -H "Content-Type: application/json" ${body:+-d "$body"} "$url"
}

tsv_to_json() {
  printf '%s' "$1" \
    | jq -Rs 'split("\n")|map(select(length>0))|map(split("\t"))|map({(.[0]): .[1]})|add // {}'
}

# ── Globals (portable TSV accumulators; no zsh/Bash-4 associative arrays) ────
CATALOG_ID=""
DS_SVC_ID=""
TPL_NAME=""
TPL_VER=""
CONSUMER_DID=""
PROVIDER_DID=""
CN0101_DS=""
# The id the TCK always uses for itself; in TCK mode the agents also take it as its token.
TCK_PARTICIPANT="TCK_PARTICIPANT"
DS_TSV=""
OFFER_TSV=""
AGR_PROV_TSV=""
AGR_CONS_TSV=""
DS_KEEP=" "

# ── Catalog seeding ──────────────────────────────────────────────────────────
seed_catalog() {
  log "Seeding provider catalog for TCK (upstream data URL: $TCK_ACCESS_URL)"

  CATALOG_ID=$(curl_j POST "$PROVIDER_URL/api/v1/catalog-agent/catalogs/main" \
    "$(jq -n --arg ctx "$CATALOG_CTX" '{"@context":$ctx,"@type":"Catalog"}')" | jq -r '.["@id"]')
  [[ -z "$CATALOG_ID" || "$CATALOG_ID" == "null" ]] && die "Could not get main catalog ID"
  ok "Catalog: $CATALOG_ID"

  DS_SVC_ID=$(curl_j GET "$PROVIDER_URL/api/v1/catalog-agent/data-services/main" | jq -r '.["@id"]')
  [[ -z "$DS_SVC_ID" || "$DS_SVC_ID" == "null" ]] && die "Could not get main data-service ID"
  ok "DataService: $DS_SVC_ID"

  local tpl_resp
  tpl_resp=$(curl_j POST "$PROVIDER_URL/api/v1/connector/templates" \
    "$(jq -n --arg ctx "$CONNECTOR_CTX" '{"@context":$ctx,"@type":"ConnectorTemplate","authentication":{"type":"NO_AUTH"},"interaction":{"mode":"PULL","dataAccess":{"protocol":"HTTP","urlTemplate":"{{__ACCESS_URL__}}","method":"{{__ACCESS_METHODS__}}","headers":"{{__ACCESS_HEADERS__}}"}},"parameters":[{"paramType":"STRING","name":"ACCESS_URL","title":"URL","required":true},{"paramType":"VEC<STRING>","name":"ACCESS_METHODS","title":"Methods","required":true},{"paramType":"MAP<STRING,STRING>","name":"ACCESS_HEADERS","title":"Headers","required":true}]}')")
  TPL_NAME=$(echo "$tpl_resp" | jq -r '.name')
  TPL_VER=$(echo  "$tpl_resp" | jq -r '.version')
  [[ -z "$TPL_NAME" || "$TPL_NAME" == "null" ]] && die "Could not create connector template"
  ok "Template: $TPL_NAME v$TPL_VER"

  CONSUMER_DID=$(curl_j GET "$PROVIDER_URL/api/v1/mates/all" \
    | jq -r '[.items[]? | select(.participant_type == "Agent")] | first | .participant_id // empty' || true)
  if [[ -z "$CONSUMER_DID" ]]; then
    CONSUMER_DID=$(curl -sf "$CONSUMER_URL/.well-known/did.json" | jq -r '.id // empty' || true)
  fi
  if [[ -z "$CONSUMER_DID" ]]; then
    CONSUMER_DID=$(curl_j GET "$CONSUMER_URL/api/v1/mates/myself" | jq -r '.participant_id // empty' || true)
  fi
  [[ -z "$CONSUMER_DID" ]] && die "Could not resolve consumer DID from provider mates or consumer agent"

  PROVIDER_DID=$(curl -sf "$PROVIDER_URL/.well-known/did.json" | jq -r '.id // empty' || true)
  if [[ -z "$PROVIDER_DID" ]]; then
    PROVIDER_DID=$(curl_j GET "$PROVIDER_URL/api/v1/mates/myself" | jq -r '.participant_id // empty' || true)
  fi
  [[ -z "$PROVIDER_DID" ]] && die "Could not resolve provider DID"
  ok "Provider: ${PROVIDER_DID:0:25}..."
  ok "Consumer: ${CONSUMER_DID:0:25}..."

  local all_keys=(
    CAT0101 CAT0102 CAT0103
    CN0101 CN0102 CN0103 CN0104
    CN0201 CN0202 CN0203 CN0204 CN0205 CN0206 CN0207
    CN0301 CN0302 CN0303 CN0304
    CNC0101 CNC0102 CNC0103 CNC0104
    CNC0201 CNC0202 CNC0203 CNC0204 CNC0205 CNC0206
    CNC0301 CNC0302 CNC0303 CNC0304 CNC0305 CNC0306
  )

  log "Seeding ${#all_keys[@]} datasets (reusing those of the last run still in the catalog)..."
  local key pair ds_val offer_val
  for key in "${all_keys[@]}"; do
    pair=$(reuse_dataset "$key")
    if [[ -n "$pair" ]]; then
      ok "$key - reused ds=${pair:0:30}..."
    else
      pair=$(make_dataset "tck-$key")
      ok "$key - created ds=${pair:0:30}..."
    fi
    ds_val="${pair%% *}"
    offer_val="${pair##* }"
    DS_TSV="${DS_TSV}${key}"$'\t'"${ds_val}"$'\n'
    OFFER_TSV="${OFFER_TSV}${key}"$'\t'"${offer_val}"$'\n'
    DS_KEEP="${DS_KEEP}${ds_val} "
    if [[ "$key" == "CN0101" ]]; then
      CN0101_DS="$ds_val"
    fi
  done
}

# The dataset and offer the previous mapping holds for `key`, if both still exist.
reuse_dataset() {
  local key=$1 ds offer
  [[ -f "$OUTPUT_MAPPING" ]] || return 0
  ds=$(jq -r --arg k "$key" '.datasets[$k] // empty' "$OUTPUT_MAPPING" 2>/dev/null || true)
  offer=$(jq -r --arg k "$key" '.offers[$k] // empty' "$OUTPUT_MAPPING" 2>/dev/null || true)
  [[ -n "$ds" && -n "$offer" ]] || return 0
  curl_j GET "$PROVIDER_URL/api/v1/catalog-agent/datasets/$ds" >/dev/null 2>&1 || return 0
  curl_j GET "$PROVIDER_URL/api/v1/catalog-agent/odrl-policies/$offer" >/dev/null 2>&1 || return 0
  echo "$ds $offer"
}

# With TCK_PRUNE=1, deletes the tck-* datasets the new mapping does not use.
prune_datasets() {
  [[ "${TCK_PRUNE:-0}" == "1" ]] || return 0
  log "Pruning TCK datasets left by earlier runs"
  local cursor="" page id headers line
  local ids=()
  headers=$(mktemp)
  while :; do
    page=$(curl_jh GET "$PROVIDER_URL/api/v1/catalog-agent/datasets?title=tck-&limit=100${cursor:+&cursor=$cursor}" "" "$headers") || break
    while IFS= read -r line; do
      [[ -n "$line" ]] && ids+=("$line")
    done < <(echo "$page" | jq -r '.["@graph"][]? | .["@id"]')
    cursor=$(grep -i '^x-next-cursor:' "$headers" | cut -d' ' -f2 | tr -d '\r' || true)
    [[ -n "$cursor" ]] || break
  done
  rm -f "$headers"
  for id in ${ids[@]+"${ids[@]}"}; do
    [[ "$DS_KEEP" == *" $id "* ]] && continue
    if curl_j DELETE "$PROVIDER_URL/api/v1/catalog-agent/datasets/$id" >/dev/null 2>&1; then
      ok "pruned $id"
    else
      warn "could not delete $id"
    fi
  done
}

make_dataset() {
  local title=$1
  local d_id dist_id offer_id

  d_id=$(curl_j POST "$PROVIDER_URL/api/v1/catalog-agent/datasets" \
    "$(jq -n --arg t "$title" --arg c "$CATALOG_ID" --arg ctx "$CATALOG_CTX" '{"@context":$ctx,"@type":"Dataset","title":{"en":$t},"inCatalog":$c}')" \
    | jq -r '.["@id"]')

  dist_id=$(curl_j POST "$PROVIDER_URL/api/v1/catalog-agent/distributions" \
    "$(jq -n --arg d "$d_id" --arg s "$DS_SVC_ID" --arg ctx "$CATALOG_CTX" \
      '{"@context":$ctx,"@type":"Distribution","title":{"en":"dist"},"accessService":[$s],"ofDataset":$d,"format":"HttpData-PULL"}')" \
    | jq -r '.["@id"]')

  curl_j POST "$PROVIDER_URL/api/v1/connector/instances" \
    "$(jq -n --arg tn "$TPL_NAME" --arg tv "$TPL_VER" --arg di "$dist_id" --arg ctx "$CONNECTOR_CTX" --arg url "$TCK_ACCESS_URL" \
      '{"@context":$ctx,"@type":"ConnectorInstance","templateName":$tn,"templateVersion":$tv,"distributionId":$di,"metadata":{"description":"tck","ownerId":"tck"},"dryRun":false,"parameters":{"ACCESS_URL":$url,"ACCESS_METHODS":["GET"],"ACCESS_HEADERS":{"Content-Type":"application/json"}}}')" \
    >/dev/null

  offer_id=$(curl_j POST "$PROVIDER_URL/api/v1/catalog-agent/odrl-policies" \
    "$(jq -n --arg eid "$d_id" --arg ctx "$ODRL_CTX" \
      '{"odrlOffer":{"@context":$ctx,"@type":"Offer","permission":[{"action":"use"}]},"entityId":$eid,"entityType":"Dataset"}')" \
    | jq -r '.id')

  echo "$d_id $offer_id"
}

# ── Agreement seeding ────────────────────────────────────────────────────────
seed_agreements() {
  log "Seeding agreements for TCK, with the TCK (TCK_PARTICIPANT) as the other party"

  local anchor_ds="$CN0101_DS"
  [[ -n "$anchor_ds" ]] || die "Missing CN0101 anchor dataset ID"

  local key agr_id
  log "Creating 16 provider-role agreements (TP*) in the provider..."
  for key in TP0101 TP0102 TP0103 TP0104 TP0105 \
             TP0201 TP0202 TP0203 TP0204 TP0205 \
             TP0301 TP0302 TP0303 TP0304 TP0305 TP0306; do
    agr_id=$(make_agreement "$PROVIDER_URL" PROVIDER "$anchor_ds" "$PROVIDER_DID" "$TCK_PARTICIPANT")
    AGR_PROV_TSV="${AGR_PROV_TSV}${key}"$'\t'"${agr_id}"$'\n'
    ok "$key - ${agr_id:0:40}..."
  done

  log "Creating 16 consumer-role agreements (TPC*) in the consumer..."
  for key in TPC0101 TPC0102 TPC0103 TPC0104 TPC0105 \
             TPC0201 TPC0202 TPC0203 TPC0204 TPC0205 \
             TPC0301 TPC0302 TPC0303 TPC0304 TPC0305 TPC0306; do
    agr_id=$(make_agreement "$CONSUMER_URL" CONSUMER "$anchor_ds" "$TCK_PARTICIPANT" "$CONSUMER_DID")
    AGR_CONS_TSV="${AGR_CONS_TSV}${key}"$'\t'"${agr_id}"$'\n'
    ok "$key - ${agr_id:0:40}..."
  done
}

# An agreement stored in the agent at `url` (our side plays `role`) under an AGREED process
# with the TCK, as if negotiated with it.
make_agreement() {
  local url=$1 role=$2 ds_id=$3 provider=$4 consumer=$5
  local lid="urn:uuid:$(new_uuid)"
  local rid="urn:uuid:$(new_uuid)"
  local direction=OUTGOING
  [[ "$role" == "CONSUMER" ]] && direction=INCOMING

  local proc_id
  proc_id=$(curl_j POST "$url/api/v1/negotiation-agent/negotiation-processes" \
    "$(jq -n --arg peer "$TCK_PARTICIPANT" --arg role "$role" --arg lid "$lid" --arg rid "$rid" '{
      "state": "AGREED",
      "associatedAgentPeer": $peer,
      "protocol": "dataspace-protocol-http",
      "role": $role,
      "identifiers": {"localId": $lid, "remoteId": $rid}
    }')" | jq -r '.id')

  local msg_id
  msg_id=$(curl_j POST "$url/api/v1/negotiation-agent/negotiation-messages" \
    "$(jq -n --arg pid "$proc_id" --arg dir "$direction" '{
      "negotiationAgentProcessId": $pid,
      "direction": $dir,
      "protocol": "dataspace-protocol-http",
      "messageType": "CONTRACT_AGREEMENT",
      "stateTransitionFrom": "ACCEPTED",
      "stateTransitionTo": "AGREED",
      "payload": {}
    }')" | jq -r '.id')

  local agr_uid="urn:agreement:tck-$(new_uuid)" agr_id
  agr_id=$(curl_j POST "$url/api/v1/negotiation-agent/agreements" \
    "$(jq -n --arg pid "$proc_id" --arg mid "$msg_id" \
          --arg cons "$consumer" --arg prov "$provider" \
          --arg tgt "$ds_id" --arg uid "$agr_uid" '{
      "negotiationAgentProcessId": $pid,
      "negotiationAgentMessageId": $mid,
      "consumerParticipantId": $cons,
      "providerParticipantId": $prov,
      "target": $tgt,
      "agreementContent": {
        "uid": $uid, "target": $tgt,
        "permission": [{"action": "use", "target": $tgt}]
      }
    }')" | jq -r '.id')
  # Transfers only accept ACTIVE agreements, the state a finished negotiation leaves.
  curl_j PUT "$url/api/v1/negotiation-agent/agreements/$agr_id" '{"state": "ACTIVE"}' >/dev/null
  echo "$agr_id"
}

# ── Write mapping ─────────────────────────────────────────────────────────────
main() {
  seed_catalog
  prune_datasets
  seed_agreements

  log "Writing mapping to $OUTPUT_MAPPING"
  mkdir -p "$(dirname "$OUTPUT_MAPPING")"

  local ds_json offer_json agr_prov_json agr_cons_json
  ds_json=$(tsv_to_json "$DS_TSV")
  offer_json=$(tsv_to_json "$OFFER_TSV")
  agr_prov_json=$(tsv_to_json "$AGR_PROV_TSV")
  agr_cons_json=$(tsv_to_json "$AGR_CONS_TSV")

  jq -n \
    --argjson ds    "$ds_json" \
    --argjson offer "$offer_json" \
    --argjson agr_p "$agr_prov_json" \
    --argjson agr_c "$agr_cons_json" \
    '{datasets: $ds, offers: $offer, provider_agreements: $agr_p, consumer_agreements: $agr_c}' \
    > "$OUTPUT_MAPPING"

  ok "TCK seeding complete - $OUTPUT_MAPPING"
}

main
