# dataplane

Data plane of the transfer agent. For each transfer process it keeps a dataplane process, moves
it through its states when the control plane sends a command, and relays the data through an
HTTP proxy with the back end's credentials.

The crate has no binary. The transfer agent registers it and drives it in-process through
`DataplaneManager`; there is no remote control protocol between them. It reads connector
instances from the catalog agent and credentials from the keystore.

## Structure

```
src/
├── lib.rs           Re-exports DataplaneManager, the commands, DataplaneSignal, DataplaneAddress and the migrations
├── signals.rs       Bounded mpsc DataplaneSignal channel (Completed / UsesExhausted / Failed) back to transfer-agent
├── entities/        Dataplane processes, their logs and events, list filters, and what the bus carries:
│                    `DataplaneStatePayload`, `DataAccessPayload`, `ObligationExecutionPayload`
│                    (policy decisions are in `common-dsp`)
├── services/        Processes (L1 + optional L2 cache), logs, stored events, `events/` (`DataplaneEvents`) and
│                    `connector_uses/`: what the connector hears of the transfers
├── workers/         `KafkaRecovery`, `ProxyAuditWorker` and `ConnectorReleases`
├── engine/
│   ├── runtime_parameters/  RuntimeParametersResolver: fills the `{{__RUNTIME_*__}}` placeholders of an
│   │                        instance at each transfer (jq, `KeystoreLookup`, ingress URL)
│   ├── dataplane_manager/   DataplaneManager, commands, context, per-role handlers, proxy and
│   │                        runtime types (DeliveryPolicy), driver factory
│   └── dataplane_drivers/   Authenticators, proxy configurators, pub/sub subscribers,
│                            KeystoreClientImpl
├── proxy/
│   ├── gate/        Decoupled XACML PEP (`DataAccessGate`, `TransferPolicyPortTrait`)
│   ├── tracker/     `DeliveryTracker` (`DeliveryTrackerBackendTrait`: PostgreSQL, Redis, in-memory)
│   ├── http/        `HttpDataProxy` (ingress auth, anti-SSRF, FINITE/maxRetries, PEP admission)
│   └── audit.rs     `ProxyAuditSender`: the queue `ProxyAuditWorker` writes in batches
├── relay/
│   ├── lease/       `KafkaLeaseManager` (`LeaseBackendTrait`: PostgreSQL, Redis, in-memory)
│   └── ...          `RdkafkaConsumerFactory`, `KafkaRelayWorker`, `KafkaRelaySupervisor`
├── cache/           `L1DataplaneTransferCache` over ymir-cache's entity cache (`cache.backend: none | memory | redis`)
├── config/          `ProxyConfig` (`proxy` section, editable at runtime) and `DataplaneSettings`
├── data/            Repository traits, SeaORM repositories and migrations
├── http/            Control API: processes, logs and events
├── errors/          DataplaneError
└── setup/           How it is built: DataplanePorts, AppContext, DataplaneModule and its doors, AdminModule
                     (control API) and ProxyModule (data proxy)
tests/
├── engine/          Authenticators, proxy, handlers per role and mode, strategy, manager
├── services/        Process, log and event services: tenant isolation and roles
└── support/         Contexts per auth config and shared mocks
```

## Processes and commands

A dataplane process belongs to one transfer process and one tenant. It records its role
(`Provider` or `Consumer`), interaction mode (`Pull` or `Push`), state, connector instance (provider
only), ingress and egress configuration, and `flow_control`, the runtime state of its driver.

The transfer agent calls `DataplaneManager::execute_command(DataplaneCommand)`:

