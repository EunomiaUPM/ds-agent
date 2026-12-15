import { useEffect, useState } from "react";
import { useNavigate } from "@tanstack/react-router";
import {
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  Dialog,
  DialogContent,
  DialogTitle,
} from "@eunomia/ui";
import { Plus, Search, FileUp, Send, Inbox } from "lucide-react";
import { NAV_GROUPS } from "./navigation";

const sections = [
  ...NAV_GROUPS,
  {
    title: "Shortcuts",
    items: [
      { title: "New connection", url: "/connections/sent/new", icon: Plus },
      { title: "New dataset", url: "/my-catalog/new", icon: Plus },
      { title: "Import DCAT", url: "/my-catalog/import", icon: FileUp },
      { title: "Present credentials (OID4VP)", url: "/wallet/oidc4vp", icon: Send },
      { title: "Receive credential (OID4VCI)", url: "/wallet/oidc4vci", icon: Inbox },
    ],
  },
];

export function QuickNavigation() {
  const [open, setOpen] = useState(false);
  const navigate = useNavigate();
  useEffect(() => {
    function toggle(e: KeyboardEvent) {
      if (
        !e.repeat &&
        !e.defaultPrevented &&
        (e.metaKey || e.ctrlKey) &&
        e.key.toLowerCase() === "k"
      ) {
        if (!open && document.querySelector('[role="dialog"]')) return;
        e.preventDefault();
        setOpen((prev) => !prev);
      }
    }
    window.addEventListener("keydown", toggle);
    return () => window.removeEventListener("keydown", toggle);
  }, [open]);
  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <button
        type="button"
        aria-label="Quick navigation"
        aria-keyshortcuts="Meta+K Control+K"
        title="Quick navigation (⌘K / Ctrl+K)"
        onClick={() => setOpen(true)}
        className="flex items-center gap-2 rounded-md border border-line bg-surface-1 px-2 h-8 text-xs text-muted-foreground hover:text-text"
      >
        <Search size={14} />
        <span className="hidden md:inline">Go to…</span>
        <kbd className="hidden md:inline ml-5 font-mono">
          {/Mac|iPhone|iPad/.test(navigator.platform) ? "⌘K" : "Ctrl K"}
        </kbd>
      </button>
      <DialogContent className="max-w-lg overflow-hidden p-0" aria-describedby={undefined}>
        <DialogTitle className="sr-only">Quick navigation</DialogTitle>
        <Command label="Go to page">
          <CommandInput placeholder="Find a page or action…" />
          <CommandList>
            <CommandEmpty>No matching pages or actions.</CommandEmpty>
            {sections.map((group) => (
              <CommandGroup key={group.title} heading={group.title}>
                {group.items.map(({ title, url, icon: Icon }) => (
                  <CommandItem
                    key={url}
                    value={title}
                    onSelect={() => {
                      setOpen(false);
                      void navigate({ to: url });
                    }}
                  >
                    <Icon className="mr-2 h-4 w-4" />
                    {title}
                  </CommandItem>
                ))}
              </CommandGroup>
            ))}
          </CommandList>
        </Command>
      </DialogContent>
    </Dialog>
  );
}
