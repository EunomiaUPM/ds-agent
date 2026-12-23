import { createFileRoute, Link, redirect } from "@tanstack/react-router";
import { getGetMyselfQueryOptions } from "shared/src/data/orval/participants/participants";
import { useRpcSetupCatalogRequest } from "shared/src/data/orval/catalog-rp-c/catalog-rp-c";
import { CatalogRpc, DspViews, dspTitle, text } from "shared/src/data/catalog";
import { useEffect, useMemo, useState } from "react";
import {
  Button,
  Card,
  CardDescription,
  CardTitle,
  CountBadge,
  encodePathId,
  FieldGrid,
  FormatDate,
  formatUrn,
  Identifier,
  Input,
  PageHeader,
  PageLayout,
  pathIdParams,
  Skeleton,
} from "@eunomia/ui";
import DatasetItem from "shared/src/components/ui/dataset-item";
import { useParticipantList } from "shared/data/useParticipantList";
import { ExternalLink, Loader2, ShieldCheck } from "lucide-react";
import { coversDataset, grantedDatasets, usePeerConnections } from "shared/src/data/peerConnection";
import { ConnectPeerForm } from "shared/src/components/ConnectPeerForm";

/** What the user is asking the participant for: its catalog, or one more dataset. */
type Asking = { dataset?: { id: string; title: string } };

/** A participant's catalog: the copy the federated catalog crawled. Its live offers are read when a
 *  dataset is opened, with access. A participant without a copy (reached by its URL, or not
 *  crawled) is read directly instead. */
