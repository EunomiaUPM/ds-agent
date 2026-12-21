import { QuickNavigation, walletShortcuts } from "@eunomia/ui";
import { Plus, FileUp } from "lucide-react";
import { useEffect } from "react";
import { useLocation } from "@tanstack/react-router";
import { NAV_GROUPS } from "./navigation";
/**
 * header.tsx
 *
 * Main application header component with dynamic breadcrumb navigation
 * and user action controls, powered by @eunomia/ui's AppShellHeader.
 */

import { Link } from "@tanstack/react-router";
import { ExternalLink, Radio } from "lucide-react";
import { AppShellHeader, type SessionUser } from "@eunomia/ui";
import { NotificationBell } from "@eunomia/ui/events";
import { EventTopics } from "shared/src/lib/eventTopics";

export const Header = ({
  user,
  onSignOut,
}: { user?: SessionUser | null; onSignOut?: () => void } = {}) => {
  const path = useLocation({ select: (l) => l.pathname });
  useEffect(() => {
    const current = NAV_GROUPS.flatMap((g) => g.items)
      .filter((item) => path === item.url || path.startsWith((item.section ?? item.url) + "/"))
      .sort((a, b) => b.url.length - a.url.length)[0];
    document.title = (current?.title ?? "Overview") + " · Eunomia DS-Agent";
  }, [path]);
  const handleSignOut = () => {
    onSignOut?.();
  };

  return (
    <AppShellHeader
      routeLabels={{
        authority: "Credential Requests",
        oidc4vp: "Present credentials",
        oidc4vci: "Receive credential",
        info: "Overview",
        did: "Identifiers (DID)",
        catalog: "Dataspace Catalog",
        participants: "Granted Participants",
        "my-catalog": "My Catalog",
        connectors: "Connector Templates",
        schemas: "Data Schemas",
        policies: "Policy Library",
      }}
      user={user}
      onSignOut={handleSignOut}
      rightActionsSlot={
        <>
          <QuickNavigation
            groups={NAV_GROUPS}
            shortcuts={[
              { title: "New connection", url: "/connections/sent/new", icon: Plus },
              { title: "New dataset", url: "/my-catalog/new", icon: Plus },
              { title: "Import DCAT", url: "/my-catalog/import", icon: FileUp },
              ...walletShortcuts,
            ]}
          />
          <NotificationBell topics={EventTopics} feedTo="/events/feed" />
        </>
      }
      quickLinksSlot={
        <Link
          to="/events/feed"
          className="flex items-center justify-between px-2.5 py-1.5 rounded-md text-xs text-text hover:text-text hover:bg-surface-2 transition-colors"
        >
          <span className="flex items-center gap-2">
            <Radio className="h-3.5 w-3.5 text-emerald-700 dark:text-emerald-400" />
            Live Event Bus
          </span>
          <ExternalLink className="h-3 w-3 opacity-40" />
        </Link>
      }
    />
  );
};
