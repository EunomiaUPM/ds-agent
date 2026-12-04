import React, { Suspense, lazy, useCallback, useEffect, useState } from "react";
import { QueryClient } from "@tanstack/react-query";
import { createRootRouteWithContext, Outlet } from "@tanstack/react-router";
import { Loader2 } from "lucide-react";
import {
  GeneralErrorComponent,
  GlobalLoadingIndicator,
  loadSession,
  ParticipantDirectoryProvider,
  type SessionUser,
  SidebarInset,
  SidebarProvider,
  SignInScreen,
  signOut,
  Toaster,
  UNAUTHORIZED_EVENT,
} from "@eunomia/ui";
import { AppSidebar } from "shared/src/components/AppSidebar";
import { TestCertificateBanner } from "../components/keystore/IdentityCertificate";
import { Header } from "shared/src/components/header";
import { LiveProvider } from "@eunomia/ui/events";
import { EVENT_INVALIDATIONS, liveEventsUrl } from "shared/src/lib/eventTopics";
import { useParticipantDirectory } from "shared/src/data/useParticipantDirectory";

// Dev only: a production build neither renders nor bundles the router devtools.
const TanStackRouterDevtools = import.meta.env.PROD
  ? () => null
  : lazy(() =>
      import("@tanstack/router-devtools").then((m) => ({ default: m.TanStackRouterDevtools })),
    );

export const Route = createRootRouteWithContext<{
  queryClient: QueryClient;
  api_gateway: string;
}>()({
  component: RootComponent,
  errorComponent: GeneralErrorComponent,
});

/** `undefined` while asking the gateway; `null` when there is no session. */
type SessionState = SessionUser | null | undefined;

function AuthenticatedDirectoryBridge({ children }: { children: React.ReactNode }) {
  const { byId, isSelf } = useParticipantDirectory();
  const resolveParticipant = useCallback(
    (id: string) => {
      const found = byId.get(id);
      return {
        nick: found?.participant_nick,
        isSelf: isSelf(id),
      };
    },
    [byId, isSelf],
  );

  return (
    <ParticipantDirectoryProvider value={resolveParticipant}>
      {children}
    </ParticipantDirectoryProvider>
  );
}

function RootComponent() {
  const [user, setUser] = useState<SessionState>(undefined);

  useEffect(() => {
    loadSession().then(setUser);
    const handleUnauthorized = () => setUser(null);
    window.addEventListener(UNAUTHORIZED_EVENT, handleUnauthorized);
    return () => window.removeEventListener(UNAUTHORIZED_EVENT, handleUnauthorized);
  }, []);

  if (user === undefined) {
    return (
      <div className="flex h-screen w-full items-center justify-center">
        <Loader2 className="h-8 w-8 animate-spin text-brand-sky" />
      </div>
    );
  }

  if (user === null) {
    return <SignInScreen title="Eunomia DS-Agent Admin" />;
  }

  return (
    <AuthenticatedDirectoryBridge>
      <LiveProvider transport="websocket" url={liveEventsUrl} invalidations={EVENT_INVALIDATIONS}>
        <SidebarProvider>
          <AppSidebar />
          <SidebarInset>
            <Header user={user} onSignOut={signOut} />
            <div className="flex flex-1 flex-col gap-4 px-3 pt-1 pb-4 items-start justify-start w-full h-full min-w-0">
              <TestCertificateBanner />
              <Outlet />
            </div>
          </SidebarInset>
        </SidebarProvider>
        <Toaster richColors />
        <GlobalLoadingIndicator />
        <Suspense>
          <TanStackRouterDevtools />
        </Suspense>
      </LiveProvider>
    </AuthenticatedDirectoryBridge>
  );
}
