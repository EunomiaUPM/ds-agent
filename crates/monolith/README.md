# monolith

Certified TRL 6 single-binary distribution of Eunomia DS-Agent: catalog, negotiation, transfer with
its dataplane (HTTP Pull, HTTP Push, Kafka Push), connector, SSI auth, events, keystore, public
references, well-known endpoints and the admin gateway (`bff`) in one process. Modules share a
single `RootContext` (database, Vault, external OIDC / Keycloak token validator), a single
transactional outbox event bus, and a single shared `(ParameterStore, SecretStore)` instance,
communicating through in-process ports instead of loopback HTTP. Built by `deployment/Dockerfile`.

> User and operator authentication is delegated to an external OIDC provider (**Keycloak** behind
> `oauth2-proxy` or `strict: true` JWT verification in production; `static` user only in local
> development). There is no embedded OAuth authorization server mounted in the monolith.

## Structure

```
src/
├── lib.rs           SERVICE_NAME (`agent`)
├── main.rs          AgentCli::<CoreBoot>
├── http/            LandingRouter
└── setup/
    ├── composition.rs   MonolithModule: builds and groups every module in-process
    └── boot.rs          CoreBoot: config, migrations, PublicRefsModule, WellKnownModule, seeders
tests/
├── dsp/             End-to-end DSP catalog, negotiation, HTTP pull/push, Kafka, dataplane auth, events/keystore and BFF gateway flows
├── repos/           SQL, Redis Lua and Vault KV2 persistence contract tests
├── security/        Automated negative security regressions (P0-1..P0-8 & anti-SSRF matrix)
├── cache/           Catalog agent Redis caches against a real Redis
├── auth/            SSI onboarding against a running dataspace stack
└── support/         Full in-process participant composer, throwaway databases and auth doubles
```

## Composition

`MonolithModule::compose` builds providers before their consumers so every port resolves to an
in-process adapter:

1. `EventsModule`, whose transactional outbox sink and broadcast bus every module shares.
2. `KeystoreModule::build_stores`, constructed once and shared across `AgentLive` boot hydration,
   `DataplaneModule`, and `KeystoreModule::compose_with_stores` (with `IdentityStore` and the
   `identity-rebind` `KeystoreListener`).
3. `AuthModule`, whose `local_ports()` serve participants and GNAP peer tokens to the DSP modules.
4. `CatalogAgentModule` (with `ConnectorModule` and `LateBoundTransferGuard`).
5. `NegotiationAgentModule`, wired to the auth ports and catalog ODRL offer facade.
6. `TransferAgentModule` (with `DataplaneModule`), wired to the auth ports, negotiation agreements,
   catalog datasets/distributions/connectors, and shared keystore stores.
7. `BffModule` (mounted under `/admin` without overriding `/`).

`CoreBoot::compose` registers `MonolithModule` alongside `PublicRefsModule` (`/open/{id}`) and
`WellKnownModule`. The HTTP plane serves:

| Path | Module |
|---|---|
| `/dsp/current/{catalog,negotiations,transfers}` | Catalog, negotiation and transfer DSP 2025-1 endpoints |
| `{api}/catalog-agent`, `{api}/connector` | Catalog management and connectors |
| `{api}/negotiation-agent` | Negotiation management |
| `{api}/transfer-agent`, `{api}/transfer-agent-ref`, `{api}/dataplane` | Transfer and dataplane management |
| `/dataplane/proxy` | Data plane HTTP proxy |
| `{api}/mates`, `{api}/wallet`, `{api}/gate`, `{api}/vc-request`, `{api}/peer-connection`, `{api}/verifier`, `{api}/gaia` | SSI auth (GNAP, OID4VP, OID4VCI, Gaia-X) |
| `/api/v1/events` | Event bus, SSE stream, webhook subscriptions and DLQ |
| `{api}/keystore` | Parameters, secrets, `/config`, `/live`, and `/identity/certificate` |
| `/open/{id}` | Public JSON Schema and anonymized ODRL agreement resolver |
| `/admin` | Admin gateway (`bff`) and embedded React console |

`{api}` is the configured API prefix (`/api/v1` by default).

## Boot

`CoreBoot` reads `ApplicationConfig` (`monolith`, `transfer`, `contracts`, `catalog`, `ssi_auth`,
`gateway`) with `${VAR}` / `${VAR:-default}` / `${VAR:?reason}` interpolation and records migrations
in `seaql_ds_agent_migrations` in foreign-key order: catalog (with connector), negotiation, events,
auth, transfer (with dataplane), keystore.

```bash
cargo run -p monolith -- setup -e <config.yaml>   # idempotent Vault secrets and SQL migrations
cargo run -p monolith -- start -e <config.yaml>   # seeders, background workers, HTTP/gRPC server
```

## Tests

Integration targets require external infrastructure and carry `#[ignore = "needs ..."]`, so
`cargo test --workspace` runs offline without Postgres, Redis, Vault, or Kafka:

| Target | Needs | Covers |
|---|---|---|
| `dsp` | `DATABASE_URL`, `REDIS_URL` (optional `KAFKA_BROKERS`) | Full in-process participants: DSP catalog, composed policies, negotiation to `FINALIZED`, HTTP Pull (`INFINITE` & `FINITE`), HTTP Push (`SUSPEND`/`RESUME`, `AutoStart`), Kafka Push relay, 5 dataplane auth strategies (incl. live OAuth2 refresh & 0 plaintext secrets), events/webhooks/DLQ/keystore live, and BFF gateway |
| `repos` | `DATABASE_URL`, `REDIS_URL` (optional `VAULT_ADDR`) | SQL UoW/CAS/FK/cursor contracts, Redis Lua caches, `DeliveryTracker` atomic single-shot, and `KafkaLeaseManager` failover |
| `security` | `DATABASE_URL`, `REDIS_URL` | Negative regressions for P0-1..P0-8 (cross-peer PID hijacking, unsigned OID4VP, verification replay, `NoOp` proxy 403, anti-SSRF matrix, `409` CAS, zero plaintext secrets) |
| `cache` | `REDIS_URL` | Catalog agent Redis cache invalidation and stampede protection |
| `auth` | Running dev/QA dataspace (authority, consumer, provider) | End-to-end OID4VCI + GNAP + OID4VP onboarding |
