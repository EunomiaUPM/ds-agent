import { cn } from "@eunomia/ui";
import { CONTROL_POINTS } from "shared/src/data/policyTemplateApi";
import type { ControlPoint } from "shared/src/data/orval/model";

/** A piece placed in a policy, with where it is meant to apply. */
export interface TrackPiece {
  title: string;
  controlPoints?: ControlPoint[] | null;
}

/** The lifecycle as a line of stops, each lit when a piece applies there; informative only. */
export function ControlPointTrack({
  pieces,
  className,
}: {
  pieces: TrackPiece[];
  className?: string;
}) {
  const stops = CONTROL_POINTS.map((p) => ({
    ...p,
    titles: [
      ...new Set(pieces.filter((x) => x.controlPoints?.includes(p.value)).map((x) => x.title)),
    ],
  }));
  return (
    <div className={cn("relative px-1", className)}>
      <div className="absolute left-1 right-1 top-[7px] h-px bg-line-strong" aria-hidden />
      <ol className="relative grid grid-cols-3 gap-x-4 gap-y-4 md:grid-cols-6">
        {stops.map((s) => {
          const on = s.titles.length > 0;
          return (
            <li key={s.value} className="flex min-w-0 flex-col gap-1" title={s.hint}>
              <span
                className={cn(
                  "h-[15px] w-[15px] rounded-full border-2",
                  on ? "border-brand-sky bg-brand-sky" : "border-line-strong bg-surface-1",
                )}
                aria-hidden
              />
              <span
                className={cn(
                  "mt-1 text-xs font-semibold",
                  on ? "text-text" : "text-muted-foreground",
                )}
              >
                {s.label}
              </span>
              <span className="text-2xs text-muted-foreground">
                {on ? s.titles.join(", ") : "Not used"}
              </span>
            </li>
          );
        })}
      </ol>
    </div>
  );
}
