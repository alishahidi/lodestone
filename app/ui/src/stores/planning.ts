import { create } from "zustand";
import { events } from "@/bindings";

/** The parts of the Plan tab the user moves between. */
export type PlanView = "request" | "questions" | "documents" | "approved";

/** A document being edited, and the version the user started from. */
export interface DocumentEdit {
  text: string;
  version: number;
}

interface Planning {
  /** Requests being written, by project. They outlive the tab they are typed in. */
  texts: Record<string, string>;
  /** Which try a project's planning run is at: 2 when Claude Code is asked again. */
  attempts: Record<string, number>;
  /** The part of the Plan tab each project shows. Missing: the furthest one that has something. */
  views: Record<string, PlanView>;
  /** Documents being edited, by project and kind. Like requests, they outlive their tab. */
  edits: Record<string, DocumentEdit | undefined>;
  setText: (projectId: string, text: string) => void;
  /** Forgets a written request, once it is sized and kept. */
  clearText: (projectId: string) => void;
  setAttempt: (projectId: string, attempt: number) => void;
  showView: (projectId: string, view: PlanView) => void;
  /** Keeps an edit, or forgets it. */
  setEdit: (key: string, edit: DocumentEdit | undefined) => void;
}

/** What the user writes and sees while a request is planned. The plan itself comes from the backend. */
export const usePlanning = create<Planning>((set) => ({
  texts: {},
  attempts: {},
  views: {},
  edits: {},
  setText: (projectId, text) => set((s) => ({ texts: { ...s.texts, [projectId]: text } })),
  clearText: (projectId) =>
    set((s) => ({ texts: Object.fromEntries(Object.entries(s.texts).filter(([id]) => id !== projectId)) })),
  setAttempt: (projectId, attempt) => set((s) => ({ attempts: { ...s.attempts, [projectId]: attempt } })),
  showView: (projectId, view) => set((s) => ({ views: { ...s.views, [projectId]: view } })),
  setEdit: (key, edit) => set((s) => ({ edits: { ...s.edits, [key]: edit } })),
}));

let listening: Promise<unknown> | null = null;

/** Follows the tries of every project from the first planning run on: the user can be on another screen when one starts. */
export function listenForTries(): Promise<unknown> {
  listening ??= events.planTry
    .listen(({ payload }) => usePlanning.getState().setAttempt(payload.project_id, payload.attempt))
    .catch((error: unknown) => {
      listening = null; // so the next run tries again
      throw error;
    });
  return listening;
}
