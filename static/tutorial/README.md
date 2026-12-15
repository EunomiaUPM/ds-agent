# Eunomia DS Protocol Tutorial (Management API & RPC)

This folder contains Python Jupyter notebooks demonstrating how to interact with the Eunomia Data Space Agents across both the **Management API (`/api/v1/...`)** and the **RPC Control Plane (`/dsp/current/...` & `/rpc/.well-known/...`)**, as well as the **Dataplane Proxy (`/dataplane/proxy/...`)**.

## Prerequisites

- [Docker](https://docs.docker.com/get-docker/) or the local Authority (`:1500`), Consumer (`:1100`), and Provider (`:1200`) services running.
- [Python 3.10+](https://www.python.org/downloads/) installed.
- [JupyterLab](https://jupyter.org/install) or VS Code with the Jupyter extension.

## Deployment

To start the system with all necessary components (Authority / Heimdall, Consumer, Provider, Vault, Postgres, etc.), use the provided auto-onboarding script from the project root directory:

```bash
# For MacOS/Linux
./scripts/onboarding/auto-onboarding-mini.sh

# For Windows (PowerShell)
./scripts/onboarding/auto-onboarding.ps1
```

## Running the Notebooks

1. Install the required Python dependencies:

```bash
pip install -r requirements.txt
```

2. Start JupyterLab:

```bash
jupyter lab
```

3. Open any of the notebooks in this folder and run the cells sequentially. Each high-level notebook automatically chains its prerequisite setup notebooks via `%run`.

## Notebooks Overview

### 1. Setup & Configuration (`Auth`, `Keystore`, `Catalog`, `Connector`)
- `setup_auth.ipynb`:
  - Checks agent health (`/health`) and starts lightweight local demo HTTP servers (`8081` PULL backend, `8082` PUSH subscription backend, `1112` Consumer PUSH sink) if those ports are not already bound.
  - Manages wallets via the Keystore Management API (`/api/v1/wallet/is-linked`, `/api/v1/wallet/link`, `/api/v1/wallet/info`, `/api/v1/wallet/dids`).
  - Inspects public DID Document and Verifiable Presentation well-known endpoints (`/.well-known/did.json`, `/.well-known/vp.json`).
  - Requests Verifiable Credentials from the Authority (`/api/v1/credentials/request`), checks status (`/api/v1/credentials/requests/{id}`), and lists issued credentials (`/api/v1/credentials`).
  - Exchanges peer-to-peer access tokens (`/api/v1/auth/token`) and queries peer records (`/api/v1/peers`).
- `setup_catalog_policies.ipynb`:
  - Populates the Provider DCAT catalog via `/api/v1/catalog-agent/...` with JSON-LD documents in the catalog context (`https://w3id.org/eunomia/v1/catalog-context.jsonld`): the main Catalog and DataService (`GET /catalogs/main`, `/data-services/main`), a Dataset (`POST /datasets`, placed with `inCatalog`) and Distributions (`POST /distributions`, placed with `ofDataset`; `GET /distributions/dataset/{id}` answers a `@graph`) for both `PULL` (`http+pull`) and `PUSH` (`http+push`), the DSP transfer format kept in `dct:format`.
  - Asks the doctor whether the dataset conforms to DSP, DCAT 3 and DCAT-AP (`GET /datasets/{id}/doctor?deep=true`) and reads the DCAT-AP catalog projection (`GET /api/v1/catalog-agent/catalogs/{id}/profiles/dcat-ap`).
  - Creates a policy template (`POST /api/v1/catalog-agent/policy-templates`) and instantiates it (`/instantiate-odrl-offer`), composes an offer from several templates (`POST /api/v1/catalog-agent/odrl-policies/compose`, parts with `@ref`, `with` and `into`) and attaches ODRL offers to the dataset (`/api/v1/catalog-agent/odrl-policies`, `/api/v1/catalog-agent/odrl-policies/entity/{id}`); each `odrlOffer` is an ODRL `Offer` in W3C's context (`http://www.w3.org/ns/odrl.jsonld`). Offers are compiled when saved: one with terms this release cannot evaluate is refused with `400`.
  - The Consumer fetches the Provider's DSP Catalog, widens its GNAP peer access grant for the dataset (`POST /api/v1/peer-connection/request/{grantId}/access`), and fetches the Dataset through its catalog RPC (`POST /dsp/current/catalog/rpc/setup-catalog-request`, `setup-dataset-request`, eunomia bodies `RpcCatalogRequestMessage` / `RpcDatasetRequestMessage`, answered as an `RpcCatalogResult`).
  - Registers `NO_AUTH` pull and push connector templates (`POST /api/v1/connector/templates`) and their instances on the distributions (`POST /api/v1/connector/instances`, `GET /api/v1/connector/instances/distribution/{id}`), as `ConnectorTemplate` / `ConnectorInstance` in the connector context (`https://w3id.org/eunomia/v1/connector-context.jsonld`).
- `setup_catalog_policies_oauth.ipynb`:
  - Same catalog & ODRL policy workflow as `setup_catalog_policies.ipynb`, plus secret provisioning in the Keystore (`POST/GET/PUT /api/v1/keystore/secrets`) at `/ecostars/api_key`, as a `Secret` in the keystore context (`https://w3id.org/eunomia/v1/keystore-context.jsonld`).
  - Registers a `BEARER_TOKEN` PULL connector template and instance that injects the secret token from Vault when forwarding requests through the dataplane proxy.

- `catalog_import_export.ipynb` (Provider only, no onboarding needed):
  - Reads the Provider's catalog in each profile (`GET /api/v1/catalog-agent/catalogs/{id}/profiles/{dsp|dcat3|dcat-ap}`): a preview cut with `limit` (`X-Total-Count`, `X-Shown-Count`), and downloads with `download=true` in JSON-LD, Turtle, N-Triples or RDF/XML (`format=` or `Accept`).
  - Validates DCAT-AP documents with SEMIC's official DCAT-AP 3.0.1 SHACL shapes and imports them (`POST /api/v1/catalog-agent/catalogs/import`, `dryRun`, `mode=upsert|create`, `target`, `checks`): the SHACL report, a broken document answered `422`, re-imports updating, DCAT 3 in Turtle with `http` IRIs given stable URNs, and the shape groups that need background knowledge.
- `catalog_schemas.ipynb` (Provider only, no onboarding needed):
  - Infers a JSON Schema from sample documents (`POST /api/v1/catalog-agent/schemas/infer`), checks it and the samples against it (`/schemas/validate`) and hosts it as version 1 (`POST /schemas`).
  - Dereferences it at its open URL with no token (`GET /api/v1/catalog-agent/open/schemas/{id}/{version}`, `application/schema+json`, immutable) once attached to a published dataset/distribution.
  - Points a dataset to it with the `schema` term; one distribution inherits it and another overrides it with an external URL, all published as `dct:conformsTo` by the DCAT-AP and DCAT 3 catalog profile projections (`GET /api/v1/catalog-agent/catalogs/{id}/profiles/{profile}`).
  - Publishes version 2, shows that a version in use cannot be deleted (`409`), moves the dataset with `If-Match` and deletes v1; checks an external schema URL (`/schemas/check-url`) and a wrong hosted reference (`400`).
  - Imports the EDACCIT DCAT-AP catalogs of `data/dcat-ap/` and checks them with the doctor.

### 2. Contract Negotiation (DSP Control Plane RPC & Management API)
- `contract_negotiation.ipynb`:
  - Full canonical DSP 2025-1 manual step-by-step Contract Negotiation sequence over `/dsp/current/negotiations/rpc/...` (`setup-request` -> `setup-offer` -> counter `setup-request` -> `setup-acceptance` -> `setup-agreement` -> `setup-verification` -> `setup-finalization`).
  - Inspects `NegotiationProcessView` (`correlation.consumerPid`, `correlation.providerPid`), message history (`/api/v1/negotiation-agent/negotiation-messages/process/{id}`), offers (`/api/v1/negotiation-agent/offers/process/{id}`), and stored ODRL agreements (`/api/v1/negotiation-agent/agreements/process/{id}`, `/api/v1/negotiation-agent/agreements/{id}`) on both Consumer and Provider.
  - Also demonstrates manual termination (`setup-termination`). Callable via `%run ./contract_negotiation.ipynb`.
- `bff_contract_negotiation.ipynb`:
  - Automated single-call Contract Negotiation flows (`POST /dsp/current/negotiations/rpc/request` from Consumer and `POST /dsp/current/negotiations/rpc/offer` from Provider) where the entire state machine executes automatically end-to-end.
  - Queries the resulting `NegotiationProcessView`, messages, offers, and `AgreementView` via `/api/v1/negotiation-agent/...`. Callable via `%run ./bff_contract_negotiation.ipynb`.

### 3. Transfer Process & Dataplane Execution
- `pull_flow.ipynb`:
  - Complete `PULL` data transfer lifecycle over `/dsp/current/transfers/rpc/...` (`setup-request`, `setup-start`, `setup-suspension`, restart, role/shape validation checks, and `setup-termination`).
  - Inspects `TransferProcessView` (`/api/v1/transfer-agent/transfer-processes/{id}`), message trail (`/api/v1/transfer-agent/transfer-messages/process/{id}`), and Dataplane state (`/api/v1/transfer-agent/dataplane/dataplane-processes/transfer-process/{id}`, `/info`, `/logs`, `/events`).
  - Fetches live data through the Consumer's **Dataplane Proxy** (`GET /dataplane/proxy/{consumerDataplaneId}` with its `ingressConfig.HttpListener.token`), verifying `401 Unauthorized` without a token, `200 OK` when `STARTED`, and `403 Forbidden` when `SUSPENDED`.
- `push_flow.ipynb`:
  - Complete `PUSH` data transfer lifecycle over `/dsp/current/transfers/rpc/...` (`setup-request` with Consumer sink `dataAddress`, `setup-start` triggering backend subscription, `setup-suspension` triggering unsubscribe, restart, role validation checks, and `setup-completion`).
  - Simulates backend data emission through `POST /dataplane/proxy/{providerDataplaneId}?ingress_token=...` -> Consumer `/dataplane/proxy/{consumerDataplaneId}` -> Consumer sink (`127.0.0.1:1112`) (verifying `401` without a token and `403` when `SUSPENDED`) and inspects `TransferEvent` and `TransferLog` records on both peers.
- `bff_push_flow.ipynb`:
  - End-to-end `PUSH` data transfer flow driven by an agreement obtained from `bff_contract_negotiation.ipynb` and initiated via the **BFF Auto-Start route** (`POST /dsp/current/transfers/bff-rpc/setup-request`, which sets `"autoStart": true` / `eunomia:autoStart`).
  - Demonstrates how the Provider's `AutoStartWorker` (`transfer-auto-start`) automatically sends `TransferStartMessage` and subscribes to the backend (`REQUESTED -> STARTED`) without a manual `setup-start` call, verified through `/api/v1/transfer-agent/...` and `/dataplane/proxy/...`.

### 4. Policies at Work
- `policies.ipynb`:
  - Governance of a dataset (`GET/PUT/DELETE /api/v1/catalog-agent/governance/{id}`): a participant it does not permit gets `404`.
  - An offer for another participant refused when the negotiation opens (`403 POLICY_DENIED`).
  - An agreement of three uses with `GET` only: a `HEAD` answers `403`, the fourth read `410`, and the agreement ends `FULFILLED`.
  - Revoking an agreement (`PUT /api/v1/negotiation-agent/agreements/{id}`) ends its transfer, and a short one ends `EXPIRED` by itself.
  - What the agent can evaluate (`GET /api/v1/admin/extensions`).
