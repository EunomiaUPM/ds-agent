import { DisclosureArrow, DisclosurePanel } from "@eunomia/ui";
import React, { useState } from "react";
import { CatalogViews, dspTitle } from "../../data/catalog";
import { DcatVocabularies } from "../../data/dcat";
import { encodePathId, Heading } from "@eunomia/ui";
import { Badge } from "@eunomia/ui";
import { FormatDate } from "@eunomia/ui";
import { Link } from "@tanstack/react-router";
import { useGetDistributionsByDatasetId } from "shared/src/data/orval/distributions/distributions";
import { useGetResourcePolicies } from "../../data/orval/resource-policies/resource-policies";
import { Card, CardHeader, CardContent, CardFooter } from "@eunomia/ui";
import {
  ArrowUpRight,
  ShieldCheck,
  Layers,
  Calendar,
  Pencil,
  Trash2,
} from "lucide-react";
import { Button } from "@eunomia/ui";
import { PublicationBadge } from "../catalog/Publication";

interface DatasetItemProps {
  date: string;
  title: string;
  description?: string;
  prevRoute: string;
  datasetId: string;
  ownDataset: boolean;
  fromMyCatalog?: boolean;
  dataset: any;
  /** Shown as card actions when given: own datasets only. */
  onEdit?: () => void;
  onDelete?: () => void;
}

