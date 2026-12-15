#!/bin/bash
# Fills a running agent with a large, varied data set to review the admin console under load.
# Every page gets many rows, long titles, mixed states and edge cases (empty fields, long DIDs).
#
# Usage: scripts/data/populate_stress.sh
# Env:   SCALE (default 1; 2 doubles every count), SEED_TAG (default "stress", prefix of every id),
#        EUNOMIA_TOKEN and the rest of lib/auth.sh.
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=../lib/auth.sh
source "$SCRIPT_DIR/../lib/auth.sh"

AGENT_URL="${AGENT_URL:-$EUNOMIA_PROVIDER_URL}"
API="$AGENT_URL/api/v1"
SCALE="${SCALE:-1}"
TAG="${SEED_TAG:-stress}"
CATALOG_CTX="https://w3id.org/eunomia/v1/catalog-context.jsonld"
CONNECTOR_CTX="https://w3id.org/eunomia/v1/connector-context.jsonld"

N_DATASETS=$((40 * SCALE))
N_TEMPLATES=$((10 * SCALE))
N_POLICIES=$((16 * SCALE))
N_MATES=$((20 * SCALE))
N_NEGOTIATIONS=$((36 * SCALE))
N_SCHEMAS=$((8 * SCALE))

# Calls run in subshells, so the tally goes to a file.
TALLY=$(mktemp)
trap 'rm -f "$TALLY"' EXIT

# Sends one call and prints the JSON answer; records failures instead of stopping.
call() {
    local method="$1" url="$2" body="${3:-}" resp
    local quiet=0
    case "$url" in *silent=true*) quiet=1 ;; esac
    if [ -n "$body" ]; then resp=$(eunomia_curl "$method" "$url" "$body"); else resp=$(eunomia_curl "$method" "$url"); fi
    if [ -z "$resp" ] && [ "$quiet" = 1 ]; then
        echo ok >>"$TALLY"
    elif [ -z "$resp" ] || echo "$resp" | jq -e 'type == "object" and has("error_code")' >/dev/null 2>&1; then
        echo fail >>"$TALLY"
        echo "  ! $method $url -> ${resp:0:160}" >&2
    else
        echo ok >>"$TALLY"
    fi
    echo "$resp"
}

