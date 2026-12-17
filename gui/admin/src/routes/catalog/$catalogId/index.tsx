import { PublishedCatalogLink } from "shared/src/components/catalog/PublishedDocument";
import { createFileRoute, Link } from "@tanstack/react-router";
import { Plus } from "lucide-react";
import { PageLayout } from "@eunomia/ui";
import { PageHeader } from "@eunomia/ui";
import { PageSection } from "@eunomia/ui";
import { FieldGrid } from "@eunomia/ui";
import { FormatDate } from "@eunomia/ui";
import { Button } from "@eunomia/ui";
import { Badge } from "@eunomia/ui";
import { Identifier } from "@eunomia/ui";
import { ParticipantLabel } from "@eunomia/ui";
import DatasetItem from "shared/src/components/ui/dataset-item";
import { ResourcePoliciesPanel } from "shared/src/components/catalog/ResourcePoliciesPanel";
import { useGetCatalogById, useGetMainCatalogs } from "shared/src/data/orval/catalogs/catalogs";
import { useGetDatasetsByCatalogId } from "shared/src/data/orval/datasets/datasets";
import { useGetDataServicesByCatalogId } from "shared/src/data/orval/data-services/data-services";
import { useMyself } from "shared/src/data/useMyself";
import { CatalogViews, type CatalogDoc } from "shared/src/data/catalog";

/** A catalog of this connector: its metadata, data services and datasets. */
const CatalogPage = () => {
  const { catalogId } = Route.useParams();
  const myAgent = useMyself();
  const { data: catalogData } = useGetCatalogById(catalogId);
  const { data: mainData } = useGetMainCatalogs();
  const { data: datasetsData } = useGetDatasetsByCatalogId(catalogId);
  const { data: dataservicesData } = useGetDataServicesByCatalogId(catalogId);

  const catalog =
    catalogData?.status === 200 ? CatalogViews.catalog(catalogData.data as CatalogDoc) : undefined;
  const datasets =
    datasetsData?.status === 200 ? CatalogViews.list(datasetsData.data, CatalogViews.dataset) : [];
  const dataservices =
    dataservicesData?.status === 200
      ? CatalogViews.list(dataservicesData.data, CatalogViews.dataService)
      : [];

  if (!catalog) return null;
  const own = !catalog.participantId || catalog.participantId === myAgent?.participant_id;

  // The main catalog keeps its policies in My catalog; this page shows it as a consumer sees it.
  const main =
    mainData?.status !== 200 || CatalogViews.catalog(mainData.data as CatalogDoc).id === catalogId;

  return (
    <PageLayout>
      <PageHeader
        eyebrow="Catalog"
        title={catalog.title || `${myAgent?.participant_nick ?? "My"} catalog`}
        badge={own && <Badge variant="outline">Mine</Badge>}
        description={catalog.description || undefined}
        actions={
          own && (
            <>
              <PublishedCatalogLink id={catalog.id} />
              <Link to="/my-catalog/new">
                <Button>
                  <Plus />
                  New dataset
                </Button>
              </Link>
            </>
          )
        }
      />

      <PageSection title="Summary">
        <FieldGrid
          columns={4}
          fields={[
            {
              label: "Publisher",
              value: <ParticipantLabel id={catalog.participantId || myAgent?.participant_id} />,
            },
            { label: "Issued", value: <FormatDate date={catalog.issued || null} /> },
            {
              label: "Homepage",
              value: catalog.homepage ? (
                <a href={catalog.homepage} className="text-brand-sky hover:underline break-all">
                  {catalog.homepage}
                </a>
              ) : null,
            },
            { label: "Identifier", value: <Identifier value={catalog.id} tail={36} /> },
          ]}
        />
      </PageSection>

      <PageSection title="Data services">
        <FieldGrid
          columns={2}
          fields={dataservices.flatMap((ds) => [
            { label: "Data service", value: <Identifier value={ds.id} tail={36} /> },
            {
              label: "Endpoint",
              value: ds.endpointURL ? (
                <span className="font-mono text-xs">{ds.endpointURL}</span>
              ) : null,
            },
          ])}
        />
      </PageSection>

      {own && !main && (
        <div id="policies">
          <PageSection title="Policies">
            <ResourcePoliciesPanel kind="catalog" resourceId={catalogId} title={catalog.title} />
          </PageSection>
        </div>
      )}

      <PageSection title={`Datasets · ${datasets.length}`}>
        {datasets.length > 0 ? (
          <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
            {datasets.map((dataset) => (
              <DatasetItem
                key={dataset.id}
                title={dataset.title}
                description={dataset.description}
                date={dataset.issued}
                prevRoute={catalog.id}
                datasetId={dataset.id}
                ownDataset={own}
                dataset={dataset}
              />
            ))}
          </div>
        ) : (
          <p className="text-sm text-muted-foreground">This catalog has no datasets yet.</p>
        )}
      </PageSection>
    </PageLayout>
  );
};

export const Route = createFileRoute("/catalog/$catalogId/")({
  component: CatalogPage,
});
