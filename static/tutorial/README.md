# DS-Agent Tutorial: Every Flow Explained Simply

This folder contains **10 step-by-step Jupyter notebooks** (plus **4 annexes**) that walk through an entire dataspace from scratch using plain Python `requests`.

If you are new to the Dataspace Protocol (**DSP 2025-1**), **GNAP**, **ODRL**, or **XACML**, read this guide first—it explains **who does what, why each step exists, and what happens behind the scenes**.

---

## 1. Who Is Who on Your Machine?

When you run the tutorial locally, six small HTTP ports are involved: **three dataspace services** and **three tiny mock servers** (started automatically by `./run.sh` via [`mock_backend.py`](mock_backend.py)) that pretend to be real company backends.

| Service | Port | Think of it as... | What it does |
|---|---|---|---|
| **Authority (Heimdall)** | `:1500` | The passport office | Verifies participants and issues `DataSpaceParticipant` Verifiable Credentials |
| **Provider Agent** | `:1200` | A hotel chain sharing data | Publishes a catalog, signs contracts, enforces policies, and proxies its backends |
| **Consumer Agent** | `:1100` | An analytics app | Browses catalogs, signs contracts, and reads or receives data |
| **Mock PULL Backend** | `:8081` | Provider's private REST API | Returns hotel energy readings; protected by an API key the Consumer never sees |
| **Mock PUSH Backend** | `:8082` | Provider's event generator | Accepts webhook subscriptions (`/subscribe`, `/unsubscribe`) and emits waste events |
| **Mock Consumer Sink** | `:1112` | Consumer's webhook inbox | Receives pushed JSON events delivered by the dataspace |

---

## 2. The Three URL Families (So You Never Get Lost)

Every request in the notebooks hits one of three URL prefixes. Knowing which is which makes every cell obvious:

1. **`/api/v1/...` — Management API (you talking to *your own* agent)**
   - Used by an operator or admin UI to configure local state: link a wallet, create a dataset, attach an ODRL offer, register a connector, inspect agreements, or revoke one.
2. **`/dsp/current/.../rpc/...` — Control-Plane RPC (telling *your* agent to talk DSP to a peer)**
   - You **never** craft raw peer-to-peer DSP HTTP calls with peer tokens by hand. Instead, you tell *your* agent (e.g. `POST http://127.0.0.1:1100/dsp/current/negotiations/rpc/setup-request-init`), and your agent sends the standard DSP 2025-1 message to the peer using its GNAP token.
3. **`/dataplane/proxy/{dataplaneId}` — Data Plane (where the actual data moves)**
   - Once a contract is `ACTIVE` and a transfer is `STARTED`, data flows through the dataplane proxies—never through the catalog or negotiation APIs.

---

## 3. All Flows Explained Step by Step

```mermaid
flowchart LR
    subgraph Provider [Provider :1200]
        S2["2 · Catalog"] --> S3["3 · Offers"]
        S2 --> S4["4 · Connectors"]
    end
    S1["1 · Onboarding"] --> S2
    S3 --> S5["5 · Discovery + Grant"]
    S4 --> S5
    S5 --> S6["6 · Negotiation"]
    S6 --> S7["7 · PULL Transfer"]
    S6 --> S8["8 · PUSH Transfer"]
    S5 --> S9["9 · Governance"]
    S5 --> S10["10 · Dataplane PEP"]
```

---

### Flow 1 · Identity, Credentials, and GNAP Grants ([`01_onboarding`](01_onboarding.ipynb) & [`05_discovery`](05_discovery.ipynb))

**The problem:** Two connectors on the internet cannot trust each other or read private datasets without knowing who the other party is and what they are allowed to touch.

