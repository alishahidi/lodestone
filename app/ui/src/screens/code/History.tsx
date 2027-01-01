import { useMemo } from "react";
import type { HistoryRow } from "@/bindings";
import { cn } from "@/lib/cn";
import { formatRelative } from "@/lib/format";
import { lanesOf, pathOf } from "@/lib/lanes";

const ROW = 32;
const LANE = 16;
const x = (lane: number) => 16 + lane * LANE;
const y = (row: number) => row * ROW + ROW / 2;
const colour = (lane: number) => `var(--c${(lane % 3) + 1})`;

/** The newest commits of every branch, with the lines between them. The name of a branch chooses it. */
export function History({ rows, at, onChoose, isKnown }: { rows: HistoryRow[]; at: string | null; onChoose: (branch: string) => void; isKnown: (branch: string) => boolean }) {
  const { lanes, edges, count } = useMemo(() => lanesOf(rows), [rows]);
  const height = rows.length * ROW;
  return (
    <div className="history" style={{ height }}>
      <svg aria-hidden width={x(count)} height={height}>
        {edges.map((edge) => <path key={`${edge.row} ${edge.via} ${edge.to?.row}`} d={pathOf(edge, x, y, height)} stroke={colour(edge.via)} />)}
        {rows.map((r, i) => <circle key={r.id} cx={x(lanes[i]!)} cy={y(i)} r={r.parents.length > 1 ? 3 : 4.5} stroke={colour(lanes[i]!)} />)}
      </svg>
      <ol aria-label="The newest commits">
        {rows.map((r, i) => (
          <li key={r.id} style={{ height: ROW }} className={cn(at !== null && r.branches.includes(at) && "on")}>
            {r.branches.map((b) =>
              isKnown(b) ? (
                <button key={b} type="button" dir="ltr" className="ref" title={b} aria-pressed={b === at} style={{ borderColor: colour(lanes[i]!) }} onClick={() => onChoose(b)}>{b}</button>
              ) : (
                <span key={b} dir="ltr" className="ref" title={b}>{b}</span>
              ),
            )}
            <span dir="auto" className="min-w-0 flex-1 truncate" title={r.subject}>{r.subject}</span>
            <span dir="auto" className="who max-w-32 truncate text-xs text-fg2" title={r.author}>{r.author}</span>
            <span className="w-20 shrink-0 truncate text-right text-xs text-fg2" title={new Date(r.made_at).toLocaleString()}>{formatRelative(r.made_at)}</span>
          </li>
        ))}
      </ol>
    </div>
  );
}
