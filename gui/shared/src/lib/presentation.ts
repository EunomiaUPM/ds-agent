import { getFriendlyVCType } from "@eunomia/ui";
import type {
  Choice,
  CredentialQuery,
  Preview,
  ResolvedPresentation,
  VerifierCheck,
} from "shared/src/data/presentation";

/** One credential asked for: its options, any one of which does, each the types it needs. */
export type Requirement = string[][];

/** The options of a credential query: each `type_values` set, by its most specific type. */
const queryOptions = (query: CredentialQuery): Requirement =>
  (query.meta?.type_values ?? [[]]).map((types) => [types[types.length - 1] ?? query.id]);

/** The credentials a request asks for. With `credential_sets`, one per required set. */
export const requestedCredentials = (resolved: ResolvedPresentation): Requirement[] => {
  const requested = resolved.request?.requested;
  const queries = requested?.dcql?.credentials;
  if (!queries) return requested?.definition?.input_descriptors?.map((d) => [[d.id]]) ?? [];
  const sets = requested?.dcql?.credential_sets;
  if (!sets) return queries.map(queryOptions);
  const byId = new Map(queries.map((query) => [query.id, query]));
  return sets
    .filter((set) => set.required !== false)
    .map((set) =>
      set.options.flatMap((option) => {
        // An option of one query with alternatives is those alternatives.
        const parts = option.map((id) => {
          const query = byId.get(id);
          return query ? queryOptions(query) : [[id]];
        });
        return parts.length === 1 ? parts[0] : [parts.map((alternatives) => alternatives[0][0])];
      }),
    );
};

/** One way to answer an entry: the types it shows, the held credentials it takes (by query id),
 *  and the types not in the wallet. */
export interface Way {
  types: string[];
  picks: Choice;
  missing: string[];
}

/** What the request asks for, entry by entry: fixed, one of several, or optional. */
export interface Entry {
  kind: "required" | "choose" | "optional";
  ways: Way[];
}

/** The ways to answer `query`: one per `type_values` set, with the newest held credential of it. */
const queryWays = (query: CredentialQuery, preview: Preview): Way[] =>
  (query.meta?.type_values ?? [[]]).map((types) => {
    const name = types[types.length - 1] ?? query.id;
    const held = (preview.available[query.id] ?? []).find((vc) =>
      types.every((t) => vc.types.includes(t)),
    );
    return held
      ? { types: [name], picks: { [query.id]: [held.id] }, missing: [] }
      : { types: [name], picks: {}, missing: [name] };
  });

/** Several queries at once, each its first held way. */
const together = (parts: Way[][]): Way => {
  const chosen = parts.map((ways) => ways.find((w) => w.missing.length === 0) ?? ways[0]);
  return {
    types: chosen.flatMap((w) => w.types),
    picks: Object.assign({}, ...chosen.map((w) => w.picks)),
    missing: chosen.flatMap((w) => w.missing),
  };
};

/** The entries of a DCQL request: one per query, or one per credential set. */
export const requestEntries = (resolved: ResolvedPresentation): Entry[] | null => {
  const dcql = resolved.request?.requested?.dcql;
  const preview = resolved.preview;
  if (!dcql?.credentials || !preview) return null;
  const kind = (ways: Way[], required = true): Entry["kind"] =>
    !required ? "optional" : ways.length === 1 ? "required" : "choose";
  if (!dcql.credential_sets) {
    return dcql.credentials.map((query) => {
      const ways = queryWays(query, preview);
      return { kind: kind(ways), ways };
    });
  }
  const byId = new Map(dcql.credentials.map((query) => [query.id, query]));
  const waysOf = (id: string): Way[] => {
    const query = byId.get(id);
    return query ? queryWays(query, preview) : [{ types: [id], picks: {}, missing: [id] }];
  };
  return dcql.credential_sets.map((set) => {
    // A set of one query with alternatives offers those alternatives.
    const ways =
      set.options.length === 1 && set.options[0].length === 1
        ? waysOf(set.options[0][0])
        : set.options.map((option) => together(option.map(waysOf)));
    return { kind: kind(ways, set.required !== false), ways };
  });
};

/** Whether `way` is what the wallet presents by default. */
const isDefault = (way: Way, chosen?: Choice | null) =>
  !!chosen &&
  way.missing.length === 0 &&
  Object.entries(way.picks).every(([query, ids]) => (chosen[query] ?? []).join() === ids.join());

/** Per entry, the way the wallet would take (-1: none). */
export const defaultWays = (entries: Entry[], chosen?: Choice | null) =>
  entries.map((entry) => {
    const found = entry.ways.findIndex((way) => isDefault(way, chosen));
    if (found >= 0 || entry.kind === "optional") return found;
    return entry.ways.findIndex((way) => way.missing.length === 0);
  });

/** What a way lacks, if anything. */
export const lacks = (way: Way) =>
  way.missing.length === 0
    ? null
    : way.missing.length === way.types.length
      ? "not in your wallet"
      : `missing ${way.missing.map(getFriendlyVCType).join(", ")}`;

/** Whether the check of who asks blocks presenting. */
export const blocks = (verifier: VerifierCheck) =>
  verifier.state === "mismatch" || verifier.state === "untrusted";
