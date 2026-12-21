import { firstPage, pageCache, preparePage } from "@eunomia/ui";
import { getGetAllParticipantsQueryOptions } from "shared/src/data/orval/participants/participants";
/**
 * participants/index.tsx
 *
 * This agent, read from /mates/myself, and the participants it has stored.
 */

import { createFileRoute, Link, useNavigate } from "@tanstack/react-router";
import { Library, ShieldCheck, Network, Plus } from "lucide-react";
import { Button, CountBadge, FormatDate } from "@eunomia/ui";

import { QueryTable } from "@eunomia/ui";
import { Badge, BadgeRole } from "@eunomia/ui";

import { PageLayout } from "@eunomia/ui";
import { PageHeader } from "@eunomia/ui";

import { FieldGrid, Identifier } from "@eunomia/ui";
import { useGetAllParticipants } from "shared/data/orval/participants/participants";

import { ParticipantDto } from "shared/data/orval/model/participantDto";
import { useTableQueryParams } from "@eunomia/ui";

import { keepPreviousData } from "@tanstack/react-query";
import { useMyself } from "shared/src/data/useMyself";

type Participant = ParticipantDto;

// =============================================================================
// ROUTE
// =============================================================================

/**
 * Route definition for /participants/
 */
export const Route = createFileRoute("/participants/")({
  loader: ({ context: { queryClient }, location }) => {
    if (location.searchStr) return;
    return preparePage(
      queryClient.prefetchQuery({ ...getGetAllParticipantsQueryOptions(firstPage), ...pageCache }),
    );
  },
  component: RouteComponent,
});

function RouteComponent() {
  const {
    params: queryParams,
    apiParams,
    onQueryChange,
  } = useTableQueryParams({
    defaultLimit: 10,
    defaultSort: "created_at_desc",
  });

  const {
    data: participants,
    isPending,
    isFetching,
    isError,
    refetch,
  } = useGetAllParticipants(apiParams, {
    query: {
      staleTime: pageCache.staleTime,
      placeholderData: keepPreviousData,
    },
  });
  const myAgent = useMyself();
  const navigate = useNavigate();

  return (
    <PageLayout>
      <PageHeader
        title="Granted Participants"
        badge={
          participants?.status === 200 && participants.data.total != null ? (
            <CountBadge n={participants.data.total} showZero />
          ) : null
        }
        actions={
          <Button asChild size="sm">
            <Link to="/connections/sent/new">
              <Plus />
              New connection
            </Link>
          </Button>
        }
      />

      {myAgent && (
        <section aria-label="This agent" className="agent-summary">
          <FieldGrid
            columns={4}
            fields={[
              { label: "This agent", value: myAgent.participant_nick || "Unnamed agent" },
              {
                label: "Role",
                value: (
                  <Badge variant="role" dsrole={myAgent.participant_type as BadgeRole}>
                    {myAgent.participant_type}
                  </Badge>
                ),
              },
              { label: "DID", value: <Identifier value={myAgent.participant_id} tail={12} /> },
              {
                label: "Base URL",
                value: (
                  <span
                    title={myAgent.base_url ?? undefined}
                    className="block truncate font-mono text-xs"
                  >
                    {myAgent.base_url}
                  </span>
                ),
              },
            ]}
          />
        </section>
      )}

      <QueryTable<Participant>
        className="participant-list"
        pending={isPending}
        failed={isError || (!isPending && participants?.status !== 200)}
        retry={refetch}
        data={participants?.status === 200 ? participants.data : undefined}
        onRowClick={(p) =>
          navigate({
            to: "/participants/$participantId",
            params: { participantId: p.participant_id! },
          })
        }
        serverSide={true}
        loading={isFetching}
        queryParams={queryParams}
        onQueryChange={onQueryChange}
        keyExtractor={(p) => p.participant_id!}
        searchPlaceholder="Search name or DID"
        filters={[
          {
            id: "type",
            label: "Type",
            accessorKey: "participant_type",
            options: [
              { label: "Agent", value: "Agent" },
              { label: "Authority", value: "Authority" },
              { label: "Catalog", value: "Catalog" },
            ],
          },
        ]}
        columns={[
          {
            header: "Participant",
            accessorKey: "participant_nick",
            cell: (p) => (
              <Link
                to="/participants/$participantId"
                params={{ participantId: p.participant_id }}
                onClick={(e: React.MouseEvent) => e.stopPropagation()}
                className="inline-flex items-center gap-2 font-medium hover:underline"
              >
                {p.participant_type === "Authority" ? (
                  <ShieldCheck aria-hidden size={15} />
                ) : p.participant_type === "Catalog" ? (
                  <Library aria-hidden size={15} />
                ) : (
                  <Network aria-hidden size={15} />
                )}
                {p.participant_nick || "Unknown"}
              </Link>
            ),
          },
          {
            header: "Type",
            accessorKey: "participant_type",
            className: "w-32",
            cell: (p) => (
              <Badge variant="role" dsrole={p.participant_type as BadgeRole} size="sm">
                {p.participant_type}
              </Badge>
            ),
          },
          {
            header: "DID",
            accessorKey: "participant_id",
            cell: (p) => <Identifier value={p.participant_id} tail={12} />,
          },
          {
            header: "Last interaction",
            accessorKey: "last_interaction",
            sortKey: "last_interaction",
            className: "w-44 whitespace-nowrap",
            cell: (p: Participant) =>
              p.last_interaction ? <FormatDate date={p.last_interaction} /> : "Never",
          },
        ]}
      />
    </PageLayout>
  );
}
