import { describe, expect, it } from "vitest";
import { facts, languages } from "../../src/content/facts";
import { appFile } from "../support/app";

const list = "site/src/content/facts.ts";

describe("the facts that the page tells", () => {
  it.each(Object.entries(facts))("%s is what the app has", (name, { value, file, finds }) => {
    const found = finds.exec(appFile(file) ?? "")?.[1];
    if (found === undefined) {
      expect.fail(`"${name}" cannot be found in ${file} any more. Change "file" or "finds" in ${list}.`);
    }
    expect(found, `The page says ${value} for "${name}", but ${file} says ${found}. Change it in ${list}`).toBe(value);
  });

  it("the languages are those whose commands the app finds", () => {
    const file = "crates/lodestone-orchestrator/src/detect.rs";
    const source = appFile(file) ?? "";
    const finders = /const FINDERS: \[Finder; \d+\] = \[([^\]]*)\]/.exec(source)?.[1];
    if (!finders) expect.fail(`The list FINDERS is not in ${file} any more. Change this test and ${list}.`);
    const inApp = [...finders.matchAll(/^\s*(?:\|[^|]*\|\s*)?(\w+)/gm)].map(([, name = ""]) => name);
    const onPage = [...new Set(languages.flatMap((language) => language.finders))];
    expect(onPage.toSorted(), `The languages in ${list} are not those of ${file}`).toEqual(inApp.toSorted());
  });
});
