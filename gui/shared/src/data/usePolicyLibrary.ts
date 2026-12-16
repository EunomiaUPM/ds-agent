// The policy library as the editors use it: the latest version of every template the user sees.

import { useMemo } from "react";
import type { PaginatedPolicyTemplateDto, PolicyTemplateDto } from "shared/src/data/orval/model";
import { useGetAllPolicyTemplates } from "shared/src/data/orval/policy-templates/policy-templates";
import { PolicyTemplateApi } from "shared/src/data/policyTemplateApi";

/** `pending` until the library has answered; an editor that reads pieces back waits for it. */
export function usePolicyLibrary(enabled = true): {
  templates: PolicyTemplateDto[];
  pending: boolean;
} {
  const { data, isPending } = useGetAllPolicyTemplates({ limit: 100 }, { query: { enabled } });
  const templates = useMemo(() => {
    const items = data?.status === 200 ? (data.data as PaginatedPolicyTemplateDto).items : [];
    return PolicyTemplateApi.group(items).map((g) => g.latest);
  }, [data]);
  return { templates, pending: isPending };
}
