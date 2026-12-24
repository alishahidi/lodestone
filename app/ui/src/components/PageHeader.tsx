import type { ReactNode } from "react";

/** The first line of a screen: its title, a short note, and its actions on the right. */
export function PageHeader({ title, note, isLive = false, children }: {
  title: string;
  note?: string;
  /** A screen reader says the note again when it changes. */
  isLive?: boolean;
  children?: ReactNode;
}) {
  return (
    // In a small window the actions go below the title.
    <div className="flex min-h-8 min-w-0 flex-wrap items-center gap-2">
      <div className="flex min-w-0 flex-1 basis-60 items-center gap-2">
        <h1 dir="auto" className="truncate text-xl font-bold" title={title}>{title}</h1>
        {note && (
          // Where both do not fit, the note is cut and not the title.
          <span dir="auto" role={isLive ? "status" : undefined} className="min-w-0 shrink-[999] truncate text-fg2" title={note}>
            {note}
          </span>
        )}
      </div>
      {children && <div className="ml-auto flex shrink-0 items-center gap-2">{children}</div>}
    </div>
  );
}
