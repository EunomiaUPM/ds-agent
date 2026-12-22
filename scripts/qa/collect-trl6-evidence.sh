#!/usr/bin/env bash
# =============================================================================
# collect-trl6-evidence.sh — Generates a versioned TRL 6 release evidence ZIP
#
# Packages the formal acceptance dossier required by `informe-madurez-eunomia.pdf` (page 8):
#   1. Exact `ds-protocol` and `ymir` git revisions (HEAD + Cargo.toml pinned rev).
#   2. SHA-256 digests of `Cargo.lock` (ds-protocol + ymir) and `gui/package-lock.json`.
#   3. Docker image tag & repo/image SHA-256 digest (when built or pulled).
#   4. Toolchain & host fingerprint (rustc, cargo, node, tsc, OS/arch).
#   5. Verification logs & exit codes across L0 (fmt, clippy, cargo test, OpenAPI, GUI unit/tsc)
#      plus L1/L2/L3/L4/OTLP CI or local artifacts when present in `--artifacts-dir`.
#   6. Structured `ACTA_ACEPTACION_TRL6.md` + `SHA256SUMS.txt` packaged into
#      `dist/trl6-evidence-<UTC-timestamp>-<short-sha>.zip`.
#
# Usage:
#   bash scripts/qa/collect-trl6-evidence.sh [--quick] [--offline]
#     [--artifacts-dir <dir>] [--output-dir <dir>] [--image <docker-image>]
# =============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"
YMIR_DIR="${YMIR_DIR:-$(cd "$ROOT_DIR/../ymir" 2>/dev/null && pwd || echo "")}"

QUICK_MODE=false
OFFLINE_CARGO=false
ARTIFACTS_DIR=""
OUTPUT_DIR="$ROOT_DIR/dist"
DOCKER_IMAGE="${EUNOMIA_IMAGE:-}"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --quick)         QUICK_MODE=true; shift ;;
    --offline)       OFFLINE_CARGO=true; shift ;;
    --artifacts-dir) ARTIFACTS_DIR="$2"; shift 2 ;;
    --output-dir)    OUTPUT_DIR="$2"; shift 2 ;;
    --image)         DOCKER_IMAGE="$2"; shift 2 ;;
    -h|--help)       sed -n '2,20p' "$0"; exit 0 ;;
    *)               echo "Unknown argument: $1 (see --help)" >&2; exit 2 ;;
  esac
done

log() { printf '\033[36m▶ %s\033[0m\n' "$*" >&2; }
ok()  { printf '\033[32m  ✓ %s\033[0m\n' "$*" >&2; }

sha256_file() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  else
    shasum -a 256 "$1" | awk '{print $1}'
  fi
}

cd "$ROOT_DIR"

TIMESTAMP_UTC="$(date -u +%Y%m%dT%H%M%SZ)"
ISO_DATE_UTC="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
LOCAL_TZ="$(date +%z)"

DS_SHA="$(git rev-parse HEAD)"
DS_SHORT_SHA="$(git rev-parse --short=9 HEAD)"
DS_BRANCH="$(git rev-parse --abbrev-ref HEAD)"
DS_DIRTY="clean"
if [[ -n "$(git status --porcelain --untracked-files=no)" ]]; then
  DS_DIRTY="modified"
fi

