# dataplane-remote

Adapters driving out-of-process data planes declared under `extensions.dataplanes`, and Data Plane
Signaling (DPS) callbacks back to external control planes.

## Structure

```
src/
├── lib.rs              Exposes `setup`, `dps`, `grpc`, and `signaling` modules
├── setup/              `ConfiguredDataPlanes`: boot-time loader converting `extensions.dataplanes` entries into `transfer.dataplane` declarations
├── signaling/          Data Plane Signaling wire messages (`DataFlowMessage`, `DataFlowTransition`, `FlowNotice`), HTTP adapter
├── grpc/               gRPC transport and protobuf mappers mirroring DPS data-flow transitions
└── dps/                `ControlPlaneTrait` and `DpsControlPlane` HTTP client querying agreements and posting flow notices
tests/
└── signaling/          DPS wire serialization, state transition mapping, and remote hook adapters
```

## Architecture

- **Driving remote data planes:** `ConfiguredDataPlanes::compose` registers HTTP DPS or gRPC data
  planes into `DataPlanes` at boot so `transfer-agent` routes profiles such as custom S3/OPC-UA
  planes identically to the native `dataplane`.
- **Serving external control planes:** When `serve_dataflows` is enabled, `DpsControlPlane` fetches
  the governing ODRL agreement from the external control plane's callback URL and delivers
  `Completed` / `Errored` flow notices back to it.

## Tests

```bash
cargo test -p dataplane-remote
```
