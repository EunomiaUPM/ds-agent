import { toast } from "sonner";

/** A save that met a newer version: the keystore's "Version conflict", the runtime config's
 *  "changed meanwhile". */
export const isConflict = (err: unknown): boolean =>
  /version conflict|changed meanwhile/i.test(err instanceof Error ? err.message : String(err ?? ""));

/** Says it changed meanwhile and offers to reload it or to save over it. */
export function conflictToast(onReload: () => void, onSaveAnyway: () => void) {
  toast.error("It changed meanwhile", {
    description: "Someone saved it after you opened it.",
    duration: 20000,
    action: { label: "Save anyway", onClick: onSaveAnyway },
    cancel: { label: "Reload", onClick: onReload },
  });
}
