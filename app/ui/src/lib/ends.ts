/** Whether most lines of a text end as Windows writes them. */
const isWindows = (lines: string[]) => lines.filter((l) => l.endsWith("\r")).length * 2 > lines.length;

/**
 * A text that was typed in a field, with the ends of lines that the file has. A field knows only one end of a line. Lines at
 * the top and the bottom that nobody touched keep their own, and what is between gets the one that most lines have.
 */
export function withEnds(file: string, typed: string): string {
  if (!file.includes("\r\n")) return typed;
  const old = file.split("\n");
  const now = typed.split("\n");
  const bare = (line: string) => line.replace(/\r$/, "");
  const most = Math.min(old.length, now.length);
  let top = 0;
  while (top < most && bare(old[top]!) === now[top]) top += 1;
  let bottom = 0;
  while (bottom < most - top && bare(old.at(-1 - bottom)!) === now.at(-1 - bottom)) bottom += 1;
  const end = isWindows(old.slice(0, -1)) ? "\r" : "";
  return now
    .map((line, i) => {
      // Behind the last line is no end, and the one that was the last can have others below it now.
      if (i === now.length - 1) return line;
      if (i < top && i < old.length - 1) return old[i]!;
      if (i >= now.length - bottom) return old[old.length - (now.length - i)]!;
      return line + end;
    })
    .join("\n");
}

/** The text of a file with other lines from `from` to `to`, counted from 1. Everything else stays as it is, also the end of the file. */
export function withLines(file: string, from: number, to: number, lines: string[]): string {
  const old = file.split("\n");
  const hasEnd = file.endsWith("\n");
  if (hasEnd) old.pop();
  const end = isWindows(old) ? "\r" : "";
  const own = lines.map((l) => l.replace(/\r$/, "") + end);
  const all = [...old.slice(0, from - 1), ...own, ...old.slice(to)];
  if (all.length === 0) return "";
  if (!hasEnd && to >= old.length) all.push(all.pop()!.replace(/\r$/, ""));
  return all.join("\n") + (hasEnd ? "\n" : "");
}
