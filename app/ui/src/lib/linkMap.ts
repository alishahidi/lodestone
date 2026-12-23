/** Where the projects and the lines of the links map go. Pure numbers, so that it can be tested without a screen. */

export const NODE = { width: 176, height: 64 };
/** Between two rows, so that lines can pass there. */
const ROW_GAP = 72;
/** Between two columns, when few lines pass there. A name of a link fits in. */
const MIN_GAP = 96;
/** Between two lines beside each other. */
const LANE = 14;
/** The length of an arrow, with a little air. */
const ARROW = 10;
/** The width of a letter in the name of a line. */
export const LETTER = 6.6;
/** The room that a name needs from top to bottom. */
const LABEL_HEIGHT = 18;

/** All links between two projects, as one line. */
export interface MapEdge {
  /** Its two projects. The first one gives more to the second one than the other way round. */
  from: string;
  to: string;
  label: string;
  /** Whether nobody said yet that it is true. */
  isFound: boolean;
}

export interface MapNode {
  id: string;
  x: number;
  y: number;
}

interface Point {
  x: number;
  y: number;
}

export interface MapLine extends MapEdge {
  points: Point[];
  /** The middle of its name. */
  at: Point;
}

export interface LinkMap {
  nodes: MapNode[];
  lines: MapLine[];
  width: number;
  height: number;
}

/** How far each project is from the ones that use nobody. A line that would close a circle does not count. */
function columnsOf(ids: string[], edges: MapEdge[]): Map<string, number> {
  const after = (id: string) => edges.filter((e) => e.from === id).map((e) => e.to);
  // Backwards from the end of a walk, every project stands before those that use it.
  const order: string[] = [];
  const seen = new Set<string>();
  const closes = new Set<string>();
  const visit = (start: string) => {
    const path = [{ id: start, next: after(start) }];
    const open = new Set([start]);
    seen.add(start);
    for (let top = path.at(-1); top; top = path.at(-1)) {
      const next = top.next.shift();
      if (next === undefined) {
        path.pop();
        open.delete(top.id);
        order.unshift(top.id);
      } else if (open.has(next)) {
        closes.add(`${top.id} ${next}`);
      } else if (!seen.has(next)) {
        seen.add(next);
        open.add(next);
        path.push({ id: next, next: after(next) });
      }
    }
  };
  // Those that use nobody first, so that they stand on the left.
  const isUser = new Set(edges.map((e) => e.to));
  for (const id of [...ids.filter((i) => !isUser.has(i)), ...ids]) if (!seen.has(id)) visit(id);
  const columns = new Map(ids.map((id) => [id, 0]));
  for (const id of order) {
    for (const next of after(id)) {
      if (!closes.has(`${id} ${next}`)) columns.set(next, Math.max(columns.get(next) ?? 0, (columns.get(id) ?? 0) + 1));
    }
  }
  return columns;
}

/** Puts the projects of each column in an order that keeps lines short. */
function rowsOf(columns: string[][], edges: MapEdge[]): Map<string, number> {
  const rows = new Map<string, number>();
  const most = Math.max(...columns.map((c) => c.length), 0);
  columns.forEach((column, at) => {
    const place = (id: string) => {
      const near = edges.flatMap((e) => (e.to === id ? [e.from] : e.from === id ? [e.to] : [])).flatMap((other) => rows.get(other) ?? []);
      return near.length > 0 ? near.reduce((a, b) => a + b, 0) / near.length : column.indexOf(id);
    };
    const sorted = at === 0 ? column : column.map((id) => ({ id, place: place(id) })).sort((a, b) => a.place - b.place).map((c) => c.id);
    const above = Math.floor((most - column.length) / 2);
    sorted.forEach((id, row) => rows.set(id, row + above));
  });
  return rows;
}

const middleOf = (row: number) => row * (NODE.height + ROW_GAP) + NODE.height / 2;

/** Where the lines of one side of a project begin, one below the other. */
function portsOf(ends: { key: string; node: string; toward: number }[]): Map<string, number> {
  const ports = new Map<string, number>();
  for (const node of new Set(ends.map((e) => e.node))) {
    const own = ends.filter((e) => e.node === node).sort((a, b) => a.toward - b.toward);
    own.forEach((e, i) => ports.set(e.key, ((i + 1) * NODE.height) / (own.length + 1) - NODE.height / 2));
  }
  return ports;
}

const range = (from: number, to: number, step: number) => Array.from({ length: Math.floor((to - from) / step) + 1 }, (_, i) => from + i * step);

interface Box {
  x1: number;
  x2: number;
  y1: number;
  y2: number;
}
const boxOf = (a: Point, b: Point): Box => ({ x1: Math.min(a.x, b.x), x2: Math.max(a.x, b.x), y1: Math.min(a.y, b.y), y2: Math.max(a.y, b.y) });
const meet = (a: Box, b: Box) => a.x1 < b.x2 && b.x1 < a.x2 && a.y1 < b.y2 && b.y1 < a.y2;
const partsOf = (line: Point[]) => line.slice(1).map((to, i) => ({ from: line[i] ?? to, to }));

