import { Link } from "@tanstack/react-router";
import { Button, RelativeTime } from "@eunomia/ui";
import { useListEventsFeed } from "../data/orval/events/events";
import { EventTopics } from "../lib/eventTopics";
import { QueryPanel } from "./QueryTable";
import { groupActivity } from "../lib/groupActivity";

/** A bounded, read-only summary. The full feed remains the source of individual payloads. */
export function RecentActivity({ peer, compact = false }: { peer?: string; compact?: boolean }) {
  const { data, isPending, refetch, isFetching, isError } = useListEventsFeed({
    limit: 50,
    peer_id: peer,
    sort: "created_at_desc",
  });
  const events = data?.status === 200 ? data.data.items : [];
  const groups = groupActivity(events);
  return (
    <QueryPanel pending={isPending} failed={data?.status !== 200} retry={refetch}>
      <div className="flex items-center justify-between gap-2 text-muted-foreground">
        <span>
          {isError ? "Refresh failed. Showing previous results. " : null}Grouped by record ·{" "}
          {events.length} recent events
        </span>
        <Button size="sm" variant="link" disabled={isFetching} onClick={() => void refetch()}>
          Refresh
        </Button>
      </div>
      {!groups.length && <p className="py-2 text-muted-foreground">No recent events.</p>}
      <div className="divide-y divide-line">
        {(compact ? groups.slice(0, 5) : groups).map(({ key, route, entries }) => {
          const latest = entries[0];
          const id = route && Object.values(route.params)[0];
          return (
            <div key={key} className="flex items-start gap-3 py-2">
              <details className="min-w-0 flex-1">
                <summary className="cursor-pointer font-medium">
                  {EventTopics.describe(latest.topic)}{" "}
                  <span className="text-muted-foreground">({entries.length})</span>
                </summary>
                <ol className="mt-1 pl-4">
                  {entries.map((e) => (
                    <li key={e.id} className="flex flex-wrap gap-3 py-1">
                      <time className="tabular-nums text-muted-foreground" dateTime={e.timestamp}>
                        {new Date(e.timestamp).toLocaleString()}
                      </time>
                      <span>{EventTopics.describe(e.topic)}</span>
                      <span>{e.outcome ?? e.severity}</span>
                    </li>
                  ))}
                </ol>
              </details>
              {route && id && (
                <Link
                  className="font-mono hover:underline"
                  title={id}
                  to={route.to}
                  params={route.params}
                >
                  {id.split(":").pop()?.slice(0, 8)} ↗
                </Link>
              )}
              <RelativeTime
                date={latest.timestamp}
                className="whitespace-nowrap text-muted-foreground"
              />
            </div>
          );
        })}
      </div>
    </QueryPanel>
  );
}