function RouteComponent() {
  const { participantId } = Route.useParams();
  const list = useParticipantList();
  const { mutate, data, isPending, error } = useRpcSetupCatalogRequest();
  const [searchQuery, setSearchQuery] = useState("");
  const [asking, setAsking] = useState<Asking | null>(null);

  const connections = usePeerConnections();
  const connection = connections.statusOf(participantId);
  const grant = connections.approvedGrantOf(participantId);
  const pendingGrant = connections.pendingGrantOf(participantId);
  const granted = grant?.granted ?? [];

  const participant =
    list.state === "ok" ? list.agents.find((p) => p.participant_id === participantId) : undefined;
  const nick = participant?.participant_nick || "Participant";
  const copy = participant?.federated_catalog;

  // Only with a grant of this user that covers the catalog; reading never asks for more access.
  const readsDirectly = list.state !== "loading" && !copy && connection === "catalog";
  useEffect(() => {
    if (readsDirectly) mutate({ data: CatalogRpc.catalog(participantId) });
  }, [participantId, readsDirectly, mutate]);

  const direct = data?.status === 200 ? CatalogRpc.response(data.data) : undefined;
  const catalog = copy ?? direct;

  const datasets = useMemo(
    () =>
      DspViews.datasets(catalog)
        .filter((node) => node["@type"] !== "Catalog")
        .map((node) => ({ ...DspViews.resource(node), node })),
    [catalog],
  );
  const shown = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return datasets.filter((d) =>
      [d.title, d.description, d.id].some((field) => field.toLowerCase().includes(q)),
    );
  }, [datasets, searchQuery]);

  if (list.state === "loading" || connections.isLoading || (readsDirectly && isPending)) {
    return (
      <PageLayout>
        <PageHeader eyebrow="Participant catalog" title={<Skeleton className="h-7 w-64" />} />
        <Skeleton className="h-16 w-full rounded-lg" />
        <div className="grid grid-cols-1 gap-3 md:grid-cols-2 2xl:grid-cols-3">
          <Skeleton className="h-36 w-full rounded-xl" />
          <Skeleton className="h-36 w-full rounded-xl" />
        </div>
      </PageLayout>
    );
  }

  if (!catalog && (error || list.state === "error")) {
    return (
      <PageLayout>
        <Card className="mx-auto max-w-lg border-destructive/40 p-8 text-center">
          <CardTitle className="text-destructive">Catalog not available</CardTitle>
          <CardDescription className="mt-2 text-muted-foreground">
            {error?.message || "Could not load this participant's catalog."}
          </CardDescription>
          <Button variant="outline" className="mt-4" onClick={() => window.location.reload()}>
            Retry
          </Button>
        </Card>
      </PageLayout>
    );
  }

  const access =
    connection === "catalog" ? null : (
      <Card className="max-w-lg p-6">
        <CardTitle className="mb-4">Request access to {nick}</CardTitle>
        {connection === "datasets" && !copy && (
          <div className="mb-4 space-y-1">
            <CardDescription>
              You can open these datasets. Ask below to browse the whole catalog.
            </CardDescription>
            {grantedDatasets(granted).map((id) => (
              <Link
                key={id}
                to={`/catalog/participant/${encodePathId(participantId)}/dataset/${id}`}
                className="block font-mono text-xs underline"
              >
                {formatUrn(id)}
              </Link>
            ))}
          </div>
        )}
        {connection === "pending" && participant && pendingGrant ? (
          <ConnectPeerForm
            key={pendingGrant.id}
            participant={participant}
            pending={pendingGrant.id}
          />
        ) : connection === "pending" ? (
          <CardDescription className="flex items-center gap-2">
            <Loader2 className="h-4 w-4 animate-spin" />
            Waiting for {nick} to accept your request.
          </CardDescription>
        ) : participant ? (
          <ConnectPeerForm
            participant={participant}
            widen={grant ? { grantId: grant.id } : undefined}
            onCancel={copy ? () => setAsking(null) : undefined}
          />
        ) : (
          <CardDescription>
            This participant is not in the federated catalog. Connect with it by its URL in{" "}
            <Link to="/connections/sent/new" className="underline">
              Connections
            </Link>
            .
          </CardDescription>
        )}
      </Card>
    );

  if (!catalog) {
    return (
      <PageLayout>
        <PageHeader title={`${nick}'s catalog`} />
        {participant?.crawl && participant.crawl.state !== "ok" && (
          <p className="text-sm text-muted-foreground">
            The federated catalog has no copy of this catalog
            {participant.crawl.error ? `: ${participant.crawl.error}` : " yet"}.
          </p>
        )}
        {access}
      </PageLayout>
    );
  }

  const service = DspViews.service(catalog);
  const homepage = DspViews.homepage(catalog);

  return (
    <PageLayout>
      <PageHeader
        eyebrow="Participant catalog"
        title={dspTitle(catalog) || `${nick}'s catalog`}
        actions={
          connection !== "catalog" && !asking ? (
            <Button size="sm" onClick={() => setAsking({})}>
              <ShieldCheck className="mr-1 h-3.5 w-3.5" />
              {connection === "pending" ? "Continue request" : "Request access"}
            </Button>
          ) : undefined
        }
      />

      <FieldGrid
        columns={4}
        fields={[
          { label: "Participant", value: <span className="capitalize">{nick}</span> },
          {
            label: "Updated",
            hidden: !copy,
            value: <FormatDate date={participant?.crawl?.crawled_at ?? undefined} />,
          },
          {
            label: "Data service",
            value: service && <Identifier value={String(service["@id"] ?? "")} />,
          },
          {
            label: "DSP endpoint",
            value: service && (
              <span className="break-all font-mono text-xs">{text(service.endpointURL)}</span>
            ),
          },
          {
            label: "Homepage",
            span: 4,
            hidden: !homepage,
            value: (
              <a
                href={homepage}
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-1 text-brand-sky hover:underline"
              >
                {homepage}
                <ExternalLink className="h-3 w-3" />
              </a>
            ),
          },
        ]}
      />

      {asking && !asking.dataset && access}
      {asking?.dataset && participant && grant && (
        <Card className="max-w-lg p-4">
          <ConnectPeerForm
            key={asking.dataset.id}
            participant={participant}
            widen={{
              grantId: grant.id,
              datasetId: asking.dataset.id,
              title: asking.dataset.title,
            }}
            onSent={() => setAsking(null)}
            onCancel={() => setAsking(null)}
          />
        </Card>
      )}

      <div className="flex items-center justify-between gap-3 pt-2">
        <h2 className="flex items-center gap-2 text-xs font-semibold uppercase tracking-wide text-foreground-300">
          Offered datasets <CountBadge n={shown.length} showZero />
        </h2>
        <Input
          placeholder="Filter datasets..."
          value={searchQuery}
          onChange={(e) => setSearchQuery(e.target.value)}
          onClear={() => setSearchQuery("")}
          className="h-8 w-full text-xs sm:w-72"
        />
      </div>

      {shown.length > 0 ? (
        <div className="grid grid-cols-1 gap-3 md:grid-cols-2 2xl:grid-cols-3">
          {shown.map((dataset) => (
            <div key={dataset.id} className="flex flex-col gap-2">
              <DatasetItem
                title={dataset.title}
                description={dataset.description}
                date={dataset.issued}
                prevRoute={participantId}
                datasetId={dataset.id}
                ownDataset={false}
                dataset={dataset.node}
              />
              {/* Without any grant, the request in the header comes first. */}
              {grant && participant && !coversDataset(granted, dataset.id) && (
                <Button
                  size="sm"
                  variant="outline"
                  className="self-start text-xs"
                  onClick={() => setAsking({ dataset: { id: dataset.id, title: dataset.title } })}
                >
                  <ShieldCheck className="mr-1 h-3.5 w-3.5" />
                  Request access
                </Button>
              )}
            </div>
          ))}
        </div>
      ) : (
        <p className="rounded-lg border border-dashed border-line py-8 text-center text-sm text-foreground-300">
          {searchQuery
            ? `No dataset matches "${searchQuery}".`
            : "This participant offers no datasets in this catalog."}
        </p>
      )}
    </PageLayout>
  );
}

export const Route = createFileRoute("/catalog/participant/$participantId/")({
  params: pathIdParams("participantId"),
  component: RouteComponent,
  // This connector is not among its own peers: its catalog is the local one.
  beforeLoad: async ({ params, context: { queryClient } }) => {
    const myself = await queryClient.ensureQueryData(getGetMyselfQueryOptions());
    if (myself.status === 200 && myself.data.participant_id === params.participantId) {
      throw redirect({ to: "/my-catalog" });
    }
  },
});
