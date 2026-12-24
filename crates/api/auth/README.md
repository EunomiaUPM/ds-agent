# auth-api

What auth offers to other agents: the participants a user sees, the GNAP tokens with the peers and
the registry of published datasets. Wallets, onboarding, storage and routes are in
[`auth`](../../auth).

## Structure

```
src/
├── ports.rs                AuthPorts: the three ports together, as an agent takes them
├── participants/           ParticipantsFacadeTrait
├── grants/                 GrantsFacadeTrait, VerifiedPeer, PeerToken and the bodies of its API
├── registry/               RegistryFacadeTrait
└── registered_dataset.rs   A published dataset; the row of auth too (feature `sea-orm`)
```

| Feature | For whom |
|---|---|
| `remote` | An agent that runs apart from auth: the three `*RemoteFacade` over its API |
| `sea-orm` | `auth`, which stores `registered_datasets` |

The adapters for one process are in `auth` (`src/facades`). The doors of a request and the call that
carries a peer token are in [`common-access`](../../common/access).

## Tests

```
cargo test -p auth --test modules
```
