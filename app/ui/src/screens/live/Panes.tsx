import type { ReactNode } from "react";
import { cn } from "@/lib/cn";

export type Layout = "side" | "list";

/** Where the panes of tasks stand. Below the height of a pane the whole screen scrolls. */
export function Panes({ layout, children }: { layout: Layout; children: ReactNode }) {
  return (
    <div
      className={cn(
        // Relative, or the words for a screen reader inside it widen the page.
        "scroll relative grid min-h-90 flex-1 gap-4 has-data-tall:min-h-120",
        layout === "side" ? "auto-cols-[minmax(280px,1fr)] grid-flow-col grid-rows-[minmax(360px,1fr)]" : "auto-rows-[440px]",
      )}
    >
      {children}
    </div>
  );
}
