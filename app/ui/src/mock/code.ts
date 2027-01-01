/** The files of the user's own folder in the browser's stand-in: as they were committed, and as they are now. */
import type { ChangedFile, CodeFiles, CodePart, CodeText, HistoryRow, LinesAnswer, NotesAnswer, Written } from "@/bindings";
import { signedLines } from "@/lib/diff";
import { err } from "./library";

type Args = Record<string, unknown>;

export interface Files {
  committed: Record<string, string | undefined>;
  now: Record<string, string | undefined>;
  /** What was there before something was written. */
  kept: Record<string, string>;
}

const committedName = `/** What a user is called, and where it is shown. */
export const LONGEST = 80;

/** The name for a list: the family name first. */
export const inList = (user) => {
  const [first, ...rest] = user.name.split(" ");
  return rest.length > 0 ? \`\${rest.join(" ")}, \${first}\` : first;
};

export const rename = (user, name) => {
  user.name = name;
  return user;
};

/** Two letters for the picture. */
export const letters = (user) => {
  const words = user.name.split(" ").filter(Boolean);
  return words
    .slice(0, 2)
    .map((word) => word[0])
    .join("");
};

export const isSame = (a, b) => a.name === b.name;
`;

const nowName = committedName
  .replace("  user.name = name;\n", "  user.name = name.trim();\n  user.changedAt = Date.now();\n")
  .replace("a.name === b.name;", "a.name.toLowerCase() === b.name.toLowerCase();");

const others: Record<string, string> = {
  "README.md": "# Billing\n\nInvoices, totals and tax.\n\n## Begin\n\n1. Copy `.env.example` to `.env`.\n2. Run `npm install` and `npm test`.\n",
  ".env.example": "DATABASE_URL=\n",
  "package.json": '{\n  "name": "billing",\n  "scripts": { "test": "vitest run" }\n}\n',
  "src/invoice/total.ts": "import { taxOf } from \"./tax\";\n\n// The sum of an invoice, with tax.\nexport const total = (lines) => lines.reduce((sum, line) => sum + line.amount + taxOf(line), 0);\n",
  "src/invoice/tax.ts": "export const RATE = 0.19;\n\nexport const taxOf = (line) => Math.round(line.amount * RATE);\n",
  "src/user/old.ts": "export {};\n",
};

/** Some files, two of them changed. With `many`, four hundred more are. With a secret, a new key is there too. */
export function newFiles(isMany: boolean, hasSecret: boolean): Files {
  const committed: Files["committed"] = { ...others, "src/user/name.ts": committedName };
  const now: Files["now"] = { ...others, "src/user/name.ts": nowName, "test/name.test.ts": 'it("trims a name", () => expect(rename({}, " Ada ")).toBe("Ada"));\n' };
  if (hasSecret) now["test/server.key"] = "made up, not a key\n";
  if (isMany) {
    for (let i = 0; i < 400; i += 1) {
      const path = `src/part-${String(i % 20).padStart(2, "0")}/file-${String(i).padStart(3, "0")}.ts`;
      const text = Array.from({ length: 60 }, (_, line) => `export const value${line} = ${line};`).join("\n");
      committed[path] = `${text}\n`;
      now[path] = `${text.replace("value30 = 30", `value30 = ${i}`)}\n`;
    }
  }
  return { committed, now, kept: {} };
}

const changedPaths = (f: Files) => [...new Set([...Object.keys(f.committed), ...Object.keys(f.now)])].filter((p) => f.committed[p] !== f.now[p]).sort();

export const changedFiles = (f: Files): ChangedFile[] => changedPaths(f).map((path) => ({ path, is_new: f.committed[path] === undefined, is_deleted: f.now[path] === undefined, is_repository: false, may_hold_secrets: f.committed[path] === undefined && isSecret(path) }));

function stampOf(text: string): string {
  let hash = 5381;
  for (let i = 0; i < text.length; i += 1) hash = ((hash * 33) ^ text.charCodeAt(i)) >>> 0;
  return hash.toString(16).padStart(8, "0");
}

export const lookStamp = (f: Files) => stampOf(changedPaths(f).map((p) => `${p}\n${f.now[p] ?? "\0"}`).join("\n"));

