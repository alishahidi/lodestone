import type { ReactNode } from "react";
import { cn } from "@/lib/cn";

/** Screen title block: eyebrow label, title, optional description and actions. */
export function PageHeader({
  eyebrow,
  title,
  description,
  actions,
  children,
  className,
}: {
  eyebrow?: ReactNode;
  title: ReactNode;
  description?: ReactNode;
  actions?: ReactNode;
  children?: ReactNode;
  className?: string;
}) {
  return (
    <header className={cn("flex items-end justify-between gap-6", className)}>
      <div className="min-w-0">
        {eyebrow && <div className="micro mb-2">{eyebrow}</div>}
        <h1 className="truncate text-2xl font-bold tracking-tight">{title}</h1>
        {description && <p className="mt-1.5 text-sm text-muted">{description}</p>}
        {children}
      </div>
      {actions && <div className="flex shrink-0 items-center gap-2">{actions}</div>}
    </header>
  );
}
