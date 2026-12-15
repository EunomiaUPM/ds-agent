import { useState } from "react";
import {
  Button,
  Dialog,
  DialogContent,
  DialogTitle,
  DialogTrigger,
  type useTableQueryParams,
} from "@eunomia/ui";
import { SlidersHorizontal } from "lucide-react";
import { useParticipantDirectory } from "../data/useParticipantDirectory";
import { type ListKind, validDay } from "../lib/recordFilters";

type Props = Pick<ReturnType<typeof useTableQueryParams>, "params" | "onQueryChange"> & {
  kind: ListKind;
};
const field = "block w-full min-w-0 mt-1 rounded-md border border-line bg-surface-1 px-2 h-9";
export function RecordFilters({ params: { filters }, onQueryChange, kind }: Props) {
  const [open, setOpen] = useState(false);
  const { byId, isSelf } = useParticipantDirectory();
  const peers = [...byId.values()].filter((p) => !isSelf(p.participant_id));
  const current = filters.peer || "";
  const name = byId.get(current)?.participant_nick || current;
  const dates = [filters.fromDay, filters.toDay].some(Boolean);
  const reset = () => {
    onQueryChange({
      page: 1,
      cursor: undefined,
      filters: { peer: "", side: "", fromDay: "", toDay: "" },
    });
    setOpen(false);
  };
  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>
        <Button
          variant="outline"
          size="sm"
          title={
            [name, filters.fromDay, filters.toDay].filter(Boolean).join(" · ") ||
            "Filter by participant or date"
          }
        >
          <SlidersHorizontal size={14} />
          <span className="truncate max-w-44">
            {[name, dates ? "Date range" : ""].filter(Boolean).join(" · ") || "More filters"}
          </span>
        </Button>
      </DialogTrigger>
      <DialogContent className="max-w-md">
        <DialogTitle>Filter records</DialogTitle>
        <form
          className="space-y-4 text-sm"
          onSubmit={(event) => {
            event.preventDefault();
            const data = new FormData(event.currentTarget);
            const read = (key: string) => String(data.get(key) ?? "").trim();
            const peer = read("peer"),
              fromDay = read("fromDay"),
              toDay = read("toDay");
            if (
              (fromDay && !validDay(fromDay)) ||
              (toDay && !validDay(toDay)) ||
              (fromDay && toDay && fromDay > toDay)
            )
              return;
            onQueryChange({
              page: 1,
              cursor: undefined,
              filters: {
                ...(kind === "agreements" && peer ? { role: "all" } : {}),
                peer,
                fromDay,
                toDay,
                side: peer ? read("side") : "",
              },
            });
            setOpen(false);
          }}
        >
          {kind === "agreements" && (
            <label className="block">
              Participant’s role
              <select name="side" className={field} defaultValue={filters.side || "provider"}>
                <option value="provider">Provider</option>
                <option value="consumer">Consumer</option>
              </select>
            </label>
          )}
          {kind === "received" ? (
            <label className="block">
              Participant name
              <input name="peer" className={field} defaultValue={current} />
            </label>
          ) : (
            <label className="block">
              Participant
              <select name="peer" className={field} defaultValue={current}>
                <option value="">All participants</option>
                {current && !peers.some((p) => p.participant_id === current) && (
                  <option value={current}>{name}</option>
                )}
                {peers.map((p) => (
                  <option key={p.participant_id} value={p.participant_id}>
                    {p.participant_nick || "Participant"} · {p.participant_id.slice(-10)}
                  </option>
                ))}
              </select>
            </label>
          )}
          <fieldset>
            <legend className="mb-1">Created · local time</legend>
            <div className="grid grid-cols-2 gap-3">
              <label>
                From
                <input
                  type="date"
                  name="fromDay"
                  className={field}
                  defaultValue={filters.fromDay}
                  onChange={(event) => {
                    const to = event.currentTarget.form?.elements.namedItem(
                      "toDay",
                    ) as HTMLInputElement;
                    to.min = event.currentTarget.value;
                  }}
                />
              </label>
              <label>
                Through
                <input
                  type="date"
                  name="toDay"
                  min={filters.fromDay}
                  className={field}
                  defaultValue={filters.toDay}
                />
              </label>
            </div>
          </fieldset>
          <div className="flex items-center justify-between">
            <Button type="button" variant="ghost" onClick={reset}>
              Clear filters
            </Button>
            <Button type="submit">Apply filters</Button>
          </div>
        </form>
      </DialogContent>
    </Dialog>
  );
}
