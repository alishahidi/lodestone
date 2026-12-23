import type { ReactNode } from "react";
import { cn } from "@/lib/cn";

export type Layout = "side" | "list";

/** Where the panes of tasks stand. Below the height of a pane the whole screen scrolls. */
export function Panes({ layout, children }: { layout: Layout; children: ReactNode }) {
  return (
    <div
      className={cn(
        "scroll grid min-h-80 flex-1 gap-4",
        layout === "side" ? "auto-cols-[minmax(280px,1fr)] grid-flow-col grid-rows-[minmax(320px,1fr)]" : "auto-rows-[440px]",
      )}
    >
      {children}
    </div>
  );
}
