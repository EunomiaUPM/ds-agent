import { useLocation } from "@tanstack/react-router";
/**
 * AppSidebar.tsx
 *
 * Main navigation sidebar of the admin console, grouped by what the operator is doing.
 */

import { AppShellSidebar } from "@eunomia/ui";
import { DevMode } from "./DevMode";
import { NAV_GROUPS } from "./navigation";

declare module "@tanstack/react-router" {
  interface HistoryState {
    fromMyCatalog?: boolean;
  }
}

export function AppSidebar() {
  const localDataset = useLocation({
    select: (location) => location.state.fromMyCatalog && location.pathname.includes("/dataset/"),
  });
  return (
    <AppShellSidebar
      productName="DS-Agent"
      activePath={localDataset ? "/my-catalog" : undefined}
      homeTo="/"
      navGroups={NAV_GROUPS}
      footerSlot={<DevMode />}
      footerClassName={import.meta.env.VITE_ROUTER_DEVTOOLS === "true" ? "p-2 pb-12" : "p-2"}
    />
  );
}
