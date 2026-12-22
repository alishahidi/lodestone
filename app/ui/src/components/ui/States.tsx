import { AlertTriangle } from "lucide-react";
import type { ReactNode } from "react";
import { errorDetails, errorMessage } from "@/lib/errors";
import { cn } from "@/lib/cn";
import { Button } from "./Button";

/** Shimmering placeholder block. */
export function Skeleton({ className }: { className?: string }) {
  return <div aria-hidden className={cn("skeleton h-4", className)} />;
}

/** Loading placeholder: skeleton rows with a label for screen readers. */
export function LoadingState({ label = "Loading…", rows = 3 }: { label?: string; rows?: number }) {
  return (
    <div role="status" className="space-y-3 py-2">
      <span className="sr-only">{label}</span>
      {Array.from({ length: rows }, (_, i) => (
        <Skeleton key={i} className={cn("h-14", i === rows - 1 && "w-2/3")} />
      ))}
    </div>
  );
}

/** What to show when a list is empty, with an optional call to action. */
export function EmptyState({
  title,
  description,
  action,
  icon,
  className,
}: {
  title: string;
  description?: string;
  action?: ReactNode;
  icon?: ReactNode;
  className?: string;
}) {
  return (
    <div
      className={cn(
        "relative flex flex-col items-center justify-center overflow-hidden rounded-xl border border-dashed border-line-strong px-8 py-14 text-center",
        className,
      )}
    >
      <div
        aria-hidden
        className="pointer-events-none absolute inset-x-0 top-0 h-40 bg-[radial-gradient(18rem_8rem_at_50%_0%,var(--ls-glow),transparent_70%)]"
      />
      {icon && (
        <div className="relative mb-5 grid size-14 place-items-center rounded-full bg-surface text-accent shadow-[0_0_0_1px_var(--ls-line-strong),0_0_0_6px_var(--ls-line),0_0_32px_var(--ls-glow)]">
          {icon}
        </div>
      )}
      <h3 className="relative text-base font-bold">{title}</h3>
      {description && <p className="relative mt-1.5 max-w-sm text-sm text-muted">{description}</p>}
      {action && <div className="relative mt-5">{action}</div>}
    </div>
  );
}

/** A readable error with optional details and retry. */
export function ErrorState({ error, onRetry }: { error: unknown; onRetry?: () => void }) {
  const details = errorDetails(error);
  return (
    <div role="alert" className="rounded-lg bg-st-failed/8 p-4 ring-1 ring-st-failed/30 ring-inset">
      <div className="flex items-start gap-3">
        <AlertTriangle size={16} className="mt-0.5 shrink-0 text-st-failed" aria-hidden />
        <div className="min-w-0 flex-1">
          <p className="text-sm">{errorMessage(error)}</p>
          {details && (
            <details className="mt-2 text-xs text-muted">
              <summary className="cursor-pointer hover:text-fg">Show details</summary>
              <pre className="mt-2 rounded bg-bg p-2 font-mono break-words whitespace-pre-wrap">{details}</pre>
            </details>
          )}
        </div>
        {onRetry && (
          <Button size="sm" onClick={onRetry}>
            Try again
          </Button>
        )}
      </div>
    </div>
  );
}