**How it works:**
1. **Wallets & DIDs (`Step 1.3–1.4`)**: Each agent links its wallet (`/api/v1/wallet/link`), generating cryptographic keys and publishing its decentralized identifier (`did:jwk:...`) at `/.well-known/did.json`.
2. **Membership Badge (`Step 1.5`)**: Both Consumer and Provider ask Heimdall (`/api/v1/vc-request/beg`) for a `DataSpaceParticipant` Verifiable Credential.
3. **Mutual Handshake (`Step 1.6–1.7`)**:
   - Consumer connects to Provider's Gatekeeper (`/api/v1/peer-connection/connect` → Provider `/api/v1/gate/access`), presents its credential over OID4VP, and gets back an **approved GNAP grant + access token**.
   - Provider does the exact same thing towards Consumer (because DSP is asynchronous: Provider needs a token to call Consumer back with counter-offers, agreements, and transfer starts!).
4. **Why Step 5 gets `403` at first, and how Grant Widening works (`Step 5.3`)**:
   - The initial onboarding grant only covers **browsing the catalog** (`gnap4ds/catalog`).
   - When the Consumer tries to fetch a specific dataset by ID (`setup-dataset-request`), **reading never widens a grant behind your back**—it returns **`403 Forbidden`**.
   - The Consumer explicitly asks to widen its grant (`POST /api/v1/peer-connection/request/{grantId}/access` with `{"dataset": dataset_id}`). Once approved (`gnap4ds/dataset`), both `setup-dataset-request` and contract negotiation on that dataset are authorized.

---

### Flow 2 · Publishing Data Without Leaking Secrets ([`02_catalog`](02_catalog.ipynb), [`03_offers`](03_offers.ipynb), [`04_connectors`](04_connectors.ipynb))

Publishing a dataset on the Provider is split into **three clean pieces** so public metadata, legal/technical rules, and backend passwords never mix:

1. **What you share — Catalog (`Step 2`)**:
   - You create a `Dataset` and two `Distributions`: one with `format: "http+pull"` (read on demand) and one with `format: "http+push"` (event stream).
   - You can toggle `draft` vs `published` (`/draft`, `/publish`): drafts stay invisible to peers.
   - Notice: **no backend URL (`:8081`) and no API key appear anywhere in the catalog!**
2. **Under what rules — ODRL Offers & Commitments (`Step 3`)**:
   - An **Offer** says what a Consumer may do with the data (`action: "use"`).
   - **Technical constraints** (`count < 1000`, `dateTime <= 2030`, `eunomia:sinceAgreement <= P30D`, `eunomia:participant`) are **compiled and checked when saved**. If you write a technical condition the connector cannot evaluate (like an unknown operand `purpose`, or a Gaia-X `ovc:constraint` when no credential claim provider is wired), the API rejects it immediately with **`400`** (`POLICY_TERM_NOT_IN_VOCABULARY` / `POLICY_OPERAND_UNAVAILABLE`) so you never publish a rule nobody enforces.
   - **Ethical / declarative commitments** (`odrl-ethics`, e.g. `eth:auditAlgorithm` or `eth:anonymize`): human or legal promises that no software engine can check automatically. They are allowed **only** inside `obligation` or `prohibition` (never inside `permission`, which fails with `POLICY_TERM_DECLARATIVE`). They travel in the signed contract and are recorded in `commitments`.
   - **Catalog inheritance (`Step 3.7`)**: offers and clauses placed on a parent catalog automatically flow down to every dataset inside it.
3. **Where the data really lives — Keystore & Connectors (`Step 4`)**:
   - You save the upstream API key (`/ecostars/api_key`) in the Provider's **Keystore** (`/api/v1/keystore/secrets`).
   - You bind a **PULL connector** to the `http+pull` distribution (pointing to `http://127.0.0.1:8081` and referencing `{{__RUNTIME_SECRET_{/ecostars/api_key}__}}`) and a **PUSH connector** to the `http+push` distribution (pointing to `http://127.0.0.1:8082/subscriptions/...`).
   - Optional `policyCacheTtlSecs` overrides how long (`10s` by default) the dataplane caches the agreement's policy state in memory.

---

