import { create } from "zustand";
import { persist } from "zustand/middleware";
import type { Written } from "@/bindings";
import { onDisk } from "@/lib/storage";

/** Words at some lines of a file, by the user or by Claude Code. */
export interface Note {
  id: string;
  path: string;
  from: number;
  to: number;
  /** The last of its lines as it was then, to find the place again. */
  quote: string;
  words: string;
  by: "you" | "claude";
  isSerious?: boolean;
  /** It was given to Claude Code. */
  isSent?: boolean;
}

/** What the user asks for at some lines, and what Claude Code would write there. */
export interface Ask {
  path: string;
  from: number;
  to: number;
  words: string;
  /** The chosen lines as they were, to find them again when the file changes. */
  quote: string[];
  answer?: { text: string; why: string; stamp: string };
}

/** What the user has open in the code of one project. */
export interface Desk {
  /** The open files, in their order. */
  open: string[];
  /** The one that is shown. Without it, what fits best is. */
  at: string | null;
  /** Files that do not go into the next commit. */
  left: string[];
  /** Files that the user looked at, with the change that they saw. */
  seen: Record<string, string>;
  notes: Note[];
  ask: Ask | null;
  /** Texts that are typed and not saved, with the text that they began with. */
  edits: Record<string, { text: string; stamp: string } | undefined>;
  /** What Claude Code said about the whole change. */
  review: string | null;
}

/** What was just written into a file, with the way back. */
export interface Done {
  path: string;
  what: string;
  written: Written;
}

interface CodeStore {
  desks: Record<string, Desk | undefined>;
  change: (projectId: string, change: (desk: Desk) => Partial<Desk>) => void;
  /** Old and new under each other, and not side by side. */
  isTogether: boolean;
  /** A list instead of folders. */
  isList: boolean;
  /** Every file, and not only those that changed. */
  isAll: boolean;
  set: (view: Partial<Pick<CodeStore, "isTogether" | "isList" | "isAll">>) => void;
  /** Not kept: after a restart nobody remembers what "undo" was about. */
  done: Record<string, Done | undefined>;
  setDone: (projectId: string, done: Done | undefined) => void;
  /** New files that may hold secrets and that the user ticked, each with the change that they saw. Not kept: in doubt such a file stays out. */
  taken: Record<string, Record<string, string> | undefined>;
  setTaken: (projectId: string, taken: Record<string, string>) => void;
  /** The file that is on the screen, for the box below it. */
  looking: Record<string, string | undefined>;
  setLooking: (projectId: string, path: string | undefined) => void;
}

export const emptyDesk: Desk = { open: [], at: null, left: [], seen: {}, notes: [], ask: null, edits: {}, review: null };

let next = 0;
export const newNoteId = () => `${Date.now()}-${next++}`;

export const useCode = create<CodeStore>()(
  persist(
    (set) => ({
      desks: {},
      change: (projectId, change) =>
        set((s) => {
          const desk = s.desks[projectId] ?? emptyDesk;
          return { desks: { ...s.desks, [projectId]: { ...desk, ...change(desk) } } };
        }),
      isTogether: false,
      isList: false,
      isAll: false,
      set: (view) => set(view),
      done: {},
      setDone: (projectId, done) => set((s) => ({ done: { ...s.done, [projectId]: done } })),
      taken: {},
      setTaken: (projectId, taken) => set((s) => ({ taken: { ...s.taken, [projectId]: taken } })),
      looking: {},
      setLooking: (projectId, path) => set((s) => (s.looking[projectId] === path ? s : { looking: { ...s.looking, [projectId]: path } })),
    }),
    { name: "lodestone.code", storage: onDisk(), partialize: ({ desks, isTogether, isList, isAll }) => ({ desks, isTogether, isList, isAll }) },
  ),
);

/** What is open in one project. */
export const useDesk = (projectId: string) => useCode((s) => s.desks[projectId] ?? emptyDesk);

/** Where lines stand now that were chosen before: the first of them. `null` when they are gone or changed. */
export function placeOfLines(from: number, quote: string[], lines: string[]): number | null {
  const isAt = (at: number) => quote.every((line, i) => lines[at - 1 + i] === line);
  if (isAt(from)) return from;
  // Empty lines are no sign of a place.
  if (quote.every((line) => !line.trim())) return null;
  let best: number | null = null;
  for (let at = 1; at <= lines.length - quote.length + 1; at += 1) {
    if (isAt(at) && (best === null || Math.abs(at - from) < Math.abs(best - from))) best = at;
  }
  return best;
}

/** Where a note stands now: its lines can have moved. `null` when the line is gone. */
export function placeOfNote(note: Pick<Note, "to" | "quote">, lines: string[]): number | null {
  if (lines[note.to - 1] === note.quote) return note.to;
  // An empty line is no sign of a place.
  if (!note.quote.trim()) return note.to <= lines.length ? note.to : null;
  let best: number | null = null;
  lines.forEach((line, i) => {
    if (line === note.quote && (best === null || Math.abs(i + 1 - note.to) < Math.abs(best - note.to))) best = i + 1;
  });
  return best;
}
