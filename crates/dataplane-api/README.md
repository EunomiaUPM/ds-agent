# dataplane-api

Contract between `transfer-agent` (control plane) and any data plane implementation—native
in-process or external over Data Plane Signaling / gRPC.

External or custom data plane packages depend solely on `dataplane-api` (mirroring how policy
packages depend solely on `policy-api`). The crate owns no transport clients, no database tables,
and no binary.

## Structure

```
src/
├── lib.rs              Re-exports `#[dataplane(..)]` registration macro and core modules
├── entities/           `TransferProfile` (`HTTP_PULL`, `HTTP_PUSH`, `KAFKA_PUSH`, ...), `DataAddressDto`, `DataplaneSignal`, transfer context DTOs
├── hooks/              Ten control-plane lifecycle hooks (`on_transfer_request_{pre,post}`, `start`, `suspension`, `completion`, `termination`)
└── extensions/         `transfer.dataplane` extension point (`DataPlanes`, `DATAPANE_DECLS`)
```

## Lifecycle Hooks & Signals

- **Control-plane → Data plane (`hooks`):** Before and after each DSP transfer transition, the
  control plane invokes the matching hook on the data plane selected for the transfer's
  `TransferProfile`, receiving an optional `DataAddressDto` to advertise to the peer.
- **Data plane → Control-plane (`DataplaneSignal`):** Asynchronous signals (`Prepared`, `Started`,
  `Completed`, `UsesExhausted`, `Failed`) notify `transfer-agent` to dispatch DSP completion or
  termination messages and, on `UsesExhausted`, mark the underlying agreement `FULFILLED`.
- **Policy enforcement declaration:** Each registered data plane declares whether it enforces
  per-access policies (`enforces_data_access`); `transfer-agent` refuses agreements requiring
  per-access enforcement (`odrl:count`, external gRPC oracles) over unenforcing data planes.
