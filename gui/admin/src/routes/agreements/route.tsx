import { createFileRoute, Outlet } from "@tanstack/react-router";

const NotFound = () => {
  return <div>not found</div>;
};

/**
 * Agreements route component.
 */
const RouteComponent = () => <Outlet />;

/**
 * Agreements route layout.
 */
export const Route = createFileRoute("/agreements")({
  component: RouteComponent,
  notFoundComponent: NotFound,
});
