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

it("tells what a session found, also when its step needs the user, failed or was left out", () => {
  const found = "The task needs you. Nothing was changed. Claude Code said: It is on feat/gateway-check, and not merged.";
  for (const state of ["needs_you", "failed", "skipped"] as const) {
    for (const kind of ["answer", "change", "safe"] as const) {
      const text = aboutTalk([aView("a", { state: "needs_you", steps: [step(kind, state, { note: found, task_id: "t1" })] })])?.text;
      expect(text, `${kind} ${state}`).toContain("It is on feat/gateway-check, and not merged.");
      // The next session must not read a failure.
      expect(text, `${kind} ${state}`).not.toMatch(/needs you|Nothing was changed/);
    }
  }
  // These only wait for a click, or nobody spoke.
  for (const kind of ["land", "push", "commit", "pull_request", "plan"] as const) expect(aboutTalk([aView("a", { steps: [step(kind, "needs_you", { note: "Not yet." })] })])?.text).not.toContain("Not yet.");
  expect(aboutTalk([aView("a", { steps: [step("change", "needs_you", { note: "Lodestone needs your trust." })] })])?.text).not.toContain("trust");
});

it("tells it in the order in which it was said, and that the newer one counts", () => {
  const steps = [step("answer", "done", { note: "I cannot say.", task_id: "t1" }), step("change", "needs_you", { note: "The task needs you. Claude Code said: Found it.", task_id: "t2" })];
  const talk = [{ question: "Why?", answer: "No access.", at: 0 }, { question: "Where?", answer: "On a branch.", at: 1 }];
  const text = aboutTalk([aView("a", { steps, talk })])!.text;
  // What was asked while the change waited is newer than what the change found.
  const places = ["Why?", "No access.", "I cannot say.", "Found it.", "Where?", "On a branch."].map((words) => text.indexOf(words));
  expect(places).toEqual(places.toSorted((a, b) => a - b));
  expect(places).not.toContain(-1);
  expect(text).toContain("the newer one counts");
});

it("keeps the first message and the newest finding of a long talk, and cuts the middle with a sign", () => {
  const long = (name: string, length: number) => `${name} begins. ${"x".repeat(length)} ${name} ends.`;
  const first = aView("a", { request: "Is the gateway check implemented?", steps: [step("answer", "done", { note: long("Old", 7000), task_id: "t1" })] });
  const found = aView("b", { request: "Look again", steps: [step("change", "needs_you", { note: "The task needs you. Nothing was changed. Claude Code said: It is on feat/gateway-check.", task_id: "t2" })] });
  const silent = aView("c", { request: long("Later", 7000), state: "stopped" });
  const text = aboutTalk([first, found, silent])!.text;
  expect(text.length).toBeLessThan(6200);
  expect(text).toContain("The user: Is the gateway check implemented?");
  expect(text).toContain("It is on feat/gateway-check.");
  expect(text).toContain("[…]");
  // One that is too long itself keeps its begin and its end.
  const one = aboutTalk([aView("a", { request: long("Request", 9000), talk: [{ question: "Why?", answer: long("Answer", 9000), at: 0 }] })])!.text;
  expect(one.length).toBeLessThan(6200);
  for (const words of ["Request begins.", "Answer begins.", "Answer ends."]) expect(one).toContain(words);
});

it("says that a change was taken out again, in the line and to the next message", () => {
  const view = aView("a", { steps: [step("change", "done", { note: "The total is right.", task_id: "t1" })] });
  expect(pointsOf(view).at(-1)).toMatchObject({ kind: "join", words: "It is in your folder, not committed", isIn: true });
  const facts = { takenOut: new Set(["t1"]), plan: null };
  expect(pointsOf(view, facts).at(-1)).toMatchObject({ kind: "join", words: "You took it out again. It is not in your folder.", isIn: false });
  expect(aboutTalk([view], facts.takenOut)?.text).toContain("The user took this change out of the folder again.");
  expect(aboutTalk([view])?.text).not.toContain("took this change out");
});

it("says that the tasks of an approved plan run, only while they do", () => {
  const note = "You approved it. Its tasks are on the Board.";
  const view = aView("a", { request: "Build a portal", steps: [step("plan", "done", { note })] });
  const noteOf = (plan: string | null) => pointsOf(view, { takenOut: new Set(), plan }).flatMap((p) => (p.kind === "step" ? [p.step.note] : []));
  expect(noteOf("Build a portal")).toEqual(["You approved it. Its tasks run now."]);
  expect(noteOf("Another request")).toEqual([note]);
  expect(noteOf(null)).toEqual([note]);
});

it("says that a step was left out, so that its old note is no success", () => {
  const note = "The task needs you. The work passed every check. Your folder has another branch. It comes there by itself then.";
  const text = (kind: StepKind, more: Partial<WalkStep> = {}) => aboutTalk([aView("a", { steps: [step(kind, "skipped", more)] })])!.text;
  const told = text("change", { note, task_id: "t1" });
  expect(told.indexOf("The user left this out. It is not in the folder.")).toBeGreaterThan(told.indexOf("The work passed every check."));
  // One that never began was left out too.
  expect(text("change")).toContain("The user left this out. It is not in the folder.");
  expect(text("answer")).toMatch(/Answer: The user left this out\.$/);
  expect(text("push")).not.toContain("left this out");
});

it.each([
  "It was stopped.",
  "You work on the task by hand.",
  "The task needs you. The work passed every check. It comes there by itself then.",
  "The task needs you. The work is done, without checks. It comes there by itself then.",
  "The answer is above. Shall this change still be made?",
])("does not take a note that only waits for a finding: %s", (note) => {
  const real = aView("a", { steps: [step("answer", "done", { note: `It is on feat/gateway-check. ${"y".repeat(2000)}`, task_id: "t1" })] });
  const waits = aView("b", { request: `Go on. ${"x".repeat(9000)}`, state: "needs_you", steps: [step("change", "needs_you", { note, task_id: "t2" })] });
  expect(aboutTalk([real, waits])!.text).toContain("It is on feat/gateway-check.");
});

it("takes the reason of a task that failed for a finding", () => {
  const failed = aView("a", { steps: [step("change", "needs_you", { note: `The task needs you. mvn test ended with 1. ${"y".repeat(2000)}`, task_id: "t1" })] });
  const later = aView("b", { request: `Go on. ${"x".repeat(9000)}` });
  expect(aboutTalk([failed, later])!.text).toContain("mvn test ended with 1.");
});
