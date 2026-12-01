import { Check, Copy } from "lucide-react";
import { useState } from "react";
import { Button } from "@eunomia/ui";

/** `uri` on one line, with a button to copy it whole. */
export const CopyUri = ({ uri }: { uri: string }) => {
  const [copied, setCopied] = useState(false);
  const copy = () => {
    navigator.clipboard.writeText(uri);
    setCopied(true);
    setTimeout(() => setCopied(false), 2000);
  };
  return (
    <div className="flex items-center gap-2 rounded-md border border-ink/10 bg-background-800/40 p-2">
      <span title={uri} className="flex-1 truncate font-mono text-xs">
        {uri}
      </span>
      <Button variant="ghost" size="icon" className="h-7 w-7" onClick={copy} title="Copy">
        {copied ? <Check className="h-3 w-3 text-success-600" /> : <Copy className="h-3 w-3" />}
      </Button>
    </div>
  );
};
