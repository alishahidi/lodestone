import type { Checkpoint, LogPage, LogLine } from "@/bindings";
import type { TapeTick } from "@/components/Meters";
import { plural } from "./format";

/** Ticks that fit in a pane. */
const MOST = 72;
const EDITS = new Set(["Edit", "Write", "MultiEdit", "NotebookEdit"]);

function tickOf({ kind, tool }: LogLine): TapeTick[] {
  if (kind === "error") return ["error"];
  if (kind !== "tool") return [];
  if (EDITS.has(tool ?? "")) return ["edit"];
  return [tool === "Bash" ? "command" : "read"];
}

const notches = (checkpoints: Checkpoint[]) => checkpoints.map((): TapeTick => "checkpoint");

/**
 * A run as a tape: one tick for each tool it used, one for each failure, and a notch for each of its `checkpoints` right
 * after the tool that changed the files. One whose tool is in the part that was cut off has no place, so it is left out.
 */
export function tapeOf({ lines, cut }: Pick<LogPage, "lines" | "cut">, live: boolean, checkpoints: Checkpoint[] = []): TapeTick[] {
  const after = (line: LogLine) => checkpoints.filter((c) => c.kind === "edit" && line.kind === "tool" && c.call === line.call);
  const ticks = [
    ...(cut ? [] : notches(checkpoints.filter((c) => c.kind === "start"))),
    ...lines.flatMap((line) => [...tickOf(line), ...notches(after(line))]),
    // A session has ended when the user goes back.
    ...notches(checkpoints.filter((c) => c.kind === "before")),
  ];
  return [...ticks.slice(-MOST), ...(live ? (["now"] as const) : [])];
}

/** The tape in words. */
export function tapeText(ticks: TapeTick[]): string {
  const count = (tick: TapeTick) => ticks.filter((t) => t === tick).length;
  const tools = `${count("read")} to read, ${count("edit")} to change files, ${count("command")} commands`;
  return `Tools used lately: ${tools}, ${count("error")} failures, ${plural(count("checkpoint"), "checkpoint")}`;
}
