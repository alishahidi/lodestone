import { create } from "zustand";
import { events } from "@/bindings";

interface Planning {
  /** Requests being written, by project. They outlive the tab they are typed in. */
  texts: Record<string, string>;
  /** Which try a project's sizing is at: 2 when Claude Code is asked again. */
  attempts: Record<string, number>;
  setText: (projectId: string, text: string) => void;
  /** Forgets a written request, once it is sized and kept. */
  clearText: (projectId: string) => void;
  setAttempt: (projectId: string, attempt: number) => void;
}

/** What the user writes and sees while a request is sized. The sized request itself comes from the backend. */
export const usePlanning = create<Planning>((set) => ({
  texts: {},
  attempts: {},
  setText: (projectId, text) => set((s) => ({ texts: { ...s.texts, [projectId]: text } })),
  clearText: (projectId) =>
    set((s) => ({ texts: Object.fromEntries(Object.entries(s.texts).filter(([id]) => id !== projectId)) })),
  setAttempt: (projectId, attempt) => set((s) => ({ attempts: { ...s.attempts, [projectId]: attempt } })),
}));

let listening: Promise<unknown> | null = null;

/** Follows the tries of every project from the first sizing on: the user can be on another screen when one starts. */
export function listenForTries(): Promise<unknown> {
  listening ??= events.planTry
    .listen(({ payload }) => usePlanning.getState().setAttempt(payload.project_id, payload.attempt))
    .catch((error: unknown) => {
      listening = null; // so the next sizing tries again
      throw error;
    });
  return listening;
}
