import { useSyncExternalStore } from "react";
import { useInboxStore } from "./inbox";
import { prose, useLibraryDrafts } from "./library";

/** Where something is typed that is never written to the disk, as words for a sentence. Empty when nothing would be lost. */
export function heldPlaces(): string[] {
  const { drafts, wishes, edits, begun } = useInboxStore.getState();
  const inInbox =
    Object.values(drafts).some((d) => d && (d.text.trim() !== "" || d.paths.length > 0)) ||
    Object.entries(edits).some(([id, edit]) => edit && edit !== begun[id]);
  const inBox = Object.values(wishes).some((wish) => wish?.trim());
  const inItem = Object.values(useLibraryDrafts.getState().drafts).some((d) => d && !prose.has(d.body.kind));
  return [inInbox && "the Inbox", inBox && "the box of the Library", inItem && "an item of the Library"].filter((place) => place !== false);
}

/** Calls `changed` after each change of a text that could be lost. */
export function followHeld(changed: () => void): () => void {
  const ends = [useInboxStore.subscribe(changed), useLibraryDrafts.subscribe(changed)];
  return () => ends.forEach((end) => end());
}

/** {@link heldPlaces} as one text, such as "the Inbox and the box of the Library". */
export const useHeld = (): string => useSyncExternalStore(followHeld, () => heldPlaces().join(" and "));
