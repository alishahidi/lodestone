import type { Asked, FileSort, StepKind, Understood, Verdict, WalkState, WalkStep, WalkView } from "@/bindings";
import type { Status } from "@/components/Status";
import { plural } from "./format";
import { ownWords } from "./request";

/** What a step is called, in a few words. */
export const stepNames: Record<StepKind, string> = {
  prepare: "Prepare the merge",
  changes: "What changes",
  fits: "Does it fit the linked projects",
  safe: "What can go wrong",
  test: "Test it",
  land: "Merge it",
  answer: "Answer",
  change: "Change the files",
  plan: "Write a plan",
  document: "Write the document",
  commit: "Commit",
  push: "Push",
  pull_request: "Pull request",
};

/** What a step does, before it began. */
export const stepNotes: Record<StepKind, string> = {
  prepare: "In a copy. Your branch and your files stay as they are.",
  changes: "Git counts the commits and files.",
  fits: "Rules compare settings and routes. Only names are read, and never a value.",
  safe: "Claude Code reads the result and says what to look at.",
  test: "Your project's own commands run on the result.",
  land: "Only when nothing speaks against it. It can be undone.",
  answer: "One session reads and answers. No file is changed.",
  change: "One session does it, with your checks.",
  plan: "Nothing starts before you approve it.",
  document: "One session writes it with what the other steps found.",
  commit: "You look at it and commit.",
  push: "You click when you want it.",
  pull_request: "You click when you want it.",
};

/** The words of a session out of a note, without what Lodestone puts before them when its task did not end well. */
export const saidBy = (note: string | null | undefined) => (note ?? "").trim().replace(/^(The task needs you\.\s*)?(Nothing was changed\.\s*)?(Claude Code said:\s*)?/, "");

/** The glyph of each state of a step. A test that failed is over, but not well. */
export function stepStatus(step: WalkStep): Status {
  const glyphs = { waiting: "todo", running: "in_progress", needs_you: "needs_human", done: "done", failed: "failed", skipped: "skipped" } as const;
  return glyphs[step.state];
}

export const walkStatus: Record<WalkState, { status: Status; word: string }> = {
  running: { status: "in_progress", word: "working" },
  needs_you: { status: "needs_human", word: "needs you" },
  stopped: { status: "paused", word: "stopped" },
  done: { status: "done", word: "done" },
};

export const verdictWords: Record<Verdict, { status: Status; title: string }> = {
  ready: { status: "done", title: "Ready" },
  look: { status: "needs_human", title: "Look at this first" },
  not_ready: { status: "failed", title: "Not ready" },
};

/** The groups of files that a merge changes, those that need a look first. */
export const sortNames: [FileSort, string][] = [
  ["migration", "Database migrations"],
  ["config", "Settings"],
  ["dependencies", "Libraries"],
  ["code", "Code"],
  ["test", "Tests"],
  ["text", "Texts"],
];

/** The page of a request. */
export const requestPath = ({ walk }: WalkView) => `/p/${walk.project_id}/request/${walk.id}`;

/** The first line of a request, as its title. */
export const titleOf = (request: string) => ownWords(request).split("\n").map((l) => l.trim()).find(Boolean) ?? "A request";

/** Whether it is only a talk: nothing was asked to be done. */
export const isTalk = ({ walk }: WalkView) => walk.steps.length === 0;

/** How far a request is, in a few words. */
export function progressOf({ walk }: WalkView): string {
  const at = walk.steps.findIndex((s) => s.state === "running" || s.state === "needs_you" || s.state === "waiting");
  if (at < 0) return plural(walk.steps.length, "step");
  return `Step ${at + 1} of ${walk.steps.length}: ${stepNames[walk.steps[at]!.kind]}`;
}

/** Git steps that only the user does. Alone they need no page of their own. */
const isUsers = ({ step }: Asked) => step === "commit" || step === "push" || step === "pull_request";

/** Whether a task does the step. */
export const hasTask = ({ kind }: Pick<WalkStep, "kind">) => kind === "change" || kind === "document" || kind === "answer";

/** Whether one branch gets another one. */
export const hasMerge = ({ steps }: Understood) => steps.some((s) => s.step === "get" || s.step === "merge");

/** Whether Lodestone works through the steps of an answer by itself. One change, or one step of git, has its own button. */
export function isWalk({ steps, question, document }: Understood): boolean {
  if (document && !(question && steps.length === 0)) return true;
  if (steps.length === 0) return false;
  if (steps.some((s) => s.step === "get" || s.step === "merge" || s.step === "test")) return true;
  return steps.length > 1 && !steps.every(isUsers);
}

/** Whether a request stands at a step of its merge: between its beginning and its end. */
export function isInMerge({ steps }: Pick<WalkView["walk"], "steps">): boolean {
  const at = steps.findIndex((s) => s.state !== "done" && s.state !== "skipped");
  const find = (kind: string) => steps.findIndex((s) => s.kind === kind);
  return at >= 0 && find("prepare") >= 0 && at >= find("prepare") && at <= find("land");
}
