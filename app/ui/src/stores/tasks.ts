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
  setProgress: (taskId: string, progress: Omit<TaskRun, "startedAt">) => void;
}

/** What only this window knows about running tasks. Their status comes from the backend. */
export const useTaskRuns = create<Tasks>()((set) => ({
  runs: {},
  setProgress: (taskId, progress) =>
    set((s) => {
      // An attempt begins with a step on which Claude Code does nothing yet.
      const begins = progress.step === "preparing" && !progress.activity;
      const before = begins ? undefined : s.runs[taskId];
      return { runs: { ...s.runs, [taskId]: { startedAt: before?.startedAt ?? Date.now(), ...progress } } };
    }),
}));

/** Follows the work on every project. `onChange` hears when a status can be another one. Returns the way to end it. */
export function followWork(onChange: (projectId: string) => void): () => void {
  const listening = [
    events.workChanged.listen(({ payload }) => onChange(payload.project_id)),
    events.taskProgress.listen(({ payload: { project_id, task_id, attempt, step, activity } }) => {
      const { runs, setProgress } = useTaskRuns.getState();
      const before = runs[task_id];
      setProgress(task_id, { attempt, step, activity });
      // Claude Code begins to do something: there is a new run.
      const begins = !before?.activity && activity;
      if (begins || before?.step !== step || before.attempt !== attempt) onChange(project_id);
    }),
  ];
  return () => listening.forEach((one) => void one.then((end) => end()));
}
