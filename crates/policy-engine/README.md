# policy-engine

Default stateless ODRL 2.2 Policy Decision Point (`PolicyEngine`) and external gRPC Policy
Information Point (PIP) client.

The crate implements `policy_spi::services::decision::PolicyDecisionPointTrait` over the frozen
`PolicyExtensions` tables. It evaluates `CompiledPolicy` plans using four-valued logic (`True`,
`False`, `Pending`, `Unknown`), resolves every left operand at most once per decision through
`AttributeResolverTrait`, applies ODRL conflict strategies, and attaches signed declarative
`commitments` to every `Decision`.

## Structure

```
src/
├── lib.rs              Re-exports `PolicyEngine` and registers built-in pieces
├── engine/
│   ├── mod.rs          `PolicyEngine` implementing `PolicyDecisionPointTrait`
│   └── evaluation.rs   Per-request `Evaluation`: single-pass operand measurement, 4-valued boolean folding, conflict resolution
├── pieces/
│   ├── actions.rs      Contract actions (`odrl:use`, `odrl:read`) and governance capabilities (`eunomia:discover`, `eunomia:negotiate`)
│   ├── operators.rs    Comparison and set operators (`eq`, `neq`, `lt`, `lteq`, `gt`, `gteq`, `isAnyOf`, `isNoneOf`)
│   └── left_operands.rs Core operands (`odrl:dateTime`, `odrl:count`, `eunomia:sinceAgreement`, `eunomia:agreementActive`, `eunomia:participant`, `eunomia:credentialType`, `eunomia:dataspace`)
├── remote/grpc/
│   ├── decl.rs         Boot-time `Describe` handshake turning external gRPC services into `LeftOperandTrait` declarations
│   └── operand.rs      `GrpcLeftOperand`: lazy gRPC `Evaluate` client with per-operand TTL cache and timeout
└── setup/              `PolicyEngine::compose(settings, root)`: the extensions of a process, frozen once with this engine
proto/
└── eunomia/policy/v1/extension.proto   `PolicyOperandService` (`Describe`, `Evaluate`)
tests/
├── services/           Engine registration, operator semantics, and live gRPC PIP oracle tests
└── conformance/        Multi-phase DSP policy conformance (governance, expiry, count, credentials, OVC, commitments)
```

## Evaluation Model

1. **Action inclusion:** A rule over `granted` applies whenever `PolicyExtensions::includes(granted, asked)`
   holds (e.g. `odrl:use` covers `odrl:read`, `eunomia:transfer`, and `eunomia:negotiate`).
2. **Four-valued constraint folding:**
   - `Pending` represents facts legitimately absent in an earlier phase (such as `Usage` during
     `CatalogDiscovery` or `ContractNegotiation`). Phases prior to `DataAccess` settle `Pending` as
     permissive; `DataAccess` settles `Pending` as denial.
   - `Unknown` represents a measurement failure (missing credential source, timed-out gRPC oracle).
     An `Unknown` prohibition or the sole covering permission fails closed (`Deny`) and records the
     operand under `Decision.unknown`.
3. **External gRPC PIPs (Oracles):** Services configured under `extensions.grpc` declare custom left
   operands (e.g. `ex:hasPaid`) via `PolicyOperandService/Describe` at boot and are queried lazily
   in any phase—including `DataAccess`—with bounded timeouts and per-operand TTL caching.

## Tests

```bash
cargo test -p policy-engine
```

`tests/services` covers built-in pieces, operator edge cases, and an in-process Tonic gRPC oracle
server. `tests/conformance` exercises governance filtering, validity windows, usage counting,
credential expiration, OVC claims, and declarative commitments without external infrastructure.
