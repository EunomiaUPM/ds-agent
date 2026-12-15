import { createFileRoute, Outlet } from "@tanstack/react-router";
import { getGetParticipantByIdQueryOptions } from "shared/src/data/orval/participants/participants";
import { encodePathId, pathIdParams } from "@eunomia/ui";

const NotFound = () => {
  return <div>not found</div>;
};

/**
 * Route for specific participant details layout.
 */
export const Route = createFileRoute("/participants/$participantId")({
  params: pathIdParams("participantId"),
  component: Outlet,
  notFoundComponent: NotFound,
  loader: ({ context: { queryClient }, params: { participantId } }) => {
    return queryClient.ensureQueryData(
      getGetParticipantByIdQueryOptions(encodePathId(participantId)),
    );
  },
});
