import { cn } from "@/lib/cn";

/**
 * Progress as a row of segments, one per task (grouped when there are many).
 * Empty projects show a dim track.
 */
export function SegmentedBar({
  done,
  total,
  label,
  maxSegments = 24,
  className,
}: {
  done: number;
  total: number;
  label: string;
  maxSegments?: number;
  className?: string;
}) {
  const segments = Math.max(1, Math.min(total, maxSegments));
  const filled = total ? Math.round((done / total) * segments) : 0;
  const pct = total ? Math.round((done / total) * 100) : 0;
  const complete = total > 0 && done >= total;
  return (
    <div
      role="progressbar"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={pct}
      className={cn("flex h-1.5 gap-[3px]", className)}
    >
      {Array.from({ length: segments }, (_, i) => (
        <span
          key={i}
          className={cn(
            "h-full flex-1 rounded-[2px] transition-colors duration-300",
            i < filled ? (complete ? "bg-st-done" : "bg-accent") : "bg-surface-2",
          )}
        />
      ))}
    </div>
  );
}
