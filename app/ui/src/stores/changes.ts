import { create } from "zustand";
import { persist } from "zustand/middleware";
import { events } from "@/bindings";
import type { RunProgress } from "./planning";
import { onDisk } from "@/lib/storage";

/** What the user writes for a change set, before it is planned. */
export interface ChangeDraft {
  request: string;
  /** Projects that the user chose or left out by hand. The others follow the request. */
  picked: Record<string, boolean>;
}

interface ChangeStore {
  /** By the id of the change set, or by {@link newKey} for one that does not exist yet. */
  drafts: Record<string, ChangeDraft | undefined>;
  write: (key: string, draft: ChangeDraft | undefined) => void;
  /** What the user writes about a plan that is there, by change set. */
  wishes: Record<string, string | undefined>;
  setWish: (changeId: string, wish: string | undefined) => void;
  /** How the planning of each change set goes, or went. */
  runs: Record<string, RunProgress | undefined>;
  startRun: (changeId: string) => void;
  setProgress: (changeId: string, progress: Omit<RunProgress, "startedAt">) => void;
  /** The change set that is on the screen. */
  open: string | null;
  setOpen: (changeId: string | null) => void;
}

/** Where the next change set of a workspace is written. */
export const newKey = (workspaceId: string) => `new-${workspaceId}`;

/** What is written for change sets. It outlives the screen and the window. */
export const useChangeStore = create<ChangeStore>()(persist((set) => ({
  drafts: {},
  write: (key, draft) => set((s) => ({ drafts: { ...s.drafts, [key]: draft } })),
  wishes: {},
  setWish: (id, wish) => set((s) => ({ wishes: { ...s.wishes, [id]: wish } })),
  runs: {},
  startRun: (id) =>
    set((s) => ({ runs: { ...s.runs, [id]: { startedAt: Date.now(), attempt: 1, activity: { kind: "thinking" } } } })),
  setProgress: (id, progress) =>
    set((s) => ({ runs: { ...s.runs, [id]: { startedAt: s.runs[id]?.startedAt ?? Date.now(), ...progress } } })),
  open: null,
  setOpen: (open) => set({ open }),
}), { name: "lodestone.changes", storage: onDisk(), partialize: ({ drafts, wishes }) => ({ drafts, wishes }) }));

let listening: Promise<unknown> | null = null;

/** Follows every planning from the first one on: the user can be on another screen meanwhile. */
export function listenForChanges(): Promise<unknown> {
  listening ??= events.changeProgress
    .listen(({ payload: { change_id, ...progress } }) => useChangeStore.getState().setProgress(change_id, progress))
    .catch((error: unknown) => {
      listening = null; // so the next one tries again
      throw error;
    });
  return listening;
}
