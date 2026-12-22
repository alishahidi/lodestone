import type { ReactNode } from "react";

/** The first line of a screen: its title, a short note, and its actions on the right. */
export function PageHeader({ title, note, children }: { title: string; note?: string; children?: ReactNode }) {
  return (
    <div className="flex min-w-0 items-center gap-2">
      <h1 className="truncate text-xl font-bold">{title}</h1>
      {note && <span className="shrink-0 text-fg2">{note}</span>}
      {children && <div className="ml-auto flex shrink-0 items-center gap-2">{children}</div>}
    </div>
  );
}
