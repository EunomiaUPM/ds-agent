import { createFileRoute, Outlet } from "@tanstack/react-router";

const NotFound = () => {
  return <div>not found</div>;
};

const RouteComponent = () => <Outlet />;

/**
 * Transfer Process route layout and data loading.
 */
export const Route = createFileRoute("/transfer-process")({
  component: RouteComponent,
  notFoundComponent: NotFound,
});
