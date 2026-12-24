import { create } from "zustand";
import type { Understood } from "@/bindings";

interface Known {
  /** The words that it was said about. */
  request: string;
  answer: Understood;
}

interface UnderstoodStore {
  known: Record<string, Known | undefined>;
  keep: (projectId: string, known: Known | undefined) => void;
}

/** What Claude Code understood of the request of each project. It stays when the user looks at another tab first. */
export const useUnderstood = create<UnderstoodStore>()((set) => ({
  known: {},
  keep: (projectId, known) => set((s) => ({ known: { ...s.known, [projectId]: known } })),
}));
