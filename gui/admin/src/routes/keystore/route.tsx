import { createFileRoute, Outlet } from "@tanstack/react-router";
import { RouteTabs } from "@eunomia/ui";
import { PageLayout } from "@eunomia/ui";
import { PageHeader } from "@eunomia/ui";

const KeystoreLayout = () => {
  const tabs = [
    { label: "Parameters", to: "/keystore/parameters" },
    { label: "Secrets", to: "/keystore/secrets" },
    { label: "Configuration", to: "/keystore/config" },
  ];

  return (
    <PageLayout>
      <PageHeader
        title="Keystore"
        description="Manage runtime parameters and secrets, and inspect agent configuration."
      />

      <RouteTabs tabs={tabs} />

      <Outlet />
    </PageLayout>
  );
};

export const Route = createFileRoute("/keystore")({
  component: KeystoreLayout,
});
