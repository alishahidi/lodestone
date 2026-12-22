import type { ProjectStatus, TaskStatus } from "@/bindings";
import { cn } from "@/lib/cn";

/** Colour family of a status. */
export type Tone = "ready" | "progress" | "verifying" | "done" | "failed" | "human" | "muted";

const textClass: Record<Tone, string> = {
  ready: "text-st-ready",
  progress: "text-st-progress",
  verifying: "text-st-verifying",
  done: "text-st-done",
  failed: "text-st-failed",
  human: "text-st-human",
  muted: "text-muted",
};

const ringClass: Record<Tone, string> = {
  ready: "bg-st-ready/8 ring-st-ready/25",
  progress: "bg-st-progress/10 ring-st-progress/30",
  verifying: "bg-st-verifying/10 ring-st-verifying/30",
  done: "bg-st-done/10 ring-st-done/25",
  failed: "bg-st-failed/10 ring-st-failed/30",
  human: "bg-st-human/10 ring-st-human/30",
  muted: "bg-surface-2/60 ring-line-strong",
};

const dotClass: Record<Tone, string> = {
  ready: "bg-st-ready",
  progress: "bg-st-progress shadow-[0_0_8px_var(--ls-st-progress)]",
  verifying: "bg-st-verifying shadow-[0_0_8px_var(--ls-st-verifying)]",
  done: "bg-st-done",
  failed: "bg-st-failed shadow-[0_0_8px_var(--ls-st-failed)]",
  human: "bg-st-human shadow-[0_0_8px_var(--ls-st-human)]",
  muted: "bg-faint",
};

const taskTone: Record<TaskStatus, Tone> = {
  todo: "muted",
  ready: "ready",
  in_progress: "progress",
  verifying: "verifying",
  done: "done",
  failed: "failed",
  blocked: "human",
  needs_human: "human",
  skipped: "muted",
};

const projectTone: Record<ProjectStatus, Tone> = {
  draft: "muted",
  planning: "verifying",
  awaiting_approval: "human",
  running: "progress",
  paused: "ready",
  completed: "done",
  archived: "muted",
};

/** Statuses whose dot pulses: something is happening right now. */
const LIVE = new Set<string>(["running", "planning", "in_progress", "verifying"]);

/** "needs_human" → "Needs human". */
export function statusLabel(s: string): string {
  const t = s.replace(/_/g, " ");
  return t.charAt(0).toUpperCase() + t.slice(1);
}

/** Tone of a task or project status. */
export function statusTone(status: TaskStatus | ProjectStatus, kind: "task" | "project"): Tone {
  return (kind === "task" ? taskTone[status as TaskStatus] : projectTone[status as ProjectStatus]) ?? "muted";
}

/** Small round status light; pulses while work is live. */
export function StatusDot({ tone, live = false, className }: { tone: Tone; live?: boolean; className?: string }) {
  return (
    <span
      aria-hidden
      className={cn("inline-block size-1.5 shrink-0 rounded-full", dotClass[tone], live && "animate-pulse-dot", className)}
    />
  );
}

/** Pill showing a task or project status in its status colour. */
export function StatusBadge({
  status,
  kind,
  className,
}: {
  status: TaskStatus | ProjectStatus;
  kind: "task" | "project";
  className?: string;
}) {
  const tone = statusTone(status, kind);
  return (
    <span
      className={cn(
        "inline-flex h-6 items-center gap-1.5 rounded-full px-2.5 text-xs font-normal tracking-normal whitespace-nowrap ring-1 ring-inset",
        textClass[tone],
        ringClass[tone],
        className,
      )}
    >
      <StatusDot tone={tone} live={LIVE.has(status)} />
      {statusLabel(status)}
    </span>
  );
}
