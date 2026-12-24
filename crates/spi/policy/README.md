# policy-spi

Hexagonal Policy-Based Access Control (PBAC) contracts shared by the agents, the data plane,
extension packages, and pluggable Policy Decision Points (PDPs).

The crate has no binary, no SQL dependency, and no evaluation engine of its own. It defines the
ODRL 2.2 domain model and JSON-LD reader/writer, the engine-agnostic serializable `CompiledPolicy`
plan, the XACML ports (`PolicyCompilerTrait`, `PolicyDecisionPointTrait`, `AttributeResolverTrait`,
`PeerCredentialsTrait`, `PolicyGroupStoreTrait`), and the compile-time extension points
(`policy.action`, `policy.operator`, `policy.left_operand`, `policy.constraint_form`,
`policy.vocabulary`).

## Structure

```
src/
├── lib.rs              Re-exports extension attribute macros (`action`, `operator`, `left_operand`, `constraint_form`, `vocabulary!`)
├── odrl/               ODRL 2.2 AST (`OdrlPolicy`, `OdrlRule`, `OdrlConstraint`), JSON-LD reader/writer, `Vocab` CURIE/IRI mapper, fluent test builder
├── entities/           `PolicyFamily`, `PolicyPhase`, `EvalContext`, `ContextPart`, `Value`/`TypedValue`, `Truth`, `Decision`, `Vocabulary`, `CompiledPolicyGroup`
├── compiled/           `PolicyCompiler`, coherence/contradiction analysis, `CompiledGovernance`, serializable `CompiledPolicy`, `MeasureSource`, `CustomEnginePlan`
├── extensions/         Extension traits, `linkme` distributed slices, and frozen `PolicyExtensions` tables
├── checkpoint/         DSP flow checkpoint descriptors binding protocol stages to `PolicyPhase` evaluations
├── services/
│   ├── compiler/       `PolicyCompilerTrait` (PAP port)
│   ├── decision/       `PolicyDecisionPointTrait` and `DecisionRequest` (PDP port)
│   ├── attributes/     `AttributeResolverTrait` and `AttributeMeasure` (PIP port)
│   ├── credentials/    `PeerCredentialsTrait`, `CredentialSource`, `CachedPeerCredentials`, `CachedCredentialSource` (identity PIP)
│   ├── group_store/    `PolicyGroupStoreTrait` (persisted PRP + `runtime_state` port)
│   ├── store/          `PolicyStoreTrait` (phase target lookup port)
│   ├── governance/     `GovernanceFacadeTrait` (`discover` / `negotiate` visibility filter)
│   └── vocabulary/     `VocabularySourceTrait`
└── setup/              `FrozenExtensions`: freezes linked pieces, gRPC PIPs, compiler, and chosen PDP at boot
tests/
└── entities/           Lossless `CompiledPolicy`, `TypedValue`, `MeasureSource`, and `CustomEnginePlan` JSON round-trips
```

## XACML Architecture & Low Coupling

Every policy interaction crosses explicit ports so engines, storage adapters, and data planes can be
swapped independently:

| XACML Role | Port / Type | Responsibility |
|---|---|---|
| **PAP** | `PolicyCompilerTrait` (`PolicyCompiler`) | Validates ODRL against active profiles, rejects uncovered/contradictory terms, separates declarative `commitments`, and emits a JSON-serializable `CompiledPolicy` |
| **PRP** | `PolicyGroupStoreTrait` (`CompiledPolicyGroup`) | Loads precompiled policy groups without re-parsing JSON-LD and atomically mutates `runtime_state` (`{"uses": N, "usage_limit": M}`) |
| **PDP** | `PolicyDecisionPointTrait` | Statelessly evaluates `DecisionRequest` (`CompiledPolicy` plans + `EvalContext`) into a `Decision` (`Permit` / `Deny`, measured `values`, `commitments`) |
| **PIP** | `AttributeResolverTrait`, `PeerCredentialsTrait` | Lazily resolves native operands, parameterized constraint forms (`ovc:constraint`), peer VCs/claims (with TTL caching), and external gRPC oracles |

### Serializable Plans & Swappable PDPs

`CompiledPolicy` embeds zero Rust trait-object pointers (`Arc<dyn LeftOperandTrait>`). Atomic
constraints store a `MeasureSource` (`Operand { key }` or `Form { form, spec }`) alongside lossless
`TypedValue` right operands, plus a canonical header (`engine`, `required_parts`, `state_keys`,
`usage_limit`, `per_access`, `commitments`).

- **Transport-agnostic:** HTTP methods and paths belong to `connector` configuration rather than
  ODRL (`ContextPart` covers `Clock`, `Peer`, `Credentials`, `Claims`, `Dataspace`, `Agreement`, and
  `Usage`).
- **Custom PDP engines:** An alternative engine (e.g. OPA/Rego, Cedar, or a remote PDP) wraps its
  compiled artifact via `CompiledPolicy::for_engine(CustomEnginePlan)` while the control plane and
  data plane keep reading the canonical header (`required_parts`, `state_keys`, `usage_limit`)
  unchanged.
- **Declarative commitments:** Terms marked `enforcement: declarative` in a `policy.vocabulary`
  profile with no registered evaluator piece are rejected in `permission` and governance rules
  (`POLICY_TERM_DECLARATIVE`), required on `obligation` rules, and carried into `Decision.commitments`.

## Tests

```bash
cargo test -p policy-spi
```

`tests/entities` verifies lossless JSONB serialization of `CompiledPolicy` (dates, durations,
concepts, lists, `MeasureSource::Form`, commitments, and `CustomEnginePlan` payloads).