# Bash 3.2 (macOS) friendly: no shuf, no mapfile.
pick() { [ $# -gt 0 ] || return 0; local arr=("$@"); echo "${arr[$((RANDOM % ${#arr[@]}))]}"; }
pick_n() { local n="$1"; shift; local i; for i in $(seq 1 "$n"); do pick "$@"; done | sort -u; }
progress() { printf '\r  %s %d/%d' "$1" "$2" "$3" >&2; }

# ---------- vocabulary ----------
DOMAINS=(mobility energy weather health agriculture logistics water air-quality retail tourism)
SUBJECTS=("Urban traffic counts" "Charging station sessions" "Hourly weather readings" "Hospital bed occupancy"
    "Soil moisture probes" "Fleet GPS traces" "Water network pressure" "PM2.5 and NO2 levels"
    "Point of sale aggregates" "Hotel occupancy forecasts" "Bike sharing trips" "Grid load forecasts"
    "Parking availability" "Emissions compliance events" "Crop yield estimates" "Port container movements")
PLACES=("Madrid" "Valencia" "Bilbao" "Lisbon" "Porto" "Rotterdam" "Hamburg" "Lyon" "Turin" "the Basque Country")
QUALIFIERS=("2024" "2025" "live stream" "daily batch" "historical archive" "anonymised" "aggregated by district" "per sensor")
KEYWORDS=(mobility traffic energy ev charging weather climate health iot sensors gps fleet esg emissions
    open-data realtime batch historical anonymised gaia-x dcat-ap smart-city logistics water agriculture)
FORMATS=("http+pull" "http+push" "kafka+push" "http+pull" "http+pull")
MEDIA=("application/json" "text/csv" "application/geo+json" "application/x-ndjson" "application/vnd.apache.parquet")
IANA="https://www.iana.org/assignments/media-types"
LICENSES=("https://creativecommons.org/licenses/by/4.0/" "https://creativecommons.org/publicdomain/zero/1.0/" "")
LONG_DESC="Continuous feed collected from roadside and on-board sensors, cleaned and aggregated every fifteen minutes. Includes quality flags per reading, station metadata and a rolling seven-day backfill for late measurements. Intended for research and operational planning; personal data is removed at the edge before publication."

# ---------- catalog: data service, datasets, distributions ----------
seed_catalog() {
    echo ">> Catalog" >&2
    CATALOG_ID=$(eunomia_curl GET "$API/catalog-agent/catalogs/main" | jq -r '.["@id"] // empty')
    [ -n "$CATALOG_ID" ] || { echo "No main catalog; is the agent provisioned?" >&2; exit 1; }

    SERVICE_IDS=()
    for name in "Mobility DSP endpoint" "Energy data service" "Sandbox service"; do
        local body id
        body=$(jq -n --arg ctx "$CATALOG_CTX" --arg c "$CATALOG_ID" --arg t "$name" \
            '{"@context": $ctx, "@type": "DataService", title: {en: $t}, endpointURL: "https://example.org/dsp", inCatalog: $c}')
        id=$(call POST "$API/catalog-agent/data-services" "$body" | jq -r '.["@id"] // empty')
        [ -n "$id" ] && SERVICE_IDS+=("$id")
    done

    DATASET_IDS=()
    DISTRIBUTION_IDS=()
    for i in $(seq 1 "$N_DATASETS"); do
        progress "datasets" "$i" "$N_DATASETS"
        local subject place qual title desc state kw body ds n
        subject=$(pick "${SUBJECTS[@]}"); place=$(pick "${PLACES[@]}"); qual=$(pick "${QUALIFIERS[@]}")
        title="$subject, $place, $qual"
        # Edge cases: a very long title, no description, many keywords.
        [ $((i % 13)) -eq 0 ] && title="$title (consolidated multi-year archive with per-station quality flags and backfill)"
        desc="$subject in $place. $(pick "Updated every 15 minutes." "Published daily at 02:00 UTC." "Event driven." "Monthly snapshot.")"
        [ $((i % 7)) -eq 0 ] && desc="$LONG_DESC"
        [ $((i % 11)) -eq 0 ] && desc=""
        state=$(pick published published published draft)
        n=$((2 + RANDOM % 4)); [ $((i % 9)) -eq 0 ] && n=12
        kw=$(pick_n "$n" "${KEYWORDS[@]}" | jq -R . | jq -s .)
        body=$(jq -n --arg ctx "$CATALOG_CTX" --arg c "$CATALOG_ID" --arg t "$title" --arg d "$desc" \
            --arg s "$state" --argjson kw "$kw" --arg lic "$(pick "${LICENSES[@]}")" --arg dom "$(pick "${DOMAINS[@]}")" \
            '{"@context": $ctx, "@type": "Dataset", title: {en: $t}, inCatalog: $c, publicationState: $s,
              keyword: {en: $kw}, theme: ["https://example.org/theme/" + $dom]}
             + (if $d == "" then {} else {description: {en: $d}} end)
             + (if $lic == "" then {} else {license: $lic} end)')
        ds=$(call POST "$API/catalog-agent/datasets" "$body" | jq -r '.["@id"] // empty')
        [ -n "$ds" ] || continue
        DATASET_IDS+=("$ds")

        for j in $(seq 1 $((1 + RANDOM % 3))); do
            local fmt media dist
            fmt=$(pick "${FORMATS[@]}"); media=$(pick "${MEDIA[@]}")
            body=$(jq -n --arg ctx "$CATALOG_CTX" --arg ds "$ds" --arg svc "$(pick "${SERVICE_IDS[@]}")" \
                --arg t "$subject, $media" --arg f "$fmt" --arg m "$IANA/$media" \
                '{"@context": $ctx, "@type": "Distribution", title: {en: $t}, ofDataset: $ds,
                  accessService: [$svc], format: $f, mediaType: $m}')
            dist=$(call POST "$API/catalog-agent/distributions" "$body" | jq -r '.["@id"] // empty')
            [ -n "$dist" ] && DISTRIBUTION_IDS+=("$dist|$fmt")
        done
    done
    echo >&2
}

# ---------- connector templates and instances ----------
seed_connectors() {
    echo ">> Connector templates" >&2
    local auths=('{"type":"NO_AUTH"}'
        '{"type":"BASIC_AUTH","username":"{{__USER__}}","password":{"type":"PLAIN","content":"{{__RUNTIME_SECRET_{/basic}__}}"}}'
        '{"type":"BEARER_TOKEN","token":{"type":"PLAIN","content":"{{__RUNTIME_SECRET_{/token}__}}"}}')
    TEMPLATE_NAMES=()
    for i in $(seq 1 "$N_TEMPLATES"); do
        local mode auth name body interaction params
        mode=$(pick PULL PULL PUSH); auth=$(pick "${auths[@]}")
        name="$TAG-$(pick "${DOMAINS[@]}")-$(echo "$mode" | tr 'A-Z' 'a-z')-$i"
        if [ "$mode" = PULL ]; then
            interaction='{"mode":"PULL","dataAccess":{"protocol":"HTTP","urlTemplate":"{{__BASE_URL__}}/v2/{{__RESOURCE__}}?limit={{__PAGE_SIZE__}}","method":["GET"],"headers":{"Accept":"application/json"}}}'
            params='[{"paramType":"STRING","name":"BASE_URL","title":"Back-end base URL","required":true},
                     {"paramType":"STRING","name":"RESOURCE","title":"Resource path","required":true},
                     {"paramType":"INT","name":"PAGE_SIZE","title":"Page size","required":false,"defaultValue":"500"}]'
        else
            interaction='{"mode":"PUSH","subscribe":{"protocol":"HTTP","urlTemplate":"{{__SUBSCRIBE_URL__}}","method":["POST"],"headers":{"Content-Type":"application/json"},"bodyTemplate":"{\"callbackUrl\": \"{{__SYS_OWN_URL__}}{{__RUNTIME_INGRESS__}}\"}"}}'
            params='[{"paramType":"STRING","name":"SUBSCRIBE_URL","title":"Subscribe URL","required":true}]'
        fi
        if eunomia_curl GET "$API/connector/templates/$name" | jq -e 'type == "array" and length > 0' >/dev/null 2>&1; then
            TEMPLATE_NAMES+=("$name|$mode")
            continue
        fi
        echo "$auth" | grep -q '__USER__' && params=$(echo "$params" | jq '. + [{"paramType":"STRING","name":"USER","title":"Back-end user","required":true}]')
        body=$(jq -n --arg ctx "$CONNECTOR_CTX" --arg n "$name" --argjson a "$auth" --argjson it "$interaction" --argjson p "$params" \
            --arg d "$(pick "HTTP connector for a REST back-end with pagination." "Webhook connector for event streams." "Connector for the regional open data portal.")" \
            '{"@context": $ctx, "@type": "ConnectorTemplate", name: $n, version: "1.0.0", author: "Stress seed",
              description: $d, authentication: $a, interaction: $it, parameters: $p}')
        call POST "$API/connector/templates" "$body" | jq -r '.name // empty' | grep -q . && TEMPLATE_NAMES+=("$name|$mode")
        # A second version for a third of them, so version pickers have something to show.
        if [ $((i % 3)) -eq 0 ]; then
            call POST "$API/connector/templates" "$(echo "$body" | jq '.version = "1.1.0"')" >/dev/null
        fi
    done

    echo ">> Connector instances" >&2
    local k=0
    for entry in "${DISTRIBUTION_IDS[@]}"; do
        k=$((k + 1)); [ $((k % 2)) -eq 0 ] || continue
        local dist="${entry%%|*}" fmt="${entry##*|}" want tpl
        want=$([ "${fmt#*+}" = push ] && echo PUSH || echo PULL)
        tpl=$(pick $(printf '%s\n' "${TEMPLATE_NAMES[@]}" | grep "|$want$"))
        [ -n "$tpl" ] || continue
        local tname="${tpl%%|*}" values
        if [ "$want" = PULL ]; then
            values='{"BASE_URL":"https://api.example.org","RESOURCE":"readings","PAGE_SIZE":250,"USER":"svc-reader"}'
        else
            values='{"SUBSCRIBE_URL":"https://api.example.org/subscriptions","USER":"svc-push"}'
        fi
        call POST "$API/connector/instances" "$(jq -n --arg ctx "$CONNECTOR_CTX" --arg t "$tname" --arg d "$dist" --argjson v "$values" \
            '{"@context": $ctx, "@type": "ConnectorInstance", templateName: $t, templateVersion: "1.0.0",
              distributionId: $d, dryRun: false, metadata: {description: "Stress seed"}, parameters: $v}')" >/dev/null
    done
}

