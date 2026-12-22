const KEY = "lodestone.lastWorkspace";

/** The workspace the user had open last, so the app reopens on it. */
export function readLastWorkspace(): string | null {
  try {
    return localStorage.getItem(KEY);
  } catch {
    return null;
  }
}

/** Remembers the open workspace. Storage can be unavailable; then the app simply opens the first one. */
export function writeLastWorkspace(id: string): void {
  try {
    localStorage.setItem(KEY, id);
  } catch {
    // Nothing to do: remembering is a convenience.
  }
}
