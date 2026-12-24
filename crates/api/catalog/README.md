# catalog-api

What the catalog offers to other agents: datasets, distributions, offers and what its governance
grants a peer. The resources, the policies and the routes are in
[`catalog-agent`](../../catalog-agent).

## Structure

```
src/
├── facade.rs           CatalogFacadeTrait: what can be asked
├── views.rs            CatalogDataset, CatalogDistribution, CatalogOffer, CatalogGovernance, Capability
└── remote.rs           CatalogRemoteFacade over the catalog agent's API (feature `remote`)
tests/
└── adapters/           The HTTP adapter reads the catalog's JSON-LD and its errors
```

`remote` is for an agent that runs apart from the catalog; it reads JSON-LD as RDF and so pulls
`common-rdf`. The adapter for one process, `CatalogLocalFacade`, is in `catalog-agent`.

## Tests

```
cargo test -p catalog-api --features remote
```
