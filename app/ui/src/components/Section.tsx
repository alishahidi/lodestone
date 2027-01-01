import { useId, type ReactNode } from "react";
import { cn } from "@/lib/cn";

/** A titled part of a screen: the title sits on a hairline, never in a box. */
export function Section({
  title,
  note,
  action,
  className,
  children,
}: {
  title: string;
  /** A short grey note after the title, for example a count. */
  note?: ReactNode;
  /** A control at the right end of the header. */
  action?: ReactNode;
  className?: string;
  children: ReactNode;
}) {
  const id = useId();
  return (
    <section className={cn("sec", className)} aria-labelledby={id}>
      <header>
        <h2 id={id}>{title}</h2>
        {note !== undefined && <span className="text-fg3">{note}</span>}
        {action && <div className="ml-auto shrink-0">{action}</div>}
      </header>
      {children}
    </section>
  );
}

/** One quiet line for a section that has nothing to show yet. */
export function SectionEmpty({ children }: { children: ReactNode }) {
  return <p className="py-3 text-fg2">{children}</p>;
}
