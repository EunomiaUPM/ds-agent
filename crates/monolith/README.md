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
├── main.rs          AgentCli::<AgentBoot>
├── config.rs        AgentConfig: the flat config file, every agent's section
├── config_router.rs ConfigRouter: `GET {api}/keystore/config`, the booted config as JSON-LD (root only)
├── landing.rs       LandingRouter: `GET /` (the HTML is `assets/landing.html`)
└── setup/
    ├── composition.rs   AgentModule: builds and groups every module in-process
    ├── shared.rs        The event bus, the keystore and the editable sections, for every agent
    ├── own_auth.rs      The auth agent, with its key rebinding and its onboarding
    ├── extensions.rs    The extension points, frozen once
    ├── agents.rs        Catalog, negotiation and transfer, each over the ones before
    └── boot.rs          AgentBoot: config, migrations, PublicRefsModule, WellKnownModule, seeders
tests/
├── architecture/    Which crates may depend on which: the map of the agents
├── dsp/             End-to-end DSP catalog, negotiation, HTTP pull/push, Kafka, dataplane auth, events/keystore and BFF gateway flows
├── repos/           SQL, Redis Lua and Vault KV2 persistence contract tests
├── security/        Automated negative security regressions (P0-1..P0-8 & anti-SSRF matrix)
├── cache/           Catalog agent Redis caches against a real Redis
├── auth/            SSI onboarding against a running dataspace stack
└── support/         Full in-process participant composer, throwaway databases and auth doubles
```

## Composition

`AgentModule::compose` builds providers before their consumers so every port resolves to an
in-process adapter:

1. `EventsModule`, whose transactional outbox sink and broadcast bus every module shares.
2. `KeystoreStores::build` (ymir-keystore), constructed once and shared by the editable config
   sections (`ConfigSections`: `client`, `requested_vcs`, `proxy` and, with Gaia-X, `legal_person`,
   loaded from what was saved before composing), `DataplaneModule`, and ymir's
   `KeystoreModule::compose_with_stores` (identity, sections, `/config` and the `identity-rebind`
   `KeystoreListener`).
3. The extensions (`AgentExtensions::resolve`), the same for every agent.
4. `AuthModule`, whose `local_ports()` serve participants and GNAP peer tokens to the DSP modules.
5. `catalog_agent::setup::AgentModule` (with `ConnectorModule` and `LateBoundTransferGuard`).
6. `negotiation_agent::setup::AgentModule`, wired to the auth ports and catalog ODRL offer facade.
7. `transfer_agent::setup::AgentModule` (with `DataplaneModule`), wired to the auth ports, negotiation agreements
   and shared `PolicyGroupStoreTrait`, catalog datasets/distributions/connectors, and shared
   keystore stores. Redis is optional (`cache.backend: none` boots and runs entirely over PostgreSQL +
   in-memory L1 caches; `redis`, with the vault's credentials, enables L2 read-through caching and
   pub/sub notices).
8. `bff::AgentModule` (mounted under `/admin` without overriding `/`).

`AgentBoot::compose` registers `AgentModule` alongside `PublicRefsModule` (`/open/{id}`) and
`WellKnownModule`. The HTTP plane serves:

| Path | Module |
|---|---|
| `/dsp/current/{catalog,negotiations,transfers}` | Catalog, negotiation and transfer DSP 2025-1 endpoints |
| `{api}/catalog-agent`, `{api}/connector` | Catalog management and connectors |
| `{api}/negotiation-agent` | Negotiation management |
| `{api}/transfer-agent`, `{api}/dataplane` | Transfer and dataplane management |
| `/dataplane/proxy` | Data plane HTTP proxy |
| `{api}/mates`, `{api}/wallet`, `{api}/gate`, `{api}/vc-request`, `{api}/peer-connection`, `{api}/verifier`, `{api}/gaia` | SSI auth (GNAP, OID4VP, OID4VCI, Gaia-X) |
| `/api/v1/events` | Event bus, SSE stream, webhook subscriptions and DLQ |
| `{api}/keystore` | Parameters, secrets, `/config`, `/live`, and `/identity/certificate` |
| `/open/{id}` | Public JSON Schema and anonymized ODRL agreement resolver |
| `/admin` | Admin gateway (`bff`) and embedded React console |

`{api}` is the configured API prefix (`/api/v1` by default).

## Boot

`AgentBoot` reads `AgentConfig`: defaults, then the YAML file, then the `EUNOMIA_DS_AGENT__…`
variables (no `${VAR}` inside the YAML). Root blocks `address`, `connection`, `db`, `vault`, `oauth`,
`events`, `host_aliases`, `openapi_path`, `cache` (none by default), `agreements`, `extensions` and
`proxy`; sections `auth`, `catalog` and `gateway`. Secrets (database, Redis, keys, service token) live in
the vault. It records migrations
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
| `dsp` | `DATABASE_URL` (optional `REDIS_URL`, `KAFKA_BROKERS`) | Full in-process participants: DSP catalog, composed policies, negotiation to `FINALIZED`, HTTP Pull (`INFINITE` & `FINITE`), HTTP Push (`SUSPEND`/`RESUME`, `AutoStart`), Kafka Push relay, 5 dataplane auth strategies (incl. live OAuth2 refresh & 0 plaintext secrets), events/webhooks/DLQ/keystore live, and BFF gateway |
| `repos` | `DATABASE_URL` (optional `REDIS_URL`, `VAULT_ADDR`) | SQL UoW/CAS/FK/cursor contracts, PostgreSQL & Redis `DeliveryTracker` atomic single-shot, `KafkaLeaseManager` failover, and Redis Lua caches |
| `security` | `DATABASE_URL`, `REDIS_URL` | Negative regressions for P0-1..P0-8 (cross-peer PID hijacking, unsigned OID4VP, verification replay, `NoOp` proxy 403, anti-SSRF matrix, `409` CAS, zero plaintext secrets) |
| `cache` | `REDIS_URL` | Catalog agent Redis cache invalidation and stampede protection |
| `auth` | Running dev/QA dataspace (authority, consumer, provider) | End-to-end OID4VCI + GNAP + OID4VP onboarding |
