// A change to a policy of a catalog reaches every dataset below it: this asks first, naming them.

import React, { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { ConfirmDialog } from "@eunomia/ui";
import type { PaginatedPolicyDependent } from "shared/src/data/orval/model";
import { getGetPolicyDependentsQueryOptions } from "shared/src/data/orval/resource-policies/resource-policies";

export interface PolicyChange {
  title: string;
  description?: React.ReactNode;
  confirmLabel: string;
  destructive?: boolean;
  /** Asks even when no dataset is affected: what is deleted does not come back. */
  always?: boolean;
  run: () => Promise<void>;
}

interface Asked {
  change: PolicyChange;
  dependents: PaginatedPolicyDependent;
  answer: (done: boolean) => void;
  fail: (error: unknown) => void;
}

/** `change` runs a change over a resource's policies, asking first if datasets depend on them; it
 * answers whether the change was made. `dialog` is where it asks. */
export function usePolicyChange(resourceId: string) {
  const queryClient = useQueryClient();
  // What was asked stays while the dialog fades out.
  const [asked, setAsked] = useState<Asked | null>(null);
  const [open, setOpen] = useState(false);

  const change = async (next: PolicyChange): Promise<boolean> => {
    const found = await queryClient.fetchQuery({
      ...getGetPolicyDependentsQueryOptions(resourceId, { limit: 50 }),
      staleTime: 0,
    });
    if (found.status !== 200) throw new Error("Could not tell which datasets this affects.");
    const dependents = found.data;
    if (!dependents.total && !next.always) {
      await next.run();
      return true;
    }
    return new Promise((answer, fail) => {
      setAsked({ change: next, dependents, answer, fail });
      setOpen(true);
    });
  };

  const close = (done: boolean) => {
    asked?.answer(done);
    setOpen(false);
  };

  const dialog = (
    <ConfirmDialog
      open={open}
      onOpenChange={(next) => !next && close(false)}
      title={asked?.change.title ?? ""}
      description={asked?.change.description}
      confirmLabel={asked?.change.confirmLabel}
      destructive={asked?.change.destructive ?? false}
      onConfirm={async () => {
        try {
          await asked?.change.run();
          close(true);
        } catch (error) {
          setOpen(false);
          asked?.fail(error);
        }
      }}
    >
      {asked && <AffectedDatasets dependents={asked.dependents} />}
    </ConfirmDialog>
  );
  return { change, dialog };
}

/** The datasets a policy reaches; those the user does not see are only counted. */
function AffectedDatasets({ dependents }: { dependents: PaginatedPolicyDependent }) {
  const total = dependents.total ?? dependents.items.length;
  if (total === 0) return null;
  const unnamed = total - dependents.items.length;
  return (
    <div className="space-y-2 text-sm">
      <p className="font-medium">
        This affects {total} {total === 1 ? "dataset" : "datasets"}
      </p>
      <ul className="max-h-48 list-disc space-y-0.5 overflow-y-auto pl-5">
        {dependents.items.map((dataset) => (
          <li key={dataset.id}>
            {dataset.catalogId ? (
              <Link
                to="/catalog/$catalogId/dataset/$datasetId"
                params={{ catalogId: dataset.catalogId, datasetId: dataset.id }}
                className="text-brand-sky hover:underline"
              >
                {dataset.title || dataset.id}
              </Link>
            ) : (
              (dataset.title ?? dataset.id)
            )}
          </li>
        ))}
        {unnamed > 0 && <li className="text-muted-foreground">and {unnamed} more</li>}
      </ul>
    </div>
  );
}
