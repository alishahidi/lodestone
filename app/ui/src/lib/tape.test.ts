import { expect, it } from "vitest";
import type { LogLine } from "@/bindings";
import { tapeOf, tapeText } from "./tape";

const line = (kind: LogLine["kind"], tool?: string): LogLine => ({ kind, tool, nested: false, text: "" });

it("draws one tick for each tool and failure, and the end while it runs", () => {
  const lines = [line("said"), line("tool", "Read"), line("output"), line("tool", "Write"), line("tool", "Bash"), line("error")];
  expect(tapeOf(lines, true)).toEqual(["read", "edit", "command", "error", "now"]);
  expect(tapeOf(lines, false)).toHaveLength(4);
  expect(tapeText(tapeOf(lines, true))).toBe("Tools used lately: 1 to read, 1 to change files, 1 commands, 1 failures");
  expect(tapeOf(Array.from({ length: 500 }, () => line("tool", "Read")), true)).toHaveLength(73);
});
