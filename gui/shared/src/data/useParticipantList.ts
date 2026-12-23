import { useQuery } from "@tanstack/react-query";
import { useGetAllParticipants } from "shared/src/data/orval/participants/participants";
import { customInstance, HttpError } from "shared/src/data/orval-mutator";
import { useMyself } from "shared/src/data/useMyself";

export interface ListedParticipant {
  participant_id: string;
  participant_nick: string;
  participant_type: string;
  base_url: string;
}

type ParticipantListResult =
  | { state: "loading" }
  | { state: "no-authority" }
  | { state: "error"; error: unknown; retry: () => void }
  | {
      state: "ok";
      stale: boolean;
      agents: ListedParticipant[];
      myParticipantId: string | undefined;
    };

const fetchParticipantList = async (authorityBaseUrl: string): Promise<ListedParticipant[]> => {
  const encoded = encodeURIComponent(authorityBaseUrl);
  const res = await customInstance<{
    status: number;
    data: ListedParticipant[];
  }>(`/participant-list/${encoded}`, { method: "GET" });
  if (res.status !== 200 || !Array.isArray(res.data)) {
    throw new HttpError(res.status, undefined);
  }
  return res.data;
};

export const useParticipantList = (): ParticipantListResult => {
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
    data: listed,
    isFetching: listLoading,
    refetch: retryList,
    error: listError,
  } = useQuery({
    queryKey: ["participant-list", authority?.base_url],
    queryFn: () => fetchParticipantList(authority!.base_url!),
    enabled: !!authority?.base_url,
    retry: (count, error) => count < 1 && !(error instanceof HttpError && error.status < 500),
  });

  if (!participantsResponse && participantsLoading) return { state: "loading" };
  if (participantsResponse?.status !== 200)
    return { state: "error", error: participantsError, retry: retryParticipants };
  if (!authority?.base_url) return { state: "no-authority" };
  if (!listed && listLoading) return { state: "loading" };
  if (!listed && listError) return { state: "error", error: listError, retry: retryList };
  if (!listed) return { state: "loading" };

  const agents = listed.filter((p) => p.participant_type === "Agent");

  return { state: "ok", stale: !!(participantsError || listError), agents, myParticipantId };
};
