import { useEffect, useState } from "react";
import { useRouterState } from "@tanstack/react-router";
import { useIsFetching, useIsMutating } from "@tanstack/react-query";

// Background polling and live refreshes with cached data must not restart the bar.
export function NavigationProgress() {
  const navigating = useRouterState({ select: (s) => s.status === "pending" || s.isLoading });
  const initial = useIsFetching({ type: "active", predicate: (q) => q.state.data === undefined });
  const saving = useIsMutating();
  const busy = navigating || initial > 0 || saving > 0;
  const [phase, setPhase] = useState<"idle" | "running" | "complete">("idle");
  useEffect(() => {
    // Absorb cache hits and bridge the gap between a route chunk and its first query.
    if (busy && phase === "running") return;
    if (!busy && phase === "idle") return;
    const next = busy ? "running" : phase === "running" ? "complete" : "idle";
    const timer = window.setTimeout(
      () => setPhase(next),
      busy ? (phase === "complete" ? 0 : 85) : phase === "running" ? 95 : 260,
    );
    return () => window.clearTimeout(timer);
  }, [busy, phase]);
  return phase === "idle" ? null : (
    <div
      className="navigation-progress"
      data-phase={phase}
      role="progressbar"
      aria-label="Loading page"
    >
      <span />
    </div>
  );
}
