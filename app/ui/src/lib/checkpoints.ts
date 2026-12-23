import type { Checkpoint } from "@/bindings";
import { formatExact } from "./format";

const nameOf = (path: string) => path.split("/").at(-1) ?? path;

/** "invoice.py", "invoice.py and 2 more". */
function someOf(files: string[]): string {
  const [first] = files;
  if (!first) return "Files changed";
  return files.length > 1 ? `${nameOf(first)} and ${files.length - 1} more` : nameOf(first);
}

/** What a checkpoint is called in a list. */
export function labelOf({ kind, attempt, files }: Checkpoint): string {
  if (kind === "start") return `Start of attempt ${attempt}`;
  return kind === "before" ? "Before you went back" : someOf(files);
}

/** A label up to this length fits in the narrowest pane. */
const FITS = 18;
/** The end of a name that is always shown. Names that are alike often differ there. */
const END = 12;

/** A label that may have no room, in two parts: the first can be shortened, the second cannot. */
export function partsOf(label: string): [start: string, end: string] {
  const more = / and \d+ more$/.exec(label)?.[0].length ?? 0;
  const cut = label.length - more - END;
  return label.length <= FITS || cut <= 0 ? [label, ""] : [label.slice(0, cut), label.slice(cut)];
}

/** Paths that one sentence has room for. */
const MOST_PATHS = 2;

/** Which files a checkpoint holds, as a sentence. */
export function filesAt({ kind, attempt, files, created_at }: Checkpoint): string {
  const time = formatExact(created_at);
  if (kind === "start") return `The files of ${time}, when attempt ${attempt} began.`;
  if (kind === "before") return `The files of ${time}, just before you went back.`;
  if (files.length === 0) return `The files of ${time}, after a step.`;
  const more = files.length - MOST_PATHS;
  const names = more > 0 ? `${files.slice(0, MOST_PATHS).join(", ")} and ${more} more` : files.join(", ");
  return `The files of ${time}, after a step changed ${names}.`;
}
