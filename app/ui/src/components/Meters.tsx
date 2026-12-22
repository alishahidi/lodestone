import type { CSSProperties } from "react";
import { cn } from "@/lib/cn";

type WithBar = CSSProperties & { "--b"?: string; "--warn"?: string; "--pause"?: string };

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

/** Where the marks of a gauge are, in percent. */
export interface GaugeMarks {
  warn_pct?: number;
  pause_pct?: number;
}

/** Colour token for a budget percentage: one from the warning on, another from where runs pause. */
export function gaugeTone(value: number, { warn_pct = 70, pause_pct = 90 }: GaugeMarks = {}): "acc" | "blocked" | "failed" {
  if (value >= pause_pct) return "failed";
  return value >= warn_pct ? "blocked" : "acc";
}

interface GaugeProps {
  value: number;
  label: string;
  marks?: GaugeMarks;
  className?: string;
}

/** A budget ruler, 0–100 (may go over). Its marks are where the user is warned and where runs pause. */
export function Gauge({ value, label, marks = {}, className }: GaugeProps) {
  const { warn_pct = 70, pause_pct = 90 } = marks;
  const style: WithBar = {
    "--b": `var(--${gaugeTone(value, marks)})`,
    "--warn": `${warn_pct}%`,
    "--pause": `${pause_pct}%`,
  };
  return (
    <span
      role="meter"
      aria-label={label}
      aria-valuenow={Math.round(value)}
      aria-valuemin={0}
      // A meter cannot be above its own maximum, and a limit can be passed.
      aria-valuemax={Math.max(100, Math.round(value))}
      aria-valuetext={`${Math.round(value)}% used`}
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
