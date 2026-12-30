import { expect, it } from "vitest";
import type { HistoryRow } from "@/bindings";
import { lanesOf, pathOf } from "./lanes";

const commit = (id: string, ...parents: string[]): HistoryRow => ({ id, parents, author: "Sam", made_at: 1, subject: id, branches: [] });

it("keeps each branch in its lane, and joins them where a merge was made", () => {
  // Two branches from one commit, and a merge of them.
  const { lanes, edges, count } = lanesOf([commit("merge", "main2", "feat"), commit("feat", "base"), commit("main2", "base"), commit("base", "old")]);
  expect(lanes).toEqual([0, 1, 0, 0]);
  expect(count).toBe(2);
  expect(edges).toEqual([
    { row: 0, lane: 0, via: 0, to: { row: 2, lane: 0 } },
    { row: 0, lane: 0, via: 1, to: { row: 1, lane: 1 } },
    { row: 1, lane: 1, via: 1, to: { row: 3, lane: 0 } },
    { row: 2, lane: 0, via: 0, to: { row: 3, lane: 0 } },
    // What is older than the list goes on below it.
    { row: 3, lane: 0, via: 0, to: null },
  ]);
  const path = pathOf(edges[2]!, (lane) => lane * 10, (row) => row * 10, 9);
  expect(path).toBe("M10 10L10 20C10 25 0 25 0 30");
});

it("gives a lane back when its branch ends", () => {
  const { lanes, count } = lanesOf([commit("a", "x"), commit("x"), commit("b", "y"), commit("y")]);
  expect(lanes).toEqual([0, 0, 0, 0]);
  expect(count).toBe(1);
});
