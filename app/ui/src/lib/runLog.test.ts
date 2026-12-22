import { expect, it } from "vitest";
import type { LogLine } from "@/bindings";
import { readable } from "./runLog";

const line = (change: Partial<LogLine>): LogLine => ({ kind: "said", nested: false, text: "", ...change });

it("shows what commands gave back, and of other tools only what failed", () => {
  const at = new Date(2026, 11, 3, 14, 41, 7).toISOString();
  const lines = readable([
    line({ at, text: "I read it first." }),
    line({ kind: "tool", tool: "Read", call: "1", text: "Rate.java" }),
    line({ kind: "output", call: "1", text: "class Rate {}" }),
    line({ kind: "tool", tool: "Bash", call: "2", text: "./gradlew test", nested: true }),
    line({ kind: "output", call: "2", text: "BUILD SUCCESSFUL" }),
    line({ kind: "error", call: "3", text: "File does not exist." }),
    line({ kind: "you", text: "Also the README." }),
  ]);
  expect(lines.map((l) => [l.time, l.kind, l.text, l.tone])).toEqual([
    ["14:41", "Claude", "I read it first.", "say"],
    ["", "Read", "Rate.java", undefined],
    ["", "Bash", "./gradlew test", "sub"],
    ["", "out", "BUILD SUCCESSFUL", undefined],
    ["", "failed", "File does not exist.", undefined],
    ["", "You", "Also the README.", "you"],
  ]);
});
