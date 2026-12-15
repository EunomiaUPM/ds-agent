import { pageCache, preparePage } from "@/navigation";
import { getGetAllPolicyTemplatesQueryOptions } from "shared/src/data/orval/policy-templates/policy-templates";
import { QueryPanel } from "shared/src/components/QueryTable";
import { useMemo, useState } from "react";
import { createFileRoute, Link, useNavigate } from "@tanstack/react-router";
import { Library, Plus } from "lucide-react";
import { PageLayout } from "@eunomia/ui";
import { PageHeader } from "@eunomia/ui";
import { DataTable } from "@eunomia/ui";
import { Button } from "@eunomia/ui";
import { Badge } from "@eunomia/ui";
import { Input } from "@eunomia/ui";
import { FormatDate } from "@eunomia/ui";
import { SegmentedControl } from "@eunomia/ui";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@eunomia/ui";
import { ControlPointChips } from "shared/src/components/policy/ControlPointChips";
import { useGetAllPolicyTemplates } from "shared/src/data/orval/policy-templates/policy-templates";
import {
  CONTROL_POINTS,
  PolicyTemplateApi,
  type TemplateGroup,
} from "shared/src/data/policyTemplateApi";
import type {
  ControlPoint,
  PaginatedPolicyTemplateDto,
  PolicyTemplateKind,
} from "shared/src/data/orval/model";

export const Route = createFileRoute("/my-catalog/policies/")({
  loader: ({ context: { queryClient } }) =>
    preparePage(
      queryClient.prefetchQuery({
        ...getGetAllPolicyTemplatesQueryOptions({ limit: 100 }),
        ...pageCache,
      }),
    ),
  component: PolicyLibraryPage,
});

type KindFilter = PolicyTemplateKind | "all";

const KIND_OPTIONS: { value: KindFilter; label: string; hint?: string }[] = [
  { value: "all", label: "All" },
  { value: "policy", label: "Policies", hint: "Whole policies" },
  { value: "rule", label: "Rules", hint: "One permission, prohibition or obligation" },
  { value: "constraint", label: "Constraints", hint: "A condition that joins rules" },
];

function PolicyLibraryPage() {
  const navigate = useNavigate();
  const [kind, setKind] = useState<KindFilter>("all");
  const [point, setPoint] = useState<ControlPoint | "any">("any");
  const [search, setSearch] = useState("");
  const { data, isPending, refetch } = useGetAllPolicyTemplates(
    {
      limit: 100,
      kind: kind === "all" ? undefined : kind,
      control_point: point === "any" ? undefined : point,
    },
    { query: { staleTime: pageCache.staleTime } },
  );
  const groups = useMemo(() => {
    const items = data?.status === 200 ? (data.data as PaginatedPolicyTemplateDto).items : [];
    const q = search.trim().toLowerCase();
    return PolicyTemplateApi.group(items).filter(
      (g) => !q || `${PolicyTemplateApi.title(g.latest)} ${g.id}`.toLowerCase().includes(q),
    );
  }, [data, search]);
  const filtered = kind !== "all" || point !== "any" || !!search;

  return (
    <PageLayout>
      <PageHeader
        eyebrow="My catalog"
        title="Policy library"
        description="Combine constraints and rules into reusable ODRL policies for your offers."
        actions={
          <Button asChild>
            <Link to="/my-catalog/policies/new">
              <Plus /> New template
            </Link>
          </Button>
        }
      />

      <div className="mb-4 flex flex-wrap items-center gap-2">
        <SegmentedControl value={kind} onChange={setKind} options={KIND_OPTIONS} ariaLabel="Kind" />
        <Select value={point} onValueChange={(v) => setPoint(v as ControlPoint | "any")}>
          <SelectTrigger className="h-8 w-48 text-xs">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="any">Any control point</SelectItem>
            {CONTROL_POINTS.map((p) => (
              <SelectItem key={p.value} value={p.value}>
                {p.label}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <Input
          placeholder="Search by title…"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          onClear={() => setSearch("")}
          containerClassName="w-64"
          className="h-8 text-xs"
        />
      </div>

      <QueryPanel pending={isPending} failed={data?.status !== 200} retry={refetch}>
        {groups.length === 0 && !filtered ? (
          <div className="rounded-lg border border-dashed border-line px-6 py-12 text-center">
            <Library className="mx-auto h-10 w-10 text-muted-foreground" />
            <p className="mt-3 text-sm font-medium">No templates yet</p>
            <p className="mx-auto mt-1 max-w-md text-sm text-muted-foreground">
              The connector seeds a library at start-up from its policy templates folder; you can
              add your own pieces too.
            </p>
          </div>
        ) : (
          <DataTable<TemplateGroup>
            data={groups}
            keyExtractor={(g) => g.id}
            hideToolbar
            emptyMessage="No template matches."
            onRowClick={(g) =>
              navigate({ to: "/my-catalog/policies/$templateId", params: { templateId: g.id } })
            }
            columns={[
              {
                header: "Template",
                cell: (g) => (
                  <span className="flex flex-col">
                    <span className="font-medium">{PolicyTemplateApi.title(g.latest)}</span>
                    {g.latest.description && (
                      <span className="text-xs text-muted-foreground">
                        {PolicyTemplateApi.text(g.latest.description)}
                      </span>
                    )}
                  </span>
                ),
              },
              {
                header: "Kind",
                cell: (g) => (
                  <Badge
                    variant={
                      g.latest.kind === "rule"
                        ? "info"
                        : g.latest.kind === "constraint"
                          ? "outline"
                          : "secondary"
                    }
                  >
                    {g.latest.kind ?? "policy"}
                  </Badge>
                ),
              },
              {
                header: "Applies at",
                cell: (g) => <ControlPointChips points={g.latest.controlPoints} />,
              },
              {
                header: "Latest",
                cell: (g) => (
                  <span className="inline-flex items-center gap-1.5 font-mono text-xs">
                    <span>v{g.latest.version}</span>
                    {g.versions.length > 1 && (
                      <span className="text-muted-foreground">({g.versions.length})</span>
                    )}
                  </span>
                ),
              },
              {
                header: "Pieces used",
                cell: (g) => (
                  <span className="text-sm text-foreground-300">
                    {PolicyTemplateApi.references(g.latest.content).length || "—"}
                  </span>
                ),
              },
              {
                header: "Updated",
                cell: (g) => <FormatDate date={g.latest.date} />,
              },
            ]}
          />
        )}
      </QueryPanel>
    </PageLayout>
  );
}
