import type { LogLine as RawLine } from "@/bindings";
import type { LogLine } from "@/components/LogStream";
import { formatClock } from "./format";

/** Tools whose result is worth a line. Of the others only a failure is shown. */
const TELLING = new Set(["Bash", "Agent", "Task"]);

function kindOf(line: RawLine): string {
  if (line.kind === "said") return "Claude";
  if (line.kind === "you") return "You";
  if (line.kind === "error") return "failed";
  return line.kind === "output" ? "out" : (line.tool ?? "tool");
}

function toneOf({ kind, parent }: RawLine): LogLine["tone"] {
  if (parent) return "sub";
  return kind === "said" ? "say" : kind === "you" ? "you" : undefined;
}

/**
 * The places of the lines as they are read: what a subagent did stands right below the line that started it. Two that
 * work at the same time write in turns, and only so their lines can be told apart. When the line that started one was
 * cut off, its lines stay together where the first of them was.
 */
function inGroups(lines: RawLine[]): number[] {
  const started = new Set(lines.flatMap((l) => (l.kind === "tool" && l.call ? [l.call] : [])));
  const groups = new Map<string, number[]>();
  lines.forEach(({ parent }, i) => {
    if (!parent) return;
    const group = groups.get(parent);
    if (group) group.push(i);
    else groups.set(parent, [i]);
  });
  const order: number[] = [];
  const addGroup = (call: string) => {
    const group = groups.get(call) ?? [];
    // Each group has one place.
    groups.delete(call);
    group.forEach(add);
  };
  const add = (i: number) => {
    order.push(i);
    const line = lines[i];
    if (line?.kind === "tool" && line.call) addGroup(line.call);
  };
  lines.forEach(({ parent }, i) => {
    if (!parent) add(i);
    else if (!started.has(parent)) addGroup(parent);
  });
  return order;
}

/** What each tool does, in words. */
const doing: Record<string, string> = {
  Read: "Reads",
  Glob: "Looks for files",
  Grep: "Searches for",
  Bash: "Runs",
  Edit: "Changes",
  Write: "Writes",
  WebSearch: "Searches the web for",
  WebFetch: "Opens",
  Agent: "Sends a helper to",
  Task: "Sends a helper to",
  StructuredOutput: "Hands in its answer",
};

/** A line of a log as a sentence, for who does not know the names of the tools. */
export function told({ kind, text }: Pick<LogLine, "kind" | "text">): string {
  if (kind === "StructuredOutput") return "Hands in its answer";
  if (kind === "failed") return `It did not work: ${text}`;
  const does = doing[kind];
  return does ? `${does} ${text}`.trim() : text || `Uses ${kind}`;
}

/** What a run wrote, as lines for people. `dropped` is how many older lines are not kept any more. */
export function readable(lines: RawLine[], dropped = 0): LogLine[] {
  const tools = new Map(lines.flatMap((l) => (l.kind === "tool" && l.call ? [[l.call, l.tool ?? ""]] : [])));
  return inGroups(lines).flatMap((i): LogLine[] => {
    const line = lines[i];
    if (!line || (line.kind === "output" && !TELLING.has(tools.get(line.call ?? "") ?? ""))) return [];
    const at = line.at ? Date.parse(line.at) : Number.NaN;
    // The id stays the same when older lines are dropped, so that a reader keeps the place.
    return [{ id: String(dropped + i), time: Number.isNaN(at) ? "" : formatClock(at).slice(0, 5), kind: kindOf(line), text: line.text, tone: toneOf(line) }];
  });
}