### Flow 3 · Negotiating a Contract & Persisting the Compiled Plan ([`06_negotiation`](06_negotiation.ipynb) & [`A3`](A3_negotiation_patterns.ipynb))

**The problem:** Discovering an offer in a catalog does not give anyone access to data. Both sides must agree on the exact terms and sign an immutable `Agreement`.

**How it works:**
1. **Haggling over DSP (`Step 6.2–6.6`)**:
   - Consumer opens with the catalog's offer (`setup-request-init` → `REQUESTED`).
   - Provider counter-offers 100 uses + `eth:auditAlgorithm` (`setup-offer` → `OFFERED`).
   - Consumer counter-requests 500 uses (`setup-request` → `REQUESTED`).
   - Provider confirms 500 uses (`setup-offer` → `OFFERED`), Consumer accepts (`ACCEPTED`), Provider signs the agreement (`AGREED`), Consumer verifies (`VERIFIED`), and Provider finalizes (`FINALIZED`).
   - *(Tip: on the wire DSP uses `consumerPid` and `providerPid`; in your RPC calls you pass your own local `urn:negotiation-process:...` in `@id`.)*
   - *[Annex A3](A3_negotiation_patterns.ipynb) shows the shorter paths: agreeing directly without counter-offers, Provider making the first move (`setup-offer-init`), and cancelling (`setup-termination`).*
2. **Persisting the `CompiledPolicyGroup` (`Step 6.7`)**:
   - The moment the agreement becomes `ACTIVE`, the Provider compiles its ODRL once and stores a serializable **`CompiledPolicyGroup`** in PostgreSQL (`compiled_policy_groups` + `compiled_policies`), visible at `GET /api/v1/negotiation-agent/agreements/{id}/compiled-group`.
   - That row also holds `runtimeState` (e.g. `{"uses": 0, "usage_limit": 500}`) and `commitments`. From this point on, **the dataplane evaluates the compiled plan directly—it never parses JSON-LD on live data traffic**.

---

### Flow 4 · Moving Data: `PULL`, `FINITE PULL`, and `PUSH` ([`07_pull_transfer`](07_pull_transfer.ipynb), [`08_push_transfer`](08_push_transfer.ipynb), [`A4`](A4_finite_pull_transfer.ipynb))

Once an agreement exists, you open a **Transfer Process** naming `agreementId` and the `format` you want:

#### A. Continuous `HTTP PULL` (`Step 7`)

```text
You (notebook)
  │  GET /dataplane/proxy/{consumerDpId}  (Bearer: Consumer listener token)
  ▼
Consumer Dataplane (:1100)
  │  Forwards request with DSP transfer capability token
  ▼
Provider Dataplane (:1200)
  ├─ 1. Verifies DSP transfer token (no token = 401; suspended = 403)
  ├─ 2. Runs XACML PEP (reserves 1 use in Postgres + checks compiled policy)
  └─ 3. Injects Bearer secret from Keystore (/ecostars/api_key)
  ▼
Real Backend (:8081)  ──► returns JSON records back through the same chain
```

- **Pause & Resume (`Step 7.5`)**: `setup-suspension` pauses the dataplane (`403` on reads, spending 0 policy uses); `setup-start` resumes it (`200`).
- **Terminate (`Step 7.7`)**: `setup-termination` closes that transfer permanently while keeping the agreement `ACTIVE` for future transfers.

#### B. Single-Shot `FINITE` PULL (`Annex A4`)

- If the connector template sets `"lifetime": "FINITE"`, the transfer is meant for a **single file/snapshot download**.
- As soon as the first `GET` finishes (`200 OK`), the Provider records completion in PostgreSQL (`dataplane_delivery_state`) and **automatically sends `TransferCompletionMessage`** over DSP. Both Provider and Consumer move to `COMPLETED` on their own, and any second `GET` is rejected.

#### C. `HTTP PUSH` (`Step 8`)

