import * as fc from "fast-check";
import { expect, it } from "vitest";
import type { Understood } from "@/bindings";
import { pieces } from "./codeColors";
import { signedLines } from "./diff";
import { fileName, toHtml } from "./docs";
import { treeOf, type Folder } from "./fileTree";
import { intentOf, slashes } from "./intent";
import { filesOf, fits, linesIn, readPatch, withGaps } from "./patch";
import { ownWords, wholeRequest } from "./request";

/*
 * Made-up input where strange text can do harm: words of a request, names, patches, and text that becomes a web page. Each rule holds
 * for every input, and a failure names the smallest one. `assert` ends later, so each test returns it. Secrets are found in Rust, which these tests cannot reach.
 */

/** Words as people write them, with the pieces that the rules look for. */
const words = fc.array(fc.oneof(fc.constantFrom("/plan", "/status", "stop", "BIL-12", "merge", "سلام", "قانون", "\u200c", "\u202e", "\n", "\n\n", "@", "#", "```", "«", "ي"), fc.string({ unit: "grapheme" })), { maxLength: 12 }).map((all) => all.join(" "));

it("reads any message, and loses no word of it", () => {
  return fc.assert(
    fc.property(words, (text) => {
      const meant = intentOf(text);
      const command = slashes.find(({ word }) => text.trim().toLowerCase().startsWith(`/${word}`));
      if (meant.words !== text.trim()) expect(command).toBeDefined();
      expect(text).toContain(meant.words);
      // Nothing that changes something is taken for sure from a guess.
      if (meant.isSure && !command) expect(meant.intent).toBe("talk");
    }),
  );
});

it("finds the user's own words again in what the work gets", () => {
  const point = fc.stringMatching(/^[a-z ]{1,20}$/);
  const answer = fc.record({ done_when: fc.array(point, { maxLength: 2 }), not_in_it: fc.array(point, { maxLength: 2 }), assumed: fc.array(point, { maxLength: 2 }) }).map((brief) => ({ steps: [{ step: "change", words: "Change it" }], brief, uses: ["tests"] }) as unknown as Understood);
  const said = fc.array(fc.record({ question: fc.option(point), words: point }), { maxLength: 2 });
  return fc.assert(
    fc.property(words, answer, said, (text, understood, more) => {
      fc.pre(text.trim() !== "");
      expect(ownWords(wholeRequest(text, understood, more, { label: "a", text: "b" })).trim()).toBe(text.trim());
    }),
  );
});

/** Lines that look like parts of a patch themselves, which is where a reader of patches goes wrong. */
const line = fc.oneof(fc.constantFrom("", "a", "b", "-- a/x", "++ b/x", "@@ -1 +1 @@", "diff --git a/x b/x", "\\ No newline at end of file", "\r"), fc.string().map((s) => s.replace(/\n/g, "")));
const text = fc.array(line, { maxLength: 12 });

it("keeps every line of both texts in a comparison", () => {
  return fc.assert(
    fc.property(text, text, (before, after) => {
      const lines = signedLines(before, after);
      const side = (other: string) => lines.filter((l) => !l.startsWith(other)).map((l) => l.slice(1));
      expect(side("+")).toEqual(before);
      expect(side("-")).toEqual(after);
    }),
  );
});

it("reads any change of a file back from its patch, with the right numbers", () => {
  return fc.assert(
    fc.property(text, text, fc.stringMatching(/^[a-zA-Z0-9 ._\-آ-ی]{1,20}$/), (before, after, name) => {
      const body = signedLines(before, after);
      fc.pre(body.some((l) => !l.startsWith(" ")));
      const from = (lines: string[]) => `${lines.length === 0 ? 0 : 1},${lines.length}`;
      const tab = name.includes(" ") ? "\t" : "";
      const patch = [`diff --git a/${name} b/${name}`, `--- a/${name}${tab}`, `+++ b/${name}${tab}`, `@@ -${from(before)} +${from(after)} @@`, ...body, ""].join("\n");
      const files = filesOf(patch);
      expect(files.map((f) => f.path)).toEqual([name]);
      const { lines } = readPatch(files[0]!);
      expect(lines.filter((l) => l.old !== null).map((l) => l.text)).toEqual(before);
      expect(lines.filter((l) => l.now !== null).map((l) => l.text)).toEqual(after);
      expect(fits(lines, after)).toBe(true);
      const shown = withGaps(lines, after, () => true).flatMap((s) => ("line" in s && s.line.now !== null ? [s.line.text] : []));
      expect(shown).toEqual(after);
    }),
  );
});

it("fails on no patch, whatever stands in it", () => {
  const part = fc.oneof(line, fc.constantFrom("--- /dev/null", "+++ b/", "@@ -0,0 +1,3 @@", "@@ -99999999999999999999 +x @@", "Binary files differ"));
  return fc.assert(fc.property(fc.array(part).map((all) => all.join("\n")), (patch) => void filesOf(patch).forEach((file) => withGaps(readPatch(file).lines, linesIn(patch), () => false))));
});

it("has every file in the tree once, whatever it is called", () => {
  const path = fc.array(fc.oneof(fc.constantFrom("__proto__", "constructor", "..", " ", "a", "src"), fc.stringMatching(/^[^/]{1,8}$/)), { minLength: 1, maxLength: 5 }).map((parts) => parts.join("/"));
  const inside = (folder: Folder): string[] => [...folder.files, ...folder.folders.flatMap(inside)];
  return fc.assert(fc.property(fc.uniqueArray(path), (paths) => void expect(inside(treeOf(paths)).sort()).toEqual([...paths].sort())));
});

it("makes a name of a file that stays in its folder", () => {
  return fc.assert(fc.property(words, (title) => void expect(fileName(title)).toMatch(/^[\p{L}\p{N}][\p{L}\p{N}-]*\.md$/u)));
});

it("colours a line of code without changing it", () => {
  return fc.assert(fc.property(fc.string({ maxLength: 1200 }), (code) => void expect(pieces(code).map((p) => p.text).join("")).toBe(code)));
});

it("never lets a document become code of the page", () => {
  const bad = fc.constantFrom("<script>alert(1)</script>", "<img src=x onerror=alert(1)>", "](javascript:alert(1))", '" onclick="x', "|", "\n|-|\n", "```", "`", "**", "# ", "1. ", "\n");
  return fc.assert(
    fc.property(fc.string(), fc.array(fc.oneof(bad, fc.string())).map((all) => all.join("")), (title, body) => {
      const page = new DOMParser().parseFromString(toHtml(title, body), "text/html");
      expect(page.querySelectorAll("script, img, iframe, a, svg, object, base, form")).toHaveLength(0);
      for (const element of page.body.querySelectorAll("*")) for (const { name } of element.attributes) expect(["dir", "style", "data-n"]).toContain(name);
    }),
  );
});