# ---------- policy templates and offers ----------
seed_policies() {
    echo ">> Policy templates" >&2
    local purposes=(research education commercial "public-interest" "service-improvement")
    # One template in three uses terms the agent cannot evaluate yet: it fills the library, never an offer.
    POLICY_REFS=()
    for i in $(seq 1 "$N_POLICIES"); do
        local purpose dur id body
        purpose=$(pick "${purposes[@]}"); dur=$(pick P7D P30D P90D P180D)
        id="$TAG-$purpose-$i"
        body=$(jq -n --arg id "$id" --arg p "$purpose" --arg d "$dur" --argjson n $((5 + RANDOM % 50)) --argjson i "$i" '
            {id: $id, version: "1.0", kind: "policy", visibility: "Private", author: "Stress seed",
             controlPoints: ["negotiation", "transfer", "validity"],
             title: ("Use for " + $p + ", " + $d), description: ("Use for " + $p + " under the terms below."),
             content: (if $i % 3 == 0 then
                 {permission: [{action: "use", constraint: [
                     {"@ref": "purpose@1.0", with: {"$purpose": $p}}, {"@ref": "expires-after@1.0", with: {"$duration": $d}}]}],
                  prohibition: [{"@ref": "no-redistribution@1.0"}],
                  obligation: [{"@ref": "delete-after@1.0", with: {"$duration": "P90D"}}]}
               else
                 {permission: [{action: "use", constraint: (
                     [{leftOperand: "eunomia:sinceAgreement", operator: "lteq", rightOperand: $d}]
                     + (if $i % 2 == 0 then [{"@ref": "max-transfers@1.0", with: {"$count": $n}}] else [] end))}]}
               end)}')
        call POST "$API/catalog-agent/policy-templates?silent=true" "$body" >/dev/null
        [ $((i % 3)) -eq 0 ] || POLICY_REFS+=("$id@1.0")
    done

    echo ">> Offers on datasets" >&2
    local k=0
    for ds in "${DATASET_IDS[@]}"; do
        k=$((k + 1)); [ $((k % 5)) -eq 0 ] && continue   # some datasets stay without a policy
        local ref="$(pick "${POLICY_REFS[@]}")"
        call POST "$API/catalog-agent/policy-templates/instantiate-odrl-offer" \
            "$(jq -n --arg id "${ref%@*}" --arg v "${ref#*@}" --arg e "$ds" \
                '{id: $id, version: $v, parameters: {}, entityId: $e, entityType: "Dataset"}')" >/dev/null
    done
}

# ---------- schemas ----------
seed_schemas() {
    echo ">> Schemas" >&2
    local samples inferred
    for i in $(seq 1 "$N_SCHEMAS"); do
        samples=$(jq -n --arg s "$(pick "${SUBJECTS[@]}")" '[{station: "MAD-0042", value: 12.4, unit: "ug/m3", at: "2025-11-02T10:15:00Z", ok: true, tags: ["a"], note: $s}]')
        inferred=$(call POST "$API/catalog-agent/schemas/infer" "$(jq -n --argjson s "$samples" '{samples: $s}')")
        echo "$inferred" | jq -e '.properties' >/dev/null 2>&1 || continue
        call POST "$API/catalog-agent/schemas" "$(jq -n --argjson s "$inferred" --arg t "$(pick "${SUBJECTS[@]}") record $i" \
            '{title: $t, description: "One record as published by the source.", visibility: (if ($t|length) % 2 == 0 then "Public" else "Private" end), schema: $s}')" >/dev/null
    done
}

# ---------- participants ----------
seed_mates() {
    echo ">> Participants" >&2
    local orgs=(acme-mobility urbanflow gridwise agrodata portlogix helix-health aquanet metroview ecostars openmeteo)
    PEER_DIDS=()
    for i in $(seq 1 "$N_MATES"); do
        local org="$(pick "${orgs[@]}")-$i" type did
        type=$(pick Agent Agent Agent Authority)
        did="did:web:$org.dataspace.example.org"
        # Edge case: a very long DID.
        [ $((i % 6)) -eq 0 ] && did="did:web:$org.participants.eu-central.dataspace-federation.example.org:tenants:main"
        [ "$type" = Agent ] && PEER_DIDS+=("$did")
        call POST "$API/mates" "$(jq -n --arg d "$did" --arg n "$org" --arg t "$type" \
            '{participant_id: $d, visibility: "Private", participant_nick: $n, participant_type: $t,
              base_url: ("https://" + $n + ".example.org"), token: null, extra_fields: {}}')" >/dev/null
    done
}

