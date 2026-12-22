import type { CSSProperties } from "react";
import { cn } from "@/lib/cn";

type WithBar = CSSProperties & { "--b"?: string };

/** A thin bar for progress, 0–100. */
export function ProgressBar({ value, label, className }: { value: number; label: string; className?: string }) {
  const v = clamp(value);
  return (
    <span
      role="progressbar"
      aria-label={label}
      aria-valuenow={Math.round(v)}
      aria-valuemin={0}
      aria-valuemax={100}
      className={cn("bar", className)}
    >
      <i style={{ width: `${v}%` }} />
    </span>
  );
}

/** Colour token for a budget percentage: warn at 70 %, pause at 90 %, stop at 100 %. */
export function gaugeTone(value: number): "acc" | "human" | "blocked" | "failed" {
  if (value >= 100) return "failed";
  if (value >= 90) return "blocked";
  if (value >= 70) return "human";
  return "acc";
}

/** A budget ruler, 0–100 (may go over). The marks at 70 % and 90 % are the warn and pause lines. */
export function Gauge({ value, label, className }: { value: number; label: string; className?: string }) {
  const style: WithBar = { "--b": `var(--${gaugeTone(value)})` };
  return (
    <span
      role="meter"
      aria-label={label}
      aria-valuenow={Math.round(value)}
      aria-valuemin={0}
      aria-valuemax={100}
      className={cn("gauge", className)}
      style={style}
    >
      <i style={{ width: `${clamp(value)}%` }} />
    </span>
  );
}

/** One tick of a run's tape. */
export type TapeTick = "read" | "edit" | "command" | "error" | "checkpoint" | "now";

const tickClass: Record<TapeTick, string | undefined> = {
  read: undefined,
  edit: "e",
  command: "b",
  error: "x",
  checkpoint: "k",
  now: "now",
};

/** A run drawn as a tape: one tick per tool call, tall notches for checkpoints. */
export function Tape({ ticks, label, className }: { ticks: TapeTick[]; label: string; className?: string }) {
  return (
    <span className={cn("tape", className)} role="img" aria-label={label}>
      {ticks.map((t, i) => (
        <i key={i} className={tickClass[t]} />
      ))}
    </span>
  );
}

function clamp(v: number): number {
  return Math.max(0, Math.min(100, v));
}
