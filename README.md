# Eunomia DS-Agent

[![Dataspace Protocol](https://img.shields.io/badge/Dataspace_Protocol-2025--1-0B6E99?style=flat-square)](https://eclipse-dataspace-protocol-base.github.io/DataspaceProtocol/2025-1/)
[![DSP TCK](https://img.shields.io/badge/DSP_TCK-1.0.0--RC6-0B6E99?style=flat-square)](https://github.com/eclipse-dataspacetck/dsp-tck)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue?style=flat-square)](LICENSE.md)
[![CI](https://img.shields.io/github/actions/workflow/status/EunomiaUPM/ds-agent/ci.yaml?branch=dev-future&style=flat-square&logo=githubactions&logoColor=white&label=ci)](https://github.com/EunomiaUPM/ds-agent/actions/workflows/ci.yaml)
[![Docker image](https://img.shields.io/docker/v/rmenendez8/eunomia?sort=semver&style=flat-square&logo=docker&logoColor=white&label=image)](https://hub.docker.com/r/rmenendez8/eunomia)
[![Containers](https://img.shields.io/github/actions/workflow/status/EunomiaUPM/rainbow/build-containers.yaml?branch=dev&style=flat-square&logo=githubactions&logoColor=white&label=containers)](https://github.com/EunomiaUPM/rainbow/actions/workflows/build-containers.yaml)
[![Docs](https://img.shields.io/github/actions/workflow/status/EunomiaUPM/rainbow/deploy-docs.yaml?branch=main&style=flat-square&logo=githubpages&logoColor=white&label=docs)](https://github.com/EunomiaUPM/rainbow/actions/workflows/deploy-docs.yaml)

[![Rust](https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Tokio](https://img.shields.io/badge/Tokio-463103?style=flat-square&logo=rust&logoColor=white)](https://tokio.rs)
[![Axum](https://img.shields.io/badge/Axum-6C3483?style=flat-square&logo=rust&logoColor=white)](https://github.com/tokio-rs/axum)
[![gRPC](https://img.shields.io/badge/gRPC-244C5A?style=flat-square&logo=grpc&logoColor=white)](https://grpc.io)
[![PostgreSQL](https://img.shields.io/badge/PostgreSQL-4169E1?style=flat-square&logo=postgresql&logoColor=white)](https://www.postgresql.org)
[![Redis](https://img.shields.io/badge/Redis-DC382D?style=flat-square&logo=redis&logoColor=white)](https://redis.io)
[![Vault](https://img.shields.io/badge/Vault-FFEC6E?style=flat-square&logo=vault&logoColor=black)](https://www.vaultproject.io)
[![OpenTelemetry](https://img.shields.io/badge/OpenTelemetry-425CC7?style=flat-square&logo=opentelemetry&logoColor=white)](https://opentelemetry.io)
[![React](https://img.shields.io/badge/React-20232A?style=flat-square&logo=react&logoColor=61DAFB)](https://react.dev)

**Share data on your own terms.** Eunomia is a Dataspace Protocol agent written in Rust. With
it, an organisation joins a dataspace and publishes what it offers, agrees on how it may be
used, and delivers it to the partners it trusts. Identity is built on verifiable credentials,
not on a central account.

One agent covers both sides of an exchange. As a **provider** it publishes a catalog and
enforces the terms it agreed. As a **consumer** it finds datasets in other catalogs,
negotiates contracts for them and receives the data.

Eunomia implements [Dataspace Protocol 2025-1](https://eclipse-dataspace-protocol-base.github.io/DataspaceProtocol/2025-1/)
and is checked against the Eclipse [DSP TCK](https://github.com/eclipse-dataspacetck/dsp-tck).
It is developed by the GING research group (Next Generation Internet Group) at the
Departamento de Ingeniería de Sistemas Telemáticos, Universidad Politécnica de Madrid.


![Dsagent](docs/content/static/img/dsagent.jpeg)

## The dataspace at a glance

Every participant runs its own agent and keeps its data at home. Agents trust each other
because an authority vouches for them, and they exchange data only under a signed agreement.

```mermaid
flowchart LR
    AUTH(["Authority"])
    P["Provider<br/>Eunomia agent"]
    C["Consumer<br/>Eunomia agent"]
    DATA[("Provider's<br/>data")]

    AUTH -. credentials .-> P
    AUTH -. credentials .-> C
    C <== "discover · agree · transfer" ==> P
    P --- DATA
```

## From discovery to delivery

A data exchange always follows the same three steps, each one a part of the Dataspace Protocol.

```mermaid
flowchart LR
    D["<b>Discover</b><br/>browse the provider's catalog<br/>of datasets and their policies"]
    N["<b>Agree</b><br/>negotiate an offer until both<br/>sides sign the contract"]
    T["<b>Transfer</b><br/>move the data under the<br/>agreement, pull or push"]
    D --> N --> T
```

Before any of this, the two agents **onboard**. Each one presents the credentials its authority
issued, and from then on the agents recognise each other on every call.

## What you get

- **A complete DSP agent.** Catalog, contract negotiation and transfer process, on both the
  provider and the consumer side, behind the endpoints the protocol defines.
- **Self-sovereign identity.** A wallet and a DID per agent. Peers onboard over GNAP and
  OID4VP, and credentials are obtained over OID4VCI. Optional Gaia-X self-attestation.
- **Catalogs that mean something.** DCAT 3 datasets, distributions and data services, with
  ODRL offers attached. Reusable policy templates turn into concrete offers in one call.
- **Connect your back ends.** Connector templates describe how to reach an HTTP system, pull
  or push, with basic, bearer, API key or OAuth 2.0 credentials. Partners never see the back
  end: the data plane relays the data through its own proxy and adds the credentials itself.
- **Secrets kept secret.** A versioned keystore for parameters and secrets, backed by HashiCorp Vault (with mTLS in production).
- **Role-scoped multi-tenancy with external OIDC.** Hierarchical role isolation (`/admin`, `/admin/<org>`, ...) backed by **Keycloak** (`oauth2-proxy` or `strict` OIDC JWT verification; `static` user mode for local development only).
- **Live events.** Every change is published on a transactional outbox event bus. Follow it in the browser over the live WebSocket/SSE stream, or subscribe HMAC-signed webhooks with retries and a dead letter queue.
- **Admin console.** A web UI to run all of the above, embedded in and served by the agent itself.
- **Observable.** OpenTelemetry traces and metrics, with a ready-made Jaeger, Prometheus and Grafana stack.
- **Certified Monolith distribution.** All domain modules (`catalog-agent`, `negotiation-agent`, `transfer-agent`, `dataplane`, `connector`, `auth`, `keystore`, `events`, `bff`) run in one single-binary process (`monolith`, built by `deployment/Dockerfile`) communicating via zero-overhead in-process ports.

## Inside an agent

```mermaid
flowchart TB
    UI["Admin console"]
    PEERS(["Other participants"])
    BACK[("Your back-end systems")]

    subgraph AGENT["Eunomia agent"]
        direction TB
        GW["Gateway"]
        subgraph DSP["Dataspace Protocol"]
            direction LR
            CAT["Catalog"]
            NEG["Contracts"]
            TRA["Transfers"]
        end
        ID["Identity<br/>wallet · onboarding"]
        DP["Data plane<br/>connectors · proxy"]
        PLAT["Platform<br/>OAuth · keystore · events"]
    end

    UI --> GW --> DSP
    PEERS <--> DSP
    PEERS <--> ID
    TRA --> DP <--> BACK
    DSP -.- PLAT
    DP -.- PLAT
```

Each box is a crate of this workspace:

| Area | Crates |
|---|---|
| Dataspace Protocol | [`catalog-agent`](crates/catalog-agent), [`negotiation-agent`](crates/negotiation-agent), [`transfer-agent`](crates/transfer-agent) |
| Identity | [`auth`](crates/auth) |
| Data plane | [`dataplane`](crates/dataplane), [`connector`](crates/connector) |
| Between agents | [`catalog-api`](crates/api/catalog), [`agreement-api`](crates/api/agreement), [`connector-api`](crates/api/connector), [`auth-api`](crates/api/auth): what each agent offers to the others, in one process or over HTTP |
| Platform | [`ymir-keystore`](https://github.com/EunomiaUPM/ymir) (composed by the monolith), plus external OIDC validation (`ymir-oauth` / Keycloak) and event bus (`ymir-events`) from [`ymir`](https://github.com/EunomiaUPM/ymir) |
| Gateway and console | [`bff`](crates/bff), [`gui/`](gui) |
| Foundation | [`common`](crates/common): eleven crates the agents share (validation, DSP, RDF, calls between agents, access, extensions, flow, TCK, web, workers, test fixtures) |
| Policies | [`policy-core`](crates/policy-core): what the agents use of policies; [`policy-engine`](crates/policy-engine), which decides; [`policy-store`](crates/policy-store), which keeps what was compiled |
| Plugs | [`policy-spi`](crates/spi/policy), [`controlplane-spi`](crates/spi/controlplane), [`dataplane-spi`](crates/spi/dataplane): what an extension or an external data plane implements |
| Extensions | [`extensions/`](extensions): pluggable compile-time packages (`policy/`, `control-plane/`, `dataplane/`) linked via `ext_*` features |
| Certified distribution | [`monolith`](crates/monolith): every agent composed in one process (`ghcr.io/eunomiaupm/ds-agent`) |

An agent never uses the inside of another one: it asks through what the other offers in
[`crates/api`](crates/api), which answers alike in one process and over HTTP. Who asks whom:

```mermaid
flowchart LR
    NEG["Contracts"] -- catalog-api --> CAT["Catalog"]
    TRA["Transfers"] -- catalog-api, connector-api --> CAT
    TRA -- agreement-api --> NEG
    CAT & NEG & TRA & GW["Gateway"] -- auth-api --> AUTH["Identity"]
```

A new arrow is added on purpose in
[`agent_map.rs`](crates/monolith/tests/architecture/agent_map.rs), which fails on any other
dependency, and on a type that two contracts, or a contract and its agent, declare twice.

Every crate has its own README with its structure, API and tests.

## Getting started

### Requirements

- Rust (stable), `protobuf-compiler` (`protoc`), and [Task](https://taskfile.dev)
- Docker with compose
- Node.js, only to work on the admin console (`ymir` and `@eunomia/ui` are fetched automatically from GitHub releases/revisions declared in `Cargo.toml` and `gui/*/package.json`)

### Try it with the published images

One compose per role starts a database, Redis, a wallet and the agent (the image, built from the
repository unless `EUNOMIA_IMAGE` names one):

```bash
task deployment:docker:provider   # provider on http://localhost:1200
task deployment:docker:consumer   # consumer on http://localhost:1100
```

`scripts/run/run-docker.sh [provider|consumer|all] [--down]` brings up the same composes and waits until
each agent answers on `/.well-known/dspace-version`. They use the `static` identity (local evaluation
only: no sign-in, every request acts as the root system user). How to configure it, what services it
takes and what production needs is in [`config/README.md`](config/README.md); the production deployment
itself is in [eunomia-deployment](https://github.com/EunomiaUPM/eunomia-deployment).

To run a whole dataspace (authority, provider and consumer), optionally behind Keycloak, use the
mini deployment of [eunomia-deployment](https://github.com/EunomiaUPM/eunomia-deployment).

With both running and an authority listening on `:1500`, onboard the consumer with the provider:

```bash
task env:onboard:mini
```

### Run from source

The dev scripts start the infrastructure in Docker, the admin console with Vite and the agent
with `cargo watch`:

```bash
task deployment:dev:provider
task deployment:dev:consumer
task env:onboard:dev
```

The agent has two commands, both driven by a YAML config: [`config/ds-agent.dev.yaml`](config/ds-agent.dev.yaml)
when it runs from its code. Its paths are relative to `crates/monolith`, and it holds the consumer: the
provider takes a few `EUNOMIA_DS_AGENT__…` variables, which `task env:dev:provider:setup` and
`task env:dev:provider:start` set (see [`config/README.md`](config/README.md#roles)):

```bash
cd crates/monolith
cargo run setup --env-file ../../config/ds-agent.dev.yaml   # vault secrets and migrations
cargo run start --env-file ../../config/ds-agent.dev.yaml   # seed, then serve
```

`setup` writes only the vault secrets that are missing, from their file or, without it, from its
`.example` (stored without the suffix, so nothing tracked by git is written). `setup --overwrite-secrets`
writes them all again, losing what was changed at runtime (such as a replaced certificate).

### Seed data

```bash
task env:populate              # catalogs, contracts and transfers
task env:populate:mates        # known agents and authorities
```

## Observability

Agents export traces and metrics over OTLP when `OTEL_EXPORTER_OTLP_ENDPOINT` is set. A local
stack with an OpenTelemetry collector, Jaeger (`:16686`), Prometheus (`:9090`) and Grafana
(`:3000`) is in `deployment/dev/docker-compose.observability.yaml`.

## Conformance

`scripts/tck/run-tck.sh` seeds the agents and runs the Eclipse DSP TCK (`1.0.0-RC6`) against them,
writing runtime properties and mapping fixtures to `tck/` (see `tck/README.md`).

## Tests

```bash
cargo test --workspace          # every crate, no infrastructure needed
task test:integration           # DSP flows between two agents, on Postgres and Redis
task test:onboarding            # SSI onboarding against the running dev stack
```

Each crate keeps its tests in `tests/`, one folder per layer. Integration tests live in
`crates/monolith/tests/`.

## Examples & Benchmarks

Self-contained end-to-end demonstrations (`HTTP PULL` and `HTTP PUSH` webhook lifecycle with
`RUNTIME_SECRET`, `RUNTIME_INGRESS`, and `RUNTIME_JSON` extraction) run in under 15 minutes
using the `static` profile without external SSI infrastructure:

```bash
task examples:up      # build/start provider, consumer, and mock data/webhook backend
task examples:pull    # run end-to-end DSP catalog -> negotiation -> HTTP pull transfer
task examples:push    # run end-to-end DSP catalog -> negotiation -> HTTP webhook push transfer
task examples:down    # tear down containers and volumes
```

See [`examples/README.md`](examples/README.md) for architecture diagrams, payload walkthroughs,
and manual `curl` commands.

## Repository layout

```text
crates/         Core Rust crates (agents, PBAC engine, data plane, contract SDKs)
extensions/     Pluggable compile-time extension packages (policy, control-plane, dataplane)
gui/            Admin console (React)
examples/       Reproducible end-to-end HTTP pull & push demonstrations (docker compose)
deployment/     Dockerfile and docker compose stacks (mini, dev, prod, observability)
scripts/        Onboarding, data seeding and TCK runner; entry points are in Taskfile.yml
static/         Runtime config, vault fixtures, JSON-LD specs, connector blueprints, TCK fixtures
tck/            DSP TCK properties and mapping
docs/           Documentation site (Fumadocs)
```

## How to cite

If you use Eunomia DS-Agent in research or engineering publications, please cite the software
metadata in [`CITATION.cff`](CITATION.cff).

## Contributing

Contributions are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) explains the workflow, how the
code is organised, the code and test conventions, and what a pull request needs.

## License

GPL-3.0-or-later. See [LICENSE.md](LICENSE.md) / [LICENSE.txt](LICENSE.txt).
