import { createFileRoute, Link } from "@tanstack/react-router";
import {
  useRpcSetupCatalogRequest,
  useRpcSetupDatasetRequest,
} from "shared/src/data/orval/catalog-rp-c/catalog-rp-c";
import { PageLayout } from "@eunomia/ui";
import { PageHeader } from "@eunomia/ui";

import { InfoList } from "@eunomia/ui";

import { FormatDate } from "@eunomia/ui";
import { pathIdParams } from "@eunomia/ui";

import { useEffect, useMemo, useState } from "react";
import { Skeleton } from "@eunomia/ui";
import { PolicyWrapperShow } from "shared/src/components/PolicyWrapperShow.tsx";
import type { OdrlOffer } from "shared/src/data/orval/model";

import {
  CatalogRpc,
  DspViews,
  dspDescription,
  dspIssued,
  dspTitle,
  text,
  type DspNode,
} from "shared/src/data/catalog";
import { Heading } from "@eunomia/ui";
import { useParticipantList } from "shared/src/data/useParticipantList";
import { datasetSource } from "shared/src/lib/federation";
import { ConnectPeerForm } from "shared/src/components/ConnectPeerForm";
import DistributionItem from "shared/components/ui/distribution-item";
import { Avatar, Button, Card } from "@eunomia/ui";
import { grantedDatasets, usePeerConnections } from "shared/src/data/peerConnection";

/** A participant's dataset: the federated copy to look at, and the participant's live offers, read
 *  with access, to negotiate. */
