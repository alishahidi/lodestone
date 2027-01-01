import type { HistoryRow } from "@/bindings";

/** The line from a commit to one it was made on. */
export interface Edge {
  /** Where it begins, and the lane there. */
  row: number;
  lane: number;
  /** The lane in which it goes down. */
  via: number;
  /** Where it ends. `null` when that commit is older than what is shown. */
  to: { row: number; lane: number } | null;
}

/** Puts commits into lanes, the newest first, so that lines cross as little as a simple rule allows. */
export function lanesOf(rows: HistoryRow[]): { lanes: number[]; edges: Edge[]; count: number } {
  /** Which commit each lane waits for. */
  const waits: (string | null)[] = [];
  const at = new Map(rows.map((r, i) => [r.id, i]));
  const lanes: number[] = [];
  const open: (Omit<Edge, "to"> & { parent: string })[] = [];
  const free = () => {
    const i = waits.indexOf(null);
    return i < 0 ? waits.push(null) - 1 : i;
  };
  rows.forEach((commit, row) => {
    const found = waits.indexOf(commit.id);
    const lane = found < 0 ? free() : found;
    lanes.push(lane);
    waits.forEach((id, i) => id === commit.id && (waits[i] = null));
    commit.parents.forEach((parent, n) => {
      const there = waits.indexOf(parent);
      let via = there;
      // The first one goes straight down, so that a branch stays in its lane.
      if (n === 0) via = lane;
      else if (there < 0) via = free();
      waits[via] = parent;
      open.push({ row, lane, via, parent });
    });
  });
  const edges = open.map(({ parent, ...edge }): Edge => {
    const row = at.get(parent);
    return { ...edge, to: row === undefined ? null : { row, lane: lanes[row]! } };
  });
  return { lanes, edges, count: waits.length };
}

/** An edge as the path of an SVG. `x` and `y` say where the middle of a lane and of a row is. */
export function pathOf({ row, lane, via, to }: Edge, x: (lane: number) => number, y: (row: number) => number, last: number): string {
  const curve = (fromLane: number, fromRow: number, toLane: number, toRow: number) => {
    const half = (y(fromRow) + y(toRow)) / 2;
    return `C${x(fromLane)} ${half} ${x(toLane)} ${half} ${x(toLane)} ${y(toRow)}`;
  };
  const start = `M${x(lane)} ${y(row)}`;
  if (!to) return `${start}${via === lane ? "" : curve(lane, row, via, row + 1)}L${x(via)} ${y(last)}`;
  if (to.row === row + 1) return start + (to.lane === lane ? `L${x(lane)} ${y(to.row)}` : curve(lane, row, to.lane, to.row));
  const first = via === lane ? "" : curve(lane, row, via, row + 1);
  const end = via === to.lane ? `L${x(via)} ${y(to.row)}` : `L${x(via)} ${y(to.row - 1)}${curve(via, to.row - 1, to.lane, to.row)}`;
  return start + first + end;
}
