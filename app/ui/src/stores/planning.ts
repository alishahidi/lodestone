import { create } from "zustand";
import { createJSONStorage, persist } from "zustand/middleware";
import { events, type DocumentKind } from "@/bindings";
import { readStored, writeStored } from "@/lib/storage";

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
  /** The project whose Plan tab is on the screen. */
  open: string | null;
  setOpen: (projectId: string | null) => void;
  setText: (projectId: string, text: string) => void;
  /** Forgets a written request, once it is sized and kept. */
  clearText: (projectId: string) => void;
  setAttempt: (projectId: string, attempt: number) => void;
  showView: (projectId: string, view: PlanView) => void;
  /** Keeps an edit, or forgets it. */
  setEdit: (key: string, edit: DocumentEdit | undefined) => void;
  /** Forgets everything written for a project that was deleted. */
  forget: (projectId: string) => void;
}

/** Where a document's edit is kept in {@link usePlanning}. */
export const editKey = (projectId: string, kind: DocumentKind) => `${projectId}/${kind}`;

/** The entries whose key is not the project's, nor starts with it. */
function without<T>(all: Record<string, T>, projectId: string): Record<string, T> {
  return Object.fromEntries(Object.entries(all).filter(([key]) => key.split("/")[0] !== projectId));
}

/**
 * What the user writes and sees while a request is planned. The plan itself comes from the backend.
 * What is typed is also kept on disk: closing the window must not lose it.
 */
export const usePlanning = create<Planning>()(
  persist(
    (set) => ({
      texts: {},
      attempts: {},
      views: {},
      edits: {},
      open: null,
      setOpen: (open) => set({ open }),
      setText: (projectId, text) => set((s) => ({ texts: { ...s.texts, [projectId]: text } })),
      clearText: (projectId) => set((s) => ({ texts: without(s.texts, projectId) })),
      setAttempt: (projectId, attempt) => set((s) => ({ attempts: { ...s.attempts, [projectId]: attempt } })),
      showView: (projectId, view) => set((s) => ({ views: { ...s.views, [projectId]: view } })),
      setEdit: (key, edit) => set((s) => ({ edits: { ...s.edits, [key]: edit } })),
      forget: (projectId) =>
        set((s) => ({ texts: without(s.texts, projectId), edits: without(s.edits, projectId) })),
    }),
    {
      name: "lodestone.planning",
      storage: createJSONStorage(() => ({ getItem: readStored, setItem: writeStored, removeItem: () => {} })),
      partialize: ({ texts, edits }) => ({ texts, edits }),
    },
  ),
);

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
