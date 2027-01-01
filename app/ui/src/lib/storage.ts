import { createJSONStorage } from "zustand/middleware";

/** Reads a remembered choice, or null when there is none or storage is unavailable. */
export function readStored(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

/** Remembers a choice on this computer. Storage can be unavailable: remembering is only a convenience. */
export function writeStored(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Nothing to do.
  }
}

/** Reads a remembered list of texts. Empty when there is none, or when it cannot be read. */
export function readStoredList(key: string): string[] {
  try {
    const list: unknown = JSON.parse(readStored(key) ?? "[]");
    return Array.isArray(list) ? list.filter((one) => typeof one === "string") : [];
  } catch {
    return [];
  }
}

/** Where a store keeps its part on this computer. */
export const onDisk = <T>() => createJSONStorage<T>(() => ({ getItem: readStored, setItem: writeStored, removeItem: () => {} }));
