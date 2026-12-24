# agreement-api

What the agreements offer to other agents: the agreement a transfer runs under, its states and
the notice that one changed. Storage, validity and routes are in
[`agreement-agent`](../../agreement-agent).

## Structure

```
src/
├── facade.rs           AgreementFacadeTrait: what can be asked
├── views.rs            StoredAgreement, HeldAgreement and AgreementState
├── notices/            AgreementNoticesTrait: an agreement changed state
│   └── redis.rs            Between processes, over Redis pub/sub (feature `redis`)
└── remote.rs           AgreementRemoteFacade over the negotiation agent's API (feature `remote`)
tests/
└── entities/           When a stored agreement holds, and its ODRL form
```

| Feature | For whom |
|---|---|
| `remote` | An agent that runs apart from the agreements |
| `redis` | Whoever publishes or hears the notices between processes |
| `sea-orm` | `agreement-agent`, which stores `AgreementState` in a column |

The adapter for one process, `AgreementLocalFacade`, is in `agreement-agent`, which
tests that both answer alike.

## Tests

```
cargo test -p agreement-api
cargo test -p agreement_agent --test adapters
```