```text
1. Consumer sends setup-request with its sink URL (http://127.0.0.1:1112 + Bearer TOKEN-ABCDEFG)
2. Provider sends setup-start -> Connector calls :8082/subscriptions/subscribe
   passing a tokenized Provider ingress URL (/dataplane/proxy/{providerDpId}?ingress_token=...)
3. Backend (:8082) POSTs an event to that Provider ingress URL
   -> Provider PEP checks policy & increments runtimeState.uses
   -> Forwards event to Consumer sink (:1112) with Bearer TOKEN-ABCDEFG
4. Suspend calls :8082/subscriptions/unsubscribe; Complete closes the transfer
```

- **Auto-start shortcut (`Step 8 Part B`)**: Calling `/dsp/current/transfers/bff-rpc/setup-request` sets `eunomia:autoStart`, so the Provider starts the transfer and subscribes to `:8082` automatically without waiting for a manual `setup-start` call.

---

### Flow 5 · Governance vs. Dataplane XACML Enforcement ([`09_governance`](09_governance.ipynb) & [`10_dataplane_policies`](10_dataplane_policies.ipynb))

DS-Agent separates policies into **two families that never mix**:

| Family | Where it is set | Who sees it | When it runs | What happens on denial |
|---|---|---|---|---|
| **Governance** (`Step 9`) | `PUT /catalog-agent/governance/{id}` | **Private** to Provider | Catalog discovery & negotiation | Without `eunomia:discover`: **`404`** (dataset hidden). With `discover` only: **`403 POLICY_NOT_GRANTED`** on negotiation |
| **Contract / Offer** (`Steps 6 & 10`) | `POST /catalog-agent/odrl-policies` | **Public** in catalog & signed agreement | Negotiation (`eunomia:participant`) & **every dataplane access** | Negotiation: **`403 POLICY_DENIED`**. Dataplane PEP: **`403`** (denied/expired/revoked) or **`410 Gone`** (uses exhausted) |

**What Step 10 proves on the live dataplane (using `GET :8081/_demo/reads`):**
1. **Counted uses (`count lt 2` + `eth:auditAlgorithm`)**:
   - **Pull 1**: PEP atomically reserves use `1/2` in PostgreSQL → PDP says `Permit` → calls `:8081` (`200 OK`).
   - **Pull 2**: PEP reserves use `2/2` → PDP says `Permit` → calls `:8081` (`200 OK`).
   - **Pull 3**: PEP sees `2/2` already spent → returns **`410 Gone`**, marks both the policy group and the agreement **`FULFILLED`**, and **never calls `:8081`** (`/_demo/reads` confirms only `2` backend calls were made, and opening a new transfer under that agreement is refused).
2. **Revocation (`PUT /agreements/{id}` → `REVOKED`)**:
   - Terminates active transfers immediately; subsequent proxy calls are blocked at the PEP with **`0` calls to `:8081`**.
3. **Time expiry (`eunomia:sinceAgreement lteq PT5S`)**:
   - Immediate read succeeds (`200`); `6` seconds later `validUntil` has passed and the PEP blocks the read with **`0` calls to `:8081`**.

---

### Flow 6 · Catalog RDF Import/Export & JSON Schemas ([`A1`](A1_catalog_import_export.ipynb) & [`A2`](A2_catalog_schemas.ipynb))

Both catalog annexes need **only the Provider (`:1200`)**:
- **[`A1_catalog_import_export.ipynb`](A1_catalog_import_export.ipynb)**: Exports the Provider's catalog as **DSP 2025-1**, **DCAT 3**, or **DCAT-AP 3.0.1** in JSON-LD, Turtle, RDF/XML, or N-Triples, and imports external DCAT-AP / Turtle catalogs validated with **SEMIC SHACL shapes** (`dryRun=true`, `422` report on missing mandatory fields, `upsert` vs `mode=create`).
- **[`A2_catalog_schemas.ipynb`](A2_catalog_schemas.ipynb)**: Infers a JSON Schema from sample payloads, validates good/bad records, hosts immutable versions (`v1`, `v2`), shows how distributions inherit `dct:conformsTo` from their dataset, and fetches the public schema at `/api/v1/catalog-agent/open/schemas/{id}/{version}` with no token.

