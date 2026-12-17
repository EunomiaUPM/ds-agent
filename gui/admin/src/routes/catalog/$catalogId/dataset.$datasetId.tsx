import { ResourceLink } from "shared/src/components/catalog/PublishedDocument";
/*
 * Copyright (C) 2026 - Universidad Politécnica de Madrid - UPM
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program. If not, see <https://www.gnu.org/licenses/>.
 */

import { QueryPanel } from "@eunomia/ui";
import React, { useState } from "react";
import { CatalogViews, type CatalogDoc, type DistributionView } from "shared/src/data/catalog";
import { createFileRoute, Link, useNavigate } from "@tanstack/react-router";
import { ArrowUpRight, Pencil, Plug, Plus, Trash2 } from "lucide-react";
import {
  useGetDatasetById,
  getGetDatasetByIdQueryOptions,
} from "shared/src/data/orval/datasets/datasets";
import {
  useGetDistributionsByDatasetId,
  getGetDistributionsByDatasetIdQueryOptions,
} from "shared/src/data/orval/distributions/distributions";
import { useGetConnectorInstanceByDistribution } from "shared/src/data/orval/connector/connector";
import { useGetPoliciesByEntityId } from "shared/src/data/orval/odrl-policies/odrl-policies";
import { useGetCatalogById } from "shared/src/data/orval/catalogs/catalogs";
import { useDoctorDataset } from "shared/src/data/orval/doctor/doctor";
import { OdrlPolicyDto } from "shared/src/data/orval/model";
import { Badge, PageLayout } from "@eunomia/ui";
import { PageHeader } from "@eunomia/ui";
import { FieldGrid } from "@eunomia/ui";
import { DataTable } from "@eunomia/ui";
import { Button } from "@eunomia/ui";
import { FormatDate } from "@eunomia/ui";
import { CountBadge } from "@eunomia/ui";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@eunomia/ui";
import { Dialog, DialogTrigger } from "@eunomia/ui";
import { Identifier } from "@eunomia/ui";
import { ParticipantLabel } from "@eunomia/ui";
import { JsonTable } from "@eunomia/ui";
import {
  extractInteractionMode,
  extractPrimaryProtocol,
} from "shared/src/components/connector/ConnectorSpecView";
import { InstantiateConnectorDialog } from "shared/src/components/connector/InstantiateConnectorDialog";
import { PolicyCard } from "shared/src/components/policy/PolicyCard";
import { PolicyComposer } from "shared/src/components/policy/PolicyComposer";
import { PolicyDetailDialog } from "shared/src/components/policy/PolicyDetailDialog";
import { PolicyTemplateApi } from "shared/src/data/policyTemplateApi";
import { DoctorPanel } from "shared/src/components/catalog/DoctorPanel";
import { ContractNegotiationNewOfferDialog } from "shared/src/components/dialogs/ContractNegotiationNewOfferDialog";
import {
  CatalogResourceEditor,
  type EditorTarget,
} from "shared/src/components/catalog/CatalogResourceEditor";
import {
  DeleteResourceDialog,
  type DeleteTarget,
} from "shared/src/components/catalog/DeleteResourceDialog";
import { DcatForms } from "shared/src/data/dcat";
import { DatasetDcatSummary } from "shared/src/components/catalog/DcatSummary";
import { PublicationBadge, PublicationToggle } from "shared/src/components/catalog/Publication";
import { VisibilitySelect } from "shared/src/components/catalog/Visibility";
import { CatalogResources } from "shared/src/data/catalogResources";
import { useParticipantDirectory } from "shared/src/data/useParticipantDirectory";

export const Route = createFileRoute("/catalog/$catalogId/dataset/$datasetId")({
  component: DatasetPage,
  loader: async ({ context: { queryClient }, params: { datasetId } }) => {
    await queryClient.ensureQueryData(getGetDatasetByIdQueryOptions(datasetId));
    return queryClient.ensureQueryData(getGetDistributionsByDatasetIdQueryOptions(datasetId));
  },
});

interface InstantiateTarget {
  distributionId: string;
  distributionTitle?: string;
  templateName?: string;
  templateVersion?: string;
}

