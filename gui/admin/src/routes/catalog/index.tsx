import { HttpError } from "shared/src/data/orval-mutator";
import { useState } from "react";
import { Input, SegmentedControl } from "@eunomia/ui";
import { createFileRoute, Link } from "@tanstack/react-router";
import { ArrowRight, Network } from "lucide-react";
import CatalogItem from "shared/src/components/ui/catalog-item";
import { PageHeader } from "@eunomia/ui";
import { Button } from "@eunomia/ui";
import { PageLayout } from "@eunomia/ui";
import { useFederatedCatalog } from "shared/src/data/useFederatedCatalog";
import { usePeerConnections } from "shared/src/data/peerConnection";
import { useGetMyself } from "shared/src/data/orval/participants/participants";
import { useFederation } from "shared/src/data/useFederation";
import { FederationPanel } from "shared/src/components/FederationPanel";

const TITLE = "Catalog Browser";
const DESCRIPTION =
  "Public catalogs of the dataspace and the catalogs of the participants you have access to.";

const RouteComponent = () => {
  const header = (
    <PageHeader
      title={TITLE}
      description={DESCRIPTION}
      actions={
        <Button asChild variant="outline" size="sm">
          <Link to="/my-catalog" search={{ tab: "specification" }}>
            My published catalog
          </Link>
        </Button>
      }
    />
  );
  const [query, setQuery] = useState("");
  const [access, setAccess] = useState("all");
  const federated = useFederatedCatalog();
  const federation = useFederation();
  const connections = usePeerConnections();

  // Until this connector is known, its own card would pass for a peer.
  const myself = useGetMyself();
  const myAgent = myself.data?.status === 200 ? myself.data.data : undefined;

  const panel =
    federation.state === "ready" ? (
      <FederationPanel federation={federation} myParticipantId={myAgent?.participant_id} />
    ) : federation.state === "error" ? (
      <div role="alert" className="flex flex-wrap items-center gap-3 text-sm">
        Could not reach the federated catalog
        {federation.status ? ` (HTTP ${federation.status})` : ""}.
        <Button size="sm" variant="outline" onClick={federation.retry}>
          Retry
        </Button>
      </div>
    ) : null;

  if (federated.state === "loading" || connections.isLoading || myself.isLoading) {
    return (
      <PageLayout>
        {header}
        <p className="text-sm text-muted-foreground">Loading catalog…</p>
      </PageLayout>
    );
  }

  // Not joined yet (the authority is recorded once its credential is in the wallet): the
  // federated catalog asks for that credential, so it is offered only after joining.
  if (federated.state === "no-authority") {
    return (
      <PageLayout>
        {header}
        <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-line px-6 py-10 text-center">
          <Network className="h-8 w-8 text-muted-foreground" />
          <h2 className="text-sm font-semibold text-text">You haven't joined a dataspace yet</h2>
          <p className="max-w-sm text-xs text-muted-foreground">
            Add an authority to discover other participants and browse their catalogs.
          </p>
          <Link to="/authority/new" className="mt-2">
            <Button size="sm">
              Join a dataspace
              <ArrowRight />
            </Button>
          </Link>
        </div>
      </PageLayout>
    );
  }

  // Joined, with a federated catalog this user may not read yet: nothing to browse until it lets
  // them, and no other directory in its stead.
  if (federated.state === "no-read") {
    return (
      <PageLayout>
        {header}
        {panel}
        <div className="rounded-lg border border-dashed border-line px-6 py-10 text-center text-sm text-muted-foreground">
          Request read access to the federated catalog to browse its participants. Peers you are
          already connected with stay under Connections.
        </div>
      </PageLayout>
    );
  }

  if (federated.state === "error") {
    const status = federated.error instanceof HttpError ? federated.error.status : undefined;
    const reason =
      status === 403
        ? "The gateway denied access to the federated catalog."
        : status === 502
          ? "The gateway could not reach the catalog authority."
          : status === 200
            ? "The authority returned an unexpected catalog format."
            : "Could not load the federated catalog.";
    return (
      <PageLayout>
        {header}
        {panel}
        <div
          role="alert"
          className="flex flex-wrap items-center gap-3 rounded-md border border-line p-4 text-sm"
        >
          <span>
            {reason}{" "}
            {status && status !== 200 && (
              <span className="text-muted-foreground">HTTP {status}</span>
            )}
          </span>
          <Button size="sm" onClick={() => federated.retry()}>
            Retry
          </Button>
        </div>
        <div className="flex flex-wrap gap-4">
          <Link className="underline" to="/participants">
            Known participants
          </Link>
          <Link className="underline" to="/my-catalog">
            My catalog
          </Link>
        </div>
      </PageLayout>
    );
  }
  if (!myAgent || connections.failed)
    return (
      <PageLayout>
        {header}
        <div role="alert">
          Unable to verify your catalog access.{" "}
          <Button
            variant="outline"
            onClick={() => {
              void myself.refetch();
              connections.retry();
            }}
          >
            Retry
          </Button>
        </div>
      </PageLayout>
    );
  const { agents, source } = federated;

  const isOwn = (participantId: string) => participantId === myAgent?.participant_id;
  const visibleAgents = agents.filter((p) => {
    const term = query.trim().toLowerCase();
    const status = isOwn(p.participant_id) ? "catalog" : connections.statusOf(p.participant_id);
    return (
      (access === "all" || access === status) &&
      [p.participant_nick, p.participant_id, p.base_url].some((v) =>
        v?.toLowerCase().includes(term),
      )
    );
  });
  // Whether this user can read any peer's catalog yet; if not, the first one to ask is highlighted.
  const onboardedWithKnownProvider = agents.some(
    (prov) => connections.statusOf(prov.participant_id) === "catalog",
  );
  const firstPeer = onboardedWithKnownProvider
    ? undefined
    : visibleAgents.find(
        (p) => !isOwn(p.participant_id) && connections.statusOf(p.participant_id) === "none",
      );

  return (
    <PageLayout>
      {header}
      {panel}
      {federated.stale && <p role="alert">Refresh failed. Showing the previous catalog.</p>}
      {agents.length > 0 && (
        <div className="flex flex-wrap items-center gap-2">
          <Input
            placeholder="Search name, URL or DID"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onClear={() => setQuery("")}
            containerClassName="w-72 max-w-full"
          />
          <SegmentedControl
            ariaLabel="Access"
            value={access}
            onChange={setAccess}
            options={[
              { value: "all", label: "All" },
              { value: "catalog", label: "Full catalog" },
              { value: "datasets", label: "Selected datasets" },
              { value: "pending", label: "Pending" },
              { value: "none", label: "No access" },
            ]}
          />
        </div>
      )}
      {firstPeer && (
        <p className="text-sm text-muted-foreground">
          Pick a participant to request access and browse its catalog.
        </p>
      )}
      {agents.length === 0 ? (
        <div className="rounded-lg border border-dashed border-line px-6 py-10 text-center text-sm text-muted-foreground">
          {source === "federation"
            ? "No participant is enrolled in the federated catalog yet."
            : "The authority lists no participants yet."}
        </div>
      ) : visibleAgents.length === 0 ? (
        <div role="status">
          No matching participants.{" "}
          <Button
            variant="link"
            onClick={() => {
              setAccess("all");
              setQuery("");
            }}
          >
            Clear filters
          </Button>
        </div>
      ) : (
        <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
          {visibleAgents.map((p) => {
            const highlighted = p === firstPeer;

            return (
              <div
                key={p.participant_id}
                // Same corners as the card, so the highlight fits it.
                className={`rounded-xl ${highlighted ? "ring-2 ring-secondary-400 " : ""}`}
              >
                <CatalogItem
                  organizationName={p.participant_nick ?? "Unknown"}
                  id={p.participant_id ?? null}
                  connection={connections.statusOf(p.participant_id)}
                  approvedGrant={connections.approvedGrantOf(p.participant_id)}
                  participant={p}
                  pendingGrantId={connections.pendingGrantOf(p.participant_id)?.id}
                  ownCatalog={isOwn(p.participant_id)}
                />
              </div>
            );
          })}
        </div>
      )}
    </PageLayout>
  );
};

export const Route = createFileRoute("/catalog/")({
  component: RouteComponent,
});
