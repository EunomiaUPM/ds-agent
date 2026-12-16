# DS-Agent tutorial: a dataspace in nine steps

Nine notebooks that take one dataset from a Provider to a Consumer through the Dataspace Protocol
(DSP 2025-1), one idea per step. Run them in order; each one says what it needs and what it leaves.

```mermaid
flowchart LR
    subgraph Provider side
        S2["2 · Catalog<br/>dataset + distributions"] --> S3["3 · Offers<br/>ODRL terms"]
        S2 --> S4["4 · Connectors<br/>where the data lives"]
    end
    S1["1 · Onboarding<br/>DIDs, credentials, tokens"] --> S2
    S3 --> S5["5 · Discovery<br/>Consumer reads the catalog"]
    S4 --> S5
    S5 --> S6["6 · Negotiation<br/>agreement"]
    S6 --> S7["7 · PULL transfer"]
    S6 --> S8["8 · PUSH transfer"]
    S5 --> S9["9 · Policies at work"]
```

| Step | Notebook | What you see | Leaves |
|---|---|---|---|
| 1 | [`01_onboarding`](01_onboarding.ipynb) | Wallets and DIDs, a credential from the Authority, Consumer and Provider connected with tokens | DIDs, DSP addresses |
| 2 | [`02_catalog`](02_catalog.ipynb) | The Provider publishes a dataset with a `http+pull` and a `http+push` distribution; the doctor checks DSP, DCAT 3 and DCAT-AP | Dataset and distributions |
| 3 | [`03_offers`](03_offers.ipynb) | ODRL offers from a template, composed, and by hand; one refused because nothing can evaluate it | The offer to negotiate on |
| 4 | [`04_connectors`](04_connectors.ipynb) | A secret in the Keystore, a PULL connector that uses it and a PUSH connector that subscribes to a backend | Connectors on both distributions |
| 5 | [`05_discovery`](05_discovery.ipynb) | The Consumer reads the Provider's catalog and dataset over DSP; the RPC pattern used from here on | The published offer |
| 6 | [`06_negotiation`](06_negotiation.ipynb) | The negotiation state machine walked four ways: haggling, straight agreement, Provider first, termination | An agreement |
| 7 | [`07_pull_transfer`](07_pull_transfer.ipynb) | The Consumer reads the data through both dataplanes; suspend, resume, refusals, termination | |
| 8 | [`08_push_transfer`](08_push_transfer.ipynb) | The backend's events reach the Consumer's sink; suspend, resume, completion, and a transfer the Provider starts on its own | |
| 9 | [`09_policies`](09_policies.ipynb) | Governance hiding a dataset or refusing to negotiate it, an offer refused, counted uses, revocation and expiry | |

Two annexes go deeper into the catalog. They need only the Provider and none of the steps above:

| Annex | Notebook | What you see |
|---|---|---|
| A1 | [`A1_catalog_import_export`](A1_catalog_import_export.ipynb) | The catalog in DSP, DCAT 3 and DCAT-AP, in every RDF syntax; importing DCAT-AP validated with SEMIC's SHACL shapes |
| A2 | [`A2_catalog_schemas`](A2_catalog_schemas.ipynb) | JSON Schemas inferred, hosted and versioned, published as `dct:conformsTo` |

## Running it

1. Start the Authority (`:1500`), Consumer (`:1100`) and Provider (`:1200`), for example with
   `./scripts/onboarding/auto-onboarding-mini.sh` from the repository root.
2. Start JupyterLab with `./run.sh` (it creates `venv` and installs `requirements.txt`).
3. Open `01_onboarding.ipynb` and run each notebook top to bottom, in order.

Nothing else may answer for the Provider while you run step 6: an autopilot that agrees
negotiations on its own takes the turns the notebook plays by hand.

## How the notebooks fit together

- **Every cell is a flow of plain `requests` calls**: a request, a value taken from its answer, the
  next request. Nothing is hidden behind helpers.
- **`tutorial.py`** only holds the addresses (override them with `AUTHORITY_URL`, `CONSUMER_URL`,
  `PROVIDER_URL` and the `INTERNAL_*` variants when the agents run in Docker), `show(response)`,
  which prints an answer, and the demo backends.
- **`.tutorial-state.json`** carries values from one step to the next (`save` and `need`), so each
  notebook runs in its own kernel and a restart loses nothing. Running a step again forgets the
  later ones: a new dataset in step 2 means steps 3 to 9 run again.
- **Demo backends** start inside the kernel of the step that needs them: `:8081` answers PULL
  reads, `:8082` takes PUSH subscriptions and `:1112` is the Consumer's sink. If one of those ports
  is held by something else, the step says so.
