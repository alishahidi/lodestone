import { create } from "zustand";
import { createJSONStorage, persist } from "zustand/middleware";
import { readStored, writeStored } from "@/lib/storage";

/** What the user writes about a task and did not send yet. */
interface Draft {
  /** To its session. */
  message?: string;
  /** Its description, edited for a retry. */
  prompt?: string;
  /** What should be different at the next try. */
  retry?: string;
  /** An own answer or a note for a plan. Its key names the question, not a task. */
  words?: string;
}

interface Drafts {
  /** By task. A part of a screen that shows one can go away at any time, for example while its task is paused or ready. */
  drafts: Record<string, Draft | undefined>;
  write: (taskId: string, change: Draft) => void;
  /** These tasks are over, so nobody reads anything about them any more. */
  forget: (taskIds: string[]) => void;
}

/** Texts that are half written. They live until they are sent, also when the app closes meanwhile. */
export const useDrafts = create<Drafts>()(persist((set) => ({
  drafts: {},
  write: (taskId, change) => set((s) => ({ drafts: { ...s.drafts, [taskId]: { ...s.drafts[taskId], ...change } } })),
  forget: (taskIds) =>
    set((s) =>
      taskIds.some((id) => id in s.drafts)
        ? { drafts: Object.fromEntries(Object.entries(s.drafts).filter(([id]) => !taskIds.includes(id))) }
        : s,
    ),
}), {
  name: "lodestone.drafts",
  storage: createJSONStorage(() => ({ getItem: readStored, setItem: writeStored, removeItem: () => {} })),
  partialize: ({ drafts }) => ({ drafts }),
}));
