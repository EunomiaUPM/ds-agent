# policy-store

Persistence and L2 caching adapter crate for `policy_api::services::group_store::PolicyGroupStoreTrait`
(the Policy Retrieval Point and mutable contract `runtime_state` store).

When an agreement becomes `ACTIVE`, its compiled plans are persisted once into PostgreSQL as a
`CompiledPolicyGroup` so neither `transfer-agent` nor `dataplane` ever re-parses JSON-LD at transfer
or data-access time. Stateful contract counters such as `odrl:count` live in the group's generic
`runtime_state` `JSONB` column and are updated atomically in SQL.

## Structure

```
src/
├── lib.rs              Re-exports stores, factories, cache wrappers, migrations, and errors
├── errors.rs           `PolicyStoreRepoErrors` mapped to `ymir_core::errors::Errors`
├── cache/
│   ├── mod.rs          `PolicyGroupCacheBuilder` over ymir-cache's `CacheConfig` (`backend: none | memory | redis`)
│   └── cached_store.rs `CachedPolicyGroupStore<C>`: read-through L2 decorator invalidating on status/refund mutations
├── data/
│   ├── factory.rs      `PolicyStoreFactoryTrait` (`group_store`, `scoped(&Executor)` for `UnitOfWork`)
│   ├── in_memory/      `InMemoryPolicyGroupStore` and `InMemoryPolicyStoreFactory` for fast offline tests
│   └── sea_orm/
│       ├── factory.rs  `SeaOrmPolicyStoreFactory` joining active `common::db::Executor` transactions
│       ├── store.rs    `SeaOrmPolicyGroupStore` with single-CTE `FOR UPDATE` + `jsonb_set` `reserve_use` / `refund_use`
│       ├── orm/        `compiled_policy_groups` and `compiled_policies` SeaORM models
│       └── migrations/ `PolicyStoreMigrations::all()`
└── setup/              `PolicyStore::compose(cache, root)`: the tables behind the configured cache
tests/
└── services/           Group ordering/versioning, bounded `FULFILLED` & `refund_use` reopening, unbounded counting, and L2/Noop cache contracts
```

## Database Schema & Atomic `runtime_state`

`m20261216_000001_compiled_policy_groups` creates two tables:

| Table | Primary Key | Key Columns |
|---|---|---|
| `compiled_policy_groups` | `group_id` (`TEXT`, e.g. `agreement:{urn}`) | `family`, `status` (`ACTIVE`, `FULFILLED`, `EXPIRED`, `REVOKED`, `TERMINATED`), `assigner`, `assignee`, `signed_at`, `valid_from`, `valid_until`, `runtime_state` (`JSONB`), `version`, `updated_at` |
| `compiled_policies` | `id` (`UUID`) | `group_id` (`FK ON DELETE CASCADE`), `seq` (ordered index), `source_id`, `engine`, `plan` (`JSONB` serialized `CompiledPolicy`) |

- **`reserve_use(group_id, limit)`:** Runs a single PostgreSQL CTE (`SELECT ... FOR UPDATE` +
  `UPDATE ... SET runtime_state = jsonb_set(...)`), incrementing `runtime_state.uses` only while
  `status = 'ACTIVE'` and `uses < limit`, and flipping `status = 'FULFILLED'` atomically on the final
  allowed use.
- **`refund_use(group_id)`:** Atomically decrements `runtime_state.uses` (floored at `0`) and
  reopens `FULFILLED -> ACTIVE` when an upstream `5xx` prevented delivery, without ever reopening
  `REVOKED` or `EXPIRED` groups.
- **Optional L2:** `PolicyGroupCacheBuilder::wrap(inner, cache, secrets)` returns the bare primary
  store with `backend: none` (zero Redis connections) and otherwise wraps it in
  `CachedPolicyGroupStore` over the cache `CacheConfig::build` gives (in memory, or Redis with
  the vault's credentials).

## Tests

```bash
cargo test -p policy-store
```

`tests/services` verifies group persistence, atomic `reserve_use`/`refund_use` transitions, and
read-through L2 cache invalidation and `NoopCache` passthrough without external infrastructure.
