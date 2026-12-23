# auth

The authentication and authorization agent (`auth-agent`). It connects to the participant's Fafnir wallet, resolves and serves DIDs, obtains Verifiable Credentials from authorities over GNAP + OID4VCI, onboards with peer connectors over GNAP + OID4VP 1.0, guards inbound DSP traffic via dataset-scoped GNAP grants, and exposes optional Gaia-X self-attestation / Notary / Compliance / Dispatcher flows.

User authentication is delegated to an external OIDC provider (Keycloak via `ymir_oauth`).

## Structure

```
src/
├── lib.rs           SERVICE_NAME (`auth-agent`)
├── main.rs          AgentCli::<AuthBoot>
├── config/          The `auth` section (`AuthConfig`) and the standalone root (`AuthAgentConfig`)
├── core.rs          AuthCore: wires all capabilities and the token cache
├── modules/         Capability traits (Participant, VcRequester, PeerConnector, PeerToken, ParticipantRecord, SentPresentation, GateKeeper, GateToken, DatasetRegistry, Verifier, GaiaSelfAttester)
├── services/        GNAP gatekeeper and its tokens, peer connector, VC requester, HttpSig callbacks, GNAP signer, Gaia-X self-attester, events
├── types/           Request bodies and views shared by routers, modules and services; Gaia-X forms; token lifetimes
├── data/            Migrations and repositories: ymir's plus `registered_datasets`
├── facades/         In-process adapters (`ParticipantsLocalFacade`, `GrantsLocalFacade`, `RegistryLocalFacade`)
├── http/            Per-capability Axum routers mounted by `AuthRouter`
├── grant_expiry.rs  `GrantExpiryWorker` sweeping expired/stale grants and pending verifications
└── setup/           `AuthModule`, `AuthSeeder`, and standalone bootstrap
tests/
├── modules/         Capability, service, worker, and HTTP router tests over mocked ports
├── entities/        Deserialization tests of the list filters (from ymir-data)
└── support/         Builders, the agent's address, and `Doubles` port harness
```

## Capabilities

| Module | Purpose |
|---|---|
| `ParticipantModule` | Participant registry (`mates`) scoped by caller role/visibility, plus `myself` derived from the active wallet identity |
| `ParticipantRecordModule` | Stores a participant (if new) and a user's relation with it; shared by the flows that end in a known peer or authority |
| `VcRequesterModule` | Requests credentials from authorities over GNAP, verifies counterparty OID4VP challenges (`SentPresentationModule`), and redeems OID4VCI offers |
| `PeerConnectorModule` | Initiates GNAP access grants with peers, follows their answers and presentations, and revokes grants on disconnect |
| `PeerTokenModule` | The tokens held towards peers for the other agents: kept fresh (rotated, renewed) and widened (`PATCH`) when a need is not covered |
| `GateKeeperModule` | Answers HttpSig-bound GNAP requests, continuations and modifications from peers, granting what their presentations cover |
| `GateTokenModule` | The tokens issued to peers: verified and authorized per dataset/catalog for the other agents, rotated and revoked by the peer |
| `DatasetRegistryModule` | The datasets the catalog registers with the gate, and the credentials each asks for |
| `VerifierModule` | Serves signed Request Objects and verifies single-use (`Pending`) OID4VP presentations |
| `GaiaSelfAttesterModule` | Root-only Gaia-X certificate inspection, Notary registration VCs, LegalPerson/Terms self-issuance, Compliance, and Dispatcher flows (mounted only when `legal_person` is configured) |

## Config

The `auth` section (`AuthConfig`): `wallet`, `did`, `request_passing`, and, editable at runtime, `display`
(its `name`, the company, is the nick its peers give it; the GNAP `class_id` is `eunomia-ds-agent`), `requested_vcs` and `legal_person` (with it, Gaia-X
self-attestation and the local issuer). Run on its own (`AuthBoot`), the agent reads `AuthAgentConfig`: the
same flat file as the monolith, `EUNOMIA_DS_AGENT__…` variables on top. Its `class_id` is `eunomia-auth`, and in its image only the service
token gets in ([config/README.md](../../config/README.md#the-auth-agent-on-its-own)). Its certificate and key are read from
the vault (`identity/cert`, `identity/private_key`) at each signed GNAP request.

## In-Process Integration (Monolith)

`AuthModule::local_ports()` provides `AuthPorts` to sibling modules in the monolith:
- `ParticipantsLocalFacade` — participant resolution for `catalog-agent`, `negotiation-agent`, and `transfer-agent`.
- `GrantsLocalFacade` — peer token verification/authorization (`GateTokenModule`) and outbound peer token acquisition (`PeerTokenModule`).
- `RegistryLocalFacade` — incremental dataset registration from `catalog-agent` into the gate's dataset registry (`DatasetRegistryModule`).

## HTTP Surface

Mounted under `{api}` (plus wallet `.well-known` routes at root):

| Prefix | External protocol routes (GNAP / OID4VP) | Internal operator/service routes (OAuth Bearer) |
|---|---|---|
| `/wallet` | `/.well-known/*` (at root) | Wallet DID & credential management (`WalletRouter`) |
| `/mates` | — | `/all`, `/myself`, `/{id}`, `/{id}/relations`, `/batch`, `/` |
| `/vc-request` | `/callback/{id}` | `/beg`, `/all`, `/{id}`, `/{id}/details`, `/oid4vci/{id}`, `/oid4vp/{id}/*` |
| `/gate` | `/access`, `/continue/{id}` (`POST`/`PATCH`), `/token/{id}` (`POST`/`DELETE`) | `/request/all`, `/request/{id}`, `/request/{id}/details`, root-only `/token/verify`, `/token/authorize`, `/registry/datasets` |
| `/peer-connection` | `/callback/{id}` | `/connect`, `/request/all`, `/request/{id}`, `/request/{id}/details`, `/request/{id}/access`, `/oid4vp/{id}*`, `/token/{id}*` |
| `/verifier` | `/request/{state}`, `/verify/{state}` | — |
| `/gaia` | — | Root-only `/notary/certificate`, `/notary`, `/generate`, `/compliance`, `/dispatcher/*` (when enabled) |
| `/docs` | OpenAPI specification | — |

## Tests

```bash
cargo test -p auth
```

Crate tests run offline without Fafnir, Vault, or Postgres. Full SSI onboarding E2E tests live under `crates/monolith/tests/auth/`.