---

## 4. Quickstart

1. **Start the three services** (`:1500` Heimdall, `:1200` Provider, `:1100` Consumer):
   - Local dev: `run-dev.sh` in `heimdall`, `task deployment:dev:provider`, and `task deployment:dev:consumer`.
   - Or Docker mini stack: `./scripts/onboarding/auto-onboarding-mini.sh`.
2. **Launch JupyterLab + mock backends**:
   ```bash
   cd static/tutorial
   ./run.sh
   ```
   *(If you run notebooks inside VS Code instead of `./run.sh`, run `python3 static/tutorial/mock_backend.py` in a terminal so `:8081`, `:8082`, and `:1112` are listening.)*
3. **Open any notebook and click Run All**:
   - Every notebook uses plain `requests` and chains its prerequisites automatically via `%run ./0X_...ipynb`—no hidden state files or wrapper modules.

---

## 5. Notebook Index

| Notebook | Needs | One-line goal |
|---|---|---|
| [`01_onboarding.ipynb`](01_onboarding.ipynb) | All 3 agents | Link wallets, get credentials from Heimdall, and establish GNAP grants |
| [`02_catalog.ipynb`](02_catalog.ipynb) | All 3 agents | Create a dataset (`draft` → `publish`) with `http+pull` and `http+push` distributions |
| [`03_offers.ipynb`](03_offers.ipynb) | All 3 agents | Create ODRL offers, ethical commitments (`eth:*`), catalog clauses, and test `400` validations |
| [`04_connectors.ipynb`](04_connectors.ipynb) | All 3 agents | Store a Keystore secret and bind PULL (`policyCacheTtlSecs`) and PUSH connectors |
| [`05_discovery.ipynb`](05_discovery.ipynb) | All 3 agents | Query DSP catalog, see `403` before grant widening, widen grant, and pick the offer |
| [`06_negotiation.ipynb`](06_negotiation.ipynb) | All 3 agents | Negotiate a 500-use + `eth:auditAlgorithm` agreement and inspect `/compiled-group` |
| [`07_pull_transfer.ipynb`](07_pull_transfer.ipynb) | All 3 + mocks | Read data through both PULL dataplanes, track `uses`, suspend, resume, and terminate |
| [`08_push_transfer.ipynb`](08_push_transfer.ipynb) | All 3 + mocks | Push backend events to the Consumer sink (manual lifecycle and `autoStart`) |
| [`09_governance.ipynb`](09_governance.ipynb) | All 3 agents | Inspect extensions, hide datasets (`404`), block negotiation (`POLICY_NOT_GRANTED`), test `POLICY_DENIED` |
| [`10_dataplane_policies.ipynb`](10_dataplane_policies.ipynb) | All 3 + mocks | Exhaust `count lt 2` (`410` → `FULFILLED`), revoke, and expire agreements (`0` backend hits on denials) |
| [`A1_catalog_import_export.ipynb`](A1_catalog_import_export.ipynb) | Provider only | Export DSP / DCAT 3 / DCAT-AP in 4 RDF formats and import with SHACL validation |
| [`A2_catalog_schemas.ipynb`](A2_catalog_schemas.ipynb) | Provider only | Infer, validate, version, and publicly dereference JSON Schemas (`dct:conformsTo`) |
| [`A3_negotiation_patterns.ipynb`](A3_negotiation_patterns.ipynb) | All 3 agents | Direct agreement, Provider-initiated offer (`setup-offer-init`), and termination |
| [`A4_finite_pull_transfer.ipynb`](A4_finite_pull_transfer.ipynb) | All 3 + mocks | Single-shot `FINITE` HTTP PULL auto-completing over DSP (`COMPLETED`) on EOF |
