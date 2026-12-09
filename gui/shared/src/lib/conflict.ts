import { toast } from "sonner";
import { HttpError } from "../data/orval-mutator";

/** Detects an optimistic concurrency conflict (HTTP 409/412 or legacy conflict message). */
export const isConflict = (err: unknown): boolean => {
  if (err instanceof HttpError && (err.status === 409 || err.status === 412)) {
    return true;
  }
  const status = (err as { status?: unknown } | null)?.status;
  if (status === 409 || status === 412) {
    return true;
  }
  return /version conflict|changed meanwhile/i.test(
    err instanceof Error ? err.message : String(err ?? ""),
  );
};

/** Says it changed meanwhile and offers to reload it or to save over it. */
export function conflictToast(onReload: () => void, onSaveAnyway: () => void) {
  toast.error("It changed meanwhile", {
    description: "Someone saved it after you opened it.",
    duration: 20000,
    action: { label: "Save anyway", onClick: onSaveAnyway },
    cancel: { label: "Reload", onClick: onReload },
  });
}
