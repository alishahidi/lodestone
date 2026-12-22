import type { LogLine } from "@/bindings";
import type { TapeTick } from "@/components/Meters";

/** Ticks that fit in a pane. */
const MOST = 72;
const EDITS = new Set(["Edit", "Write", "MultiEdit", "NotebookEdit"]);

function tickOf({ kind, tool }: LogLine): TapeTick[] {
  if (kind === "error") return ["error"];
  if (kind !== "tool") return [];
  if (EDITS.has(tool ?? "")) return ["edit"];
  return [tool === "Bash" ? "command" : "read"];
}

/** A run as a tape: one tick for each tool it used, and one for each failure. */
export function tapeOf(lines: LogLine[], live: boolean): TapeTick[] {
  return [...lines.flatMap(tickOf).slice(-MOST), ...(live ? (["now"] as const) : [])];
}

/** The tape in words. */
export function tapeText(ticks: TapeTick[]): string {
  const count = (tick: TapeTick) => ticks.filter((t) => t === tick).length;
  return `Tools used lately: ${count("read")} to read, ${count("edit")} to change files, ${count("command")} commands, ${count("error")} failures`;
}
