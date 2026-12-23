import { useGetAllParticipants } from "shared/src/data/orval/participants/participants";
import { HttpError } from "shared/src/data/orval-mutator";
import type { CrawlStatus } from "shared/src/data/orval/model/crawlStatus";
import { useFederation } from "shared/src/data/useFederation";
import { listedParticipants } from "shared/src/lib/federation";

export interface ListedParticipant {
  participant_id: string;
  participant_nick: string;
  participant_type: string;
  base_url: string;
  /** When it enrolled in the federated catalog. */
  enrolled_at?: string;
  /** How the federated catalog last crawled the participant. */
  crawl?: CrawlStatus;
  /** The copy of its catalog the federated catalog crawled: to browse, never to negotiate with. */
  federated_catalog?: Record<string, unknown>;
}

type ParticipantListResult =
  | { state: "loading" }
  /** Not joined: the federated catalog asks for a credential of the dataspace. */
  | { state: "no-authority" }
  /** This connector has no federated catalog configured. */
  | { state: "no-catalog" }
  /** The federated catalog does not let this user read it yet. */
  | { state: "no-read" }
  | { state: "error"; error: unknown; retry: () => void }
  | { state: "ok"; agents: ListedParticipant[] };

/** The participants to browse, once joined: those enrolled in the federated catalog. There is no
 *  other directory: what is not enrolled there is reached by its URL. */
export const useParticipantList = (): ParticipantListResult => {
  const federation = useFederation();
  const { data, isFetching, error, refetch } = useGetAllParticipants({ limit: 100 });

  if (federation.state === "loading" || (!data && isFetching)) return { state: "loading" };
  if (data?.status !== 200) return { state: "error", error, retry: refetch };
  if (!data.data.items.some((p) => p.participant_type === "Authority" && p.base_url))
    return { state: "no-authority" };

  if (federation.state === "none") return { state: "no-catalog" };
  if (federation.state === "error") return failed(federation);
  switch (federation.listing.state) {
    case "loading":
      return { state: "loading" };
    case "denied":
      return { state: "no-read" };
    case "error":
      return failed(federation.listing);
    case "ok":
      return { state: "ok", agents: listedParticipants(federation.listing.catalog) };
  }
};

const failed = ({ status, retry }: { status?: number; retry: () => void }) => ({
  state: "error" as const,
  error: new HttpError(status ?? 0, undefined),
  retry,
});
