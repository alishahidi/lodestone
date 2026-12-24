import { readdirSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { borrowedWords } from "../../src/components/app/words";
import { appFile, has, timesShown, withoutComments } from "../support/app";

const list = "site/src/components/app/words.ts";

describe("the words that the examples borrow from the app", () => {
  it.each(borrowedWords)('"$text" is in $file', ({ text, source, file, behind = "" }) => {
    const code = appFile(file);
    if (code === null) {
      expect.fail(`The site shows "${text}", but ${file} is not there any more. Name its new file in ${list}.`);
    }
    const place = withoutComments(code);
    const start = place.indexOf(behind);
    const part = start < 0 ? "" : place.slice(start);
    const times = source === undefined ? timesShown(part, text) : Number(has(part, source));
    if (times > 1 && !behind) {
      expect.fail(`"${text}" stands ${times} times in ${file}. Give it a "source" or "behind" in ${list}.`);
    }
    if (times > 0) return;
    expect.fail(
      `The site shows "${text}", but ${file} does not have ${source ? `the code ${source}` : "this word"} any more.\n` +
        `Find the new word in ${file}, and change it in ${list} and where the site uses it.`,
    );
  });

  it("are all used on the site", () => {
    const folder = new URL("../../src/", import.meta.url);
    const code = readdirSync(folder, { recursive: true, encoding: "utf8" })
      .filter((file) => /\.(astro|ts)$/.test(file) && !file.endsWith("app/words.ts"))
      .map((file) => readFileSync(new URL(file, folder), "utf8"))
      .join("\n");
    const unused = borrowedWords.filter(({ text }) => !has(code, text)).map(({ text }) => text);
    expect(unused, `Take these words out of ${list}`).toEqual([]);
  });
});
