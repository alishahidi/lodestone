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

/** What a run wrote, as lines for people. */
export function readable(lines: RawLine[]): LogLine[] {
  const tools = new Map(lines.flatMap((l) => (l.kind === "tool" && l.call ? [[l.call, l.tool ?? ""]] : [])));
  return lines.flatMap((line, i): LogLine[] => {
    if (line.kind === "output" && !TELLING.has(tools.get(line.call ?? "") ?? "")) return [];
    const at = line.at ? Date.parse(line.at) : Number.NaN;
    const tone = line.kind === "said" ? "say" : line.kind === "you" ? "you" : line.nested ? "sub" : undefined;
    return [{ id: String(i), time: Number.isNaN(at) ? "" : formatClock(at).slice(0, 5), kind: kindOf(line), text: line.text, tone }];
  });
}
