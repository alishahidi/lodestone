import { create } from "zustand";
import type { PlannedTask } from "@/bindings";

/** A task that is half changed, and how it was when the user began. */
export interface TaskEdit {
  from: PlannedTask;
  task: PlannedTask;
}

interface TaskEdits {
  /** By the task, or by the milestone for a new one. */
  edits: Record<string, TaskEdit | undefined>;
  write: (key: string, edit: TaskEdit | undefined) => void;
}

/** What was typed, on the task as it is now: a field that the user did not touch is the newest one. Also the fields that
 * changed on both sides. */
export function onto({ from, task }: TaskEdit, now: PlannedTask): { task: PlannedTask; both: (keyof PlannedTask)[] } {
  const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
  const fields = (Object.keys(now) as (keyof PlannedTask)[]).filter((f) => f !== "id");
  const typed = fields.filter((f) => !same(task[f], from[f]));
  const own = Object.fromEntries(typed.map((f) => [f, task[f]])) as Partial<PlannedTask>;
  return { task: { ...now, ...own }, both: typed.filter((f) => !same(from[f], now[f]) && !same(task[f], now[f])) };
}

/** Tasks that are half changed. They outlive the dialog, so that a wrong key loses nothing. */
export const useTaskEdits = create<TaskEdits>()((set) => ({
  edits: {},
  write: (key, edit) => set((s) => ({ edits: { ...s.edits, [key]: edit } })),
}));
