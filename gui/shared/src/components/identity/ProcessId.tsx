import { useState } from "react";
import { Check, Copy } from "lucide-react";
import { shortReference } from "../../lib/shortReference";

export function ProcessId({
  id,
  items,
  open,
}: {
  id: string;
  items?: { id: string }[];
  open: () => void;
}) {
  const [result, setResult] = useState<"idle" | "copied" | "failed">("idle");
  return (
    <span className="inline-flex max-w-full items-center gap-1" title={id}>
      <button
        type="button"
        className="min-w-0 truncate font-mono hover:underline"
        onClick={(e) => {
          e.stopPropagation();
          open();
        }}
      >
        {shortReference(id, items)}
      </button>
      <button
        type="button"
        className="process-copy inline-flex shrink-0 items-center justify-center rounded text-muted-foreground hover:text-text"
        aria-label={
          result === "failed"
            ? "Copy failed, retry"
            : result === "copied"
              ? "Copied"
              : "Copy identifier"
        }
        onBlur={() => setResult("idle")}
        onClick={async (e) => {
          e.stopPropagation();
          try {
            await navigator.clipboard.writeText(id);
            setResult("copied");
          } catch {
            setResult("failed");
          }
        }}
      >
        {result === "failed" ? "!" : result === "copied" ? <Check size={13} /> : <Copy size={13} />}
      </button>
    </span>
  );
}
