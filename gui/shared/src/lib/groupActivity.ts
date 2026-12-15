import type { EventEnvelope } from "../data/orval/model/eventEnvelope";
import { EventTopics } from "./eventTopics";

type Group = { key: string; route: ReturnType<typeof EventTopics.route>; entries: EventEnvelope[] };

export function groupActivity(events: EventEnvelope[]) {
  const groups = new Map<string, Group>();
  for (const event of events) {
    const route = EventTopics.route(event);
    const key = route ? JSON.stringify(route) : event.correlation?.correlation_id || event.id;
    const group = groups.get(key) ?? { key, route, entries: [] as EventEnvelope[] };
    group.entries.push(event);
    groups.set(key, group);
  }
  return [...groups.values()];
}
