import { create } from "zustand";
import { persist } from "zustand/middleware";
import type { ItemBody, LibraryItem } from "@/bindings";
import { onDisk } from "@/lib/storage";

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

/** Kinds that are only prose. The others have fields for keys, and a key must not be written to the disk before the library has looked at it. */
export const prose = new Set<ItemBody["kind"]>(["rule", "instructions", "agent", "skill"]);

/** Changes that are not saved. They stay while another item or screen is open. What is only prose is also there after the app was closed. */
export const useLibraryDrafts = create<LibraryDrafts>()(persist((set) => ({
  drafts: {},
  write: (key, draft) => set((s) => ({ drafts: { ...s.drafts, [key]: draft } })),
}), { name: "lodestone.libraryDrafts", storage: onDisk(), partialize: ({ drafts }) => ({ drafts: Object.fromEntries(Object.entries(drafts).filter(([, d]) => d && prose.has(d.body.kind))) }) }));

/** Where the draft of an item is kept. `place` is the workspace or the project whose list is open. */
export function draftKey(place: string, item: LibraryItem | ItemBody["kind"]): string {
  // A project's version of an item stands in its place, so both have one draft.
  return `${place}:${typeof item === "string" ? `new-${item}` : (item.overrides_id ?? item.id)}`;
}
