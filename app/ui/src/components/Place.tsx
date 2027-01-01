import type { ReactNode } from "react";
import { cn } from "@/lib/cn";

/** A page of the app: a line with its name, what can be done and nothing else, and below it the content with its own scrolling. */
export function Place({ title, note, isLive = false, actions, className, children }: {
  title: string;
  note?: ReactNode;
  /** A screen reader says the note again when it changes. */
  isLive?: boolean;
  actions?: ReactNode;
  /** For the content. */
  className?: string;
  children: ReactNode;
}) {
  return (
    <div className="place">
      <div className="placehead">
        <h1 dir="auto" className="min-w-0 truncate font-bold" title={title}>{title}</h1>
        {note && (
          // Where both do not fit, the note is cut and not the title.
          <span dir="auto" role={isLive ? "status" : undefined} className={cn("shrink-[999] truncate text-fg2", typeof note === "string" ? "min-w-0" : "min-w-48")} title={typeof note === "string" ? note : undefined}>{note}</span>
        )}
        {actions && <span className="ml-auto flex shrink-0 flex-wrap items-center justify-end gap-2">{actions}</span>}
      </div>
      <div className={cn("scroll flex min-w-0 flex-1 flex-col gap-6 p-4", className)}>{children}</div>
    </div>
  );
}
