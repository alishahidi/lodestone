import { useState, type ReactNode } from "react";
import type { ProjectStatus, TaskStatus } from "@/bindings";
import { cn } from "@/lib/cn";

/** Any status the app shows: a task's or a project's. */
export type Status = TaskStatus | ProjectStatus;

// Each status has its own glyph (the `.st-*` classes in components.css) and its own word.
const glyph: Record<Status, string> = {
  todo: "todo",
  ready: "ready",
  in_progress: "run",
  verifying: "verify",
  done: "done",
  failed: "failed",
  blocked: "blocked",
  needs_human: "human",
  with_you: "human",
  skipped: "skipped",
  draft: "draft",
  planning: "planning",
  awaiting_approval: "approval",
  running: "running",
  paused: "paused",
  completed: "completed",
  archived: "archived",
};

/** The word shown for each status. */
export const statusWord: Record<Status, string> = {
  todo: "todo",
  ready: "ready",
  in_progress: "in progress",
  verifying: "verifying",
  done: "done",
  failed: "failed",
  blocked: "blocked",
  needs_human: "needs human",
  with_you: "with you",
  skipped: "skipped",
  draft: "draft",
  planning: "planning",
  awaiting_approval: "awaiting approval",
  running: "running",
  paused: "paused",
  completed: "completed",
  archived: "archived",
};

/** True when `value` is a status the app knows, for data that arrives untyped. */
export function isStatus(value: unknown): value is Status {
  return typeof value === "string" && Object.hasOwn(statusWord, value);
}

interface Props {
  status: Status;
  /** Replaces the status word, for example "3 running". */
  children?: ReactNode;
  className?: string;
}

/** A status that changes while it is looked at fades in, so that the change is seen. */
function useChanged(status: Status) {
  const [first] = useState(status);
  return { key: status, className: status === first ? undefined : "appear" };
}

/** Glyph and word. Colour only reinforces them. */
export function StatusLabel({ status, children, className }: Props) {
  const changed = useChanged(status);
  return <span key={changed.key} className={cn("st", `st-${glyph[status]}`, changed.className, className)}>{children ?? statusWord[status]}</span>;
}

/** Glyph only. The word stays in the text for screen readers. */
export function StatusDot({ status, children, className }: Props) {
  const changed = useChanged(status);
  return <span key={changed.key} className={cn("st o", `st-${glyph[status]}`, changed.className, className)}>{children ?? statusWord[status]}</span>;
}
