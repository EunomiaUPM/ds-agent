# connector-api

The contract of the connector: what the data plane and transfer need to use a connector instance,
without its tables, services or routes. Those are in [`connector`](../connector), which only the
catalog agent mounts.

## Structure

```
src/
├── lib.rs              Re-exports the entities and the facades
├── entities/
│   ├── connector_template/  ConnectorTemplateDto and ConnectorMetadata
│   ├── connector_instance/  ConnectorInstantiationDto (request) and ConnectorInstanceDto (resolved)
│   ├── auth_config/         AuthenticationConfig: none, basic, bearer, API key, OAuth 2.0
│   ├── interaction/         InteractionConfig: PULL (dataAccess) or PUSH (subscribe/unsubscribe),
│   │                        with lifetime (INFINITE | FINITE), optional maxRetries and policyCacheTtlSecs
│   ├── resource/            ProtocolSpec: HTTP or Kafka
│   ├── common/              SecretString and SecretSource
│   ├── parameters/          Placeholder extraction, validation and resolution
│   └── policy_decision.rs   PolicyDecisionPayload: the event of a policy decision, also the dataplane's
└── facades/
    ├── mod.rs               ConnectorInstanceFacadeTrait
    ├── remote.rs            ConnectorInstanceRemoteFacade: the instances over the catalog agent's API;
    │                        ActiveTransferRemoteGuard: the transfers using one, over the transfer agent's
    └── transfer_guard.rs    ActiveTransferGuard: whether transfers under way use an instance
tests/
└── entities/                Parameter extraction, validation and resolution, secrets and Kafka
```

## Tests

```
cargo test -p connector-api
```
