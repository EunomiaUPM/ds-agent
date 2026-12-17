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

import {
  Accordion,
  AccordionContent,
  AccordionItem,
  AccordionTrigger,
  Badge,
  JsonViewer,
  PageSection,
  RelativeTime,
  cn,
} from "@eunomia/ui";
import type { CompiledPolicyGroupDto } from "shared/src/data/orval/model";

export interface CompiledGroupSummary {
  groupId: string;
  status: string;
  version: number;
  updatedAt: string;
  engines: string[];
  perAccess: boolean;
  requiredParts: string[];
  stateKeys: string[];
  enforcedRuleCount: number;
  commitmentCount: number;
  hasUsageCounter: boolean;
  uses: number;
  usageLimit?: number;
  remainingUses?: number;
  usagePercent?: number;
  isQuotaExhausted: boolean;
}

/** Formats a camelCase `ContextPart` wire token (`usage`, `claims`) into a readable chip label. */
function formatContextPart(part: string): string {
  if (!part) return part;
  return part.charAt(0).toUpperCase() + part.slice(1);
}

/** Extracts live usage quota, required PIPs, and rule counts from a `CompiledPolicyGroupDto`. */
export function summarizeCompiledPolicyGroup(group: CompiledPolicyGroupDto): CompiledGroupSummary {
  const state = (group.runtimeState ?? {}) as Record<string, unknown>;
  const rawUses = state.uses;
  const uses = typeof rawUses === "number" && Number.isFinite(rawUses) ? Math.max(0, rawUses) : 0;

  const planLimits = group.policies
    .map((item) => item.plan.usageLimit)
    .filter((limit): limit is number => typeof limit === "number" && Number.isFinite(limit));
  const stateLimit =
    typeof state.usage_limit === "number" && Number.isFinite(state.usage_limit)
      ? state.usage_limit
      : undefined;
  const allLimits = stateLimit !== undefined ? [stateLimit, ...planLimits] : planLimits;
  const usageLimit = allLimits.length > 0 ? Math.min(...allLimits) : undefined;

  const engines = Array.from(
    new Set(
      group.policies
        .map((item) => item.engine || item.plan.engine)
        .filter((e): e is string => Boolean(e)),
    ),
  );
  const perAccess = group.policies.some((item) => item.plan.perAccess);
  const requiredParts = Array.from(
    new Set(group.policies.flatMap((item) => item.plan.requiredParts ?? []).map(formatContextPart)),
  );
  const stateKeys = Array.from(
    new Set(group.policies.flatMap((item) => item.plan.stateKeys ?? [])),
  );

  const enforcedRuleCount = group.policies.reduce(
    (sum, item) =>
      sum + (item.plan.permissions?.length ?? 0) + (item.plan.prohibitions?.length ?? 0),
    0,
  );
  const commitmentCount = group.policies.reduce(
    (sum, item) => sum + (item.plan.commitments?.length ?? 0),
    0,
  );

  const hasUsageCounter = usageLimit !== undefined || "uses" in state || stateKeys.includes("uses");
  const remainingUses = usageLimit !== undefined ? Math.max(0, usageLimit - uses) : undefined;
  const usagePercent =
    usageLimit !== undefined && usageLimit > 0
      ? Math.min(100, Math.round((uses / usageLimit) * 100))
      : undefined;
  const isQuotaExhausted =
    group.status === "FULFILLED" || (usageLimit !== undefined && uses >= usageLimit);

  return {
    groupId: group.groupId,
    status: group.status,
    version: group.version,
    updatedAt: group.updatedAt,
    engines,
    perAccess,
    requiredParts,
    stateKeys,
    enforcedRuleCount,
    commitmentCount,
    hasUsageCounter,
    uses,
    usageLimit,
    remainingUses,
    usagePercent,
    isQuotaExhausted,
  };
}

