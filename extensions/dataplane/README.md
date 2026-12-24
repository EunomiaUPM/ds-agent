# Data-Plane Extensions (`extensions/dataplane`)

Compile-time data-plane and source-protocol extension packages:

- **`transfer.dataplane`** (depends on [`crates/spi/dataplane`](../../crates/spi/dataplane)) — Custom in-process `DataPlaneFacadeTrait` implementations tagged with `#[dataplane_spi::dataplane(...)]`.
- **`dataplane.binding`** (depends on [`crates/dataplane`](../../crates/dataplane)) — Native source protocol drivers (`BindingTrait`) registered into `BINDINGS`.

> Out-of-process data planes speaking Data Plane Signaling (DPS) over HTTP or gRPC need no Rust crate
> here; configure them under `extensions.dataplanes` in the agent YAML.

See [`../README.md`](../README.md#d-in-process-data-plane-extensionsdataplane) for authoring and recompilation instructions.
