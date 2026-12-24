# catalog-agent

The semantic catalog and policy management module of an Eunomia dataspace connector. It stores
every catalog entity in a profile-neutral expanded JSON-LD graph (`ResourceGraph`), projects and
validates slices through pluggable profile adapters (`dsp`, `dcat3`, `dcat-ap`), hosts versioned
JSON Schemas and composable ODRL policy templates, and exposes the Dataspace Protocol 2025-1
Catalog endpoints (DSP 5, DSP 6) alongside REST and gRPC management APIs.

The agent also composes the `connector` crate (whose instances bind to catalog distributions) and
caches peer catalogs fetched over DSP. It runs standalone or inside `monolith`.

## Structure

```
src/
├── lib.rs           Crate exports: module composition, migrations, entities, services and profiles
├── main.rs          AgentCli::<AgentBoot>
├── config/          CatalogConfig (`catalog` section: governance, policy templates folder, datahub (unread
│                    today), optional peers: auth and contracts), AgentSettings and the standalone AgentConfig
├── entities/        ResourceGraph, CatalogResource, ResourceKind, ResourceSet, Vocab,
│                    AdminDocument, OdrlOffer, PolicyTemplateDto, DataSchema, ImportPlan, Findings,
│                    and what the events carry: CatalogResourcePayload and PolicyDefinitionPayload
├── profiles/        ProfileRegistry and ProfileAdapterTrait implementations (`dsp`, `dcat3`, `dcat-ap`)
├── services/        resources, closures, projections, catalog_import, doctor, schemas,
│                    odrl_policies, policy_templates, policy_composition, dataset_offerings,
│                    main_catalog, peer_catalogs, registry, events (`AgentEvents`)
├── workers/         AuthOutbox: sends auth what changed
├── seeders/         At boot: the main catalog, the policy templates and the datasets auth knows
├── data/            DataFactory, repository traits, SeaORM repositories (`Executor`-aware) and migrations
├── cache/           Redis Lua or no-op cache for projections and peer catalogs (`cache.backend: redis | none`,
│                    Redis credentials from the vault; `memory` is refused); keys carry the agent's public
│                    address, so agents on the same Redis never read each other's catalog
├── http/            Management and `/open` public REST routers
├── grpc/            gRPC mirror of the management API
├── protocols/dsp/   DSP 2025-1 catalog endpoints, outbound RPC queries, schema/normalizer checks
├── facades/         CatalogLocalFacade and CatalogPublicResolver (`/open/urn:schema:*`)
└── setup/           How it is built: boot, ports, AppContext (with ScopedContextTrait/UnitOfWork),
                     AgentModule (`compose(settings, root, events, ports, extensions)`), AdminModule
proto/               catalog_models.proto, catalog_service.proto
dsp_schema/          JSON Schemas of the DSP 2025-1 catalog messages
tests/
├── entities/        Filters, ResourceGraph, AdminDocument, ODRL instantiation and DAG composition
├── profiles/        DSP, DCAT 3 and DCAT-AP projections, diagnostics and effective schema inheritance
├── services/        Service-layer tests over mock repositories, spy UnitOfWork and no-op/mock caches
├── adapters/        HTTP and gRPC router tests; the local facade and the HTTP one answer alike
└── support/         TestContext, builders and EDACCIT fixtures
```

## Neutral RDF Storage & Profile Adapters

Instead of fixed relational columns per DCAT property, all catalog resources (`Catalog`,
`Dataset`, `Distribution`, `DataService`, `DatasetSeries`, `CatalogRecord`, `Agent`) are persisted
in two coordinated tables:

- `catalog_resources`: relational envelope (`id`, `kind`, `catalog_id`, `dataset_id`, `is_main`,
  `version`, `issued`, `modified`, `title`, ownership/visibility) plus `description JSONB` holding
  the expanded JSON-LD node (`ResourceGraph`) indexed with a Postgres `GIN` index for `@>`
  containment filters.
- `catalog_resource_links`: normalized `(subject, predicate, object)` edges extracted from local
  `urn:` references (`Vocab::RESOURCE_LINKS`), enforcing referential integrity (`409 Conflict`
  when deleting a referenced resource).

Every write validates structural essentials, verifies local `urn:` links and hosted
`eunomia:schema` references within `OwnerScope::seeing(user)`, and updates `version` with
optimistic concurrency (`If-Match` / `expected_version`).

Registered profiles in `ProfileRegistry` adapt the stored `ResourceSet`:

