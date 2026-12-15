import { useQuery } from "@tanstack/react-query";
import { useGetAllParticipants } from "shared/src/data/orval/participants/participants";
import { customInstance, HttpError } from "shared/src/data/orval-mutator";
import { useMyself } from "shared/src/data/useMyself";

export interface FederatedParticipant {
  participant_id: string;
  participant_nick: string;
  participant_type: string;
  base_url: string;
  vc_uri?: string | null;
  is_vc_issued?: boolean;
  saved_at?: string;
  last_interaction?: string;
}

type FederatedCatalogResult =
  | { state: "loading" }
  | { state: "no-authority" }
  | { state: "error"; error: unknown; retry: () => void }
  | {
      state: "ok";
      stale: boolean;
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

  const {
    data: federated,
    isFetching: federatedLoading,
    refetch: retryCatalog,
    error: federatedError,
  } = useQuery({
    queryKey: ["federated-catalog", authority?.base_url],
    queryFn: () => fetchFederatedCatalog(authority!.base_url!),
    enabled: !!authority?.base_url,
    retry: (count, error) => count < 1 && !(error instanceof HttpError && error.status < 500),
  });

  if (!participantsResponse && participantsLoading) return { state: "loading" };
  if (participantsResponse?.status !== 200)
    return { state: "error", error: participantsError, retry: retryParticipants };
  if (!authority?.base_url) return { state: "no-authority" };
  if (!federated && federatedLoading) return { state: "loading" };
  if (!federated && federatedError)
    return { state: "error", error: federatedError, retry: retryCatalog };
  if (!federated) return { state: "loading" };

  const agents = federated.filter((p) => p.participant_type === "Agent");

  return { state: "ok", stale: !!(participantsError || federatedError), agents, myParticipantId };
};
