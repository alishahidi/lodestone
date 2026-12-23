import type { Milestone, Task, TaskTimes } from "@/bindings";
import { formatClock } from "./format";
import { isOver } from "./tasks";

/** When something was worked on. Without an end it still goes on. */
export interface Span {
  from: number;
  until: number | null;
}

/** A milestone with its tasks, or the tasks that belong to none. */
export interface Part {
  id: string;
  title: string;
  tasks: Task[];
  /** From the first run of its tasks to the last. Null when nothing ran yet. */
  span: Span | null;
  status: "todo" | "in_progress" | "done";
}

const MINUTE = 60_000;
/** The shortest time that is drawn, so that one short run has an axis too. */
const SHORTEST = 10 * MINUTE;
/** Most spaces between two marks. More of them would have no room for their text. */
const MOST = 6;

function spanOf(times: TaskTimes[]): Span | null {
  if (times.length === 0) return null;
  const goesOn = times.some((t) => t.until == null);
  return { from: Math.min(...times.map((t) => t.from)), until: goesOn ? null : Math.max(...times.map((t) => t.until ?? t.from)) };
}

/** The milestones in their order, and after them what belongs to none. Those without tasks are left out. */
export function partsOf(milestones: Milestone[], tasks: Task[], times: TaskTimes[]): Part[] {
  const known = new Set(milestones.map((m) => m.id));
  const part = (id: string, title: string, own: Task[]): Part => {
    const span = spanOf(times.filter((t) => own.some((task) => task.id === t.task_id)));
    return { id, title, tasks: own, span, status: own.every(isOver) ? "done" : span ? "in_progress" : "todo" };
  };
  return [
    ...milestones.map((m) => part(m.id, m.title, tasks.filter((t) => t.milestone_id === m.id))),
    part("", "Other tasks", tasks.filter((t) => !t.milestone_id || !known.has(t.milestone_id))),
  ].filter((p) => p.tasks.length > 0);
}

type Unit = "minute" | "hour" | "day" | "month";
interface Step {
  unit: Unit;
  count: number;
  /** About how long it is. */
  length: number;
}
const step = (unit: Unit, count: number): Step => ({ unit, count, length: count * { minute: 1, hour: 60, day: 1440, month: 43_830 }[unit] * MINUTE });
const steps = [
  ...[2, 5, 10, 15, 30].map((n) => step("minute", n)),
  ...[1, 2, 3, 6, 12].map((n) => step("hour", n)),
  ...[1, 2, 7, 14].map((n) => step("day", n)),
  ...[1, 2, 3, 6, 12, 24, 60, 120].map((n) => step("month", n)),
];

/** The last mark at or before `at`, by the user's clock and calendar. */
function markBefore(at: number, { unit, count }: Step): Date {
  const d = new Date(at);
  const [y, m, day, h] = [d.getFullYear(), d.getMonth(), d.getDate(), d.getHours()];
  if (unit === "minute") return new Date(y, m, day, h, d.getMinutes() - (d.getMinutes() % count));
  if (unit === "hour") return new Date(y, m, day, h - (h % count));
  // Weeks begin on Monday.
  if (unit === "day") return new Date(y, m, count >= 7 ? day - ((d.getDay() + 6) % 7) : day);
  const months = y * 12 + m;
  return new Date(0, months - (months % count) - 1900 * 12);
}

/** Not by adding milliseconds: a day can have 23 or 25 hours. */
function nextMark(d: Date, { unit, count }: Step): Date {
  const next = new Date(d);
  if (unit === "minute") next.setTime(d.getTime() + count * MINUTE);
  else if (unit === "hour") next.setHours(d.getHours() + count);
  else if (unit === "day") next.setDate(d.getDate() + count);
  else next.setMonth(d.getMonth() + count);
  // An hour that the clock skips or repeats must not stop the way.
  return next.getTime() > d.getTime() ? next : new Date(d.getTime() + count * 60 * MINUTE);
}

/** "8 Dec", with the year when it is not this one. */
export function formatDay(at: number, now: number): string {
  const d = new Date(at);
  const year = d.getFullYear() === new Date(now).getFullYear() ? "" : ` ${d.getFullYear()}`;
  return `${d.getDate()} ${d.toLocaleDateString("en", { month: "short" })}${year}`;
}

const isSameDay = (a: number, b: number) => new Date(a).toDateString() === new Date(b).toDateString();
const timeOf = (at: number) => formatClock(at).slice(0, 5);

function markText(at: number, isFirst: boolean, { unit }: Step, now: number): string {
  if (unit === "day" || unit === "month") return formatDay(at, now);
  const d = new Date(at);
  if (isFirst) return `${formatDay(at, now)}, ${timeOf(at)}`;
  return d.getHours() + d.getMinutes() === 0 ? formatDay(at, now) : timeOf(at);
}

export interface Axis {
  from: number;
  to: number;
  marks: { at: number; text: string }[];
  /** Whether the present is on it. */
  hasNow: boolean;
}

/** The time that the spans cover. The present is on it unless it is so long ago that the work would be pressed together. */
export function axisOf(spans: Span[], clock: number): Axis | null {
  if (spans.length === 0) return null;
  const first = Math.min(...spans.map((s) => s.from));
  const last = Math.max(...spans.map((s) => s.until ?? clock), first);
  // The clock of the screen can be a little behind a run that just ended.
  const now = Math.max(clock, last);
  const hasNow = now - last <= Math.max(last - first, SHORTEST);
  const to = Math.max(hasNow ? now : last, first + SHORTEST);
  const size = steps.find((s) => (to - first) / s.length <= MOST) ?? steps[steps.length - 1]!;
  const from = markBefore(first, size);
  const marks: Axis["marks"] = [];
  for (let d = from; d.getTime() < to; d = nextMark(d, size)) {
    marks.push({ at: d.getTime(), text: markText(d.getTime(), marks.length === 0, size, now) });
  }
  return { from: from.getTime(), to, marks, hasNow };
}

/** How far along the axis a moment is, from 0 to 100. */
export function placeOn({ from, to }: Pick<Axis, "from" | "to">, at: number): number {
  return Math.min(100, Math.max(0, ((at - from) / (to - from)) * 100));
}

/** "1 Dec to 12 Dec", "8 Dec, 14:05 to 15:30", "Since 21 Dec, 14:05", "Not started". */
export function spanWords(span: Span | null, now: number): string {
  if (!span) return "Not started";
  const start = `${formatDay(span.from, now)}, ${timeOf(span.from)}`;
  if (span.until === null) return `Since ${start}`;
  if (!isSameDay(span.from, span.until)) return `${formatDay(span.from, now)} to ${formatDay(span.until, now)}`;
  return timeOf(span.from) === timeOf(span.until) ? start : `${start} to ${timeOf(span.until)}`;
}

/** The marks whose text has room on an axis of this width. One that would lie on the one before it is left out. */
export function marksThatFit(axis: Axis, width: number): Axis["marks"] {
  // Of a small text in the font of the app, where all letters are the same width.
  const LETTER = 7;
  let end = -Infinity;
  return axis.marks.filter(({ at, text }) => {
    const left = (placeOn(axis, at) / 100) * width;
    const right = left + text.length * LETTER;
    if (width > 0 && (left < end + LETTER || right > width)) return false;
    end = right;
    return true;
  });
}
