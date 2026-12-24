import { expect, it } from "vitest";
import { emptyTask } from "@/lib/roadmap";
import { onto } from "./taskEdits";

it("puts what was typed on the newest task, and says what changed on both sides", () => {
  const from = { ...emptyTask, title: "Old", description: "Old words" };
  const typed = { from, task: { ...from, title: "Typed" } };
  const newer = { ...from, id: "T9", description: "Newer words" };
  expect(onto(typed, newer)).toEqual({ task: { ...newer, title: "Typed" }, both: [] });
  expect(onto(typed, { ...newer, title: "Newer" }).both).toEqual(["title"]);
});