# ---------- negotiations, agreements and transfers ----------
neg_message() {
    call POST "$API/negotiation-agent/negotiation-messages" "$(jq -n --arg p "$1" --arg t "$2" --arg f "$3" --arg to "$4" \
        '{negotiationAgentProcessId: $p, direction: (if $t == "CONTRACT_REQUEST" then "INCOMING" else "OUTGOING" end),
          protocol: "dataspace-protocol-http", messageType: $t, stateTransitionFrom: $f, stateTransitionTo: $to, payload: {}}')" | jq -r '.id // empty'
}

seed_contracts() {
    echo ">> Negotiations, agreements and transfers" >&2
    local paths=("REQUESTED" "REQUESTED OFFERED" "REQUESTED OFFERED ACCEPTED" "REQUESTED OFFERED ACCEPTED AGREED"
        "REQUESTED OFFERED ACCEPTED AGREED VERIFIED FINALIZED" "REQUESTED OFFERED ACCEPTED AGREED VERIFIED FINALIZED"
        "REQUESTED OFFERED ACCEPTED AGREED VERIFIED FINALIZED" "REQUESTED OFFERED TERMINATED")
    for i in $(seq 1 "$N_NEGOTIATIONS"); do
        progress "negotiations" "$i" "$N_NEGOTIATIONS"
        local consumer target path pid prev="INITIAL" mid agreement
        # Counterparts are the participants just registered, so the console can name them.
        consumer=$(pick "${PEER_DIDS[@]}")
        [ -n "$consumer" ] || consumer="did:web:$(pick acme-mobility urbanflow gridwise).dataspace.example.org"
        target=$(pick "${DATASET_IDS[@]}")
        path=$(pick "${paths[@]}")
        pid=$(call POST "$API/negotiation-agent/negotiation-processes" "$(jq -n --arg peer "$consumer" --arg r "$(pick PROVIDER PROVIDER CONSUMER)" --arg n "$i" \
            '{state: "REQUESTED", associatedAgentPeer: $peer, protocol: "DSP", role: $r,
              identifiers: {localId: ("urn:uuid:'"$TAG"'-neg-" + $n + "-" + (now|tostring)), remoteId: ("urn:uuid:remote-" + $n + "-" + (now|tostring))}}')" | jq -r '.id // empty')
        [ -n "$pid" ] || continue
        for st in $path; do
            local type="CONTRACT_NEGOTIATION_EVENT"
            case "$st" in REQUESTED) type=CONTRACT_REQUEST ;; OFFERED) type=CONTRACT_OFFER ;; AGREED) type=CONTRACT_AGREEMENT ;;
                VERIFIED) type=CONTRACT_AGREEMENT_VERIFICATION ;; TERMINATED) type=CONTRACT_NEGOTIATION_TERMINATION ;; esac
            [ "$st" != REQUESTED ] && call PUT "$API/negotiation-agent/negotiation-processes/$pid" "$(jq -n --arg s "$st" '{state: $s}')" >/dev/null
            mid=$(neg_message "$pid" "$type" "$prev" "$st")
            if [ "$st" = AGREED ]; then
                agreement=$(call POST "$API/negotiation-agent/agreements" "$(jq -n --arg p "$pid" --arg m "$mid" --arg c "$consumer" --arg t "$target" \
                    '{negotiationAgentProcessId: $p, negotiationAgentMessageId: $m, consumerParticipantId: $c,
                      providerParticipantId: "did:web:provider.dataspace.example.org", target: $t,
                      agreementContent: {uid: ("urn:agreement:" + (now|tostring)), target: $t,
                        permission: [{action: "use", target: $t, constraint: [{leftOperand: "count", operator: "lt", rightOperand: 1000}]}]}}')" | jq -r '.id // empty')
            fi
            prev="$st"
        done
        # Finalized negotiations get one to three transfers in mixed states.
        if [ "$prev" = FINALIZED ] && [ -n "$agreement" ]; then
            for _ in $(seq 1 $((1 + RANDOM % 3))); do seed_transfer "$consumer" "$agreement"; done
        fi
        agreement=""
    done
    echo >&2
}