| Command | Effect |
|---|---|
| `SetInit(AsProvider \| AsConsumer)` | Creates the process (`Init` + `Ok` on `ConsumerPull`; walks `Configuring -> Auth -> Ready` + `OkWithAddress` on the other three) |
| `SetConfiguring((continuation, address))` | `ConsumerPull` only: configures proxy with the provider's address and walks through `Started` (`Ok`) |
| `GetAssociated(continuation)` | Returns the process's ingress `DataplaneAddress` without changing state |
| `SetStarted`, `SetStopped` | `Pull` only (`ConsumerPull` accepts `SetStarted` only from `Stopped`); rejected on `Push` |
| `SetSubscribing`, `SetUnsubscribing` | `Push` only: subscribes or unsubscribes via driver (`NoOpPubSubscriber` on consumer, `HttpPubSubscriber` on provider), then `Started` or `Stopped`; rejected on `Pull` |
| `SetTerminating` | Unsubscribes active `Push` transfers (`Unsubscribing -> Stopped`), moves to `Terminated`, and deletes runtime secrets |

The answer is `Ok`, or `OkWithAddress(DataplaneAddress)` when the peer needs an address: the
control plane puts it in the DSP `DataAddress` (`endpointType`, `endpoint`, and the
`authType` and `authorization` endpoint properties). A failed subscribe or unsubscribe
terminates the process.

## Connectors in use

A provider process tells the connector that it uses its instance before it starts, and that it no
longer does when it ends (`ConnectorUsesService`, over `connector_api`). If the connector does not
hear the start, the transfer does not start. `dataplane_connector_uses` keeps every use until the
connector hears that it ended: `ConnectorReleases` tells it again every 10 seconds.

## Drivers

The driver factory picks three parts per process from its role, mode and connector instance:

| Part | Provider | Consumer |
|---|---|---|
| Authenticator | From the connector's `authentication`: none, basic (HTTP Basic / Kafka SASL `PLAIN` & `SCRAM-SHA-*`), bearer / OAuth 2.0 (HTTP Bearer / Kafka `OAUTHBEARER`), API key | None |
| Proxy configurator | HTTP pull, HTTP push, or Kafka push (`KafkaProviderPushConfigurator`) | HTTP pull or push |
| Subscriber | Push over HTTP (`HttpPubSubscriber`) or Kafka (`KafkaPubSubscriber`) | Push: no-op |

Every HTTP process gets an ingress at `/dataplane/proxy/{dataplane_id}` on the agent's HTTP host (`KafkaProviderPushConfigurator` sets `ingress: None` because the dataplane actively consumes from the Kafka cluster rather than exposing a webhook listener).
The egress depends on the case:

| Case | Egress |
|---|---|
| Provider pull | The connector's `urlTemplate`, with the connector's credentials |
| Provider push (HTTP) | The consumer's address; the back end pushes to the provider's ingress |
| Provider push (Kafka) | The consumer's `DataAddress` sink; `KafkaRelayWorker` consumes from Kafka and POSTs records directly to the consumer sink |
| Consumer pull | The provider's address and token |
| Consumer push | The consumer's sink address, required |

The authenticator resolves the connector's credentials, reading keystore entries of the
process's tenant through `KeystoreClientImpl`. OAuth 2.0 access and refresh tokens are written
to the secret store under `/runtime/{id}/…` and replaced by placeholders in `flow_control`;
static credentials are kept as resolved.

## Data proxy

`ANY /dataplane/proxy/{dataplane_id}[/{path}]` forwards the request to the process's egress:

- Per-transfer capability tokens are minted when configuring `HttpListener` ingress (carried in
  `DataAddress` as `Bearer <token>` for `Pull`/peer push hops and embedded as `?ingress_token=…`
  in `{{__RUNTIME_INGRESS__}}` for backend webhook callbacks). Missing tokens return `401` and
  invalid tokens return `403`; `ingress_token` and inbound `Authorization` are stripped before
  forwarding upstream.
- Only processes in `Started` are served; any other state answers `403`.
- Egress targets are checked against SSRF rules: non-HTTP(S) schemes, loopback, RFC1918 private
  networks, link-local/cloud metadata (`169.254.169.254`) and `.localhost`/`.internal` domains are
  blocked (`403`) unless `proxy.allow_private_egress: true` is explicitly enabled for local/Docker
  development.
