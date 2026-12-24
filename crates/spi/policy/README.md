# policy-spi

The plugs of policies: what an extension package, another Policy Decision Point (PDP) or another
policy store implements. What the agents use (compiler, flow stage, governance gate, boot) is in
[`policy-core`](../../policy-core).

The crate has no binary, no SQL dependency, and no evaluation engine of its own. It defines the
ODRL 2.2 domain model and JSON-LD reader/writer, the engine-agnostic serializable `CompiledPolicy`
plan, the XACML ports (`PolicyDecisionPointTrait`, `AttributeResolverTrait`, `PeerCredentialsTrait`,
`PolicyGroupStoreTrait`), and the compile-time extension points
(`policy.action`, `policy.operator`, `policy.left_operand`, `policy.constraint_form`,
`policy.vocabulary`).

## Structure

```
src/
├── lib.rs              Re-exports extension attribute macros (`action`, `operator`, `left_operand`, `constraint_form`, `vocabulary!`)
├── odrl/               ODRL 2.2 AST (`OdrlPolicy`, `OdrlRule`, `OdrlConstraint`), JSON-LD reader/writer, `OdrlVocab` CURIE/IRI mapper, fluent test builder
├── entities/           `PolicyFamily`, `PolicyPhase`, `EvalContext`, `ContextPart`, `Value`/`TypedValue`, `Truth`, `Decision`, `Vocabulary`, `CompiledPolicyGroup`
├── compiled/           Serializable `CompiledPolicy`, `MeasureSource`, and the plans it is built from (`OdrlPlan`, `CustomEnginePlan`)
├── extensions/         Extension traits, `linkme` distributed slices, and frozen `PolicyExtensions` tables
└── services/
    ├── decision/       `PolicyDecisionPointTrait` and `DecisionRequest` (PDP port)
    ├── attributes/     `AttributeResolverTrait` and `AttributeMeasure` (PIP port)
    ├── credentials/    `PeerCredentialsTrait` (identity PIP)
    ├── group_store/    `PolicyGroupStoreTrait` (persisted PRP + `runtime_state` port)
    └── vocabulary/     `VocabularySourceTrait`
tests/
└── entities/           ODRL reading and writing, and the values of policies
```

## XACML Architecture & Low Coupling

Every policy interaction crosses explicit ports so engines, storage adapters, and data planes can be
swapped independently:

| XACML Role | Port / Type | Responsibility |
|---|---|---|
| **PAP** | `PolicyCompilerTrait` (`PolicyCompiler`, in `policy-core`) | Validates ODRL against active profiles, rejects uncovered/contradictory terms, separates declarative `commitments`, and emits a JSON-serializable `CompiledPolicy` |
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

That a compiled plan survives its JSON form is tested where plans are compiled, in `policy-core`.
