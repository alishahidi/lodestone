import { create } from "zustand";
import type { ItemBody, LibraryItem } from "@/bindings";

/** An item of the library while the user edits it. */
export interface ItemDraft {
  name: string;
  /** The projects that use it. `null` means every one. */
  usedBy: string[] | null;
  body: ItemBody;
  /** The item it was begun with, and its version. `null` and 0 for a new item. */
  itemId: string | null;
  version: number;
}

interface LibraryDrafts {
  /** By item, and by kind for a new one. */
  drafts: Record<string, ItemDraft | undefined>;
  /** Keeps a draft, or forgets it. */
  write: (key: string, draft: ItemDraft | undefined) => void;
}

/** Changes that are not saved. They stay while another item or screen is open, until the app closes. */
export const useLibraryDrafts = create<LibraryDrafts>()((set) => ({
  drafts: {},
  write: (key, draft) => set((s) => ({ drafts: { ...s.drafts, [key]: draft } })),
}));

/** Where the draft of an item is kept. `place` is the workspace or the project whose list is open. */
export function draftKey(place: string, item: LibraryItem | ItemBody["kind"]): string {
  // A project's version of an item stands in its place, so both have one draft.
  return `${place}:${typeof item === "string" ? `new-${item}` : (item.overrides_id ?? item.id)}`;
}
