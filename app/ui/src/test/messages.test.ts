// @vitest-environment node
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import type { StepKind, StepState, WalkStep, WalkView } from "@/bindings";
import { intentOf } from "@/lib/intent";
import { aboutTalk } from "@/lib/talk";

// What can be said of the rough messages without a model. `scripts/try-prompts.mjs` asks the model, and costs money.
const read = (path: string) => JSON.parse(readFileSync(fileURLToPath(new URL(path, import.meta.url)), "utf8"));

interface Said { who: "user" | "claude" | "step"; text?: string; kind?: StepKind | "document"; state?: StepState; note?: string; document?: string }
interface Message {
  id: string;
  project: string;
  talk: Said[];
  words: string;
  wanted: { steps: string[]; condition: unknown; document: string | null; must_hear: string[] };
}
const { messages, projects } = read("./messages.json") as { messages: Message[]; projects: Record<string, unknown> };
const schemas = read("../../../../crates/lodestone-planner/tests/schemas.json");

/** What is not possible yet, and the part of the plan that brings it. This list may only get shorter: who solves one takes it out. */
const NOT_YET: Record<string, string> = {
  // Part d: a step that depends on what the one before found.
  "cause-small-fix": "when",
  "fa-green-commit": "when",
  "fa-otherwise-add": "when",
  "first-branch": "when",
  "if-so-move": "when",
  "infra-tags-pr": "when",
  "only-if-safe": "when",
  "tests-then-fix": "when",
  // Part f: a plain question goes the short way, and "undo that" takes the change out.
  "is-it-done": "status",
  "undo-that": "undo",
  // Part i: a document that is only for the user.
  "document-it-two": "store",
  "fa-write-it": "store",
  "plan-vue": "store",
  "write-it-down": "store",
  "write-what-exists": "store",
};

/** The talk as the app keeps it: each message with its steps and its questions. */
function viewsOf(talk: Said[]): WalkView[] {
  const views: WalkView[] = [];
  for (const said of talk) {
    if (said.who === "user") {
      const at = views.length + 1;
      views.push({ walk: { id: `w${at}`, thread: "w1", project_id: "p1", request: said.text ?? "", state: "done", steps: [], way: "normal", talk: [], created_at: at, updated_at: at }, verdict: null, why: [] });
      continue;
    }
    const walk = views.at(-1)!.walk;
    if (said.who === "claude") {
      walk.talk.push({ question: walk.request, answer: said.text ?? "", at: walk.steps.length });
      continue;
    }
    const step: WalkStep = { kind: said.kind === "document" ? "change" : said.kind!, state: said.state!, words: "", note: said.note ?? null, run_id: null, task_id: `t${walk.steps.length}`, checks: [], files: [], commits: 0, safety: null, document: said.document ?? null };
    walk.steps.push(step);
    if (step.state === "needs_you") walk.state = "needs_you";
  }
  return views;
}

const asked = schemas.understood.$defs?.Asked ?? schemas.understood.properties.steps.items;
const stepNames: string[] = (asked.properties.step.oneOf ?? [asked.properties.step]).flatMap((s: { enum: string[] }) => s.enum);
/** Brakes that a step has without words for it: a merge with conflicts stops, and a change that fails its checks stays out. */
const HAS_BRAKES = ["merge-if-clean", "upgrade-or-leave"];

/** What the app has no form for. Empty when the message can be done as it is wanted. */
function missing({ id, words, wanted }: Message): string[] {
  const shortcut = intentOf(words).intent;
  return [
    ...wanted.steps.filter((step) => step !== "document" && step !== shortcut && !stepNames.includes(step)),
    ...(wanted.condition && !HAS_BRAKES.includes(id) && !("when" in asked.properties) ? ["when"] : []),
    ...(wanted.document === "store" && !("where" in schemas.understood.properties.document.properties) ? ["store"] : []),
  ];
}

it("has messages that can be used", () => {
  expect(new Set(messages.map((m) => m.id)).size).toBe(messages.length);
  for (const { id, project, talk, wanted } of messages) {
    expect(Object.keys(projects), id).toContain(project);
    const all = talk.map((s) => `${s.text ?? ""} ${s.note ?? ""} ${s.document ?? ""}`).join("\n");
    for (const words of wanted.must_hear) expect(all, id).toContain(words);
  }
});

describe("the next message hears what it is about", () => {
  it.each(messages.filter((m) => m.wanted.must_hear.length > 0).map((m) => [m.id, m] as const))("%s", (_, { talk, wanted }) => {
    const heard = aboutTalk(viewsOf(talk))?.text ?? "";
    for (const words of wanted.must_hear) expect(heard).toContain(words);
  });
});

it("takes no message for something that it is not", () => {
  for (const { id, words, wanted } of messages) expect(["work", wanted.steps[0]], id).toContain(intentOf(words).intent);
});

it("can do every message, but for those that still wait for their part", () => {
  const open = messages.flatMap((m) => (missing(m).length > 0 ? [[m.id, missing(m).join(", ")]] : []));
  expect(Object.fromEntries(open)).toEqual(NOT_YET);
});
