import { create } from "zustand";
import { persist } from "zustand/middleware";
import type { LinkDraft } from "@/bindings";
import { onDisk } from "@/lib/storage";

interface LinkNotes {
  /** Contract notes that somebody writes and did not save, by link. */
  notes: Record<string, string | undefined>;
  /** Keeps a note, or forgets it. */
  write: (linkId: string, note: string | undefined) => void;
  /** New links that somebody writes and did not add, by workspace. */
  drafts: Record<string, LinkDraft | undefined>;
  /** Keeps a new link, or forgets it. */
  keep: (workspaceId: string, draft: LinkDraft | undefined) => void;
}

/** Half written links and contract notes. They outlive the screen, so that a look at another project loses nothing. */
export const useLinkNotes = create<LinkNotes>()(persist((set) => ({
  notes: {},
  write: (linkId, note) => set((s) => ({ notes: { ...s.notes, [linkId]: note } })),
  drafts: {},
  keep: (workspaceId, draft) => set((s) => ({ drafts: { ...s.drafts, [workspaceId]: draft } })),
}), { name: "lodestone.linkNotes", storage: onDisk(), partialize: ({ notes, drafts }) => ({ notes, drafts }) }));
