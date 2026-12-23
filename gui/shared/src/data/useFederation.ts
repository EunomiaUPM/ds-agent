// The federated catalog this connector is configured with (G1 enrollment, G3 read), through the
// catalog agent. Not configured: the catalog browser keeps the authority's directory.

import type { FederatedCatalog } from "./orval/model/federatedCatalog";
import type { Federation } from "./orval/model/federation";
import { useGetFederatedParticipants, useGetFederation } from "./orval/federation/federation";

/** The listing, readable only with read access (G3). */
export type FederatedListing =
  | { state: "loading" }
  | { state: "denied" }
  | { state: "error"; status?: number; retry: () => void }
  | { state: "ok"; catalog: FederatedCatalog };

export type FederationState =
  | { state: "loading" }
  | { state: "none" }
  | { state: "error"; status?: number; retry: () => void }
  | { state: "ready"; info: Federation; listing: FederatedListing };

export const useFederation = (): FederationState => {
  const describe = useGetFederation({ query: { retry: false, staleTime: 60_000 } });
  const info = describe.data?.status === 200 ? describe.data.data : undefined;
  const read = useGetFederatedParticipants({ query: { enabled: !!info, retry: false } });

  if (describe.isLoading) return { state: "loading" };
  if (describe.data?.status === 404) return { state: "none" };
  if (!info)
    return { state: "error", status: describe.data?.status, retry: () => void describe.refetch() };

  const listing: FederatedListing =
    read.data?.status === 200
      ? { state: "ok", catalog: read.data.data }
      : read.data?.status === 403
        ? { state: "denied" }
        : read.isLoading || !read.data
          ? read.error
            ? { state: "error", retry: () => void read.refetch() }
            : { state: "loading" }
          : { state: "error", status: read.data.status, retry: () => void read.refetch() };
  return { state: "ready", info, listing };
};
