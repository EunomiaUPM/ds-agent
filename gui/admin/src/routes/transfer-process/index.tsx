import { firstPage, pageCache, preparePage } from "@/navigation";
import { getGetTransferProcessesQueryOptions } from "shared/src/data/orval/transfers/transfers";
import { RecordFilters } from "shared/src/components/RecordFilters";
import { recordParams } from "shared/src/lib/recordFilters";
import { ProcessId } from "shared/src/components/identity/ProcessId";
import React from "react";
import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { keepPreviousData } from "@tanstack/react-query";
import { useGetTransferProcesses } from "shared/src/data/orval/transfers/transfers";
import { GetTransferProcessesParams, TransferProcessDto } from "shared/src/data/orval/model";
import { QueryTable } from "shared/src/components/QueryTable";
import { PageLayout } from "@eunomia/ui";
import { PageHeader } from "@eunomia/ui";
import { Badge } from "@eunomia/ui";
import { FormatDate, RelativeTime } from "@eunomia/ui";
import { SegmentedControl } from "@eunomia/ui";
import { ParticipantLabel } from "@eunomia/ui";
import { Identifier } from "@eunomia/ui";
import { DatasetLabel } from "shared/src/components/identity/DatasetLabel";
import { useAgreementDirectory } from "shared/src/data/useAgreementDirectory";
import { useDatasetDirectory } from "shared/src/data/useDatasetDirectory";
import { TransferProcessActions } from "shared/src/components/actions/TransferProcessActions";
import { TransferProcessBusinessActions } from "shared/src/components/actions/TransferProcessBusinessActions";
import { ACTIONS_MODE_OPTIONS, useActionsMode } from "shared/src/hooks/useActionsMode";
import { useTableQueryParams } from "@eunomia/ui";

export const Route = createFileRoute("/transfer-process/")({
  loader: ({ context: { queryClient }, location }) => {
    if (location.searchStr) return;
    return preparePage(
      queryClient.prefetchQuery({
        ...getGetTransferProcessesQueryOptions(firstPage),
        ...pageCache,
      }),
    );
  },
  component: TransfersPage,
});

const STATES = ["REQUESTED", "STARTED", "SUSPENDED", "COMPLETED", "TERMINATED"];

function TransfersPage() {
  const navigate = useNavigate();
  const open = (id: string) =>
    navigate({ to: "/transfer-process/$transferProcessId", params: { transferProcessId: id } });
  const [mode, setMode] = useActionsMode();
  const {
    params,
    apiParams: raw,
    onQueryChange,
  } = useTableQueryParams({
    defaultLimit: 10,
    defaultSort: "created_at_desc",
  });
  const apiParams = recordParams("transfer-process", raw);
  const { search: _search, ...queryParams } = apiParams;

  const { data, isFetching, isPending, isError, refetch } = useGetTransferProcesses(
    queryParams as GetTransferProcessesParams,
    {
      query: { staleTime: pageCache.staleTime, placeholderData: keepPreviousData },
    },
  );
  const page = data?.status === 200 ? data.data : undefined;
  // Transfers carry only the agreement id: agreements then datasets, one batch call each.
  const agreements = useAgreementDirectory(
    page?.items.map((tp) => tp.correlation.agreementId) ?? [],
  );
  const datasets = useDatasetDirectory([...agreements.byId.values()].map((a) => a.target));

  return (
    <PageLayout>
      <PageHeader
        className="contract-heading"
        title="Transfers"
        description="Data transfers run under an agreement, through the embedded dataplane (DSP 9)."
        actions={
          <SegmentedControl
            value={mode}
            onChange={setMode}
            options={ACTIONS_MODE_OPTIONS}
            ariaLabel="Actions mode"
          />
        }
      />
      <QueryTable<TransferProcessDto>
        data={page}
        className="transfer-list table-fixed [&_td]:overflow-hidden"
        serverSide
        toolbarActions={
          <RecordFilters kind="transfer-process" params={params} onQueryChange={onQueryChange} />
        }
        pending={isPending}
        failed={isError || (!isPending && data?.status !== 200)}
        retry={refetch}
        loading={isFetching}
        queryParams={params}
        onQueryChange={onQueryChange}
        keyExtractor={(tp) => tp.id}
        onRowClick={(item) => open(item.id)}
        searchable={false}
        emptyMessage="No transfers yet. Request one from an active agreement."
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
              { label: "Provider", value: "provider" },
              { label: "Consumer", value: "consumer" },
            ],
          },
        ]}
        columns={[
          {
            header: "Dataset",
            cell: (tp) => {
              const agreement = agreements.byId.get(tp.correlation.agreementId ?? "");
              if (!agreements.isLoading && !agreement) {
                return <Identifier value={tp.correlation.agreementId} />;
              }
              return (
                <DatasetLabel
                  id={agreement?.target}
                  loading={agreements.isLoading}
                  directory={datasets}
                  compact
                />
              );
            },
          },
          {
            header: "Counterparty",
            className: "w-40",
            cell: (tp) => <ParticipantLabel id={tp.correlation.peerParticipantId} compact />,
          },
          {
            header: "My role",
            className: "w-[5.5rem] whitespace-nowrap",
            cell: (tp) => {
              const role = tp.role === "provider" ? "Provider" : "Consumer";
              return (
                <Badge variant="role" dsrole={role} size="sm">
                  {role}
                </Badge>
              );
            },
          },
          {
            header: "State",
            className: "w-28",
            cell: (tp) => (
              <Badge variant="status" state={tp.state} size="sm">
                {tp.state}
              </Badge>
            ),
          },
          {
            header: "Transfer",
            className: "w-28",
            cell: (tp) => <ProcessId open={() => open(tp.id)} id={tp.id} items={page?.items} />,
          },
          {
            header: "Last change",
            className: "w-36 whitespace-nowrap",
            cell: (tp) => (
              <RelativeTime date={tp.updatedAt} className="whitespace-nowrap text-foreground-300" />
            ),
          },
          {
            header: "Requested",
            className: "w-36 whitespace-nowrap",
            accessorKey: "createdAt",
            sortKey: "created_at",
            cell: (tp) => <FormatDate date={tp.createdAt} />,
          },
          {
            header: "",
            className: "w-[16.75rem] text-right",
            cell: (tp) => (
              <span
                onClick={(e: React.MouseEvent) => e.stopPropagation()}
                className="inline-flex h-7 items-center justify-end"
              >
                {mode === "business" ? (
                  <TransferProcessBusinessActions process={tp} tiny={true} />
                ) : (
                  <TransferProcessActions process={tp} tiny={true} />
                )}
              </span>
            ),
          },
        ]}
      />
    </PageLayout>
  );
}
