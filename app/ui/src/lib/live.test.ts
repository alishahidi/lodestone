import { describe, expect, it } from "vitest";
import type { EndedTask, WorkItem } from "@/bindings";
import { aTask } from "@/test/data";
import { endedPanes, endOf, placePanes } from "./live";

const item = (n: number, project = "billing-api"): WorkItem => ({ task: aTask(n, { order: n }), project, run: null, over_estimate: false, reviews: [], unread: [], pausing: false, cancelling: false, circles: null });
const ended = (n: number, at = n): EndedTask => ({ item: item(n), ended_at: at, next: null });
const ids = (list: EndedTask[]) => list.map((e) => e.item.task.id);
const none: ReadonlySet<string> = new Set();

describe("the panes of ended tasks", () => {
  const all = [9, 8, 7, 6, 5, 4, 3, 2].map((n) => ended(n));
  const seen = new Set(all.slice(1).map(endOf));
  const usual = { ended: all, closed: none, seen, shown: none, active: none, isQuiet: false };

  it("shows what was not seen, and only six in all when it is quiet", () => {
    expect(ids(endedPanes(usual))).toEqual(["t9"]);
    expect(ids(endedPanes({ ...usual, isQuiet: true }))).toEqual(["t9", "t8", "t7", "t6", "t5", "t4"]);
    // What happened while the user was elsewhere is never left out.
    expect(endedPanes({ ...usual, seen: none, isQuiet: true })).toHaveLength(8);
  });

  it("keeps what it showed since it was opened, but not what was closed or runs again", () => {
    const shown = new Set([endOf(all[1]!), endOf(all[2]!)]);
    expect(ids(endedPanes({ ...usual, shown }))).toEqual(["t9", "t8", "t7"]);
    expect(ids(endedPanes({ ...usual, shown, closed: new Set([endOf(all[1]!)]), active: new Set(["t9"]) }))).toEqual(["t7"]);
  });

  it("takes a task that ended again for new", () => {
    expect(ids(endedPanes({ ...usual, ended: [ended(8, 99)] }))).toEqual(["t8"]);
  });
});

describe("the places of the panes", () => {
  it("puts what runs first, by project and by its place on the board", () => {
    expect(placePanes([], [item(2, "web-app"), item(3), item(1)], [item(9), item(8)])).toEqual(["t1", "t3", "t2", "t9", "t8"]);
  });

  it("leaves every pane where it is when tasks end and others start", () => {
    const first = placePanes([], [item(1), item(2)], [item(9)]);
    const then = placePanes(first, [item(2)], [item(1), item(9)]);
    expect(then).toEqual(["t1", "t2", "t9"]);
    // The next one comes before what ended.
    expect(placePanes(then, [item(2), item(3)], [item(1), item(9)])).toEqual(["t3", "t1", "t2", "t9"]);
    expect(placePanes(["t2", "t1"], [item(3)], [item(1), item(2), item(4)])).toEqual(["t3", "t2", "t1", "t4"]);
  });

  it("gives a task its old place when it comes back", () => {
    expect(placePanes(["t1", "t2", "t3"], [item(3)], [])).toEqual(["t1", "t2", "t3"]);
  });
});
