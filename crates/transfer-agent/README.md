# transfer-agent

Control plane of the Dataspace Protocol transfer process. It keeps transfer processes and the
messages exchanged in them, receives the peer's DSP transfer messages, and hands the data side
to the `dataplane`, which it registers and drives in-process.

It runs as its own binary or as a module of the `monolith`. Standalone, it also serves the OAuth
server its clients authenticate against.

Every DSP message, inbound or sent through the RPC, runs through a `common::flow` runner:
decode, shape rules, load, fact rules, (send), apply, commit.

## Structure

```
src/
├── lib.rs           Constants: SERVICE_NAME (`transfer-agent`)
├── main.rs          AgentCli::<AgentBoot>
├── entities/        Transfer processes and their identifiers, messages and envelopes, filters,
│                    and `TransferTransitionPayload`, what their events carry
├── services/
│   ├── transfer_process/  Transfer process CRUD and identifier assembly
│   ├── transfer_message/  DSP message envelope persistence
│   ├── events/            `AgentEvents`: what the agent tells, in the transaction of the change
│   ├── connector_lookup/  The connector instance of a dataset or distribution
│   ├── policy_store/      `AgreementPolicyStore` reading persisted `CompiledPolicyGroup`s without JSON-LD parsing
│   ├── data_access/       `DataAccessAgreements` implementing `dataplane::proxy::TransferPolicyPortTrait`
│   └── dataflows/         External Data Plane Signaling flows driving the native data plane
├── data/            Repository traits, SeaORM repositories and migrations
├── http/            Management routers
├── grpc/            gRPC mirror of the management API
├── protocols/dsp/
│   ├── entities/        Message types, states, ACK and error, the inbound input and facts,
│   │                    the eunomia RPC command and facts, RDF extractors, TCK steps
│   ├── services/
│   │   ├── dsp_flow/              Inbound flow: loader, one handler per message
│   │   ├── rpc_flow/              Outbound flow: loader, send, one handler per message, result view
│   │   ├── dsp_persistence/       DspPersistenceTrait: process writes and message history
│   │   ├── validator/             Pure rules, and the rules of the DSP and RPC flows
│   │   └── tck/                   TCK script table, guard and player over `common::tck`
│   ├── http/            DSP routes and RPC routes, each with its flow adapter
│   ├── workers/         Auto-start, ends of agreements and signals of the dataplane
│   ├── setup/           DspContext (persistence and runners) and DspModule (routes and workers)
│   └── facades/         Dataplane hooks (one strategy per role and mode)
└── setup/           How it is built: boot, extensions, ports, dataplane_links, context, composition
proto/               transfer_process.proto, transfer_messages.proto
tests/
├── entities/        Message envelopes
├── services/        Process and message services by operation, TCK script
├── protocols/       Inputs, RDF extraction, ACK, idempotency keys, DSP and RPC rules
├── adapters/        gRPC services and the DSP routes over the flow
└── support/         An AppContext over mocks
```

## DSP

Mounted at `/dsp/current/transfers`:

| Method | Path | Message |
|---|---|---|
| POST | `/request` | TransferRequestMessage |
| POST | `/{id}/start` | TransferStartMessage |
| POST | `/{id}/completion` | TransferCompletionMessage |
| POST | `/{id}/termination` | TransferTerminationMessage |
| POST | `/{id}/suspension` | TransferSuspensionMessage |
| GET | `/{id}` | The `TransferProcess` of a process the peer takes part in |

`common::dsp_common::PeerAuth` checks the peer's token with the auth agent and looks its
participant up. A missing or rejected token answers 404, the same as a missing process, so
probing cannot reveal which processes exist (DSP 10.1.2.3).

Each message is extracted stage by stage: raw request, JSON, RDF expansion, then the typed
fields with the idempotency key (`TransferDspRaw` → `Parsed` → `Rdf` → `Typed`). The flow then:

1. Checks the shape: the body's type is the route's, pids and agreement are URNs.
2. Loads the domain stage (`TransferDspLoader`): process, agreement, connector, role and direction. An
   unknown process answers 404.
3. Replays a repeated message (`common::flow::IdempotencyGuard`): keyed on peer, version, type
   and pids, guarded by the canonical hash, with the process version telling a restart from a
   retry.
4. Checks the facts: state transition and role (DSP 9.1), who may resume a suspension, pid
   correlation, data address.
5. Applies: a request opens the process (201 with the `TransferProcess`), any other message
   moves it (200). The message is kept with its canonical form and the dataplane hooks run.

Failures answer a `TransferError` with every violation.

## RPC

