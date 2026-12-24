# odrl-ovc

Extension package implementing the Gaia-X ODRL Verifiable Credentials profile (`ovc:`,
`https://w3id.org/gaia-x/ovc/1/`).

Linked by default through the `ext_odrl_ovc` Cargo feature in `monolith`, `catalog-agent`,
`negotiation-agent`, and `transfer-agent` (see [`../../README.md`](../../README.md) for custom
builds). Depends only on `policy-spi`.

## Structure

```
profile.yaml            Embedded `ovc` vocabulary metadata registered via `policy_spi::vocabulary!`
src/
├── lib.rs              Registers the `ovc` vocabulary and links the two constraint forms
├── forms/mod.rs        `OvcConstraint` (`ovc:constraint` on rules) and `OvcRefinement` (`ovc:refinement` on assignees)
└── claims/
    ├── mod.rs          `ClaimConstraint`: JSON-LD parser, `ValueKind` inference, and `bind(spec)` offline reconstruction
    ├── path.rs         `ClaimPath`: self-contained JSONPath subset (`$.credentialSubject...`)
    └── operand.rs      `ClaimOperand`: evaluates the path across matching `VerifiedCredential` claims (`needs = [Claims]`)
tests/
└── services/           Path parsing, multi-credential evaluation, fail-closed missing-credential checks, and compiled JSON round-trips
```

## Behaviour

- **Forms:** Supports both `ovc:constraint` (directly on an ODRL rule) and `ovc:refinement`
  (narrowing an `odrl:PartyCollection` assignee), requiring `ovc:credentialSubjectType`,
  `ovc:leftOperand` (JSONPath), `odrl:operator`, and `odrl:rightOperand`.
- **Fail-closed credentials:** If the peer presents no verified credential matching
  `ovc:credentialSubjectType` (or the claim path is absent), measurement fails (`Unknown`), denying
  even `neq` comparisons and prohibitions that cannot be verified.
- **Serializable plans:** `ClaimConstraint::read` records `{ subjectType, path, kind }` inside
  `MeasureSource::Form.spec`, allowing `OvcConstraint::bind` to reconstruct `ClaimOperand` directly
  from PostgreSQL `JSONB` plans without touching JSON-LD.

## Tests

```bash
cargo test -p odrl-ovc
```