| Profile key | Profile IRI / Standard | Capabilities |
|---|---|---|
| `dsp` | Dataspace Protocol 2025-1 | Projects DSP `Catalog` / `Dataset` JSON-LD and diagnoses protocol readiness |
| `dcat3` | W3C DCAT 3 | Projects full DCAT 3 closures, diagnoses completeness, and validates SHACL imports |
| `dcat-ap` | SEMIC DCAT-AP 3.0 | Projects DCAT-AP JSON-LD/RDF, diagnoses SEMIC rules, and validates SHACL imports |

## Core Capabilities

- **Main Catalog & Sync (`MainCatalogService`, `RegistryService`):** Each connector has one main
  `Catalog` and one main `DataService` pointing to its DSP endpoint, seeded idempotently at boot.
  Published datasets are synchronized with `auth`'s dataset registry.
- **SHACL Import (`CatalogImportService`):** Parses JSON-LD, Turtle, RDF/XML or N-Triples via
  `common::rdf`, validates against the target profile's SHACL shapes, verifies parent placement,
  ownership, local `urn:` links and hosted `eunomia:schema` references, supports `dryRun` and
  `Create`/`Upsert` modes, and writes the entire plan atomically.
- **Catalog Doctor (`DoctorService`):** Runs deep or single-resource diagnostics across one or all
  registered profiles, returning actionable `Violation` and `Warning` findings.
- **Hosted JSON Schemas (`SchemaService`):** Manages versioned JSON Schemas (`urn:schema:<uuid>`),
  sample-based schema inference and validation, SSRF-safe external schema URL checks, usage
  tracking (`409` if referenced on delete), and public resolution when attached to a published
  dataset or distribution (`/api/v1/catalog-agent/open/schemas/{id}/{version}` and
  `/open/urn:schema:*`).
- **Policy Templates & Composition (`PolicyTemplateService`, `PolicyCompositionService`):**
  Versioned single-rule and composite ODRL templates with typed parameters, visibility checks
  (`OwnerScope::seeing`), cycle/depth guards, and DAG instantiation into `OdrlOffer` records
  tracked in `catalog_offer_refs`.
- **Atomic Dataset Offerings (`DatasetOfferingService`):** Creates a `Dataset`, its `Distribution`
  (defaulting to the main catalog and main data service) and an optional `OdrlOffer` inside a
  single SQL `UnitOfWork` transaction (`AppContext::atomically`), emitting transactional outbox
  events and deferring cache invalidation and auth registry sync until commit.

## DSP Endpoints

Mounted at `/dsp/current/catalog`:

| Method | Path | Section | Auth | Description |
|---|---|---|---|---|
| `POST` | `/request` | DSP 6.2.1, 5.2.1 | Peer token | Returns the connector's projected DSP catalog |
| `GET` | `/datasets/{id}` | DSP 6.2.2, 5.2.2 | Peer token | Returns one dataset with its offers and distributions |
| `POST` | `/rpc/setup-catalog-request` | — | Bearer | Queries and caches a peer's DSP catalog |
| `POST` | `/rpc/setup-dataset-request` | — | Bearer | Queries a single dataset from a peer |

## Management HTTP API

Mounted under `{api}/catalog-agent` (Bearer required except `/open/*`):

| Surface | Main Routes |
|---|---|
| Resources (`/catalogs`, `/datasets`, `/distributions`, `/data-services`, `/dataset-series`, `/catalog-records`, `/agents`) | `GET /`, `POST /`, `POST /batch`, `GET\|PUT\|DELETE /{id}`, `PUT /{id}/publication`, plus `/main` on catalogs & data-services |
| Projections & Profiles | `GET /profiles`, `GET /{kind}/{id}/projection/{profile}` |
| Import & Doctor | `POST /import`, `GET /doctor`, `GET /doctor/{id}` |
| Schemas (`/schemas`, `/open/schemas`) | `GET /`, `POST /`, `POST /infer`, `POST /validate`, `POST /check-url`, `GET /{id}`, `POST /{id}/versions`, `GET\|DELETE /{id}/{version}` |
| ODRL Policies & Templates (`/odrl-policies`, `/policy-templates`) | CRUD, `POST /policy-templates/preview`, `POST /policy-templates/compose`, `POST /policy-templates/instantiate-odrl-offer` |
| Dataset Offerings & Peer Catalogs | `POST /dataset-offerings`, `GET /peer-catalogs`, `GET /peer-catalogs/{peer_id}` |

## Tests

```bash
cargo test -p catalog_agent
```

All crate tests run in-memory without Postgres or Redis; SQL, Redis Lua cache and end-to-end DSP
flows are verified in `crates/monolith/tests/`.
