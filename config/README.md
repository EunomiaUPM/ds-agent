# Configuring the DS Agent

| File | For | Where it answers |
|---|---|---|
| [ds-agent.yaml](ds-agent.yaml) | The image, and [docker-compose.consumer.yaml](../deployment/docker-compose.consumer.yaml) / [docker-compose.provider.yaml](../deployment/docker-compose.provider.yaml) | `host.docker.internal` |
| [ds-agent.dev.yaml](ds-agent.dev.yaml) | Running it from its code, with [deployment/dev](../deployment/dev) and [scripts/run](../scripts/run) | `127.0.0.1` |
| [auth.yaml](auth.yaml) | The image of the [auth agent on its own](#the-auth-agent-on-its-own) | `host.docker.internal` |

The first two hold the consumer; the provider is the same file with a few variables (see [Roles](#roles)). The demo of
[examples/](../examples) has its own two, in [examples/config](../examples/config).

## Where each value comes from

Three layers, each over the one before:

1. The defaults, in [crates/monolith/src/config.rs](../crates/monolith/src/config.rs) and the config of each crate.
2. The YAML given with `--env-file`. What it leaves out keeps its default.
3. The variables `EUNOMIA_DS_AGENT__…`, with `__` between levels: `EUNOMIA_DS_AGENT__DB__NAME` is `db.name`.

Both commands, `setup` and `start`, have to get the same config. Root sees the result in `GET /api/v1/keystore/config`.

**With variables**, for a few values:

```yaml
environment:
  EUNOMIA_DS_AGENT__ADDRESS__HTTP__HOST: agent.example.org
```

**With another YAML**, for many. It replaces the one of the image: what it leaves out takes the default of the tables
below, not the value of the image.

```yaml
volumes:
  - ./my-agent.yaml:/app/config/ds-agent.yaml:ro
```

## Roles

Consumer and provider run the same code; what tells them apart is their address, their database and their company. The compose files and the scripts set them:

| Variable | Consumer | Provider |
|---|---|---|
| `EUNOMIA_DS_AGENT__ADDRESS__HTTP__PORT` | `1100` | `1200` |
| `EUNOMIA_DS_AGENT__DB__NAME` | `mini_consumer` | `mini_provider` |
| `EUNOMIA_DS_AGENT__AUTH__DISPLAY__NAME` | `EunomiaConsumer` | `EunomiaProvider` |
| `EUNOMIA_DS_AGENT__AUTH__LEGAL_PERSON__NAME` | `EunomiaConsumer` | `EunomiaProvider` |

From its code it also needs its own ports and vault: `ADDRESS__GRPC__PORT` (`1101` / `1201`), `DB__PORT` (`1300` /
`1400`), `CACHE__PORT` (`6380` / `6379`), `AUTH__WALLET__API__HTTP__PORT` (`7001` / `7002`), `VAULT__DIR` and
`VAULT__SEED_DIR` (`static/vault/<role>`). The scripts in [scripts/run](../scripts/run) set all of them.

## What it runs with

| Service | Options | Set with |
|---|---|---|
| Database | Postgres (the only one the agents are tested with) | `db` |
| Vault | Files in clear in a folder, or HashiCorp Vault (KV v2) | `vault` |
| Cache | None, in memory, or Redis with its JSON module (Redis 8, or Redis Stack) | `cache` |
| Users of the console | All of them root (`static`), Keycloak behind an authenticating proxy, or none: only the service token (`service`) | `oauth` |
| Wallet | [Fafnir](https://github.com/EunomiaUPM/fafnir-wallet) v0.6, only for this agent | `auth.wallet` |
| Events | Stored in its database; also OpenTelemetry, the log, Kafka or another node's bus | `events` |
| Policy operands, data planes | gRPC services and remote data planes | `extensions` |

## Every option

| Option | Default | What it is |
|---|---|---|
| `address.http.protocol`, `host`, `port` | `http`, `localhost`, `1100` | The public address: peers call it, and it goes into DSP callbacks and the DID document |
| `address.http.internal_port` | | The port to listen on, when it is not `port` |
| `address.grpc` | none | The same for the gRPC API |
| `address.version` | `v1` | The API is under `/api/<version>` |
| `connection.is_prod` | `false` | Refuses what is only for development. The agent serves HTTPS itself unless `has_proxy` |
| `connection.has_proxy` | `false` | Another server puts the HTTPS in front |
| `db.engine` | `postgres` | `postgres` |
| `db.host`, `db.port`, `db.name` | `localhost`, `5432`, `postgres` | The server and the database |
| `vault.backend` | `file` | `file` or `hashicorp` |
| `vault.dir` | `/app/vault/store` | `file`: the folder of the secrets |
| `vault.mount` | | `hashicorp`: the KV v2 mount |
| `vault.seed_dir` | `/app/vault` | Where `setup` reads the [secrets](#secrets) to put in the vault |
| `oauth.provider` | `static` | `static`, every request as root, or `keycloak`. See [Production](#production) |
| `cache.backend` | `none` | `none`, `memory` or `redis` |
| `cache.host`, `cache.port` | `localhost`, `6379` | `redis`: the server; user and password in the vault |
| `cache.ttl_secs`, `cache.max_entries` | `86400`, `10000` | How long an entity stays cached, and how many in memory |
| `openapi_path` | `./static/specs/openapi/merged_openapi.json` | The document of `/api/v1/docs` |
| `host_aliases` | none; both YAMLs have one | Hosts it calls by another name. See [Host aliases](#host-aliases) |
| `agreements.default_duration` | `P180D` | Duration of an agreement whose terms set none |
| `agreements.max_duration` | `P365D` | The longest an agreement may hold; an offer asking for more cannot be negotiated |
| `auth.wallet.api.http.protocol`, `host`, `port` | `http`, `localhost`, `7001` | Its wallet |
| `auth.did.type` | `Jwk` | `Jwk`, or `Web` with `auth.did.domain`, `port` and `path` |
| `auth.request_passing` | `ByReference` | How a presentation request reaches the peer's wallet: signed, or `ByValue`, unsigned in the URI |
| `auth.legal_person` | none | `name`, `description`, `legal_address`, `headquarters_address`: with it, it issues its own Gaia-X `LegalPerson` credential |
| `catalog.policy_templates_folder` | none | The ODRL templates seeded at boot (`use`, `members-only`, `credential-type`…) |
| `catalog.governance.default` | `open` | Without a policy, every capability is granted (`open`) or none (`closed`) |
| `catalog.federation` | none | The federated catalog to enroll in and read: `url` (its base; the DID document is at `{url}/.well-known/did.json`), optional `did` it must present and `name` shown in the console. Without it the dataspace catalog of the console is empty, and peers are reached by their URL |
| `gateway.upstreams` | `address` | Where the console's gateway sends `auth`, `catalog`, `contracts` and `transfer`: in a container, the agent itself |
| `gateway.discovery_allow_private_egress` | `false` | The console may discover participants at private addresses |
| `extensions.grpc` | none | Services that measure policy operands (`name`, `endpoint`, `timeout_ms`, `replaces`); it does not start if one does not answer |
| `extensions.dataplanes` | none | Data planes outside the process (`id`, `modality: dps \| grpc`, `endpoint`, `profiles`, `labels`, `callback`) |
| `extensions.serve_dataflows` | `false` | Serves `/dataflows/*` so another control plane drives this data plane. Its callers are not authenticated yet |
| `events` | stored, not sent | Where the events go: `local_store` (its database, SSE/WebSocket and webhooks), `otlp`, `kafka`, `stdout_json` or `remote_bus` |

## The sections that change while it runs

Root edits them in the console (Keystore → Config), or with `PUT /api/v1/keystore/live/<section>` and the version it
replaces. Once edited, what was saved wins over the file; `start --overwrite-config` goes back to the file.

| Section | Options | What it is |
|---|---|---|
| `display` | `auth.display.name` (required), `uri`, `logo_uri` | How it presents itself in its GNAP requests (`client.display`): the company, which its peers keep as its nick. Its `class_id` is always `eunomia-ds-agent` |
| `requested_vcs` | `auth.requested_vcs.vcs_requested` | What a peer has to present to get access: a type, `[A, B]` (any one) or `one_of` options |
| `proxy` | `proxy.max_retries` (`3`), `policy_cache_ttl_secs` (`10`, at most `3600`), `accept_invalid_certs` (`false`), `allow_private_egress` (`false`) | The data proxy: retries, how long the PEP reuses a policy load, and the anti-SSRF guard, which blocks private and loopback addresses unless `allow_private_egress` |
| `legal_person` | `auth.legal_person` | Only when the file has one |

## Secrets

`setup` copies them from `seed_dir` into the vault, and `start` reads them from there. It writes only those that are
missing; `setup --overwrite-secrets` writes them all again. Without a file, it takes the one with `.example`.

| File | What it is |
|---|---|
| `secrets/private_key.pem`, `secrets/public_key.pem` | The key of its identity |
| `secrets/cert.pem` | The certificate of that key; root replaces both at runtime (`PUT /api/v1/keystore/identity/certificate`) |
| `secrets/db.json` | `{"user": …, "password": …}` of Postgres |
| `secrets/cache.json` | `{"user": …, "password": …}` of Redis, only with `cache.backend: redis` |
| `secrets/service_token.txt` | Optional: the token other agents use to call it |
| `config/tls-fullchain.pem`, `config/tls-key.pem` | Only to serve HTTPS itself, with `is_prod` and without `has_proxy` |

The ones in [static/vault](../static/vault) are examples: **they are public**, use your own for anything that is not a test.

## Host aliases

A peer on the same machine says it is at `127.0.0.1` if it runs from its code, and at `host.docker.internal` if it runs
in Docker. `ds-agent.dev.yaml` sends `host.docker.internal` to `127.0.0.1`, so the agent from its code reaches peers in
Docker; `ds-agent.yaml` sends `127.0.0.1` and `localhost` to `host.docker.internal`, so the agent in Docker reaches
peers that run from their code. They only change where it connects: what it signs and publishes keeps the name of
`address`, so each peer is given the address the other one publishes. The variable replaces the whole list:

```yaml
environment:
  EUNOMIA_DS_AGENT__HOST_ALIASES: '{"agent.test": "agent"}'
```

## The auth agent on its own

The `auth` crate also runs without the rest of the agent, so another service (a federated catalog, for example) gets its
credentials, its tokens and the checks on whoever calls it over HTTP, instead of speaking GNAP and OpenID4VP itself:

```bash
docker build -f deployment/Dockerfile --target auth -t ds-agent-auth .
```

It needs its own Postgres, its own wallet and the `secrets/` of its identity. Its config is [auth.yaml](auth.yaml), with
the sections of these tables. It sets `oauth: { provider: service }`: there are no users, and its API only takes the
service token (`secrets/service_token.txt`, 32 characters or more) as `Authorization: Bearer`. Without the token it does
not start. A config of your own needs that section too: without it, `oauth` is `static` and every request acts as root.
Its `class_id` is always `eunomia-auth`.

What peers, authorities and wallets call (`/.well-known`, `gate/access`, the callbacks…) does not take that token: the
protocols authenticate it.

## Production

The whole deployment, with its Vault, its Keycloak and its proxy, goes in
[eunomia-deployment](https://github.com/EunomiaUPM/eunomia-deployment). What the agent needs for it:

```yaml
address: { http: { protocol: https, host: agent.example.org, port: 443, internal_port: 1100 } }
connection: { is_prod: true, has_proxy: true }
oauth: { provider: keycloak, strict: true, issuer: 'https://idp.example.org/realms/agent' }
vault: { backend: hashicorp, mount: secret }
proxy: { allow_private_egress: false }
gateway: { discovery_allow_private_egress: false }
```

- **The users.** An authenticating proxy (oauth2-proxy) goes in front and forwards the token of the user in
  `x-eunomia-user-token` (`oauth.user_header` changes the name). With `strict: true` and `issuer`, the URL of the realm,
  the agent checks the token itself (`audience` to require a client); without it, it trusts the proxy, so nothing else
  may reach its port.
- **Everything else needs a user.** Without `oauth`, every request acts as root: never publish it like that.
- **Its wallet** keeps its keys in the same Vault, in its own mount; see the HashiCorp section of the wallet's
  `config/README.md`.

## Logs and telemetry

They are plain variables, without the prefix:

| Variable | What it does |
|---|---|
| `RUST_LOG` | Level, `info` by default: `debug`, `info,monolith=debug` |
| `LOG_FORMAT=json` | Logs in JSON |
| `OTEL_EXPORTER_OTLP_ENDPOINT` | Sends traces, metrics and logs to an OpenTelemetry collector over gRPC; [deployment/dev/docker-compose.observability.yaml](../deployment/dev/docker-compose.observability.yaml) runs one |
