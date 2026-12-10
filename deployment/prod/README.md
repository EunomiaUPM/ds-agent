# Production Monolith Deployment (`deployment/prod`)

Certified TRL 6 production topology for **Eunomia DS-Agent** (`monolith` binary). Each participating organization runs an isolated stack with:

- **`monolith`** (`setup` one-shot job + `start` runtime container sharing the exact `${EUNOMIA_IMAGE}` tag/digest)
- **PostgreSQL `16-alpine`** (persistent volume, internal network only)
- **Redis `7-alpine`** (password-authenticated via `${REDIS_PASSWORD}`, AOF persistence, internal network only)
- **HashiCorp Vault `1.21`** (mTLS required via `tls_require_and_verify_client_cert: true`, persistent storage, internal network only)
- **Fafnir Wallet `v0.5.0`** (`fafnir-setup` + `fafnir-wallet` backed by Postgres and real Vault mTLS, internal network only)
- **Optional TLS edge (`--profile tls`)**: Caddy `2.9-alpine` (`Caddyfile`) terminating HTTPS/TLS 1.3 and streaming SSE/WebSocket frames (`flush_interval -1`)
- **Reference OIDC overlay (`docker-compose.keycloak.yaml`)**: Keycloak `26.1` + `oauth2-proxy` `v7.8.1` protecting `/admin` while leaving `/dsp`, `/.well-known`, `/dataplane/proxy`, `/open`, and GNAP/OID4VC protocol endpoints directly reachable with their protocol tokens.

## Quick Start (Organization Provider or Consumer)

1. Copy the environment template and fill in your hostnames and secrets:

   ```bash
   cp static/environment/envs/prod.provider.env.example static/environment/envs/prod.provider.env
   ```

2. Place your Vault TLS server/client certificates in `static/vault/provider/config/` and initial bootstrap material in `static/vault/provider/secrets/`.

3. Launch the stack (with optional Caddy TLS termination):

   ```bash
   ENV_FILE=../../static/environment/envs/prod.provider.env \
     docker compose --env-file static/environment/envs/prod.provider.env \
     -f deployment/prod/docker-compose.provider.yaml --profile tls up -d
   ```

4. **Idempotent upgrades:** re-running `provider-setup` applies new SQL migrations and seeds only missing Vault paths — runtime-rotated X.509 certificates (`/api/v1/keystore/identity/certificate`), runtime secrets, and live settings (`/api/v1/keystore/live`) are preserved unless `--overwrite-secrets` is passed explicitly.

5. **Observability:** connect the stack to `deployment/dev/docker-compose.observability.yaml` (or an external OpenTelemetry collector) by setting `OTEL_EXPORTER_OTLP_ENDPOINT=http://otel-collector:4317` in your `.env` file.
