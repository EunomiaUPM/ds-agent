import { AdminWallet } from "@eunomia/ui";
import { createFileRoute, Outlet } from "@tanstack/react-router";
import { useContext } from "react";
import { SSIAuthContext } from "shared/src/context/SSIAuthContext";
import { useGetWalletDid } from "shared/src/data/orval/wallet/wallet";

function WalletRouteLayout() {
  const { ownWalletOnboarded, onboardInWallet, isLoading } = useContext(SSIAuthContext);
  const { isPending } = useGetWalletDid();
  const link = () => void onboardInWallet();
  return (
    <AdminWallet
      pending={isPending}
      linked={!!ownWalletOnboarded}
      linking={isLoading.onboard}
      onLink={link}
    >
      <Outlet />
    </AdminWallet>
  );
}

export const Route = createFileRoute("/wallet")({ component: WalletRouteLayout });
