# Scripts

Helper scripts grouped by purpose. Every script resolves its paths relative to its own location, so
it can be launched from any working directory. Most tasks of the root `Taskfile.yml` invoke them
(`task --list`).

| Folder | Scripts | What they do |
|---|---|---|
| `run/` | `run-mini.sh` | Brings up the containerized mini stacks (`provider`, `consumer`, or `all`, plus `--down`) and waits until `/.well-known/dspace-version` responds. |
| | `run-provider-dev.sh`, `run-consumer-dev.sh` | Dev mode: starts Postgres, Redis and Fafnir in Docker (`deployment/dev`), spawns the Vite admin console, runs `monolith setup`, and watches `monolith start` from source. |
| `onboarding/` | `auto-onboarding-dev.sh`, `auto-onboarding-mini.sh` | Full bidirectional SSI onboarding against an authority on `:1500`: preflight check, wallet link, OID4VCI credentials for both consumer and provider, and mutual GNAP + OID4VP peer authentication (`Consumer <-> Provider`). |
| `data/` | `populate_all.sh`, `populate_mock_*.sh`, `populate_peer_catalogs.sh` | Seed mock catalogs, data schemas, contracts, transfers, known mates and cached peer catalogs into a running agent. |
| `tck/` | `run-tck.sh`, `populate_tck.sh` | Seed catalog/agreements and execute the Eclipse DSP TCK (`1.0.0-RC6`). |
| `tools/` | `add_license.sh`, `build-admin-gui.sh`, `build-openapi.py` | License headers, embedded admin console build into `crates/bff/src/static/admin/dist`, and OpenAPI spec generation/verification. |
| `qa/` | `collect-trl6-evidence.sh` | Collects repository SHAs, `Cargo.lock` digest, image digest, test reports and OTLP traces into a versioned TRL 6 release evidence bundle. |
| `lib/` | `auth.sh` | Shared bash helper resolving Bearer / Keycloak service-account tokens for management API calls. |

## Agents behind Keycloak

By default the `data/` scripts call the provider on `http://127.0.0.1:1200` without a token, which
an agent in `static` dev mode serves as its configured user. When the agents run behind Keycloak:

```bash
EUNOMIA_KEYCLOAK=1 bash scripts/data/populate_mock_data.sh
```

Calls then go through the edge (`http://provider.localhost`, `http://consumer.localhost`) carrying a
Keycloak client-credentials token (`KEYCLOAK_URL`, `EUNOMIA_CLIENT_ID`, `EUNOMIA_CLIENT_SECRET`,
`EUNOMIA_PROVIDER_URL`, `EUNOMIA_CONSUMER_URL`, or explicit `EUNOMIA_TOKEN`).
