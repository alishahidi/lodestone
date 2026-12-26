import { expect, it } from "vitest";
import type { Related, Understood } from "@/bindings";
import { aboutText, ownWords, wholeRequest, withPicked } from "./request";

const answer: Understood = {
  kind: "fix",
  steps: [{ step: "change", words: "Refuse an empty name", quote: "name", branch: null }],
  place: "current",
  branch: null,
  gives: "",
  question: null,
  projects: [{ name: "billing-config", changes: false, why: "It has the settings." }],
  uses: ["reviewer"],
  brief: { done_when: ["It is refused."], not_in_it: ["The old names."], assumed: [] },
};
const about = { label: "The login", text: "An earlier message: the login" };

it("gives the user's own words back out of every whole prompt", () => {
  const words = "make it better\n\nand in two parts";
  const said = [{ question: "What?", words: "The name" }, { question: null, words: "All of it" }];
  for (const whole of [
    wholeRequest(words, undefined, []),
    wholeRequest(words, answer, []),
    wholeRequest(words, { ...answer, brief: undefined }, [], about),
    wholeRequest(words, answer, said, about),
    wholeRequest(words, undefined, said),
  ]) {
    expect(ownWords(whole)).toBe(words);
  }
});

it("counts what the user chose more than what was found", () => {
  const related: Related = { project: null, others: [], branches: [], uses: [{ id: "i1", name: "release-notes", kind: "skill" }], document: null };
  const chosen = withPicked(answer, { "billing-config": false, infra: true }, related);
  expect(chosen.projects).toEqual([{ name: "infra", changes: false, why: "You chose it." }]);
  expect(chosen.uses).toEqual(["reviewer", "release-notes"]);
  expect(withPicked(answer).projects).toEqual(answer.projects);
  expect(aboutText(about, { infra: true, "billing-config": false })).toBe("An earlier message: the login\nThe user wants the project infra to be read too.\nThe user does not want the project billing-config to be used.");
  expect(aboutText(undefined)).toBe("");
});
