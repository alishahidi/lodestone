/** Above this many line pairs the changed part is shown as removed and added as a whole. */
const MAX_PAIRS = 4_000_000;

/** Lines two texts have in common, as rows of a table: `common[i][j]` counts them from `i` and `j` on. */
function commonLines(a: string[], b: string[]): Uint32Array[] {
  const rows = Array.from({ length: a.length + 1 }, () => new Uint32Array(b.length + 1));
  for (let i = a.length - 1; i >= 0; i -= 1) {
    const row = rows[i]!;
    const below = rows[i + 1]!;
    for (let j = b.length - 1; j >= 0; j -= 1) {
      row[j] = a[i] === b[j] ? below[j + 1]! + 1 : Math.max(below[j]!, row[j + 1]!);
    }
  }
  return rows;
}

/** Every line with its sign: `-` only before, `+` only after, a space in both. */
export function signedLines(before: string[], after: string[]): string[] {
  let start = 0;
  while (start < before.length && start < after.length && before[start] === after[start]) start += 1;
  let end = 0;
  while (end < before.length - start && end < after.length - start && before.at(-1 - end) === after.at(-1 - end)) end += 1;
  const a = before.slice(start, before.length - end);
  const b = after.slice(start, after.length - end);

  const changed: string[] = [];
  let i = 0;
  let j = 0;
  if (a.length * b.length <= MAX_PAIRS) {
    const common = commonLines(a, b);
    while (i < a.length && j < b.length) {
      if (a[i] === b[j]) {
        changed.push(` ${a[i]}`);
        i += 1;
        j += 1;
      } else if (common[i + 1]![j]! >= common[i]![j + 1]!) {
        changed.push(`-${a[i]}`);
        i += 1;
      } else {
        changed.push(`+${b[j]}`);
        j += 1;
      }
    }
  }
  const same = (line: string) => ` ${line}`;
  return [
    ...before.slice(0, start).map(same),
    ...changed,
    ...a.slice(i).map((line) => `-${line}`),
    ...b.slice(j).map((line) => `+${line}`),
    ...before.slice(before.length - end).map(same),
  ];
}

/** The heading a line stands under, or its number. */
function placeOf(lines: string[], index: number): string {
  for (let i = index; i >= 0; i -= 1) {
    const heading = /^[ +]#+ (.+)$/.exec(lines[i]!);
    if (heading) return heading[1]!;
  }
  return `Line ${lines.slice(0, index).filter((l) => !l.startsWith("-")).length + 1}`;
}

/** What changed between two texts, with a few lines around each change. Empty when nothing did. */
export function diffLines(before: string, after: string, around = 2): string[] {
  const lines = signedLines(before.split("\n"), after.split("\n"));
  const shown = new Set<number>();
  lines.forEach((line, i) => {
    if (line.startsWith(" ")) return;
    for (let k = Math.max(0, i - around); k <= Math.min(lines.length - 1, i + around); k += 1) shown.add(k);
  });
  return lines.flatMap((line, i) => {
    if (!shown.has(i)) return [];
    return shown.has(i - 1) ? [line] : [`@@ ${placeOf(lines, i)} @@`, line];
  });
}