/** Displays the persisted PRP policy group, live PostgreSQL usage quota, and PDP/PIP requirements. */
export function CompiledPolicyGroupSection({ group }: { group?: CompiledPolicyGroupDto }) {
  if (!group) return null;
  const summary = summarizeCompiledPolicyGroup(group);

  return (
    <PageSection
      title="Runtime enforcement & quota"
      action={
        <div className="flex flex-wrap items-center gap-2 text-xs">
          <Badge variant="status" state={summary.status} size="sm">
            Group: {summary.status}
          </Badge>
          <span className="font-mono text-muted-foreground">
            state v{summary.version} · updated <RelativeTime date={summary.updatedAt} />
          </span>
        </div>
      }
    >
      <div className="space-y-4">
        {summary.hasUsageCounter && (
          <div className="space-y-2 rounded-lg border border-line bg-surface-2 p-3.5">
            <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
              <span className="font-medium text-text">
                Dataplane delivery quota (<code className="font-mono">odrl:count</code>)
              </span>
              <span className="font-mono font-semibold tabular-nums text-text">
                {summary.usageLimit !== undefined
                  ? `${summary.uses} / ${summary.usageLimit} uses consumed (${summary.remainingUses} remaining${summary.isQuotaExhausted ? " · exhausted" : ""})`
                  : `${summary.uses} uses recorded`}
              </span>
            </div>

            {summary.usagePercent !== undefined && (
              <div
                className="h-2.5 w-full overflow-hidden rounded-full border border-line bg-surface-0"
                role="progressbar"
                aria-valuenow={summary.uses}
                aria-valuemin={0}
                aria-valuemax={summary.usageLimit}
              >
                <div
                  className={cn(
                    "h-full transition-all duration-300",
                    summary.isQuotaExhausted ? "bg-warn-500" : "bg-brand-sky",
                  )}
                  style={{ width: `${summary.usagePercent}%` }}
                />
              </div>
            )}

            <p className="text-xs text-muted-foreground">
              {summary.isQuotaExhausted
                ? "All permitted deliveries under this agreement have been consumed; further dataplane requests are rejected with HTTP 410 Gone."
                : "Updated atomically in PostgreSQL (compiled_policy_groups.runtime_state) on every permitted PULL request or PUSH delivery."}
            </p>
          </div>
        )}

        <div className="grid grid-cols-1 gap-3 text-xs sm:grid-cols-2 lg:grid-cols-4">
          <div className="rounded-lg border border-line bg-surface-2 p-3">
            <div className="text-muted-foreground">PDP engine</div>
            <div className="mt-1 font-mono font-semibold text-text">
              {summary.engines.length > 0 ? summary.engines.join(", ") : "eunomia-odrl/v1"}
            </div>
          </div>

          <div className="rounded-lg border border-line bg-surface-2 p-3">
            <div className="text-muted-foreground">Dataplane gate (PEP)</div>
            <div className="mt-1 font-medium text-text">
              {summary.perAccess ? (
                <>
                  Evaluated on every access (<code className="font-mono">perAccess</code>)
                </>
              ) : (
                "Static agreement check"
              )}
            </div>
          </div>

          <div className="rounded-lg border border-line bg-surface-2 p-3">
            <div className="text-muted-foreground">Attributes resolved (PIPs)</div>
            <div className="mt-1 flex flex-wrap gap-1">
              {summary.requiredParts.length > 0 ? (
                summary.requiredParts.map((part) => (
                  <Badge key={part} variant="outline" size="xs" className="font-mono">
                    {part}
                  </Badge>
                ))
              ) : (
                <span className="text-muted-foreground">None (unconditional)</span>
              )}
            </div>
          </div>

          <div className="rounded-lg border border-line bg-surface-2 p-3">
            <div className="text-muted-foreground">Rule breakdown</div>
            <div className="mt-1 flex flex-wrap gap-1.5">
              <Badge variant="success" size="xs">
                {summary.enforcedRuleCount} enforced
              </Badge>
              {summary.commitmentCount > 0 ? (
                <Badge variant="warn" size="xs">
                  {summary.commitmentCount}{" "}
                  {summary.commitmentCount === 1 ? "commitment" : "commitments"}
                </Badge>
              ) : (
                <Badge variant="secondary" size="xs">
                  0 commitments
                </Badge>
              )}
            </div>
          </div>
        </div>

        <Accordion type="multiple">
          <AccordionItem value="compiled-group" className="border-none">
            <AccordionTrigger className="py-2 text-xs text-foreground-300 hover:no-underline">
              <span>
                Inspect compiled policy group (<code className="font-mono">{summary.groupId}</code>)
              </span>
            </AccordionTrigger>
            <AccordionContent>
              <JsonViewer value={group} />
            </AccordionContent>
          </AccordionItem>
        </Accordion>
      </div>
    </PageSection>
  );
}
