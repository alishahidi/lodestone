import type { ReactNode } from "react";

/** The first line of a screen: its title, a short note, and its actions on the right. */
export function PageHeader({ title, note, children }: { title: string; note?: string; children?: ReactNode }) {
  return (
    <div className="flex min-h-8 min-w-0 items-center gap-2">
      <h1 className="truncate text-xl font-bold" title={title}>{title}</h1>
      {note && (
        // Where both do not fit, the note is cut and not the title.
        <span className="min-w-0 shrink-[999] truncate text-fg2" title={note}>
          {note}
        </span>
      )}
      {children && <div className="ml-auto flex shrink-0 items-center gap-2">{children}</div>}
    </div>
  );
}
