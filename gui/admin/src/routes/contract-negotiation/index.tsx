import { firstPage, pageCache, preparePage } from "@/navigation";
import { getGetNegotiationProcessesQueryOptions } from "shared/src/data/orval/negotiations/negotiations";
import { RecordFilters } from "shared/src/components/RecordFilters";
import { recordParams } from "shared/src/lib/recordFilters";
import { ProcessId } from "shared/src/components/identity/ProcessId";
import React from "react";
import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { keepPreviousData } from "@tanstack/react-query";
import { useGetNegotiationProcesses } from "shared/src/data/orval/negotiations/negotiations";
import { GetNegotiationProcessesParams, NegotiationProcessDto } from "shared/src/data/orval/model";
import { QueryTable } from "shared/src/components/QueryTable";
import { PageLayout } from "@eunomia/ui";
import { PageHeader } from "@eunomia/ui";
import { Badge } from "@eunomia/ui";
import { FormatDate, RelativeTime } from "@eunomia/ui";
import { SegmentedControl } from "@eunomia/ui";
import { ParticipantLabel } from "@eunomia/ui";

import { ContractNegotiationActions } from "shared/src/components/actions/ContractNegotiationActions";
import { ContractNegotiationBusinessActions } from "shared/src/components/actions/ContractNegotiationBusinessActions";
import { ACTIONS_MODE_OPTIONS, useActionsMode } from "shared/src/hooks/useActionsMode";
import { useTableQueryParams } from "@eunomia/ui";

export const Route = createFileRoute("/contract-negotiation/")({
  loader: ({ context: { queryClient }, location }) => {
    if (location.searchStr) return;
    return preparePage(
      queryClient.prefetchQuery({
        ...getGetNegotiationProcessesQueryOptions(firstPage),
        ...pageCache,
      }),
    );
  },
  component: NegotiationsPage,
});

const STATES = [
  "REQUESTED",
  "OFFERED",
  "ACCEPTED",
  "AGREED",
  "VERIFIED",
  "FINALIZED",
  "TERMINATED",
];

function NegotiationsPage() {
  const navigate = useNavigate();
  const open = (id: string) =>
    navigate({ to: "/contract-negotiation/$cnProcess", params: { cnProcess: id } });
  const [mode, setMode] = useActionsMode();
  const {
    params,
    apiParams: raw,
    onQueryChange,
  } = useTableQueryParams({
    defaultLimit: 10,
    defaultSort: "created_at_desc",
  });
  const apiParams = recordParams("contract-negotiation", raw);
  const { search: _search, ...queryParams } = apiParams;

  const { data, isFetching, isPending, isError, refetch } = useGetNegotiationProcesses(
    queryParams as GetNegotiationProcessesParams,
    {
      query: { staleTime: pageCache.staleTime, placeholderData: keepPreviousData },
    },
  );
  const page = data?.status === 200 ? data.data : undefined;

  return (
    <PageLayout>
      <PageHeader
        className="contract-heading"
        title="Contract negotiations"
        description="Offers and agreements negotiated with other participants (DSP 8)."
        actions={
          <SegmentedControl
            value={mode}
            onChange={setMode}
            options={ACTIONS_MODE_OPTIONS}
            ariaLabel="Actions mode"
          />
        }
      />
      <QueryTable<NegotiationProcessDto>
        data={page}
        className="table-fixed [&_td]:overflow-hidden"
        serverSide
        toolbarActions={
          <RecordFilters
            kind="contract-negotiation"
            params={params}
            onQueryChange={onQueryChange}
          />
        }
        pending={isPending}
        failed={isError || (!isPending && data?.status !== 200)}
        retry={refetch}
        loading={isFetching}
        queryParams={params}
        onQueryChange={onQueryChange}
        keyExtractor={(p) => p.id}
        onRowClick={(item) => open(item.id)}
        searchable={false}
        emptyMessage="No negotiations yet. Request a dataset from a participant's catalog to start one."
        filters={[
          {
            id: "state",
            label: "State",
            options: [
              ...STATES.map((s) => ({ label: s.charAt(0) + s.slice(1).toLowerCase(), value: s })),
            ],
          },
          {
            id: "role",
            label: "My role",
            options: [
              { label: "Provider", value: "Provider" },
              { label: "Consumer", value: "Consumer" },
            ],
          },
        ]}
        columns={[
          {
            header: "Counterparty",
            cell: (p) => <ParticipantLabel id={p.correlation.peerParticipantId} compact />,
          },
          {
            header: "My role",
            className: "w-28 whitespace-nowrap",
            cell: (p) => (
              <Badge variant="role" dsrole={p.role} size="sm">
                {p.role}
              </Badge>
            ),
          },
          {
            header: "State",
            className: "w-32",
            cell: (p) => (
              <Badge variant="status" state={p.state} size="sm">
                {p.state}
              </Badge>
            ),
          },
          {
            header: "Negotiation",
            cell: (p) => <ProcessId open={() => open(p.id)} id={p.id} items={page?.items} />,
          },
          {
            header: "Last change",
            className: "w-36 whitespace-nowrap",
            cell: (p) => (
              <RelativeTime date={p.updatedAt} className="whitespace-nowrap text-foreground-300" />
            ),
          },
          {
            header: "Started",
            className: "w-36 whitespace-nowrap",
            accessorKey: "createdAt",
            sortKey: "created_at",
            cell: (p) => <FormatDate date={p.createdAt} />,
          },
          {
            header: "",
            className: "w-48 text-right",
            cell: (p) => (
              <span
                onClick={(e: React.MouseEvent) => e.stopPropagation()}
                className="inline-flex h-7 items-center justify-end"
              >
                {mode === "business" ? (
                  <ContractNegotiationBusinessActions process={p} tiny={true} />
                ) : (
                  <ContractNegotiationActions process={p} tiny={true} />
                )}
              </span>
            ),
          },
        ]}
      />
    </PageLayout>
  );
}