function DistributionConnectorCell({
  distribution,
  onInstantiate,
}: {
  distribution: DistributionView;
  onInstantiate: (target: InstantiateTarget) => void;
}) {
  const { data, isLoading } = useGetConnectorInstanceByDistribution(distribution.id, {
    query: { retry: false },
  });

  if (isLoading) {
    return <span className="text-xs text-muted-foreground">…</span>;
  }

  const instance = data?.status === 200 ? data.data : undefined;
  if (!instance) {
    return (
      <span
        className="inline-flex items-center gap-1.5"
        onClick={(e: React.MouseEvent) => e.stopPropagation()}
      >
        <Badge variant="outline">Unbound</Badge>
        <Button
          size="xs"
          variant="outline"
          onClick={() =>
            onInstantiate({
              distributionId: distribution.id,
              distributionTitle: distribution.title,
            })
          }
        >
          <Plug className="h-3 w-3" /> Instantiate
        </Button>
      </span>
    );
  }

  const mode = extractInteractionMode(instance.interaction);
  const protocol = extractPrimaryProtocol(instance.interaction);
  return (
    <span className="flex flex-col gap-0.5">
      <span className="inline-flex items-center gap-1.5">
        <Badge variant="info">
          {mode} · {protocol}
        </Badge>
      </span>
      <span className="font-mono text-2xs text-foreground-300">
        {instance.name ? `${instance.name} v${instance.version ?? ""}` : instance.id}
      </span>
    </span>
  );
}

