import { useQuery } from "@tanstack/react-query";
import { useGetAllParticipants } from "shared/src/data/orval/participants/participants";
import { getFederatedCatalog } from "shared/src/data/orval/federated-catalog/federated-catalog";
import type { FederatedCatalogEntry, FederatedCatalogView } from "shared/src/data/orval/model";
import { customInstance, HttpError } from "shared/src/data/orval-mutator";
import { useMyself } from "shared/src/data/useMyself";
import type { DspNode } from "shared/src/data/catalog";

export interface FederatedParticipant {
  participant_id: string;
  participant_nick: string;
  participant_type: string;
  base_url: string;
  vc_uri?: string | null;
  is_vc_issued?: boolean;
  saved_at?: string;
  last_interaction?: string;
  /** The catalog the Federated Catalog crawled; only when the agent names one and it holds it. */
  cached_catalog?: DspNode;
  /** The DSP endpoint the Federated Catalog crawled it from. */
  dsp_url?: string;
}

/** Where the participants come from: the agent's Federated Catalog, or the authority's list. */
export type CatalogSource = "federated-catalog" | "authority";

type FederatedCatalogResult =
  | { state: "loading" }
  | { state: "no-authority" }
  | { state: "error"; error: unknown; retry: () => void; source: CatalogSource }
  | {
      state: "ok";
      source: CatalogSource;
      stale: boolean;
      agents: FederatedParticipant[];
      myParticipantId: string | undefined;
    };

const REFRESH_MS = 30_000;

/** One retry, and only for failures the server may get over. */
const retryServerErrors = (count: number, error: unknown) =>
  count < 1 && !(error instanceof HttpError && error.status < 500);

const fetchFederatedCatalog = async (authorityBaseUrl: string): Promise<FederatedParticipant[]> => {
  const encoded = encodeURIComponent(authorityBaseUrl);
  const res = await customInstance<{
    status: number;
    data: FederatedParticipant[];
  }>(`/federated-catalog/${encoded}`, { method: "GET" });
  if (res.status !== 200 || !Array.isArray(res.data)) {
    throw new HttpError(res.status, undefined);
  }
  return res.data;
};

/** What the catalog agent reads of its Federated Catalog (`configured: false` without one). */
const fetchIndexedCatalogs = async (): Promise<FederatedCatalogView> => {
  const res = await getFederatedCatalog();
  const view = res.data as FederatedCatalogView | undefined;
  if (res.status !== 200 || !Array.isArray(view?.participants)) {
    throw new HttpError(res.status, res.data);
  }
  return view!;
};

const shortDid = (did: string) => (did.length > 24 ? `${did.slice(0, 12)}…${did.slice(-6)}` : did);

/** Where the agent behind a DSP endpoint answers: its origin. */
const originOf = (url?: string | null): string | undefined => {
  if (!url) return undefined;
  try {
    return new URL(url).origin;
  } catch {
    return undefined;
  }
};

/**
 * The agents of the dataspace with what the Federated Catalog holds of each, by DID: the authority
 * gives names and base URLs, the Federated Catalog the catalogs. One the authority does not list
 * is kept under its DID, reached at the origin of its DSP endpoint. Agents with a catalog go first.
 */
export const joinIndexedCatalogs = (
  indexed: FederatedCatalogEntry[],
  listed: FederatedParticipant[],
): FederatedParticipant[] => {
  const byId = new Map<string, FederatedParticipant>();
  for (const p of listed) {
    if (p.participant_type === "Agent") byId.set(p.participant_id, p);
  }
  for (const entry of indexed) {
    const known = byId.get(entry.participant_id);
    byId.set(entry.participant_id, {
      participant_id: entry.participant_id,
      participant_nick: shortDid(entry.participant_id),
      participant_type: "Agent",
      base_url: originOf(entry.dsp_url) ?? "",
      ...known,
      cached_catalog: entry.catalog as DspNode,
      dsp_url: entry.dsp_url ?? undefined,
    });
  }
  return [...byId.values()].sort(
    (a, b) =>
      Number(!!b.cached_catalog) - Number(!!a.cached_catalog) ||
      (a.participant_nick ?? "").localeCompare(b.participant_nick ?? ""),
  );
};

export const useFederatedCatalog = (): FederatedCatalogResult => {
  const {
    data: participantsResponse,
    isFetching: participantsLoading,
    error: participantsError,
    refetch: retryParticipants,
  } = useGetAllParticipants({
    limit: 100,
  });

  const localParticipants =
    participantsResponse?.status === 200 ? participantsResponse.data.items : [];

  const authority = localParticipants.find((p) => p.participant_type === "Authority");
  const myParticipantId = useMyself()?.participant_id;

  const indexed = useQuery({
    queryKey: ["federated-catalog", "indexed"],
    queryFn: fetchIndexedCatalogs,
    refetchInterval: REFRESH_MS,
    retry: retryServerErrors,
  });
  // A catalog agent without the route has no Federated Catalog either.
  const noIndexRoute = indexed.error instanceof HttpError && indexed.error.status === 404;

  const {
    data: federated,
    isFetching: federatedLoading,
    refetch: retryCatalog,
    error: federatedError,
  } = useQuery({
    queryKey: ["federated-catalog", authority?.base_url],
    queryFn: () => fetchFederatedCatalog(authority!.base_url!),
    enabled: !!authority?.base_url,
    retry: retryServerErrors,
  });

  if (!participantsResponse && participantsLoading) return { state: "loading" };
  if (participantsResponse?.status !== 200)
    return {
      state: "error",
      error: participantsError,
      retry: retryParticipants,
      source: "authority",
    };
  // Without a dataspace joined there are no credentials to ask any peer for access.
  if (!authority?.base_url) return { state: "no-authority" };
  if (indexed.isPending) return { state: "loading" };
  if (!indexed.data && indexed.isError && !noIndexRoute)
    return {
      state: "error",
      error: indexed.error,
      retry: () => void indexed.refetch(),
      source: "federated-catalog",
    };

  if (indexed.data?.configured) {
    // The authority only names the agents here: a failure leaves them under their DIDs.
    if (!federated && federatedLoading) return { state: "loading" };
    return {
      state: "ok",
      source: "federated-catalog",
      stale: !!(participantsError || federatedError || indexed.error),
      agents: joinIndexedCatalogs(indexed.data.participants, federated ?? []),
      myParticipantId,
    };
  }

  if (!federated && federatedLoading) return { state: "loading" };
  if (!federated && federatedError)
    return { state: "error", error: federatedError, retry: retryCatalog, source: "authority" };
  if (!federated) return { state: "loading" };

  const agents = federated.filter((p) => p.participant_type === "Agent");

  return {
    state: "ok",
    source: "authority",
    stale: !!(participantsError || federatedError),
    agents,
    myParticipantId,
  };
};
