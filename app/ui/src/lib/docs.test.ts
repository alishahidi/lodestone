import { expect, it } from "vitest";
import { allLayouts, fileName, layouts, problemsOf, STYLE, toHtml, withTitle, writeRequest } from "./docs";

const file = (path: string, title = path) => ({ path, title, changed_at: null });

it("finds what a reader would stumble over", () => {
  const files = [file("docs/a.md"), file("README.md")];
  const good = "# Pay\n\nSee [the start](../README.md#top) and [a page](https://acme.example/x.md).\n\n## More\n\n`[not a hint]`\n";
  expect(problemsOf("docs/a.md", good, files)).toEqual([]);
  expect(problemsOf("docs/a.md", "Text\n\n[gone](b.md)\n", files)).toEqual(["It does not begin with a title.", "The link to b.md leads nowhere."]);
  expect(problemsOf("docs/a.md", "# A\n\n### Deep\n", files)).toEqual(['"Deep" is too deep for the heading above it.']);
  // A link that cannot be read is no reason to fail.
  expect(problemsOf("docs/a.md", "# A\n\n[x](%E0%A4%A.md)\n", files)).toHaveLength(1);
});

it("says that a new document still has to be filled in, for every layout", () => {
  for (const l of layouts.filter((one) => one.id !== "empty")) {
    expect(problemsOf("docs/a.md", withTitle(l.text, "Pay"), []).join()).toMatch(/places are not filled in/);
  }
  expect(problemsOf("docs/a.md", withTitle(layouts.at(-1)!.text, "Pay $& more"), [])).toEqual([]);
});

it("makes a web page in which the text stays text", () => {
  const html = toHtml("<b>", "# A <script>alert(1)</script>\n\n**bold** `a<b`\n\n1. one\n");
  expect(html).not.toContain("<script>");
  expect(html).toContain("<strong>bold</strong> <code>a&lt;b</code>");
  expect(html).toContain('data-n="1."');
});

it("names files in every language, and puts the project's own layouts first", () => {
  expect(fileName("How to pay?")).toBe("how-to-pay.md");
  expect(fileName("راهنمای پرداخت")).toBe("راهنمای-پرداخت.md");
  expect(fileName("???")).toBe("document.md");
  const all = allLayouts([file(STYLE), file(".lodestone/layouts/x.md", "[Our guide]")]);
  expect(all[0]).toMatchObject({ name: "Our guide", path: ".lodestone/layouts/x.md" });
  expect(all).toHaveLength(layouts.length + 1);
});

it("asks for several documents at once, by one layout", () => {
  const said = writeRequest({ titles: ["Pay", "Refund"], folder: "docs/guides", layout: "# [Guide]", about: "", hasRules: true });
  expect(said.split("\n")[0]).toBe("Write 2 documents in docs/guides");
  expect(said).toContain("- docs/guides/refund.md: Refund");
  expect(said).toContain(STYLE);
});

it("cuts a long name between letters, and not inside one", () => {
  // Some letters count twice. Half of one is no name that a disk or Rust takes.
  expect(fileName(`a${"𐀀".repeat(70)}`)).toBe(`a${"𐀀".repeat(59)}.md`);
  expect(fileName(`${"a".repeat(59)} b`)).toBe(`${"a".repeat(59)}.md`);
});