function RouteComponent() {
  const { participantId, datasetId } = Route.useParams();
  const list = useParticipantList();
  const participant =
    list.state === "ok" ? list.agents.find((p) => p.participant_id === participantId) : undefined;
  const [asking, setAsking] = useState(false);
  const connections = usePeerConnections();
  const connection = connections.statusOf(participantId);
  const grant = connections.approvedGrantOf(participantId);
  const granted = grant?.granted ?? [];
  // Granted by id it is asked for alone; otherwise it is read from the catalog, if that is covered.
  const byId = grantedDatasets(granted).includes(datasetId);
  const catalogRequest = useRpcSetupCatalogRequest();
  const datasetRequest = useRpcSetupDatasetRequest();
  const { data, error } = byId ? datasetRequest : catalogRequest;
  const live = useMemo(() => {
    if (data?.status !== 200) return undefined;
    const response = CatalogRpc.response(data.data);
    if (byId) return response;
    return DspViews.datasets(response).find((d) => d["@id"] === datasetId) as DspNode | undefined;
  }, [data, byId, datasetId]);

  const inCopy = useMemo(
    () => DspViews.datasets(participant?.federated_catalog).find((d) => d["@id"] === datasetId),
    [participant, datasetId],
  );
  const readable = byId || connection === "catalog";
  const source = datasetSource({ live, answered: data?.status === 200, copy: inCopy });
  const currentDataset = source === "live" ? live : inCopy;
  const title = dspTitle(currentDataset);
  const nick = participant?.participant_nick || "this participant";

  // Only with a grant of this user that covers it; reading never asks for more access.
  const readDataset = datasetRequest.mutate;
  const readCatalog = catalogRequest.mutate;
  useEffect(() => {
    if (byId) readDataset({ data: CatalogRpc.dataset(participantId, datasetId) });
    else if (connection === "catalog") readCatalog({ data: CatalogRpc.catalog(participantId) });
  }, [participantId, datasetId, byId, connection, readDataset, readCatalog]);

  const waiting = readable && !data && !error;
  if (list.state === "loading" || connections.isLoading || (!currentDataset && waiting)) {
    return (
      <PageLayout>
        <PageHeader title="Participant Dataset" badge={<Skeleton className="h-8 w-48" />} />
        <div>Loading...</div>
      </PageLayout>
    );
  }

  if (!currentDataset) {
    return (
      <PageLayout>
        <PageHeader title="Participant Dataset" />
        <p className="text-sm">
          {error
            ? `Could not read this dataset: ${error.message}. `
            : readable
              ? `${nick} does not offer this dataset. `
              : "You have no access to this dataset. "}
          <Link
            to="/catalog/participant/$participantId"
            params={{ participantId }}
            className="underline"
          >
            {readable ? "Back to its catalog" : "Request access"}
          </Link>
          .
        </p>
      </PageLayout>
    );
  }

  return (
    <PageLayout>
      <div className="grid grid-cols-3 gap-12 max-h-[85vh]">
        <div className="rounded-md border border-background-200/60 bg-surface-2 p-4 ">
          <Heading level="h2">{title} Dataset</Heading>
          <p className="text-sm mb-2"> {`Dataset with data about ${title}`} </p>
          <InfoList
            items={[
              {
                label: "Issued",
                value: { type: "custom", content: <FormatDate date={dspIssued(currentDataset)} /> },
              },

              {
                label: "Organization",
                value: {
                  type: "custom",
                  content: (
                    <div className="catalog-participant-container flex gap-2 justify-start">
                      <Avatar />
                      <Heading level="h4" className="capitalize">
                        {" "}
                        {nick}{" "}
                      </Heading>
                    </div>
                  ),
                },
              },
              {
                label: "Part of Catalog",
                value: {
                  type: "custom",
                  content: (
                    <div className="bg-surface-2  border rounded-md border-line flex flex-col p-3 gap-1">
                      <Link
                        to="/catalog/participant/$participantId"
                        params={{ participantId: participantId }}
                      >
                        <Heading
                          level="h5"
                          className="capitalize !mb-0 underline-offset-2 hover:underline"
                        >
                          {" "}
                          {nick}'s Catalog
                        </Heading>
                      </Link>
                      <p className="text-xs text-muted-foreground">
                        {" "}
                        This is the catalog of <span className="capitalize">{nick}</span>
                      </p>
                    </div>
                  ),
                },
              },
            ]}
          />
        </div>
        <div className="container-policies-distributions max-h-[85vh] overflow-y-scroll pr-4 col-span-2">
          <Heading level="h4" className="text-left flex gap-3">
            Policies
          </Heading>
          {/* Contracts are negotiated on the offers the participant holds now, never on the copy. */}
          {source !== "live" && (
            <Card className="mb-3 space-y-3 p-4 text-sm">
              {waiting ? (
                <p role="status">Reading the current offers of {nick}…</p>
              ) : source === "withdrawn" ? (
                <p role="status">
                  {nick} no longer offers this dataset. The federated catalog will drop it on its
                  next visit.
                </p>
              ) : readable ? (
                <p role="alert">
                  The current offers of {nick} could not be read
                  {error?.message ? `: ${error.message}` : ""}. You can look at the dataset, not
                  negotiate it.
                </p>
              ) : asking && participant ? (
                <ConnectPeerForm
                  participant={participant}
                  pending={connections.pendingGrantOf(participantId)?.id}
                  widen={grant ? { grantId: grant.id, datasetId, title } : undefined}
                  onCancel={() => setAsking(false)}
                />
              ) : (
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <p>To negotiate a contract you need access to {nick}.</p>
                  <Button size="sm" onClick={() => setAsking(true)}>
                    {connection === "pending" ? "Continue request" : "Request access"}
                  </Button>
                </div>
              )}
            </Card>
          )}
          <div className="grid grid-cols-2 gap-3">
            {currentDataset?.hasPolicy &&
              currentDataset.hasPolicy.map((policy: DspNode) => (
                <PolicyWrapperShow
                  key={policy["@id"]}
                  policy={policy as OdrlOffer}
                  datasetId={currentDataset["@id"]!}
                  catalogId={undefined}
                  datasetName={title}
                  showRequestAccess={source === "live"}
                  participant={participantId}
                />
              ))}
          </div>
          <div className="h-6"></div>
          <Heading level="h4" className="text-left">
            Distributions
          </Heading>
          <div className="grid grid-cols-2 gap-3">
            {currentDataset?.distribution &&
              currentDataset?.distribution.map((d: DspNode, i: number) => (
                <DistributionItem
                  // The federated copy keeps no id nor title of a distribution, only its format.
                  key={d["@id"] ?? i}
                  title={dspTitle(d) || text(d.format)}
                  description={dspDescription(d)}
                  date={dspIssued(d)}
                  ownDataset={false}
                  prevRoute={""}
                  distribuionId={d["@id"]}
                  dataserviceId={
                    typeof d.accessService === "string" ? d.accessService : d.accessService?.["@id"]
                  }
                />
              ))}
          </div>
        </div>
      </div>
    </PageLayout>
  );
}

export const Route = createFileRoute("/catalog/participant/$participantId/dataset/$datasetId")({
  params: pathIdParams<"participantId" | "datasetId">("participantId"),
  component: RouteComponent,
});
