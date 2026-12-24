# Policy Extensions (`extensions/policy`)

Compile-time PBAC and ODRL 2.2 extension packages depending on [`crates/spi/policy`](../../crates/spi/policy).

Packages in this directory contribute pieces to the `policy.*` extension points:

- `policy.vocabulary` (`policy_spi::vocabulary!`) — ODRL JSON-LD profiles (`profile.yaml`), prefixes, and `technical` vs. `declarative` term declarations.
- `policy.left_operand` (`#[policy_spi::left_operand]`) — Attribute evaluators (PIPs) reading `EvalContext`.
- `policy.operator` (`#[policy_spi::operator]`) — Typed value comparators.
- `policy.action` (`#[policy_spi::action]`) — Domain actions and `included_in` hierarchies.
- `policy.constraint_form` (`#[policy_spi::constraint_form]`) — Non-standard ODRL constraint shapes serialized into `CompiledPolicy`.

## Included Packages

| Package | Feature Flag | Description |
|---|---|---|
| [`odrl-ethics`](odrl-ethics) | `ext_odrl_ethics` | W3C ODRL Ethical Profile (`eth:`) declarative commitments |
| [`odrl-ovc`](odrl-ovc) | `ext_odrl_ovc` | Gaia-X ODRL Verifiable Credentials profile (`ovc:constraint`, `ovc:refinement`) |

See [`../README.md`](../README.md) for authoring and recompilation instructions.
