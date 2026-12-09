# keystore

Adapter crate composing `ymir-keystore` (versioned parameters, Vault/Postgres secrets, hot-reloaded `LiveConfig`, X.509 `IdentityStore`, and `KeystoreListener` workers) with the agent's read-only `ApplicationConfig` surface under `{api}/keystore`.

## Structure

```
src/
├── lib.rs           Re-exports `KeystoreModule` and `ymir-keystore` stores, types, and migrations
├── data/
│   ├── config/      `ConfigPassthroughRepo` over the loaded `ApplicationConfig`
│   └── repo/        `KeystoreConfigRepo` port and error mapping
├── services/
│   └── config/      `ConfigStore` port and root-only `ConfigStoreImpl`
├── http/
│   └── config.rs    `ConfigRouter` serving `GET {api}/keystore/config` as JSON-LD
└── setup/
    └── mod.rs       `KeystoreModule::compose` and `compose_with_stores`
tests/
├── services/        `ConfigStoreImpl` RBAC tests
└── adapters/        `ConfigRouter`, `LiveConfig`, `IdentityStore`, and `KeystoreListener` tests
```

## Monolith Integration

In `MonolithModule::compose`, `(ParameterStore, SecretStore)` are constructed **once** via `KeystoreModule::build_stores` and shared across:
1. `LiveConfig::saved_or` (`AgentLive` boot hydration),
2. `DataplaneModule` (`RuntimeSecretVault` and connector `KeystoreLookup`),
3. `KeystoreModule::compose_with_stores` (HTTP administration, `LiveConfig` router, and `IdentityStore` + `KeystoreListener` wallet rebind).

Optimistic concurrency control (`expectedVersion`) is enforced atomically in SQL (`WHERE version = ?`) and returns `409 Conflict` on stale updates; `/system/*` keys are restricted to root/system actors.

## HTTP Surface (`{api}/keystore`, OAuth Bearer required)

| Method | Path | Access | Response |
|---|---|---|---|
| `GET` / `POST` | `/parameters`, `/system/parameters` | User / Root | `200` / `201` parameter entries |
| `GET` / `PUT` / `DELETE` | `/parameters/{*key}`, `/system/parameters/{*key}` | User / Root | `200` / `204` (`409` on version conflict) |
| `GET` / `POST` | `/secrets`, `/system/secrets` | User / Root | `200` / `201` masked secret metadata (`*****`) |
| `GET` / `PUT` / `DELETE` | `/secrets/{*key}`, `/system/secrets/{*key}` | User / Root | `200` / `204` (`409` on version conflict; real Vault KV2 deletion) |
| `GET` | `/config` | Root only | `200` JSON-LD `ApplicationConfig` |
| `GET` / `PUT` | `/live` | Root only | `200` active `AgentLive` view (`409` on stale `expectedVersion`) |
| `GET` / `PUT` | `/identity/certificate` | Root only | `200` `CertificateInfo` (validates expiry & key match, triggers `KeystoreListener`) |
| `POST` | `/identity/certificate/keep-test` | Root only | `200` `CertificateInfo` (`testKept: true`) |

## Tests

```bash
cargo test -p keystore
```
