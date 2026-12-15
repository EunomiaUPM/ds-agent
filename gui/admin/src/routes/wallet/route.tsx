import { createFileRoute, Outlet } from "@tanstack/react-router";
import { useContext } from "react";
import { Button, PageHeader, PageLayout, RouteTabs, Skeleton } from "@eunomia/ui";
import { RefreshCw } from "lucide-react";
import { SSIAuthContext } from "shared/src/context/SSIAuthContext";
import { useGetWalletDid } from "shared/src/data/orval/wallet/wallet";

// Keep the protocol and the existing deep links, lead with the operator's task.
const tabs = [
  { label: "Overview", to: "/wallet/info" },
  { label: "Identifiers (DID)", to: "/wallet/did" },
  { label: "Keys", to: "/wallet/keys" },
  { label: "Credentials", to: "/wallet/credentials" },
  { label: "Present credentials (OID4VP)", to: "/wallet/oidc4vp" },
  { label: "Receive credential (OID4VCI)", to: "/wallet/oidc4vci" },
];

function WalletRouteLayout() {
  const { ownWalletOnboarded, onboardInWallet, isLoading } = useContext(SSIAuthContext);
  const { isPending } = useGetWalletDid();
  const link = () => void onboardInWallet();
  return (
    <PageLayout>
      <PageHeader
        title="Wallet"
        description="Manage your identity, keys and verifiable credentials."
        actions={
          ownWalletOnboarded && (
            <Button onClick={link} isLoading={isLoading.onboard} variant="outline" size="sm">
              {!isLoading.onboard && <RefreshCw />}{" "}
              {isLoading.onboard ? "Relinking…" : "Relink wallet"}
            </Button>
          )
        }
      />
      {isPending ? (
        <Skeleton className="h-16 w-full" />
      ) : ownWalletOnboarded ? (
        <>
          <RouteTabs tabs={tabs} />
          <Outlet />
        </>
      ) : (
        <section className="flex flex-wrap items-center gap-3 rounded-md border border-line p-4">
          <p>Link your wallet to start managing your identity.</p>
          <Button onClick={link} isLoading={isLoading.onboard}>
            Link wallet
          </Button>
        </section>
      )}
    </PageLayout>
  );
}

export const Route = createFileRoute("/wallet")({ component: WalletRouteLayout });
