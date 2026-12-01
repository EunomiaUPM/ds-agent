import { createFileRoute } from "@tanstack/react-router";
import { DispatcherPresentation } from "shared/src/components/PresentationReview";
import { WalletCredentials } from "@/components/credentials/WalletCredentials";

const WalletCredentialsPage = () => (
  <WalletCredentials showGaiaCompliance={true} DispatcherReview={DispatcherPresentation} />
);

export const Route = createFileRoute("/wallet/credentials")({
  component: WalletCredentialsPage,
});
