import { PublicAgreementLink } from "shared/src/components/catalog/PublishedDocument";
import { firstPage, pageCache, preparePage } from "@eunomia/ui";
import { getGetAgreementsQueryOptions } from "shared/src/data/orval/negotiations/negotiations";
import { RecordFilters } from "shared/src/components/RecordFilters";
import { recordParams } from "shared/src/lib/recordFilters";
import { ProcessId } from "@eunomia/ui";
import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { keepPreviousData } from "@tanstack/react-query";
import { useGetAgreements } from "shared/src/data/orval/negotiations/negotiations";
import { AgreementDto } from "shared/src/data/orval/model";
import { QueryTable } from "@eunomia/ui";
import { FormatDate } from "@eunomia/ui";
import { Badge } from "@eunomia/ui";
import { PageLayout } from "@eunomia/ui";
import { PageHeader } from "@eunomia/ui";
import { ParticipantLabel } from "@eunomia/ui";
import { DatasetLabel } from "shared/src/components/identity/DatasetLabel";

import { useParticipantDirectory } from "shared/src/data/useParticipantDirectory";
import { useDatasetDirectory } from "shared/src/data/useDatasetDirectory";
import { useTableQueryParams } from "@eunomia/ui";

export const Route = createFileRoute("/agreements/")({
  loader: ({ context: { queryClient }, location }) => {
    if (location.searchStr) return;
    return preparePage(
      queryClient.prefetchQuery({ ...getGetAgreementsQueryOptions(firstPage), ...pageCache }),
    );
  },
  component: RouteComponent,
});

function RouteComponent() {
  const navigate = useNavigate();
  const open = (id: string) =>
    navigate({ to: "/agreements/$agreementId", params: { agreementId: id } });
  const { self, isSelf } = useParticipantDirectory();
  const {
    params,
    apiParams: raw,
    onQueryChange,
  } = useTableQueryParams({
    defaultLimit: 10,
    defaultSort: "created_at_desc",
  });
  const apiParams = recordParams("agreements", raw);

  // The role filter maps to the participant column this agent fills.
  const { role, ...rest } = apiParams;
  const queryParams = {
    ...rest,
    ...(!raw.peer && role === "Provider" && self && { providerId: self.participant_id }),
    ...(!raw.peer && role === "Consumer" && self && { consumerId: self.participant_id }),
  };

  const {
    data: response,
    isFetching,
    isPending,
    isError,
    refetch,
  } = useGetAgreements(queryParams, {
    query: { staleTime: pageCache.staleTime, placeholderData: keepPreviousData },
  });
  const page = response?.status === 200 ? response.data : undefined;
  const datasets = useDatasetDirectory(page?.items.map((a) => a.target) ?? []);

  return (
    <PageLayout>
      <PageHeader
        className="contract-heading"
        title="Agreements"
        description="Contract agreements reached through finalized negotiations (DSP 8.1)."
      />
      <QueryTable<AgreementDto>
        data={page}
        className="agreement-list table-fixed [&_td]:overflow-hidden"
        serverSide
        toolbarActions={
          <RecordFilters kind="agreements" params={params} onQueryChange={onQueryChange} />
        }
        pending={isPending}
        failed={isError || (!isPending && response?.status !== 200)}
        retry={refetch}
        loading={isFetching}
        queryParams={params}
        onQueryChange={onQueryChange}
        keyExtractor={(a) => a.id}
        onRowClick={(item) => open(item.id)}
        searchable={false}
        emptyMessage="No agreements yet. They appear when a negotiation is finalized."
        filters={[
          {
            id: "state",
            label: "State",
            options: ["Requested", "Active", "Fulfilled", "Expired", "Revoked"].map((label) => ({
              label,
              value: label.toUpperCase(),
            })),
          },
          ...(raw.peer
            ? []
            : [
                {
                  id: "role",
                  label: "My role",
                  options: [
                    { label: "Provider", value: "Provider" },
                    { label: "Consumer", value: "Consumer" },
                  ],
                },
              ]),
        ]}
        columns={[
          {
            header: "Dataset",
            cell: (a) => <DatasetLabel id={a.target} directory={datasets} />,
          },
          {
            header: "Counterparty",
            cell: (a) => (
              <ParticipantLabel
                id={
                  isSelf(a.providerParticipantId)
                    ? a.consumerParticipantId
                    : a.providerParticipantId
                }
                compact
              />
            ),
          },
          {
            header: "My role",
            className: "w-28 whitespace-nowrap",
            cell: (a) => {
              const r = isSelf(a.providerParticipantId) ? "Provider" : "Consumer";
              return (
                <Badge variant="role" dsrole={r} size="sm">
                  {r}
                </Badge>
              );
            },
          },
          {
            header: "State",
            className: "w-36",
            cell: (a) => {
              const consumerSide = !isSelf(a.providerParticipantId);
              return (
                <span
                  className="inline-flex items-center gap-1.5"
                  title={
                    consumerSide
                      ? "Local consumer record; authoritative runtime state and quotas live on the provider."
                      : undefined
                  }
                >
                  <Badge variant="status" state={a.state} size="sm">
                    {a.state}
                  </Badge>
                  {consumerSide && <span className="text-2xs text-muted-foreground">local</span>}
                </span>
              );
            },
          },
          {
            header: "Agreement",
            cell: (a) => (
              <span className="flex min-w-0 items-center gap-1">
                <ProcessId open={() => open(a.id)} id={a.id} items={page?.items} />
                <PublicAgreementLink agreement={a} compact />
              </span>
            ),
          },
          {
            header: "Agreed",
            className: "w-36 whitespace-nowrap",
            accessorKey: "createdAt",
            sortKey: "created_at",
            cell: (a) => <FormatDate date={a.createdAt} />,
          },
        ]}
      />
    </PageLayout>
  );
}
