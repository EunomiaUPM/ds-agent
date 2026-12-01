import { CircleHelp } from "lucide-react";
import type { ReactNode } from "react";
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from "@eunomia/ui";

/** A `?` that explains `children` on hover. */
export const Hint = ({ children }: { children: ReactNode }) => (
  <TooltipProvider delayDuration={150}>
    <Tooltip>
      <TooltipTrigger asChild>
        <CircleHelp className="h-3.5 w-3.5 shrink-0 cursor-help text-muted-foreground" />
      </TooltipTrigger>
      {/* Above the popovers (z-[100]) the form may be shown in. */}
      <TooltipContent className="z-[110] max-w-xs text-xs">{children}</TooltipContent>
    </Tooltip>
  </TooltipProvider>
);
