import type { MediaAdapter } from 'fumadocs-openapi';

const textMediaAdapter: MediaAdapter = {
  encode(data) {
    if (typeof data.body === 'string') return data.body;
    return data.body == null ? '' : JSON.stringify(data.body, null, 2);
  },
  generateExample(data, ctx) {
    const raw =
      typeof data.body === 'string'
        ? data.body
        : JSON.stringify(data.body ?? '', null, 2);
    if (ctx.lang === 'js') {
      return `const body = ${JSON.stringify(raw)};`;
    }
    return undefined;
  },
};

const jsonLdMediaAdapter: MediaAdapter = {
  encode(data) {
    return typeof data.body === 'string'
      ? data.body
      : JSON.stringify(data.body ?? {});
  },
  generateExample(data, ctx) {
    if (ctx.lang === 'js') {
      return `const body = JSON.stringify(${JSON.stringify(data.body ?? {}, null, 2)});`;
    }
    return undefined;
  },
};

export const rdfMediaAdapters: Record<string, MediaAdapter> = {
  'application/ld+json': jsonLdMediaAdapter,
  'application/schema+json': jsonLdMediaAdapter,
  'text/turtle': textMediaAdapter,
  'application/n-triples': textMediaAdapter,
  'application/rdf+xml': textMediaAdapter,
};
