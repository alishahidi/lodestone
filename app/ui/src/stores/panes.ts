import { create } from "zustand";
import { persist } from "zustand/middleware";
import { onDisk } from "@/lib/storage";

interface Panes {
  /** How wide the user made the sides of each place, in pixels. */
  widths: Record<string, number | undefined>;
  setWidth: (name: string, width: number | undefined) => void;
}

export const usePanes = create<Panes>()(
  persist((set) => ({ widths: {}, setWidth: (name, width) => set((s) => ({ widths: { ...s.widths, [name]: width } })) }), { name: "lodestone.panes", storage: onDisk() }),
);
