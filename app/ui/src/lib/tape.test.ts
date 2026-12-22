import { expect, it } from "vitest";
import type { LogLine } from "@/bindings";
import { aCheckpoint } from "@/test/data";
import { tapeOf, tapeText } from "./tape";

const line = (kind: LogLine["kind"], tool?: string, call?: string): LogLine => ({ kind, tool, call, nested: false, text: "" });
const log = (lines: LogLine[], cut = false) => ({ lines, cut });

it("draws one tick for each tool and failure, and the end while it runs", () => {
  const lines = [line("said"), line("tool", "Read"), line("output"), line("tool", "Write"), line("tool", "Bash"), line("error")];
  expect(tapeOf(log(lines), true)).toEqual(["read", "edit", "command", "error", "now"]);
  expect(tapeOf(log(lines), false)).toHaveLength(4);
  expect(tapeText(tapeOf(log(lines), true))).toBe(
    "Tools used lately: 1 to read, 1 to change files, 1 commands, 1 failures, 0 checkpoints",
  );
  expect(tapeOf(log(Array.from({ length: 500 }, () => line("tool", "Read"))), true)).toHaveLength(73);
});

it("draws a notch right after the tool that a checkpoint belongs to", () => {
  const lines = [line("tool", "Edit", "a"), line("tool", "Read", "b"), line("output", undefined, "a"), line("tool", "Bash", "c"), line("error", undefined, "c")];
  const kept = [
    aCheckpoint("c0", { kind: "start" }), aCheckpoint("c1", { call: "a" }), aCheckpoint("c2", { call: "c" }),
    aCheckpoint("c3", { kind: "before", call: "b" }),
  ];
  const ticks = tapeOf(log(lines), true, kept);
  expect(ticks).toEqual(["checkpoint", "edit", "checkpoint", "read", "command", "checkpoint", "error", "checkpoint", "now"]);
  expect(tapeText(ticks)).toMatch(/, 4 checkpoints$/);
});

it("leaves out what has no place in a log without its beginning, and counts notches to the limit", () => {
  const lines = Array.from({ length: 72 }, (_, i) => line("tool", "Edit", String(i)));
  const kept = [aCheckpoint("c0", { kind: "start" }), aCheckpoint("c1", { call: "gone" }), aCheckpoint("c2", { call: "71" })];
  const ticks = tapeOf(log(lines, true), true, kept);
  expect(ticks).toHaveLength(73);
  expect(ticks.filter((t) => t === "checkpoint")).toHaveLength(1);
  expect(ticks.slice(-3)).toEqual(["edit", "checkpoint", "now"]);
});
