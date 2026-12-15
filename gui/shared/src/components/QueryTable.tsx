import { Button, DataTable, Skeleton, type DataTableProps } from "@eunomia/ui";
import type { ReactNode } from "react";

type State = { pending: boolean; failed: boolean; retry: () => void };

export function QueryPanel({ pending, failed, retry, children }: State & { children: ReactNode }) {
  if (pending)
    return (
      <div role="status" aria-busy="true" className="space-y-2">
        <span className="sr-only">Loading records</span>
        {[0, 1, 2, 3].map((i) => (
          <Skeleton key={i} className="h-10 w-full rounded-md" />
        ))}
      </div>
    );
  if (failed)
    return (
      <div role="alert" className="flex items-center gap-3 py-3 text-sm">
        Could not load records.{" "}
        <Button size="sm" variant="outline" onClick={() => retry()}>
          Retry
        </Button>
      </div>
    );
  return <>{children}</>;
}

export function QueryTable<T extends object>({
  pending,
  failed,
  retry,
  ...props
}: State & DataTableProps<T>) {
  const hasData = props.data != null;
  return (
    <QueryPanel pending={pending && !hasData} failed={failed && !hasData} retry={retry}>
      <div className="record-list" aria-busy={props.loading}>
        {failed && hasData && (
          <div role="alert" className="flex items-center gap-2 text-sm">
            Showing previous results.{" "}
            <Button variant="outline" size="sm" onClick={() => retry()}>
              Retry
            </Button>
          </div>
        )}
        {props.loading && (
          <span role="status" className="sr-only">
            Updating records
          </span>
        )}
        <DataTable<T> {...props} />
      </div>
    </QueryPanel>
  );
}