const linesOf = (text: string | undefined) => (text ? text.replace(/\n$/, "").split("\n") : []);

interface Hunk extends CodePart {
  lines: string[];
}

/** The changed parts, with so many lines around them. */
function hunksOf(before: string | undefined, after: string | undefined, around: number): Hunk[] {
  const rows = signedLines(linesOf(before), linesOf(after));
  const isNear = rows.map((_, i) => rows.slice(Math.max(0, i - around), i + around + 1).some((r) => !r.startsWith(" ")));
  const hunks: Hunk[] = [];
  let old = 0;
  let now = 0;
  rows.forEach((row, i) => {
    if (isNear[i]) {
      if (!isNear[i - 1]) hunks.push({ old_from: old, old_lines: 0, new_from: now, new_lines: 0, lines: [] });
      const hunk = hunks.at(-1)!;
      hunk.lines.push(row);
      if (!row.startsWith("+") && hunk.old_lines++ === 0) hunk.old_from = old + 1;
      if (!row.startsWith("-") && hunk.new_lines++ === 0) hunk.new_from = now + 1;
    }
    if (!row.startsWith("+")) old += 1;
    if (!row.startsWith("-")) now += 1;
  });
  return hunks;
}

export function patchOf(f: Files): string {
  return changedPaths(f)
    .map((path) => {
      const [before, after] = [f.committed[path], f.now[path]];
      const head = [`diff --git a/${path} b/${path}`, ...(before === undefined ? ["new file mode 100644"] : after === undefined ? ["deleted file mode 100644"] : []), `--- ${before === undefined ? "/dev/null" : `a/${path}`}`, `+++ ${after === undefined ? "/dev/null" : `b/${path}`}`];
      return [...head, ...hunksOf(before, after, 3).flatMap((h) => [`@@ -${h.old_from},${h.old_lines} +${h.new_from},${h.new_lines} @@`, ...h.lines])].join("\n") + "\n";
    })
    .join("");
}

const isSecret = (path: string) => /((^|\/)\.env(\.|$)|\.key$)/.test(path) && !path.endsWith(".example");
const moved = (path: string) => err("changed", `${path} changed on the disk meanwhile. Nothing was written. Look at it again.`);

/** Answers that come late, so that they can be stopped. By project. */
const asked = new Map<string, (why: unknown) => void>();

function later<T>(projectId: string, isWaiting: boolean, answer: () => T): Promise<T> {
  if (asked.has(projectId)) throw err("busy", "Claude Code looks at this code already.");
  return new Promise<T>((resolve, reject) => {
    const timer = setTimeout(() => (asked.delete(projectId), resolve(answer())), isWaiting ? 600_000 : 700);
    asked.set(projectId, (why) => (clearTimeout(timer), asked.delete(projectId), reject(why as Error)));
  });
}

const HOUR = 3_600_000;

/** The newest commits, drawn by hand: work on two branches, and a merge. */
function history(here: string): HistoryRow[] {
  const row = (id: string, parents: string[], subject: string, hours: number, branches: string[] = [], author = "Sam Doe"): HistoryRow => ({ id: id.repeat(5), parents: parents.map((p) => p.repeat(5)), subject, made_at: Date.now() - hours * HOUR, branches, author });
  return [
    row("c0ffee10", ["a11ce001"], "feat(user): show the name", 2, ["feat/login", ...(["feat/login", "develop", "main"].includes(here) ? [] : [here])]),
    row("d0d0d0d0", ["b0b00001"], "Merge pull request 41: totals with tax", 5, ["develop", "origin/develop"], "Robin Roe"),
    row("b0b00001", ["b0b00002", "7a7a7a7a"], "fix(invoice): round once", 8, [], "Robin Roe"),
    row("a11ce001", ["b0b00002"], "refactor(user): one place for names", 20),
    row("7a7a7a7a", ["b0b00002"], "feat(invoice): tax for each line", 26, ["origin/feat/tax"], "Robin Roe"),
    row("b0b00002", ["e1e1e1e1"], "docs: how to begin", 49),
    row("e1e1e1e1", [], "chore: release 2.4", 90, ["main", "origin/main"], "Robin Roe"),
  ];
}

