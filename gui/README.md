# Eunomia DS-Agent Web Console (`gui/`)

React 18 + TypeScript + Vite single-page administration console served by the `bff` gateway at
`/admin/` and backed by `/admin/api/*` (REST + WebSocket `/admin/api/live`).

## Workspace Layout

The `gui/` npm workspace contains two packages:

- `admin/` — Unified Participant Admin Console (`@tanstack/react-router` + `@tanstack/react-query` +
  `@eunomia/ui`), supporting both Provider and Consumer roles in a single monolith deployment.
- `shared/` — Domain models, Orval-generated OpenAPI clients (`shared/src/data/orval/`), JSON
  Schema builder (`SchemaBuilder`), ODRL visual composer (`PolicyComposer`), connector template
  builder (`ConnectorTemplateBuilder`), live event topic catalog (`eventTopics.ts`), and unit tests
  (`shared/src/__tests__/`).

## Local Development

Start a local monolith backend (for example Provider on `:1200` or Consumer on `:1100`), then run
Vite against it:

```bash
cd gui
npm ci
VITE_GATEWAY_PORT=1200 npm --prefix admin run dev
```

## Unit Tests, Typecheck & Production Build

```bash
cd gui
npm test                         # Run all unit & component render tests (esbuild + node --test)
npm --prefix admin run build     # Strict TypeScript check (noUnusedLocals/Parameters) + Vite bundle
npx orval                        # Regenerate OpenAPI client from ../static/specs/openapi/merged_openapi.json
```

To build and embed the production bundle directly into `crates/bff/src/static/admin/dist/` before
compiling a release `monolith` binary outside Docker:

```bash
bash scripts/tools/build-admin-gui.sh
```

(`deployment/Dockerfile` runs `npm run build -w admin` automatically during Stage 1.)

## Playwright End-to-End Suite (`gui/e2e/`)

Six Golden Journey specifications (`01-session-cert-live-settings.spec.ts` through
`06-events-webhooks-dlq.spec.ts`) validate authentication, certificate hot-rotation, live runtime
settings, full dataset/schema/ODRL/connector publishing + Doctor checks, DCAT-AP SHACL dry-run &
import, SSI authority & peer onboarding, reactive DSP negotiation/transfer over `/admin/api/live`
WebSockets, and signed event webhooks + DLQ management — asserting **0 JS runtime errors** and
**0 HTTP 5xx responses** with `trace: 'retain-on-failure'`.

They run against the full SSI stack (Keycloak, heimdall, Vault, both agents), which is moving to
[eunomia-deployment](https://github.com/EunomiaUPM/eunomia-deployment); with it up:

```bash
cd gui
npm install --no-save @playwright/test@1.51.1
npx playwright install chromium
npm run test:e2e
```
