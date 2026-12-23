import { create } from "zustand";

interface LinkNotes {
  /** Contract notes that somebody writes and did not save, by link. */
  notes: Record<string, string | undefined>;
  /** Keeps a note, or forgets it. */
  write: (linkId: string, note: string | undefined) => void;
}

/** Half written contract notes. They outlive the screen, so that a look at another project loses nothing. */
export const useLinkNotes = create<LinkNotes>()((set) => ({
  notes: {},
  write: (linkId, note) => set((s) => ({ notes: { ...s.notes, [linkId]: note } })),
}));
