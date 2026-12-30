import type { CodePart } from "@/bindings";

/** The change of one file in a patch. */
export interface FilePatch {
  path: string;
  added: number;
  removed: number;
  /** Its lines from the first `@@` on, or what git says about a file it cannot show. */
  lines: string[];
}

/** The path of a file from the lines before its first `@@`. */
function pathOf(head: string[]): string {
  const named = (sign: string) => head.find((l) => l.startsWith(sign) && !l.endsWith("/dev/null"))?.slice(sign.length + 2);
  // Without lines, as for an empty or a binary file, only the first line names it: "diff --git a/x b/x".
  const both = (head[0] ?? "").slice("diff --git ".length);
  const path = named("+++ ") ?? named("--- ") ?? both.slice((both.length + 1) / 2 + 2);
  // Git ends a path that has a space in it with a tab.
  return path.replace(/\t$/, "");
}

/** Splits a patch of git into its files. */
export function filesOf(patch: string): FilePatch[] {
  const files: string[][] = [];
  for (const line of patch.replace(/\n$/, "").split("\n")) {
    if (line.startsWith("diff --git ")) files.push([line]);
    else files.at(-1)?.push(line);
  }
  return files.map((all) => {
    const start = all.findIndex((l) => l.startsWith("@@"));
    const head = start < 0 ? all : all.slice(0, start);
    const lines = start < 0 ? [] : all.slice(start);
    const said = head.filter((l) => /^(Binary files|new file|deleted file|old mode|new mode)/.test(l));
    return {
      path: pathOf(head),
      added: lines.filter((l) => l.startsWith("+")).length,
      removed: lines.filter((l) => l.startsWith("-")).length,
      lines: lines.length > 0 ? lines : said,
    };
  });
}

/** One line of a change, with its number before and now. */
export interface Line {
  sign: " " | "+" | "-";
  old: number | null;
  now: number | null;
  text: string;
  /** Which of the changed parts it is in. */
  part: number | null;
}

/** Something to show of a file: a line, or a place where lines without a change were left out. */
export type Shown = { line: Line } | { gap: { old: number; now: number; count: number } };

/** Every line of a patch of one file, and the parts that were changed together, counted as git does without lines around them. */
export function readPatch(file: FilePatch): { lines: Line[]; parts: CodePart[] } {
  const lines: Line[] = [];
  const parts: CodePart[] = [];
  let old = 0;
  let now = 0;
  let isInPart = false;
  for (const raw of file.lines) {
    const head = /^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/.exec(raw);
    if (head) {
      // Without lines git names the line before.
      old = Number(head[1]) + (head[2] === "0" ? 1 : 0);
      now = Number(head[3]) + (head[4] === "0" ? 1 : 0);
      isInPart = false;
      continue;
    }
    const sign = raw[0];
    const text = raw.slice(1);
    if (sign === " " || raw === "") {
      lines.push({ sign: " ", old: old++, now: now++, text, part: null });
      isInPart = false;
      continue;
    }
    // Such as "\ No newline at end of file".
    if (sign !== "+" && sign !== "-") continue;
    if (!isInPart) parts.push({ old_from: old - 1, old_lines: 0, new_from: now - 1, new_lines: 0 });
    isInPart = true;
    const part = parts.at(-1)!;
    if (sign === "-") {
      if (part.old_lines === 0) part.old_from = old;
      part.old_lines += 1;
      lines.push({ sign, old: old++, now: null, text, part: parts.length - 1 });
    } else {
      if (part.new_lines === 0) part.new_from = now;
      part.new_lines += 1;
      lines.push({ sign, old: null, now: now++, text, part: parts.length - 1 });
    }
  }
  return { lines, parts };
}

/** Puts in what lies between the parts: the lines themselves where `isOpen` says so, and otherwise a gap. `text` is the whole file as it is now, when it is known. */
export function withGaps(lines: Line[], text: string[] | null, isOpen: (from: number, count: number) => boolean): Shown[] {
  const all: Shown[] = [];
  let old = 1;
  let now = 1;
  const between = (count: number) => {
    if (count <= 0) return;
    if (text && isOpen(now, count)) for (let i = 0; i < count; i += 1) all.push({ line: { sign: " ", old: old + i, now: now + i, text: text[now + i - 1] ?? "", part: null } });
    else all.push({ gap: { old, now, count } });
    old += count;
    now += count;
  };
  for (const line of lines) {
    between(line.now !== null ? line.now - now : (line.old ?? old) - old);
    all.push({ line });
    if (line.old !== null) old = line.old + 1;
    if (line.now !== null) now = line.now + 1;
  }
  if (text) between(text.length - now + 1);
  return all;
}

/** Whether a change is one of this text. They are read one after the other, so for a moment one can be newer. */
export function fits(lines: Line[], text: string[]): boolean {
  const bare = (line: string | undefined) => line?.replace(/\r$/, "");
  return lines.every((l) => l.now === null || bare(text[l.now - 1]) === bare(l.text));
}

/** The lines of a text, without the empty one after its last end of line. */
export const linesIn = (text: string): string[] => (text === "" ? [] : text.replace(/\n$/, "").split("\n"));
