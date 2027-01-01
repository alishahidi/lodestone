import type { WalkStep, WalkTalk, WalkView } from "@/bindings";
import type { About } from "@/stores/box";
import { ownWords } from "./request";
import { hasTask, saidBy, stepNames, titleOf } from "./walks";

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

/** What is true now and does not stand in the steps, because it changed after they ended. */
export interface Since {
  /** The tasks whose change the user took out of the folder again. */
  takenOut: ReadonlySet<string>;
  /** The request of the plan whose tasks run now. */
  plan: string | null;
}

const nothingSince: Since = { takenOut: new Set(), plan: null };

/** What one message became, in the order in which it happened. */
export function pointsOf(view: WalkView, since: Since = nothingSince): Point[] {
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
    else put(`step ${at}`, { kind: "step", step: step.kind === "plan" && step.state === "done" && since.plan === walk.request ? { ...step, note: "You approved it. Its tasks run now." } : step, at });
    if (isCopied && (step.state === "done" || step.state === "skipped")) {
      isAside = false;
      const isOut = step.task_id != null && since.takenOut.has(step.task_id);
      if (step.state === "done" && isOut) put(`join ${at}`, { kind: "join", words: "You took it out again. It is not in your folder.", isIn: false });
      else put(`join ${at}`, step.state === "done" ? { kind: "join", words: "It is in your folder, not committed", isIn: true } : { kind: "join", words: "Left out. Your folder is as it was.", isIn: false });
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

/** So many characters of a talk are told with the next message. */
const MOST_TOLD = 6000;
/** Stands where something is left out. */
const CUT = "[…]";
/** Less room than this is not worth a part of a line. */
const LEAST = 200;

/** The steps in which a session looks for something and says what it found. */
const finds: WalkStep["kind"][] = ["answer", "change", "safe"];

/** One thing that was said in a talk. */
interface Told {
  text: string;
  /** Claude Code found it. */
  isFound: boolean;
}

/** Work that is right and only waits for its place says so in these words. They come from `ready_words` in Rust. */
const isReady = /^The task needs you\.\s*The work (passed every check|is done, without checks)\./;

/** Whether the note of a step says something about the work: a session spoke, or it failed. Others only say what it waits for. */
function isFinding({ kind, state, note }: WalkStep): boolean {
  if (!finds.includes(kind) || !note) return false;
  return state === "done" || state === "failed" || note.includes("Claude Code said:") || (note.startsWith("The task needs you.") && !isReady.test(note));
}

/** That the user left a step out. Its old note can sound as if it was done. */
function leftOut({ kind }: WalkStep): Told[] {
  if (kind === "change" || kind === "document") return [{ text: `${stepNames[kind]}: The user left this out. It is not in the folder.`, isFound: false }];
  return finds.includes(kind) ? [{ text: `${stepNames[kind]}: The user left this out.`, isFound: false }] : [];
}

/** What a step found, whatever became of the step. One that only waits for a click says nothing about the work. */
function toldByStep(step: WalkStep, takenOut: ReadonlySet<string>): Told[] {
  const isDone = step.state === "done";
  const hasSpoken = finds.includes(step.kind) && ["needs_you", "failed", "skipped"].includes(step.state) && (step.task_id != null || step.run_id != null);
  const note = isDone ? step.note : hasSpoken ? saidBy(step.note) : null;
  return [
    ...(note ? [{ text: `${stepNames[step.kind]}: ${note}`, isFound: isFinding(step) }] : []),
    ...(step.state === "skipped" ? leftOut(step) : []),
    ...(isDone && step.document ? [{ text: `The document is ${step.document}. When it should be different, change this file and write no second one.`, isFound: false }] : []),
    ...(isDone && step.task_id != null && takenOut.has(step.task_id) ? [{ text: "The user took this change out of the folder again.", isFound: false }] : []),
  ];
}

/** One message with what came of it, in the order in which it was said. */
function toldBy({ walk }: WalkView, takenOut: ReadonlySet<string>): Told[] {
  const told: Told[] = [{ text: `The user: ${ownWords(walk.request)}`, isFound: false }];
  const left = [...walk.talk];
  /** The questions that were asked when at most so many steps were over. */
  const ask = (most: number) => {
    while (left[0] && (left[0].at ?? Infinity) <= most) {
      const { question, answer } = left.shift()!;
      if (question.trim() !== walk.request.trim()) told.push({ text: `The user: ${question}`, isFound: false });
      told.push({ text: `Claude Code: ${answer}`, isFound: true });
    }
  };
  let over = 0;
  for (const step of walk.steps) {
    const isOver = ["done", "skipped", "failed"].includes(step.state);
    if (isOver) ask(over);
    told.push(...toldByStep(step, takenOut));
    if (isOver) over += 1;
  }
  ask(Infinity);
  return told;
}

/** A text with its begin and its end, when it is too long. */
function shorten(text: string, most: number): string {
  if (text.length <= most) return text;
  const half = Math.floor((most - CUT.length - 2) / 2);
  return `${text.slice(0, half)} ${CUT} ${text.slice(-half)}`;
}

/** As much as fits: the first message, which names the subject, the newest finding, and then the newest of the rest. */
function fitting(told: Told[]): string {
  const whole = told.map((t) => t.text).join("\n");
  if (whole.length <= MOST_TOLD) return whole;
  const kept = new Map<number, string>();
  let room = MOST_TOLD;
  const keep = (at: number, most: number) => {
    const line = told[at];
    if (!line || kept.has(at)) return;
    const text = shorten(line.text, Math.min(most, room));
    kept.set(at, text);
    room -= text.length + 1;
  };
  keep(0, MOST_TOLD / 4);
  keep(told.findLastIndex((t) => t.isFound), MOST_TOLD / 2);
  for (let at = told.length - 1; at > 0 && room > LEAST; at--) keep(at, room);
  const places = [...kept.keys()].toSorted((a, b) => a - b);
  return places.flatMap((at, i) => [...(i > 0 && places[i - 1] !== at - 1 ? [CUT] : []), kept.get(at) ?? ""]).join("\n");
}

/**
 * What was said and done in a talk until now, for the next message in it: "it" and "that" mean this. `takenOut` are the tasks whose
 * change is not in the folder any more. Nothing for an empty talk.
 */
export function aboutTalk(views: WalkView[], takenOut: ReadonlySet<string> = nothingSince.takenOut): About | undefined {
  const first = views[0];
  if (!first) return undefined;
  const text = fitting(views.flatMap((view) => toldBy(view, takenOut)));
  return { label: titleOf(first.walk.request), text: `The talk until now, the newest last. When two parts do not agree, the newer one counts.\n${text}` };
}
