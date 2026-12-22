import { describe, expect, it } from "vitest";
import { parseInline, parseMarkdown } from "./markdown";

describe("parseMarkdown", () => {
  it("reads the parts of a document", () => {
    const text = [
      "# Rules",
      "One line",
      "and the next.",
      "",
      "Another.",
      "- first",
      "  goes on",
      "  - inner",
      "",
      "- second",
      "",
      "1. one",
      "```bash",
      "# not a title",
      "- not a list",
      "```",
      "| Path | Holds |",
      "| --- | :-: |",
      "| `a \\| b` | x |",
      "## End ##",
    ].join("\n");
    expect(parseMarkdown(text)).toEqual([
      { kind: "heading", level: 1, text: "Rules" },
      { kind: "paragraph", text: "One line and the next." },
      { kind: "paragraph", text: "Another." },
      {
        kind: "list",
        items: [
          { depth: 0, marker: null, text: "first goes on" },
          { depth: 1, marker: null, text: "inner" },
          { depth: 0, marker: null, text: "second" },
          { depth: 0, marker: "1", text: "one" },
        ],
      },
      { kind: "code", text: "# not a title\n- not a list" },
      { kind: "table", head: ["Path", "Holds"], rows: [["`a | b`", "x"]] },
      { kind: "heading", level: 2, text: "End" },
    ]);
  });

  it("ends a list at a paragraph, and code at the end of the text", () => {
    expect(parseMarkdown("- a\n\nAfter").map((b) => b.kind)).toEqual(["list", "paragraph"]);
    expect(parseMarkdown("```\nopen")).toEqual([{ kind: "code", text: "open" }]);
    expect(parseMarkdown("")).toEqual([]);
  });
});

describe("a block of code", () => {
  it("ends only at a line of its own kind", () => {
    const parts = (...lines: string[]) => parseMarkdown(lines.join("\n")).map((b) => b.kind);
    expect(parts("```npm test```", "", "## After")).toEqual(["paragraph", "heading"]);
    expect(parts("```", "~~~", "# inside", "```", "## After")).toEqual(["code", "heading"]);
    expect(parts("````md", "```js", "x", "```", "````", "## After")).toEqual(["code", "heading"]);
    expect(parts("~~~", "x", "~~~~", "## After")).toEqual(["code", "heading"]);
  });
});

describe("parseInline", () => {
  it("reads code, bold, italic and links", () => {
    expect(parseInline("Use `a_b_c` and **never** _floats_, see [docs](https://acme.test).")).toEqual([
      { kind: "text", text: "Use " },
      { kind: "code", text: "a_b_c" },
      { kind: "text", text: " and " },
      { kind: "bold", text: "never" },
      { kind: "text", text: " " },
      { kind: "italic", text: "floats" },
      { kind: "text", text: ", see " },
      { kind: "text", text: "docs (https://acme.test)" },
      { kind: "text", text: "." },
    ]);
  });

  it("leaves names, sums and HTML alone", () => {
    for (const text of ["total_cents and rate_date", "2 * 3 * 4", "<img src=x onerror=alert(1)>"]) {
      expect(parseInline(text)).toEqual([{ kind: "text", text }]);
    }
  });
});
