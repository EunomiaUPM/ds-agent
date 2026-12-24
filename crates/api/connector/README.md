# connector-api

What the connector offers to other agents: a connector instance and the facade to read it.
Templates, their parameters, tables, services and routes are in
[`connector`](../../connector), which only the catalog agent mounts.

## Structure

```
src/
├── facade.rs           ConnectorInstanceFacadeTrait: what can be asked
├── remote.rs           ConnectorInstanceRemoteFacade over the catalog agent's API (feature `remote`)
├── transfer_guard.rs   ActiveTransferGuard: whether transfers under way use an instance
└── views/              What crosses agents
    ├── instance.rs         ConnectorInstanceDto and ConnectorMetadata
    ├── auth/               AuthenticationConfig: none, basic, bearer, API key, OAuth 2.0
    ├── interaction/        InteractionConfig: PULL (dataAccess) or PUSH (subscribe/unsubscribe),
    │                       with lifetime, maxRetries and policyCacheTtlSecs
    ├── protocol/           ProtocolSpec: HTTP or Kafka
    ├── secret.rs           SecretString and SecretSource
    └── template_value.rs   Lists and maps that may still be one placeholder
tests/
└── entities/           Interactions, Kafka specs and secrets
```

The adapter for one process, `ConnectorInstanceLocalFacade`, is in `connector`: both answer alike
(`crates/connector/tests/adapters`).

## Tests

```
cargo test -p connector-api
```
