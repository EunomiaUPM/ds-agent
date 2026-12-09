# auth

The SSI authentication and authorization agent (`ssi-auth-agent`). It connects to the participant's Fafnir wallet, resolves and serves DIDs, obtains Verifiable Credentials from authorities over GNAP + OID4VCI, onboards with peer connectors over GNAP + OID4VP (`Draft20` and `V1_0`), guards inbound DSP traffic via dataset-scoped GNAP grants, and exposes optional Gaia-X self-attestation / Notary / Compliance / Dispatcher flows.

User authentication is delegated to an external OIDC provider (Keycloak via `ymir_oauth`).

## Structure

```
src/
├── lib.rs           SERVICE_NAME (`ssi-auth-agent`)
├── main.rs          AgentCli::<AuthBoot>
├── core/            AuthCore: wires all capabilities and shared L1 token cache
├── modules/         Capability traits (Participant, VcRequester, PeerConnector, SentPresentation, GateKeeper, Verifier, GaiaSelfAttester)
├── services/        GNAP gatekeeper, peer connector, VC requester, HttpSig callbacks, Gaia-X self-attester
├── entities/        Participant, sent-grant, and received-grant filters
├── types/           Request/response payloads, token lifetimes, and canonical auth events
├── data/            SeaORM migrations and repository factory over ymir-data
├── facades/         In-process adapters (`MatesLocalFacade`, `GrantsLocalFacade`, `RegistryLocalFacade`)
├── http/            Per-capability Axum routers mounted by `AuthRouter`
├── workers/         `GrantExpiryWorker` sweeping expired/stale grants and pending verifications
└── setup/           `AuthModule`, `SelfParticipantOnboarder`, and standalone bootstrap
tests/
├── modules/         Capability, service, worker, and HTTP router tests over mocked ports
├── entities/        Filter and status deserialization tests
└── support/         Builders, config fixtures, and `Doubles` port harness
```

## Capabilities

| Module | Purpose |
|---|---|
| `ParticipantModule` | Participant registry (`mates`) scoped by caller role/visibility, plus `myself` derived from the active wallet identity |
| `VcRequesterModule` | Requests credentials from authorities over GNAP, verifies counterparty OID4VP challenges (`SentPresentationModule`), and redeems OID4VCI offers |
| `PeerConnectorModule` | Initiates GNAP access grants, widens access (`PATCH`), rotates/renews tokens, and revokes grants on disconnect |
| `GateKeeperModule` | Validates HttpSig-bound GNAP requests/continuations/modifications/rotations/revocations and authorizes peer tokens per dataset/catalog |
| `VerifierModule` | Serves Presentation Definitions / signed Request Objects and verifies single-use (`Pending`) OID4VP presentations |
| `GaiaSelfAttesterModule` | Root-only Gaia-X certificate inspection, Notary registration VCs, LegalPerson/Terms self-issuance, Compliance, and Dispatcher flows (mounted only when `gaia_config` is configured) |

## In-Process Integration (Monolith)

`AuthModule::local_ports()` provides `AuthPorts` to sibling modules in the monolith:
- `MatesLocalFacade` — participant resolution for `catalog-agent`, `negotiation-agent`, and `transfer-agent`.
- `GrantsLocalFacade` — peer token verification/authorization (`GateKeeperModule`) and outbound peer token acquisition (`PeerConnectorModule`).
- `RegistryLocalFacade` — incremental dataset registration from `catalog-agent` into the gatekeeper's dataset requirement registry.

## HTTP Surface

Mounted under `{api}` (plus wallet `.well-known` routes at root):

| Prefix | External protocol routes (GNAP / OID4VP) | Internal operator/service routes (OAuth Bearer) |
|---|---|---|
| `/wallet` | `/.well-known/*` (at root) | Wallet DID & credential management (`WalletRouter`) |
| `/mates` | — | `/all`, `/myself`, `/{id}`, `/{id}/relations`, `/batch`, `/` |
| `/vc-request` | `/callback/{id}` | `/beg`, `/all`, `/{id}`, `/{id}/details`, `/oid4vci/{id}`, `/oid4vp/{id}/*` |
| `/gate` | `/access`, `/continue/{id}` (`POST`/`PATCH`), `/token/{id}` (`POST`/`DELETE`) | `/request/all`, `/request/{id}`, `/request/{id}/details`, root-only `/token/verify`, `/token/authorize`, `/registry/datasets` |
| `/peer-connection` | `/callback/{id}` | `/connect`, `/request/all`, `/request/{id}`, `/request/{id}/details`, `/request/{id}/access`, `/oid4vp/{id}*`, `/token/{id}*` |
| `/verifier` | `/pd/{state}`, `/request/{state}`, `/verify/{state}` | — |
| `/gaia` | — | Root-only `/notary/certificate`, `/notary`, `/generate`, `/compliance`, `/dispatcher/*` (when enabled) |
| `/docs` | OpenAPI specification | — |

## Tests

```bash
cargo test -p auth
```

Crate tests run offline without Fafnir, Vault, or Postgres. Full SSI onboarding E2E tests live under `crates/monolith/tests/auth/`.