const DatasetItem: React.FC<DatasetItemProps> = ({
  date,
  title,
  description,
  prevRoute,
  datasetId,
  ownDataset,
  fromMyCatalog,
  dataset,
  onEdit,
  onDelete,
}) => {
  const { data: distributionsData, isPending: distributionsPending } =
    useGetDistributionsByDatasetId(datasetId);
  // A peer's dataset brings its offers; an own one publishes also those of its catalogs.
  const { data: policiesData, isPending: policiesPending } = useGetResourcePolicies(datasetId, {
    query: { enabled: ownDataset && !dataset?.hasPolicy },
  });

  const distributions: any[] = dataset?.distribution
    ? dataset.distribution
    : distributionsData?.status === 200
      ? CatalogViews.list(distributionsData.data, CatalogViews.distribution)
      : [];

  const policies: any[] = dataset?.hasPolicy
    ? dataset.hasPolicy
    : policiesData?.status === 200
      ? (policiesData.data.effective ?? [])
      : [];

  const panelId = React.useId();
  const [showMore, setShowMore] = useState(false);

  const datasetUrl = ownDataset
    ? `/catalog/${prevRoute}/dataset/${datasetId}`
    : `/catalog/participant/${encodePathId(prevRoute)}/dataset/${datasetId}`;

  return (
    <Card
      variant="interactive"
      className="h-full flex flex-col justify-between group transition-all duration-200"
    >
      <CardHeader className="p-4 pb-2.5 space-y-1.5">
        <Link to={datasetUrl} state={{ fromMyCatalog }}>
          <div className="flex items-start justify-between gap-2">
            <Heading
              level="h5"
              className="!mb-0 font-semibold text-foreground group-hover:text-brand-sky underline-offset-2 hover:underline line-clamp-1"
            >
              {title || "Untitled Dataset"}
            </Heading>
            <span className="flex flex-shrink-0 items-center gap-1.5">
              {/* Published is the norm; only a draft is worth a mark on the card. */}
              {ownDataset && dataset?.draft === true && <PublicationBadge draft />}
              <ArrowUpRight className="h-4 w-4 text-muted-foreground group-hover:text-brand-sky transition-colors flex-shrink-0 mt-0.5" />
            </span>
          </div>
        </Link>
        {description && (
          <p className="text-xs text-muted-foreground line-clamp-2 leading-relaxed">
            {description}
          </p>
        )}
      </CardHeader>

      <CardContent className="px-4 pb-3 space-y-2.5">
        {(dataset?.keywords?.length > 0 || dataset?.themes?.length > 0) && (
          <div className="flex flex-wrap gap-1">
            {(dataset.themes ?? []).map((t: string) => (
              <span
                key={t}
                title={t}
                className="rounded bg-brand-sky/10 px-1.5 py-0.5 text-xs text-brand-sky"
              >
                {DcatVocabularies.label(DcatVocabularies.themes, t)}
              </span>
            ))}
            {(dataset.keywords ?? []).slice(0, 5).map((k: string) => (
              <span
                key={k}
                className="rounded bg-surface-2 px-1.5 py-0.5 text-xs text-foreground-300"
              >
                {k}
              </span>
            ))}
          </div>
        )}
        <div className="flex flex-wrap items-center gap-2">
          <Badge variant={policies.length > 0 ? "secondary" : "outline"}>
            <ShieldCheck className="h-3 w-3" />
            {!ownDataset || dataset?.hasPolicy || policiesData?.status === 200 ? (
              <>
                {policies.length} {policies.length === 1 ? "Policy" : "Policies"}
              </>
            ) : (
              <span aria-busy={policiesPending}>
                {policiesPending ? "…" : "Unavailable"} Policies
              </span>
            )}
          </Badge>

          <Badge variant="outline">
            <Layers className="h-3 w-3" />
            {dataset?.distribution || distributionsData?.status === 200 ? (
              <>
                {distributions.length}{" "}
                {distributions.length === 1 ? "Distribution" : "Distributions"}
              </>
            ) : (
              <span aria-busy={distributionsPending}>
                {distributionsPending ? "…" : "Unavailable"} Distributions
              </span>
            )}
          </Badge>

          {(policies.length > 0 || distributions.length > 0) && (
            <button
              type="button"
              aria-controls={panelId} aria-expanded={showMore} onClick={() => setShowMore((prev) => !prev)}
              className="inline-flex min-h-7 items-center gap-0.5 text-xs text-muted-foreground hover:text-foreground ml-auto transition-colors font-medium"
            >
              <span>{showMore ? "Less" : "Details"}</span>
              <DisclosureArrow open={showMore} />
            </button>
          )}
        </div>

        <DisclosurePanel id={panelId} open={showMore}>
          <div className="pt-2 border-t border-line flex flex-col gap-2">
            {policies.length > 0 && (
              <div className="flex flex-col gap-1">
                <span className="text-xs font-mono uppercase text-muted-foreground">Policies</span>
                <div className="flex flex-wrap gap-1">
                  {policies.map((p: any, idx: number) => {
                    const policyTitle =
                      p.description
                        ?.split(" ")
                        .slice(0, 3)
                        .map((w: string) => w.charAt(0).toUpperCase() + w.slice(1))
                        .join(" ") || `Policy #${idx + 1}`;
                    return (
                      <Badge key={idx} variant="detail" className="text-xs py-0.5 px-1.5">
                        {policyTitle}
                      </Badge>
                    );
                  })}
                </div>
              </div>
            )}

            {distributions.length > 0 && (
              <div className="flex flex-col gap-1">
                <span className="text-xs font-mono uppercase text-muted-foreground">
                  Distributions
                </span>
                <div className="flex flex-wrap gap-1">
                  {distributions.map((d: any, idx: number) => (
                    <Badge key={idx} variant="detail" className="text-xs py-0.5 px-1.5">
                      {dspTitle(d) || `Distribution #${idx + 1}`}
                    </Badge>
                  ))}
                </div>
              </div>
            )}
          </div>
        </DisclosurePanel>
      </CardContent>

      <CardFooter className="px-4 py-2 flex items-center justify-between text-xs border-t border-line bg-surface-2 rounded-b-xl">
        <span className="font-mono text-foreground-300 truncate max-w-[140px]">
          {datasetId ? `#${datasetId.slice(-8)}` : ""}
        </span>
        <div className="flex items-center gap-1 text-muted-foreground">
          <Calendar className="h-3 w-3 opacity-60" />
          <FormatDate date={date} />
          {onEdit && (
            <Button
              size="icon_sm"
              variant="ghost"
              title="Edit dataset"
              className="ml-1 h-7 w-7"
              onClick={onEdit}
            >
              <Pencil />
            </Button>
          )}
          {onDelete && (
            <Button
              size="icon_sm"
              variant="ghost"
              title="Delete dataset"
              className="h-7 w-7 hover:text-danger-700 dark:hover:text-danger-300"
              onClick={onDelete}
            >
              <Trash2 />
            </Button>
          )}
        </div>
      </CardFooter>
    </Card>
  );
};

export default DatasetItem;
