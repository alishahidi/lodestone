import { describe, expect, it } from "vitest";
import { drawn, layOut, NODE, type LinkMap, type MapEdge } from "./linkMap";

const edge = (from: string, to: string, label = "library"): MapEdge => ({ from, to, label, isFound: false });
const at = (map: LinkMap, id: string) => map.nodes.find((n) => n.id === id)!;

type Part = { x1: number; x2: number; y1: number; y2: number };
const parts = ({ points }: LinkMap["lines"][number]): Part[] =>
  points.slice(1).map((to, i) => {
    const from = points[i]!;
    return { x1: Math.min(from.x, to.x), x2: Math.max(from.x, to.x), y1: Math.min(from.y, to.y), y2: Math.max(from.y, to.y) };
  });
/** Whether two parts lie on each other for a while. To cross is fine. */
const together = (a: Part, b: Part) => {
  const [x, y] = [Math.min(a.x2, b.x2) - Math.max(a.x1, b.x1), Math.min(a.y2, b.y2) - Math.max(a.y1, b.y1)];
  return (x > 1 && y > -2) || (y > 1 && x > -2);
};

/** What looks wrong: projects or names on top of each other, and lines through a project. */
function faults(map: LinkMap): string[] {
  const out: string[] = [];
  map.nodes.forEach((a, i) => {
    for (const b of map.nodes.slice(i + 1)) {
      if (Math.abs(a.x - b.x) < NODE.width && Math.abs(a.y - b.y) < NODE.height) out.push(`${a.id} covers ${b.id}`);
    }
  });
  map.lines.forEach((line, i) => {
    line.points.slice(1).forEach((to, k) => {
      const from = line.points[k]!;
      if (from.x !== to.x && from.y !== to.y) out.push(`${line.from} ${line.to} is not straight`);
      for (const n of map.nodes) {
        const inX = Math.max(from.x, to.x) > n.x + 1 && Math.min(from.x, to.x) < n.x + NODE.width - 1;
        const inY = Math.max(from.y, to.y) > n.y + 1 && Math.min(from.y, to.y) < n.y + NODE.height - 1;
        if (inX && inY) out.push(`${line.from} ${line.to} goes through ${n.id}`);
      }
    });
    const half = line.label.length * 3.3;
    if (map.nodes.some((n) => line.at.x + half > n.x && line.at.x - half < n.x + NODE.width && line.at.y + 6 > n.y && line.at.y - 6 < n.y + NODE.height)) out.push(`the name of ${line.from} ${line.to} covers a project`);
    if ([line.points[0]!, line.points.at(-1)!].some((p) => Math.abs(p.x - line.at.x) < half + 8 && Math.abs(p.y - line.at.y) < 8)) out.push(`the name of ${line.from} ${line.to} hides its arrow`);
    for (const other of map.lines.slice(i + 1)) {
      if (parts(line).some((a) => parts(other).some((b) => together(a, b)))) out.push(`${line.from} ${line.to} runs on ${other.from} ${other.to}`);
      const wide = ((line.label.length + other.label.length) / 2) * 6.6;
      if (Math.abs(line.at.x - other.at.x) < wide && Math.abs(line.at.y - other.at.y) < 14) out.push(`the names of ${line.from} ${line.to} and ${other.from} ${other.to}`);
    }
  });
  return out;
}

