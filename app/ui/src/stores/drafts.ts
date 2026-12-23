import { create } from "zustand";

/** What the user writes about a task and did not send yet. */
interface Draft {
  /** To its session. */
  message?: string;
  /** Its description, edited for a retry. */
  prompt?: string;
}

interface Drafts {
  /** By task. A part of a screen that shows one can go away at any time, for example while its task is paused or ready. */
  drafts: Record<string, Draft | undefined>;
  write: (taskId: string, change: Draft) => void;
  /** These tasks are over, so nobody reads anything about them any more. */
  forget: (taskIds: string[]) => void;
}

/** Texts that are half written. They live until they are sent or the app closes. */
export const useDrafts = create<Drafts>()((set) => ({
  drafts: {},
  write: (taskId, change) => set((s) => ({ drafts: { ...s.drafts, [taskId]: { ...s.drafts[taskId], ...change } } })),
  forget: (taskIds) =>
    set((s) =>
      taskIds.some((id) => id in s.drafts)
        ? { drafts: Object.fromEntries(Object.entries(s.drafts).filter(([id]) => !taskIds.includes(id))) }
        : s,
    ),
}));
