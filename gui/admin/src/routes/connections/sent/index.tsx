import { firstPage, pageCache, prepareList } from "@eunomia/ui";
import { RecordFilters } from "shared/src/components/RecordFilters";
import { recordParams } from "shared/src/lib/recordFilters";
import { ArrowRight, Plus } from "lucide-react";
import { useState } from "react";
import { WizardEndDialog } from "@eunomia/ui";
import { QueryTable } from "@eunomia/ui";
import { PageSection } from "@eunomia/ui";
import { Badge } from "@eunomia/ui";
import { Button } from "@eunomia/ui";
import { FormatDate } from "@eunomia/ui";
import { formatUrn } from "@eunomia/ui";
import { grantBadgeState } from "shared/src/lib/grants";
import { customInstance } from "shared/src/data/orval-mutator";

import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { createFileRoute, Link } from "@tanstack/react-router";

/**
 * Maps the backend `sent_grant::Model` for AccessToken grants (peer connections we initiated).
 */
export interface SentGrant {
  id: string;
  participant_id: string;
  participant_nick: string;
  /** Role path the grant was created under, e.g. `/admin/upm`. */
  role: string;
  user_id: string;
  username?: string | null;
  visibility: string;
  grant_endpoint: string;
  kind: string;
  status: string;
  final_token?: string | null;
  requested?: boolean;
  vc_type_config?: string[] | null;
  vc_uri?: string | null;
  as_assigned_id?: string | null;
  auto: boolean;
  created_at: string;
  ended_at?: string | null;
}

import { useTableQueryParams } from "@eunomia/ui";

export const Route = createFileRoute("/connections/sent/")({
  loader: ({ context: { queryClient }, location }) => {
    if (location.searchStr) return;
    return prepareList(queryClient, ["peer-connection-sent"], () =>
      customInstance("/peer-connection/request/all", { method: "GET", params: firstPage }),
    );
  },
  component: SentConnectionsPage,
});

function SentConnectionsPage() {
  const {
    params: queryParams,
    apiParams: raw,
    onQueryChange,
  } = useTableQueryParams({
    defaultLimit: 10,
    defaultSort: "created_at_desc",
  });
  const apiParams = recordParams("sent", raw);

  const {
    data: response,
    isFetching,
    isPending,
    isError,
    refetch,
  } = useQuery({
    queryKey: ["peer-connection-sent", apiParams],
    queryFn: () =>
      customInstance<{ status: number; data: SentGrant[] | { items: SentGrant[] } }>(
        "/peer-connection/request/all",
        {
          method: "GET",
          params: apiParams,
        },
      ),
    staleTime: pageCache.staleTime,
    placeholderData: keepPreviousData,
  });

  const [showCongrats, setShowCongrats] = useState(false);

  return (
    <>
      <WizardEndDialog
        open={showCongrats}
        onClose={() => setShowCongrats(false)}
        title={"Congratulations"}
        sectionTitle="Connection with Participant Tutorial Completed"
        content={
          <>
            Congratulations — you are now connected to a new participant.
            <br />
            Now you can explore their catalog and datasets.
          </>
        }
        actionHref={"/catalog"}
        actionLabel={"See catalog"}
      />

      <PageSection
        title="Outgoing Requests"
        action={
          <Link to="/connections/sent/new">
            <Button size="sm">
              <Plus className="mr-2 h-4 w-4" />
              New connection
            </Button>
          </Link>
        }
      >
        <QueryTable<SentGrant>
          className="text-sm text-text"
          data={response?.status === 200 ? response.data : undefined}
          serverSide
          toolbarActions={
            <RecordFilters kind="sent" params={queryParams} onQueryChange={onQueryChange} />
          }
          pending={isPending}
          failed={isError || (!isPending && response?.status !== 200)}
          retry={refetch}
          loading={isFetching}
          queryParams={queryParams}
          onQueryChange={onQueryChange}
          keyExtractor={(r) => r.id}
          emptyMessage="No outgoing connections yet"
          searchPlaceholder="Search by peer or ID"
          filters={[
            {
              id: "status",
              label: "Status",
              accessorKey: "status",
              options: [
                { label: "Processing", value: "Processing" },
                { label: "Pending", value: "Pending" },
                { label: "Approved", value: "Approved" },
                { label: "Finalized", value: "Finalized" },
              ],
            },
          ]}
          columns={[
            {
              header: "Provider",
              accessorKey: "participant_nick",
              cell: (r) =>
                r.participant_id ? (
                  <Link
                    className="hover:underline"
                    to="/participants/$participantId"
                    params={{ participantId: r.participant_id }}
                    onClick={(e: React.MouseEvent) => e.stopPropagation()}
                  >
                    {r.participant_nick || formatUrn(r.participant_id)}
                  </Link>
                ) : (
                  r.participant_nick || "—"
                ),
            },
            {
              header: "Status",
              accessorKey: "status",
              cell: (r) => (
                <Badge variant="status" state={grantBadgeState(r.status)}>
                  {r.status || "-"}
                </Badge>
              ),
            },
            {
              header: "Visibility",
              accessorKey: "visibility",
              cell: (r) => <Badge variant="info">{r.visibility || "-"}</Badge>,
            },
            {
              header: "Created at",
              accessorKey: "created_at",
              sortKey: "created_at",
              cell: (r) => (r.created_at ? <FormatDate date={r.created_at} /> : "-"),
            },
            {
              header: "Request ID",
              accessorKey: "id",
              cell: (r) => <Badge variant="info">{formatUrn(r.id)}</Badge>,
            },
            {
              header: "Context",
              cell: (r) => (
                <details className="text-xs">
                  <summary className="cursor-pointer">Request info</summary>
                  <dl className="mt-2 grid grid-cols-2 gap-1">
                    <dt>Created by</dt>
                    <dd>{r.username || r.user_id || "—"}</dd>
                    <dt>Role</dt>
                    <dd>{r.role || "—"}</dd>
                    <dt>Auto</dt>
                    <dd>{r.auto ? "On" : "Off"}</dd>
                    <dt>Origin</dt>
                    <dd>{r.requested === false ? "Response" : "Request"}</dd>
                  </dl>
                </details>
              ),
            },
            {
              header: "Details",
              sortable: false,
              searchable: false,
              cell: (r) => (
                <Link to="/connections/sent/request-details" search={{ requestId: r.id }}>
                  <Button variant="link">
                    Details
                    <ArrowRight />
                  </Button>
                </Link>
              ),
            },
          ]}
        />
      </PageSection>
    </>
  );
}
