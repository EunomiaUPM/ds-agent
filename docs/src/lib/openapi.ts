import { createOpenAPI } from 'fumadocs-openapi/server';

export const OPENAPI_MODULES = [
  {
    slug: 'auth',
    title: 'Identity, Wallet & Peers',
    inputs: ['./../static/specs/openapi/auth/auth_agent.json'],
  },
  {
    slug: 'catalog',
    title: 'Catalog, Schemas & DCAT-AP',
    inputs: [
      './../static/specs/openapi/catalog/catalog_agent.json',
      './../static/specs/openapi/catalog/catalog_dsp.json',
    ],
  },
  {
    slug: 'connector',
    title: 'Connector Templates & Instances',
    inputs: ['./../static/specs/openapi/connector/connector.json'],
  },
  {
    slug: 'negotiations',
    title: 'Contract Negotiations & ODRL',
    inputs: [
      './../static/specs/openapi/contracts/negotiation_agent.json',
      './../static/specs/openapi/contracts/negotiation_dsp.json',
    ],
  },
  {
    slug: 'transfers',
    title: 'Transfers & Dataplane Proxy',
    inputs: [
      './../static/specs/openapi/transfer/transfer_agent.json',
      './../static/specs/openapi/transfer/transfer_dsp.json',
      './../static/specs/openapi/transfer/dataplane.json',
    ],
  },
  {
    slug: 'keystore',
    title: 'Keystore, Secrets & Config',
    inputs: ['./../static/specs/openapi/keystore/keystore.json'],
  },
  {
    slug: 'events',
    title: 'Events, SSE, Webhooks & DLQ',
    inputs: ['./../static/specs/openapi/events/events.json'],
  },
  {
    slug: 'well-known',
    title: 'Well-Known Discovery',
    inputs: ['./../static/specs/openapi/well-known/well_known.json'],
  },
] as const;

export const openapi = createOpenAPI({
  input: OPENAPI_MODULES.flatMap((m) => [...m.inputs]),
});
