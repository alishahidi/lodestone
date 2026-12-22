import type { Checkpoint } from "@/bindings";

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
