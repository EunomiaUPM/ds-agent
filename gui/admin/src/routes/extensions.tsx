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

import { createFileRoute } from "@tanstack/react-router";
import { useGetExtensions } from "shared/src/data/orval/extensions/extensions";
import { ExtensionEntry, ExtensionFinding } from "shared/src/data/orval/model";
import { QueryPanel } from "shared/src/components/QueryTable";
import { Badge, DataTable, PageHeader, PageLayout, PageSection } from "@eunomia/ui";

export const Route = createFileRoute("/extensions")({
  component: RouteComponent,
});

// The points in the order a reader meets them: flows first, then the policy pieces.
const POINTS = [
  { value: "checkpoint", label: "Checkpoints" },
  { value: "checkpoint.rule", label: "Checkpoint rules" },
  { value: "policy.action", label: "Policy actions" },
  { value: "policy.left_operand", label: "Left operands" },
  { value: "policy.operator", label: "Operators" },
];

/** The last segment of a Rust path, which is all a reader needs. */
function shortPath(value: string): string {
  return value.includes("::") ? value.split("::").pop()! : value;
}

/** What the point says of a piece, as `name: value` pairs. */
function details(entry: ExtensionEntry): string {
  if (!entry.details) return "";
  return Object.entries(entry.details)
    .filter(([, v]) => v !== null && v !== undefined && !(Array.isArray(v) && v.length === 0))
    .map(([k, v]) => `${k}: ${Array.isArray(v) ? v.join(", ") : shortPath(String(v))}`)
    .join(" · ");
}

function RouteComponent() {
  const { data: response, isFetching, isPending, refetch } = useGetExtensions();
  const catalogue = response?.status === 200 ? response.data : undefined;
  const packages = catalogue?.packages ?? [];
  const rank = (severity: string) => (severity === "error" ? 0 : 1);
  const findings = [...(catalogue?.findings ?? [])].sort(
    (a, b) => rank(a.severity) - rank(b.severity),
  );

  return (
    <PageLayout>
      <PageHeader
        title="Extensions"
        description="Read-only inventory of checkpoints, rules and policy components loaded at startup."
      />
      <QueryPanel pending={isPending} failed={!catalogue} retry={refetch}>
        {findings.length > 0 && (
          <PageSection title={`Findings (${findings.length})`}>
            <DataTable<ExtensionFinding>
              data={findings}
              keyExtractor={(f) => `${f.code}-${f.entry}`}
              searchable={false}
              hideToolbar
              columns={[
                {
                  header: "Severity",
                  className: "w-28",
                  cell: (f) => (
                    <Badge variant={f.severity === "error" ? "danger" : "info"} size="sm">
                      {f.severity}
                    </Badge>
                  ),
                },
                { header: "Code", className: "w-56", cell: (f) => <code>{f.code}</code> },
                { header: "Entry", cell: (f) => <code className="break-all">{f.entry}</code> },
                {
                  header: "Message",
                  accessorKey: "message",
                  className: "[overflow-wrap:anywhere]",
                },
              ]}
            />
          </PageSection>
        )}
        <PageSection title="Registered pieces">
          <DataTable<ExtensionEntry>
            data={catalogue?.entries}
            loading={isFetching}
            keyExtractor={(e) => `${e.point}:${e.key}`}
            pageSize={20}
            searchPlaceholder="Search by key or description"
            filterFn={(e, q) => `${e.key} ${e.description}`.toLowerCase().includes(q.toLowerCase())}
            emptyMessage="This agent registered no extensions."
            filters={[
              {
                id: "point",
                label: "Point",
                accessorKey: "point",
                options: POINTS,
              },
              {
                id: "origin",
                label: "Origin",
                options: [
                  { label: "Core", value: "core" },
                  ...packages.map((p) => ({
                    label: p.name,
                    value: `${p.name}@${p.version}`,
                  })),
                ],
                accessorKey: "origin",
              },
              {
                id: "modality",
                label: "Modality",
                options: [
                  { label: "Native", value: "native" },
                  { label: "gRPC", value: "grpc" },
                ],
                accessorKey: "modality",
              },
            ]}
            columns={[
              {
                header: "Point",
                className: "w-40 whitespace-nowrap",
                cell: (e) => POINTS.find((p) => p.value === e.point)?.label ?? e.point,
              },
              { header: "Key", cell: (e) => <code className="break-all">{e.key}</code> },
              {
                header: "Origin",
                className: "w-40",
                cell: (e) => (
                  <Badge variant={e.origin === "core" ? "secondary" : "info"} size="sm">
                    {e.origin}
                  </Badge>
                ),
              },
              {
                header: "Modality",
                className: "w-28",
                cell: (e) => (
                  <Badge variant={e.modality === "native" ? "secondary" : "warning"} size="sm">
                    {e.modality === "grpc" ? "gRPC" : e.modality}
                  </Badge>
                ),
              },
              {
                header: "Description",
                cell: (e) => (
                  <div className="space-y-1">
                    <div>{e.description}</div>
                    <div className="text-xs text-muted-foreground">{details(e)}</div>
                    {e.replaces && (
                      <div className="text-xs text-muted-foreground">replaces {e.replaces}</div>
                    )}
                  </div>
                ),
              },
            ]}
          />
        </PageSection>
      </QueryPanel>
    </PageLayout>
  );
}
