import { useQuery } from "@tanstack/react-query";
import { useGetAllParticipants } from "shared/src/data/orval/participants/participants";
import { customInstance, HttpError } from "shared/src/data/orval-mutator";
import { useMyself } from "shared/src/data/useMyself";
import type { CrawlStatus } from "shared/src/data/orval/model/crawlStatus";
import { useFederation } from "shared/src/data/useFederation";
import { listedParticipants } from "shared/src/lib/federation";

export interface FederatedParticipant {
  participant_id: string;
  participant_nick: string;
  participant_type: string;
  base_url: string;
  vc_uri?: string | null;
  is_vc_issued?: boolean;
  saved_at?: string;
  last_interaction?: string;
  /** How the federated catalog last crawled the participant; only when listed by it. */
  crawl?: CrawlStatus;
  /** The copy of its catalog the federated catalog crawled; never a stand-in for a direct read. */
  federated_catalog?: Record<string, unknown>;
}

/** Where the participants come from: the federated catalog (G3) or, with none configured, the
 *  authority's directory. */
export type ParticipantSource = "federation" | "authority";

type FederatedCatalogResult =
  | { state: "loading" }
  | { state: "no-authority" }
  /** A federated catalog is configured and this user may not read it yet (no G3). */
  | { state: "no-read" }
  | { state: "error"; error: unknown; retry: () => void }
  | {
      state: "ok";
      stale: boolean;
      source: ParticipantSource;
      agents: FederatedParticipant[];
      myParticipantId: string | undefined;
    };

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

/** The participants to browse, once joined: the federated catalog's listing when one is
 *  configured (never the authority's directory in its stead), the authority's directory when not. */
export const useFederatedCatalog = (): FederatedCatalogResult => {
  const federation = useFederation();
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

  const {
    data: federated,
    isFetching: federatedLoading,
    refetch: retryCatalog,
    error: federatedError,
  } = useQuery({
    queryKey: ["federated-catalog", authority?.base_url],
    queryFn: () => fetchFederatedCatalog(authority!.base_url!),
    enabled: !!authority?.base_url && federation.state === "none",
    retry: (count, error) => count < 1 && !(error instanceof HttpError && error.status < 500),
  });

  if (federation.state === "loading") return { state: "loading" };
  if (!participantsResponse && participantsLoading) return { state: "loading" };
  if (participantsResponse?.status !== 200)
    return { state: "error", error: participantsError, retry: retryParticipants };
  if (!authority?.base_url) return { state: "no-authority" };

  // A configured federated catalog is the only source: a refusal or a failure shows as such.
  if (federation.state === "error")
    return {
      state: "error",
      error: new HttpError(federation.status ?? 0, undefined),
      retry: federation.retry,
    };
  if (federation.state === "ready") {
    if (federation.listing.state === "loading") return { state: "loading" };
    if (federation.listing.state === "denied") return { state: "no-read" };
    if (federation.listing.state === "error")
      return {
        state: "error",
        error: new HttpError(federation.listing.status ?? 0, undefined),
        retry: federation.listing.retry,
      };
    return {
      state: "ok",
      stale: false,
      source: "federation",
      agents: listedParticipants(federation.listing.catalog),
      myParticipantId,
    };
  }

  if (!federated && federatedLoading) return { state: "loading" };
  if (!federated && federatedError)
    return { state: "error", error: federatedError, retry: retryCatalog };
  if (!federated) return { state: "loading" };

  const agents = federated.filter((p) => p.participant_type === "Agent");

  return {
    state: "ok",
    stale: !!(participantsError || federatedError),
    source: "authority",
    agents,
    myParticipantId,
  };
};
