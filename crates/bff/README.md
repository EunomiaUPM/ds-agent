# bff

Gateway for the admin UI. It serves the admin single-page app embedded in the binary, and
forwards the app's API calls to the agent that owns each path. It also offers two browser
helpers that fetch public documents of remote connectors, which CORS would otherwise block.

The gateway does not authenticate proxied calls itself: it forwards the bearer token and the
agents check it.

It runs as its own binary or as a module of the `monolith`. It owns no tables.

## Structure

```
src/
├── lib.rs           Re-exports GatewayHttpRouter, HttpProxyDispatcher, BffModule, GatewayBoot
├── main.rs          AgentCli::<GatewayBoot>
├── config/          GatewayConfig (`gateway` section), GatewayUpstreams, GatewaySettings, GatewayAgentConfig
├── gateway/
│   ├── router.rs        GatewayHttpRouter: API routes, proxy routes, SPA fallback, CORS policy
│   ├── frontend.rs      Embedded SPA and its runtime config
│   ├── live.rs          WebSocket-to-SSE live event bridge (`GET /admin/api/live`)
│   └── discovery.rs     DID document and federated catalog of a remote connector (SSRF-guarded)
├── proxy/
│   └── dispatcher.rs    HttpProxyDispatcher: path prefix to agent, streaming forward
├── setup/           BffModule, AppContext, GatewayBoot
└── static/admin/dist/   Built copy of `gui/admin`, embedded with rust-embed
tests/
├── adapters/        Auth middleware, proxy against a local upstream, the composed module
└── support/         Fixtures and a stub validator
```

## Routes

`BffModule` mounts the gateway under `/admin`. Inside it, the API is nested at both `/api` and
`/admin/api`, so it answers at `/admin/api/...` and at `/admin/admin/api/...`. Any other path
under `/admin` serves the SPA, falling back to `index.html` for client-side routes.

| Path under `/admin/api` | Effect |
|---|---|
| `GET /fe-config` | `{ "gateway_base": <http host> }`, the SPA's runtime config |
| `GET /me` | Authenticated caller's `userId`, `username`, `email`, `role` and `root` flag (`ymir_oauth::SessionRouter`) |
| `GET /live` | WebSocket live event bridge relayed from `/api/v1/events/stream` (forwards the proxy user header and `Authorization: Bearer`; no `?token=`; byte-reassembles UTF-8 across SSE chunks up to 1 MiB per frame) |
| `GET /did-json/{url}` | The remote connector's `{url}/api/v1/wallet/did.json`; bearer required and SSRF-guarded |
| `GET /federated-catalog/{url}` | The remote connector's `{url}/.well-known/federated-catalog`; bearer required and SSRF-guarded |
| `ANY /dsp/current/{catalogs\|negotiations\|transfers}/{*path}` | The owning agent's DSP endpoints |
| `ANY /well-known/rpc/{*path}` | `{own host}/rpc/.well-known/{path}` |
| `ANY /{prefix}[/{*path}]` | The agent API in the table below |

| Prefix | Agent | Upstream path (`{api}` = configured `api/{version}`) |
|---|---|---|
| `catalogs`, `datasets`, `data-services`, `distributions`, `dataset-series`, `agents`, `catalog-records`, `odrl-policies`, `policy-templates`, `peer-catalogs`, `dataset-offerings`, `datahub` | Catalog | `{api}/catalog-agent/{prefix}` |
| `connector` | Catalog | `{api}/connector` |
| `negotiations` | Negotiation | `{api}/negotiation-agent` |
| `transfers` | Transfer | `{api}/transfer-agent` |
| `dataplane` | Transfer | `{api}/dataplane` |
| `mates`, `wallet`, `vc-request`, `gate`, `gaia`, `keystore` | Auth / Host | `{api}/{prefix}` |
| `peer-connection`, `onboard` | Auth | `{api}/peer-connection` |
| `events` | Own host | `api/v1/events` |
| `oauth`, `auth` | Own host | `oauth` |
| `well-known` | Own host | `.well-known` |
| `v1` (or configured `{version}`) | Own host | `{api}` |

An unknown prefix answers 404. Agent addresses come from `gateway.upstreams` (`auth`, `catalog`,
`contracts`, `transfer`); without it, every agent is the gateway's own address, as in the monolith.

## Proxy

`HttpProxyDispatcher` streams the request body to the upstream and the response back:

- The path and query are appended to the upstream path.
- Hop-by-hop headers and `Host` are dropped both ways. The other headers pass as they are,
  `Authorization` included.
- `x-correlation-id` is kept, or set to a new `urn:uuid`, and returned in the response;
  each forward also gets a new `x-request-id`.
- Requests time out after 30 s, except `Accept: text/event-stream`, which stays open.
- An unreachable upstream answers 502.

CORS allows standard HTTP methods (`GET`, `POST`, `PUT`, `PATCH`, `DELETE`, `HEAD`, `OPTIONS`) and
headers; `Access-Control-Allow-Origin` is `*` when `connection.is_prod` is `false` (for local
Vite dev workflows) and restricted to the gateway's own HTTP origin (`address`) when it is `true`.

## Setup

`BffModule::compose(settings, root)` builds `AppContext`: the `GatewaySettings` (own address,
`connection.is_prod` and the `gateway` section), the dispatcher and the process's token validator,
which guards the session, the live updates and the two discovery helpers.

Standalone, `GatewayBoot` owns no migrations. It validates tokens with the root context's validator
against the shared database, and its remote facades read the service token from the vault:

```
cargo run -p bff -- start -e <config.yaml>
```

It reads the same flat file as the monolith (`GatewayAgentConfig`: `address`, `connection`, `db`,
`vault`, `oauth`, `host_aliases` and `gateway`). The `gateway` section has `upstreams` (optional) and
`discovery_allow_private_egress`.

The embedded app is whatever sits in `src/static/admin/dist` at build time. After changing
`gui/admin`, build it and copy its `dist` there.

## Tests

```
cargo test -p bff
```

`tests/adapters` runs 24 integration tests across the HTTP/WebSocket plane on local sockets:
authentication middleware, `/me` session profiles, development vs production CORS policies, the
`/live` WebSocket-to-SSE bridge (Bearer forwarding, query tokens refused, multi-byte UTF-8 chunk
reassembly, keep-alive filtering and the 1 MiB frame cap), anti-SSRF discovery guards, SPA fallback,
all 25+ proxy prefixes with custom `api_version`, correlation/hop-by-hop headers, and 404/502 paths.
No database is needed.
