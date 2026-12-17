import { useState } from "react";
import { Button } from "@eunomia/ui";
import { CatalogViews } from "../../data/catalog";
import { useGetDistributionsByDatasetId } from "../../data/orval/distributions/distributions";
import { useGetResourcePolicies } from "../../data/orval/resource-policies/resource-policies";

/** Reuse cached card data. Fetch uncached relationships only on explicit request. */
export function DatasetCounts({ id }: { id: string }) {
  const [requested, setRequested] = useState(false);
  const options = { query: { enabled: requested } };
  const distributions = useGetDistributionsByDatasetId(id, options);
  const policies = useGetResourcePolicies(id, options);
  const distributionCount =
    distributions.data?.status === 200
      ? CatalogViews.list(distributions.data.data, CatalogViews.distribution).length
      : undefined;
  const policyCount =
    policies.data?.status === 200 ? (policies.data.data.effective?.length ?? 0) : undefined;
  const ready = distributionCount !== undefined && policyCount !== undefined;
  const loading = distributions.isFetching || policies.isFetching;
  if (!ready && !loading)
    return (
      <Button
        variant="link"
        size="sm"
        onClick={() => {
          if (requested) {
            void distributions.refetch();
            void policies.refetch();
          } else setRequested(true);
        }}
      >
        {requested ? "Retry" : "Show counts"}
      </Button>
    );
  return (
    <span aria-busy={loading}>
      {distributionCount ?? "…"} {distributionCount === 1 ? "distribution" : "distributions"} ·{" "}
      {policyCount ?? "…"} {policyCount === 1 ? "policy" : "policies"}
    </span>
  );
}
