import { create } from "zustand";
import { persist } from "zustand/middleware";
import { onDisk } from "@/lib/storage";
import { usePlanning } from "./planning";

/** Words that were thrown away before they were sent. */
export interface BinnedDraft {
  id: string;
  /** Where they stood, as in `texts` of {@link usePlanning}. */
  key: string;
  /** The same for the user, such as "First page". */
  name: string;
  text: string;
  at: number;
}

/** So long something stays in the bin. Rust keeps a talk as long. */
export const BIN_DAYS = 30;
const isKept = ({ at }: BinnedDraft) => Date.now() - at < BIN_DAYS * 24 * 60 * 60 * 1000;

interface Bin {
  drafts: BinnedDraft[];
  /** Takes words out of their box, and keeps them here. */
  putIn: (key: string, name: string) => string | null;
  /** Puts them where they were, below what stands there now. */
  takeOut: (id: string) => void;
  forget: (id: string) => void;
}

/** The bin for words that were never sent. Talks have theirs in the database. */
export const useBin = create<Bin>()(
  persist(
    (set, get) => ({
      drafts: [],
      putIn: (key, name) => {
        const text = usePlanning.getState().texts[key]?.trim();
        if (!text) return null;
        const id = crypto.randomUUID();
        set((s) => ({ drafts: [{ id, key, name, text, at: Date.now() }, ...s.drafts.filter(isKept)] }));
        usePlanning.getState().setText(key, "");
        return id;
      },
      takeOut: (id) => {
        const draft = get().drafts.find((d) => d.id === id);
        if (!draft) return;
        const { texts, setText } = usePlanning.getState();
        const there = texts[draft.key]?.trim();
        setText(draft.key, there ? `${there}\n\n${draft.text}` : draft.text);
        get().forget(id);
      },
      forget: (id) => set((s) => ({ drafts: s.drafts.filter((d) => d.id !== id && isKept(d)) })),
    }),
    { name: "lodestone.bin", storage: onDisk(), partialize: ({ drafts }) => ({ drafts: drafts.filter(isKept) }), merge: (kept, now) => ({ ...now, drafts: ((kept as Partial<Bin> | undefined)?.drafts ?? []).filter(isKept) }) },
  ),
);