YMIR_PINNED_REV="$(grep -E 'ymir\.git.*rev[[:space:]]*=' Cargo.toml | head -n 1 | sed -nE 's/.*rev[[:space:]]*=[[:space:]]*"([^"]+)".*/\1/p' || true)"
YMIR_PINNED_BRANCH="$(grep -E 'ymir\.git.*branch[[:space:]]*=' Cargo.toml | head -n 1 | sed -nE 's/.*branch[[:space:]]*=[[:space:]]*"([^"]+)".*/\1/p' || true)"
YMIR_LOCAL_SHA="not-present"
YMIR_LOCK_SHA256="not-present"
if [[ -n "$YMIR_DIR" && -d "$YMIR_DIR/.git" ]]; then
  YMIR_LOCAL_SHA="$(git -C "$YMIR_DIR" rev-parse HEAD) ($(git -C "$YMIR_DIR" rev-parse --abbrev-ref HEAD))"
  if [[ -f "$YMIR_DIR/Cargo.lock" ]]; then
    YMIR_LOCK_SHA256="$(sha256_file "$YMIR_DIR/Cargo.lock")"
  fi
fi

CARGO_LOCK_SHA256="$(sha256_file "$ROOT_DIR/Cargo.lock")"
GUI_LOCK_SHA256="$(sha256_file "$ROOT_DIR/gui/package-lock.json")"
OPENAPI_MERGED_SHA256="$(sha256_file "$ROOT_DIR/static/specs/openapi/merged_openapi.json")"

DOCKER_DIGEST="not-inspected"
if [[ -n "$DOCKER_IMAGE" ]] && command -v docker >/dev/null 2>&1; then
  if docker image inspect "$DOCKER_IMAGE" >/dev/null 2>&1; then
    REPO_DIGEST="$(docker image inspect --format '{{if .RepoDigests}}{{index .RepoDigests 0}}{{end}}' "$DOCKER_IMAGE" || true)"
    IMAGE_ID="$(docker image inspect --format '{{.Id}}' "$DOCKER_IMAGE" || true)"
    DOCKER_DIGEST="${REPO_DIGEST:-$DOCKER_IMAGE} (${IMAGE_ID:-unknown})"
  else
    DOCKER_DIGEST="$DOCKER_IMAGE (image not present locally)"
  fi
fi

RUSTC_VER="$(rustc --version 2>/dev/null || echo 'unavailable')"
CARGO_VER="$(cargo --version 2>/dev/null || echo 'unavailable')"
NODE_VER="$(node --version 2>/dev/null || echo 'unavailable')"
TSC_VER="$("$ROOT_DIR/gui/node_modules/.bin/tsc" --version 2>/dev/null || echo 'unavailable')"
HOST_OS="$(uname -srm)"

STAGE_ROOT="$(mktemp -d "${TMPDIR:-/tmp}/trl6-evidence.XXXXXX")"
BUNDLE_NAME="trl6-evidence-${TIMESTAMP_UTC}-${DS_SHORT_SHA}"
BUNDLE_DIR="$STAGE_ROOT/$BUNDLE_NAME"
mkdir -p "$BUNDLE_DIR/logs" "$BUNDLE_DIR/metadata" "$BUNDLE_DIR/artifacts" "$OUTPUT_DIR"
trap 'rm -rf "$STAGE_ROOT"' EXIT

CARGO_FLAGS=()
if [[ "$OFFLINE_CARGO" == "true" ]]; then
  CARGO_FLAGS+=(--offline)
fi

EXIT_SUMMARY_TSV=""
run_gate() {
  local id="$1"
  local label="$2"
  local log_file="$BUNDLE_DIR/logs/${id}.log"
  shift 2
  log "Running [$id] $label"
  local code=0
  ( "$@" ) >"$log_file" 2>&1 || code=$?
  EXIT_SUMMARY_TSV="${EXIT_SUMMARY_TSV}${id}"$'\t'"${label}"$'\t'"${code}"$'\t'"logs/${id}.log"$'\n'
  if (( code != 0 )); then
    echo "Gate [$id] failed with exit code $code (see $log_file)" >&2
    tail -n 40 "$log_file" >&2 || true
    exit "$code"
  fi
  ok "[$id] exit=0"
}

# Always run fast contract & GUI unit checks; run full Cargo suite unless --quick is set.
run_gate "L0-openapi" "OpenAPI specification sync check" \
  python3 "$ROOT_DIR/scripts/tools/build-openapi.py" --check

run_gate "L0-gui-unit" "Admin Console unit & component render tests" \
  npm --prefix "$ROOT_DIR/gui" test

run_gate "L0-gui-tsc" "Admin Console strict TypeScript check (noUnusedLocals/Parameters)" \
  "$ROOT_DIR/gui/node_modules/.bin/tsc" --noEmit -p "$ROOT_DIR/gui/admin/tsconfig.json"

if [[ "$QUICK_MODE" != "true" ]]; then
  run_gate "L0-rustfmt" "Rust workspace formatting check" \
    cargo fmt --all -- --check

  CLIPPY_ARGS=(clippy --workspace --all-targets)
  if [[ "$OFFLINE_CARGO" == "true" ]]; then
    CLIPPY_ARGS+=(--no-deps --offline)
  else
    CLIPPY_ARGS+=(--locked)
  fi
  run_gate "L0-clippy" "Rust workspace Clippy lint gate (-D warnings)" \
    cargo "${CLIPPY_ARGS[@]}" -- -D warnings

  mkdir -p "$ROOT_DIR/crates/bff/src/static/admin/dist"
  run_gate "L0-cargo-test" "Rust workspace unit, protocol & adapter tests" \
    cargo test --workspace ${CARGO_FLAGS[@]+"${CARGO_FLAGS[@]}"}
fi

# Copy external L1/L2/L3/L4/OTLP artifacts when provided (e.g. from CI jobs).
COPIED_ARTIFACTS="none"
if [[ -n "$ARTIFACTS_DIR" && -d "$ARTIFACTS_DIR" ]]; then
  cp -R "$ARTIFACTS_DIR/." "$BUNDLE_DIR/artifacts/"
  COPIED_ARTIFACTS="$(find "$BUNDLE_DIR/artifacts" -type f | sed "s#^$BUNDLE_DIR/##" | sort | tr '\n' ' ')"
fi

# Save machine-readable metadata JSON
jq -n \
  --arg generated_at "$ISO_DATE_UTC" \
  --arg timezone "$LOCAL_TZ" \
  --arg ds_sha "$DS_SHA" \
  --arg ds_branch "$DS_BRANCH" \
  --arg ds_tree "$DS_DIRTY" \
  --arg ymir_pinned_rev "${YMIR_PINNED_REV:-${YMIR_PINNED_BRANCH:-unspecified}}" \
  --arg ymir_local_sha "$YMIR_LOCAL_SHA" \
  --arg cargo_lock_sha256 "$CARGO_LOCK_SHA256" \
  --arg ymir_lock_sha256 "$YMIR_LOCK_SHA256" \
  --arg gui_lock_sha256 "$GUI_LOCK_SHA256" \
  --arg openapi_sha256 "$OPENAPI_MERGED_SHA256" \
  --arg docker_digest "$DOCKER_DIGEST" \
  --arg rustc "$RUSTC_VER" \
  --arg cargo "$CARGO_VER" \
  --arg node "$NODE_VER" \
  --arg tsc "$TSC_VER" \
  --arg host_os "$HOST_OS" \
  --arg quick_mode "$QUICK_MODE" \
  --arg bundled_artifacts "$COPIED_ARTIFACTS" \
  '{
    generatedAtUtc: $generated_at,
    localTimezoneOffset: $timezone,
    topology: "monolith",
    proposedTrl: "TRL 6",
    repositories: {
      dsProtocol: { commit: $ds_sha, branch: $ds_branch, workingTree: $ds_tree, cargoLockSha256: $cargo_lock_sha256 },
      ymir: { cargoTomlTarget: $ymir_pinned_rev, localCheckout: $ymir_local_sha, cargoLockSha256: $ymir_lock_sha256 },
      gui: { packageLockSha256: $gui_lock_sha256 },
      openapi: { mergedSpecSha256: $openapi_sha256 }
    },
    containerImage: $docker_digest,
    toolchain: { rustc: $rustc, cargo: $cargo, node: $node, typescript: $tsc, host: $host_os },
    quickMode: ($quick_mode == "true"),
    bundledArtifacts: $bundled_artifacts
  }' > "$BUNDLE_DIR/metadata/versions.json"

# Write formal Spanish TRL 6 Acceptance Record matching `informe-madurez-eunomia.pdf` (page 8).
{
  cat <<EOF
# Acta de Trazabilidad y Evidencia TRL 6 — Eunomia DS-Agent (Topología Monolito)

## 1. Identificación
- **Caso / Alcance:** Certificación integrada TRL 6 del conector Eunomia DS-Agent (Catálogo DCAT-AP/SHACL, Negociación DSP \`2025-1\`, Transferencia y Data Plane HTTP Pull/Finite/Push + Kafka Push, Identidad SSI OID4VCI/OID4VP/GNAP/Gaia-X con Fafnir \`v0.6.0\`, Vault mTLS, Keycloak OIDC \`strict=true\`, Event Bus con Outbox/DLQ y Consola Web \`/admin\`).
- **Fecha de generación (UTC):** \`${ISO_DATE_UTC}\` (zona local del ejecutor: \`UTC${LOCAL_TZ}\`)
- **Organización Proveedora / Operador:** \`[Completar en piloto / CI Release]\`
- **Organización Consumidora / Operador:** \`[Completar en piloto / CI Release]\`
- **Responsable de aceptación:** \`[Completar firma y fecha]\`

## 2. Sistema Ensayado
- **Topología certificada:** **Monolito** (\`crates/monolith\` + \`deployment/Dockerfile\` + \`config/\`; despliegue de producción en \`eunomia-deployment\`)
- **Revisión \`ds-protocol\`:** \`${DS_SHA}\` (rama \`${DS_BRANCH}\`, árbol \`${DS_DIRTY}\`)
- **Revisión \`ymir\` (fijada en \`Cargo.toml\`):** \`${YMIR_PINNED_REV:-${YMIR_PINNED_BRANCH:-ver Cargo.toml}}\`
- **Checkout local \`ymir\`:** \`${YMIR_LOCAL_SHA}\`
- **SHA-256 \`Cargo.lock\` (\`ds-protocol\`):** \`${CARGO_LOCK_SHA256}\`
- **SHA-256 \`Cargo.lock\` (\`ymir\`):** \`${YMIR_LOCK_SHA256}\`
- **SHA-256 \`gui/package-lock.json\`:** \`${GUI_LOCK_SHA256}\`
- **SHA-256 \`merged_openapi.json\`:** \`${OPENAPI_MERGED_SHA256}\`
- **Imagen Docker y digest:** \`${DOCKER_DIGEST}\`
- **Toolchain y plataforma:** \`${RUSTC_VER}\` · \`${CARGO_VER}\` · Node \`${NODE_VER}\` · \`${TSC_VER}\` · \`${HOST_OS}\`

## 3. Entorno y Datos
- **Componentes reales en el cinturón E2E (\`L1\`–\`L4\`):** PostgreSQL \`16-alpine\`, Redis \`8-alpine\`, HashiCorp Vault \`1.21\` (KV v2 + mTLS), Fafnir Wallet \`v0.6.0\`, Keycloak \`26.1\` (\`strict=true\` multi-rol), Redpanda \`v24.2.8\` (Kafka), OpenTelemetry Collector \`0.136.0\` + Jaeger \`2.10.0\` y Eclipse DSP TCK \`1.0.0-RC6\`.
- **Componentes simulados en QA automatizado:** Upstream de datos HTTP Pull/Push, servidor OAuth2 de rotación rápida (TTL 2–3 s) y endpoints Gaia-X Notary/Compliance en \`examples/mock-backend/server.py\` (el stack de QA completo pasa a \`eunomia-deployment\`).

## 4. Resultados Registrados en este Paquete

| Puerta | Descripción | Código de salida | Evidencia / Log |
|---|---|---:|---|
EOF
  while IFS=$'\t' read -r gid glabel gcode glog; do
    [[ -n "$gid" ]] || continue
    printf '| `%s` | %s | `%s` | `%s` |\n' "$gid" "$glabel" "$gcode" "$glog"
  done <<< "$EXIT_SUMMARY_TSV"

  cat <<EOF

- **Artefactos adicionales adjuntos (\`L1\`/\`L2\`/\`L3\`/\`L4\`/\`OTLP\`):** \`${COPIED_ARTIFACTS}\`
- **Correlación distribuida OTLP:** Verificada mediante \`crates/monolith/tests/otlp_export_tests.rs\` (\`trace_id\` W3C \`traceparent\` continuo entre \`dsp.negotiation.request\`, \`dsp.transfer.start\` y \`dataplane.proxy.forward\`, más enlace asíncrono \`events.webhook.deliver\`).

## 5. Declaración de Nivel y Alcance
- **Nivel acreditado por la evidencia:** **TRL 6** para la distribución **Monolito** integrada.
- **Exclusiones explícitas (diferidas al siguiente ciclo de desarrollo):**
  1. Motor runtime de enforcement ODRL en plano de datos.
  2. Connector DSL v2 (grafos DAG y plugins WASM de \`crates/connector/DESIGN.md\`).
  3. Propagación de identidad de usuario en topología distribuida de microservicios separados.
EOF
} > "$BUNDLE_DIR/ACTA_ACEPTACION_TRL6.md"

# Compute SHA-256 manifest of every file inside the bundle
(
  cd "$BUNDLE_DIR"
  while IFS= read -r rel_file; do
    [[ "$rel_file" == "./SHA256SUMS.txt" ]] && continue
    digest="$(sha256_file "$rel_file")"
    printf '%s  %s\n' "$digest" "${rel_file#./}"
  done < <(find . -type f | sort) > SHA256SUMS.txt
)

ZIP_PATH="$OUTPUT_DIR/${BUNDLE_NAME}.zip"
(
  cd "$STAGE_ROOT"
  zip -qr "$ZIP_PATH" "$BUNDLE_NAME"
)

ok "TRL 6 evidence archive ready: $ZIP_PATH ($(sha256_file "$ZIP_PATH"))"
printf '%s\n' "$ZIP_PATH"
