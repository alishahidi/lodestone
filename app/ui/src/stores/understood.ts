import { create } from "zustand";
import { createJSONStorage, persist } from "zustand/middleware";
import type { Understood } from "@/bindings";
import type { Said } from "@/lib/request";
import { readStored, writeStored } from "@/lib/storage";

interface Known {
  /** The words that it was said about. */
  request: string;
  answer: Understood;
  /** What the user said about the answers before this one, the oldest first. The work needs it too. */
  said: Said[];
}

interface UnderstoodStore {
  known: Record<string, Known | undefined>;
  keep: (projectId: string, known: Known | undefined) => void;
  /** The whole prompt as the user changed it, and the one that it was made of. */
  edited: Record<string, { of: string; text: string } | undefined>;
  edit: (projectId: string, edited: { of: string; text: string } | undefined) => void;
}

/** What Claude Code understood of the request of each project. It stays when the user looks at another tab first, or closes the window. */
export const useUnderstood = create<UnderstoodStore>()(persist((set) => ({
  known: {},
  keep: (projectId, known) => set((s) => ({ known: { ...s.known, [projectId]: known } })),
  edited: {},
  edit: (projectId, edited) => set((s) => ({ edited: { ...s.edited, [projectId]: edited } })),
}), { name: "lodestone.understood", storage: createJSONStorage(() => ({ getItem: readStored, setItem: writeStored, removeItem: () => {} })) }));
