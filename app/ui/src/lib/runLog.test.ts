import { describe, expect, it } from "vitest";
import type { LogLine } from "@/bindings";
import { readable, told } from "./runLog";

const line = (change: Partial<LogLine>): LogLine => ({ kind: "said", parent: null, text: "", ...change });

it("shows what commands gave back, and of other tools only what failed", () => {
  const at = new Date(2026, 11, 3, 14, 41, 7).toISOString();
  const lines = readable([
    line({ at, text: "I read it first." }),
    line({ kind: "tool", tool: "Read", call: "1", text: "Rate.java" }),
    line({ kind: "output", call: "1", text: "class Rate {}" }),
    line({ kind: "tool", tool: "Bash", call: "2", text: "./gradlew test", parent: "9" }),
    line({ kind: "output", call: "2", text: "BUILD SUCCESSFUL", parent: "9" }),
    line({ kind: "error", call: "3", text: "File does not exist." }),
    line({ kind: "you", text: "Also the README." }),
  ]);
  expect(lines.map((l) => [l.time, l.kind, l.text, l.tone])).toEqual([
    ["14:41", "Claude", "I read it first.", "say"],
    ["", "Read", "Rate.java", undefined],
    ["", "Bash", "./gradlew test", "sub"],
    ["", "out", "BUILD SUCCESSFUL", "sub"],
    ["", "failed", "File does not exist.", undefined],
    ["", "You", "Also the README.", "you"],
  ]);
});

describe("lines of subagents", () => {
  const tool = (call: string, name: string, parent: string | null = null) => line({ kind: "tool", tool: name, call, parent, text: call });
  const said = (text: string, parent: string | null = null) => line({ text, parent });
  const texts = (lines: LogLine[]) => readable(lines).map((l) => `${l.tone === "sub" ? "  " : ""}${l.text}`);

  it("stand below the line that started them, also when two work at once", () => {
    const lines = [
      said("begin"), tool("A", "Agent"), tool("B", "Agent"), tool("a1", "Read", "A"), tool("b1", "Read", "B"), said("main goes on"),
      said("a2", "A"), line({ kind: "error", call: "b1", parent: "B", text: "b2" }), tool("a3", "Edit", "A"),
      line({ kind: "output", call: "A", text: "A is done" }),
    ];
    expect(texts(lines)).toEqual(["begin", "A", "  a1", "  a2", "  a3", "B", "  b1", "  b2", "main goes on", "A is done"]);
  });

  it("stay together when the line that started them is cut off, or below a subagent of a subagent", () => {
    const cut = [said("a1", "A"), said("b1", "B"), said("main"), said("a2", "A"), said("b2", "B")];
    expect(texts(cut)).toEqual(["  a1", "  a2", "  b1", "  b2", "main"]);
    const deep = [tool("A", "Agent"), tool("C", "Agent", "A"), said("a2", "A"), said("c1", "C")];
    expect(texts(deep)).toEqual(["A", "  C", "  c1", "  a2"]);
  });

  it("keep their ids when a line comes between, and when older ones are dropped", () => {
    const lines = [tool("A", "Agent"), tool("B", "Agent"), said("b1", "B")];
    const ids = (all: LogLine[], dropped = 0) => Object.fromEntries(readable(all, dropped).map((l) => [l.text, l.id]));
    const before = ids(lines);
    expect(ids([...lines, said("a1", "A")])).toMatchObject(before);
    expect(ids(lines.slice(1), 1)).toEqual({ B: before.B, b1: before.b1 });
  });
});

it("says what a tool does in words", () => {
  expect(told({ kind: "Read", text: "Rate.java" })).toBe("Reads Rate.java");
  expect(told({ kind: "Claude", text: "I look first." })).toBe("I look first.");
  expect(told({ kind: "StructuredOutput", text: "{}" })).toBe("Hands in its answer");
  expect(told({ kind: "failed", text: "No such file" })).toBe("It did not work: No such file");
  expect(told({ kind: "mcp__x__y", text: "" })).toBe("Uses mcp__x__y");
});
