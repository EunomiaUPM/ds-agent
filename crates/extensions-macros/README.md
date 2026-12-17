# extensions-macros

Procedural attribute and function-like macros registering compile-time extension pieces into
`linkme` distributed slices (`common::extensions`).

Each macro preserves the annotated Rust item untouched and emits a static `NativeDecl` registration
collected into `PolicyExtensions`, `DataPlanes`, or DSP validation tables when the binary freezes
its extensions at boot.

## Structure

```
src/
├── lib.rs              Proc-macro entry points (`operator`, `left_operand`, `action`, `constraint_form`, `dataplane`, `rules`, `rule`, `checkpoint!`)
├── decl.rs             Attribute argument parser (`key`, `accepts`, `kind`, `needs`, `included_in`, `profiles`, `stage`, `policy`)
└── expand/             Token expansion per extension point (`piece.rs`, `dataplane.rs`, `rule.rs`, `checkpoint.rs`)
```

## Exported Macros

| Macro | Target | Extension Point |
|---|---|---|
| `#[action("odrl:read", included_in = "odrl:use")]` | `impl ActionTrait` | `policy.action` |
| `#[operator("odrl:lt", accepts = Ordered)]` | `impl OperatorTrait` | `policy.operator` |
| `#[left_operand("odrl:count", needs = [Usage])]` | `impl LeftOperandTrait` | `policy.left_operand` |
| `#[constraint_form("ovc:constraint")]` | `impl ConstraintFormTrait` | `policy.constraint_form` |
| `#[dataplane("eunomia-native", profiles = [...])]` | `impl DataPlaneFacadeTrait` | `transfer.dataplane` |
| `#[rules]` + `#[rule("<checkpoint>", stage = Domain)]` | `impl` / validator fn | DSP flow validation registry |
| `checkpoint!("<id>", flow = ..., policy = ...)` | Module scope | DSP flow + PBAC phase binding |