`/dsp/current/transfers/rpc/setup-{request,start,completion,suspension,termination}` make the
agent send a message. Bodies are JSON-LD in the eunomia context (`common::eunomia`), typed
`RpcTransfer{Request,Start,…}Message`; continuations name the transfer by `@id`, its process
id on this agent, never by a DSP pid. The answer is an `RpcTransferResult` with the request, the
peer's answer and the process. The loader reads the process and the agreement it runs under;
a request must go to the agreement's provider. With `DSP_TCK_MAPPING` set, a worker plays the connector's part of
each TCK scenario and `/tck/transfers/requests` is mounted.

## Integration

`AgentPorts` gathers what the others give it, in `ctx.ports`:

| Port | In the monolith | On its own (`AgentPorts::remote`) |
|---|---|---|
| Auth | The auth module's adapters | Auth agent API (`transfer.peers.auth`) |
| Agreements | The negotiation module's `agreement_facade()` | Agreement API (`transfer.peers.contracts`) |
| Policy groups | The ones negotiation keeps | Its own tables, filled from `GET /{id}/compiled-group` |
| Notices | `RedisAgreementNotices` (`cache.backend: redis`) or `NoAgreementNotices` | Same |
| Catalog | The catalog module's `facade()` | Catalog agent API (`transfer.peers.catalog`) |
| Connectors | The catalog module's `connector_facade()` | Connector instances over the catalog API |
| Keystore | The one of the process | Its own tables, with no routes to fill them |

The dataplane is not a port: the agent mounts it, always in-process, and uses it as `ctx.dataplane`.
It depends on neither the negotiation nor the catalog crate: it reads them through the contracts
they publish in `common`. `ConnectorLookup` resolves the connector instance of a target in a format
(dataset, distribution, instance).

Remote ports read the service token from the vault at each call; without `transfer.peers`, every
agent is at the agent's own address.

With an event bus, the services publish `transfers:requested` when a process is
created, `transfers:{started,suspended,completed,terminated,updated}` when it changes, and
`transfer_messages:{received,sent}` for each DSP message.

## Setup

`AgentModule::compose(settings, root, events, ports, extensions)` mounts the dataplane, then builds
`AppContext` (`AgentSettings`: address, the live `proxy` section of the dataplane and the `cache`;
repos, events, ports, dataplane and the two services; every service, router, flow and loader keeps
it whole) and groups its modules:

| Module | Mounts |
|---|---|
| `DspModule` | `/dsp/current/transfers` |
| `AdminModule` | `{api}/transfer-agent`, plus the gRPC services |
| `DataflowsModule` | The flows of other control planes, only with `extensions.serve_dataflows` |
| The dataplane's `DataplaneModule` | `{api}/transfer-agent/dataplane` and `/dataplane/proxy` |

`migrations()` lists the transfer tables, then the dataplane's (and `PolicyStoreMigrations` in
`AgentBoot` when running standalone). Redis is optional (`cache.backend: none` runs over PostgreSQL
and in-process L1 caches; `redis`, with the vault's credentials, enables L2 caching and pub/sub
agreement notices).

Standalone, `AgentBoot` composes the agent over `RootContext`'s external OIDC token validator:

```
cargo run -p transfer_agent -- setup -e <config.yaml>   # vault secrets and migrations
cargo run -p transfer_agent -- start -e <config.yaml>   # seeders, then serve
```

It reads the same flat file as the monolith (`AgentConfig`: `address`, `connection`, `db`,
`vault`, `oauth`, `events`, `host_aliases`, `cache` (none by default), `extensions`, `proxy` and
`transfer`, whose only key is the optional `peers` with `auth`, `catalog` and `contracts`). Its events:
`TransferTransitionPayload` (in the crate) and `common::dsp_common::ProtocolMessagePayload`; its
conflicts are `TransferConflict` (409: 4965 version changed, 4966 flow of another control plane,
4967 flow already open).

## HTTP API

Under `{api}/transfer-agent`, bearer required. Reads are
limited to what the caller's owner scope sees; lists are paged with `limit` and `cursor`.

| Resource | Routes |
|---|---|
| `/transfer-processes` | `GET /`, `POST /`, `POST /batch`, `GET /{id}` |
| `/transfer-messages` | `GET /`, `POST /`, `GET\|DELETE /{id}`, `GET /process/{process_id}` |

A process is returned with its identifiers (`consumerPid`, `providerPid` and others). The gRPC
services in `proto/` mirror both resources.

## Tests

```
cargo test -p transfer_agent
```

`tests/protocols` covers the DSP layer: inbound inputs and eunomia RPC bodies, RDF extraction,
message types, the ACK shape (DSP 9.3.1), idempotency keys and process versions, and the
validation registries. `tests/adapters` runs the DSP routes through the flow over an in-memory
store, and the gRPC services. `tests/services` covers both services by operation, the agreement
resolver and the TCK scenarios. No database is needed; `crates/monolith/tests/dsp/transfer.rs`
runs the DSP and RPC flows between two agents.
