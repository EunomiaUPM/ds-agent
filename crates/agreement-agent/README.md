# agreement-agent

Lifecycle, validity windowing, compiled policy persistence, and public resolution of finalized ODRL
contract agreements.

The crate has no standalone binary: `negotiation-agent` (and through it `monolith`) composes
`AgreementModule`, mounts its REST surface under `{api}/negotiation-agent/agreements`, runs its
`ExpiryMonitor` background worker, and exposes `AgreementLocalFacade` in-process.

## Structure

```
src/
├── lib.rs              Re-exports the errors, the migrations and `AgreementView`
├── config.rs           `AgreementSettings`: the limits and the cache
├── errors.rs           `AgreementConflict` (`InvalidTransition`, 409, code 4960) and `AgreementErrors`
├── entities/           `NewAgreementDto`, `EditAgreementDto`, `AgreementValidity` (min/default/max agreement windows),
│                       `AgreementFilter`, `AgreementLifecyclePayload` (`dataspace.agreement_lifecycle.v1`)
├── services/agreement/ `AgreementServiceTrait`, `AgreementService`, and `AgreementView`
├── services/events/    `AgreementEvents`: `agreements:{created,updated,expired,deleted}`
├── data/               `AgreementRepoTrait`, SeaORM `agreements` entity/repository, and migrations (including `PolicyStoreMigrations`)
├── facades/
│   ├── agreement_facade/ `AgreementLocalFacade` (`get_agreement`, `get_compiled_group`, `fulfill_agreement`)
│   └── public_refs/      `PublicAgreementResolver` serving anonymized active public agreements at `/open/{id}`
├── http/agreement/     `AgreementsRouter` (`CRUD`, `/batch`, `/process/{id}`, `/assignee/{did}`, `/assigner/{did}`, `/{id}/compiled-group`)
├── workers/            `ExpiryMonitor`: periodic sweep transitioning due agreements to `EXPIRED`
└── setup/              `AgreementModule::compose(settings, root, events, ports)`, `AgreementPorts` (the compiler)
                        and `AppContext` (transactional `UnitOfWork`)
tests/
├── adapters/           The local facade and the HTTP one answer alike (`agreement_api`)
├── entities/           Validity window clamping and filter validation
├── services/           Tenant isolation, activation windowing, transactional `CompiledPolicyGroup` persistence, and expiry sweeps
└── support/            In-memory `AppContext` and repository doubles
```

## Agreement Lifecycle & Compiled Policy Materialization

States: `REQUESTED -> ACTIVE -> {FULFILLED | EXPIRED | REVOKED}`.

1. **Activation (`AgreementState::Active`):** Inside a single `UnitOfWork` transaction,
   `AgreementService::edit` compiles the ODRL agreement through `PolicyCompilerTrait`, derives
   `valid_until` from time constraints and `AgreementValidity`, transitions the `agreements` row, and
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
