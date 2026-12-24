import { create } from "zustand";

/** What a shortcut does. */
export type ShortcutName = "search" | "request" | "pause" | "next" | "list";

/** All shortcuts of the window. Each is pressed with Ctrl. */
export const shortcuts: { name: ShortcutName; key: string; shift: boolean; keys: string; what: string }[] = [
  { name: "search", key: "k", shift: false, keys: "Ctrl+K", what: "Search, or run something" },
  { name: "request", key: "n", shift: true, keys: "Ctrl+Shift+N", what: "Write a new request" },
  { name: "next", key: "j", shift: false, keys: "Ctrl+J", what: "Go to the next thing that needs you" },
  { name: "pause", key: "p", shift: true, keys: "Ctrl+Shift+P", what: "Pause all, or resume all" },
  { name: "list", key: "/", shift: false, keys: "Ctrl+/", what: "Show this list" },
];

/** Whether the list of the shortcuts is open. */
export const useShortcutList = create<{ isOpen: boolean; setOpen: (isOpen: boolean) => void }>()((set) => ({
  isOpen: false,
  setOpen: (isOpen) => set({ isOpen }),
}));

/** Opens the list of the shortcuts. */
export const showShortcuts = () => useShortcutList.getState().setOpen(true);

/** Which shortcut a key is, if it is one. The search listens for its own. */
export function shortcutOf(e: Pick<KeyboardEvent, "key" | "ctrlKey" | "metaKey" | "altKey" | "shiftKey">): ShortcutName | null {
  if (!(e.ctrlKey || e.metaKey) || e.altKey) return null;
  // On some keyboards "/" itself needs Shift.
  return shortcuts.find((s) => s.key === e.key.toLowerCase() && (s.shift === e.shiftKey || s.key === "/"))?.name ?? null;
}
