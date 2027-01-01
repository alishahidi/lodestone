import { expect, it } from "vitest";
import type { StepKind, StepState, WalkStep, WalkView } from "@/bindings";
import { aboutTalk, pointsOf, talksOf } from "./talk";

const step = (kind: StepKind, state: StepState, more: Partial<WalkStep> = {}): WalkStep => ({ kind, state, words: "", note: null, run_id: null, task_id: null, checks: [], files: [], commits: 0, safety: null, ...more });
const aView = (id: string, more: Partial<WalkView["walk"]> = {}): WalkView => ({
  walk: { id, project_id: "p1", request: "Do it", state: "done", steps: [], way: "normal", talk: [], created_at: 1, updated_at: 1, ...more },
  verdict: null,
  why: [],
});
const kinds = (view: WalkView) => pointsOf(view).map((p) => (p.isAside ? `(${p.kind})` : p.kind));
const merge = { from: "develop", into: "feat/login", ours: "a", commit: "b" };

it("goes into a safe copy, and comes back only when the branch has the merge", () => {
  const steps = [step("prepare", "done"), step("test", "done"), step("land", "needs_you")];
  expect(kinds(aView("a", { merge, steps, state: "needs_you" }))).toEqual(["you", "split", "(step)", "(step)", "(ask)"]);
  const landed = pointsOf(aView("a", { merge, steps: [...steps.slice(0, 2), step("land", "done")] })).at(-1);
  expect(landed).toMatchObject({ kind: "join", words: "feat/login has it now", isIn: true, isAside: false });
  const left = pointsOf(aView("a", { merge, steps: [...steps.slice(0, 2), step("land", "skipped")] })).at(-1);
  expect(left).toMatchObject({ kind: "join", isIn: false });
});

it("shows what comes later as one point, and asks how it goes on where it was stopped", () => {
  const steps = [step("prepare", "running"), step("test", "waiting"), step("land", "waiting")];
  expect(kinds(aView("a", { merge, steps, state: "running" }))).toEqual(["you", "split", "(step)", "(later)"]);
  const stopped = pointsOf(aView("a", { steps: [step("test", "waiting"), step("commit", "waiting")], state: "stopped" }));
  expect(stopped.map((p) => p.kind)).toEqual(["you", "ask", "later"]);
});

it("puts a question where it was asked, and an old one without a place at the end", () => {
  const steps = [step("answer", "done"), step("commit", "needs_you")];
  const talk = [{ question: "Old?", answer: "Yes." }, { question: "New?", answer: "No.", at: 1 }];
  const points = pointsOf(aView("a", { steps, talk, state: "needs_you" }));
  expect(points.map((p) => (p.kind === "answer" ? p.talk.question : p.kind))).toEqual(["you", "step", "New?", "ask", "Old?"]);
});

it("does not say the first question of a talk twice", () => {
  const [, answer] = pointsOf(aView("a", { talk: [{ question: "Do it", answer: "Yes.", at: 0 }] }));
  expect(answer).toMatchObject({ kind: "answer", isFirst: true });
});

it("makes one talk of the messages that belong together, and says what is most urgent in it", () => {
  const views = [aView("c", { created_at: 3, updated_at: 9 }), aView("b", { thread: "a", state: "needs_you", created_at: 2, updated_at: 5 }), aView("a", { created_at: 1, updated_at: 1 })];
  const talks = talksOf(views);
  expect(talks.map((t) => [t.id, t.first.walk.id, t.now.walk.id])).toEqual([["c", "c", "c"], ["a", "a", "b"]]);
  // The first message was deleted: what is left is still found.
  expect(talksOf(views.slice(0, 2)).map((t) => t.first.walk.id)).toEqual(["c", "b"]);
});

it("tells the next message what was said and done, the newest when it is too much", () => {
  expect(aboutTalk([])).toBeUndefined();
  const first = aView("a", { request: "Merge develop", steps: [step("test", "done", { note: "All passed." }), step("land", "needs_you", { note: "Not yet." })] });
  const next = aView("b", { request: "Is it safe?", talk: [{ question: "Is it safe?", answer: "Yes.", at: 0 }] });
  const about = aboutTalk([first, next]);
  expect(about?.label).toBe("Merge develop");
  expect(about?.text).toContain("The user: Merge develop");
  expect(about?.text).toContain("All passed.");
  expect(about?.text).not.toContain("Not yet.");
  expect(about?.text.match(/Is it safe\?/g)).toHaveLength(1);
  const long = aboutTalk([first, aView("c", { request: "Go on", talk: [{ question: "Go on", answer: `${"x".repeat(9000)}END`, at: 0 }] })]);
  expect(long!.text.length).toBeLessThan(6100);
  expect(long!.text).toMatch(/END$/);
});