describe("layOut", () => {
  const acme = ["billing-api", "web-app", "shared-lib", "mobile", "infra", "docs-site"];
  const links = [edge("infra", "billing-api", "config"), edge("shared-lib", "billing-api"), edge("shared-lib", "web-app"), edge("billing-api", "web-app", "calls API"), edge("billing-api", "mobile", "events"), edge("infra", "web-app", "config?")];

  it("puts who gives left of who uses, and nothing on top of something else", () => {
    const map = layOut(acme, links);
    for (const { from, to } of links) expect(at(map, from).x).toBeLessThan(at(map, to).x);
    expect(faults(map)).toEqual([]);
    // Three columns fit beside the details.
    expect(map.width + 8).toBeLessThanOrEqual(736);
    // Without a link it stands below the others.
    expect(at(map, "docs-site").y).toBeGreaterThan(Math.max(...["infra", "web-app"].map((id) => at(map, id).y)));
    expect(map.nodes.every((n) => n.x >= 0 && n.y >= 0 && n.x + NODE.width <= map.width && n.y + NODE.height <= map.height)).toBe(true);
  });

  it("draws each line from who gives to who uses", () => {
    const [line] = layOut(["a", "b"], [edge("a", "b")]).lines;
    expect(line?.points[0]).toEqual({ x: NODE.width, y: 32 });
    expect(line?.points.at(-1)?.x).toBe(272);
  });

  it("ends when projects depend on each other in a circle", () => {
    const circle = [edge("a", "b"), edge("b", "c"), edge("c", "a"), edge("c", "d")];
    const map = layOut(["a", "b", "c", "d"], circle);
    expect(map.nodes).toHaveLength(4);
    expect(new Set(map.nodes.map((n) => `${n.x} ${n.y}`)).size).toBe(4);
    expect(faults(map)).toEqual([]);
    const back = map.lines.find((l) => l.from === "c" && l.to === "a")!;
    expect(back.points[0]!.x).toBeGreaterThan(back.points.at(-1)!.x);
  });

  it("shows projects without any link, and nothing at all", () => {
    const map = layOut(["a", "b", "c", "d"], []);
    expect(map.lines).toEqual([]);
    expect(faults(map)).toEqual([]);
    expect(layOut([], [])).toEqual({ nodes: [], lines: [], width: 0, height: 0 });
  });

  it("gives long lines between the same rows a place of their own", () => {
    // Four columns, and eight lines from the first one to the last one.
    const row = ["a", "b", "c", "d"].map((id, i, all) => edge(id, all[i + 1] ?? "e"));
    const last = Array.from({ length: 8 }, (_, i) => `z${i}`);
    const map = layOut(["a", "b", "c", "d", "e", ...last], [...row, ...last.flatMap((z) => [edge("d", z), edge("a", z)])]);
    expect(faults(map).filter((f) => f.includes("through"))).toEqual([]);
    const passes = map.lines.filter((l) => l.from === "a" && l.to !== "b").map((l) => l.points[2]!.y);
    expect(new Set(passes).size).toBe(8);
  });

  it("keeps many projects apart, in any order", () => {
    // The same numbers every time.
    let seed = 7;
    const next = (n: number) => (seed = (seed * 16807) % 2147483647) % n;
    for (let round = 0; round < 60; round += 1) {
      const ids = Array.from({ length: 2 + next(14) }, (_, i) => `p${i}`);
      const pairs = new Map<string, MapEdge>();
      for (let i = 0; i < next(20); i += 1) {
        const [a, b] = [ids[next(ids.length)]!, ids[next(ids.length)]!];
        if (a !== b) pairs.set([a, b].sort().join(" "), edge(a, b, ["library", "calls API", "3 links"][next(3)]));
      }
      const wrong = faults(layOut(ids, [...pairs.values()])).filter((f) => !f.startsWith("the name"));
      expect(wrong, `round ${round}`).toEqual([]);
    }
  });
});

describe("drawn", () => {
  it("rounds the corners and leaves out those that are none", () => {
    expect(drawn([{ x: 0, y: 0 }, { x: 50, y: 0 }, { x: 50, y: 0 }, { x: 90, y: 0 }])).toBe("M0 0L44 0Q50 0 56 0L90 0");
    expect(drawn([{ x: 0, y: 0 }, { x: 50, y: 0 }, { x: 50, y: 40 }])).toBe("M0 0L44 0Q50 0 50 6L50 40");
    expect(drawn([])).toBe("");
  });
});
