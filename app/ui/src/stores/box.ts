import { create } from "zustand";
import { createJSONStorage, persist } from "zustand/middleware";
import { readStored, writeStored } from "@/lib/storage";

/** What happens with a message. */
export type Mode = "ask" | "go" | "answer" | "talk";

/** What a message belongs to: "it" and "this" mean this. */
export interface About {
  /** A few words for the user. */
  label: string;
  /** What Claude Code is told. */
  text: string;
}

interface BoxStore {
  mode: Mode;
  setMode: (mode: Mode) => void;
  /** Other projects that the user added or took away, by the project of the message. The next message does the same. */
  picked: Record<string, Record<string, boolean>>;
  pick: (projectId: string, name: string, isOn: boolean) => void;
  about: Record<string, About | undefined>;
  setAbout: (projectId: string, about: About | undefined) => void;
}

/** How the box is set. It is kept when the window is closed, like the words in it. */
export const useBox = create<BoxStore>()(
  persist(
    (set) => ({
      mode: "go",
      setMode: (mode) => set({ mode }),
      picked: {},
      pick: (projectId, name, isOn) => set((s) => ({ picked: { ...s.picked, [projectId]: { ...s.picked[projectId], [name]: isOn } } })),
      about: {},
      setAbout: (projectId, about) => set((s) => ({ about: { ...s.about, [projectId]: about } })),
    }),
    {
      name: "lodestone.box",
      version: 1,
      // "Ask first" was the usual one before, and nobody had to choose it. It can be chosen again.
      migrate: (kept) => ({ ...(kept as BoxStore), mode: (kept as BoxStore).mode === "ask" ? "go" : (kept as BoxStore).mode }),
       storage: createJSONStorage(() => ({ getItem: readStored, setItem: writeStored, removeItem: () => {} })) },
  ),
);

/** Where the words of the box on Home are kept, beside those of the projects. */
export const homeKey = (workspaceId: string) => `home-${workspaceId}`;