/** A place for the name on its line, where it hides as little as possible. */
function placeLabel(line: Point[], label: string, { names, nodes, others }: { names: Box[]; nodes: Box[]; others: Box[] }): Point {
  if (!label) return line[0] ?? { x: 0, y: 0 };
  const half = { x: (label.length * LETTER + 8) / 2, y: LABEL_HEIGHT / 2 };
  const around = (p: Point, by = half): Box => ({ x1: p.x - by.x, x2: p.x + by.x, y1: p.y - by.y, y2: p.y + by.y });
  const ends = [line[0], line.at(-1)].flatMap((p) => (p ? [around(p, { x: ARROW, y: 1 })] : []));
  /** Another name or a project is the worst to hide, then an arrow, then a piece of another line. */
  const hides = (p: Point) => {
    const box = around(p);
    const count = (all: Box[]) => all.filter((b) => meet(box, b)).length;
    return 10_000 * (count(names) + count(nodes)) + 100 * count(ends) + count(others);
  };
  const length = ({ from, to }: { from: Point; to: Point }) => Math.abs(from.x - to.x) + Math.abs(from.y - to.y);
  const spots = partsOf(line).sort((a, b) => length(b) - length(a)).flatMap(({ from, to }) => {
    const whole = length({ from, to });
    if (whole < 1) return [];
    // From the middle to both ends.
    const steps = range(0, whole / 2, 6).flatMap((d) => [whole / 2 + d, whole / 2 - d]);
    return steps.map((d) => ({ x: from.x + ((to.x - from.x) * d) / whole, y: from.y + ((to.y - from.y) * d) / whole }));
  });
  // The first of the best ones: in the middle of the longest part.
  const best = spots.map((at) => ({ at, cost: hides(at) })).reduce((a, b) => (b.cost < a.cost ? b : a), { at: { x: 0, y: 0 }, cost: Infinity });
  names.push(around(best.at));
  return best.at;
}

