# connector-api

What the connector offers to other agents: a connector instance, the facade to read it and
where a transfer says that it uses one.
Templates, their parameters, tables, services and routes are in
[`connector`](../../connector), which only the catalog agent mounts.

## Structure

```
src/
├── facade.rs           ConnectorInstanceFacadeTrait: read an instance, and say who uses it
├── remote.rs           ConnectorInstanceRemoteFacade over the catalog agent's API (feature `remote`)
└── views/              What crosses agents
    ├── instance.rs         ConnectorInstanceDto and ConnectorMetadata
    ├── auth/               AuthenticationConfig: none, basic, bearer, API key, OAuth 2.0
    ├── interaction/        InteractionConfig: PULL (dataAccess) or PUSH (subscribe/unsubscribe),
    │                       with lifetime, maxRetries and policyCacheTtlSecs
    ├── protocol/           ProtocolSpec: HTTP or Kafka
    ├── secret.rs           SecretString and SecretSource
    └── template_value.rs   Lists and maps that may still be one placeholder
tests/
└── entities/           Kafka specs and secrets
```

Only data and what both sides need lives here. What a template must respect is in `connector`
(`entities/connector_template/rules.rs`); how secrets are read and Kafka options are written for
`librdkafka` is in `dataplane`.

The adapter for one process, `ConnectorInstanceLocalFacade`, is in `connector`: both answer alike
(`crates/connector/tests/adapters`).

## Tests

```
cargo test -p connector-api
```
