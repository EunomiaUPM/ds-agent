import { useEffect, useState } from "react";
import { toast } from "sonner";
import { Button, Badge, Textarea } from "@eunomia/ui";
import { SlidersHorizontal, Save, RotateCcw } from "lucide-react";
import { customInstance } from "shared/src/data/orval-mutator";
import { conflictToast, isConflict } from "shared/src/lib/conflict";

/** What `GET /keystore/live` answers: the values in use and, once saved, their version. */
type LiveView = { value: Record<string, unknown>; version: number | null };

const URL = "/v1/keystore/live";

/** The settings that change without a restart (`{api}/keystore/live`), edited as JSON. */
export const RuntimeSettings = () => {
  const [view, setView] = useState<LiveView | null>(null);
  const [text, setText] = useState("");
  const [isSaving, setIsSaving] = useState(false);
  const [unavailable, setUnavailable] = useState(false);

  const load = async () => {
    const res = await customInstance<{ status: number; data: LiveView }>(URL);
    if (res.status !== 200) {
      setUnavailable(true);
      return;
    }
    setView(res.data);
    setText(JSON.stringify(res.data.value, null, 2));
  };

  useEffect(() => {
    load().catch(() => setUnavailable(true));
  }, []);

  /** Saves over `expectedVersion` (the one loaded, unless saving over a newer one). */
  const save = async (expectedVersion: number | null = view?.version ?? null) => {
    let value: unknown;
    try {
      value = JSON.parse(text);
    } catch {
      toast.error("Not valid JSON");
      return;
    }
    setIsSaving(true);
    try {
      const res = await customInstance<{ status: number; data: LiveView }>(URL, {
        method: "PUT",
        data: { value, expectedVersion },
      });
      setView(res.data);
      setText(JSON.stringify(res.data.value, null, 2));
      toast.success(`Runtime settings saved (version ${res.data.version})`);
    } catch (err) {
      if (isConflict(err)) {
        conflictToast(
          () => load(),
          async () => {
            const res = await customInstance<{ status: number; data: LiveView }>(URL);
            if (res.status === 200) save(res.data.version);
          },
        );
      } else {
        toast.error(err instanceof Error ? err.message : "The settings were not saved");
      }
    } finally {
      setIsSaving(false);
    }
  };

  if (unavailable) return null;

  const changed = view !== null && text !== JSON.stringify(view.value, null, 2);

  return (
    <div className="p-4 rounded-2xl border border-ink/10 bg-card/60 shadow-xs space-y-3">
      <div className="flex items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <SlidersHorizontal className="h-4 w-4 text-primary" />
          <p className="text-sm font-semibold">Runtime settings</p>
          <Badge variant="outline">{view?.version ? `version ${view.version}` : "from the config file"}</Badge>
        </div>
        <div className="flex gap-2">
          <Button
            variant="outline"
            size="sm"
            disabled={!changed || isSaving}
            onClick={() => view && setText(JSON.stringify(view.value, null, 2))}
          >
            <RotateCcw className="mr-1 h-3.5 w-3.5" />
            Undo
          </Button>
          <Button size="sm" disabled={!changed || isSaving} onClick={() => save()}>
            <Save className="mr-1 h-3.5 w-3.5" />
            Save
          </Button>
        </div>
      </div>
      <p className="text-xs text-muted-foreground">
        They apply at once, without a restart. The rest of the configuration below needs one.
      </p>
      <Textarea
        className="font-mono text-xs min-h-48"
        value={text}
        onChange={(e) => setText(e.target.value)}
        spellCheck={false}
      />
    </div>
  );
};
