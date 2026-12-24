# common

What the ds-agent crates share beyond ymir, split into ten crates so each agent builds only what
it uses: RDF and SHACL, `jsonschema`, `sea-orm`, `redis` and `tonic` stay with the crates that
need them. There is no umbrella crate: each agent depends on the ones it uses.

Each crate documents its own API in its `lib.rs`. This README only maps them:

```
cargo doc -p common-flow --no-deps --open
```

## Crates

From the bottom up; each depends only on those above it.

| Crate | What it gives | Heavy dependencies |
|---|---|---|
| `common-validation` | Rules, stages and violations, independent of any protocol; the keyed `registry` they are kept in | `jsonschema` |
| `common-dsp` | DSP 2025-1 pieces shared by the agents (context, data address, ODRL, actors, namespace normalizer, rules, `ProtocolMessagePayload`), the agents' HTTP `routes` and the eunomia context URLs | `ymir-events` (no Kafka) |
| `common-rdf` | JSON-LD expansion, RDFC-1.0 canonicalization, SHACL and typed extraction (`FromRdf`), with the DSP and eunomia profiles | sophia, oxrdf, shacl, rudof |
| `common-access` | The doors of a request, `AgentClient` (the calls to another agent's API) and the facades between agents (auth, catalog, agreement), the `registered_datasets` entity (a table of auth) and the TCK peer | `sea-orm`, `redis` |
| `common-extensions` | The extension registry: catalogue, native and gRPC extensions, freezer, HTTP views | `linkme`, `sea-orm` |
| `common-flow` | One skeleton for every controller: extract, check, load, apply, commit, respond; and the conflict error (409) | `sea-orm` |
| `common-tck` | The connector's own side of each DSP TCK scenario | |
| `common-web` | `/.well-known/dspace-version` and its RPC, the public references and the start-up banner | |
| `common-workers` | `PeriodicWorker`: the clock loop of the background tasks, which only say what they do and how often | |
| `common-test-utils` | Fixtures for other crates' tests: `TestScopes`, gRPC auth stubs. Only as a dev-dependency | `tonic` |

`common-access` has one feature, `catalog-remote`: the HTTP adapter of the catalog facade, which
reads JSON-LD through the eunomia RDF profile and so pulls `common-rdf`. Only negotiation and
transfer turn it on.

The `#[rule]`, `#[rules]` and `#[checkpoint]` macros (`extensions-macros`, re-exported by
`common-extensions`) expand to paths in `common-flow`, `common-extensions` and
`common-validation`: a crate that uses them depends on the three.

## Tests

```
cargo test -p common-validation -p common-dsp -p common-rdf -p common-access -p common-extensions \
  -p common-flow -p common-tck -p common-web -p common-workers
```

Each module with tests has a `tests.rs` declared last; `rdf` and `flow` keep them in `tests/`.
They need no infrastructure. The end-to-end OTLP test is in the monolith
(`crates/monolith/tests/otlp_export_tests.rs`).
