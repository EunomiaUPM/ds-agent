import { useEffect, useMemo, useState } from "react";
import type { Choice, ResolvedPresentation } from "shared/src/data/presentation";
import { defaultWays, requestEntries } from "shared/src/lib/presentation";

/** The holder's choice over a resolved request: per entry the way picked, whether the review is
 *  unfolded, and the credentials to send. */
export const usePresentationChoice = (resolved: ResolvedPresentation | null) => {
  const entries = useMemo(() => (resolved ? requestEntries(resolved) : null), [resolved]);
  const [picked, setPicked] = useState<number[]>([]);
  const [reviewing, setReviewing] = useState(false);
  // Reset only for a new request: resolving the same one again keeps what the holder picked.
  const requestUri = entries ? resolved?.uri : undefined;
  useEffect(() => {
    if (!entries) return;
    const ways = defaultWays(entries, resolved?.preview?.default);
    setPicked(ways);
    // Unfolded when something is missing: the holder sees what.
    setReviewing(entries.some((entry, i) => entry.kind !== "optional" && ways[i] < 0));
  }, [requestUri]);
  const presentable =
    !entries ||
    entries.every((entry, i) => entry.kind === "optional" || (picked[i] ?? -1) >= 0);
  const choice: Choice | undefined = entries
    ? Object.assign(
        {},
        ...entries.map((entry, i) => (picked[i] >= 0 ? entry.ways[picked[i]]?.picks ?? {} : {})),
      )
    : undefined;
  const pick = (entry: number, way: number) =>
    setPicked((ways) => ways.map((w, i) => (i === entry ? way : w)));
  return { entries, picked, pick, reviewing, setReviewing, presentable, choice };
};

export type PresentationChoiceState = ReturnType<typeof usePresentationChoice>;
