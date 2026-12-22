import { readStored, writeStored } from "./storage";

const KEY = "lodestone.lastWorkspace";

/** The workspace the user had open last, so the app reopens on it. */
export function readLastWorkspace(): string | null {
  return readStored(KEY);
}

/** Remembers the open workspace. Without storage the app simply opens the first one. */
export function writeLastWorkspace(id: string): void {
  writeStored(KEY, id);
}