seed_transfer() {
    local consumer="$1" agreement="$2" tid prev="INITIAL" path
    path=$(pick "REQUESTED" "REQUESTED STARTED" "REQUESTED STARTED COMPLETED" "REQUESTED STARTED COMPLETED" \
        "REQUESTED STARTED SUSPENDED" "REQUESTED STARTED TERMINATED")
    tid=$(call POST "$API/transfer-agent/transfer-processes" "$(jq -n --arg peer "$consumer" --arg a "$agreement" \
        '{role: "provider", protocol: "dsp2025_1", initialState: "REQUESTED", initialStateMetadata: {},
          agreementId: $a, peerParticipantId: $peer,
          identifiers: {localId: ("urn:uuid:tp-" + (now|tostring)), remoteId: ("urn:uuid:tp-remote-" + (now|tostring))}}')" | jq -r '.id // empty')
    [ -n "$tid" ] || return
    for st in $path; do
        local type="TRANSFER_START"
        case "$st" in REQUESTED) type=TRANSFER_REQUEST ;; COMPLETED) type=TRANSFER_COMPLETION ;;
            SUSPENDED) type=TRANSFER_SUSPENSION ;; TERMINATED) type=TRANSFER_TERMINATION ;; esac
        [ "$st" != REQUESTED ] && call PUT "$API/transfer-agent/transfer-processes/$tid" "$(jq -n --arg s "$st" '{state: $s}')" >/dev/null
        call POST "$API/transfer-agent/transfer-messages" "$(jq -n --arg p "$tid" --arg t "$type" --arg f "$prev" --arg to "$st" \
            '{transferProcessId: $p, direction: (if $t == "TRANSFER_REQUEST" then "inbound" else "outbound" end),
              protocol: "dsp2025_1", messageType: $t, stateTransitionFrom: $f, stateTransitionTo: $to,
              envelope: {payload: {"@type": $t, dataAddress: {endpoint: "https://api.example.org/stream"}}}}')" >/dev/null
        prev="$st"
    done
}

main() {
    command -v jq >/dev/null || { echo "jq is required" >&2; exit 1; }
    echo "=== STRESS SEED on $AGENT_URL (scale $SCALE, tag $TAG) ===" >&2
    seed_catalog
    seed_connectors
    seed_policies
    seed_schemas
    seed_mates
    seed_contracts
    echo "=== DONE: $(grep -c ok "$TALLY") calls answered, $(grep -c fail "$TALLY") failed ===" >&2
}

main "$@"
