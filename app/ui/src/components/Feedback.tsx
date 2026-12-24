import type { ReactNode } from "react";
import { errorDetails, errorMessage } from "@/lib/errors";
import { Button } from "./Button";
import { CopyButton } from "./CopyButton";
import { Icon } from "./Icon";
import { StatusLabel } from "./Status";

/** What a screen or section shows when it has nothing yet: one sentence and the next step. */
export function EmptyState({ text, action }: { text: string; action?: ReactNode }) {
  return (
    <div className="empty">
      <p className="text-base">{text}</p>
      {action}
    </div>
  );
}

/** A grey placeholder line while data loads. */
export function Skeleton({ width = "100%", height = 12 }: { width?: string; height?: number }) {
  return <span className="skel" aria-hidden style={{ width, height }} />;
}

/** Placeholder rows, announced to screen readers as `label`. */
export function LoadingState({ label = "Loading", rows = 3 }: { label?: string; rows?: number }) {
  return (
    <div role="status" className="flex flex-col gap-4 py-2">
      <span className="sr-only">{label}</span>
      {Array.from({ length: rows }, (_, i) => (
        <Skeleton key={i} width={i === rows - 1 ? "60%" : "100%"} />
      ))}
    </div>
  );
}

/** A readable error with the technical details behind "Show details", and a retry. */
export function ErrorState({ title, error, onRetry }: { title: string; error: unknown; onRetry?: () => void }) {
  const details = errorDetails(error);
  return (
    <div className="empty" role="alert">
      <StatusLabel status="failed">{title}</StatusLabel>
      <p>{errorMessage(error)}</p>
      {details && (
        <details className="w-full">
          <summary className="lk">Show details</summary>
          <pre className="code">{details}</pre>
        </details>
      )}
      <div className="flex flex-wrap gap-2">
        {onRetry && (
          <Button variant="primary" onClick={onRetry}>
            <Icon name="retry" />
            Try again
          </Button>
        )}
        <CopyButton variant="quiet" text={[title, errorMessage(error), details].filter(Boolean).join("\n")} what="the error" />
      </div>
    </div>
  );
}

/** A band above data that could not be loaded again, so that nobody takes it for the newest. Nothing when all is well. */
export function OldData({ title, query }: { title: string; query: { isError: boolean; error: unknown; refetch: () => unknown } }) {
  if (!query.isError) return null;
  return (
    <div className="band" role="alert">
      <StatusLabel status="failed">{title}</StatusLabel>
      <span className="min-w-0 flex-1">{`${errorMessage(query.error)} What you see can be old.`}</span>
      <Button onClick={() => void query.refetch()}>Try again</Button>
    </div>
  );
}

/** A band under the top bar when Claude Code cannot be reached: reading still works, runs wait. */
export function OfflineBand({ action }: { action?: ReactNode }) {
  return (
    <div className="band mx-6 mt-4 max-[1100px]:mx-4" role="status">
      <StatusLabel status="failed">Claude Code not found</StatusLabel>
      <span className="min-w-0 flex-1">You can still read and edit everything. New runs wait until it is back.</span>
      {action}
    </div>
  );
}
