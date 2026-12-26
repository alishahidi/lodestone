import { expect, it } from "vitest";
import type { AskedStep, StepKind, StepState, Understood, WalkView } from "@/bindings";
import { isWalk, progressOf, titleOf } from "./walks";

const asked = (...steps: AskedStep[]): Understood => ({ kind: "feature", steps: steps.map((step) => ({ step, words: "", quote: "", branch: null })), place: "current", branch: null, gives: "", question: null });

it("works by itself through merges, tests and several steps", () => {
  expect(isWalk(asked("get"))).toBe(true);
  expect(isWalk(asked("test"))).toBe(true);
  expect(isWalk(asked("change", "push"))).toBe(true);
  // One change is a task, and git steps of the user have their own buttons.
  expect(isWalk(asked("change"))).toBe(false);
  expect(isWalk(asked("commit", "push"))).toBe(false);
  expect(isWalk(asked())).toBe(false);
});

it("says how far a request is", () => {
  const step = (kind: StepKind, state: StepState) => ({ kind, state, words: "", note: null, run_id: null, task_id: null, checks: [], files: [], commits: 0, safety: null });
  const view = (...states: StepState[]): WalkView => ({
    verdict: null, why: [],
    walk: { id: "w", project_id: "p", request: "\n Merge it \nplease", state: "running", steps: states.map((s, i) => step(i === 0 ? "prepare" : "land", s)), merge: null, way: "normal", branch: null, talk: [], created_at: 0, updated_at: 0 },
  });
  expect(progressOf(view("done", "needs_you"))).toBe("Step 2 of 2: Merge it");
  expect(progressOf(view("done", "skipped"))).toBe("2 steps");
  expect(titleOf(view().walk.request)).toBe("Merge it");
});
