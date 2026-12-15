export type ListKind =
  "agreements" | "contract-negotiation" | "transfer-process" | "sent" | "received";

export function validDay(day?: string) {
  if (!day || !/^\d{4}-\d{2}-\d{2}$/.test(day)) return false;
  const stamp = Date.parse(day);
  return Number.isFinite(stamp) && new Date(stamp).toISOString().startsWith(day);
}

// The gateway compares both UTC bounds inclusively, down to database microseconds.
function bound(day: string, end: boolean) {
  const local = new Date(day + "T00:00:00");
  if (end) local.setDate(local.getDate() + 1);
  return new Date(local.getTime() - (end ? 1 : 0)).toISOString().replace(".999Z", ".999999Z");
}

export function recordParams(kind: ListKind, raw: Record<string, string | number>) {
  const { peer, fromDay, toDay, side, ...params } = raw;
  const camel = kind === "agreements" || kind === "contract-negotiation";
  if (peer) {
    const field =
      kind === "sent"
        ? "participant_id"
        : kind === "received"
          ? "participant_nick"
          : kind === "transfer-process"
            ? "peer_participant_id"
            : kind === "contract-negotiation"
              ? "associatedAgentPeer"
              : side === "consumer"
                ? "consumerId"
                : "providerId";
    params[field] = peer;
  }
  if (validDay(String(fromDay)))
    params[camel ? "createdAfter" : "created_after"] = bound(String(fromDay), false);
  if (validDay(String(toDay)))
    params[camel ? "createdBefore" : "created_before"] = bound(String(toDay), true);
  return params;
}

export function transferElapsed(
  messages: { stateTransitionFrom: string; stateTransitionTo: string; occurredAt: string }[],
) {
  const changes = messages.filter((m) => m.stateTransitionFrom !== m.stateTransitionTo);
  const start = changes.find((m) => m.stateTransitionTo === "STARTED");
  const end = changes.find((m) => ["COMPLETED", "TERMINATED"].includes(m.stateTransitionTo));
  if (!start || !end) return;
  const ms = Date.parse(end.occurredAt) - Date.parse(start.occurredAt);
  if (!Number.isFinite(ms) || ms < 0) return;
  if (ms < 1000) return ms + " ms";
  if (ms < 60000) return (ms / 1000).toFixed(1) + " s";
  return Math.floor(ms / 60000) + " min " + Math.floor((ms / 1000) % 60) + " s";
}
