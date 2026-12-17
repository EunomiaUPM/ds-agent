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

import React from "react";
import { createFileRoute } from "@tanstack/react-router";
import { useGetExtensions } from "shared/src/data/orval/extensions/extensions";
import { ExtensionEntry, ExtensionFinding } from "shared/src/data/orval/model";
import { Badge, DataTable, PageHeader, PageLayout, PageSection, QueryPanel } from "@eunomia/ui";

export const Route = createFileRoute("/extensions")({
  component: RouteComponent,
});

// The points in the order a reader meets them: flows first, then the policy pieces and vocabularies.
export const EXTENSION_POINTS = [
  { value: "checkpoint", label: "Checkpoints" },
  { value: "checkpoint.rule", label: "Checkpoint rules" },
  { value: "policy.action", label: "Policy actions" },
  { value: "policy.left_operand", label: "Left operands (PIPs)" },
  { value: "policy.constraint_form", label: "Constraint forms" },
  { value: "policy.operator", label: "Operators" },
  { value: "policy.vocabulary", label: "Vocabularies" },
];

/** The last segment of a Rust path, which is all a reader needs. */
function shortPath(value: string): string {
  return value.includes("::") ? value.split("::").pop()! : value;
}

/** Formats any JSON value safely as human-readable text without producing `[object Object]`. */
export function formatExtensionDetailValue(value: unknown): string {
  if (value === null || value === undefined) return "";
  if (typeof value === "string") return shortPath(value);
  if (typeof value === "number" || typeof value === "boolean") return String(value);
  if (Array.isArray(value)) {
    return value
      .map((item) =>
        item && typeof item === "object" ? JSON.stringify(item) : shortPath(String(item)),
      )
      .join(", ");
  }
  if (typeof value === "object") {
    return Object.entries(value as Record<string, unknown>)
      .map(([k, v]) => `${k} → ${typeof v === "string" ? v : JSON.stringify(v)}`)
      .join(", ");
  }
  return String(value);
}

interface VocabularyTermSummary {
  total: number;
  declarative: number;
  technical: number;
  actions: number;
  leftOperands: number;
  rightOperands: number;
}

/** Summarizes a `policy.vocabulary` entry's namespaces and term enforcement split. */
export function summarizeVocabularyDetails(details?: Record<string, unknown> | null): {
  namespaces: Array<[string, string]>;
  counts: VocabularyTermSummary;
} {
  const rec = details ?? {};
  const nsRaw =
    rec.namespaces && typeof rec.namespaces === "object" && !Array.isArray(rec.namespaces)
      ? (rec.namespaces as Record<string, unknown>)
      : {};
  const namespaces: Array<[string, string]> = Object.entries(nsRaw).filter(
    (entry): entry is [string, string] => typeof entry[1] === "string",
  );

  const rawTerms = Array.isArray(rec.terms) ? (rec.terms as Array<Record<string, unknown>>) : [];
  let declarative = 0;
  let technical = 0;
  let actions = 0;
  let leftOperands = 0;
  let rightOperands = 0;
  for (const term of rawTerms) {
    if (term?.enforcement === "declarative") declarative += 1;
    else technical += 1;
    if (term?.kind === "action") actions += 1;
    else if (term?.kind === "left_operand") leftOperands += 1;
    else if (term?.kind === "right_operand") rightOperands += 1;
  }

  return {
    namespaces,
    counts: {
      total: rawTerms.length,
      declarative,
      technical,
      actions,
      leftOperands,
      rightOperands,
    },
  };
}

/** Renders structured metadata for an extension entry (vocabularies, PIPs, forms, and core pieces). */
function EntryDetails({ entry }: { entry: ExtensionEntry }) {
  const details = (entry.details ?? null) as Record<string, unknown> | null;

  if (entry.point === "policy.vocabulary") {
    const { namespaces, counts } = summarizeVocabularyDetails(details);
    const kindBreakdown = [
      counts.actions > 0
        ? `${counts.actions} ${counts.actions === 1 ? "action" : "actions"}`
        : null,
      counts.leftOperands > 0
        ? `${counts.leftOperands} ${counts.leftOperands === 1 ? "left operand" : "left operands"}`
        : null,
      counts.rightOperands > 0
        ? `${counts.rightOperands} ${counts.rightOperands === 1 ? "concept" : "concepts"}`
        : null,
    ]
      .filter(Boolean)
      .join(", ");

    return (
      <div className="flex flex-wrap items-center gap-1.5 text-xs text-muted-foreground">
        {namespaces.map(([prefix, iri]) => (
          <code
            key={prefix}
            className="rounded border border-line bg-surface-2 px-1.5 py-0.5 font-mono text-2xs text-foreground-300"
          >
            {prefix} → {iri}
          </code>
        ))}
        {counts.technical > 0 && (
          <Badge variant="success" size="xs">
            {counts.technical} technical
          </Badge>
        )}
        {counts.declarative > 0 && (
          <Badge variant="warn" size="xs">
            {counts.declarative} declarative
          </Badge>
        )}
        {kindBreakdown && <span>({kindBreakdown})</span>}
      </div>
    );
  }

  if (!details) {
    return entry.modality === "grpc" ? (
      <div className="text-xs text-muted-foreground">
        <Badge variant="warning" size="xs">
          Remote gRPC PIP (DataAccess enabled)
        </Badge>
      </div>
    ) : null;
  }

  const needs = Array.isArray(details.needs)
    ? details.needs.filter((n): n is string => typeof n === "string")
    : undefined;
  const remaining = Object.entries(details).filter(
    ([k, v]) =>
      k !== "needs" && v !== null && v !== undefined && !(Array.isArray(v) && v.length === 0),
  );

  return (
    <div className="flex flex-wrap items-center gap-1.5 text-xs text-muted-foreground">
      {remaining.map(([k, v], idx) => (
        <React.Fragment key={k}>
          {idx > 0 && <span>·</span>}
          <span>
            {k}:{" "}
            <span className="font-mono text-foreground-300">{formatExtensionDetailValue(v)}</span>
          </span>
        </React.Fragment>
      ))}
      {needs && needs.length > 0 && (
        <>
          {remaining.length > 0 && <span>·</span>}
          <span className="inline-flex flex-wrap items-center gap-1">
            <span>needs:</span>
            {needs.map((part) => (
              <Badge key={part} variant="outline" size="xs" className="font-mono">
                {part}
              </Badge>
            ))}
          </span>
        </>
      )}
      {entry.point === "policy.left_operand" && entry.modality === "grpc" && (
        <Badge variant="warning" size="xs">
          Remote gRPC PIP (DataAccess enabled)
        </Badge>
      )}
    </div>
  );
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
        description="Read-only inventory of checkpoints, rules, constraint forms, vocabularies and PIPs loaded at startup."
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
                options: EXTENSION_POINTS,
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
                  { label: "gRPC PIP", value: "grpc" },
                ],
                accessorKey: "modality",
              },
            ]}
            columns={[
              {
                header: "Point",
                className: "w-44 whitespace-nowrap",
                cell: (e) => EXTENSION_POINTS.find((p) => p.value === e.point)?.label ?? e.point,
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
                className: "w-28 whitespace-nowrap",
                cell: (e) => (
                  <Badge variant={e.modality === "native" ? "secondary" : "warning"} size="sm">
                    {e.modality === "grpc" ? "gRPC PIP" : e.modality}
                  </Badge>
                ),
              },
              {
                header: "Description",
                cell: (e) => (
                  <div className="space-y-1">
                    <div>{e.description}</div>
                    <EntryDetails entry={e} />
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
