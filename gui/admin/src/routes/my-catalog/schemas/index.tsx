import { pageCache, preparePage } from "@/navigation";
import { getGetSchemasQueryOptions } from "shared/src/data/orval/schemas/schemas";
import { QueryPanel } from "shared/src/components/QueryTable";
import React, { useMemo, useState } from "react";
import { createFileRoute, Link, useNavigate } from "@tanstack/react-router";
import { FileJson, Plus } from "lucide-react";
import { PageLayout } from "@eunomia/ui";
import { PageHeader } from "@eunomia/ui";
import { DataTable } from "@eunomia/ui";
import { Button } from "@eunomia/ui";
import { Badge } from "@eunomia/ui";
import { Input } from "@eunomia/ui";
import { FormatDate } from "@eunomia/ui";
import { SchemaUrl } from "shared/src/components/schemas/SchemaPicker";
import { useGetSchemas } from "shared/src/data/orval/schemas/schemas";
import { SchemaApi, type SchemaGroup } from "shared/src/data/schemaApi";
import type { PaginatedSchemaView } from "shared/src/data/orval/model";

export const Route = createFileRoute("/my-catalog/schemas/")({
  loader: ({ context: { queryClient } }) =>
    preparePage(
      queryClient.prefetchQuery({ ...getGetSchemasQueryOptions({ limit: 100 }), ...pageCache }),
    ),
  component: SchemasPage,
});

function SchemasPage() {
  const navigate = useNavigate();
  const [search, setSearch] = useState("");
  const { data, isPending, refetch } = useGetSchemas(
    {
      limit: 100,
      title: search.trim() || undefined,
    },
    { query: { staleTime: pageCache.staleTime } },
  );
  const groups = useMemo(
    () => (data?.status === 200 ? SchemaApi.group((data.data as PaginatedSchemaView).items) : []),
    [data],
  );

  return (
    <PageLayout>
      <PageHeader
        eyebrow="My catalog"
        title="Data schemas"
        description="Define the data structure shared by a dataset and its distributions."
        actions={
          <Button asChild>
            <Link to="/my-catalog/schemas/new">
              <Plus /> New schema
            </Link>
          </Button>
        }
      />

      <div className="mb-4 flex items-center gap-2">
        <Input
          placeholder="Search by title…"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          onClear={() => setSearch("")}
          containerClassName="w-72 max-w-full"
        />
      </div>

      <QueryPanel pending={isPending} failed={data?.status !== 200} retry={refetch}>
        {groups.length === 0 && !search ? (
          <div className="rounded-lg border border-dashed border-line px-6 py-12 text-center">
            <FileJson className="mx-auto h-10 w-10 text-muted-foreground" />
            <p className="mt-3 text-sm font-medium">No schemas yet</p>
            <p className="mx-auto mt-1 max-w-md text-sm text-muted-foreground">
              Paste a JSON sample to infer a schema, check the fields and publish it.
            </p>
            <Button asChild size="sm" className="mt-4">
              <Link to="/my-catalog/schemas/new">
                <Plus /> Build one from a sample
              </Link>
            </Button>
          </div>
        ) : (
          <DataTable<SchemaGroup>
            data={groups}
            keyExtractor={(g) => g.id}
            hideToolbar
            emptyMessage="No schema matches."
            onRowClick={(g) =>
              navigate({ to: "/my-catalog/schemas/$schemaId", params: { schemaId: g.id } })
            }
            columns={[
              {
                header: "Schema",
                cell: (g) => (
                  <span className="flex flex-col">
                    <span className="font-medium">{g.latest.title}</span>
                    {g.latest.description && (
                      <span className="text-xs text-muted-foreground">{g.latest.description}</span>
                    )}
                  </span>
                ),
              },
              {
                header: "Latest",
                cell: (g) => <Badge variant="outline">v{g.latest.version}</Badge>,
              },
              {
                header: "Visibility",
                cell: (g) => (
                  <span className="text-sm text-foreground-300">{g.latest.visibility}</span>
                ),
              },
              {
                header: "Open URL",
                cell: (g) => (
                  <span
                    className="block max-w-[420px]"
                    onClick={(e: React.MouseEvent) => e.stopPropagation()}
                  >
                    <SchemaUrl url={g.latest.url} compact />
                  </span>
                ),
              },
              {
                header: "Updated",
                cell: (g) => <FormatDate date={g.latest.createdAt} />,
              },
            ]}
          />
        )}
      </QueryPanel>
    </PageLayout>
  );
}