- Outbound credentials come from `flow_control.auth` on `(Provider, Pull)` and strictly from the
  peer/sink `egress` configuration on all other combinations, preventing provider backend secrets
  from leaking to consumer sinks.
- Ingress rejections keep their plain-text responses. Proxy errors carry JSON with
  `x-eunomia-error-code`. A private origin's `401` or `403` on provider pull becomes
  `502 PROVIDER_ORIGIN_AUTH_ERROR` so the consumer can distinguish it from a rejected
  capability. The proxy masks private response bodies.
- Bodies are limited to 2 MiB; the upstream connection times out after 10 s and the exchange
  after 30 s.
- `FINITE` transfers reserve a single atomic delivery slot via `DeliveryTracker` (PostgreSQL
  `dataplane_delivery_state` in production, plus Redis and synchronous in-memory backends), answer
  `410 Gone` once consumed, and emit `DataplaneSignal::Completed` after full response streaming
  (`Content-Length` or `EOF`) on `Pull` or `2xx` sink acknowledgement on `Push`. Permanent upstream
  auth/sink/config errors or consecutive transient `5xx`/network failures exceeding `maxRetries`
  emit `DataplaneSignal::Failed`, whereas caller ingress errors (`400`/`401`/`403`) and functional
  `4xx` responses on `INFINITE` transfers never emit `Failed` (anti-DoS).
- Provider-side HTTP Pull/Push requests and Kafka Push deliveries pass through `DataAccessGate` (the
  XACML PEP) before touching upstream backends or consumer sinks.

## Policy Enforcement Point (XACML)

`DataAccessGate` has zero compile-time dependency on `policy-engine`, `policy-store`,
`agreement-agent`, or `transfer-agent`; it operates strictly over three ports of
`DataplanePorts::access`, which is mandatory:

1. **`TransferPolicyPortTrait` (PRP + `runtime_state`):** Resolves the precompiled
   `CompiledPolicyGroup` of a transfer process and performs single-query atomic `reserve_use` /
   `refund_use` mutations when `group.uses_state("uses")` is true. Stateless policies make zero DB
   writes; exhausted `odrl:count` agreements answer `410 Gone` and emit
   `DataplaneSignal::UsesExhausted`; upstream `5xx` delivery failures refund the reserved use.
2. **`CachedCredentialSource` (Identity PIP):** Queried **only** when
   `group.requires_credentials()` is true (`eunomia:credentialType` or `ovc:constraint`).
3. **`PolicyDecisionPointTrait` (PDP):** Evaluates the group's compiled plans at `PolicyPhase::DataAccess`,
   lazily invoking any external gRPC PIPs (`extensions.grpc`).

L1 caching cascades from `proxy.policy_cache_ttl_secs` (`10 s` default, at most 3600) down to the connector
interaction's `policyCacheTtlSecs` override stamped into `DeliveryPolicy` (`0` disables L1 caching).
- Each request is recorded as a transfer event of the process with sensitive query parameters and
  credentials redacted.

The proxy's HTTP client verifies upstream TLS certificates by default
(`proxy.accept_invalid_certs: false`).

## Kafka PUSH relay

When a provider `PUSH` connector declares `"protocol": "KAFKA"`, `KafkaPubSubscriber` drives
`KafkaRelaySupervisor` instead of exposing an HTTP webhook listener:

- `SetSubscribing` runs a 5 s broker/topic metadata preflight (`RdkafkaConsumerFactory::preflight`)
  and spawns a supervised `KafkaRelayWorker` task.
- Each worker acquires and renews (`10 s` tick, `45 s` TTL) a distributed lease via
  `KafkaLeaseManager` backed by PostgreSQL (`dataplane_kafka_leases`, using `NOW()` on the DB server
  to prevent replica clock-skew split-brain, with Redis and in-memory backends also available).
