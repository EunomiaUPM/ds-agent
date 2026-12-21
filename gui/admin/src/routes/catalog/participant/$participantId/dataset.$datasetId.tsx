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

import { useEffect, useMemo } from "react";
import { Skeleton } from "@eunomia/ui";
import { PolicyWrapperShow } from "shared/src/components/PolicyWrapperShow.tsx";
import type { OdrlOffer } from "shared/src/data/orval/model";

import {
  CatalogRpc,
  DspViews,
  dspDescription,
  dspIssued,
  dspTitle,
  type DspNode,
} from "shared/src/data/catalog";
import { Heading } from "@eunomia/ui";
import { useGetAllParticipants } from "shared/data/orval/participants/participants";
import DistributionItem from "shared/components/ui/distribution-item";
import { Avatar } from "@eunomia/ui";
import { grantedDatasets, usePeerConnections } from "shared/src/data/peerConnection";
import { useFederatedCatalog } from "shared/src/data/useFederatedCatalog";

function RouteComponent() {
  const { participantId, datasetId } = Route.useParams();
  const { data: participants } = useGetAllParticipants();
  const connections = usePeerConnections();
  const connection = connections.statusOf(participantId);
  const granted = connections.approvedGrantOf(participantId)?.granted ?? [];
  // Granted by id it is asked for alone; otherwise it is read from the catalog, if that is covered.
  const byId = grantedDatasets(granted).includes(datasetId);
  const catalogRequest = useRpcSetupCatalogRequest();
  const datasetRequest = useRpcSetupDatasetRequest();
  const { data, isPending, error } = byId ? datasetRequest : catalogRequest;
  const currentDataset = useMemo(() => {
    if (!data) return null;
    const response = CatalogRpc.response(data?.data);
    if (byId) return response;
    return DspViews.datasets(response).find((d) => d["@id"] === datasetId) as DspNode | undefined;
  }, [data, byId, datasetId]);

  const federated = useFederatedCatalog();
  const participant =
    federated.state === "ok"
      ? federated.agents.find((p) => p.participant_id === participantId)
      : undefined;
  // Without access, the dataset as the Federated Catalog last crawled it.
  const cachedDataset = DspViews.datasets(participant?.cached_catalog).find(
    (d) => d["@id"] === datasetId,
  ) as DspNode | undefined;

  const otherParticipant = Array.isArray(participants?.data)
    ? participants.data.find((p) => p.participant_type === "Agent")
    : undefined;
  const otherParticipantSlug =
    participant?.participant_nick ||
    otherParticipant?.participant_nick?.toString() ||
    "Unknown Participant";

  // Only with a grant of this user that covers it; reading never asks for more access.
  const readDataset = datasetRequest.mutate;
  const readCatalog = catalogRequest.mutate;
  useEffect(() => {
    if (byId) readDataset({ data: CatalogRpc.dataset(participantId, datasetId) });
    else if (connection === "catalog") readCatalog({ data: CatalogRpc.catalog(participantId) });
  }, [participantId, datasetId, byId, connection, readDataset, readCatalog]);

  const live = byId || connection === "catalog";
  const fromCache = !connections.isLoading && !live && !!cachedDataset;

  if (!connections.isLoading && !live && !cachedDataset && federated.state !== "loading") {
    return (
      <PageLayout>
        <PageHeader title="Participant Dataset" />
        <p className="text-sm">
          You have no access to this dataset.{" "}
          <Link
            to="/catalog/participant/$participantId"
            params={{ participantId }}
            className="underline"
          >
            Request access
          </Link>
          .
        </p>
      </PageLayout>
    );
  }

  if (connections.isLoading || (live && isPending) || (!live && federated.state === "loading")) {
    return (
      <PageLayout>
        <PageHeader title="Participant Dataset" badge={<Skeleton className="h-8 w-48" />} />
        <div>Loading...</div>
      </PageLayout>
    );
  }

  if (live && error) {
    return (
      <div className="flex items-center justify-center h-full text-red-500">
        Error loading dataset: {error.message}
      </div>
    );
  }

  const dataset = fromCache ? cachedDataset : data?.status === 200 ? data.data : undefined;
  const shown = fromCache ? cachedDataset : currentDataset;

  if (!dataset) return null;

  return (
    <PageLayout>
      {fromCache && (
        <p className="text-sm text-muted-foreground">
          As the Federated Catalog last crawled it.{" "}
          <Link
            to="/catalog/participant/$participantId"
            params={{ participantId }}
            className="underline"
          >
            Request access
          </Link>{" "}
          to read it live and negotiate its offers.
        </p>
      )}
      <div className="grid grid-cols-3 gap-12 max-h-[85vh]">
        <div className="rounded-md border border-background-200/60 bg-surface-2 p-4 ">
          <Heading level="h2">{dspTitle(shown)} Dataset</Heading>
          <p className="text-sm mb-2"> {`Dataset with data about ${dspTitle(shown)}`} </p>
          <InfoList
            items={[
              {
                label: "Issued",
                value: { type: "custom", content: <FormatDate date={dspIssued(shown)} /> },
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
                        {otherParticipantSlug}{" "}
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
                          {otherParticipantSlug}'s Catalog
                        </Heading>
                      </Link>
                      <p className="text-xs text-muted-foreground">
                        {" "}
                        This is the catalog of{" "}
                        <span className="capitalize">{otherParticipantSlug}</span>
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
          <div className="grid grid-cols-2 gap-3">
            {shown?.hasPolicy &&
              shown.hasPolicy.map((policy: DspNode) => (
                <PolicyWrapperShow
                  key={policy["@id"]}
                  policy={policy as OdrlOffer}
                  datasetId={shown["@id"]!}
                  catalogId={undefined}
                  datasetName={dspTitle(shown)}
                  // Negotiating needs access: the provider refuses a peer without a grant.
                  showRequestAccess={!fromCache}
                  participant={participantId}
                />
              ))}
          </div>
          <div className="h-6"></div>
          <Heading level="h4" className="text-left">
            Distributions
          </Heading>
          <div className="grid grid-cols-2 gap-3">
            {shown?.distribution &&
              shown?.distribution.map((d: DspNode) => (
                <DistributionItem
                  key={d["@id"]}
                  title={dspTitle(d) || "Distribution title"}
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

      {/* <PageHeader
                title="Dataset"
                badge={
                    <Badge variant="info" size="lg">
                        {formatUrn(currentDataset?.["@id"])}
                    </Badge>
                }
            /> */}
      {/* <InfoGrid>
                <PageSection>
                    <InfoList
                        items={[
                            {
                                label: "Dataset title",
                                // @ts-ignore
                                value: dspTitle(currentDataset)
                            },
                            {
                                label: "Issued",
                                // @ts-ignore
                                value: { type: "custom", content: <FormatDate date={dspIssued(currentDataset)} /> },
                            },
                        ]}
                    />
                </PageSection>
            </InfoGrid> */}
      {/* 
            <PageSection title="Distributions">
                <DataTable
                    className="text-sm"
                    data={currentDataset?.distribution ?? []}
                    keyExtractor={(d) => d["@id"]!}
                    columns={[
                        {
                            header: "Distribution ID",
                            cell: (d) => <Badge variant="info">{formatUrn(d["@id"]!)}</Badge>,
                        },
                        {
                            header: "Title",
                            // @ts-ignore
                            accessorKey: "title",
                        },
                        // Add more columns if needed, e.g., accessService
                    ]}
                />
            </PageSection> */}

      {/* <PageSection title="ODRL Policies" className="mt-10">
                <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
                    {currentDataset?.hasPolicy &&
                        currentDataset.hasPolicy.map((policy: any) => (
                            <PolicyWrapperShow
                                key={policy["@id"]}
                                // @ts-ignore
                                policy={policy}
                                datasetId={currentDataset["@id"]!}
                                catalogId={undefined}
                                datasetName={dspTitle(currentDataset)}
                                showRequestAccess={true}
                                participant={participantId}
                            />
                        ))}
                </div>
            </PageSection> */}
    </PageLayout>
  );
}

export const Route = createFileRoute("/catalog/participant/$participantId/dataset/$datasetId")({
  params: pathIdParams<"participantId" | "datasetId">("participantId"),
  component: RouteComponent,
});
