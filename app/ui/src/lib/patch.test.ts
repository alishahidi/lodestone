import { describe, expect, it } from "vitest";
import { filesOf, fits, linesIn, readPatch } from "./patch";

describe("filesOf", () => {
  it("splits a patch into files and counts their lines", () => {
    const patch = [
      "diff --git a/src/Rate.java b/src/Rate.java",
      "index 1..2 100644",
      "--- a/src/Rate.java",
      "+++ b/src/Rate.java",
      "@@ -1,2 +1,3 @@",
      " class Rate {",
      "--- a comment that looks like a head",
      "+int cents;",
      "+++ and another",
      "diff --git a/old.txt b/old.txt",
      "deleted file mode 100644",
      "--- a/old.txt",
      "+++ /dev/null",
      "@@ -1 +0,0 @@",
      "-gone",
      "",
    ].join("\n");
    const [rate, old] = filesOf(patch);
    expect(rate).toMatchObject({ path: "src/Rate.java", added: 2, removed: 1 });
    expect(rate?.lines[0]).toBe("@@ -1,2 +1,3 @@");
    expect(old).toEqual({ path: "old.txt", added: 0, removed: 1, lines: ["@@ -1 +0,0 @@", "-gone"] });
  });

  it("names files that have no lines", () => {
    const patch = "diff --git a/my logo.png b/my logo.png\nnew file mode 100644\nindex 0..1\nBinary files /dev/null and b/my logo.png differ\n";
    expect(filesOf(patch)).toEqual([
      {
        path: "my logo.png",
        added: 0,
        removed: 0,
        lines: ["new file mode 100644", "Binary files /dev/null and b/my logo.png differ"],
      },
    ]);
    expect(filesOf("")).toEqual([]);
  });
});

it("sees that a change and a text are not of the same moment", () => {
  const { lines } = readPatch({ path: "a", added: 1, removed: 1, lines: ["@@ -1,2 +1,2 @@", " one", "-two", "+2"] });
  expect(fits(lines, linesIn("one\n2\nthree\n"))).toBe(true);
  expect(fits(lines, linesIn("one\r\n2\r\n"))).toBe(true);
  expect(fits(lines, linesIn("zero\none\n2\n"))).toBe(false);
  expect(fits(lines, [])).toBe(false);
});
