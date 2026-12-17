// Where a policy over a resource was written: on it, or on a catalog above.

import { Link } from "@tanstack/react-router";
import { ArrowUpRight } from "lucide-react";
import { Badge } from "@eunomia/ui";
import { CatalogViews, type CatalogDoc } from "shared/src/data/catalog";
import { useGetMainCatalogs } from "shared/src/data/orval/catalogs/catalogs";
import type { PolicyOrigin } from "shared/src/data/orval/model";

/** "Own", or "Inherited from" the catalog, as a link to its policies, the only place to change it. */
export function PolicyOriginBadge({ origin }: { origin: PolicyOrigin }) {
  const { data } = useGetMainCatalogs();
  const main = data?.status === 200 ? CatalogViews.catalog(data.data as CatalogDoc).id : undefined;
  if (!origin.inherited) {
    return (
      <Badge variant="outline" size="sm">
        Own
      </Badge>
    );
  }
  const label = (
    <Badge variant="info" size="sm" className="inline-flex items-center gap-1">
      Inherited from {origin.title || "a catalog"} <ArrowUpRight className="h-3 w-3" />
    </Badge>
  );
  return origin.id === main ? (
    <Link to="/my-catalog" search={{ tab: "policies" } as never}>
      {label}
    </Link>
  ) : (
    <Link to="/catalog/$catalogId" params={{ catalogId: origin.id }} hash="policies">
      {label}
    </Link>
  );
}
