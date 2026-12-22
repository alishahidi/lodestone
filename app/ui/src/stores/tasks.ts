import { create } from "zustand";
import { events, type Activity, type TaskProgressEvent } from "@/bindings";

/** How the work on a task goes. */
export interface TaskRun extends Pick<TaskProgressEvent, "attempt" | "step"> {
  startedAt: number;
  /** What Claude Code is doing. Nothing while the project's own commands run. */
  activity?: Activity | null;
}

interface Tasks {
  /** How the work on each task goes, or went last, by task. */
  runs: Record<string, TaskRun | undefined>;
  start: (taskId: string) => void;
  setProgress: (taskId: string, progress: Omit<TaskRun, "startedAt">) => void;
}

/** What only this window knows about running tasks. Their status comes from the backend. */
export const useTaskRuns = create<Tasks>()((set) => ({
  runs: {},
  start: (taskId) =>
    set((s) => ({ runs: { ...s.runs, [taskId]: { startedAt: Date.now(), attempt: 1, step: "preparing" } } })),
  setProgress: (taskId, progress) =>
    set((s) => ({
      runs: { ...s.runs, [taskId]: { startedAt: s.runs[taskId]?.startedAt ?? Date.now(), ...progress } },
    })),
}));

let listening: Promise<unknown> | null = null;

/** Follows the tasks of every project. `onStep` hears when another part of the work begins. */
export function listenForTasks(onStep: (projectId: string) => void): Promise<unknown> {
  listening ??= events.taskProgress
    .listen(({ payload: { project_id, task_id, attempt, step, activity } }) => {
      const { runs, setProgress } = useTaskRuns.getState();
      const before = runs[task_id];
      setProgress(task_id, { attempt, step, activity });
      if (before?.step !== step || before.attempt !== attempt) onStep(project_id);
    })
    .catch((error: unknown) => {
      listening = null; // so the next task tries again
      throw error;
    });
  return listening;
}
