import { describe, expect, it } from "vitest";
import { aTask } from "@/test/data";
import { layOut } from "./linkMap";
import { edgesOf, relevantTasks } from "./taskGraph";

const task = (n: number, ...needs: number[]) => aTask(n, { depends_on: needs.map((i) => `t${i}`) });
const lines = (edges: ReturnType<typeof edgesOf>) => edges.map((e) => `${e.from} ${e.to}${e.isCritical ? " critical" : ""}${e.isFound ? " dashed" : ""}`);

describe("the lines between tasks", () => {
  it("say nothing twice, and mark the critical path", () => {
    expect(lines(edgesOf([task(1), task(2, 1), task(3, 1, 2), task(4, 1)], ["t1", "t2", "t3"]))).toEqual(["t1 t2 critical", "t2 t3 critical", "t1 t4"]);
  });

  it("are dashed where only the milestone before is waited for", () => {
    expect(lines(edgesOf([task(1), task(2)], ["t1", "t2"]))).toEqual(["t1 t2 critical dashed"]);
  });

  it("leave out tasks that are not there, and do not get lost in a circle", () => {
    expect(lines(edgesOf([task(1, 9, 1), task(2, 3), task(3, 2)], ["t9", "t1"]))).toEqual(["t3 t2", "t2 t3"]);
  });
});

it("shows what is left and what that needed, or everything when nothing is left", () => {
  const over = { status: "done" as const };
  const tasks = [aTask(1, over), aTask(2, over), aTask(3, { depends_on: ["t2"] })];
  expect(relevantTasks(tasks).map((t) => t.id)).toEqual(["t2", "t3"]);
  expect(relevantTasks(tasks.slice(0, 2))).toHaveLength(2);
});

it("lays out a large plan quickly", () => {
  const tasks = Array.from({ length: 300 }, (_, i) => task(i, ...(i % 10 ? [i - 1, Math.max(0, i - 7)] : [])));
  const began = performance.now();
  const map = layOut(tasks.map((t) => t.id), edgesOf(tasks, []));
  expect(map.nodes).toHaveLength(300);
  expect(performance.now() - began).toBeLessThan(1500);
});
