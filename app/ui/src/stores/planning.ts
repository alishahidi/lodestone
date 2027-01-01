import { create } from "zustand";
import { persist } from "zustand/middleware";
import { events, type Activity, type DocumentKind } from "@/bindings";
import { onDisk } from "@/lib/storage";

/** The parts of the Plan tab the user moves between. */
export type PlanView = "request" | "questions" | "documents" | "approved";

/** A document being edited, and the version the user started from. */
export interface DocumentEdit {
  text: string;
  version: number;
}

/** How a project is started for pictures, while it is typed. */
export interface DevServerDraft {
  command: string;
  pages: string;
}

/** How a planning run goes. */
export interface RunProgress {
  startedAt: number;
  /** 2 when Claude Code is asked again. */
  attempt: number;
  activity: Activity;
  /** The run that goes on. Missing until it has begun. */
  run_id?: string;
}

interface Planning {
  /** Requests being written, by project. They outlive the tab they are typed in. */
  texts: Record<string, string>;
  /** How each project's planning run goes, or went. */
  runs: Record<string, RunProgress | undefined>;
  /** The part of the Plan tab each project shows. Missing: the furthest one that has something. */
  views: Record<string, PlanView>;
  /** Documents being edited, by project and kind. Like requests, they outlive their tab. */
  edits: Record<string, DocumentEdit | undefined>;
  /** The dev server of each project, as it was typed and not saved. */
  devServers: Record<string, DevServerDraft | undefined>;
  /** Other settings of projects, as they were typed and not saved, by project and form: see {@link useSettingDraft}. */
  settingDrafts: Record<string, Record<string, string> | undefined>;
  /** The project whose Plan tab is on the screen. */
  open: string | null;
  setOpen: (projectId: string | null) => void;
  setText: (projectId: string, text: string) => void;
  /** Forgets a written request, once it is sized and kept. */
  clearText: (projectId: string) => void;
  startRun: (projectId: string) => void;
  setProgress: (projectId: string, progress: Omit<RunProgress, "startedAt">) => void;
  showView: (projectId: string, view: PlanView) => void;
  /** Keeps an edit, or forgets it. */
  setEdit: (key: string, edit: DocumentEdit | undefined) => void;
  /** Keeps what was typed about the dev server, or forgets it. */
  setDevServer: (projectId: string, draft: DevServerDraft | undefined) => void;
  /** Keeps what was typed in a form of the settings, or forgets it. */
  setSettingDraft: (key: string, draft: Record<string, string> | undefined) => void;
  /** Forgets everything written for a project that was deleted. */
  forget: (projectId: string) => void;
}

/** Where a document's edit is kept in {@link usePlanning}. There is one document of each kind, but many of research. */
export const editKey = (projectId: string, kind: DocumentKind, researchId?: string) => [projectId, kind, ...(researchId ? [researchId] : [])].join("/");

/**
 * What is typed in one form of a project's settings, on top of what is saved. It stays when the user leaves the tab.
 */
export function useSettingDraft<T extends Record<string, string>>(projectId: string, form: string, saved: T) {
  const key = `${projectId}/${form}`;
  const draft = usePlanning((s) => s.settingDrafts[key]);
  const setDraft = usePlanning((s) => s.setSettingDraft);
  const typed: T = { ...saved, ...draft };
  return {
    typed,
    write: (change: Partial<T>) => setDraft(key, { ...typed, ...change }),
    forgetSaved: () => {
      // What was typed while it was saved stays.
      if (usePlanning.getState().settingDrafts[key] === draft) setDraft(key, undefined);
    },
  };
}

/** Words of one field that must not get lost. The key begins with the project, so that they go when it is deleted. */
export function useKeptText(projectId: string, field: string) {
  const key = `${projectId}/${field}`;
  const text = usePlanning((s) => s.settingDrafts[key]?.text ?? "");
  const keep = usePlanning((s) => s.setSettingDraft);
  return [text, (words: string) => keep(key, words ? { text: words } : undefined)] as const;
}

/** Forgets such words, once they were used. */
export const forgetText = (projectId: string, field: string) => usePlanning.getState().setSettingDraft(`${projectId}/${field}`, undefined);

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
      runs: {},
      views: {},
      edits: {},
      devServers: {},
      settingDrafts: {},
      open: null,
      setOpen: (open) => set({ open }),
      setText: (projectId, text) => set((s) => ({ texts: { ...s.texts, [projectId]: text } })),
      clearText: (projectId) => set((s) => ({ texts: without(s.texts, projectId) })),
      startRun: (projectId) =>
        set((s) => ({
          runs: { ...s.runs, [projectId]: { startedAt: Date.now(), attempt: 1, activity: { kind: "thinking" } } },
        })),
      setProgress: (projectId, progress) =>
        set((s) => {
          const startedAt = s.runs[projectId]?.startedAt ?? Date.now();
          return { runs: { ...s.runs, [projectId]: { startedAt, ...progress } } };
        }),
      showView: (projectId, view) => set((s) => ({ views: { ...s.views, [projectId]: view } })),
      setEdit: (key, edit) => set((s) => ({ edits: { ...s.edits, [key]: edit } })),
      setDevServer: (projectId, draft) => set((s) => ({ devServers: { ...s.devServers, [projectId]: draft } })),
      setSettingDraft: (key, draft) => set((s) => ({ settingDrafts: { ...s.settingDrafts, [key]: draft } })),
      forget: (projectId) =>
        set((s) => ({
          texts: without(s.texts, projectId),
          edits: without(s.edits, projectId),
          devServers: without(s.devServers, projectId),
          settingDrafts: without(s.settingDrafts, projectId),
        })),
    }),
    {
      name: "lodestone.planning",
      storage: onDisk(),
      partialize: ({ texts, edits, devServers, settingDrafts }) => ({ texts, edits, devServers, settingDrafts }),
    },
  ),
);

let listening: Promise<unknown> | null = null;

/** Follows the planning of every project from the first planning run on: the user can be on another screen when one starts. */
export async function listenForProgress(): Promise<unknown> {
  listening ??= events.planProgress
    .listen(({ payload: { project_id, ...progress } }) =>
      usePlanning.getState().setProgress(project_id, progress),
    )
    .catch((error: unknown) => {
      listening = null; // so the next run tries again
      throw error;
    });
  return listening;
}
