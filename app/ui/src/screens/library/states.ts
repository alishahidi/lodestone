import type { FileState, LibraryFileState, ProjectLibraryState } from "@/bindings";
import type { Status } from "@/components/Status";
import { plural } from "@/lib/format";

/** Files where somebody else's text stays, unless the user says that the library wins. */
export const isByHand = ({ state }: LibraryFileState) => state === "by_hand" || state === "yours";

const words: Record<FileState, string> = {
  same: "in sync",
  new: "new file",
  merged: "merged",
  updated: "updated",
  removed: "removed",
  by_hand: "changed by hand, stays",
  yours: "yours, stays",
  refused: "cannot be used",
};

/** What applying the library does to a file. `replaced` says that the library wins there. */
export function fileWords(file: LibraryFileState, replaced = false): string {
  const lines = file.own_lines > 0 && file.state !== "same" ? `, ${plural(file.own_lines, "line")} of yours kept` : "";
  return isByHand(file) && replaced ? `replaced${lines}` : `${words[file.state]}${lines}`;
}

/** Whether applying the library would write anything in a project. */
export const hasChanges = (p: ProjectLibraryState) => !p.error && p.files.some((f) => f.changes);

/** How a project stands beside the library: a glyph and a word. */
export function syncOf(p: ProjectLibraryState): { status: Status; word: string } {
  if (p.error) return { status: "failed", word: "cannot be read" };
  if (p.files.length === 0) return { status: "skipped", word: "nothing to apply" };
  if (p.files.every((f) => f.state === "same")) return { status: "done", word: "in sync" };
  return p.applied ? { status: "blocked", word: "out of sync" } : { status: "skipped", word: "no files there" };
}

/** What somebody did to a file, such as "2 lines added to CLAUDE.md". */
export function handWords(file: LibraryFileState): string {
  if (!file.exists) return `${file.path} was deleted`;
  const { added, removed, path } = file;
  if (added > 0 && removed > 0) return `${plural(added, "line")} added, ${removed} removed in ${path}`;
  if (added > 0) return `${plural(added, "line")} added to ${path}`;
  if (removed > 0) return `${plural(removed, "line")} removed from ${path}`;
  return `${path} is different`;
}
