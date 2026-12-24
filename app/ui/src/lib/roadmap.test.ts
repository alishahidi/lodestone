import { expect, it } from "vitest";
import type { Roadmap } from "@/bindings";
import { emptyTask, movedTask, newTask, withoutTask, withTask } from "./roadmap";

const task = (id: string, depends_on: string[] = []) => ({ ...emptyTask, id, depends_on });
const plan: Roadmap = {
  token_estimate: 0,
  milestones: [
    { title: "One", goal: "g", token_estimate: 0, tasks: [task("T1"), task("T2", ["T1"])] },
    { title: "Two", goal: "g", token_estimate: 0, tasks: [task("T3", ["T1", "T2"])] },
  ],
};
const ids = (r: Roadmap) => r.milestones.map((m) => m.tasks.map((t) => t.id));

it("adds, changes, moves and deletes the tasks of a plan", () => {
  const added = withTask(plan, 1, { ...newTask(plan), title: "Mine" });
  expect(ids(added)).toEqual([["T1", "T2"], ["T3", "T4"]]);
  expect(withTask(plan, 0, { ...task("T3"), title: "Other" }).milestones[1]?.tasks[0]?.title).toBe("Other");
  expect(ids(movedTask(plan, "T2", -1))).toEqual([["T2", "T1"], ["T3"]]);
  expect(ids(movedTask(plan, "T2", 1))).toEqual(ids(plan));
  const less = withoutTask(plan, "T2");
  expect(less.milestones[1]?.tasks[0]?.depends_on).toEqual(["T1"]);
  expect(ids(withoutTask(plan, "T3"))).toEqual([["T1", "T2"]]);
});
