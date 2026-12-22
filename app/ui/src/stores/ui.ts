import { create } from "zustand";

/** Ephemeral UI state (not persisted; server data lives in TanStack Query). */
interface UiState {
  paletteOpen: boolean;
  setPaletteOpen: (open: boolean) => void;
}

/** UI state store. */
export const useUi = create<UiState>((set) => ({
  paletteOpen: false,
  setPaletteOpen: (paletteOpen) => set({ paletteOpen }),
}));
