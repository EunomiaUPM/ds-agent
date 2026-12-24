# odrl-ethics

Extension package providing the W3C Dataspace Dialectical Ethics profile (`eth:`) for declarative
contractual commitments.

Linked by default through the `ext_odrl_ethics` Cargo feature in `monolith`, `catalog-agent`,
`negotiation-agent`, and `transfer-agent` (see [`../../README.md`](../../README.md) for custom
builds). Depends only on `policy-spi`.

## Structure

```
profile.yaml            14 `eth:` actions and 18 `eth:` operands marked `enforcement: declarative`
src/
└── lib.rs              Registers the `eth` `policy.vocabulary` entry via `policy_spi::vocabulary!`
```

## Behaviour

- Every `eth:` action and left operand carries `enforcement: declarative` with no engine evaluator
  piece registered for it.
- `PolicyCompiler` admits these terms exclusively in contract `prohibition` and `obligation` rules
   as **commitments** (rejecting them in `permission` or governance rules with
  `POLICY_TERM_DECLARATIVE`).
- Commitments are published in catalog offers, signed into finalized agreements, marked *Not checked*
  in the Admin Console, and returned in `Decision.commitments` on every evaluation. If a future
  extension registers a technical `LeftOperandTrait` or `ActionTrait` for one of those keys, the
  compiler automatically promotes it from declarative commitment to enforced rule.
