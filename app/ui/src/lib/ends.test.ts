import { describe, expect, it } from "vitest";
import { withEnds, withLines } from "./ends";

describe("ends of lines", () => {
  it("changes only the lines that were typed", () => {
    expect(withEnds("a\r\nb\nc\r\nd\r\n", "a\nb\nnew\nc\nd\n")).toBe("a\r\nb\nnew\r\nc\r\nd\r\n");
    expect(withEnds("a\nb", "a\nc")).toBe("a\nc");
    expect(withEnds("a\r\nb", "a\nb\nc")).toBe("a\r\nb\r\nc");
    expect(withEnds("a\r\nb", "a")).toBe("a");
    expect(withEnds("a\r\nb\r\n", "")).toBe("");
  });

  it("puts lines in without touching the end of the file", () => {
    expect(withLines("a\nb\nc", 1, 1, ["x", "y"])).toBe("x\ny\nb\nc");
    expect(withLines("a\r\nb", 2, 2, ["x"])).toBe("a\r\nx");
    expect(withLines("a\r\nb\r\n", 1, 1, ["x"])).toBe("x\r\nb\r\n");
    expect(withLines("a\nb\n", 1, 2, [])).toBe("");
  });
});
