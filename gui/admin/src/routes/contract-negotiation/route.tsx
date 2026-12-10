import { createFileRoute, Outlet } from "@tanstack/react-router";

const NotFound = () => {
  return <div>not found</div>;
};

const RouteComponent = () => <Outlet />;

/**
 * Contract Negotiation route layout and data loading.
 */
export const Route = createFileRoute("/contract-negotiation")({
  component: RouteComponent,
  notFoundComponent: NotFound,
});
