import { describe, expect, it } from "vitest";
import { diffLines } from "./diff";

describe("diffLines", () => {
  it("shows the changes under their heading, with the lines around them", () => {
    const before = "# PRD\n\n## In scope\n- Currency\n- Live rates\n- Totals\n\n\n\n## Out of scope\n- Refunds";
    const after = "# PRD\n\n## In scope\n- Currency\n- Daily rates\n- Totals\n\n\n\n## Out of scope\n- Refunds\n- Old invoices";
    expect(diffLines(before, after)).toEqual([
      "@@ In scope @@",
      " ## In scope",
      " - Currency",
      "-- Live rates",
      "+- Daily rates",
      " - Totals",
      " ",
      "@@ Out of scope @@",
      " ## Out of scope",
      " - Refunds",
      "+- Old invoices",
    ]);
  });

  it("is empty for the same text, and names the line where there is no heading", () => {
    expect(diffLines("a\nb", "a\nb")).toEqual([]);
    expect(diffLines("a\nb\nc\nd", "a\nb\nc\ne", 0)).toEqual(["@@ Line 4 @@", "-d", "+e"]);
  });

  it("keeps lines that moved apart, and copes with very long texts", () => {
    expect(diffLines("a\nb\nc", "x\nb\ny", 0)).toEqual(["@@ Line 1 @@", "-a", "+x", "@@ Line 3 @@", "-c", "+y"]);
    const long = (word: string) => Array.from({ length: 3000 }, (_, i) => `${word}${i}`).join("\n");
    expect(diffLines(long("a"), long("b"))).toHaveLength(6001);
  });
});
