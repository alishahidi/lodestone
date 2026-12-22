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