/** Answers `code_*` and `git_history`. */
export function handleCode(f: Files, about: { projectId: string; isTrusted: boolean; isWaiting: boolean; here: string }, cmd: string, a: Args): unknown {
  const path = String(a.path ?? "");
  const needTrust = () => {
    if (!about.isTrusted) throw err("not_trusted", "Trust this project first.");
  };
  /** Keeps what is there, and writes something else. */
  const write = (text: string | undefined): Written => {
    const before = f.now[path];
    if (isSecret(path)) throw err("invalid", `${path} may hold secrets, so Lodestone does not write to it. Change it in your editor.`);
    const kept = before === undefined ? null : stampOf(before);
    if (kept !== null) f.kept[kept] = before!;
    f.now[path] = text;
    return { stamp: text === undefined ? null : stampOf(text), kept };
  };
  const current = (): string => {
    const text = f.now[path];
    if (text === undefined || stampOf(text) !== a.stamp) throw moved(path);
    return text;
  };
  switch (cmd) {
    case "code_files":
      return { paths: Object.keys(f.now).filter((p) => f.now[p] !== undefined).sort(), cut: false } satisfies CodeFiles;
    case "code_read": {
      const text = f.now[path];
      if (text === undefined) throw err("not_found", `${path} is not there any more.`);
      return { path, text, stamp: stampOf(text), is_secret: isSecret(path) } satisfies CodeText;
    }
    case "code_save":
      current();
      return write(String(a.text));
    case "code_take_out": {
      needTrust();
      const part = a.part as CodePart;
      const is = (h: Hunk) => h.old_from === part.old_from && h.old_lines === part.old_lines && h.new_from === part.new_from && h.new_lines === part.new_lines;
      const found = hunksOf(f.committed[path], f.now[path], 0).find(is);
      if (a.stamp !== lookStamp(f) || !found) throw err("git", `${path} changed since you looked at it. Look at it again. Nothing was taken out.`);
      const lines = linesOf(f.now[path]);
      const back = found.lines.filter((l) => l.startsWith("-")).map((l) => l.slice(1));
      lines.splice(part.new_lines === 0 ? part.new_from : part.new_from - 1, part.new_lines, ...back);
      const isGone = f.committed[path] === undefined && lines.length === 0;
      return write(isGone ? undefined : lines.map((l) => `${l}\n`).join(""));
    }
    case "code_put_back": {
      const { stamp = null, kept = null } = a.written as Written;
      const text = f.now[path];
      if ((text === undefined ? null : stampOf(text)) !== stamp) throw moved(path);
      if (kept !== null && f.kept[kept] === undefined) throw err("not_found", "The text of before is not there any more.");
      f.now[path] = kept === null ? undefined : f.kept[kept];
      return null;
    }
    case "code_open":
      if (f.now[path] === undefined) throw err("not_found", `${path} is not there any more.`);
      return null;
    case "git_history":
      return history(about.here);
    case "code_stop":
      asked.get(about.projectId)?.(err("cancelled", "Stopped."));
      return null;
    case "code_change": {
      if (!String(a.wish).trim()) throw err("invalid", "Write what should be different first.");
      const lines = linesOf(current()).slice(Number(a.from) - 1, Number(a.to));
      if (lines.length === 0) throw err("invalid", "The file has no such lines.");
      return later(about.projectId, about.isWaiting, (): LinesAnswer => ({ text: ["  // An empty name is no name.", ...lines].join("\n"), why: "It says first what is refused, and leaves the rest as it was." }));
    }
    case "code_review": {
      needTrust();
      const paths = changedPaths(f);
      if (paths.length === 0) throw err("invalid", "There is no change to look at.");
      return later(about.projectId, about.isWaiting, (): NotesAnswer => {
        const line = linesOf(f.now["src/user/name.ts"]).findIndex((l) => l.includes("changedAt")) + 1;
        return line > 0
          ? { text: "The change does what it says. One thing can go wrong.", notes: [{ file: "src/user/name.ts", line, words: "The time is set also when the name stays the same, so every save looks like a change.", is_serious: true }] }
          : { text: "Nothing stands out.", notes: [] };
      });
    }
    default:
      throw err("unknown", `The stand-in does not know ${cmd}.`);
  }
}
