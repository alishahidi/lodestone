import type { WalkStep, WalkTalk, WalkView } from "@/bindings";
import type { About } from "@/stores/box";
import { ownWords } from "./request";
import { hasTask, stepNames, titleOf } from "./walks";

/** One point of the line of a talk. `isAside` stands beside the line, where the safe copy is. */
export type Point = { key: string; view: WalkView; isAside: boolean } & (
  /** What the user said. */
  | { kind: "you" }
  /** The line leaves the user's own branch or folder. */
  | { kind: "split"; words: string }
  /** It comes back, or the copy is put away. */
  | { kind: "join"; words: string; isIn: boolean }
  /** Something that is done, or that goes on. */
  | { kind: "step"; step: WalkStep; at: number }
  /** It goes on only when the user says something. */
  | { kind: "ask"; step: WalkStep; at: number }
  /** What comes after it. */
  | { kind: "later"; steps: WalkStep[] }
  /** A question, and its answer. The first question of a talk is the message itself. */
  | { kind: "answer"; talk: WalkTalk; isFirst: boolean; number: number }
);

/** What is left out of a union, for each of its parts. */
type Without<T, K extends PropertyKey> = T extends unknown ? Omit<T, K> : never;

/** What one message became, in the order in which it happened. */
export function pointsOf(view: WalkView): Point[] {
  const { walk } = view;
  const points: Point[] = [];
  let isAside = false;
  const put = (key: string, point: Without<Point, "key" | "view" | "isAside">) => points.push({ ...point, key: `${walk.id} ${key}`, view, isAside } as Point);
  const answers = walk.talk.map((talk, number) => ({ talk, number, isFirst: number === 0 && walk.steps.length === 0 && talk.question.trim() === walk.request.trim() }));
  /** Those that were asked when so many steps were over. */
  const answersAt = (over: number) => answers.filter(({ talk }) => talk.at === over).forEach((a) => put(`answer ${a.number}`, { kind: "answer", ...a }));

  put("you", { kind: "you" });
  const land = walk.steps.findIndex((s) => s.kind === "land");
  const first = walk.steps.findIndex((s) => s.kind === "prepare");
  const later: WalkStep[] = [];
  let over = 0;
  walk.steps.forEach((step, at) => {
    answersAt(over);
    if (step.state === "waiting" && walk.state !== "stopped") return void later.push(step);
    const isWaiting = step.state === "waiting";
    if (isWaiting) {
      // Where it was stopped, the user says how it goes on. What comes after it only comes later.
      if (walk.steps.slice(0, at).some((s) => s.state === "waiting")) return void later.push(step);
      return void put(`ask ${at}`, { kind: "ask", step, at });
    }
    if (["done", "skipped", "failed"].includes(step.state)) over += 1;
    const isMerge = first >= 0 && at >= first && at <= land;
    if (at === first) {
      put("split", { kind: "split", words: `In a safe copy. ${walk.merge?.into ?? "Your branch"} does not change.` });
      isAside = true;
    }
    if (step.kind === "land" && step.state === "done") {
      isAside = false;
      return void put("join", { kind: "join", words: `${walk.merge?.into ?? "Your branch"} has it now`, isIn: true });
    }
    if (step.kind === "land" && step.state === "skipped") {
      isAside = false;
      return void put("join", { kind: "join", words: "Not merged. Your branch is as it was.", isIn: false });
    }
    const isCopied = !isMerge && hasTask(step) && step.task_id != null && step.kind !== "answer";
    if (isCopied) {
      put(`split ${at}`, { kind: "split", words: "In a safe copy. Your folder does not change." });
      isAside = true;
    }
    if (step.state === "needs_you") put(`ask ${at}`, { kind: "ask", step, at });
    else put(`step ${at}`, { kind: "step", step, at });
    if (isCopied && (step.state === "done" || step.state === "skipped")) {
      isAside = false;
      put(`join ${at}`, step.state === "done" ? { kind: "join", words: "It is in your folder, not committed", isIn: true } : { kind: "join", words: "Left out. Your folder is as it was.", isIn: false });
    }
  });
  // What has no number was asked before these were noted.
  answers.filter(({ talk }) => talk.at == null || talk.at >= over).filter(({ number }) => !points.some((p) => p.key === `${walk.id} answer ${number}`)).forEach((a) => put(`answer ${a.number}`, { kind: "answer", ...a }));
  if (later.length > 0) put("later", { kind: "later", steps: later });
  return points;
}

/** The talks out of all messages, the last touched first. Each is named by its first message. */
export interface Talk {
  id: string;
  /** The first message. */
  first: WalkView;
  /** The newest one, or the one that needs the user or works. It says how it is with the talk. */
  now: WalkView;
  updatedAt: number;
}

const urgency = { needs_you: 0, running: 1, stopped: 2, done: 3 } as const;

export function talksOf(views: WalkView[]): Talk[] {
  const byId = new Map<string, WalkView[]>();
  for (const view of views) {
    const id = view.walk.thread ?? view.walk.id;
    byId.set(id, [...(byId.get(id) ?? []), view]);
  }
  const talks = [...byId].map(([id, all]): Talk => {
    const inOrder = all.toSorted((a, b) => a.walk.created_at - b.walk.created_at);
    // Both are there: no talk is without a message.
    const now = inOrder.toSorted((a, b) => urgency[a.walk.state] - urgency[b.walk.state] || b.walk.updated_at - a.walk.updated_at)[0]!;
    return { id, first: inOrder.find((v) => v.walk.id === id) ?? inOrder[0]!, now, updatedAt: Math.max(...all.map((v) => v.walk.updated_at)) };
  });
  return talks.toSorted((a, b) => b.updatedAt - a.updatedAt);
}

/** So many characters of a talk are told with the next message. The newest count most. */
const MOST_TOLD = 6000;

/** What was said and done in a talk until now, for the next message in it: "it" and "that" mean this. Nothing for an empty one. */
export function aboutTalk(views: WalkView[]): About | undefined {
  const first = views[0];
  if (!first) return undefined;
  const lines = views.flatMap(({ walk }) => [
    `The user: ${ownWords(walk.request)}`,
    ...walk.steps.filter((s) => s.state === "done" && s.note).map((s) => `${stepNames[s.kind]}: ${s.note}`),
    ...walk.steps.filter((s) => s.document && s.state === "done").map((s) => `The document is ${s.document}. When it should be different, change this file and write no second one.`),
    ...walk.talk.flatMap((t) => [...(t.question.trim() === walk.request.trim() ? [] : [`The user: ${t.question}`]), `Claude Code: ${t.answer}`]),
  ]);
  const all = lines.join("\n");
  return { label: titleOf(first.walk.request), text: `The talk until now:\n${all.length > MOST_TOLD ? `[…]${all.slice(-MOST_TOLD)}` : all}` };
}