/** Lays the projects out in columns: who gives something stands left of who uses it. Those without links stand below. */
export function layOut(ids: string[], edges: MapEdge[]): LinkMap {
  const linked = ids.filter((id) => edges.some((e) => e.from === id || e.to === id));
  const alone = ids.filter((id) => !linked.includes(id));
  const columnOf = columnsOf(linked, edges);
  const count = Math.max(...linked.map((id) => (columnOf.get(id) ?? 0) + 1), 0);
  const columns = range(0, count - 1, 1).map((c) => linked.filter((id) => columnOf.get(id) === c));
  const rowOf = rowsOf(columns, edges);
  const rows = Math.max(...columns.map((c) => c.length), 0);

  // From left to right, whoever gives.
  const routes = edges.map((edge) => {
    const [a, b] = [edge.from, edge.to].sort((l, r) => (columnOf.get(l) ?? 0) - (columnOf.get(r) ?? 0)) as [string, string];
    return { edge, key: `${edge.from} ${edge.to}`, a, b, first: columnOf.get(a) ?? 0, last: columnOf.get(b) ?? 0, y1: middleOf(rowOf.get(a) ?? 0), y2: middleOf(rowOf.get(b) ?? 0) };
  });
  /** The middle of the space where a long line passes: below the row where it begins, or above it when it goes up. */
  const passOf = ({ y1, y2 }: { y1: number; y2: number }) => y1 + (y2 < y1 ? -1 : 1) * ((NODE.height + ROW_GAP) / 2);
  const isLong = (r: { first: number; last: number }) => r.last - r.first > 1;
  // A long line leaves toward the space where it passes, and arrives from there.
  const out = portsOf(routes.map((r) => ({ key: r.key, node: r.a, toward: isLong(r) ? passOf(r) : r.y2 })));
  const into = portsOf(routes.map((r) => ({ key: r.key, node: r.b, toward: isLong(r) ? passOf(r) : r.y1 })));
  const startOf = (r: (typeof routes)[number]) => r.y1 + (out.get(r.key) ?? 0);
  const endOf = (r: (typeof routes)[number]) => r.y2 + (into.get(r.key) ?? 0);

  // Every line has a lane of its own in each gap where it goes up or down, and one between two rows when it is long.
  const gaps = range(0, count - 2, 1).map((gap) => {
    const waiting = routes.filter((r) => r.first === gap || r.last - 1 === gap).sort((a, b) => a.y1 + a.y2 - b.y1 - b.y2);
    // One that begins at the height where another one ends must turn before it, or the two lie on each other.
    const isBefore = (a: (typeof routes)[number], b: (typeof routes)[number]) => a !== b && a.first === gap && b.last - 1 === gap && Math.abs(startOf(a) - endOf(b)) < 3;
    const sorted: typeof routes = [];
    while (waiting.length > 0) {
      const free = waiting.findIndex((b) => !waiting.some((a) => isBefore(a, b)));
      const [next] = waiting.splice(Math.max(free, 0), 1);
      if (!next) break;
      // Each waits for another one: this one arrives a little lower.
      if (free < 0) into.set(next.key, (into.get(next.key) ?? 0) + 4);
      sorted.push(next);
    }
    return sorted;
  });
  const widths = gaps.map((own) => Math.max(MIN_GAP, (own.length + 1) * LANE));
  const left = (column: number) => column * NODE.width + widths.slice(0, column).reduce((a, b) => a + b, 0);
  const lane = (gap: number, key: string) => {
    const own = gaps[gap] ?? [];
    const place = own.findIndex((r) => r.key === key);
    return left(gap) + NODE.width + ((place + 1) * (widths[gap] ?? MIN_GAP)) / (own.length + 1);
  };
  const long = routes.filter(isLong);
  const lines = routes.map((r) => {
    const start = { x: left(r.first) + NODE.width, y: startOf(r) };
    const end = { x: left(r.last), y: endOf(r) };
    const x1 = lane(r.first, r.key);
    if (!isLong(r)) return { r, points: [start, { x: x1, y: start.y }, { x: x1, y: end.y }, end] };
    const own = long.filter((o) => passOf(o) === passOf(r));
    const y = passOf(r) + (own.indexOf(r) - (own.length - 1) / 2) * Math.min(LANE, (ROW_GAP - 12) / own.length);
    const x2 = lane(r.last - 1, r.key);
    return { r, points: [start, { x: x1, y: start.y }, { x: x1, y }, { x: x2, y }, { x: x2, y: end.y }, end] };
  });
  // A short line has the least room for its name, so it chooses first.
  const length = (points: Point[]) => Math.abs((points[0]?.y ?? 0) - (points.at(-1)?.y ?? 0));
  const names: Box[] = [];
  const boxes = linked.map((id) => {
    const corner = { x: left(columnOf.get(id) ?? 0), y: middleOf(rowOf.get(id) ?? 0) - NODE.height / 2 };
    return boxOf(corner, { x: corner.x + NODE.width, y: corner.y + NODE.height });
  });
  const othersOf = (points: Point[]) => lines.flatMap((l) => (l.points === points ? [] : partsOf(l.points).map(({ from, to }) => boxOf(from, to))));
  const labels = new Map([...lines].sort((a, b) => length(a.points) - length(b.points)).map(({ r, points }) => [r.key, placeLabel(points, r.edge.label, { names, nodes: boxes, others: othersOf(points) })]));

  // A long line can pass below the last row.
  const deepest = Math.max(rows * (NODE.height + ROW_GAP) - ROW_GAP, ...lines.flatMap((l) => l.points.map((p) => p.y + LABEL_HEIGHT)), 0);
  const across = Math.max(count, 3);
  const step = NODE.width + MIN_GAP;
  const nodes = [
    ...linked.map((id) => ({ id, x: left(columnOf.get(id) ?? 0), y: middleOf(rowOf.get(id) ?? 0) - NODE.height / 2 })),
    ...alone.map((id, i) => ({ id, x: (i % across) * step, y: (deepest > 0 ? deepest + ROW_GAP / 2 : 0) + Math.floor(i / across) * (NODE.height + 16) })),
  ];
  return {
    nodes,
    lines: lines.map(({ r, points }) => ({
      ...r.edge,
      // It is drawn from who gives to who uses.
      points: r.a === r.edge.from ? points : [...points].reverse(),
      at: labels.get(r.key) ?? { x: 0, y: 0 },
    })),
    width: Math.max(...nodes.map((n) => n.x + NODE.width), 0),
    height: Math.max(deepest, ...nodes.map((n) => n.y + NODE.height)),
  };
}

/** A line with round corners, as the `d` of an SVG path. */
export function drawn(points: Point[], radius = 6): string {
  // Two corners in one place are none.
  const [first, ...rest] = points.filter((p, i) => i === 0 || p.x !== points[i - 1]?.x || p.y !== points[i - 1]?.y);
  if (!first) return "";
  const parts = rest.map((corner, i) => {
    const [before, after] = [i === 0 ? first : rest[i - 1]!, rest[i + 1]];
    if (!after) return `L${corner.x} ${corner.y}`;
    const near = (other: Point) => {
      const far = Math.hypot(other.x - corner.x, other.y - corner.y);
      const r = Math.min(radius, far / 2) / far;
      return `${corner.x + (other.x - corner.x) * r} ${corner.y + (other.y - corner.y) * r}`;
    };
    return `L${near(before)}Q${corner.x} ${corner.y} ${near(after)}`;
  });
  return `M${first.x} ${first.y}${parts.join("")}`;
}