function DatasetPage() {
  const { catalogId, datasetId } = Route.useParams();
  const navigate = useNavigate();
  const { self } = useParticipantDirectory();
  const [composerOpen, setComposerOpen] = useState(false);
  const [editing, setEditing] = useState<EditorTarget | null>(null);
  const [deleting, setDeleting] = useState<DeleteTarget | null>(null);
  const [instantiating, setInstantiating] = useState<InstantiateTarget | null>(null);

  const { data: catalogData } = useGetCatalogById(catalogId);
  const { data: datasetData } = useGetDatasetById(datasetId);
  const {
    data: distributionsData,
    isPending: distributionsPending,
    refetch: refetchDistributions,
  } = useGetDistributionsByDatasetId(datasetId);
  const {
    data: policiesData,
    isPending: policiesPending,
    refetch: refetchPolicies,
  } = useGetPoliciesByEntityId(datasetId);
  const { data: doctorData } = useDoctorDataset(datasetId, { deep: true });

  const dataset =
    datasetData?.status === 200 ? CatalogViews.dataset(datasetData.data as CatalogDoc) : undefined;
  const catalog =
    catalogData?.status === 200 ? CatalogViews.catalog(catalogData.data as CatalogDoc) : undefined;
  const distributions =
    distributionsData?.status === 200
      ? CatalogViews.list(distributionsData.data, CatalogViews.distribution)
      : [];
  const policies = policiesData?.status === 200 ? policiesData.data : [];
  const doctor = doctorData?.status === 200 ? doctorData.data : undefined;

  if (!dataset) return null;
  const visibility = CatalogResources.visibilityOf(datasetData?.headers);
  const metadata = DcatForms.readDataset(datasetData?.data as Record<string, unknown>);

  return (
    <PageLayout>
      <PageHeader
        eyebrow="Dataset"
        title={dataset.title || <Identifier value={dataset.id} />}
        badge={<PublicationBadge draft={dataset.draft} />}
        description={dataset.description || "No description."}
        actions={
          <>
            {!dataset.draft && <ResourceLink href={metadata.landingPage} label="Landing page" />}
            {!dataset.draft && <ResourceLink href={metadata.schema} label="Open schema" />}
            <VisibilitySelect kind="dataset" id={datasetId} visibility={visibility} />
            <PublicationToggle
              kind="dataset"
              id={datasetId}
              draft={dataset.draft}
              title={dataset.title}
            />
            <Button onClick={() => setEditing({ kind: "dataset", id: datasetId })}>
              <Pencil /> Edit dataset
            </Button>
            <Button
              variant="outline_destructive"
              onClick={() => setDeleting({ kind: "dataset", id: datasetId, title: dataset.title })}
            >
              <Trash2 /> Delete
            </Button>
          </>
        }
      />

      <FieldGrid
        columns={4}
        className="mb-6"
        fields={[
          {
            label: "Catalog",
            value: (
              <Link
                to="/catalog/$catalogId"
                params={{ catalogId }}
                className="inline-flex items-center gap-1 text-brand-sky hover:underline"
              >
                {catalog?.title || <Identifier value={catalogId} copyable={false} />}
                <ArrowUpRight className="h-3.5 w-3.5" />
              </Link>
            ),
          },
          { label: "Publisher", value: <ParticipantLabel id={self?.participant_id} compact /> },
          {
            label: "Issued",
            value: <FormatDate date={dataset.issued} />,
          },
          { label: "Identifier", value: <Identifier value={dataset.id} /> },
        ]}
      />

      <Tabs defaultValue="details">
        <TabsList>
          <TabsTrigger value="details">Details</TabsTrigger>
          <TabsTrigger value="policies">
            Access policies{" "}
            {policiesData?.status === 200 ? (
              <CountBadge n={policies.length} showZero />
            ) : policiesPending ? (
              "…"
            ) : (
              "—"
            )}
          </TabsTrigger>
          <TabsTrigger value="distributions">
            Distributions{" "}
            {distributionsData?.status === 200 ? (
              <CountBadge n={distributions.length} showZero />
            ) : distributionsPending ? (
              "…"
            ) : (
              "—"
            )}
          </TabsTrigger>
          <TabsTrigger value="conformance">Conformance</TabsTrigger>
          <TabsTrigger value="metadata">Metadata</TabsTrigger>
        </TabsList>

        <TabsContent value="details" className="pt-3">
          <DatasetDcatSummary
            doc={datasetData?.data as Record<string, unknown>}
            action={
              <Button
                size="sm"
                variant="ghost"
                onClick={() => setEditing({ kind: "dataset", id: datasetId })}
              >
                <Pencil /> Edit metadata
              </Button>
            }
          />
        </TabsContent>

        <TabsContent value="policies" className="pt-3">
          <QueryPanel
            pending={policiesPending}
            failed={policiesData?.status !== 200}
            retry={refetchPolicies}
          >
            {policies.length === 0 ? (
              <div className="rounded-lg border border-dashed border-line py-10 text-center">
                <p className="text-sm text-foreground-300">
                  No offer is attached yet, so consumers cannot negotiate this dataset.
                </p>
                <Button size="sm" className="mt-4" onClick={() => setComposerOpen(true)}>
                  <Plus /> Add policy
                </Button>
              </div>
            ) : (
              <>
                <div className="mb-3 flex justify-end">
                  <Button size="sm" onClick={() => setComposerOpen(true)}>
                    <Plus /> Add policy
                  </Button>
                </div>
                <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
                  {policies.map((policy: OdrlPolicyDto) => (
                    <PolicyCard
                      key={policy.id}
                      policy={policy}
                      actions={
                        <>
                          <PolicyDetailDialog policy={policy} />
                          <Button
                            size="sm"
                            variant="ghost"
                            onClick={() =>
                              setDeleting({
                                kind: "policy",
                                id: policy.id,
                                title: policy.description ?? undefined,
                              })
                            }
                          >
                            <Trash2 /> Delete
                          </Button>
                          <Dialog>
                            <DialogTrigger asChild>
                              <Button size="sm" variant="outline">
                                Offer to a participant
                              </Button>
                            </DialogTrigger>
                            <ContractNegotiationNewOfferDialog
                              policy={policy}
                              catalogId={catalogId}
                              datasetId={dataset.id}
                            />
                          </Dialog>
                        </>
                      }
                    />
                  ))}
                </div>
              </>
            )}
          </QueryPanel>
        </TabsContent>

        <TabsContent value="distributions" className="pt-3">
          <QueryPanel
            pending={distributionsPending}
            failed={distributionsData?.status !== 200}
            retry={refetchDistributions}
          >
            <div className="mb-3 flex justify-end">
              <Button
                size="sm"
                variant="outline"
                onClick={() => setEditing({ kind: "distribution", parentId: datasetId })}
              >
                <Plus /> Add distribution
              </Button>
            </div>
            <DataTable<DistributionView>
              data={distributions}
              keyExtractor={(d) => d.id}
              hideToolbar
              onRowClick={(d) =>
                navigate({
                  to: "/catalog/$catalogId/distribution-connector/$distributionId",
                  params: { catalogId, distributionId: d.id },
                })
              }
              emptyMessage="This dataset has no distributions."
              columns={[
                {
                  header: "Distribution",
                  cell: (d) => (
                    <span className="flex flex-col">
                      <span className="font-medium">{d.title || "Untitled distribution"}</span>
                      {d.description && (
                        <span className="text-xs text-muted-foreground">{d.description}</span>
                      )}
                    </span>
                  ),
                },
                {
                  header: "Format",
                  cell: (d) => d.format ?? <span className="text-muted-foreground">—</span>,
                },
                {
                  header: "State",
                  cell: (d) => (
                    <span className="inline-flex items-center gap-1.5">
                      <PublicationBadge draft={d.draft || dataset.draft} />
                      {/* A draft dataset hides them all; their own state matters once it is published. */}
                      {!dataset.draft && (
                        <PublicationToggle
                          kind="distribution"
                          id={d.id}
                          draft={d.draft}
                          title={d.title}
                          compact
                        />
                      )}
                    </span>
                  ),
                },
                {
                  header: "Connector (Instance & Template)",
                  cell: (d) => (
                    <DistributionConnectorCell distribution={d} onInstantiate={setInstantiating} />
                  ),
                },
                {
                  header: "Data service",
                  cell: (d) => (
                    <Link
                      to="/catalog/$catalogId/data-service/$dataServiceId"
                      params={{ catalogId, dataServiceId: d.accessService }}
                      onClick={(e: React.MouseEvent) => e.stopPropagation()}
                      className="inline-flex items-center gap-1 text-brand-sky hover:underline"
                    >
                      <Identifier value={d.accessService} copyable={false} />
                      <ArrowUpRight className="h-3.5 w-3.5" />
                    </Link>
                  ),
                },
                {
                  header: "Issued",
                  accessorKey: "issued",
                  className: "whitespace-nowrap",
                  cell: (d) => <FormatDate date={d.issued} format="YYYY-MM-DD" />,
                },
                {
                  header: "",
                  className: "text-right",
                  cell: (d) => (
                    <span
                      className="inline-flex items-center gap-1"
                      onClick={(e: React.MouseEvent) => e.stopPropagation()}
                    >
                      <Button
                        size="icon_sm"
                        variant="ghost"
                        title="Instantiate or replace connector from template"
                        onClick={() =>
                          setInstantiating({
                            distributionId: d.id,
                            distributionTitle: d.title,
                          })
                        }
                      >
                        <Plug />
                      </Button>
                      <Button
                        size="icon_sm"
                        variant="ghost"
                        title="Edit distribution"
                        onClick={() => setEditing({ kind: "distribution", id: d.id })}
                      >
                        <Pencil />
                      </Button>
                      <Button
                        size="icon_sm"
                        variant="ghost"
                        title="Delete distribution"
                        className="text-danger-700 dark:text-danger-300"
                        onClick={() =>
                          setDeleting({ kind: "distribution", id: d.id, title: d.title })
                        }
                      >
                        <Trash2 />
                      </Button>
                    </span>
                  ),
                },
              ]}
            />
          </QueryPanel>
        </TabsContent>

        <TabsContent value="conformance" className="pt-3">
          <DoctorPanel report={doctor} />
        </TabsContent>

        <TabsContent value="metadata" className="pt-3">
          <JsonTable value={dataset} expandDepth={1} />
        </TabsContent>
      </Tabs>

      <PolicyComposer
        open={composerOpen}
        onOpenChange={setComposerOpen}
        targetLabel={dataset.title ?? dataset.id}
        onSubmit={async (parts, description) => {
          await PolicyTemplateApi.compose({
            entityId: datasetId,
            entityType: "Dataset",
            parts,
            description,
          });
          await refetchPolicies();
        }}
      />

      <InstantiateConnectorDialog
        open={!!instantiating}
        onOpenChange={(open) => !open && setInstantiating(null)}
        distributionId={instantiating?.distributionId}
        distributionTitle={instantiating?.distributionTitle}
        initialTemplateName={instantiating?.templateName}
        initialTemplateVersion={instantiating?.templateVersion}
      />

      <CatalogResourceEditor
        target={editing}
        onClose={() => setEditing(null)}
        catalogId={catalogId}
      />
      <DeleteResourceDialog
        target={deleting}
        onClose={() => setDeleting(null)}
        onDeleted={(t) => t.kind === "dataset" && navigate({ to: "/my-catalog" })}
      />
    </PageLayout>
  );
}
