import { groupRecords } from "@eunomia/ui";
import type { EventEnvelope } from "../data/orval/model/eventEnvelope";
import { EventTopics } from "./eventTopics";
export function groupActivity(events: EventEnvelope[]) {
  return groupRecords(events, (event) => EventTopics.route(event));
}
