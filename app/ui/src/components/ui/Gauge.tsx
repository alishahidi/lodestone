import { cn } from "@/lib/cn";

/** Fill colour for a usage percentage, following the 70/90/100 % thresholds. */
export function gaugeTone(value: number, warnPct = 70, pausePct = 90): string {
  if (value >= 100) return "bg-st-failed";
  if (value >= pausePct) return "bg-st-human";
  if (value >= warnPct) return "bg-st-human/70";
  return "bg-accent";
}

/** Horizontal usage bar. Colour follows the 70/90/100 % thresholds. */
export function Gauge({
  value,
  label,
  detail,
  warnPct = 70,
  pausePct = 90,
  className,
}: {
  /** Percentage used (may exceed 100). */
  value: number;
  label: string;
  detail?: string;
  warnPct?: number;
  pausePct?: number;
  className?: string;
}) {
  const clamped = Math.max(0, Math.min(100, value));
  return (
    <div className={cn("min-w-0", className)}>
      <div className="mb-1.5 flex items-baseline justify-between gap-2">
        <span className="micro truncate">{label}</span>
        {detail && <span className="shrink-0 text-xs tabular-nums">{detail}</span>}
      </div>
      <div
        role="progressbar"
        aria-label={label}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(clamped)}
        className="h-1.5 overflow-hidden rounded-full bg-surface-2"
      >
        <div
          className={cn("h-full rounded-full transition-[width] duration-300", gaugeTone(value, warnPct, pausePct))}
          style={{ width: `${clamped}%` }}
        />
      </div>
    </div>
  );
}
