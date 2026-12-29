import { useEffect, useState } from "react";
import { useMatch } from "react-router";
import { Icon } from "@/components/Icon";
import { hasDialog } from "./hasDialog";
import { Palette } from "./Palette";

const isMac = /Mac/.test(navigator.userAgent);

/** Finds and runs everything. Ctrl+K opens it from any screen. */
export function SearchButton({ workspaceId }: { workspaceId: string | null }) {
  const [open, setOpen] = useState(false);
  const projectId = useMatch("/p/:id/*")?.params.id ?? null;
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey || e.key.toLowerCase() !== "k") return;
      e.preventDefault();
      setOpen((is) => (is ? false : !hasDialog()));
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  return (
    <>
      <button type="button" className="nav" aria-label="Find anything" aria-keyshortcuts="Control+K" title="Find anything, or run it" onClick={() => setOpen(true)}>
        <Icon name="search" />
        Find anything
        <span className="n">{isMac ? "⌘K" : "Ctrl K"}</span>
      </button>
      <Palette open={open} onOpenChange={setOpen} workspaceId={workspaceId} projectId={projectId} />
    </>
  );
}

