# agreement-agent

Lifecycle, validity windowing, compiled policy persistence, and public resolution of finalized ODRL
contract agreements.

The crate has no standalone binary: `negotiation-agent` (and through it `monolith`) composes
`AgreementModule`, mounts its REST surface under `{api}/negotiation-agent/agreements`, runs its
`ExpiryMonitor` background worker, and exposes `AgreementLocalFacade` in-process.

## Structure

```
src/
├── lib.rs              Re-exports `AgreementModule` and agreement views/DTOs
├── agreement_lifecycle.rs  `AgreementLifecyclePayload` (`dataspace.agreement_lifecycle.v1`), out of ymir-events
├── errors.rs           `AgreementConflict` (`InvalidTransition`, 409, code 4960) and `AgreementErrors`
├── entities/           `NewAgreementDto`, `EditAgreementDto`, `ValidityRules` (min/default/max agreement windows), `AgreementFilter`
├── services/agreement/ `AgreementServiceTrait`, `AgreementService`, and `AgreementView`
├── data/               `AgreementRepoTrait`, SeaORM `agreements` entity/repository, and migrations (including `PolicyStoreMigrations`)
├── facades/
│   ├── agreement_facade/ `AgreementLocalFacade` (`get_agreement`, `get_compiled_group`, `fulfill_agreement`)
│   └── public_refs/      `PublicAgreementResolver` serving anonymized active public agreements at `/open/{id}`
├── http/agreement/     `AgreementsRouter` (`CRUD`, `/batch`, `/process/{id}`, `/assignee/{did}`, `/assigner/{did}`, `/{id}/compiled-group`)
├── workers/            `ExpiryMonitor`: periodic sweep transitioning due agreements to `EXPIRED`
└── setup/              `AgreementModule::compose(cache, limits, root, events, compiler)`, `AppContext` (transactional `UnitOfWork`), and domain events
tests/
├── entities/           Validity window clamping and filter validation
├── services/           Tenant isolation, activation windowing, transactional `CompiledPolicyGroup` persistence, and expiry sweeps
└── support/            In-memory `AppContext` and repository doubles
```

## Agreement Lifecycle & Compiled Policy Materialization

States: `REQUESTED -> ACTIVE -> {FULFILLED | EXPIRED | REVOKED}`.

1. **Activation (`AgreementState::Active`):** Inside a single `UnitOfWork` transaction,
   `AgreementService::edit` compiles the ODRL agreement through `PolicyCompilerTrait`, derives
   `valid_until` from time constraints and `ValidityRules`, transitions the `agreements` row, and
   writes the `NewCompiledPolicyGroup` into `PolicyStoreFactoryTrait::scoped(&tx)` (`compiled_policy_groups`
   + `compiled_policies`).
2. **Terminal transitions (`FULFILLED`, `EXPIRED`, `REVOKED`) & `ExpiryMonitor`:** Atomically
   synchronize `PolicyGroupStatus` in the same transaction, evict any Redis L2 entry post-commit,
   and broadcast an `AgreementChange` notice (`RedisAgreementNotices` with `cache.backend: redis`,
   `NoAgreementNotices` otherwise).
3. **Standalone transfer hand-off:** `GET /{id}/compiled-group` (and
   `AgreementFacadeTrait::get_compiled_group`) serves the serialized `CompiledPolicyGroup` so a
   standalone `transfer-agent` materializes it locally without re-parsing JSON-LD.

## Tests

```bash
cargo test -p agreement_agent
```

`tests/entities` and `tests/services` run offline over in-memory repositories and
`InMemoryPolicyGroupStore`, verifying tenant scoping, validity bounds, compiled group persistence,
status synchronization, and expiry sweeps.
