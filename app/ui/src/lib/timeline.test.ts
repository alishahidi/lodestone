import { describe, expect, it } from "vitest";
import type { Milestone } from "@/bindings";
import { aTask } from "@/test/data";
import { axisOf, marksThatFit, partsOf, placeOn, spanWords } from "./timeline";

const at = (y: number, m: number, d: number, h = 0, min = 0) => new Date(y, m - 1, d, h, min).getTime();
const milestone = (id: string, title: string, order: number): Milestone => ({
  id, title, order, project_id: "p1", goal: "", branch: "lodestone/x-7k2q", in_folder: false, status: "todo", created_at: 0, updated_at: 0,
});
const texts = (from: number, until: number, now = until) => axisOf([{ from, until }], now)?.marks.map((m) => m.text);

describe("the parts of a roadmap", () => {
  const milestones = [milestone("m1", "Rates", 0), milestone("m2", "Reports", 1), milestone("m3", "Empty", 2)];

  it("take their time from the runs of their tasks, and never make one up", () => {
    const tasks = [aTask(1, { status: "done" }), aTask(2), aTask(3, { milestone_id: "m2" })];
    const parts = partsOf(milestones, tasks, [
      { task_id: "t1", from: 100, until: 300 },
      { task_id: "t2", from: 200, until: 900 },
      { task_id: "gone", from: 1, until: 5000 },
    ]);
    expect(parts.map((p) => [p.title, p.span, p.status])).toEqual([
      ["Rates", { from: 100, until: 900 }, "in_progress"],
      ["Reports", null, "todo"],
    ]);
  });

  it("have no end while a run goes on, also when the backend leaves it out", () => {
    const [part] = partsOf(milestones, [aTask(1), aTask(2)], [{ task_id: "t1", from: 100, until: 300 }, { task_id: "t2", from: 200 }]);
    expect(part?.span).toEqual({ from: 100, until: null });
  });

  it("keep tasks without a milestone, and are done when all their tasks are over", () => {
    const parts = partsOf(milestones, [aTask(1, { milestone_id: null, status: "done" }), aTask(2, { milestone_id: "lost", status: "skipped" })], []);
    expect(parts.map((p) => [p.title, p.status, p.tasks.length])).toEqual([["Other tasks", "done", 2]]);
  });
});

describe("the axis", () => {
  it("has marks of a size that fits, from minutes to years", () => {
    expect(texts(at(2026, 12, 8, 14, 3), at(2026, 12, 8, 14, 25))).toEqual(["8 Dec, 14:00", "14:05", "14:10", "14:15", "14:20"]);
    expect(texts(at(2026, 12, 8, 20), at(2026, 12, 9, 6))).toEqual(["8 Dec, 20:00", "22:00", "9 Dec", "02:00", "04:00"]);
    // From Monday to Monday.
    expect(texts(at(2026, 12, 2), at(2027, 1, 9))).toEqual(["30 Nov 2026", "7 Dec 2026", "14 Dec 2026", "21 Dec 2026", "28 Dec 2026", "4 Jan"]);
    expect(texts(at(2026, 1, 15), at(2026, 6, 20))).toEqual(["1 Jan", "1 Feb", "1 Mar", "1 Apr", "1 May", "1 Jun"]);
    expect(texts(at(2010, 5, 1), at(2026, 6, 20))?.length).toBeLessThanOrEqual(7);
  });

  it("never has too many marks, and all of them are in order", () => {
    for (let length = 60_000; length < 40 * 365 * 86_400_000; length *= 1.7) {
      const from = at(2026, 3, 27, 23, 17);
      const axis = axisOf([{ from, until: from + length }], from + length)!;
      expect(axis.marks.length).toBeGreaterThan(0);
      expect(axis.marks.length).toBeLessThanOrEqual(8);
      expect(axis.from).toBeLessThanOrEqual(from);
      expect(axis.marks.every((m, i) => m.at < axis.to && m.at > (axis.marks[i - 1]?.at ?? -Infinity))).toBe(true);
    }
  });

  it("shows the present only while the work is not long ago", () => {
    const span = { from: at(2026, 12, 1), until: at(2026, 12, 11) };
    expect(axisOf([span], at(2026, 12, 15))).toMatchObject({ hasNow: true, to: at(2026, 12, 15) });
    expect(axisOf([span], at(2027, 3, 1))).toMatchObject({ hasNow: false, to: at(2026, 12, 11) });
    expect(axisOf([{ from: at(2026, 12, 1), until: null }], at(2026, 12, 3))).toMatchObject({ hasNow: true, to: at(2026, 12, 3) });
    expect(axisOf([], 0)).toBeNull();
  });

  it("puts a moment at its place, and nothing beside it", () => {
    expect([0, 100, 150, 200, 900].map((t) => placeOn({ from: 100, to: 200 }, t))).toEqual([0, 0, 50, 100, 100]);
  });
});

it("says when the work was in words", () => {
  const now = at(2026, 12, 23, 18);
  expect(spanWords(null, now)).toBe("Not started");
  expect(spanWords({ from: at(2026, 12, 1, 9), until: at(2026, 12, 12, 8) }, now)).toBe("1 Dec to 12 Dec");
  expect(spanWords({ from: at(2025, 12, 31, 9), until: at(2026, 1, 2, 8) }, now)).toBe("31 Dec 2025 to 2 Jan");
  expect(spanWords({ from: at(2026, 12, 8, 14, 5), until: at(2026, 12, 8, 15, 30) }, now)).toBe("8 Dec, 14:05 to 15:30");
  expect(spanWords({ from: at(2026, 12, 8, 14, 5), until: at(2026, 12, 8, 14, 5) + 9000 }, now)).toBe("8 Dec, 14:05");
  expect(spanWords({ from: at(2026, 12, 21, 14, 5), until: null }, now)).toBe("Since 21 Dec, 14:05");
});

describe("marksThatFit", () => {
  const mark = (at: number, text: string) => ({ at, text });
  const axis = { ...axisOf([{ from: 0, until: 100 * 60_000 }], 100 * 60_000)!, from: 0, to: 100, marks: [mark(10, "21 Dec, 12:00"), mark(30, "22 Dec"), mark(70, "23 Dec"), mark(95, "24 Dec")] };
  const fit = (width: number) => marksThatFit(axis, width).map((m) => m.text);

  it("leaves out what would lie on another one or stick out", () => {
    expect(fit(2000)).toHaveLength(4);
    expect(fit(300)).toEqual(["21 Dec, 12:00", "23 Dec"]);
    // Not measured yet.
    expect(fit(0)).toHaveLength(4);
  });
});