- Records are consumed with `enable.auto.commit=false` and `enable.auto.offset.store=false` (consumer
  group `ds-{dataplane_id}` by default), forwarded as `HTTP POST` requests to the consumer's
  `DataAddress` sink (checked against the same SSRF rules and authenticated with the consumer's
  `DataAddress` capability token, never leaking provider SASL secrets) alongside `X-Kafka-Topic`,
  `X-Kafka-Partition`, `X-Kafka-Offset`, `X-Kafka-Timestamp`, and `X-Kafka-Key` headers, and logged
  as `TransferEvent` entries.
- Offsets (`offset + 1`) are committed manually only after a `2xx` sink response. `FINITE` transfers
  emit `DataplaneSignal::Completed` after committing the first delivered record; permanent auth/sink
  errors or consecutive transient errors exceeding `maxRetries` emit `DataplaneSignal::Failed`.
- `SetUnsubscribing` / `SetTerminating` cancels the worker and releases its lease immediately.
- `KafkaRecovery` (a `PeriodicWorker` of `DataplaneModule::workers()`) sweeps
  `Started` provider `PUSH` Kafka transfers every `5 s` to re-adopt orphaned relays after restarts
  or replica failovers.

## Setup

`DataplaneModule` implements `AgentModuleTrait`:

- `DataplaneModule::compose(settings, root, events, ports)` builds the services and the manager.
  `DataplaneSettings` has the address, the cache and `proxy`, a `Live<ProxyConfig>`: retries and the policy TTL are read at each transfer,
  so a change through the keystore's config sections takes effect without restarting. Redis is
  **100% optional**: with `cache.backend: none`, the module runs over the L1 and PostgreSQL
  coordination tables without opening any Redis connection; with `redis` (credentials from the
  vault), Redis acts solely as a read-through L2 cache.
- `DataplanePorts` is what the transfer agent gives it, every field mandatory: the connector
  instances, where to signal how each transfer goes, the bindings, the access control and the
  keystore.
- `local_manager()` returns the manager the transfer agent drives.
- `migrations()` creates `dataplane_transfers`, `dataplane_fields`, `dataplane_transfer_logs`,
  `transfer_events`, `dataplane_delivery_state`, and `dataplane_kafka_leases` (and drops the legacy
  `dataplane_agreement_uses` table).

The module mounts the control API under `{api}/transfer-agent/dataplane` behind the token
validator, and the proxy at `/dataplane/proxy` outside it.

## HTTP API

Under `{api}/transfer-agent/dataplane`, bearer required. Reads are limited to the caller's
tenant.

| Method | Path | Response |
|---|---|---|
| GET | `/dataplane-processes` | 200, page of processes |
| POST | `/dataplane-processes` | 201, the process |
| POST | `/dataplane-processes/batch` | 200, the processes with the given ids |
| GET | `/dataplane-processes/{id}` | 200, the process; 404 if missing |
| PUT | `/dataplane-processes/{id}` | 200, the process |
| DELETE | `/dataplane-processes/{id}` | 204 |
| GET | `/dataplane-processes/{id}/info` | 200, `{ id, interaction_mode, ingress_url }`; `ingress_url` only for pull |
| GET | `/dataplane-processes/transfer-process/{transfer_process_id}` | 200, the process of that transfer |
| GET | `/dataplane-processes/{id}/logs` | 200, its logs |
| GET | `/dataplane-processes/{id}/events` | 200, its transfer events |
| GET | `/transfer-events/{event_id}` | 200, the event |

## Tests

```
cargo test -p dataplane
```

`tests/engine` covers each authenticator, the proxy's credentials as headers and query
parameters, the handlers of each role and mode step by step, the strategy choice, and the
manager executing init and continuation commands. `tests/services` covers tenant isolation and
roles in the three services. Services and the connector facade are mocked; no database or
Redis is needed. The SeaORM repositories, the Redis cache and the HTTP routers have no tests
yet.
